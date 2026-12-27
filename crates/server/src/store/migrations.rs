//! The store's baseline, its steps and the preset seed.

use super::*;

/// The 1.0.0 baseline's schema version, kept in the store's own `user_version`, which `baseline.sql` makes
/// whole (`docs/store.md`). An install from the last release before 1.0.0 holds this version already.
pub(super) const BASELINE: i64 = 20;

/// The steps after the baseline, each bringing the store one version up from it: the first keeps the owner an
/// item and a research run are asked for, every row standing before it naming none; the second gives
/// the finished page's consistency check the names of its own, the review being the work over a document
/// before it is filed; the third lets go of the agency slot requests a research run no longer holds, its
/// sessions being all it holds; the fourth leaves the demands with the run each stands for, no try between
/// them and the card; the fifth keeps the supervisor whose turn asked a research run; the sixth keeps the
/// owner of a category and of a stack row, and marks each owned thing whose owner relation the account service
/// holds; the seventh keeps the node presets, the one a category names, and the one a research run was
/// asked with beside its nodes as they stood then; the eighth keeps the language a room's research was
/// asked in; the ninth seeds the presets from `prompts/presets.toml`, and the tenth seeds those the file gained
/// since; the eleventh keeps the presets of the owners a label names, each one's default preset and the rooms
/// paired with it; the twelfth keeps the last owner record revision followed; the thirteenth moves the preset
/// that was the default to `product` and seeds the general default in its place; the fourteenth keeps what a
/// restart takes a research run up from: what it was launched with, its seat and the journal of its turns
/// (`docs/store.md`).
pub(super) const STEPS: &[&str] = &[
  "
  alter table queue add column owner_account integer;
  alter table queue add column owner_unit integer;
  alter table research_runs add column owner_account integer;
  alter table research_runs add column owner_unit integer;
  ",
  r#"
  alter table page_reviews rename to page_checks;
  alter table page_checks rename column reviewed_at to checked_at;
  alter table research_runs rename column review_asks to check_asks;
  update pages set pending = replace(replace(pending, '"review-fixes"', '"check-fixes"'), '"review"', '"check"')
  where pending like '%review%';
  "#,
  "
  delete from research_holds where kind = 'slot';
  ",
  "
  alter table demands drop column try_id;
  ",
  "
  alter table research_runs add column asked_by text;
  ",
  "
  alter table categories add column owner_account integer;
  alter table categories add column owner_unit integer;
  alter table categories add column related integer not null default 0;
  alter table stack add column owner_account integer;
  alter table stack add column owner_unit integer;
  alter table stack add column related integer not null default 0;
  alter table queue add column related integer not null default 0;
  alter table research_runs add column related integer not null default 0;
  ",
  "
  create table presets (name text primary key, purpose text not null, map text not null,
    updated_at integer not null);
  alter table categories add column preset text;
  alter table research_runs add column preset text;
  alter table research_runs add column nodes text;
  ",
  "
  alter table research_runs add column language text;
  ",
  // The table the seventh step made is filled by `seed_presets`, run in this step alone.
  "",
  // `seed_presets` runs again, adding the presets the file gained since.
  "",
  "
  create table owned_presets (owner text not null, name text not null, purpose text not null,
    map text not null, updated_at integer not null, primary key (owner, name));
  create table owned_preset_defaults (owner text primary key, name text not null, owned integer not null);
  create table owned_preset_rooms (room_id integer primary key, owner text not null);
  ",
  "
  create table followed_owners (id integer primary key check (id = 1), revision integer not null);
  ",
  // `split_default_preset` runs in this step alone.
  "",
  "
  alter table research_runs add column launched text;
  alter table research_runs add column seat text;
  create table research_turns (run_id integer not null, name text not null, angle text, branch_index integer,
    session text, key text, demand integer, answer text, failure text, lost integer not null default 0,
    primary key (run_id, name));
  ",
];

/// The versions whose steps seed the presets other than those the split seeds.
const PRESETS_VERSIONS: [i64; 2] = [29, 30];

/// The version whose step splits the default preset.
const SPLIT_VERSION: i64 = 33;

/// The preset holding what the default one held before the split.
const PRODUCT_PRESET: &str = "product";

/// The three categories the unit starts with, registered once as the baseline is laid, so a category taken
/// away is not brought back.
const SEED: &str = "
  insert into categories (name, purpose, shape, cadence_minutes, gather_minutes, created_at) values
    ('it', 'New AI technology: models, engines, datasets, tools and papers the lab may run or measure.',
     'manual-or-investigation', 60, null, cast(strftime('%s', 'now') as integer) * 1000),
    ('security', 'Vulnerability news that bears on the platform''s own stack.',
     'advisory', 60, null, cast(strftime('%s', 'now') as integer) * 1000),
    ('economy', 'Economic news and indicators, gathered into a daily brief whose figures are kept.',
     'brief', 60, 1440, cast(strftime('%s', 'now') as integer) * 1000);
";

/// Each `wanted` preset of `prompts/presets.toml` written where the store holds none of that name, so a
/// change of one of them is kept.
fn seed_presets(unit: &Transaction<'_>, wanted: impl Fn(&str) -> bool) -> rusqlite::Result<()> {
  for seed in crate::words::seed_presets().iter().filter(|seed| wanted(&seed.name)) {
    let map =
      serde_json::to_string(&seed.map).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    unit.execute(
      "insert or ignore into presets (name, purpose, map, updated_at) values (?1, ?2, ?3, ?4)",
      params![seed.name, seed.purpose, map, now_ms()],
    )?;
  }
  Ok(())
}

/// A default preset the store holds is renamed, with what names it, to the first free `product` name, and the
/// general default is seeded in its place; a store holding none is seeded with both. Research runs keep the
/// name they were asked with.
fn split_default_preset(unit: &Transaction<'_>) -> rusqlite::Result<()> {
  let held: bool = unit.query_row(
    "select exists (select 1 from presets where name = ?1)",
    params![DEFAULT_PRESET],
    |r| r.get(0),
  )?;
  if held {
    let name = free_product_name(unit)?;
    for sql in [
      "update presets set name = ?1 where name = ?2",
      "update categories set preset = ?1 where preset = ?2",
      "update owned_preset_defaults set name = ?1 where name = ?2 and owned = 0",
    ] {
      unit.execute(sql, params![name, DEFAULT_PRESET])?;
    }
  }
  seed_presets(unit, |name| name == DEFAULT_PRESET || (!held && name == PRODUCT_PRESET))
}

/// The first of `product`, `product-2`, … that neither a shared preset nor any owner's own is named.
fn free_product_name(unit: &Transaction<'_>) -> rusqlite::Result<String> {
  let mut name = PRODUCT_PRESET.to_owned();
  let mut next = 2;
  while unit.query_row(
    "select exists (select 1 from presets where name = ?1)
       or exists (select 1 from owned_presets where name = ?1)",
    params![name],
    |r| r.get::<_, bool>(0),
  )? {
    name = format!("{PRODUCT_PRESET}-{next}");
    next += 1;
  }
  Ok(name)
}

/// How often a write that finds the file locked by another process looks again whether the lock is free.
const LOCK_LOOK_EVERY: std::time::Duration = std::time::Duration::from_millis(5);

/// A write that finds the file locked waits for the lock however long its holder keeps it: SQLite asks again
/// for as long as this answers true (`docs/store.md`).
pub(super) fn wait_for_the_lock(_asked: i32) -> bool {
  std::thread::sleep(LOCK_LOOK_EVERY);
  true
}

/// A store with no schema laid with the 1.0.0 baseline and its seed in one transaction, then brought up by
/// each step after it, each in a transaction of its own; a store at or past the baseline's version brought
/// up by the steps it has not taken; one of an older version, from a release before 1.0.0 short of its last,
/// refused, and one newer than this binary too.
pub(super) fn migrate(conn: &Connection) -> Result<(), String> {
  let version: i64 = conn.query_row("pragma user_version", [], |r| r.get(0)).map_err(|e| e.to_string())?;
  if version == 0 {
    let laid = || -> rusqlite::Result<()> {
      let unit = conn.unchecked_transaction()?;
      unit.execute_batch(include_str!("../baseline.sql"))?;
      unit.execute_batch(SEED)?;
      unit.pragma_update(None, "user_version", BASELINE)?;
      unit.commit()
    };
    laid().map_err(|e| format!("the schema's baseline: {e}"))?;
  } else if version < BASELINE {
    return Err(format!(
      "the store is at schema version {version}, from a release before 1.0.0 short of its last; that release \
       brings it to version {BASELINE} first"
    ));
  } else if version > schema_version() {
    return Err(format!(
      "the store is at schema version {version}, newer than this binary's {}",
      schema_version()
    ));
  }
  let taken: i64 = conn.query_row("pragma user_version", [], |r| r.get(0)).map_err(|e| e.to_string())?;
  for (at, step) in STEPS.iter().enumerate().skip((taken - BASELINE) as usize) {
    let to = BASELINE + at as i64 + 1;
    let stepped = || -> rusqlite::Result<()> {
      let unit = conn.unchecked_transaction()?;
      unit.execute_batch(step)?;
      if PRESETS_VERSIONS.contains(&to) {
        seed_presets(&unit, |name| name != DEFAULT_PRESET && name != PRODUCT_PRESET)?;
      }
      if to == SPLIT_VERSION {
        split_default_preset(&unit)?;
      }
      unit.pragma_update(None, "user_version", to)?;
      unit.commit()
    };
    stepped().map_err(|e| format!("the schema's step to version {to}: {e}"))?;
  }
  Ok(())
}
