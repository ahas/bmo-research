//! The research runner (`docs/runner.md`): a search, composed here — its instructions
//! with the web namespace's listing and the rulebooks, its request, the record its sessions carry — sent out in
//! a session of the search line's role, started on that role's configuration and on no slot, asked its rounds
//! in a second session, its document reviewed and sent back to its writer until the review passes, then filed
//! and told to its room, every step kept in the run's ledger and log. The research settings it is held to are
//! kept here too.

mod held;
mod orders;
mod reviewing;
mod rounds;
mod seating;
mod sweep;
mod telling;

pub use held::{Held, changed, defaults, engines, held, view};
use orders::guard;
pub use orders::{
  NOBODY, branch_instructions, budget_line, check_instructions, check_prompt, narration_prompt,
  references_instructions, references_request, request, review_instructions, review_prompt, rewrite_prompt,
  round_prompt, rulebook_sections, search_instructions, whole_prompt,
};
pub use reviewing::{check, narrate_apart, narration_script};
use reviewing::{fill_orders, narrated, reviewed};
use rounds::{node_passes, rounds};
pub use seating::{Ground, Reviewer, Seat, reviewer, seats, why_rests};
use seating::{Seating, Sitting, card_for, road_of, seated, seats_of, started_on, stood};
pub use sweep::{Swept, stop_run, sweep};
pub use telling::{UNHEARD, brief_of, cut_instruction, finish_told, linked_instruction, whole_instruction};
use telling::{ended, tell, told_lost};

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use bmo_research_client::{
  Owner, Preset, PresetMap, PresetNode, ResearchKeySettings, ResearchRun, ResearchRunAsk, ResearchRunState,
  ResearchSettings, ResearchSettingsChange, SearchEngineState, Shape,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::App;
use crate::config::KeyDefaults;
use crate::dive::{self, Speech};
use crate::document;
use crate::english;
use crate::mindmap;
use crate::peers::{DOCUMENTS, Ending, Fault, Peers, SPEECH, turn_key};
use crate::references::{self, ReferenceAsk};
use crate::review;
use crate::store::{
  DEFAULT_PRESET, NewResearchRun, Refusal, ResearchRunRow, RunDocument, Store, TurnEnd, TurnRow, now_ms,
};
use crate::tool_host::ToolHost;
use crate::translation;
use crate::words::{self, FINAL, Rounds, fill};

/// The key every research of the web is asked at.
pub const SEARCH: &str = "search";

/// The research keys, in the order the settings answer them.
pub const KEYS: [&str; 2] = [SEARCH, references::KEY];

/// The line every research goes out on, which agency keeps its role and its sessions under.
pub const LINE: &str = "search";

/// How the web tools may read a page.
pub const STRATEGIES: [&str; 3] = ["direct-then-browser", "browser-first", "direct-only"];

/// The capability that shows a run the branch tool.
const BRANCHES: &str = "web.branches";

/// The capability that shows a session the rulebook reader.
const RULEBOOKS: &str = "web.rulebooks";

/// The capabilities a review session holds: reading the pages a document cites, and reading the rulebooks it
/// judges against. It holds nothing else, since it files nothing and tells no one.
const READER: [&str; 2] = ["web.read", RULEBOOKS];

// A value an ask says, none where it is left out or blank.
fn said(value: &Option<String>) -> Option<&str> {
  value.as_deref().map(str::trim).filter(|said| !said.is_empty())
}

// An ask's options as the store and the prompts hold them: a string as it was written, another value as its
// JSON.
fn options_text(options: &Option<Value>) -> Option<String> {
  match options {
    Some(Value::String(text)) => Some(text.trim().to_owned()).filter(|text| !text.is_empty()),
    Some(value) => Some(value.to_string()),
    None => None,
  }
}

// The mind map.

/// The preset a run's map is made from, and the nodes and links the run is held to.
#[derive(Debug, Clone)]
struct Mapped {
  preset: String,
  map: PresetMap,
}

/// The map a run asked anew carries at its launch (`docs/runner.md`, 「The mind map」): that of the preset the
/// ask names, `label`'s own before the shared one; none otherwise — a room's search that names no preset takes
/// its owner's default or picks one in its choice turn, and any other run has no map. An ask that includes nodes without naming a preset is refused: the nodes belong to a
/// map the run has yet to settle on.
fn mapped(app: &App, ask: &ResearchRunAsk, label: Option<&str>) -> Result<Option<Mapped>, Refused> {
  let Some(name) = said(&ask.preset) else {
    return match ask.include.is_empty() {
      true => Ok(None),
      false => Err(Refused::Ask("a research with no map includes no node".to_string())),
    };
  };
  let (preset, _) = app.store.preset_for(label, name).map_err(|why| match why {
    Refusal::NotFound(why) => Refused::Ask(why),
    why => Refused::Failed(format!("the preset {name} was not read: {why:?}")),
  })?;
  held_map(preset, &ask.include).map(Some).map_err(Refused::Ask)
}

/// A preset's map as a run is held to it: its nodes less the optional ones the ask does not include, and the
/// links between those that stay. An included key that is no optional node of the preset is refused.
fn held_map(preset: Preset, include: &[String]) -> Result<Mapped, String> {
  let Preset { name, mut map, .. } = preset;
  if let Some(unknown) = include.iter().find(|key| !map.nodes.iter().any(|n| n.optional && &n.key == *key))
  {
    return Err(format!("{unknown:?} is no optional node of the preset {name}"));
  }
  map.nodes.retain(|node| !node.optional || include.contains(&node.key));
  map
    .links
    .retain(|link| [&link.from, &link.to].iter().all(|end| map.nodes.iter().any(|node| &node.key == *end)));
  Ok(Mapped { preset: name, map })
}

// The records its sessions carry.

/// What a run's record is made of.
pub struct Recorded<'a> {
  pub run: i64,
  pub ask: &'a ResearchRunAsk,
  pub held: &'a Held,
  pub kept: KeyDefaults,
  pub provider: &'a str,
  pub model: &'a str,
  pub rulebooks: &'a [String],
  /// The account or the unit the run is asked for.
  pub owner: Option<Owner>,
}

/// The run's record, which its first answer's session carries under `labels.research` (`docs/runner.md`).
pub fn record(app: &App, made: &Recorded<'_>) -> Value {
  let mut record = json!({
    "run": made.run,
    "source": LINE,
    "role": made.held.branch_role,
    "branches": made.kept.branches,
    "chat": made.ask.room_id.unwrap_or(0),
    "strategy": made.held.strategy,
    "rulebooks": made.rulebooks,
    "provider": made.provider,
    "model": made.model,
  });
  let mut set = |key: &str, value: Option<Value>| {
    if let Some(value) = value {
      record[key] = value;
    }
  };
  set("owner", said(&made.ask.asker).map(|asker| json!(asker)));
  set(
    "account",
    match made.owner {
      Some(Owner::Account(account)) => Some(json!(account)),
      _ => None,
    },
  );
  set("pages", made.kept.pages.map(|pages| json!(pages)));
  set("branchPages", made.kept.branch_pages.map(|pages| json!(pages)));
  set("hostIntervalMs", made.held.host_interval_ms.map(|ms| json!(ms)));
  set("engineIntervalMs", made.held.engine_interval_ms.map(|ms| json!(ms)));
  if made.kept.branches > 0 {
    set("branchesAt", Some(json!(format!("http://{}", app.settings.listen))));
  }
  record
}

/// A round's record: the run's, opening no branch.
pub fn round_record(record: &Value) -> Value {
  let mut round = record.clone();
  if let Some(fields) = round.as_object_mut() {
    fields.insert("branches".into(), json!(0));
    fields.remove("branchesAt");
  }
  round
}

/// A branch's record: the run's, held to a branch's budget, opening no branch, naming the run it is one of.
pub fn branch_record(record: &Value, run: i64) -> Value {
  let mut branch = round_record(record);
  if let Some(fields) = branch.as_object_mut() {
    match fields.remove("branchPages") {
      Some(pages) => fields.insert("pages".into(), pages),
      None => fields.remove("pages"),
    };
    fields.insert("branchOf".into(), json!(run));
  }
  branch
}

/// The capabilities a session's record keeps: the settings', less the branch tool where it opens no branch
/// and the rulebook reader where it is handed no rulebook.
pub fn capabilities(app: &App, branches: bool, rulebooks: bool) -> Vec<String> {
  app
    .settings
    .runner
    .capabilities
    .iter()
    .filter(|c| (branches || c.as_str() != BRANCHES) && (rulebooks || c.as_str() != RULEBOOKS))
    .cloned()
    .collect()
}

// Agency's role sessions, and the seat a run goes out as.

/// What a run holds of agency under this kind: a session's id.
pub const SESSION: &str = "session";

/// Whether a run still stands running: a branch of it waits for its road and its card only while it does.
pub fn runs(app: &App, run: i64) -> Result<bool, String> {
  app
    .store
    .research_run(run)
    .map(|row| row.state == ResearchRunState::Running)
    .map_err(|why| format!("research run {run} was not read: {why:?}"))
}

/// A session ended once its turn is over: an end answered busy asked again until it goes through, however
/// long the turn it is in takes.
pub async fn end_session(app: &App, run: i64, session: &str) {
  end_session_held((&app.peers, &app.store), (run, SESSION), session).await;
}

/// A session ended as `end_session` ends one, its hold let go under the owner and the kind it is kept under.
pub async fn end_session_held((peers, store): (&Peers, &Store), (run, kind): (i64, &str), session: &str) {
  loop {
    match peers.end_session(session).await {
      Ok(()) => break,
      Err(Ending::Busy) => tokio::time::sleep(peers.paces().end).await,
      Err(Ending::Failed(why)) => {
        eprintln!("bmo-research: the {kind} {session} held under {run} was not ended: {why}");
        break;
      }
      // Agency never answered before this unit's stop: the hold stays for the next start to end.
      Err(Ending::Away(why)) => {
        eprintln!("bmo-research: the {kind} {session} held under {run} was not ended: {why}");
        return;
      }
    }
  }
  let _ = store.let_go(run, kind, session);
}

/// What a session is started with.
pub struct Start<'a> {
  pub line: &'a str,
  /// The role the session runs as, and the seat of it it goes out on: that seat's row gives the session its
  /// road, its effort and the machine it stands on.
  pub role: &'a str,
  pub seat: &'a Seat,
  pub system: &'a str,
  pub record: &'a Value,
  pub capabilities: &'a [String],
  /// The card demand every turn of the session stands on, where its run or branch holds one.
  pub demand: Option<i64>,
}

/// A role's session started on agency's line as the seat its run goes out as, its id kept as the run's hold.
/// The start names the role and its seat, from which agency reads the road, the effort and the machine, and no
/// folder, which is the line's own, and no bound, so agency cuts none of its turns (`docs/runner.md`,
/// 「Nothing of a run is clocked」). It asks no slot and holds no place in the role's line.
pub async fn start_session(app: &App, run: i64, start: &Start<'_>) -> Result<String, Fault> {
  let mut body = start.seat.start(start.role);
  body["line"] = json!(start.line);
  body["systemPrompt"] = json!(start.system);
  body["labels"] = json!({ "research": start.record });
  body["toolsAllowed"] = json!(start.capabilities);
  match start.demand {
    Some(demand) => body["demandId"] = json!(demand),
    None => body
      .as_object_mut()
      .expect("a start is an object")
      .extend(app.settings.engine.agency_terms()),
  }
  let session = app.peers.start_session(&body).await?;
  let _ = app.store.hold(run, SESSION, &session);
  Ok(session)
}

/// What a turn is sent with beside its prompt.
pub struct Turn<'a> {
  pub name: &'a str,
  pub title: &'a str,
  pub chat: i64,
}

/// A turn's body: its prompt and the parts that are the turn's own — a fresh resume, its run's name, its
/// title, its room, no words heard and no variables. Its road, its effort and its folder are its session's.
pub fn turn_body(prompt: &str, turn: &Turn<'_>) -> Value {
  json!({
    "prompt": prompt,
    "resume": { "kind": "fresh" },
    "name": turn.name,
    "title": turn.title,
    "chat": turn.chat,
    "hearsWords": false,
    "variables": {},
  })
}

// The ending of a turn agency stopped because the demand it stood on lost its card.
const CARD_TAKEN: &str = "card-taken";

/// How agency names a turn it gave up on: one that made no progress, and one whose program is gone.
const GIVEN_UP: [&str; 2] = ["stalled", "program-lost"];

// The lines a result's head opens with.
const HEAD_LINES: [&str; 2] = ["ANSWERED:", "TITLE:"];

/// What a turn wrote, whole (`docs/runner.md`, 「What a turn wrote」): where its text holds more than its
/// answer, which may be its last block alone, the text from the last result head it opens, or all of it where
/// it opens none; its answer otherwise, and its text where it names no answer.
pub fn written(turn: &Value) -> String {
  let text = turn["text"].as_str().unwrap_or_default();
  let from_head = &text[head_start(text)..];
  match turn["answer"].as_str().filter(|answer| !answer.trim().is_empty()) {
    Some(answer) if from_head.trim().len() > answer.trim().len() && from_head.contains(answer.trim()) => {
      from_head.to_owned()
    }
    Some(answer) => answer.to_owned(),
    None => from_head.to_owned(),
  }
}

// Where the last result head of a text begins: its last head line, or the first of the head lines standing
// right above that one, blank lines apart at most; the start where the text holds none.
fn head_start(text: &str) -> usize {
  let mut start = None;
  let mut offset = text.len();
  for line in text.split_inclusive('\n').rev() {
    offset -= line.len();
    let line = line.trim_start();
    if HEAD_LINES.iter().any(|head| line.starts_with(head)) {
      start = Some(offset);
    } else if start.is_some() && !line.is_empty() {
      break;
    }
  }
  start.unwrap_or(0)
}

// The value of a head line, such as `TITLE: <it>`, where the result writes one.
fn head_line<'a>(result: &'a str, name: &str) -> Option<&'a str> {
  result
    .lines()
    .find_map(|line| line.trim().strip_prefix(name).map(str::trim))
    .filter(|value| !value.is_empty())
}

// The run.

/// Why a research is not sent out: the ask does not read, nothing can carry it now (a unit it needs could not
/// be reached or failed on its side), a unit it needs refused what it was asked, or the runner failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
  Ask(String),
  Unavailable(String),
  Upstream(String),
  Failed(String),
}

impl Refused {
  /// The refusal's sentence.
  pub fn why(&self) -> &str {
    match self {
      Refused::Ask(why) | Refused::Unavailable(why) | Refused::Upstream(why) | Refused::Failed(why) => why,
    }
  }
}

/// Why an ask is refused before anything is looked up.
pub fn ask_fault(ask: &ResearchRunAsk) -> Option<String> {
  if !KEYS.contains(&ask.key.as_str()) {
    return Some(format!("{} is no research key: {}", ask.key, KEYS.join(", ")));
  }
  if ask.query.trim().is_empty() {
    return Some("a research asks a question".to_string());
  }
  if ask.key == references::KEY {
    if said(&ask.preset).is_some() || !ask.include.is_empty() {
      return Some("a references research carries no map".to_string());
    }
    if let Err(why) = references::ask(ask) {
      return Some(why);
    }
  }
  (said(&ask.provider).is_some() && said(&ask.model).is_none())
    .then(|| "a research names its provider only with its model".to_string())
}

/// The road an ask names, under the provider a role holds its model where it names a model alone
/// (`provider_holding`).
fn named_road(held: &Value, ask: &ResearchRunAsk) -> Option<(String, String)> {
  match (said(&ask.provider), said(&ask.model)) {
    (Some(provider), Some(model)) => Some((provider.to_owned(), model.to_owned())),
    (None, Some(model)) => Some((provider_holding(held, model).unwrap_or_default(), model.to_owned())),
    (Some(_), None) | (None, None) => None,
  }
}

/// The seats a run may go out on, read off its role's configuration (`docs/runner.md`, 「One run, step by
/// step」).
pub fn run_seats(held: &Value, ask: &ResearchRunAsk) -> Vec<Seat> {
  let named = named_road(held, ask);
  seats(held, named.as_ref().map(|(provider, model)| (provider.as_str(), model.as_str())))
}

/// The seats a run being launched may go out on, its role read from agency; else why it cannot start and
/// whether that is for now only.
async fn launch_seats(app: &App, role: &str, ask: &ResearchRunAsk) -> Result<Vec<Seat>, (String, bool)> {
  let read = app
    .peers
    .role(role, said(&ask.asked_by))
    .await
    .map_err(|fault| (format!("agency's role {role} was not read: {fault}"), fault.lost))?;
  let named = named_road(&read, ask);
  let named = named.as_ref().map(|(provider, model)| (provider.as_str(), model.as_str()));
  // Unavailable, so a queued try refused for it goes back uncounted.
  if let Some(why) = why_rests(&read, role, named) {
    return Err((why, true));
  }
  Ok(run_seats(&read, ask))
}

/// The provider a role holds a model under: that of the first of its agents that is switched on and names
/// that model, else the provider the role stands on now, else its first switched-on agent's.
pub fn provider_holding(role: &Value, model: &str) -> Option<String> {
  let agents = role["agents"].as_array().map(Vec::as_slice).unwrap_or_default();
  let seated = || agents.iter().filter(|agent| agent["enabled"].as_bool() != Some(false));
  let provider = |agent: &Value| agent["provider"].as_str().filter(|p| !p.is_empty()).map(str::to_owned);
  seated()
    .find(|agent| agent["model"].as_str() == Some(model))
    .and_then(provider)
    .or_else(|| role["provider"].as_str().filter(|p| !p.is_empty()).map(str::to_owned))
    .or_else(|| seated().find_map(provider))
}

fn note(app: &App, run: i64, kind: &str, text: &str) {
  if app.replaying(run) {
    return;
  }
  if let Err(why) = app.store.log_research(run, kind, text) {
    eprintln!("bmo-research: research {run}'s log: {why}");
  }
}

/// Who a run is asked for, which decides how its result is filed and told: a room, told its end with a link
/// to a document of the result; or the daemon's deep dive, whose result is held to its shape and filed as a
/// page the daemon finishes (`docs/runner.md`, 「The deep dive's page」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filing {
  Room,
  Page(PageAsk),
  /// A reference dossier: filed as a `search` document for the drawing service, with no room told.
  References,
}

/// What a deep dive asks of its run's page: the section headings its shape holds and its opening's, in every
/// language a result may be written in, the line under its title saying where the research came from, in
/// English markdown, and the earlier run whose result the run continues from, where it continues one
/// (`docs/runner.md`, 「A run that continues」).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageAsk {
  /// The archive's category for the page: the item's shape.
  pub category: String,
  pub sections: Vec<String>,
  pub opening: Vec<String>,
  pub origin: Option<String>,
  pub continues: Option<i64>,
  /// The platform's age floor an advisory is judged against, as the run's question names it; none where no
  /// floor stands or the shape is not an advisory.
  pub floor: Option<String>,
}

/// The result a run continues from: the earlier run's, as the ledger keeps it, and the index of the first of
/// the key's rounds still to ask.
#[derive(Debug, Clone)]
struct Continued {
  from: i64,
  written: String,
  round: usize,
  /// The map the earlier run was asked with, which the run is held to in its turn.
  mapped: Option<Mapped>,
  /// The nodes the runs before already dug into by a pass that answered.
  dug: Vec<String>,
  /// The nodes their passes added to the result, dug or not.
  added: Vec<String>,
}

/// The index of the first of `rounds` the chain ending in `run` has left to ask: the one after the last any
/// run of the chain answered, each run's own answers read before those of the run it continued; none of them
/// where none answered; a run of the chain that does not read fails the count, naming it.
pub fn rounds_left(app: &App, run: i64, rounds: &[String]) -> Result<usize, String> {
  let mut at = Some(run);
  let mut seen = Vec::new();
  while let Some(id) = at.filter(|id| !seen.contains(id)) {
    seen.push(id);
    let row = app
      .store
      .research_run(id)
      .map_err(|why| format!("research run {id}, in the chain of run {run}, was not read: {why:?}"))?;
    if let Some(last) = row.answered.iter().rev().find_map(|name| rounds.iter().position(|r| r == name)) {
      return Ok(last + 1);
    }
    at = row.continues;
  }
  Ok(0)
}

/// What a node pass is kept as among what a run answered, before its node's key, and what a node a pass added
/// is kept as.
const PASS_OF: &str = "node:";
const ADDED: &str = "added:";

/// What the chain's node passes did: the nodes they dug into and the nodes they added, each in turn from the
/// first run's.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Passes {
  pub dug: Vec<String>,
  pub added: Vec<String>,
}

/// The node passes of the chain ending in `run`.
pub fn passes_of(app: &App, run: i64) -> Result<Passes, String> {
  let mut at = Some(run);
  let mut seen = Vec::new();
  let mut chain = Vec::new();
  while let Some(id) = at.filter(|id| !seen.contains(id)) {
    seen.push(id);
    let row = app
      .store
      .research_run(id)
      .map_err(|why| format!("research run {id}, in the chain of run {run}, was not read: {why:?}"))?;
    at = row.continues;
    chain.push(row.answered);
  }
  let kept = |kind: &str| {
    chain
      .iter()
      .rev()
      .flatten()
      .filter_map(|name| name.strip_prefix(kind))
      .map(str::to_owned)
      .collect()
  };
  Ok(Passes {
    dug: kept(PASS_OF),
    added: kept(ADDED),
  })
}

/// The nodes still to be dug into, in turn (`docs/runner.md`, 「The node passes」): those `left` by the passes of
/// the runs before, the run's own as its preset orders them, then those its passes added, each once, `most`
/// passes in all with those already `dug`.
pub fn node_order(
  left: &[String],
  required: &[String],
  added: &[String],
  dug: &[String],
  most: usize,
) -> Vec<String> {
  let mut order: Vec<String> = Vec::new();
  for key in left.iter().chain(required).chain(added) {
    if !dug.contains(key) && !order.contains(key) {
      order.push(key.clone());
    }
  }
  order.truncate(most.saturating_sub(dug.len()));
  order
}

/// What a deep dive's run continues from, where the run it names wrote a result to the same question.
fn continued(app: &App, ask: &ResearchRunAsk, filing: &Filing) -> Result<Option<Continued>, String> {
  let Filing::Page(page) = filing else {
    return Ok(None);
  };
  let Some(earlier) = page.continues else {
    return Ok(None);
  };
  let row = app
    .store
    .research_run(earlier)
    .map_err(|why| format!("research run {earlier}, which the try continues, was not read: {why:?}"))?;
  let Some(written) = row.written.clone().filter(|w| !w.trim().is_empty()) else {
    return Ok(None);
  };
  if row.state != ResearchRunState::Closed || row.query.trim() != ask.query.trim() {
    return Ok(None);
  }
  let rounds = words::runner().rounds.get(&ask.key).map(|p| p.rounds.as_slice()).unwrap_or_default();
  let passes = passes_of(app, row.id)?;
  // What the runner wrote for a node nothing was established on is taken out, so this run tries it again.
  let marks = ["ko", "en"].map(unestablished);
  Ok(Some(Continued {
    from: row.id,
    written: mindmap::without_nodes(&written, &marks),
    round: rounds_left(app, row.id, rounds)?,
    mapped: row.preset.zip(row.nodes).map(|(preset, map)| Mapped { preset, map }),
    dug: passes.dug,
    added: passes.added,
  }))
}

/// What the name of a section ends in where the runner wrote it for a node nothing was established on.
fn unestablished(language: &str) -> String {
  format!(" ({})", words::search_document(language).not_established)
}

// What the run wrote, kept unless a replay is walking past where it was kept; `what` names it in the log.
fn keep_written(app: &App, run: i64, what: &str, written: &str) {
  if app.replaying(run) {
    return;
  }
  if let Err(why) = app.store.keep_research_written(run, written) {
    eprintln!("bmo-research: research {run}'s {what} was not kept: {why}");
  }
}

// A round or a node pass counted as answered, unless a replay is walking past it.
fn keep_answered(app: &App, run: i64, round: &str) {
  if app.replaying(run) {
    return;
  }
  if let Err(why) = app.store.keep_round_answered(run, round) {
    eprintln!("bmo-research: research {run}'s answered {round} was not kept: {why}");
  }
}

/// A step of a run that did not finish.
enum Step {
  Nodes,
  Rounds,
  Fill,
  Review,
  /// The rewrite or the settle, with the faults it was asked to correct.
  Rewrite(Vec<String>),
}

/// A run under way: what it was composed of and what it holds.
struct Going {
  run: i64,
  ask: ResearchRunAsk,
  /// The question as its model is handed it, in English (「The request」).
  question: String,
  filing: Filing,
  line: &'static str,
  /// The seats its role's configuration gave it when the run was asked, in that order: the walk starts at the
  /// first and moves on every one whose road cannot carry the run now.
  seats: Vec<Seat>,
  /// The role every session of the run is started as.
  role: String,
  system: String,
  /// The review's instructions, composed with the run's, which is what its reviewer sits under. Empty for a
  /// references run, which is reviewed by no one.
  review: String,
  /// The request the run's first turn goes out with, set once: at the launch where the map was known then,
  /// and after the choice turn where the run picks its own preset (「The mind map」).
  prompt: OnceLock<String>,
  held: Held,
  kept: KeyDefaults,
  rulebooks: Vec<String>,
  capabilities: Vec<String>,
  /// The subject a references run builds its dossier for, or none.
  reference: Option<ReferenceAsk>,
  /// The earlier result the run continues from, or none.
  continued: Option<Continued>,
  /// The map the run is held to, set once the same way as the request; none where the run carries no map.
  mapped: OnceLock<Mapped>,
  /// Whether the run picks its own preset in its choice turn (`docs/runner.md`, 「The mind map」).
  chooses: bool,
  /// The first loss the run met, what it stands on going away (「A cut run」), or none.
  lost: Mutex<Option<String>>,
  /// The steps a room's run left unfinished, which its document says (「A step left unfinished」).
  unfinished: Mutex<Vec<Step>>,
  /// The account or the unit the run is asked for, its document filed for; none files nothing.
  owner: Option<Owner>,
  /// The turns of the run's own its journal holds and its flow has not come to again; empty for a new run.
  journal: Mutex<BTreeMap<String, TurnRow>>,
}

impl Going {
  /// Whether the run's flow has journaled turns still to come to.
  fn journaled(&self) -> bool {
    !self.journal.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
  }

  /// The journal's row of the turn `name`, taken as the flow comes to it; the replay is over with the last.
  fn take_journaled(&self, app: &App, name: &str) -> Option<TurnRow> {
    let mut journal = self.journal.lock().unwrap_or_else(|e| e.into_inner());
    let row = journal.remove(name);
    if journal.is_empty() {
      app.replayed(self.run);
    }
    row
  }

  /// The request the run's first turn goes out with. It is set before that turn wherever it is read: at the
  /// launch for a run whose map was known then, and by its choice turn for one that picks its own.
  fn task(&self) -> &str {
    self.prompt.get().expect("the run's request is composed before its first turn")
  }

  /// The map the run is held to, or none.
  fn map(&self) -> Option<&Mapped> {
    self.mapped.get()
  }

  /// The nodes of the run's map `result` lacks.
  fn lacking(&self, result: &str) -> Vec<&PresetNode> {
    self.map().map_or_else(Vec::new, |held| mindmap::lacking(result, &held.map))
  }

  /// A result as the fill reads it, the nodes of the run's map it lacks among its gaps.
  fn reading(&self, result: &str) -> crate::fill::Reading {
    let language = document::run_language(self.ask.language.as_deref(), &self.ask.query);
    crate::fill::Reading::read(result).lacking(&self.lacking(result), language)
  }

  /// A loss the run met, kept where it is the first.
  fn lose(&self, why: &str) {
    let mut lost = self.lost.lock().unwrap_or_else(|e| e.into_inner());
    if lost.is_none() {
      eprintln!("bmo-research: research {}: what it stands on went away: {why}", self.run);
      *lost = Some(why.to_owned());
    }
  }

  /// A failure of agency's said after what it stopped, kept as a loss where it is one; the sentence either
  /// way.
  fn met(&self, fault: Fault, what: &str) -> String {
    let why = format!("{what}: {fault}");
    if fault.lost {
      self.lose(&why);
    }
    why
  }

  /// A step that did not finish, kept for a room's run, whose document says it.
  fn leave(&self, step: Step) {
    if self.filing == Filing::Room {
      self.unfinished.lock().unwrap_or_else(|e| e.into_inner()).push(step);
    }
  }

  fn loss(&self) -> Option<String> {
    self.lost.lock().unwrap_or_else(|e| e.into_inner()).clone()
  }

  /// The standing a run's first turn goes out in: its own, for a run that researches from the question, and the
  /// rounds' for one that takes an earlier result as its first answer (`docs/runner.md`, 「A run that
  /// continues」).
  fn first(&self, road: &Road) -> Seating {
    let writer = Seating::of(road, self);
    let rounds = words::runner().rounds.contains_key(&self.ask.key);
    match self.continued.is_some() && rounds {
      true => writer.bounded(),
      false => writer,
    }
  }
}

/// The run's road once its seat is settled: the provider and model its sessions go out on and the record they
/// carry.
struct Road {
  provider: String,
  model: String,
  record: Value,
}

/// A turn of a run's own, journaled under its name before each send of it (`docs/store.md`,
/// `research_turns`).
pub struct Journaled<'a> {
  pub name: &'a str,
  /// The key of the send in flight the first send takes up; none sends it anew.
  pub attach: Option<String>,
}

/// A turn sent into a session and answered once it ends, sent again for as long as it ends with its card taken:
/// what such a turn wrote is unfinished, and agency holds the next until its demand is granted again
/// (`docs/runner.md`, 「A turn's send」).
pub async fn sent_turn(
  app: &App,
  run: i64,
  session: &str,
  body: &Value,
  mut journaled: Option<Journaled<'_>>,
) -> Result<Value, Fault> {
  loop {
    let mut body = body.clone();
    if let Some(turn) = &mut journaled {
      let key = match turn.attach.take() {
        Some(key) => key,
        None => turn_key()?,
      };
      app
        .store
        .keep_turn_sent(run, turn.name, session, &key)
        .map_err(|why| Fault::kept(format!("the turn {} was not journaled: {why}", turn.name)))?;
      body["key"] = json!(key);
    }
    let answered = app.peers.send_turn(session, &body).await?;
    match answered["ending"].as_str() {
      Some(CARD_TAKEN) => {}
      // What a turn agency gave up on wrote is not its answer.
      Some(ending) if GIVEN_UP.contains(&ending) => {
        let why = said_why(&answered).map(|why| format!(": {why}")).unwrap_or_default();
        return Err(Fault::lost(format!("the turn ended {ending}{why}")));
      }
      _ => return Ok(answered),
    }
    note(
      app,
      run,
      "turn",
      "The turn's card was taken: it is asked again once its card is granted again.",
    );
    crate::engine::card_taken(app, run);
  }
}

/// One research sent out (`docs/runner.md`, 「One run, step by step」): composed, its seats read off its role's
/// configuration, and the rest carried on in the background; answered at once with the road of the first seat,
/// which the run goes out on unless no road of it can carry it. A run asked for a room queues its end for it; a
/// deep dive's tells nothing. A run handed its place's demand stands on it: its sessions name it and agency asks
/// no card of its own. The run is kept for `owner`, whose owner relation is written on it and whose document
/// it files; a run naming none files nothing (`docs/runner.md`, 「The document」). Its map may be one of the
/// presets `label` owns, or those of the owner its room is paired with where no label is given.
pub async fn launch(
  app: Arc<App>,
  ask: ResearchRunAsk,
  filing: Filing,
  owner: Option<Owner>,
  label: Option<&str>,
) -> Result<ResearchRun, Refused> {
  let tells = filing == Filing::Room;
  if let Some(why) = ask_fault(&ask) {
    return Err(Refused::Ask(why));
  }
  if app.peers.lacks(DOCUMENTS).await {
    return Err(Refused::Unavailable("nothing here files documents, so no research is taken".to_owned()));
  }
  let reference = if ask.key == references::KEY {
    Some(references::ask(&ask).map_err(Refused::Ask)?)
  } else {
    None
  };
  let line = LINE;
  let (held, _) = held(&app).map_err(Refused::Failed)?;
  let kept = held.key(&ask.key).map_err(Refused::Failed)?;
  let (system, rulebooks) = if reference.is_some() {
    let tools = ToolHost::new(&app.settings).listing("web").await.map_err(|why| {
      Refused::Unavailable(format!("the references run's instructions are not composed: {why}"))
    })?;
    (
      references_instructions(&tools).map_err(Refused::Failed)?,
      vec![words::runner().search.references.clone()],
    )
  } else {
    let tools = ToolHost::new(&app.settings)
      .listing("web")
      .await
      .map_err(|why| Refused::Unavailable(format!("the search's instructions are not composed: {why}")))?;
    (
      search_instructions(&tools).map_err(Refused::Failed)?,
      words::runner().search.on_request.clone(),
    )
  };
  // A review whose rulebook is not placed, or lacks the section it is read by, is a broken prompt: the run
  // is refused before anything is asked rather than researched and then found unreviewable.
  let review = match reference {
    Some(_) => String::new(),
    None => review_instructions().map_err(Refused::Failed)?,
  };
  let continued = continued(&app, &ask, &filing);
  let label = match (label, ask.room_id.filter(|room| *room != 0)) {
    (Some(label), _) => Some(label.to_owned()),
    (None, Some(room)) => app.store.room_owner(room).map_err(Refused::Failed)?,
    (None, None) => None,
  };
  // A room's search that names no preset and continues no earlier run takes its owner's default, and where
  // there is none picks its own map in its choice turn (`docs/runner.md`, 「The mind map」): its map and its
  // request then stand only once that turn is answered.
  let unnamed = filing == Filing::Room
    && ask.key == SEARCH
    && said(&ask.preset).is_none()
    && matches!(&continued, Ok(None));
  let default = match label.as_deref().filter(|_| unnamed) {
    Some(label) => app.store.owned_default(label).map_err(Refused::Failed)?,
    None => None,
  };
  let chooses = unnamed && default.is_none();
  let mapped = match (&continued, default) {
    (Ok(Some(earlier)), _) => earlier.mapped.clone(),
    (_, Some((name, _))) => {
      let (preset, _) = app
        .store
        .preset_for(label.as_deref(), &name)
        .map_err(|why| Refused::Failed(format!("the preset {name} was not read: {why:?}")))?;
      Some(held_map(preset, &ask.include).map_err(Refused::Ask)?)
    }
    (_, None) => mapped(&app, &ask, label.as_deref())?,
  };
  // The model is handed the question in English; a room's result is written in the language it was asked in, so
  // that language follows it, while a page's and a dossier's languages are their own.
  let what = format!("the question of a {} research", ask.key);
  let question = match &filing {
    Filing::Room => {
      let language = document::run_language(ask.language.as_deref(), &ask.query);
      english::question(&app.peers, &ask.query, &what, language).await
    }
    Filing::Page(_) | Filing::References => english::english(&app.peers, &ask.query, &what).await,
  };
  let launched = Launched {
    ask: ask.clone(),
    filing,
    question,
    held,
    kept,
    system,
    review,
    rulebooks,
    chooses,
  };
  let record = serde_json::to_value(&launched)
    .map_err(|e| Refused::Failed(format!("the run's launch could not be kept: {e}")))?;
  let options = options_text(&ask.options);
  let run = app
    .store
    .open_research_run(&NewResearchRun {
      key: &ask.key,
      line,
      query: ask.query.trim(),
      language: said(&ask.language),
      asker: said(&ask.asker),
      asked_by: said(&ask.asked_by),
      options: options.as_deref(),
      room_id: ask.room_id.filter(|room| *room != 0),
      provider: said(&ask.provider).unwrap_or_default(),
      model: said(&ask.model).unwrap_or_default(),
      branches_allowed: kept.branches,
      tells,
      owner,
      preset: mapped.as_ref().map(|m| m.preset.as_str()),
      nodes: mapped.as_ref().map(|m| &m.map),
    })
    .map_err(Refused::Failed)?;
  if let Err(why) = app.store.keep_launched(run, &record) {
    let _ = app.store.close_research_run(run, "failed", Some(&why), None);
    return Err(Refused::Failed(why));
  }
  crate::relations::own(&app, owner, &crate::relations::Object::Run(run)).await;
  note(&app, run, "asked", &format!("Research on {}: {}", ask.key, ask.query.trim()));
  let refuse = |why: String, lost: bool| {
    note(&app, run, "ended", &format!("The research was refused: {why}"));
    let _ = app.store.close_research_run(run, "failed", Some(&why), None);
    if lost { Refused::Unavailable(why) } else { Refused::Upstream(why) }
  };
  let continued = match continued {
    Ok(continued) => continued,
    Err(why) => return Err(refuse(why, false)),
  };
  if let Some(earlier) = &continued {
    let _ = app.store.keep_continues(run, earlier.from);
    let rounds = words::runner().rounds.get(&ask.key).map(|p| p.rounds.as_slice()).unwrap_or_default();
    let from = match rounds.get(earlier.round) {
      Some(round) => format!("from the round {round}"),
      None => "with no round left".to_string(),
    };
    note(
      &app,
      run,
      "asked",
      &format!("The research continues from what run {} wrote, {from}.", earlier.from),
    );
  }
  let role = app.settings.runner.role().to_owned();
  let seats = match launch_seats(&app, &role, &ask).await {
    Ok(seats) => seats,
    Err((why, unavailable)) => return Err(refuse(why, unavailable)),
  };
  // Nothing stands for the run at agency yet: its first session starts once a road of its role can carry it,
  // which the walk in `go` settles. The answer names the road of the first seat it was read for; the road the
  // run went out on stands in its row from its first session.
  let first = seats.first();
  let answer = ResearchRun {
    run_id: run,
    key: ask.key.clone(),
    state: ResearchRunState::Waiting,
    provider: first.map(|seat| seat.provider.clone()).unwrap_or_default(),
    model: first.map(|seat| seat.model.clone()).unwrap_or_default(),
  };
  let going = app
    .store
    .research_run(run)
    .map_err(|why| format!("research run {run} was not read: {why:?}"))
    .and_then(|row| assemble(&app, &row, launched, seats))
    .map_err(|why| refuse(why, false))?;
  let signal = app.run_stop_signal(run);
  tokio::spawn(go(app, going, signal, None));
  Ok(answer)
}

/// What a run was launched with, kept while it is open so a later process composes the same run
/// (`docs/store.md`, `research_runs`).
#[derive(Serialize, Deserialize)]
struct Launched {
  ask: ResearchRunAsk,
  filing: Filing,
  question: String,
  held: Held,
  kept: KeyDefaults,
  system: String,
  review: String,
  rulebooks: Vec<String>,
  chooses: bool,
}

/// A run under way composed from what it was launched with, its row and the seats of its role; the turns its
/// journal holds are replayed, none for a new run.
fn assemble(
  app: &App,
  row: &ResearchRunRow,
  launched: Launched,
  seats: Vec<Seat>,
) -> Result<Going, String> {
  let Launched {
    ask,
    filing,
    question,
    held,
    kept,
    system,
    review,
    rulebooks,
    chooses,
  } = launched;
  let run = row.id;
  let reference = match ask.key == references::KEY {
    true => Some(references::ask(&ask)?),
    false => None,
  };
  let continued = continued(app, &ask, &filing)?;
  // The row's map is the one the run is held to, whatever its preset is named by now.
  let mapped = row.preset.clone().zip(row.nodes.clone()).map(|(preset, map)| Mapped { preset, map });
  let chooses = chooses && mapped.is_none();
  let prompt = match &reference {
    Some(reference) => Some(references_request(&ask, &question, reference, kept)),
    None if !chooses => Some(request(&ask, &question, kept, mapped.as_ref().map(|m| &m.map))),
    None => None,
  };
  // A branch's turns are its own, asked for again by the branch.
  let branch = format!("research-{run}-branch-");
  let mut journal: BTreeMap<String, TurnRow> = app
    .store
    .research_turns(run)?
    .into_iter()
    .filter(|turn| !turn.name.starts_with(&branch))
    .map(|turn| (turn.name.clone(), turn))
    .collect();
  if !chooses {
    journal.remove(&preset_turn(run));
  }
  if !journal.is_empty() {
    app.replay(run);
  }
  Ok(Going {
    run,
    capabilities: capabilities(app, kept.branches > 0, !rulebooks.is_empty()),
    ask,
    question,
    filing,
    line: LINE,
    seats,
    role: app.settings.runner.role().to_owned(),
    system,
    review,
    prompt: prompt.map(OnceLock::from).unwrap_or_default(),
    held,
    kept,
    rulebooks,
    reference,
    continued,
    mapped: mapped.map(OnceLock::from).unwrap_or_default(),
    chooses,
    lost: Mutex::new(None),
    unfinished: Mutex::default(),
    owner: row.owner,
    journal: Mutex::new(journal),
  })
}

// The name of the turn a run picks its own preset in.
fn preset_turn(run: i64) -> String {
  format!("research-{run}-preset")
}

/// The run to its end: its seat settled and its first session started, or `resumed` as it went out before a
/// restart, then its first answer, its rounds, its sessions ended, its document filed, closed in the ledger and
/// told to its room. This unit's stop leaves the work where it stands, for the next start to take up.
async fn go(app: Arc<App>, going: Going, signal: Arc<tokio::sync::Notify>, resumed: Option<(Road, Seat)>) {
  let run = going.run;
  let mut sitting = Sitting::new();
  let mut model = said(&going.ask.model).unwrap_or_default().to_owned();
  let worked = async {
    let road = match resumed {
      Some((road, seat)) => {
        let card = card_for(&app, &going, &seat).await;
        sitting.demand = card;
        sitting.asked = card;
        sitting.seat = Some(seat);
        road
      }
      None => settled(&app, &going, &mut sitting).await?,
    };
    model.clone_from(&road.model);
    carried(&app, &going, &road, &mut sitting).await
  };
  let result = tokio::select! {
    biased;
    () = app.stop.wait() => None,
    () = signal.notified() => Some(Err(STOPPED.to_owned())),
    result = worked => Some(result),
  };
  // A failure met while a stop is asked may be the stop's own, so the run is left to be walked again.
  let Some(result) = result.filter(|result| result.is_ok() || !app.stop.asked()) else {
    app.run_stopped(run);
    return;
  };
  app.replayed(run);
  crate::branches::end_unclaimed(&app, run).await;
  // The session the run last stood in is ended once its work has come to its end; every session before it was
  // ended as the next took its place (`docs/runner.md`, 「Ending a session」).
  if let Some(session) = sitting.session.take() {
    end_session(&app, run, &session).await;
  }
  // The card the run asked for its road is read once more and then given back: the master is asked for it no
  // more afterwards, and a try's end is judged on whether the card still carried the run.
  if let Some(demand) = sitting.asked.take() {
    crate::engine::read_before_giving_back(&app, run, demand).await;
    pay_back(&app, Some(demand)).await;
  }
  ended(&app, &going, &model, result).await;
  app.run_stopped(run);
}

/// The reason a run's row is closed with where its owner stopped it.
pub const STOPPED: &str = "stopped by its owner";

/// The run's seat settled and its first session started (`docs/runner.md`, 「One run, step by step」): the seats
/// its role's configuration gave it walked in their order, each asked for a session of the standing the run's
/// first turn goes out in, its card asked of the card master first where its road is one the engine watch names. A
/// seat whose road cannot carry the run now is passed over for the next; once every road of it is closed the run
/// waits, its role's configuration read again, however long that takes and for as long as the run stands.
/// Answers the road the run went out on, or why it never went out.
async fn settled(app: &App, going: &Going, sitting: &mut Sitting) -> Result<Road, String> {
  let run = going.run;
  let mut waits = 0;
  loop {
    // The card this walk asks belongs to the seat it was asked for and is paid back when the walk moves off it.
    let mut asked: Option<i64> = None;
    // Each seat this walk passed over, with why, which the log says beside the road the run went out on.
    let mut passed: Vec<String> = Vec::new();
    for seat in seats_of(app, going).await {
      match standing(app, run) {
        Ok(true) => {}
        Ok(false) => {
          pay_back(app, asked.take()).await;
          return Err("the run was closed before it went out".to_string());
        }
        Err(why) => {
          pay_back(app, asked.take()).await;
          return Err(why);
        }
      }
      let road = road_of(app, going, &seat).await?;
      let first = going.first(&road);
      pay_back(app, asked.take()).await;
      asked = card_for(app, going, &seat).await;
      let demand = asked;
      match started_on(app, going, &seat, demand, &first).await {
        Ok(session) => {
          let agent = seat.agent.clone().unwrap_or_else(|| "no seat of it".to_owned());
          // The road the run went out on is the one its row keeps: a seat passed over left none behind.
          let _ = app.store.keep_research_road(run, &road.provider, &road.model, &road.record);
          keep_seat(app, run, &seat);
          let _ = app.store.research_running(run);
          sitting.demand = demand;
          sitting.asked = asked;
          sitting.session = Some(session);
          sitting.started = Some(first);
          let over = match passed.is_empty() {
            true => String::new(),
            false => format!(" Passed over: {}.", passed.join("; ")),
          };
          note(
            app,
            run,
            "admitted",
            &format!(
              "Let in on {} · {} as {agent}, on {}.{over}",
              road.provider,
              road.model,
              seat.ground.said()
            ),
          );
          sitting.seat = Some(seat);
          return Ok(road);
        }
        // The road cannot carry the run: the next seat of the role is asked in its place.
        Err(fault) if fault.closed => {
          passed.push(format!(
            "{} · {} on {}, {}",
            seat.provider,
            seat.model,
            seat.ground.said(),
            fault.why
          ));
          continue;
        }
        Err(fault) => {
          pay_back(app, asked.take()).await;
          return Err(going.met(fault, "agency started no session for the run"));
        }
      }
    }
    pay_back(app, asked.take()).await;
    waits += 1;
    if waits == 1 {
      let over = match passed.is_empty() {
        true => String::new(),
        false => format!(" Passed over: {}.", passed.join("; ")),
      };
      note(
        app,
        run,
        "admitted",
        &format!("No road of the role can carry the research now, so it waits.{over}"),
      );
    }
    tokio::time::sleep(seat_wait(app, waits)).await;
  }
}

// The seat a run went out on, kept for a later process to start its sessions on.
fn keep_seat(app: &App, run: i64, seat: &Seat) {
  let kept = serde_json::to_value(seat)
    .map_err(|e| e.to_string())
    .and_then(|seat| app.store.keep_seat(run, &seat));
  if let Err(why) = kept {
    eprintln!("bmo-research: research {run}'s seat was not kept: {why}");
  }
}

/// A card this unit asked and no longer stands on given back, where it was asked.
async fn pay_back(app: &App, demand: Option<i64>) {
  if let Some(demand) = demand {
    crate::engine::give_back(app, demand).await;
  }
}

/// Whether a run still stands open: `waiting` while no road of its role carries it, `running` once it went out.
pub fn standing(app: &App, run: i64) -> Result<bool, String> {
  app
    .store
    .research_run(run)
    .map(|row| row.state != ResearchRunState::Closed)
    .map_err(|why| format!("research run {run} was not read: {why:?}"))
}

/// How long a run waits before its role's configuration is read again once no road of it can carry it: the
/// peers' first wait, each next twice the one before, up to their most.
fn seat_wait(app: &App, waits: u32) -> Duration {
  let first = app.settings.agency.away_first_ms.max(1);
  let most = app.settings.agency.away_most_ms.max(first);
  Duration::from_millis(first.saturating_mul(1 << waits.min(10)).min(most))
}

/// What a run's work came to: the result written, or an advisory the scope check judged older than the
/// platform's age floor, which files no document and tells no one.
enum Finished {
  Written(String),
  Skipped(String),
}

/// The run's work on its seat, each session started before the one before is ended: the scope check an
/// advisory's deep dive gets before any research, the first answer, or the earlier result a continuing run
/// takes as its own, then the node passes, the rounds, the whole document, the review and the narration.
/// Answers the run's outcome.
async fn carried(app: &App, going: &Going, road: &Road, sitting: &mut Sitting) -> Result<Finished, String> {
  let writer = Seating::of(road, going);
  let first = match &going.continued {
    Some(earlier) => earlier.written.clone(),
    None => {
      seated(app, going, sitting, &writer, "agency started no session for the run").await?;
      if going.chooses {
        choose_preset(app, going, sitting).await?;
      }
      if let Some(floor) = scope_skip(app, going, sitting).await {
        return Ok(Finished::Skipped(floor));
      }
      first_answer(app, going, sitting).await?
    }
  };
  let first = node_passes(app, going, &writer, sitting, first).await;
  let result = match words::runner().rounds.get(&going.ask.key) {
    Some(process) => rounds(app, going, &writer, process, first, sitting).await?,
    None => {
      if sitting.session.is_none() {
        seated(app, going, sitting, &writer, "agency started no session for the run").await?;
      }
      whole(app, going, sitting, first, None).await
    }
  };
  Ok(Finished::Written(finished(app, going, road, sitting, &writer, result).await?))
}

/// The run's result taken to its document: the review over it, each finding sent back to the run's own
/// standing until the review passes or its sends are spent, and the narration its script lacks. A references
/// run is reviewed by no one and narrated by none, its dossier being read by the drawing service. Answers the
/// document, or why it was never filed (`docs/runner.md`, 「The review」, 「The narration」).
async fn finished(
  app: &App,
  going: &Going,
  road: &Road,
  sitting: &mut Sitting,
  writer: &Seating,
  result: String,
) -> Result<String, String> {
  let document = reviewed(app, going, road, sitting, writer, result).await?;
  if going.reference.is_some() {
    return Ok(document);
  }
  let document = nodes_kept(app, going, document).await;
  let document = unfinished_said(app, going, document).await;
  Ok(narrated(app, going, sitting, &writer.bounded(), document).await)
}

/// The document with each node of the run's map it still lacks, after every ask for it, standing as a section
/// of its own marked as not established, holding what the node was to hold, which the document draws as an item
/// of its unconfirmed part, and kept as what the run wrote (`docs/runner.md`, 「The review」).
async fn nodes_kept(app: &App, going: &Going, document: String) -> String {
  let lacking = going.lacking(&document);
  if lacking.is_empty() {
    return document;
  }
  let run = going.run;
  let language = document::run_language(going.ask.language.as_deref(), &going.ask.query);
  let subject = head_line(&document, "TITLE:").unwrap_or_default();
  let mut sections = Vec::new();
  let mut named = Vec::new();
  for node in lacking {
    let name = mindmap::node_name(node, language);
    let what = format!("What the node {} holds", node.key);
    let holds = match document::has_hangul(&node.holds) {
      true => node.holds.clone(),
      false => worded(app, run, ("node", &what), language, subject, node.holds.clone()).await,
    };
    sections.push(format!("SECTION: {name}{}\nNODE: {}\n- {holds}\n", unestablished(language), node.key));
    named.push(mindmap::node_label(&node.key, name));
  }
  let kept = mindmap::with_sections(&document, &sections.join("\n"));
  keep_written(app, run, "marked result", &kept);
  note(
    app,
    run,
    "node",
    &format!("These nodes stand in the document marked as not established: {}.", named.join(", ")),
  );
  kept
}

/// English `text` in the document's language: translated for a Korean document, and left as written, the log
/// saying under `kind` why `what` was not translated, where the translation does not come.
async fn worded(
  app: &App,
  run: i64,
  (kind, what): (&str, &str),
  language: &str,
  subject: &str,
  text: String,
) -> String {
  if language != "ko" {
    return text;
  }
  match translation::section(app, subject, &text).await {
    Ok(korean) => korean,
    Err(why) => {
      note(app, run, kind, &format!("{what} was not translated, so it stands as written: {why}"));
      text
    }
  }
}

/// The document with an `UNFINISHED:` line for each step the run left unfinished, which the document draws as an
/// item of its unconfirmed part, and kept as what the run wrote (`docs/runner.md`, 「A step left unfinished」).
async fn unfinished_said(app: &App, going: &Going, document: String) -> String {
  let steps = std::mem::take(&mut *going.unfinished.lock().unwrap_or_else(|e| e.into_inner()));
  if steps.is_empty() {
    return document;
  }
  let run = going.run;
  let language = document::run_language(going.ask.language.as_deref(), &going.ask.query);
  let words = words::search_document(language);
  let subject = head_line(&document, "TITLE:").unwrap_or_default();
  let mut lines = Vec::new();
  for step in steps {
    let said = match step {
      Step::Nodes => words.unfinished_nodes.clone(),
      Step::Rounds => words.unfinished_rounds.clone(),
      Step::Fill => words.unfinished_fill.clone(),
      Step::Review => words.unfinished_review.clone(),
      Step::Rewrite(faults) => {
        let what = ("review", "The faults left standing");
        let faults = worded(app, run, what, language, subject, faults.join(" ")).await;
        fill(&words.unfinished_rewrite, &[("faults", &faults)])
      }
    };
    // The line holds the whole item, so a fault or a translation of several lines is folded into it.
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    lines.push(format!("{} {said}", document::UNFINISHED));
  }
  let kept = mindmap::with_sections(&document, &lines.join("\n"));
  keep_written(app, run, "result", &kept);
  kept
}

/// The preset a room's run that names no preset picks in its choice turn (`docs/runner.md`, 「The mind map」):
/// one turn named `research-<run>-preset` listing the presets the store holds, its first non-empty line the
/// chosen preset's name alone. An answer naming no preset, an empty one, or one that did not come back takes
/// the default preset. The map and the request are then fixed and the map kept on the run's row.
async fn choose_preset(app: &App, going: &Going, sitting: &mut Sitting) -> Result<(), String> {
  let ask = &words::runner().preset;
  let presets = app.store.presets().map_err(|why| format!("the presets were not read: {why}"))?;
  let listed: Vec<String> = presets
    .iter()
    .map(|preset| {
      let keys: Vec<&str> = preset.map.nodes.iter().map(|node| node.key.as_str()).collect();
      format!("- {} :: {} :: {}", preset.name, preset.purpose, keys.join(", "))
    })
    .collect();
  let question = fill(&ask.question, &[("presets", &listed.join("\n"))]);
  let prompt = format!("{question}\n\n## The task\n\n{}", going.question);
  let name = preset_turn(going.run);
  let picked = match turn(app, going, sitting, &name, &prompt, Kept::Named).await {
    Ok(text) => {
      let first = text.lines().map(str::trim).find(|line| !line.is_empty());
      match first.filter(|line| presets.iter().any(|preset| preset.name == *line)) {
        Some(chosen) => chosen.to_owned(),
        None => {
          note(
            app,
            going.run,
            "preset",
            &format!(
              "The preset choice named no preset, so the research goes on with the preset {DEFAULT_PRESET}."
            ),
          );
          DEFAULT_PRESET.to_owned()
        }
      }
    }
    Err(why) => {
      note(
        app,
        going.run,
        "preset",
        &format!(
          "The preset choice did not answer, so the research goes on with the preset {DEFAULT_PRESET}: {why}"
        ),
      );
      DEFAULT_PRESET.to_owned()
    }
  };
  let chosen = presets
    .into_iter()
    .find(|preset| preset.name == picked)
    .ok_or_else(|| format!("the preset {picked} is not in the store"))?;
  let mapped = held_map(chosen, &[])?;
  let prompt = request(&going.ask, &going.question, going.kept, Some(&mapped.map));
  app
    .store
    .keep_run_map(going.run, &mapped.preset, &mapped.map)
    .map_err(|why| format!("the run's map was not kept: {why}"))?;
  let _ = going.mapped.set(mapped);
  let _ = going.prompt.set(prompt);
  Ok(())
}

/// The floor an advisory's run is judged older than before its research begins, where its scope turn answers
/// the marker; none for another shape, a run with no floor, or a turn that did not come back, which researches
/// as it stands.
async fn scope_skip(app: &App, going: &Going, sitting: &mut Sitting) -> Option<String> {
  let Filing::Page(page) = &going.filing else {
    return None;
  };
  if page.category != Shape::Advisory.as_str() {
    return None;
  }
  let floor = page.floor.as_deref()?;
  let ask = &words::runner().scope;
  let question = fill(&ask.question, &[("outside", &ask.outside), ("inside", &ask.inside)]);
  let prompt = format!("{question}\n\n## The task\n\n{}", going.question);
  let name = format!("research-{}-scope", going.run);
  match turn(app, going, sitting, &name, &prompt, Kept::Named).await {
    Ok(text) if scope_marker(&text, &ask.outside) => Some(floor.to_owned()),
    Ok(_) => None,
    Err(why) => {
      note(
        app,
        going.run,
        "scope",
        &format!("The scope check did not answer, so the research goes on: {why}"),
      );
      None
    }
  }
}

/// Whether a scope turn's text opens with the marker saying the advisory is older than the floor: its first
/// non-empty line, so a document that merely mentions the words is never read as one.
pub fn scope_marker(text: &str, marker: &str) -> bool {
  text
    .lines()
    .map(str::trim)
    .find(|line| !line.is_empty())
    .is_some_and(|line| line.starts_with(marker))
}

/// What a turn leaves in the ledger beside its name (`docs/store.md`, `research_runs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kept {
  /// The run wrote its result: its text stands as what the run wrote, which a later try continues from.
  Result,
  /// The turn judged what the run wrote — a scope marker, a review's verdict: only its name stands, and what
  /// the run had written stays the result.
  Named,
}

/// One turn into the session the run stands in, answered once it ends however long that takes
/// (`docs/runner.md`, 「A turn's send」): what it wrote, or why it wrote nothing. A turn answered lost is sent
/// once more on a session started again the same way (「Agency lost the session」). `keeps` says whether its text
/// is what the run wrote or its judging of it. A turn the journal holds ended is answered from it with nothing
/// sent or written, and one it holds in flight is sent again into its session under its key.
async fn turn(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  name: &str,
  prompt: &str,
  keeps: Kept,
) -> Result<String, String> {
  let attach = match going.take_journaled(app, name) {
    Some(TurnRow {
      end: Some(TurnEnd::Answered(text)),
      ..
    }) => return Ok(text),
    Some(TurnRow {
      end: Some(TurnEnd::Failed { why, lost }),
      ..
    }) => {
      if lost {
        going.lose(&why);
        // A stop between the turn's end and its notice leaves the room untold.
        told_lost(app, going, &why).await;
      }
      return Err(why);
    }
    Some(TurnRow {
      session: Some(session),
      key: Some(key),
      ..
    }) => {
      sitting.session = Some(session);
      Some(key)
    }
    _ => None,
  };
  let attached = attach.is_some();
  let title = format!("{} research {}", going.line, going.run);
  let body = turn_body(
    prompt,
    &Turn {
      name,
      title: &title,
      chat: going.ask.room_id.unwrap_or(0),
    },
  );
  let what = format!("the turn {name} did not come back");
  // A replay leaves the run with no session until a turn has to be sent.
  if sitting.session.is_none()
    && let Some(started) = sitting.started.clone()
  {
    stood(app, going, sitting, &started, "agency started no session for the run").await?;
  }
  let session = sitting.session.clone().ok_or_else(|| format!("{what}: the run holds no session"))?;
  let journaled = Journaled { name, attach };
  app.replayed(going.run);
  let answered = match sent_turn(app, going.run, &session, &body, Some(journaled)).await {
    Ok(answered) => answered,
    Err(fault) if fault.away => left_to_the_stop().await,
    Err(fault) if fault.lost => {
      let Some(started) = sitting.started.clone() else {
        return Err(turn_faulted(app, going, name, fault, &what).await);
      };
      // Agency's restart took the session from under the run: its end is asked all the same, so the hold is
      // let go, and the turn goes again on one started afresh.
      let gone = sitting.session.clone();
      sitting.lost();
      if let Some(before) = gone.as_deref() {
        end_session(app, going.run, before).await;
      }
      let session = match stood(app, going, sitting, &started, "agency started no session again").await {
        Ok(session) => session,
        Err(why) => {
          let why = format!("{}; {why}", going.met(fault, &what));
          let end = TurnEnd::Failed {
            why: why.clone(),
            lost: true,
          };
          finish_turn(app, going.run, name, &end, None);
          told_lost(app, going, &why).await;
          return Err(why);
        }
      };
      note(
        app,
        going.run,
        "turn",
        &format!("The turn {name} is sent again on a session started again."),
      );
      let journaled = Journaled { name, attach: None };
      match sent_turn(app, going.run, &session, &body, Some(journaled)).await {
        Ok(answered) => answered,
        Err(fault) => return Err(turn_faulted(app, going, name, fault, &what).await),
      }
    }
    Err(fault) => return Err(turn_faulted(app, going, name, fault, &what).await),
  };
  // The turn an earlier process sent has answered, so no branch it opened is asked for any more.
  if attached {
    crate::branches::end_unclaimed(app, going.run).await;
  }
  let text = written(&answered);
  if text.trim().is_empty() {
    let why = wrote_nothing(name, &answered);
    finish_turn(
      app,
      going.run,
      name,
      &TurnEnd::Failed {
        why: why.clone(),
        lost: false,
      },
      None,
    );
    return Err(why);
  }
  let wrote = (keeps == Kept::Result).then_some(text.as_str());
  finish_turn(app, going.run, name, &TurnEnd::Answered(text.clone()), wrote);
  Ok(text)
}

fn finish_turn(app: &App, run: i64, name: &str, end: &TurnEnd, written: Option<&str>) {
  if let Err(why) = app.store.finish_turn(run, name, end, written) {
    eprintln!("bmo-research: research {run}'s turn {name} was not kept: {why}");
  }
}

// Why a turn that did not come back failed. A send this unit's stop ended stays in flight.
async fn turn_faulted(app: &App, going: &Going, name: &str, fault: Fault, what: &str) -> String {
  if fault.away {
    left_to_the_stop().await;
  }
  let lost = fault.lost;
  let why = going.met(fault, what);
  let end = TurnEnd::Failed {
    why: why.clone(),
    lost,
  };
  finish_turn(app, going.run, name, &end, None);
  if lost {
    told_lost(app, going, &why).await;
  }
  why
}

// A call this unit's stop ended is no answer: the work waiting on it goes no further, and `go` drops it.
pub(crate) async fn left_to_the_stop() -> ! {
  std::future::pending().await
}

/// Agency's reason for a turn's end, where it gives one.
fn said_why(turned: &Value) -> Option<&str> {
  turned["reason"].as_str().or_else(|| turned["failure"]["message"].as_str())
}

/// Why the turn `name` wrote nothing, as its end says it: the outcome, and agency's reason where it gives one.
fn wrote_nothing(name: &str, turned: &Value) -> String {
  let outcome = turned["outcome"].as_str().unwrap_or("no outcome");
  match said_why(turned) {
    Some(reason) => format!("the turn {name} wrote nothing ({outcome}: {reason})"),
    None => format!("the turn {name} wrote nothing ({outcome})"),
  }
}

async fn first_answer(app: &App, going: &Going, sitting: &mut Sitting) -> Result<String, String> {
  let name = format!("research-{}", going.run);
  let answer = turn(app, going, sitting, &name, going.task(), Kept::Result).await;
  match &answer {
    Ok(_) => note(app, going.run, "answer", "The first answer came back."),
    Err(why) => note(app, going.run, "answer", &format!("The first answer did not come: {why}")),
  }
  answer
}

/// Why a deep dive's result is short of the shape its page asks (`docs/runner.md`, 「The deep dive's page」),
/// the answer's heading read in the question's language; none where it is whole.
fn short_of_shape(ask: &ResearchRunAsk, page: &PageAsk, result: &str) -> Option<String> {
  let words = words::search_document(document::run_language(ask.language.as_deref(), &ask.query));
  document::short_of(&document::draw(result, words), &page.sections, &page.opening, &words.answer)
}

/// A deep dive's result whole (`docs/runner.md`, 「The deep dive's page」): where it is short of its shape,
/// `session` is asked one more turn for the whole document, and that turn's text is the result judged. A run
/// told to a room, a whole result, or a turn that writes nothing leaves the result as it stands. `after` names
/// the rewrite or the settle the result came of, each ask being a turn under a name of its own.
async fn whole(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  result: String,
  after: Option<&str>,
) -> String {
  let run = going.run;
  let Filing::Page(page) = &going.filing else {
    return result;
  };
  let Some(short) = short_of_shape(&going.ask, page, &result) else {
    return result;
  };
  note(
    app,
    run,
    "whole",
    &format!("The result is not whole, so it is asked again whole: {short}."),
  );
  let prompt = whole_prompt(&short, going.task(), &result);
  let name = match after {
    Some(after) => format!("research-{run}-whole-{after}"),
    None => format!("research-{run}-whole"),
  };
  match turn(app, going, sitting, &name, &prompt, Kept::Result).await {
    Ok(text) => {
      note(app, run, "whole", "The whole document was asked again and came back.");
      text
    }
    Err(why) => {
      note(app, run, "whole", &format!("The whole document did not come: {why}"));
      result
    }
  }
}

/// A deep dive's result held to its shape and filed as its page: the outcome, the error and the document.
async fn file_page(
  app: &App,
  going: &Going,
  page: &PageAsk,
  text: &str,
) -> (&'static str, Option<String>, Option<RunDocument>) {
  let (run, ask) = (going.run, &going.ask);
  if let Some(short) = short_of_shape(ask, page, text) {
    let why = format!("the result was not filed: {short}");
    note(app, run, "filed", &format!("The result was not filed, since {short}."));
    return ("failed", Some(why), None);
  }
  let owner = match crate::relations::owning(going.owner) {
    Ok(owner) => owner,
    Err(why) => {
      note(app, run, "filed", &format!("The result was not filed: {why}"));
      return ("failed", Some(format!("the result was not filed: {why}")), None);
    }
  };
  let drawn = document::draw(
    text,
    words::search_document(document::run_language(ask.language.as_deref(), &ask.query)),
  );
  let Some(title) = drawn.title.clone().filter(|title| !title.trim().is_empty()) else {
    return ("failed", Some("the result was not filed: it has no TITLE: line".to_owned()), None);
  };
  let kept = document::fetch_pictures(app, &drawn, run).await;
  let figures = document::figures(&drawn, &kept);
  let filing = document::page_filing(&drawn, run, &ask.key, &ask.query, &title, page, &figures);
  match document::file_page(app, owner, &filing, &kept).await {
    Ok(filed) => {
      note(app, run, "filed", &format!("The result was filed as page {}: {}", filed.id, filed.link));
      ("answered", None, Some(filed))
    }
    Err(why) => {
      note(app, run, "filed", &format!("The result was not filed: {why}"));
      ("failed", Some(format!("the result was not filed: {why}")), None)
    }
  }
}

/// A references run's dossier filed for the run's owner.
async fn filed_dossier(
  app: &App,
  going: &Going,
  reference: &ReferenceAsk,
  text: &str,
) -> Result<RunDocument, String> {
  let owner = crate::relations::owning(going.owner)?;
  references::file(app, owner, going.run, &going.ask, reference, text).await
}
