//! The daemon's store: the categories and their recipients, the sources, the candidates seen, the queue, the
//! tries, the reports, the facts and the stack, the arbiter demands held, the node presets, and the runner's
//! research runs, their log, what they hold of agency and the research settings, in SQLite under the data root
//! (`docs/store.md`).

use std::path::Path;
use std::sync::{Arc, Mutex};

use bmo_research_client::{
  CalendarTarget, Category, CategoryChange, CategoryShape, CategoryState, DaemonState, Fact, Filter, Item,
  ItemState, NewCategory, NewSource, NewStackRow, Origin, OriginKind, Owner, Page, Preset, PresetMap,
  PresetPut, Recipient, RecipientKind, ResearchLogLine, ResearchRunState, ResearchRunView, Run, Running,
  Shape, Source, SourceChange, StackRow,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::relations::Object;
use crate::sources::{Candidate, ItemKind};
use crate::translation::Rendering;

/// The 1.0.0 baseline's schema version, kept in the store's own `user_version`, which `baseline.sql` makes
/// whole (`docs/store.md`). An install from the last release before 1.0.0 holds this version already.
const BASELINE: i64 = 20;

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
/// paired with it (`docs/store.md`).
const STEPS: &[&str] = &[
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
];

/// The versions whose steps seed the presets, each only where the store holds none of that name.
const PRESETS_VERSIONS: [i64; 2] = [29, 30];

/// The preset a research is mapped by where none is named, which is never removed.
pub const DEFAULT_PRESET: &str = "default";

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

/// A page's one check (`docs/store.md`, `page_checks`): what it wrote, the indices of its fixes applied or
/// left out, and the languages whose narration it had made again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageCheck {
  pub answer: String,
  pub applied: Vec<usize>,
  pub remade: Vec<String>,
}

/// What an ask says of where it came from: the words it was made with, and for a follow-up, the earlier
/// research it follows from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
  pub because: Option<String>,
  pub parent: Option<Parent>,
  /// The account or the unit it is asked for; none where it names neither.
  pub owner: Option<Owner>,
}

/// The earlier research a follow-up follows from: its item where one filed it, its document, and that
/// document's title and live link.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parent {
  pub item_id: Option<i64>,
  pub document_id: Option<i64>,
  pub title: Option<String>,
  pub share_url: Option<String>,
}

/// The schema version this binary holds.
pub fn schema_version() -> i64 {
  BASELINE + STEPS.len() as i64
}

/// The owner two columns name, the account's where it is named, else the unit's; none where they name nobody.
fn owner_of(account: Option<i64>, unit: Option<i64>) -> Option<Owner> {
  account.map(Owner::Account).or(unit.map(Owner::Unit))
}

/// The two columns an owner is kept in: its account and its unit, at most one of them named.
fn owner_columns(owner: Option<Owner>) -> (Option<i64>, Option<i64>) {
  match owner {
    Some(Owner::Account(account)) => (Some(account), None),
    Some(Owner::Unit(unit)) => (None, Some(unit)),
    None => (None, None),
  }
}

pub fn now_ms() -> i64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map(|d| d.as_millis() as i64)
    .unwrap_or(0)
}

const CATEGORY_COLUMNS: &str =
  "name, purpose, shape, cadence_minutes, gather_minutes, provider, model, state, state_at,
  created_at, instruction, calendar_realm, calendar_id, preset";

const ITEM_COLUMNS: &str =
  "id, category, key, name, maker, address, kind, shape, source_id, asked, priority,
  state, tries, retry_at, run_id, document_id, title, description, share_url, fit, touches, plan,
  job_item_id, error, found_at, created_at, changed_at,
  coalesce((select pages.languages from pages where pages.document_id = queue.document_id), '[]'),
  coalesce((select pages.narrations from pages where pages.document_id = queue.document_id), '[]'),
  coalesce((select pages.pending from pages where pages.document_id = queue.document_id), '[]'),
  (select pages.pending_retry_at from pages where pages.document_id = queue.document_id),
  origin, because, parent_item_id, parent_document_id, parent_title, parent_share_url,
  (select sources.kind || ' (' || coalesce(sources.query, sources.address) || ')' from sources
    where sources.id = queue.source_id), repair_item_id, error_at";

const SOURCE_COLUMNS: &str =
  "id, category, kind, address, query, require, exclude, every_minutes, item_limit,
  failure_count, last_error, read_at, created_at, changed_at, scan_count, last_yield, last_taken, pattern, strategy";

const RUN_COLUMNS: &str =
  "id, category, item_id, item_ids, try, run_id, state, outcome, error, started_at, ended_at";

const RECIPIENT_COLUMNS: &str = "id, category, kind, room_id, agent_name, origin, added_at";

/// Why a change of the store was refused: nothing stood at the key, the state or a key did not allow it, or
/// the store failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
  NotFound(String),
  Conflict(String),
  Failed(String),
}

impl From<rusqlite::Error> for Refusal {
  fn from(e: rusqlite::Error) -> Self {
    Refusal::Failed(e.to_string())
  }
}

impl std::fmt::Display for Refusal {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Refusal::NotFound(why) | Refusal::Conflict(why) | Refusal::Failed(why) => f.write_str(why),
    }
  }
}

/// What a reading that succeeded turned up: the candidates the filter let through, and those kept as new.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Yield {
  pub candidates: i64,
  pub taken: i64,
}

/// What a finished try leaves on an item.
#[derive(Debug, Clone, Default)]
pub struct Filed {
  pub document_id: i64,
  pub title: String,
  pub description: Option<String>,
  pub share_url: String,
  pub fit: bool,
  pub touches: Option<String>,
  pub plan: Option<String>,
}

/// How a document's page stands (`docs/store.md`, `pages`): the languages and narrations it holds, Korean
/// first, what it was last found lacking, the Korean sides and narrations asked, and when what it lacks is
/// asked again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageState {
  pub languages: Vec<String>,
  pub narrations: Vec<String>,
  pub pending: Vec<String>,
  pub translation_tries: i64,
  pub narration_tries: i64,
  pub retry_at: Option<i64>,
}

/// A research run as the runner opens it.
#[derive(Debug, Clone)]
pub struct NewResearchRun<'a> {
  pub key: &'a str,
  pub line: &'a str,
  pub query: &'a str,
  /// The language a room's research is written and narrated in, `ko` or `en`; none where the question's
  /// script decides it.
  pub language: Option<&'a str>,
  pub asker: Option<&'a str>,
  /// The supervisor whose turn asked it; none for a research no supervisor asked.
  pub asked_by: Option<&'a str>,
  pub options: Option<&'a str>,
  pub room_id: Option<i64>,
  pub provider: &'a str,
  pub model: &'a str,
  pub branches_allowed: i64,
  pub tells: bool,
  /// The account or the unit it is asked for; none where it names neither.
  pub owner: Option<Owner>,
  /// The preset its mind map is made from; none for a run with no map.
  pub preset: Option<&'a str>,
  /// The nodes and links it was asked with, kept as they stand now.
  pub nodes: Option<&'a PresetMap>,
}

/// A research run's row, whole (`docs/store.md`, `research_runs`).
#[derive(Debug, Clone)]
pub struct ResearchRunRow {
  pub id: i64,
  pub key: String,
  pub line: String,
  pub query: String,
  /// The language a room's research is written and narrated in, `ko` or `en`; none where the question's
  /// script decides it.
  pub language: Option<String>,
  pub asker: Option<String>,
  /// The supervisor whose turn asked it; none for a research no supervisor asked.
  pub asked_by: Option<String>,
  pub options: Option<String>,
  pub room_id: Option<i64>,
  pub provider: String,
  pub model: String,
  pub state: ResearchRunState,
  pub outcome: Option<String>,
  pub error: Option<String>,
  pub started_at: i64,
  pub finished_at: Option<i64>,
  pub branches_allowed: i64,
  pub branches: i64,
  pub record: serde_json::Value,
  pub tells: bool,
  pub turns: Vec<String>,
  pub written: Option<String>,
  pub document_id: Option<i64>,
  pub title: Option<String>,
  pub description: Option<String>,
  pub link: Option<String>,
  /// The run whose result it continues from, or none.
  pub continues: Option<i64>,
  /// The rounds and node passes that answered, in the order they were asked.
  pub answered: Vec<String>,
  /// The languages whose narration its document plays, from its document's page.
  pub narrations: Vec<String>,
  /// What its document still lacks, from its document's page.
  pub pending: Vec<String>,
  /// The account or the unit it is asked for; none where it names neither.
  pub owner: Option<Owner>,
  /// The preset its mind map is made from; none for a run with no map.
  pub preset: Option<String>,
  /// The nodes and links it was asked with.
  pub nodes: Option<PresetMap>,
}

impl ResearchRunRow {
  /// The run as its route answers it.
  pub fn view(&self) -> ResearchRunView {
    ResearchRunView {
      run_id: self.id,
      key: self.key.clone(),
      query: self.query.clone(),
      asker: self.asker.clone(),
      asked_by: self.asked_by.clone(),
      room_id: self.room_id,
      provider: self.provider.clone(),
      model: self.model.clone(),
      state: self.state,
      outcome: self.outcome.clone(),
      started_at: self.started_at,
      finished_at: self.finished_at,
      document_id: self.document_id,
      link: self.link.clone(),
      error: self.error.clone(),
      branches: self.branches,
      turns: self.turns.clone(),
      narrations: self.narrations.clone(),
      pending: self.pending.clone(),
    }
  }
}

/// The document a closing run filed: its id, its head and its share link.
#[derive(Debug, Clone, Default)]
pub struct RunDocument {
  pub id: i64,
  pub title: String,
  pub description: Option<String>,
  pub link: String,
}

const RESEARCH_RUN_COLUMNS: &str = "id, key, line, query, asker, options, room_id, provider, model, state,
  outcome, error, started_at, finished_at, branches_allowed, branches, record, tells, turns, written,
  document_id, title, description, link, continues, answered,
  coalesce((select pages.narrations from pages where pages.document_id = research_runs.document_id), '[]'),
  coalesce((select pages.pending from pages where pages.document_id = research_runs.document_id), '[]'),
  owner_account, owner_unit, asked_by, preset, nodes, language";

/// The shape an item of a category is asked in: the category's, and in a `manual-or-investigation`
/// category the one its item kind takes.
pub fn item_shape(category: CategoryShape, kind: Option<ItemKind>) -> Shape {
  match category {
    CategoryShape::ManualOrInvestigation => kind.map(ItemKind::shape).unwrap_or(Shape::Manual),
    CategoryShape::Advisory => Shape::Advisory,
    CategoryShape::Brief => Shape::Brief,
    CategoryShape::Topic => Shape::Topic,
  }
}

#[derive(Clone)]
pub struct Store {
  conn: Arc<Mutex<Connection>>,
}

impl Store {
  /// The store in `dir`, its schema laid where it has none and refused where it is not this binary's.
  pub fn open(dir: &Path) -> Result<Store, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let conn = Connection::open(dir.join("research.db")).map_err(|e| e.to_string())?;
    conn.execute_batch("pragma journal_mode=wal;").map_err(|e| e.to_string())?;
    conn.busy_handler(Some(wait_for_the_lock)).map_err(|e| e.to_string())?;
    migrate(&conn)?;
    Ok(Store {
      conn: Arc::new(Mutex::new(conn)),
    })
  }

  fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
    self.conn.lock().unwrap_or_else(|e| e.into_inner())
  }

  pub fn version(&self) -> Result<i64, String> {
    self
      .lock()
      .query_row("pragma user_version", [], |r| r.get(0))
      .map_err(|e| e.to_string())
  }

  // The categories.

  pub fn categories(&self) -> Result<Vec<Category>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!("select {CATEGORY_COLUMNS} from categories order by name"))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_category)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The categories that name an owner, the only ones the scan reads and the pull takes items of: work for a
  /// category no account or unit owns is nobody's to do.
  pub fn owned_categories(&self) -> Result<Vec<Category>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {CATEGORY_COLUMNS} from categories
         where owner_account is not null or owner_unit is not null order by name"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_category)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The categories `owner` owns that hold no recipient, which `bmo-research own` gives their owner's room.
  pub fn bare_categories_of(&self, owner: Owner) -> Result<Vec<String>, String> {
    let (account, unit) = owner_columns(Some(owner));
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select name from categories
         where owner_account is ?1 and owner_unit is ?2
           and not exists (select 1 from recipients where category = name)
         order by name",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![account, unit], |r| r.get(0))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The owner a category names, or none.
  pub fn category_owner(&self, name: &str) -> Result<Option<Owner>, Refusal> {
    let (account, unit) = self
      .lock()
      .query_row("select owner_account, owner_unit from categories where name = ?1", params![name], |r| {
        Ok((r.get(0)?, r.get(1)?))
      })
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no category {name}")))?;
    Ok(owner_of(account, unit))
  }

  pub fn category(&self, name: &str) -> Result<Category, Refusal> {
    self
      .lock()
      .query_row(
        &format!("select {CATEGORY_COLUMNS} from categories where name = ?1"),
        params![name],
        read_category,
      )
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no category {name}")))
  }

  /// A category added for its owner.
  pub fn add_category(&self, new: &NewCategory, owner: Owner) -> Result<Category, Refusal> {
    let gather = new.shape.gathers().then(|| new.gather_minutes.unwrap_or(1440));
    let topic = new.shape == CategoryShape::Topic;
    let calendar = new.calendar.as_ref().filter(|_| topic);
    let (owner_account, owner_unit) = owner_columns(Some(owner));
    let n = self.lock().execute(
      "insert or ignore into categories (name, purpose, shape, cadence_minutes, gather_minutes, provider, model,
         created_at, instruction, calendar_realm, calendar_id, owner_account, owner_unit, preset)
         values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
      params![
        new.name,
        new.purpose,
        new.shape.as_str(),
        new.cadence_minutes.unwrap_or(60),
        gather,
        new.provider.clone().filter(|p| !p.is_empty()),
        new.model.clone().filter(|m| !m.is_empty()),
        now_ms(),
        new.instruction.clone().filter(|_| topic),
        calendar.map(|calendar| calendar.realm.clone()),
        calendar.map(|calendar| calendar.calendar_id.clone()),
        owner_account,
        owner_unit,
        new.preset.clone().filter(|p| !p.is_empty())
      ],
    )?;
    if n == 0 {
      return Err(Refusal::Conflict(format!("a category {} already stands", new.name)));
    }
    self.category(&new.name)
  }

  pub fn change_category(&self, name: &str, change: &CategoryChange) -> Result<Category, Refusal> {
    let mut category = self.category(name)?;
    if let Some(purpose) = &change.purpose {
      category.purpose = purpose.clone();
    }
    if let Some(cadence) = change.cadence_minutes {
      category.cadence_minutes = cadence;
    }
    if let Some(gather) = change.gather_minutes {
      category.gather_minutes = Some(gather);
    }
    if let Some(provider) = &change.provider {
      category.provider = Some(provider.clone()).filter(|p| !p.is_empty());
    }
    if let Some(model) = &change.model {
      category.model = Some(model.clone()).filter(|m| !m.is_empty());
    }
    if let Some(instruction) = &change.instruction {
      category.instruction = Some(instruction.clone());
    }
    if let Some(calendar) = &change.calendar {
      category.calendar = calendar.clone();
    }
    if let Some(preset) = &change.preset {
      category.preset = Some(preset.clone()).filter(|p| !p.is_empty());
    }
    self.lock().execute(
      "update categories set purpose = ?2, cadence_minutes = ?3, gather_minutes = ?4, provider = ?5, model = ?6,
         instruction = ?7, calendar_realm = ?8, calendar_id = ?9, preset = ?10
         where name = ?1",
      params![
        name,
        category.purpose,
        category.cadence_minutes,
        category.gather_minutes,
        category.provider,
        category.model,
        category.instruction,
        category.calendar.as_ref().map(|calendar| calendar.realm.clone()),
        category.calendar.as_ref().map(|calendar| calendar.calendar_id.clone()),
        category.preset
      ],
    )?;
    self.category(name)
  }

  /// A category taken away with its recipients, where no source and no waiting, running or stuck item names
  /// it.
  /// Whether a category may be removed: refused where it does not stand, or still has sources or items under
  /// way.
  pub fn removable_category(&self, name: &str) -> Result<(), Refusal> {
    self.category(name)?;
    let named: i64 = self.lock().query_row(
      "select (select count(*) from sources where category = ?1)
            + (select count(*) from queue where category = ?1 and state in ('waiting', 'running', 'stuck'))",
      params![name],
      |r| r.get(0),
    )?;
    if named > 0 {
      return Err(Refusal::Conflict(format!("category {name} still has sources or items under way")));
    }
    Ok(())
  }

  pub fn remove_category(&self, name: &str) -> Result<(), Refusal> {
    self.category(name)?;
    let mut conn = self.lock();
    let tx = conn.transaction()?;
    let named: i64 = tx.query_row(
      "select (select count(*) from sources where category = ?1)
            + (select count(*) from queue where category = ?1 and state in ('waiting', 'running', 'stuck'))",
      params![name],
      |r| r.get(0),
    )?;
    if named > 0 {
      return Err(Refusal::Conflict(format!("category {name} still has sources or items under way")));
    }
    tx.execute("delete from recipients where category = ?1", params![name])?;
    tx.execute("delete from categories where name = ?1", params![name])?;
    tx.commit()?;
    Ok(())
  }

  /// A change of state, for each category named.
  pub fn set_running(&self, categories: &[String], state: Running) -> Result<(), Refusal> {
    let mut conn = self.lock();
    let tx = conn.transaction()?;
    for name in categories {
      tx.execute(
        "update categories set state = ?2, state_at = ?3 where name = ?1",
        params![name, state.as_str(), now_ms()],
      )?;
    }
    tx.commit()?;
    Ok(())
  }

  /// The state of the categories named, in the order they stand.
  pub fn daemon_state(&self, named: &[String]) -> Result<DaemonState, String> {
    let categories: Vec<Category> = self
      .categories()?
      .into_iter()
      .filter(|category| named.contains(&category.name))
      .collect();
    let conn = self.lock();
    let count = |category: &str, state: &str| -> Result<i64, String> {
      conn
        .query_row(
          "select count(*) from queue where category = ?1 and state = ?2",
          params![category, state],
          |r| r.get(0),
        )
        .map_err(|e| e.to_string())
    };
    let mut states = Vec::new();
    for c in &categories {
      states.push(CategoryState {
        category_name: c.name.clone(),
        state: c.state,
        waiting_count: count(&c.name, "waiting")?,
        running_count: count(&c.name, "running")?,
        finishing_count: count(&c.name, "finishing")?,
        stuck_count: count(&c.name, "stuck")?,
      });
    }
    let stopped = !categories.is_empty() && categories.iter().all(|c| c.state == Running::Stopped);
    Ok(DaemonState {
      state: if stopped { Running::Stopped } else { Running::Running },
      changed_at: categories.iter().filter_map(|c| c.state_at).max(),
      categories: states,
      holds: Vec::new(),
    })
  }

  // The recipients.

  pub fn recipients(&self, category: &str) -> Result<Vec<Recipient>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {RECIPIENT_COLUMNS} from recipients where category = ?1
         order by case origin when 'owner' then 0 else 1 end, id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![category], read_recipient)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  pub fn add_recipient(
    &self,
    category: &str,
    kind: RecipientKind,
    room_id: Option<i64>,
    agent_name: Option<&str>,
    origin: &str,
  ) -> Result<Recipient, Refusal> {
    self.category(category)?;
    let conn = self.lock();
    let n = conn.execute(
      "insert or ignore into recipients (category, kind, room_id, agent_name, origin, added_at)
       values (?1, ?2, ?3, ?4, ?5, ?6)",
      params![category, kind.as_str(), room_id, agent_name, origin, now_ms()],
    )?;
    if n == 0 {
      return Err(Refusal::Conflict(format!("category {category} already holds this recipient")));
    }
    let id = conn.last_insert_rowid();
    conn
      .query_row(
        &format!("select {RECIPIENT_COLUMNS} from recipients where id = ?1"),
        params![id],
        read_recipient,
      )
      .map_err(Refusal::from)
  }

  pub fn remove_recipient(&self, category: &str, id: i64) -> Result<(), Refusal> {
    let n = self
      .lock()
      .execute("delete from recipients where id = ?1 and category = ?2", params![id, category])?;
    if n == 0 {
      Err(Refusal::NotFound(format!("no recipient {id} of {category}")))
    } else {
      Ok(())
    }
  }

  // The sources.

  pub fn add_source(&self, new: &NewSource, address: &str, limit: i64) -> Result<Source, Refusal> {
    self.category(&new.category_name)?;
    let now = now_ms();
    let filter = new.filter.clone().unwrap_or_default();
    let conn = self.lock();
    conn.execute(
      "insert into sources (category, kind, address, query, require, exclude, every_minutes, item_limit,
         created_at, changed_at, pattern, strategy) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10, ?11)",
      params![
        new.category_name,
        new.kind,
        address,
        new.query,
        words_json(&filter.require),
        words_json(&filter.exclude),
        new.every_minutes,
        limit,
        now,
        new.pattern,
        new.strategy
      ],
    )?;
    let id = conn.last_insert_rowid();
    drop(conn);
    self.source(id)
  }

  pub fn source(&self, id: i64) -> Result<Source, Refusal> {
    self
      .lock()
      .query_row(&format!("select {SOURCE_COLUMNS} from sources where id = ?1"), params![id], read_source)
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no source {id}")))
  }

  pub fn sources(
    &self,
    category: Option<&str>,
    after: Option<i64>,
    limit: i64,
  ) -> Result<Page<Source>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {SOURCE_COLUMNS} from sources where id > ?1 and (?2 is null or category = ?2) order by id limit ?3"
      ))
      .map_err(|e| e.to_string())?;
    let rows = stmt
      .query_map(params![after.unwrap_or(i64::MIN), category, limit + 1], read_source)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    Ok(page(rows, limit))
  }

  /// The sources of the categories named, continued past `after`.
  pub fn sources_in(
    &self,
    categories: &[String],
    after: Option<i64>,
    limit: i64,
  ) -> Result<Page<Source>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {SOURCE_COLUMNS} from sources
         where id > ?1 and category in (select value from json_each(?2)) order by id limit ?3"
      ))
      .map_err(|e| e.to_string())?;
    let named = serde_json::to_string(categories).unwrap_or_else(|_| "[]".into());
    let rows = stmt
      .query_map(params![after.unwrap_or(i64::MIN), named, limit + 1], read_source)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    Ok(page(rows, limit))
  }

  /// Every source of a category, for the scan.
  pub fn category_sources(&self, category: &str) -> Result<Vec<Source>, String> {
    Ok(self.sources(Some(category), None, i64::MAX - 1)?.items)
  }

  pub fn change_source(&self, id: i64, change: &SourceChange) -> Result<Source, Refusal> {
    let mut source = self.source(id)?;
    if let Some(address) = &change.address {
      source.address = address.clone();
    }
    if let Some(query) = &change.query {
      source.query = Some(query.clone());
    }
    if let Some(pattern) = &change.pattern {
      source.pattern = Some(pattern.clone());
    }
    if let Some(strategy) = &change.strategy {
      source.strategy = Some(strategy.clone());
    }
    if let Some(filter) = &change.filter {
      source.filter = filter.clone();
    }
    if let Some(every) = change.every_minutes {
      source.every_minutes = Some(every);
    }
    if let Some(limit) = change.limit {
      source.limit = limit;
    }
    self.lock().execute(
      "update sources set address = ?2, query = ?3, require = ?4, exclude = ?5, every_minutes = ?6,
         item_limit = ?7, changed_at = ?8, pattern = ?9, strategy = ?10 where id = ?1",
      params![
        id,
        source.address,
        source.query,
        words_json(&source.filter.require),
        words_json(&source.filter.exclude),
        source.every_minutes,
        source.limit,
        now_ms(),
        source.pattern,
        source.strategy
      ],
    )?;
    self.source(id)
  }

  pub fn remove_source(&self, id: i64) -> Result<(), Refusal> {
    let n = self.lock().execute("delete from sources where id = ?1", params![id])?;
    if n == 0 { Err(Refusal::NotFound(format!("no source {id}"))) } else { Ok(()) }
  }

  /// A reading's end: the time it was read and the reading counted; what it turned up and kept, and the
  /// failure count set back, or its failure counted and what the last reading that succeeded left kept.
  pub fn source_read(&self, id: i64, reading: Result<Yield, &str>) -> Result<(), String> {
    let now = now_ms();
    let conn = self.lock();
    match reading {
      Ok(found) => conn.execute(
        "update sources set read_at = ?2, scan_count = scan_count + 1, last_yield = ?3, last_taken = ?4,
           failure_count = 0, last_error = null where id = ?1",
        params![id, now, found.candidates, found.taken],
      ),
      Err(why) => conn.execute(
        "update sources set read_at = ?2, scan_count = scan_count + 1, failure_count = failure_count + 1,
           last_error = ?3 where id = ?1",
        params![id, now, why],
      ),
    }
    .map_err(|e| e.to_string())?;
    Ok(())
  }

  // The candidates seen.

  pub fn is_seen(&self, key: &str) -> Result<bool, String> {
    self
      .lock()
      .query_row("select 1 from seen where key = ?1", params![key], |_| Ok(()))
      .optional()
      .map(|r| r.is_some())
      .map_err(|e| e.to_string())
  }

  /// Keeps a candidate as seen, `unqueued` or `archived`; a key already seen is left as it stands. Answers
  /// whether a row was made.
  pub fn keep_seen(
    &self,
    candidate: &Candidate,
    category: &str,
    source_id: Option<i64>,
    archived: bool,
  ) -> Result<bool, String> {
    let made = self
      .lock()
      .execute(
        "insert or ignore into seen (key, category, name, maker, address, kind, published_at, source_id, state,
           found_at) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
          candidate.key(),
          category,
          candidate.name,
          candidate.maker,
          candidate.address,
          candidate.kind.as_str(),
          candidate.published_at,
          source_id,
          if archived { "archived" } else { "unqueued" },
          now_ms()
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(made > 0)
  }

  /// The state a seen row stands in, where one stands for the key.
  pub fn seen_state(&self, key: &str) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row("select state from seen where key = ?1", params![key], |r| r.get(0))
      .optional()
      .map_err(|e| e.to_string())
  }

  /// Every unqueued seen row of a category queued, oldest found first, the queue holding no cap; answers the
  /// items made.
  pub fn fill(&self, category: &Category) -> Result<Vec<i64>, String> {
    self.fill_with(category, None).map(|(made, _)| made)
  }

  /// The same, judged against the platform's age floor: an advisory whose fixed builds predate the oldest
  /// recorded component is marked `stale` and never queued, and its name is answered so the pass can say it.
  /// A floor that does not stand, or an advisory with no date, skips nothing.
  pub fn fill_with(
    &self,
    category: &Category,
    floor: Option<&crate::stack::AgeFloor>,
  ) -> Result<(Vec<i64>, Vec<String>), String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let made = take_unqueued(&tx, category, floor).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(made)
  }

  // The queue.

  /// An ask queued at once, above every item the scan took in, naming no words and no parent; refused where an
  /// item of its key still waits or runs.
  pub fn ask(
    &self,
    category: &str,
    key: &str,
    name: &str,
    address: &str,
    shape: Shape,
  ) -> Result<Item, Refusal> {
    self.ask_from(category, key, name, address, shape, &Asked::default())
  }

  /// The earlier research a follow-up follows from, read as it stands now: a named item's document, title (its
  /// name where it has none) and live link; a named document's from the item that filed it, else from the
  /// research run that filed it, else its number alone. An item that does not stand, or has filed no document
  /// yet, is refused. Answers with it the item or research run it was read from, whose reach the caller is
  /// asked for before a follow-up carries it.
  pub fn parent(
    &self,
    item: Option<i64>,
    document: Option<i64>,
  ) -> Result<(Parent, Option<Object>), Refusal> {
    let of_item = |item: Item| Parent {
      item_id: Some(item.id),
      document_id: item.document_id,
      title: item.title.clone().filter(|t| !t.trim().is_empty()).or(Some(item.name.clone())),
      share_url: item.share_url.clone(),
    };
    if let Some(id) = item {
      let item = self.item(id)?;
      if item.document_id.is_none() {
        return Err(Refusal::Conflict(format!("item {id} has filed no document yet")));
      }
      return Ok((of_item(item), Some(Object::Item(id))));
    }
    let Some(document) = document else {
      return Ok((Parent::default(), None));
    };
    let filer: Option<i64> = self
      .lock()
      .query_row(
        "select id from queue where document_id = ?1 order by id desc limit 1",
        params![document],
        |r| r.get(0),
      )
      .optional()?;
    if let Some(id) = filer {
      return Ok((of_item(self.item(id)?), Some(Object::Item(id))));
    }
    type RunRow = (i64, Option<String>, Option<String>);
    let run: Option<RunRow> = self
      .lock()
      .query_row(
        "select id, title, link from research_runs where document_id = ?1 order by id desc limit 1",
        params![document],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
      )
      .optional()?;
    let (filer, title, share_url) = match run {
      Some((id, title, link)) => (Some(Object::Run(id)), title, link),
      None => (None, None, None),
    };
    let parent = Parent {
      item_id: None,
      document_id: Some(document),
      title: title.filter(|t| !t.trim().is_empty()),
      share_url,
    };
    Ok((parent, filer))
  }

  /// An ask queued at once, above every item the scan took in, with the words it was made with and, for a
  /// follow-up, the earlier research it follows from; refused where an item of its key still waits or runs.
  /// An ask naming no owner is its category's owner's, as an item the scan took in is.
  pub fn ask_from(
    &self,
    category: &str,
    key: &str,
    name: &str,
    address: &str,
    shape: Shape,
    asked: &Asked,
  ) -> Result<Item, Refusal> {
    let now = now_ms();
    let parent = asked.parent.clone().unwrap_or_default();
    let origin = if asked.parent.is_some() { OriginKind::FollowUp } else { OriginKind::Asked };
    let mut conn = self.lock();
    let tx = conn.transaction()?;
    let (owner_account, owner_unit) = match asked.owner {
      Some(owner) => owner_columns(Some(owner)),
      None => tx
        .query_row(
          "select owner_account, owner_unit from categories where name = ?1",
          params![category],
          |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((None, None)),
    };
    let standing: Option<i64> = tx
      .query_row(
        "select id from queue where key = ?1 and state in ('waiting', 'running', 'stuck') limit 1",
        params![key],
        |r| r.get(0),
      )
      .optional()?;
    if let Some(id) = standing {
      return Err(Refusal::Conflict(format!("item {id} already stands for {key}")));
    }
    tx.execute(
      "insert into queue (category, key, name, address, kind, shape, asked, priority, state, found_at,
         created_at, changed_at, origin, because, parent_item_id, parent_document_id, parent_title,
         parent_share_url, owner_account, owner_unit)
       values (?1, ?2, ?3, ?4, 'asked', ?5, 1, 1, 'waiting', ?6, ?6, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
      params![
        category,
        key,
        name,
        address,
        shape.as_str(),
        now,
        origin.as_str(),
        asked.because,
        parent.item_id,
        parent.document_id,
        parent.title,
        parent.share_url,
        owner_account,
        owner_unit
      ],
    )?;
    let id = tx.last_insert_rowid();
    tx.execute(
      "insert into seen (key, category, name, address, kind, state, item_id, found_at)
       values (?1, ?2, ?3, ?4, 'asked', 'queued', ?5, ?6)
       on conflict (key) do update set state = 'queued', item_id = ?5",
      params![key, category, name, address, id, now],
    )?;
    tx.commit()?;
    drop(conn);
    self.item(id)
  }

  pub fn item(&self, id: i64) -> Result<Item, Refusal> {
    self
      .lock()
      .query_row(&format!("select {ITEM_COLUMNS} from queue where id = ?1"), params![id], read_item)
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no item {id}")))
  }

  /// The items in the queue's order: the running ones, the waiting and stuck ones in their category's order,
  /// then the rest newest first; narrowed to a category and to `states` where named, continued past `after`.
  pub fn queue(
    &self,
    category: Option<&str>,
    states: &[ItemState],
    after: Option<i64>,
    limit: i64,
  ) -> Result<Page<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where ?1 is null or category = ?1 order by
           case state when 'running' then 0 when 'waiting' then 1 when 'stuck' then 1 else 2 end,
           case when state in ('running', 'waiting', 'stuck') then -priority else 0 end,
           case when state in ('running', 'waiting', 'stuck') then found_at else -id end,
           id"
      ))
      .map_err(|e| e.to_string())?;
    let all = stmt
      .query_map(params![category], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    let named: Vec<Item> = all
      .into_iter()
      .filter(|item| states.is_empty() || states.contains(&item.state))
      .collect();
    let start = match after {
      Some(after) => named.iter().position(|item| item.id == after).map(|at| at + 1).unwrap_or(named.len()),
      None => 0,
    };
    Ok(page(named.into_iter().skip(start).collect(), limit))
  }

  /// A category's waiting and stuck items whose retry is due, in its order, at most `limit`; a limit below 0
  /// holds every one.
  pub fn waiting(&self, category: &str, now: i64, limit: i64) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where category = ?1 and state in ('waiting', 'stuck')
           and (retry_at is null or retry_at <= ?2)
         order by priority desc, found_at, id limit ?3"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![category, now, limit], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A category's reports: the items that filed a document and were reported, the whole history an
  /// investigation's brief picks the nearest of (`docs/api.md`, 「The questions」), newest first.
  pub fn reported(&self, category: &str) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where category = ?1 and document_id is not null
           and state in ('reported', 'fit', 'taken')
         order by id desc"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![category], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// When a category's latest try was asked, or none.
  pub fn last_try_at(&self, category: &str) -> Result<Option<i64>, String> {
    self
      .lock()
      .query_row("select max(started_at) from runs where category = ?1", params![category], |r| r.get(0))
      .map_err(|e| e.to_string())
  }

  /// When the latest of a category's tries that filed its document was asked, or none.
  pub fn last_filed_at(&self, category: &str) -> Result<Option<i64>, String> {
    self
      .lock()
      .query_row(
        "select max(started_at) from runs where category = ?1 and state = 'closed'",
        params![category],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())
  }

  /// Whether a category holds a waiting or stuck item whose retry is still to come.
  pub fn retry_ahead(&self, category: &str, now: i64) -> Result<bool, String> {
    self
      .lock()
      .query_row(
        "select exists (select 1 from queue where category = ?1 and state in ('waiting', 'stuck')
           and retry_at is not null and retry_at > ?2)",
        params![category, now],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())
  }

  /// How many of a category's waiting and stuck items have their retry due.
  pub fn due_count(&self, category: &str, now: i64) -> Result<i64, String> {
    self
      .lock()
      .query_row(
        "select count(*) from queue where category = ?1 and state in ('waiting', 'stuck')
           and (retry_at is null or retry_at <= ?2)",
        params![category, now],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())
  }

  /// How many tries are running: each one a place took, its run standing open.
  pub fn running_count(&self) -> Result<i64, String> {
    self
      .lock()
      .query_row("select count(*) from runs where state = 'running'", [], |r| r.get(0))
      .map_err(|e| e.to_string())
  }

  /// Waiting or stuck items taken for one try: each running with its tries counted, and a run row opened
  /// carrying them all. Answers the run's id and the try's number, or none where the first item no longer
  /// waits.
  pub fn start_try(&self, category: &str, items: &[i64]) -> Result<Option<(i64, i64)>, String> {
    let Some(&lead) = items.first() else {
      return Ok(None);
    };
    let now = now_ms();
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut taken = Vec::new();
    for id in items {
      let n = tx
        .execute(
          "update queue set state = 'running', tries = tries + 1, retry_at = null, run_id = null, error = null,
             error_at = null, changed_at = ?2 where id = ?1 and state in ('waiting', 'stuck')",
          params![id, now],
        )
        .map_err(|e| e.to_string())?;
      if n > 0 {
        taken.push(*id);
      }
    }
    if !taken.contains(&lead) {
      return Ok(None);
    }
    let tries: i64 = tx
      .query_row("select tries from queue where id = ?1", params![lead], |r| r.get(0))
      .map_err(|e| e.to_string())?;
    tx.execute(
      "insert into runs (category, item_id, item_ids, try, state, started_at) values (?1, ?2, ?3, ?4, 'running', ?5)",
      params![category, lead, ids_json(&taken), tries, now],
    )
    .map_err(|e| e.to_string())?;
    let run = tx.last_insert_rowid();
    tx.commit().map_err(|e| e.to_string())?;
    Ok(Some((run, tries)))
  }

  /// The ledger run a try's ask was answered with, kept on the try and on its items.
  pub fn keep_run_id(&self, run: i64, run_id: i64) -> Result<(), String> {
    let items = self.run(run).map_err(|e| e.to_string())?.item_ids;
    let conn = self.lock();
    conn
      .execute("update runs set run_id = ?2 where id = ?1", params![run, run_id])
      .map_err(|e| e.to_string())?;
    for id in items {
      conn
        .execute(
          "update queue set run_id = ?2, changed_at = ?3 where id = ?1",
          params![id, run_id, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
  }

  /// The research run the last try before `try_id` that asked one asked for the same lead item, or none.
  pub fn earlier_research_run(&self, item_id: i64, try_id: i64) -> Result<Option<i64>, String> {
    self
      .lock()
      .query_row(
        "select run_id from runs where item_id = ?1 and id < ?2 and run_id is not null order by id desc limit 1",
        params![item_id, try_id],
        |r| r.get(0),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A try's end in its run row.
  pub fn end_run(
    &self,
    run: i64,
    state: &str,
    outcome: Option<&str>,
    error: Option<&str>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update runs set state = ?2, outcome = ?3, error = ?4, ended_at = ?5 where id = ?1",
        params![run, state, outcome, error, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A failed try: its items still running wait again until `retry_at`, `stuck` where its tries passed the
  /// retries. Answers the items it moved, so a dismissed one is left as it stands.
  pub fn fail_try(&self, run: i64, error: &str, retry_at: i64, stuck: bool) -> Result<Vec<i64>, String> {
    let items = self.run(run).map_err(|e| e.to_string())?.item_ids;
    let conn = self.lock();
    let mut moved = Vec::new();
    for id in items {
      let n = conn
        .execute(
          "update queue set state = ?2, retry_at = ?3, error = ?4, error_at = ?5, changed_at = ?5
           where id = ?1 and state = 'running'",
          params![id, if stuck { "stuck" } else { "waiting" }, retry_at, error, now_ms()],
        )
        .map_err(|e| e.to_string())?;
      if n > 0 {
        moved.push(id);
      }
    }
    Ok(moved)
  }

  /// A try that filed its document: the item `finishing` until its document's page is whole. Answers whether
  /// it was still running.
  pub fn file(&self, item_id: i64, filed: &Filed) -> Result<bool, String> {
    let n = self
      .lock()
      .execute(
        "update queue set state = 'finishing', document_id = ?2, title = ?3, description = ?4, share_url = ?5,
           fit = ?6, touches = ?7, plan = ?8, error = null, error_at = null, changed_at = ?9
         where id = ?1 and state = 'running'",
        params![
          item_id,
          filed.document_id,
          filed.title,
          filed.description,
          filed.share_url,
          filed.fit,
          filed.touches,
          filed.plan,
          now_ms()
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(n > 0)
  }

  /// A filed document's page opened (`docs/store.md`, `pages`): finished for `item_id`, or for the run told to
  /// its room that filed it where none is named; holding `languages` and no narration, lacking `pending`, and
  /// asked at `retry_at` where the daemon does not finish it first. A page opened again starts over, its tries
  /// kept.
  pub fn open_page(
    &self,
    document_id: i64,
    item_id: Option<i64>,
    languages: &[String],
    pending: &[String],
    retry_at: Option<i64>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into pages (document_id, item_id, languages, narrations, pending, pending_retry_at)
           values (?1, ?2, ?3, '[]', ?4, ?5)
         on conflict (document_id) do update set item_id = excluded.item_id, languages = excluded.languages,
           narrations = '[]', pending = excluded.pending, pending_retry_at = excluded.pending_retry_at",
        params![document_id, item_id, words_json(languages), words_json(pending), retry_at],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// What a document's page is about to be asked for — its Korean side, a narration, or both — counted, and
  /// its next try set at `retry_at`, so what the daemon never finished is asked again. Answers how it stands.
  pub fn claim_page(
    &self,
    document_id: i64,
    retry_at: i64,
    korean: bool,
    narration: bool,
  ) -> Result<PageState, String> {
    self
      .lock()
      .execute(
        "update pages set translation_tries = translation_tries + ?2, narration_tries = narration_tries + ?3,
           pending_retry_at = ?4 where document_id = ?1",
        params![document_id, korean as i64, narration as i64, retry_at],
      )
      .map_err(|e| e.to_string())?;
    self.page_state(document_id)
  }

  /// How a document's page stands: the languages and narrations it holds, what it was last found lacking, the
  /// tries asked of each, and when what it lacks is asked again; nothing held for a document with no page.
  pub fn page_state(&self, document_id: i64) -> Result<PageState, String> {
    self
      .lock()
      .query_row(
        "select languages, narrations, translation_tries, narration_tries, pending_retry_at, pending from pages
         where document_id = ?1",
        params![document_id],
        |r| {
          Ok(PageState {
            languages: stored_list(r, 0, "pages.languages")?,
            narrations: stored_list(r, 1, "pages.narrations")?,
            pending: stored_list(r, 5, "pages.pending")?,
            translation_tries: r.get(2)?,
            narration_tries: r.get(3)?,
            retry_at: r.get(4)?,
          })
        },
      )
      .optional()
      .map(Option::unwrap_or_default)
      .map_err(|e| e.to_string())
  }

  /// A page's Korean side had: kept, and its document's page holding both languages.
  pub fn keep_rendering(&self, document_id: i64, rendering: &Rendering) -> Result<(), String> {
    let conn = self.lock();
    conn
      .execute(
        "insert or replace into renderings (document_id, title, description, body, created_at)
         values (?1, ?2, ?3, ?4, ?5)",
        params![document_id, rendering.title, rendering.description, rendering.body, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    conn
      .execute(
        "update pages set languages = ?2 where document_id = ?1",
        params![document_id, words_json(&["ko".to_string(), "en".to_string()])],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A page's Korean side set aside (`docs/api.md`, 「The page」): its document's page holding `languages` `en`
  /// alone, `pending` naming `korean` among what it lacks, and its retry wait due at `retry_at`, so the Korean
  /// side is asked again as any pending part.
  pub fn set_aside_korean(&self, document_id: i64, retry_at: i64) -> Result<(), String> {
    let mut pending = self.page_state(document_id)?.pending;
    if !pending.iter().any(|lacks| lacks == "korean") {
      pending.insert(0, "korean".to_string());
    }
    self
      .lock()
      .execute(
        "update pages set languages = ?2, pending = ?3, pending_retry_at = ?4 where document_id = ?1",
        params![document_id, words_json(&["en".to_string()]), words_json(&pending), retry_at],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A page's Korean side as it was kept, or none where it has none.
  pub fn rendering(&self, document_id: i64) -> Result<Option<Rendering>, String> {
    self
      .lock()
      .query_row(
        "select title, description, body from renderings where document_id = ?1",
        params![document_id],
        |r| {
          Ok(Rendering {
            title: r.get(0)?,
            description: r.get(1)?,
            body: r.get(2)?,
          })
        },
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A part of a page's Korean side as it was had, by its English text, or none where it was not.
  pub fn translated_part(&self, document_id: i64, english: &str) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row(
        "select korean from translated_parts where document_id = ?1 and english = ?2",
        params![document_id, english],
        |r| r.get(0),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A part of a page's Korean side had, kept by its English text.
  pub fn keep_translated_part(&self, document_id: i64, english: &str, korean: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or replace into translated_parts (document_id, english, korean) values (?1, ?2, ?3)",
        params![document_id, english, korean],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A text a page holds beside its run's result (`docs/store.md`, `page_texts`), or none.
  pub fn page_text(&self, document_id: i64, name: &str) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row(
        "select text from page_texts where document_id = ?1 and name = ?2",
        params![document_id, name],
        |r| r.get(0),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A text a page holds, kept in place of the one it held.
  pub fn keep_page_text(&self, document_id: i64, name: &str, text: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or replace into page_texts (document_id, name, text) values (?1, ?2, ?3)",
        params![document_id, name, text],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A text a page held, dropped.
  pub fn drop_page_text(&self, document_id: i64, name: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "delete from page_texts where document_id = ?1 and name = ?2",
        params![document_id, name],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A page's one check, or none where it was not had.
  pub fn check(&self, document_id: i64) -> Result<Option<PageCheck>, String> {
    self
      .lock()
      .query_row(
        "select answer, applied, remade from page_checks where document_id = ?1",
        params![document_id],
        |r| {
          Ok(PageCheck {
            answer: r.get(0)?,
            applied: stored_list(r, 1, "page_checks.applied")?,
            remade: stored_list(r, 2, "page_checks.remade")?,
          })
        },
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A page's check kept as it answered, none of its fixes applied; a check kept before stands.
  pub fn keep_check(&self, document_id: i64, answer: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or ignore into page_checks (document_id, answer, checked_at) values (?1, ?2, ?3)",
        params![document_id, answer, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The fixes of a page's check applied or left out so far, and the narrations it had made again.
  pub fn keep_check_applied(
    &self,
    document_id: i64,
    applied: &[usize],
    remade: &[String],
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update page_checks set applied = ?2, remade = ?3 where document_id = ?1",
        params![document_id, serde_json::to_string(applied).unwrap_or_default(), words_json(remade)],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The narrations a document's page plays.
  pub fn keep_narrations(&self, document_id: i64, narrations: &[String]) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update pages set narrations = ?2 where document_id = ?1",
        params![document_id, words_json(narrations)],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// The synthesis kept for a page's narration in `language` and how many characters it was asked to speak,
  /// or none where none is on its way.
  pub fn synthesis(&self, document_id: i64, language: &str) -> Result<Option<(i64, i64)>, String> {
    self
      .lock()
      .query_row(
        "select synthesis_id, characters from syntheses where document_id = ?1 and language = ?2",
        params![document_id, language],
        |r| Ok((r.get(0)?, r.get(1)?)),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// The synthesis just asked for a page's narration in `language`, of a text of `characters`, kept until
  /// its sound is attached.
  pub fn keep_synthesis(
    &self,
    document_id: i64,
    language: &str,
    synthesis_id: i64,
    characters: i64,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or replace into syntheses (document_id, language, synthesis_id, characters, asked_at)
         values (?1, ?2, ?3, ?4, ?5)",
        params![document_id, language, synthesis_id, characters, now_ms()],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A page's narration in `language` no longer on its way: its sound attached, or its synthesis ended
  /// without one.
  pub fn forget_synthesis(&self, document_id: i64, language: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "delete from syntheses where document_id = ?1 and language = ?2",
        params![document_id, language],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// How often a page's narration in `language` was asked anew, after a synthesis that ended without its sound
  /// or a check that rewrote it; none where it never was.
  pub fn narration_renewed(&self, document_id: i64, language: &str) -> Result<i64, String> {
    self
      .lock()
      .query_row(
        "select renewed from narration_asks where document_id = ?1 and language = ?2",
        params![document_id, language],
        |r| r.get(0),
      )
      .optional()
      .map(Option::unwrap_or_default)
      .map_err(|e| e.to_string())
  }

  /// A page's narration in `language` asked anew: its count bumped, so its next synthesis is a new one.
  pub fn renew_narration(&self, document_id: i64, language: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into narration_asks (document_id, language, renewed) values (?1, ?2, 1)
           on conflict (document_id, language) do update set renewed = renewed + 1",
        params![document_id, language],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A page whose document the archive no longer holds closed as failed (`docs/runner.md`, 「The page」): lacking
  /// nothing and never asked again, every item its document was filed for keeping `error`, and one still
  /// `finishing` waiting again until `retry_at`. Answers the items that wait again.
  pub fn close_gone_page(&self, document_id: i64, error: &str, retry_at: i64) -> Result<Vec<i64>, String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_ms();
    tx.execute(
      "insert into pages (document_id, gone_at) values (?1, ?2)
       on conflict (document_id) do update set gone_at = excluded.gone_at, pending = '[]',
         pending_retry_at = null",
      params![document_id, now],
    )
    .map_err(|e| e.to_string())?;
    let waiting: Vec<i64> = {
      let mut stmt = tx
        .prepare("select id from queue where document_id = ?1 and state = 'finishing' order by id")
        .map_err(|e| e.to_string())?;
      stmt
        .query_map(params![document_id], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
    };
    tx.execute(
      "update queue set state = case when state = 'finishing' then 'waiting' else state end,
         retry_at = case when state = 'finishing' then ?3 else retry_at end,
         error = ?2, error_at = ?4, changed_at = ?4
       where document_id = ?1",
      params![document_id, error, retry_at, now],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(waiting)
  }

  /// What a document's page still lacks, and when it is asked again, or none where it lacks nothing.
  pub fn pend_page(
    &self,
    document_id: i64,
    pending: &[String],
    retry_at: Option<i64>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update pages set pending = ?2, pending_retry_at = ?3 where document_id = ?1",
        params![document_id, words_json(pending), retry_at],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A whole page's report about to be told: every item its document was filed for that stands
  /// `finishing` is `reported`, or `fit` where its document asks the owner's word. Answers whether `item_id`
  /// was among them, so a report is told once and a dismissed item's not at all.
  pub fn finished(&self, item_id: i64, document_id: i64) -> Result<bool, String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let finishing: bool = tx
      .query_row(
        "select exists (select 1 from queue where id = ?1 and state = 'finishing')",
        params![item_id],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())?;
    tx.execute(
      "update queue set state = case when fit then 'fit' else 'reported' end, changed_at = ?2
       where document_id = ?1 and state = 'finishing'",
      params![document_id, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(finishing)
  }

  /// The items whose document's page has a pending part due and is finished for them, while they stand
  /// finishing, reported, fit or taken.
  pub fn pages_due(&self, now: i64) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where state in ('finishing', 'reported', 'fit', 'taken')
           and exists (select 1 from pages where pages.document_id = queue.document_id
             and pages.item_id = queue.id and pages.gone_at is null
             and pages.pending_retry_at is not null and pages.pending_retry_at <= ?1)
           order by (select pages.pending_retry_at from pages where pages.document_id = queue.document_id), id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![now], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The runs told to their room whose document's page has a pending part due (`docs/runner.md`, 「The
  /// narration's sound」), whatever their outcome.
  pub fn run_pages_due(&self, now: i64) -> Result<Vec<ResearchRunRow>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {RESEARCH_RUN_COLUMNS} from research_runs where tells = 1 and state = 'closed'
           and exists (select 1 from pages where pages.document_id = research_runs.document_id
             and pages.item_id is null and pages.gone_at is null
             and pages.pending_retry_at is not null and pages.pending_retry_at <= ?1)
           order by id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![now], read_research_run)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// Every item holding a page, for the item its document's run was asked for, in the order of the documents.
  pub fn filed_pages(&self) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where document_id is not null and run_id is not null
           and exists (select 1 from runs where runs.run_id = queue.run_id and runs.item_id = queue.id)
           and not exists (select 1 from pages where pages.document_id = queue.document_id
             and pages.gone_at is not null)
           order by document_id, id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The tries left running, for a daemon taking them up again.
  pub fn open_runs(&self) -> Result<Vec<Run>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!("select {RUN_COLUMNS} from runs where state = 'running' order by id"))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_run)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A try that is not counted — an interrupted one, or one a stopped daemon never asked: ended in the state
  /// given, and its items put back as they stood, to be asked at once with the try taken off their count:
  /// `stuck` where their tries still pass `retries`, `waiting` otherwise.
  pub fn requeue(
    &self,
    run: i64,
    state: &str,
    outcome: Option<&str>,
    error: &str,
    retries: i64,
  ) -> Result<(), String> {
    let items = self.run(run).map_err(|e| e.to_string())?.item_ids;
    self.end_run(run, state, outcome, Some(error))?;
    let conn = self.lock();
    for id in items {
      conn
        .execute(
          "update queue set state = case when max(tries - 1, 0) > ?4 then 'stuck' else 'waiting' end,
             tries = max(tries - 1, 0), retry_at = null, error = ?3, error_at = ?2, changed_at = ?2
           where id = ?1 and state = 'running'",
          params![id, now_ms(), error, retries],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
  }

  /// A stuck item asked again once its cause is fixed: waiting, its tries counted from none, with no retry
  /// wait and no repair item.
  pub fn ask_again(&self, id: i64) -> Result<Item, Refusal> {
    let item = self.item(id)?;
    if item.state != ItemState::Stuck {
      return Err(Refusal::Conflict(format!("item {id} is {}, not stuck", item.state.as_str())));
    }
    self.lock().execute(
      "update queue set state = 'waiting', tries = 0, retry_at = null, repair_item_id = null, changed_at = ?2
       where id = ?1 and state = 'stuck'",
      params![id, now_ms()],
    )?;
    self.item(id)
  }

  /// The stuck items holding no repair yet, in the order they became stuck.
  pub fn unrepaired(&self) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where state = 'stuck' and repair_item_id is null
         order by changed_at, id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The repair filed for stuck items kept on each that is still stuck.
  pub fn keep_repair(&self, items: &[i64], job_item_id: i64) -> Result<(), String> {
    let conn = self.lock();
    for id in items {
      conn
        .execute(
          "update queue set repair_item_id = ?2, changed_at = ?3 where id = ?1 and state = 'stuck'",
          params![id, job_item_id, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
  }

  /// An advisory's run judged it older than the platform's age floor before researching it: the item stands
  /// `skipped`, its one line the floor it was judged against, with no document and no notice
  /// (`docs/api.md`, 「queue」). An item a try no longer runs is left as it stands.
  pub fn skip(&self, id: i64, why: &str) -> Result<(), String> {
    let now = now_ms();
    self
      .lock()
      .execute(
        "update queue set state = 'skipped', retry_at = null, error = ?2, error_at = ?3, changed_at = ?3
         where id = ?1 and state = 'running'",
        params![id, why, now],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  pub fn dismiss(&self, id: i64) -> Result<Item, Refusal> {
    let item = self.item(id)?;
    if matches!(item.state, ItemState::Taken | ItemState::Dismissed) {
      return Err(Refusal::Conflict(format!("item {id} is {} and is not dismissed", item.state.as_str())));
    }
    self.lock().execute(
      "update queue set state = 'dismissed', changed_at = ?2 where id = ?1",
      params![id, now_ms()],
    )?;
    self.item(id)
  }

  /// The job item the chat agent filed kept, and the item taken, where it stands reported or fit.
  pub fn take(&self, id: i64, job_item_id: i64) -> Result<Item, Refusal> {
    let item = self.item(id)?;
    if !matches!(item.state, ItemState::Reported | ItemState::Fit) {
      return Err(Refusal::Conflict(format!("item {id} is {}, not reported", item.state.as_str())));
    }
    self.lock().execute(
      "update queue set state = 'taken', job_item_id = ?2, changed_at = ?3 where id = ?1",
      params![id, job_item_id, now_ms()],
    )?;
    self.item(id)
  }

  /// A waiting or stuck item given a priority one above the highest any item holds, a stuck one's retry wait
  /// cleared with it.
  pub fn front(&self, id: i64) -> Result<Item, Refusal> {
    let item = self.item(id)?;
    if !matches!(item.state, ItemState::Waiting | ItemState::Stuck) {
      return Err(Refusal::Conflict(format!("item {id} is {}, not waiting", item.state.as_str())));
    }
    self.lock().execute(
      "update queue set priority = (select coalesce(max(priority), 0) + 1 from queue), changed_at = ?2,
         retry_at = case when state = 'stuck' then null else retry_at end
       where id = ?1",
      params![id, now_ms()],
    )?;
    self.item(id)
  }

  // The tries.

  pub fn runs(
    &self,
    item_id: Option<i64>,
    category: Option<&str>,
    before: Option<i64>,
    limit: i64,
  ) -> Result<Page<Run>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {RUN_COLUMNS} from runs where id < ?1
           and (?2 is null or exists (select 1 from json_each(runs.item_ids) where value = ?2))
           and (?3 is null or category = ?3)
         order by id desc limit ?4"
      ))
      .map_err(|e| e.to_string())?;
    let rows = stmt
      .query_map(params![before.unwrap_or(i64::MAX), item_id, category, limit + 1], read_run)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    Ok(page(rows, limit))
  }

  pub fn run(&self, id: i64) -> Result<Run, Refusal> {
    self
      .lock()
      .query_row(&format!("select {RUN_COLUMNS} from runs where id = ?1"), params![id], read_run)
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no run {id}")))
  }

  // The reports.

  pub fn keep_report(
    &self,
    item_id: i64,
    recipient: &str,
    kind: &str,
    instruction_id: Option<i64>,
    error: Option<&str>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into reports (item_id, recipient, kind, instruction_id, state, error, at)
         values (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
          item_id,
          recipient,
          kind,
          instruction_id,
          if error.is_none() { "sent" } else { "refused" },
          error,
          now_ms()
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The reports kept for an item: the recipient, the kind and the state of each, in order.
  pub fn reports(&self, item_id: i64) -> Result<Vec<(String, String, String)>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select recipient, kind, state from reports where item_id = ?1 order by id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![item_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  // The stack.

  pub fn stack(&self) -> Result<Vec<StackRow>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select id, component, version, place, repository, worker, added_at from stack order by component, id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_stack_row)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A stack row added for its owner.
  pub fn add_stack_row(&self, row: &NewStackRow, owner: Owner) -> Result<StackRow, Refusal> {
    let conn = self.lock();
    let (owner_account, owner_unit) = owner_columns(Some(owner));
    conn.execute(
      "insert into stack (component, version, place, repository, worker, added_at, owner_account, owner_unit)
       values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
      params![row.component, row.version, row.place, row.repository, row.worker, now_ms(), owner_account, owner_unit],
    )?;
    let id = conn.last_insert_rowid();
    conn
      .query_row(
        "select id, component, version, place, repository, worker, added_at from stack where id = ?1",
        params![id],
        read_stack_row,
      )
      .map_err(Refusal::from)
  }

  /// The owner a stack row names, or none.
  pub fn stack_owner(&self, id: i64) -> Result<Option<Owner>, Refusal> {
    let (account, unit) = self
      .lock()
      .query_row("select owner_account, owner_unit from stack where id = ?1", params![id], |r| {
        Ok((r.get(0)?, r.get(1)?))
      })
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no stack row {id}")))?;
    Ok(owner_of(account, unit))
  }

  pub fn remove_stack_row(&self, id: i64) -> Result<(), Refusal> {
    let n = self.lock().execute("delete from stack where id = ?1", params![id])?;
    if n == 0 { Err(Refusal::NotFound(format!("no stack row {id}"))) } else { Ok(()) }
  }

  // The owners (`docs/design.md`, 「Who reaches what」).

  /// Every owned thing whose owner relation the account service does not hold yet, with its owner.
  pub fn owed_relations(&self) -> Result<Vec<(Object, Owner)>, String> {
    let conn = self.lock();
    let mut owed = Vec::new();
    let owned = "related = 0 and (owner_account is not null or owner_unit is not null)";
    let mut stmt = conn
      .prepare(&format!(
        "select name, owner_account, owner_unit from categories where {owned} order by name"
      ))
      .map_err(|e| e.to_string())?;
    let rows = stmt
      .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    for (name, account, unit) in rows {
      if let Some(owner) = owner_of(account, unit) {
        owed.push((Object::Category(name), owner));
      }
    }
    for (table, object) in [
      ("queue", Object::Item as fn(i64) -> Object),
      ("research_runs", Object::Run),
      ("stack", Object::Stack),
    ] {
      let mut stmt = conn
        .prepare(&format!("select id, owner_account, owner_unit from {table} where {owned} order by id"))
        .map_err(|e| e.to_string())?;
      let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
      for (id, account, unit) in rows {
        if let Some(owner) = owner_of(account, unit) {
          owed.push((object(id), owner));
        }
      }
    }
    Ok(owed)
  }

  /// An owned thing marked as one whose owner relation the account service holds.
  pub fn mark_related(&self, object: &Object) -> Result<(), String> {
    let conn = self.lock();
    let done = match object {
      Object::Category(name) => {
        conn.execute("update categories set related = 1 where name = ?1", params![name])
      }
      Object::Item(id) => conn.execute("update queue set related = 1 where id = ?1", params![id]),
      Object::Run(id) => conn.execute("update research_runs set related = 1 where id = ?1", params![id]),
      Object::Stack(id) => conn.execute("update stack set related = 1 where id = ?1", params![id]),
      Object::Settings => Ok(0),
    };
    done.map(|_| ()).map_err(|e| e.to_string())
  }

  /// What names no owner, each as a phrase: every category by name, and how many items, research runs and
  /// stack rows.
  pub fn ownerless(&self) -> Result<Vec<String>, String> {
    let conn = self.lock();
    let nobody = "owner_account is null and owner_unit is null";
    let mut said = Vec::new();
    let mut stmt = conn
      .prepare(&format!("select name from categories where {nobody} order by name"))
      .map_err(|e| e.to_string())?;
    let names = stmt
      .query_map([], |r| r.get::<_, String>(0))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    said.extend(names.into_iter().map(|name| format!("category {name}")));
    for (table, what) in [("queue", "items"), ("research_runs", "research runs"), ("stack", "stack rows")] {
      let count: i64 = conn
        .query_row(&format!("select count(*) from {table} where {nobody}"), [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
      if count > 0 {
        said.push(format!("{count} {what}"));
      }
    }
    Ok(said)
  }

  /// The owner named for what names none: the categories named, and the items in them, or, where none is
  /// named, every category, item, research run and stack row naming none. Answers how many of each were
  /// settled, in that order.
  pub fn settle(&self, owner: Owner, categories: &[String]) -> Result<[usize; 4], String> {
    let (account, unit) = owner_columns(Some(owner));
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let nobody = "owner_account is null and owner_unit is null";
    let named = serde_json::to_string(categories).unwrap_or_else(|_| "[]".into());
    let within = "(?3 = '[]' or category in (select value from json_each(?3)))";
    let mut settled = [0; 4];
    settled[0] = tx
      .execute(
        &format!(
          "update categories set owner_account = ?1, owner_unit = ?2, related = 0
           where {nobody} and (?3 = '[]' or name in (select value from json_each(?3)))"
        ),
        params![account, unit, named],
      )
      .map_err(|e| e.to_string())?;
    for name in categories {
      let stands: i64 = tx
        .query_row("select count(*) from categories where name = ?1", params![name], |r| r.get(0))
        .map_err(|e| e.to_string())?;
      if stands == 0 {
        return Err(format!("no category {name}"));
      }
    }
    settled[1] = tx
      .execute(
        &format!(
          "update queue set owner_account = ?1, owner_unit = ?2, related = 0 where {nobody} and {within}"
        ),
        params![account, unit, named],
      )
      .map_err(|e| e.to_string())?;
    if categories.is_empty() {
      for (at, table) in [(2, "research_runs"), (3, "stack")] {
        settled[at] = tx
          .execute(
            &format!("update {table} set owner_account = ?1, owner_unit = ?2, related = 0 where {nobody}"),
            params![account, unit],
          )
          .map_err(|e| e.to_string())?;
      }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(settled)
  }

  // The facts.

  #[allow(clippy::too_many_arguments)]
  pub fn keep_fact(
    &self,
    name: &str,
    value: &str,
    unit: Option<&str>,
    as_of: Option<&str>,
    source_address: Option<&str>,
    run_id: Option<i64>,
    document_id: Option<i64>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into facts (name, value, unit, as_of, source_address, run_id, document_id, created_at)
         values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![name, value, unit, as_of, source_address, run_id, document_id, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  pub fn facts(&self, name: Option<&str>, before: Option<i64>, limit: i64) -> Result<Page<Fact>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select id, name, value, unit, as_of, source_address, run_id, document_id, created_at from facts
         where id < ?1 and (?2 is null or name = ?2) order by id desc limit ?3",
      )
      .map_err(|e| e.to_string())?;
    let rows = stmt
      .query_map(params![before.unwrap_or(i64::MAX), name, limit + 1], |r| {
        Ok(Fact {
          id: r.get(0)?,
          name: r.get(1)?,
          value: r.get(2)?,
          unit: r.get(3)?,
          as_of: r.get(4)?,
          source_address: r.get(5)?,
          run_id: r.get(6)?,
          document_id: r.get(7)?,
          created_at: r.get(8)?,
        })
      })
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    Ok(page(rows, limit))
  }

  // The runner's research runs.

  /// A research run opened, waiting for a road of its role to carry it, with the record its sessions carry:
  /// its id.
  pub fn open_research_run(&self, new: &NewResearchRun<'_>) -> Result<i64, String> {
    let (owner_account, owner_unit) = owner_columns(new.owner);
    let nodes = new.nodes.map(serde_json::to_string).transpose().map_err(|e| e.to_string())?;
    let conn = self.lock();
    conn
      .execute(
        "insert into research_runs (key, line, query, asker, options, room_id, provider, model, state,
           started_at, branches_allowed, record, tells, owner_account, owner_unit, asked_by, preset, nodes,
           language)
         values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'waiting', ?9, ?10, '{}', ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
          new.key,
          new.line,
          new.query,
          new.asker,
          new.options,
          new.room_id,
          new.provider,
          new.model,
          now_ms(),
          new.branches_allowed,
          new.tells,
          owner_account,
          owner_unit,
          new.asked_by,
          new.preset,
          nodes,
          new.language
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
  }

  /// The run's road and the record its sessions carry, once a seat of it carried the run.
  pub fn keep_research_road(
    &self,
    id: i64,
    provider: &str,
    model: &str,
    record: &serde_json::Value,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update research_runs set provider = ?2, model = ?3, record = ?4 where id = ?1",
        params![id, provider, model, record.to_string()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The account or the unit an item was asked for; none where it names neither.
  pub fn item_owner(&self, id: i64) -> Result<Option<Owner>, String> {
    let columns = self
      .lock()
      .query_row("select owner_account, owner_unit from queue where id = ?1", params![id], |r| {
        Ok((r.get(0)?, r.get(1)?))
      })
      .optional()
      .map_err(|e| e.to_string())?;
    let (account, unit) = columns.ok_or_else(|| format!("no item {id}"))?;
    Ok(owner_of(account, unit))
  }

  pub fn research_run(&self, id: i64) -> Result<ResearchRunRow, Refusal> {
    self
      .lock()
      .query_row(
        &format!("select {RESEARCH_RUN_COLUMNS} from research_runs where id = ?1"),
        params![id],
        read_research_run,
      )
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no research run {id}")))
  }

  /// Whether a try of the daemon's holds the research run: a run the daemon asked for, which its next pull
  /// takes again once it is cut.
  pub fn research_run_tried(&self, run: i64) -> Result<bool, String> {
    self
      .lock()
      .query_row("select exists (select 1 from runs where run_id = ?1)", params![run], |r| r.get(0))
      .map_err(|e| e.to_string())
  }

  /// Every research run not yet closed.
  pub fn open_research_runs(&self) -> Result<Vec<ResearchRunRow>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {RESEARCH_RUN_COLUMNS} from research_runs where state != 'closed' order by id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_research_run)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A waiting run let in: running from now.
  pub fn research_running(&self, id: i64) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update research_runs set state = 'running' where id = ?1 and state = 'waiting'",
        params![id],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A turn the run went out under, by its name, and the answer it wrote last where it wrote one.
  pub fn keep_research_turn(&self, id: i64, name: &str, written: Option<&str>) -> Result<(), String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let turns: String = tx
      .query_row("select turns from research_runs where id = ?1", params![id], |r| r.get(0))
      .map_err(|e| e.to_string())?;
    let mut turns: Vec<String> = serde_json::from_str(&turns)
      .map_err(|e| format!("research_runs.turns of run {id} holds no list of names: {e}"))?;
    turns.push(name.to_string());
    tx.execute(
      "update research_runs set turns = ?2, written = coalesce(?3, written) where id = ?1",
      params![id, serde_json::to_string(&turns).unwrap_or_default(), written],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
  }

  /// A run kept as continuing from the result of `from`.
  pub fn keep_continues(&self, id: i64, from: i64) -> Result<(), String> {
    self
      .lock()
      .execute("update research_runs set continues = ?2 where id = ?1", params![id, from])
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The map a run was held to once its choice turn settled it: the preset it chose and the nodes and links
  /// that map holds (`docs/runner.md`, 「The mind map」).
  pub fn keep_run_map(&self, id: i64, preset: &str, nodes: &PresetMap) -> Result<(), String> {
    let nodes = serde_json::to_string(nodes).map_err(|e| e.to_string())?;
    self
      .lock()
      .execute(
        "update research_runs set preset = ?2, nodes = ?3 where id = ?1",
        params![id, preset, nodes],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A round or a node pass the run asked counted as answered.
  pub fn keep_round_answered(&self, id: i64, round: &str) -> Result<(), String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let answered: String = tx
      .query_row("select answered from research_runs where id = ?1", params![id], |r| r.get(0))
      .map_err(|e| e.to_string())?;
    let mut answered: Vec<String> = serde_json::from_str(&answered)
      .map_err(|e| format!("research_runs.answered of run {id} holds no list of rounds: {e}"))?;
    answered.push(round.to_string());
    tx.execute(
      "update research_runs set answered = ?2 where id = ?1",
      params![id, serde_json::to_string(&answered).unwrap_or_default()],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
  }

  /// What a run wrote, set as its result stands now.
  pub fn keep_research_written(&self, id: i64, written: &str) -> Result<(), String> {
    self
      .lock()
      .execute("update research_runs set written = ?2 where id = ?1", params![id, written])
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// One more ask of a run's page's check counted: the count it now stands at, which names the check's
  /// session and its turn.
  pub fn count_check_ask(&self, id: i64) -> Result<i64, String> {
    self
      .lock()
      .query_row(
        "update research_runs set check_asks = check_asks + 1 where id = ?1 returning check_asks",
        params![id],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())
  }

  /// One branch counted against a running run's allowance: its index, or none where the allowance is spent.
  pub fn count_branch(&self, id: i64) -> Result<Option<i64>, String> {
    let conn = self.lock();
    let changed = conn
      .execute(
        "update research_runs set branches = branches + 1 where id = ?1 and branches < branches_allowed",
        params![id],
      )
      .map_err(|e| e.to_string())?;
    if changed == 0 {
      return Ok(None);
    }
    conn
      .query_row("select branches from research_runs where id = ?1", params![id], |r| r.get(0))
      .map(Some)
      .map_err(|e| e.to_string())
  }

  /// A run closed with its outcome, why it failed, and the document it filed; false where it was closed
  /// already.
  pub fn close_research_run(
    &self,
    id: i64,
    outcome: &str,
    error: Option<&str>,
    document: Option<&RunDocument>,
  ) -> Result<bool, String> {
    let changed = self
      .lock()
      .execute(
        "update research_runs set state = 'closed', outcome = ?2, error = ?3, finished_at = ?4,
           document_id = ?5, title = ?6, description = ?7, link = ?8
         where id = ?1 and state != 'closed'",
        params![
          id,
          outcome,
          error,
          now_ms(),
          document.map(|d| d.id),
          document.map(|d| d.title.as_str()),
          document.and_then(|d| d.description.as_deref()),
          document.map(|d| d.link.as_str())
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(changed > 0)
  }

  /// A line of a run's log.
  pub fn log_research(&self, run_id: i64, kind: &str, text: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into research_log (run_id, at, kind, text) values (?1, ?2, ?3, ?4)",
        params![run_id, now_ms(), kind, text],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  pub fn research_log(&self, run_id: i64) -> Result<Vec<ResearchLogLine>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select id, run_id, at, kind, text from research_log where run_id = ?1 order by id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![run_id], |r| {
        Ok(ResearchLogLine {
          id: r.get(0)?,
          run_id: r.get(1)?,
          at: r.get(2)?,
          kind: r.get(3)?,
          text: r.get(4)?,
        })
      })
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A session the run holds of agency, kept until it is ended.
  pub fn hold(&self, run_id: i64, kind: &str, value: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into research_holds (run_id, kind, value) values (?1, ?2, ?3)",
        params![run_id, kind, value],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A hold given back.
  pub fn let_go(&self, run_id: i64, kind: &str, value: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "delete from research_holds where run_id = ?1 and kind = ?2 and value = ?3",
        params![run_id, kind, value],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// What closed runs still hold, each run, kind and value: a page check's session left at a restart.
  pub fn closed_holds(&self) -> Result<Vec<(i64, String, String)>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select h.run_id, h.kind, h.value from research_holds h
           join research_runs r on r.id = h.run_id
         where r.state = 'closed' and h.kind = 'session' order by h.id",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// What the notices to agents still hold, each item, kind and value, in the order it was taken: a notice's
  /// slot and session left at a restart.
  pub fn notice_holds(&self) -> Result<Vec<(i64, String, String)>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select run_id, kind, value from research_holds
         where kind in ('notice-slot', 'notice-session') order by id",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// What a run still holds, each kind and value, in the order it was taken.
  pub fn holds(&self, run_id: i64) -> Result<Vec<(String, String)>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select kind, value from research_holds where run_id = ?1 and kind = 'session' order by id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![run_id], |r| Ok((r.get(0)?, r.get(1)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A demand asked of the arbiter's master, kept until it is given back: for a try, or for a branch of the
  /// run `run_id` names within the demand `within` names.
  pub fn keep_demand(
    &self,
    id: i64,
    run_id: Option<i64>,
    within: Option<i64>,
    service: &str,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or replace into demands (id, run_id, within, service, asked_at)
         values (?1, ?2, ?3, ?4, ?5)",
        params![id, run_id, within, service, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The demand a research run stands on, or none.
  pub fn run_demand(&self, run_id: i64) -> Result<Option<i64>, String> {
    self
      .lock()
      .query_row("select id from demands where run_id = ?1 order by id desc", params![run_id], |r| {
        r.get(0)
      })
      .optional()
      .map_err(|e| e.to_string())
  }

  /// Every demand held, in the order they were asked.
  pub fn demands(&self) -> Result<Vec<i64>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select id from demands order by asked_at, id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| r.get(0))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The demands left behind: one whose run has closed, or whose run no longer stands.
  pub fn demands_left(&self) -> Result<Vec<i64>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select d.id from demands d
           left join research_runs rr on rr.id = d.run_id
         where d.run_id is not null and (rr.id is null or rr.state = 'closed')
         order by d.asked_at, d.id",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| r.get(0))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A demand given back.
  pub fn drop_demand(&self, id: i64) -> Result<(), String> {
    self
      .lock()
      .execute("delete from demands where id = ?1", params![id])
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  pub fn presets(&self) -> Result<Vec<Preset>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select name, purpose, map, updated_at from presets order by name")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_preset)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  pub fn preset(&self, name: &str) -> Result<Preset, Refusal> {
    shared_preset(&self.lock(), name)?.ok_or_else(|| no_preset(name))
  }

  /// The preset under `name` made, or replaced whole.
  pub fn put_preset(&self, name: &str, preset: &PresetPut) -> Result<Preset, Refusal> {
    let map = serde_json::to_string(&preset.map).map_err(|e| Refusal::Failed(e.to_string()))?;
    self.lock().execute(
      "insert into presets (name, purpose, map, updated_at) values (?1, ?2, ?3, ?4)
       on conflict (name) do update set purpose = excluded.purpose, map = excluded.map,
         updated_at = excluded.updated_at",
      params![name, preset.purpose, map, now_ms()],
    )?;
    self.preset(name)
  }

  /// A preset taken away; refused for the default one and for one a category names. An owner's default
  /// naming it goes with it.
  pub fn remove_preset(&self, name: &str) -> Result<(), Refusal> {
    if name == DEFAULT_PRESET {
      return Err(Refusal::Conflict(format!("the {DEFAULT_PRESET} preset is never removed")));
    }
    let conn = self.lock();
    let named: Option<String> = conn
      .query_row("select name from categories where preset = ?1 order by name", params![name], |r| {
        r.get(0)
      })
      .optional()?;
    if let Some(category) = named {
      return Err(Refusal::Conflict(format!("category {category} names the preset {name}")));
    }
    let unit = conn.unchecked_transaction()?;
    if unit.execute("delete from presets where name = ?1", params![name])? == 0 {
      return Err(no_preset(name));
    }
    unit.execute("delete from owned_preset_defaults where name = ?1 and owned = 0", params![name])?;
    unit.commit()?;
    Ok(())
  }

  /// The presets of `owner`'s own, by name.
  pub fn owned_presets(&self, owner: &str) -> Result<Vec<Preset>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select name, purpose, map, updated_at from owned_presets where owner = ?1 order by name")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![owner], read_preset)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The preset `name` stands for to `owner`, with whether it is a shared one: the owner's own first, then the
  /// shared one.
  pub fn preset_for(&self, owner: Option<&str>, name: &str) -> Result<(Preset, bool), Refusal> {
    let conn = self.lock();
    if let Some(owner) = owner
      && let Some(own) = owned_preset(&conn, owner, name)?
    {
      return Ok((own, false));
    }
    shared_preset(&conn, name)?.map(|preset| (preset, true)).ok_or_else(|| no_preset(name))
  }

  /// `owner`'s preset under `name` made, or replaced whole; none is made under a shared preset's name.
  pub fn put_owned_preset(&self, owner: &str, name: &str, preset: &PresetPut) -> Result<Preset, Refusal> {
    let map = serde_json::to_string(&preset.map).map_err(|e| Refusal::Failed(e.to_string()))?;
    let conn = self.lock();
    if owned_preset(&conn, owner, name)?.is_none() && shared_preset(&conn, name)?.is_some() {
      return Err(Refusal::Conflict(format!("a shared preset is named {name}")));
    }
    conn.execute(
      "insert into owned_presets (owner, name, purpose, map, updated_at) values (?1, ?2, ?3, ?4, ?5)
       on conflict (owner, name) do update set purpose = excluded.purpose, map = excluded.map,
         updated_at = excluded.updated_at",
      params![owner, name, preset.purpose, map, now_ms()],
    )?;
    owned_preset(&conn, owner, name)?.ok_or_else(|| no_preset(name))
  }

  /// A preset of `owner`'s own taken away; refused for the one the owner's default names.
  pub fn remove_owned_preset(&self, owner: &str, name: &str) -> Result<(), Refusal> {
    let conn = self.lock();
    if owned_preset(&conn, owner, name)?.is_none() {
      return Err(no_preset(name));
    }
    if default_of(&conn, owner)?.is_some_and(|(held, shared)| !shared && held == name) {
      return Err(Refusal::Conflict(format!("the preset {name} is the default one here")));
    }
    conn.execute("delete from owned_presets where owner = ?1 and name = ?2", params![owner, name])?;
    Ok(())
  }

  /// The preset `owner` chose as its default, with whether it is a shared one.
  pub fn owned_default(&self, owner: &str) -> Result<Option<(String, bool)>, String> {
    default_of(&self.lock(), owner).map_err(|e| e.to_string())
  }

  /// `owner`'s default, its rooms or both changed at once; a default naming no preset changes nothing. The
  /// rooms are the whole of the owner's, a room of another owner moving to this one.
  pub fn change_owned(
    &self,
    owner: &str,
    default: Option<Option<&str>>,
    rooms: Option<&[i64]>,
  ) -> Result<(), Refusal> {
    let conn = self.lock();
    let unit = conn.unchecked_transaction()?;
    if let Some(default) = default {
      unit.execute("delete from owned_preset_defaults where owner = ?1", params![owner])?;
      if let Some(name) = default {
        let owned = owned_preset(&unit, owner, name)?.is_some();
        if !owned && shared_preset(&unit, name)?.is_none() {
          return Err(no_preset(name));
        }
        unit.execute(
          "insert into owned_preset_defaults (owner, name, owned) values (?1, ?2, ?3)",
          params![owner, name, owned],
        )?;
      }
    }
    if let Some(rooms) = rooms {
      unit.execute("delete from owned_preset_rooms where owner = ?1", params![owner])?;
      for room in rooms {
        unit.execute(
          "insert or replace into owned_preset_rooms (room_id, owner) values (?1, ?2)",
          params![room, owner],
        )?;
      }
    }
    unit.commit()?;
    Ok(())
  }

  /// Everything kept for `owner` taken away: its presets, its default and its rooms.
  pub fn remove_owner(&self, owner: &str) -> Result<(), Refusal> {
    let conn = self.lock();
    let unit = conn.unchecked_transaction()?;
    for table in ["owned_presets", "owned_preset_defaults", "owned_preset_rooms"] {
      unit.execute(&format!("delete from {table} where owner = ?1"), params![owner])?;
    }
    unit.commit()?;
    Ok(())
  }

  /// The owner the room `room` is paired with.
  pub fn room_owner(&self, room: i64) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row("select owner from owned_preset_rooms where room_id = ?1", params![room], |r| r.get(0))
      .optional()
      .map_err(|e| e.to_string())
  }

  /// The research settings last set through the route, as kept; none where none were.
  pub fn kept_research_settings(&self) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row("select value from research_settings where id = 1", [], |r| r.get(0))
      .optional()
      .map_err(|e| e.to_string())
  }

  pub fn keep_research_settings(&self, value: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into research_settings (id, value) values (1, ?1)
         on conflict (id) do update set value = excluded.value",
        params![value],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }
}

fn read_research_run(r: &rusqlite::Row<'_>) -> rusqlite::Result<ResearchRunRow> {
  let state: String = r.get(9)?;
  let record: String = r.get(16)?;
  let turns: String = r.get(18)?;
  Ok(ResearchRunRow {
    id: r.get(0)?,
    key: r.get(1)?,
    line: r.get(2)?,
    query: r.get(3)?,
    language: r.get(33)?,
    asker: r.get(4)?,
    options: r.get(5)?,
    room_id: r.get(6)?,
    provider: r.get(7)?,
    model: r.get(8)?,
    state: stored_word(9, "research_runs.state", &state, ResearchRunState::parse(&state))?,
    outcome: r.get(10)?,
    error: r.get(11)?,
    started_at: r.get(12)?,
    finished_at: r.get(13)?,
    branches_allowed: r.get(14)?,
    branches: r.get(15)?,
    record: stored_json(16, "research_runs.record", &record)?,
    tells: r.get(17)?,
    turns: stored_json(18, "research_runs.turns", &turns)?,
    written: r.get(19)?,
    document_id: r.get(20)?,
    title: r.get(21)?,
    description: r.get(22)?,
    link: r.get(23)?,
    continues: r.get(24)?,
    answered: stored_list(r, 25, "research_runs.answered")?,
    narrations: stored_list(r, 26, "pages.narrations")?,
    pending: stored_list(r, 27, "pages.pending")?,
    owner: owner_of(r.get(28)?, r.get(29)?),
    asked_by: r.get(30)?,
    preset: r.get(31)?,
    nodes: r
      .get::<_, Option<String>>(32)?
      .map(|nodes| stored_json(32, "research_runs.nodes", &nodes))
      .transpose()?,
  })
}

fn no_preset(name: &str) -> Refusal {
  Refusal::NotFound(format!("no preset {name}"))
}

fn shared_preset(conn: &Connection, name: &str) -> rusqlite::Result<Option<Preset>> {
  conn
    .query_row(
      "select name, purpose, map, updated_at from presets where name = ?1",
      params![name],
      read_preset,
    )
    .optional()
}

fn owned_preset(conn: &Connection, owner: &str, name: &str) -> rusqlite::Result<Option<Preset>> {
  conn
    .query_row(
      "select name, purpose, map, updated_at from owned_presets where owner = ?1 and name = ?2",
      params![owner, name],
      read_preset,
    )
    .optional()
}

fn default_of(conn: &Connection, owner: &str) -> rusqlite::Result<Option<(String, bool)>> {
  conn
    .query_row("select name, owned from owned_preset_defaults where owner = ?1", params![owner], |r| {
      Ok((r.get(0)?, !r.get::<_, bool>(1)?))
    })
    .optional()
}

fn read_preset(r: &rusqlite::Row<'_>) -> rusqlite::Result<Preset> {
  let map: String = r.get(2)?;
  Ok(Preset {
    name: r.get(0)?,
    purpose: r.get(1)?,
    map: stored_json(2, "presets.map", &map)?,
    updated_at: r.get(3)?,
  })
}

/// Every preset of `prompts/presets.toml` written once, in the step that seeds the presets, each only where
/// the store holds none of that name, so a change of one of them is kept.
fn seed_presets(unit: &Transaction<'_>) -> rusqlite::Result<()> {
  for seed in crate::words::seed_presets() {
    let map =
      serde_json::to_string(&seed.map).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    unit.execute(
      "insert or ignore into presets (name, purpose, map, updated_at) values (?1, ?2, ?3, ?4)",
      params![seed.name, seed.purpose, map, now_ms()],
    )?;
  }
  Ok(())
}

/// Up to `free` of a category's unqueued seen rows made waiting items, oldest found first; an advisory older
/// than the age floor is marked `stale` instead and its name answered.
fn take_unqueued(
  tx: &Transaction<'_>,
  category: &Category,
  floor: Option<&crate::stack::AgeFloor>,
) -> rusqlite::Result<(Vec<i64>, Vec<String>)> {
  type Row = (String, String, Option<String>, Option<String>, String, Option<i64>, i64, Option<i64>);
  let rows: Vec<Row> = {
    let mut stmt = tx.prepare(
      "select key, name, maker, address, kind, source_id, found_at, published_at from seen
       where category = ?1 and state = 'unqueued' order by found_at, rowid",
    )?;
    stmt
      .query_map(params![category.name], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
      })?
      .collect::<Result<Vec<_>, _>>()?
  };
  let (owner_account, owner_unit): (Option<i64>, Option<i64>) = tx.query_row(
    "select owner_account, owner_unit from categories where name = ?1",
    params![category.name],
    |r| Ok((r.get(0)?, r.get(1)?)),
  )?;
  let now = now_ms();
  let mut made = Vec::new();
  let mut skipped = Vec::new();
  for (key, name, maker, address, kind, source_id, found_at, published_at) in rows {
    if category.shape == CategoryShape::Advisory && crate::stack::stale(published_at, floor) {
      tx.execute("update seen set state = 'stale' where key = ?1", params![key])?;
      skipped.push(name);
      continue;
    }
    let shape = item_shape(category.shape, ItemKind::parse(&kind));
    tx.execute(
      "insert into queue (category, key, name, maker, address, kind, shape, source_id, asked, priority, state,
         found_at, created_at, changed_at, owner_account, owner_unit)
       values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, 0, 'waiting', ?9, ?10, ?10, ?11, ?12)",
      params![
        category.name,
        key,
        name,
        maker,
        address,
        kind,
        shape.as_str(),
        source_id,
        found_at,
        now,
        owner_account,
        owner_unit
      ],
    )?;
    let id = tx.last_insert_rowid();
    tx.execute("update seen set state = 'queued', item_id = ?2 where key = ?1", params![key, id])?;
    made.push(id);
  }
  Ok((made, skipped))
}

/// How often a write that finds the file locked by another process looks again whether the lock is free.
const LOCK_LOOK_EVERY: std::time::Duration = std::time::Duration::from_millis(5);

/// A write that finds the file locked waits for the lock however long its holder keeps it: SQLite asks again
/// for as long as this answers true (`docs/store.md`).
fn wait_for_the_lock(_asked: i32) -> bool {
  std::thread::sleep(LOCK_LOOK_EVERY);
  true
}

/// A store with no schema laid with the 1.0.0 baseline and its seed in one transaction, then brought up by
/// each step after it, each in a transaction of its own; a store at or past the baseline's version brought
/// up by the steps it has not taken; one of an older version, from a release before 1.0.0 short of its last,
/// refused, and one newer than this binary too.
fn migrate(conn: &Connection) -> Result<(), String> {
  let version: i64 = conn.query_row("pragma user_version", [], |r| r.get(0)).map_err(|e| e.to_string())?;
  if version == 0 {
    let laid = || -> rusqlite::Result<()> {
      let unit = conn.unchecked_transaction()?;
      unit.execute_batch(include_str!("baseline.sql"))?;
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
        seed_presets(&unit)?;
      }
      unit.pragma_update(None, "user_version", to)?;
      unit.commit()
    };
    stepped().map_err(|e| format!("the schema's step to version {to}: {e}"))?;
  }
  Ok(())
}

fn page<T>(mut rows: Vec<T>, limit: i64) -> Page<T> {
  let more = rows.len() as i64 > limit;
  rows.truncate(limit.max(0) as usize);
  Page { items: rows, more }
}

fn words_json(words: &[String]) -> String {
  serde_json::to_string(words).unwrap_or_else(|_| "[]".into())
}

fn ids_json(ids: &[i64]) -> String {
  serde_json::to_string(ids).unwrap_or_else(|_| "[]".into())
}

/// A stored value no reader can take: the column and what it holds, so the read refuses by naming them.
fn unreadable(index: usize, why: String) -> rusqlite::Error {
  rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, why.into())
}

/// A stored word read as one of the words its column holds, or the read refused naming the column and the word.
fn stored_word<T>(index: usize, column: &str, word: &str, parsed: Option<T>) -> rusqlite::Result<T> {
  parsed.ok_or_else(|| unreadable(index, format!("{column} holds \"{word}\", which is none of its words")))
}

/// A stored JSON text read as the value its column holds, or the read refused naming the column.
fn stored_json<T: serde::de::DeserializeOwned>(
  index: usize,
  column: &str,
  text: &str,
) -> rusqlite::Result<T> {
  serde_json::from_str(text)
    .map_err(|e| unreadable(index, format!("{column} holds {text:?}, which does not read: {e}")))
}

/// The JSON list a column holds, read from the row.
fn stored_list<T: serde::de::DeserializeOwned>(
  r: &rusqlite::Row<'_>,
  index: usize,
  column: &str,
) -> rusqlite::Result<Vec<T>> {
  let text: String = r.get(index)?;
  stored_json(index, column, &text)
}

fn read_category(r: &rusqlite::Row<'_>) -> rusqlite::Result<Category> {
  let shape: String = r.get(2)?;
  let state: String = r.get(7)?;
  Ok(Category {
    name: r.get(0)?,
    purpose: r.get(1)?,
    shape: stored_word(2, "categories.shape", &shape, CategoryShape::parse(&shape))?,
    cadence_minutes: r.get(3)?,
    gather_minutes: r.get(4)?,
    provider: r.get(5)?,
    model: r.get(6)?,
    state: stored_word(7, "categories.state", &state, Running::parse(&state))?,
    state_at: r.get(8)?,
    created_at: r.get(9)?,
    instruction: r.get(10)?,
    calendar: match (r.get::<_, Option<String>>(11)?, r.get::<_, Option<String>>(12)?) {
      (Some(realm), Some(calendar_id)) => Some(CalendarTarget { realm, calendar_id }),
      _ => None,
    },
    preset: r.get(13)?,
  })
}

fn read_recipient(r: &rusqlite::Row<'_>) -> rusqlite::Result<Recipient> {
  let kind: String = r.get(2)?;
  Ok(Recipient {
    id: r.get(0)?,
    category_name: r.get(1)?,
    kind: match kind.as_str() {
      "agent" => RecipientKind::Agent,
      "room" => RecipientKind::Room,
      _ => {
        return Err(unreadable(
          2,
          format!("recipients.kind holds \"{kind}\", which is none of: agent, room"),
        ));
      }
    },
    room_id: r.get(3)?,
    agent_name: r.get(4)?,
    origin: r.get(5)?,
    added_at: r.get(6)?,
  })
}

fn read_source(r: &rusqlite::Row<'_>) -> rusqlite::Result<Source> {
  let words = |i: usize| -> rusqlite::Result<Vec<String>> { stored_list(r, i, "sources.filter") };
  Ok(Source {
    id: r.get(0)?,
    category_name: r.get(1)?,
    kind: r.get(2)?,
    address: r.get(3)?,
    query: r.get(4)?,
    pattern: r.get(17)?,
    strategy: r.get(18)?,
    filter: Filter {
      require: words(5)?,
      exclude: words(6)?,
    },
    every_minutes: r.get(7)?,
    limit: r.get(8)?,
    failure_count: r.get(9)?,
    last_error: r.get(10)?,
    read_at: r.get(11)?,
    created_at: r.get(12)?,
    changed_at: r.get(13)?,
    scan_count: r.get(14)?,
    last_yield: r.get(15)?,
    last_taken: r.get(16)?,
  })
}

fn read_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
  let shape: String = r.get(7)?;
  let state: String = r.get(11)?;
  let languages: String = r.get(27)?;
  let narrations: String = r.get(28)?;
  let pending: String = r.get(29)?;
  let origin: String = r.get(31)?;
  Ok(Item {
    id: r.get(0)?,
    category_name: r.get(1)?,
    key: r.get(2)?,
    name: r.get(3)?,
    maker: r.get(4)?,
    address: r.get(5)?,
    kind: r.get(6)?,
    shape: stored_word(7, "queue.shape", &shape, Shape::parse(&shape))?,
    source_id: r.get(8)?,
    asked: r.get(9)?,
    priority: r.get(10)?,
    state: stored_word(11, "queue.state", &state, ItemState::parse(&state))?,
    tries: r.get(12)?,
    retry_at: r.get(13)?,
    run_id: r.get(14)?,
    document_id: r.get(15)?,
    title: r.get(16)?,
    description: r.get(17)?,
    share_url: r.get(18)?,
    fit: r.get(19)?,
    touches: r.get(20)?,
    plan: r.get(21)?,
    job_item_id: r.get(22)?,
    repair_item_id: r.get(38)?,
    error: r.get(23)?,
    error_at: r.get(39)?,
    found_at: r.get(24)?,
    created_at: r.get(25)?,
    changed_at: r.get(26)?,
    languages: stored_json(27, "pages.languages", &languages)?,
    narrations: stored_json(28, "pages.narrations", &narrations)?,
    pending: stored_json(29, "pages.pending", &pending)?,
    pending_retry_at: r.get(30)?,
    origin: Origin {
      kind: stored_word(31, "queue.origin", &origin, OriginKind::parse(&origin))?,
      source: r.get(37)?,
      because: r.get(32)?,
      item_id: r.get(33)?,
      document_id: r.get(34)?,
      title: r.get(35)?,
      share_url: r.get(36)?,
    },
  })
}

fn read_run(r: &rusqlite::Row<'_>) -> rusqlite::Result<Run> {
  let ids: String = r.get(3)?;
  Ok(Run {
    id: r.get(0)?,
    category_name: r.get(1)?,
    item_id: r.get(2)?,
    item_ids: stored_json(3, "runs.item_ids", &ids)?,
    attempt: r.get(4)?,
    run_id: r.get(5)?,
    state: r.get(6)?,
    outcome: r.get(7)?,
    error: r.get(8)?,
    started_at: r.get(9)?,
    ended_at: r.get(10)?,
  })
}

fn read_stack_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<StackRow> {
  Ok(StackRow {
    id: r.get(0)?,
    component: r.get(1)?,
    version: r.get(2)?,
    place: r.get(3)?,
    repository: r.get(4)?,
    worker: r.get(5)?,
    added_at: r.get(6)?,
  })
}
