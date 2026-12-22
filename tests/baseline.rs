//! The schema's starting point (`docs/store.md`): a store with no schema takes the 1.0.0 baseline whole with
//! its three first categories and the steps after it, an install from the last release before 1.0.0 takes
//! those steps with what it holds kept, and one of an older version is refused.

use std::path::Path;

use research_server::store::{Store, schema_version};

use crate::support;

const BASELINE: &str = include_str!("../crates/server/src/baseline.sql");

// Every object of the store as SQLite keeps it, and its user version.
fn shape(path: &Path) -> (i64, Vec<(String, String)>) {
  let conn = rusqlite::Connection::open(path).unwrap();
  let version = conn.query_row("pragma user_version", [], |r| r.get(0)).unwrap();
  let objects = conn
    .prepare("select name, coalesce(sql, '') from sqlite_master where name not like 'sqlite_%' order by type, name")
    .unwrap()
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap();
  (version, objects)
}

// A store at `version` holding the baseline's schema and an item, as an install left it.
fn installed(dir: &Path, version: i64) {
  std::fs::create_dir_all(dir).unwrap();
  rusqlite::Connection::open(dir.join("research.db"))
    .unwrap()
    .execute_batch(&format!(
      "{BASELINE}
       insert into queue (category, key, name, kind, shape, asked, priority, state, found_at, created_at,
         changed_at) values ('it', 'example.org/a', 'A', 'model', 'manual', 1, 0, 'waiting', 1, 1, 1);
       pragma user_version = {version};"
    ))
    .unwrap();
}

// The columns a table of the store at `path` holds.
fn columns(path: &Path, table: &str) -> Vec<String> {
  let conn = rusqlite::Connection::open(path).unwrap();
  let mut statement = conn.prepare(&format!("select name from pragma_table_info('{table}')")).unwrap();
  statement.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

#[test]
fn a_store_with_no_schema_takes_the_baseline_whole_with_its_first_categories() {
  let dir = support::scratch().join("research");
  drop(Store::open(&dir).unwrap());
  let install = support::scratch().join("install");
  installed(&install, 20);
  drop(Store::open(&install).unwrap());

  assert_eq!(schema_version(), 32);
  assert_eq!(shape(&dir.join("research.db")), shape(&install.join("research.db")));
  let queue = columns(&dir.join("research.db"), "queue");
  assert!(
    queue.ends_with(&["owner_account".into(), "owner_unit".into(), "related".into()]),
    "{queue:?}"
  );
  let runs = columns(&dir.join("research.db"), "research_runs");
  assert!(
    runs.ends_with(&[
      "asked_by".into(),
      "related".into(),
      "preset".into(),
      "nodes".into(),
      "language".into()
    ]),
    "{runs:?}"
  );
  for (table, last) in [("categories", "preset"), ("stack", "related")] {
    let owned = columns(&dir.join("research.db"), table);
    assert!(
      owned.contains(&"owner_account".into()) && owned.last().is_some_and(|c| c == last),
      "{table}: {owned:?}"
    );
  }
  let conn = rusqlite::Connection::open(dir.join("research.db")).unwrap();
  let names: String = conn
    .query_row(
      "select group_concat(name, ',') from (select name from categories order by name)",
      [],
      |r| r.get(0),
    )
    .unwrap();
  assert_eq!(names, "economy,it,security");
}

#[test]
fn an_install_at_the_last_release_before_the_baseline_takes_the_steps_after_it_once() {
  let dir = support::scratch().join("research");
  installed(&dir, 20);
  let path = dir.join("research.db");
  drop(Store::open(&dir).unwrap());
  let stepped = shape(&path);

  for _ in 0..2 {
    let store = Store::open(&dir).unwrap();
    assert_eq!(store.version().unwrap(), 32);
    assert!(store.categories().unwrap().is_empty(), "no category is seeded into an install");
    assert_eq!(store.presets().unwrap().len(), 4, "an install is seeded with the four presets, once");
    assert_eq!(store.item_owner(1).unwrap(), None, "an item standing before the step names no owner");
    drop(store);
    assert_eq!(shape(&path), stepped);
    let names: String = rusqlite::Connection::open(&path)
      .unwrap()
      .query_row("select group_concat(name) from queue", [], |r| r.get(0))
      .unwrap();
    assert_eq!(names, "A");
  }
}

#[test]
fn a_store_past_the_seeding_step_keeps_what_it_changed_and_gains_the_preset_it_lacks() {
  for (version, lacked, changed, nodes) in [(28, "simple", "troubleshoot", 2), (29, "survey", "default", 4)]
  {
    let dir = support::scratch().join("research");
    installed(&dir, 20);
    drop(Store::open(&dir).unwrap());
    rusqlite::Connection::open(dir.join("research.db"))
      .unwrap()
      .execute_batch(&format!(
        "delete from presets where name = '{lacked}';
         update presets set purpose = 'kept', map = '{{\"nodes\":[],\"links\":[]}}' where name = '{changed}';
         drop table owned_presets; drop table owned_preset_defaults; drop table owned_preset_rooms;
         drop table followed_owners;
         pragma user_version = {version};"
      ))
      .unwrap();

    let store = Store::open(&dir).unwrap();
    assert_eq!(store.version().unwrap(), 32);
    let kept = store.preset(changed).unwrap();
    assert_eq!((kept.purpose.as_str(), kept.map.nodes.len(), kept.map.links.len()), ("kept", 0, 0));
    assert_eq!(
      store.preset(lacked).unwrap().map.nodes.len(),
      nodes,
      "the preset the store lacked is seeded"
    );
  }
}

#[test]
fn an_install_short_of_the_last_release_before_the_baseline_is_refused() {
  let dir = support::scratch().join("research");
  installed(&dir, 19);
  let path = dir.join("research.db");
  let before = shape(&path);

  let refused = Store::open(&dir).err().expect("an older store is refused");
  assert!(refused.contains("version 19"), "{refused}");
  assert_eq!(shape(&path), before);
}
