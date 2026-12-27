//! A row read from the store, and a value written to it.

use super::*;

pub(super) fn read_research_run(r: &rusqlite::Row<'_>) -> rusqlite::Result<ResearchRunRow> {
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

pub(super) fn read_turn(r: &rusqlite::Row<'_>) -> rusqlite::Result<TurnRow> {
  let answer: Option<String> = r.get(6)?;
  let failure: Option<String> = r.get(7)?;
  let lost = r.get(8)?;
  Ok(TurnRow {
    name: r.get(0)?,
    angle: r.get(1)?,
    branch_index: r.get(2)?,
    session: r.get(3)?,
    key: r.get(4)?,
    demand: r.get(5)?,
    end: answer
      .map(TurnEnd::Answered)
      .or_else(|| failure.map(|why| TurnEnd::Failed { why, lost })),
  })
}

pub(super) fn read_preset(r: &rusqlite::Row<'_>) -> rusqlite::Result<Preset> {
  let map: String = r.get(2)?;
  Ok(Preset {
    name: r.get(0)?,
    purpose: r.get(1)?,
    map: stored_json(2, "presets.map", &map)?,
    updated_at: r.get(3)?,
  })
}

pub(super) fn page<T>(mut rows: Vec<T>, limit: i64) -> Page<T> {
  let more = rows.len() as i64 > limit;
  rows.truncate(limit.max(0) as usize);
  Page { items: rows, more }
}

pub(super) fn words_json(words: &[String]) -> String {
  serde_json::to_string(words).unwrap_or_else(|_| "[]".into())
}

pub(super) fn ids_json(ids: &[i64]) -> String {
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
pub(super) fn stored_list<T: serde::de::DeserializeOwned>(
  r: &rusqlite::Row<'_>,
  index: usize,
  column: &str,
) -> rusqlite::Result<Vec<T>> {
  let text: String = r.get(index)?;
  stored_json(index, column, &text)
}

pub(super) fn read_category(r: &rusqlite::Row<'_>) -> rusqlite::Result<Category> {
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

pub(super) fn read_recipient(r: &rusqlite::Row<'_>) -> rusqlite::Result<Recipient> {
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

pub(super) fn read_source(r: &rusqlite::Row<'_>) -> rusqlite::Result<Source> {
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

pub(super) fn read_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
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

pub(super) fn read_run(r: &rusqlite::Row<'_>) -> rusqlite::Result<Run> {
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

pub(super) fn read_stack_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<StackRow> {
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
