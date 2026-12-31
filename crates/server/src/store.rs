//! The daemon's store: the categories and their recipients, the sources, the candidates seen, the queue, the
//! tries, the reports, the facts and the stack, the card demands held, the node presets, and the runner's
//! research runs, their log, what they hold of agency and the research settings, in SQLite under the data root
//! (`docs/store.md`).

mod migrations;
mod pages;
mod queue;
mod removal;
mod research;
mod rows;

pub use removal::{Held, Passed, Placed};

use migrations::{BASELINE, STEPS, migrate, wait_for_the_lock};
use rows::{
  ids_json, page, read_category, read_item, read_preset, read_recipient, read_research_run, read_run,
  read_source, read_stack_row, read_turn, stored_list, words_json,
};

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

/// The preset a research is mapped by where none is named, which is never removed.
pub const DEFAULT_PRESET: &str = "default";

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

/// A turn of a run as its journal keeps it (`docs/store.md`, `research_turns`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnRow {
  pub name: String,
  /// The angle and the index of the branch the turn works; none for a turn of the run's own.
  pub angle: Option<String>,
  pub branch_index: Option<i64>,
  pub session: Option<String>,
  /// The key the turn was sent under, which attaches a send of it again to the turn standing under it.
  pub key: Option<String>,
  pub demand: Option<i64>,
  /// How it ended; none while it is in flight.
  pub end: Option<TurnEnd>,
}

/// How a turn ended: agency's own answer or failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnEnd {
  Answered(String),
  /// `lost` where agency could not carry the turn.
  Failed {
    why: String,
    lost: bool,
  },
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

  /// Whether a category may be removed: refused where it does not stand, or still has sources or items under
  /// way.
  pub fn removable_category(&self, name: &str) -> Result<(), Refusal> {
    self.category(name)?;
    unused(&self.lock(), name)?;
    Ok(())
  }

  /// A category taken away with its recipients, where no source and no waiting, running or stuck item names
  /// it.
  pub fn remove_category(&self, name: &str) -> Result<(), Refusal> {
    self.category(name)?;
    let mut conn = self.lock();
    let tx = conn.transaction()?;
    unused(&tx, name)?;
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
}

// Refuses a category that sources or items under way still name.
fn unused(conn: &Connection, name: &str) -> Result<(), Refusal> {
  let named: i64 = conn.query_row(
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
