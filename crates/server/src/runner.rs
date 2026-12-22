//! The research runner (`docs/runner.md`): a search, composed here — its instructions
//! with the web namespace's listing and the rulebooks, its request, the record its sessions carry — sent out in
//! a session of the search line's role, started on that role's configuration and on no slot, asked its rounds
//! in a second session, its document reviewed and sent back to its writer until the review passes, then filed
//! and told to its room, every step kept in the run's ledger and log. The research settings it is held to are
//! kept here too.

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
use crate::peers::{Ending, Fault, Peers};
use crate::references::{self, ReferenceAsk};
use crate::review;
use crate::store::{DEFAULT_PRESET, NewResearchRun, Refusal, ResearchRunRow, RunDocument, Store, now_ms};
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

/// How long a stop waits for the sessions its runs held to end once its drain has ended. The drain already gave
/// what was in flight its time, so a turn still running past it is not waited on again: the end stays asked, the
/// hold stays held, and the next start ends it once its turn is over (`docs/runner.md`, 「A stop」).
const END_ON_STOP: Duration = Duration::from_secs(10);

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

// The research settings.

/// The settings every run is held to: as last set through the route, the settings file's otherwise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
  pub branch_role: String,
  pub strategy: String,
  pub host_interval_ms: Option<i64>,
  pub engine_interval_ms: Option<i64>,
  // None only on a row kept before the field was: `held` fills it with the defaults'.
  #[serde(default)]
  pub verify_provider: Option<String>,
  #[serde(default)]
  pub verify_model: Option<String>,
  pub keys: BTreeMap<String, KeyDefaults>,
}

impl Held {
  /// A key's branches and budget, or the key the settings name nothing for.
  pub fn key(&self, key: &str) -> Result<KeyDefaults, String> {
    self
      .keys
      .get(key)
      .copied()
      .ok_or_else(|| format!("the research settings name nothing for the key {key}"))
  }
}

/// The settings file's defaults.
pub fn defaults(app: &App) -> Held {
  let declared = &app.settings.research_settings;
  // A settings file naming `keys` answers only the keys it names, so a key it leaves out keeps the
  // settings' own default rather than falling out of the settings the boundary answers.
  let standard = crate::config::ResearchDefaults::default().keys;
  Held {
    branch_role: declared.branch_role.clone(),
    strategy: declared.strategy.clone(),
    host_interval_ms: declared.host_interval_ms,
    engine_interval_ms: declared.engine_interval_ms,
    verify_provider: Some(declared.verify_provider.clone()),
    verify_model: Some(declared.verify_model.clone()),
    keys: KEYS
      .iter()
      .filter_map(|key| {
        declared
          .keys
          .get(*key)
          .or_else(|| standard.get(*key))
          .map(|kept| ((*key).to_string(), *kept))
      })
      .collect(),
  }
}

/// The settings as they stand, and whether they were set through the route: those kept where they read, a key or a field they
/// leave out, or a budget a kept key names none of, taking the defaults'.
pub fn held(app: &App) -> Result<(Held, bool), String> {
  let fallback = defaults(app);
  let Some(text) = app.store.kept_research_settings()? else {
    return Ok((fallback, false));
  };
  let kept = serde_json::from_str::<Held>(&text)
    .map_err(|e| format!("research_settings holds {text:?}, which does not read as the settings: {e}"))?;
  let mut keys = fallback.keys;
  for (key, own) in kept.keys {
    if let Some(declared) = keys.get(&key).copied() {
      keys.insert(
        key,
        KeyDefaults {
          pages: own.pages.or(declared.pages),
          branch_pages: own.branch_pages.or(declared.branch_pages),
          ..own
        },
      );
    }
  }
  Ok((
    Held {
      keys,
      verify_provider: kept.verify_provider.or(fallback.verify_provider),
      verify_model: kept.verify_model.or(fallback.verify_model),
      ..kept
    },
    true,
  ))
}

/// The settings with a change laid over them, or why it cannot stand: a strategy outside the three, a gap
/// below nothing, a key that is no research key, branches below nothing, a budget of no page, or a role
/// agency's store does not hold.
pub fn changed(mut held: Held, change: &ResearchSettingsChange, roles: &[String]) -> Result<Held, String> {
  if let Some(strategy) = &change.strategy {
    if !STRATEGIES.contains(&strategy.as_str()) {
      return Err(format!("{strategy} is no fetch strategy: {}", STRATEGIES.join(", ")));
    }
    held.strategy.clone_from(strategy);
  }
  if let Some(role) = &change.branch_role {
    if !roles.contains(role) {
      return Err(format!("{role} is no role agency holds: {}", roles.join(", ")));
    }
    held.branch_role.clone_from(role);
  }
  for (gap, given) in [
    (&mut held.host_interval_ms, change.host_interval_ms),
    (&mut held.engine_interval_ms, change.engine_interval_ms),
  ] {
    if let Some(given) = given {
      if given.is_some_and(|ms| ms < 0) {
        return Err("a gap is a number of milliseconds, never below nothing".into());
      }
      *gap = given;
    }
  }
  for (kept, given) in [
    (&mut held.verify_provider, &change.verify_provider),
    (&mut held.verify_model, &change.verify_model),
  ] {
    if let Some(given) = given {
      *kept = Some(given.trim().to_owned());
    }
  }
  for key in change.keys.iter().flatten() {
    let Some(kept) = held.keys.get_mut(&key.key) else {
      return Err(format!("{} is no research key: {}", key.key, KEYS.join(", ")));
    };
    if key.branches < 0 {
      return Err(format!("{}: branches are never below nothing", key.key));
    }
    if key.pages.is_some_and(|pages| pages < 1) || key.branch_pages.is_some_and(|pages| pages < 1) {
      return Err(format!("{}: a budget reads one page at least", key.key));
    }
    *kept = KeyDefaults {
      branches: key.branches,
      pages: key.pages.or(kept.pages),
      branch_pages: key.branch_pages.or(kept.branch_pages),
    };
  }
  Ok(held)
}

/// The search engines' state, as the web tools answer it through the tool host, or why it could not be read.
pub async fn engines(app: &App) -> Result<Vec<SearchEngineState>, String> {
  let read = ToolHost::new(&app.settings)
    .system_call("explorer", "search_engines", json!({}))
    .await?;
  let listed = read["engines"].as_array().ok_or("the web tools named no engines")?;
  let text = |engine: &Value, name: &str| engine[name].as_str().map(str::to_owned);
  let named = |engine: &Value, name: &str| {
    text(engine, name).ok_or_else(|| format!("the web tools named an engine with no {name}: {engine}"))
  };
  listed
    .iter()
    .map(|engine| {
      Ok(SearchEngineState {
        name: named(engine, "name")?,
        category: text(engine, "category"),
        state: named(engine, "state")?,
        reason: text(engine, "reason"),
        observed_at: engine["observed_at"].as_i64(),
        suspended_until: engine["suspended_until"].as_i64(),
      })
    })
    .collect()
}

/// The settings as the routes answer them, with the engines' state.
pub async fn view(app: &App, held: &Held, set: bool) -> ResearchSettings {
  let (engines, engines_unread) = match engines(app).await {
    Ok(engines) => (Some(engines), None),
    Err(why) => (None, Some(why)),
  };
  ResearchSettings {
    branch_role: held.branch_role.clone(),
    strategy: held.strategy.clone(),
    host_interval_ms: held.host_interval_ms,
    engine_interval_ms: held.engine_interval_ms,
    verify_provider: held.verify_provider.clone().unwrap_or_default(),
    verify_model: held.verify_model.clone().unwrap_or_default(),
    keys: KEYS
      .iter()
      .filter_map(|key| {
        held.keys.get(*key).map(|kept| ResearchKeySettings {
          key: key.to_string(),
          branches: kept.branches,
          pages: kept.pages,
          branch_pages: kept.branch_pages,
        })
      })
      .collect(),
    source: if set { "set" } else { "default" }.into(),
    engines,
    engines_unread,
  }
}

// The line's instructions.

/// A rulebook whole: the skill of that name.
fn rulebook_whole(name: &str) -> Result<String, String> {
  Ok(format!("SKILL {name}:\n{}", words::rulebook(name)?))
}

/// The rule against destroying the system, which every run's instructions end with.
fn guard() -> String {
  format!("RULEBOOK prompts/rules/self-preservation.md:\n{}", words::SELF_PRESERVATION)
}

/// The sections of a rulebook a run judges by, each from its `## ` heading to the next; a heading the
/// rulebook no longer carries is a broken prompt.
pub fn rulebook_sections(name: &str, headings: &[String]) -> Result<String, String> {
  let text = words::rulebook(name)?;
  let sections = headings
    .iter()
    .map(|heading| {
      let start = text
        .find(&format!("\n## {heading}\n"))
        .ok_or_else(|| format!("the skill {name} has no section \"{heading}\""))?;
      let end = text[start + 1..].find("\n## ").map_or(text.len(), |at| at + start + 1);
      Ok(text[start + 1..end].trim().to_owned())
    })
    .collect::<Result<Vec<_>, String>>()?;
  Ok(format!("SKILL {name} (sections: {}):\n{}", headings.join(", "), sections.join("\n\n")))
}

/// A search's instructions: the task with the web namespace's listing, the search rulebooks — the ones
/// binding only some searches by their deciding section — then plain writing and self-preservation.
pub fn search_instructions(tools: &str) -> Result<String, String> {
  let search = &words::runner().search;
  let mut parts = vec![fill(words::SEARCH_TASK, &[("tools", tools)]).trim().to_string()];
  for name in &search.rulebooks {
    parts.push(if search.on_request.contains(name) {
      rulebook_sections(name, std::slice::from_ref(&search.applies_section))?
    } else {
      rulebook_whole(name)?
    });
  }
  parts.push(rulebook_whole(&search.plain_writing)?);
  parts.push(guard());
  Ok(parts.join("\n\n"))
}

/// A branch's instructions, with the same listing the search is shown.
pub fn branch_instructions(tools: &str) -> Result<String, String> {
  Ok([fill(words::SEARCH_BRANCH, &[("tools", tools)]).trim().to_string(), guard()].join("\n\n"))
}

/// A references run's instructions: the references task with the web namespace's listing, the references
/// rulebook whole, then plain writing and self-preservation. It is handed that one rulebook, and no search
/// rulebook binds it.
pub fn references_instructions(tools: &str) -> Result<String, String> {
  Ok(
    [
      fill(words::REFERENCE_TASK, &[("tools", tools)]).trim().to_string(),
      rulebook_whole(&words::runner().search.references)?,
      rulebook_whole(&words::runner().search.plain_writing)?,
      guard(),
    ]
    .join("\n\n"),
  )
}

/// The budget a run is told as its ceiling: the pages its first answer may fetch and each branch's, or
/// nothing where the key names none.
pub fn budget_line(kept: KeyDefaults) -> String {
  let Some(pages) = kept.pages else { return String::new() };
  let branches = match (kept.branches, kept.branch_pages) {
    (0, _) => String::new(),
    (count, Some(each)) => format!(", and each of the {count} branches it may open at most {each}"),
    (count, None) => format!(", beside the {count} branches it may open"),
  };
  format!(
    "Its budget, a hard ceiling: the first answer fetches at most {pages} pages{branches}. Once it is spent, \
     fetch nothing more and write with what you have; what stays open goes under UNCONFIRMED."
  )
}

/// The request a run is put to, the search request template filled with the ask and the map the run is held
/// to, its nodes named in the language of the question as asked.
pub fn request(ask: &ResearchRunAsk, question: &str, kept: KeyDefaults, map: Option<&PresetMap>) -> String {
  let branches = match kept.branches {
    0 => "no branches".to_string(),
    1 => "one branch".to_string(),
    many => format!("up to {many} branches"),
  };
  let asked_at = chrono::Utc::now().to_rfc3339();
  let options = options_text(&ask.options).unwrap_or_else(|| "none".to_owned());
  let nodes = map
    .map(|map| nodes_asked(map, document::run_language(ask.language.as_deref(), &ask.query)))
    .unwrap_or_default();
  fill(
    words::SEARCH_REQUEST,
    &[
      ("query", question.trim()),
      ("asker", said(&ask.asker).unwrap_or(NOBODY)),
      ("askedAt", &asked_at),
      ("options", &options),
      ("branches", &branches),
      ("budget", &budget_line(kept)),
      ("nodes", &nodes),
    ],
  )
  .trim()
  .to_string()
}

// What a mapped run's request says of its nodes and links.
fn nodes_asked(map: &PresetMap, language: &str) -> String {
  let words = &words::runner().nodes;
  let name_of = |key: &str| {
    map
      .nodes
      .iter()
      .find(|node| node.key == key)
      .map(|node| mindmap::node_name(node, language))
  };
  let nodes: Vec<String> = map
    .nodes
    .iter()
    .map(|node| format!("- {} :: {} :: {}", node.key, mindmap::node_name(node, language), node.holds))
    .collect();
  let links: Vec<String> = map
    .links
    .iter()
    .filter_map(|link| {
      let (from, to) = (name_of(&link.from)?, name_of(&link.to)?);
      Some(match link.label.is_empty() {
        true => format!("- {from} -> {to}"),
        false => format!("- {from} -> {to} :: {}", link.label),
      })
    })
    .collect();
  let links = match links.is_empty() {
    true => String::new(),
    false => fill(&words.links, &[("links", &links.join("\n"))]),
  };
  fill(&words.request, &[("nodes", &nodes.join("\n")), ("links", &links)])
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

/// The asker a run that names none is written as.
pub const NOBODY: &str = "the person who asked";

/// The request a references run is put to, its template filled with the ask and the options it names.
pub fn references_request(
  ask: &ResearchRunAsk,
  question: &str,
  reference: &ReferenceAsk,
  kept: KeyDefaults,
) -> String {
  let asked_at = chrono::Utc::now().to_rfc3339();
  fill(
    words::REFERENCE_REQUEST,
    &[
      ("query", question.trim()),
      ("subjectKey", &reference.subject_key),
      ("kind", &reference.kind),
      ("asker", said(&ask.asker).unwrap_or(NOBODY)),
      ("askedAt", &asked_at),
      ("language", &reference.language),
      ("candidateLimit", &reference.candidate_limit.to_string()),
      ("engines", &reference.image_engines.join(", ")),
      ("budget", &budget_line(kept)),
    ],
  )
  .trim()
  .to_string()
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
    set("branchesToken", Some(json!(app.token)));
  }
  record
}

/// A round's record: the run's, opening no branch.
pub fn round_record(record: &Value) -> Value {
  let mut round = record.clone();
  if let Some(fields) = round.as_object_mut() {
    fields.insert("branches".into(), json!(0));
    fields.remove("branchesAt");
    fields.remove("branchesToken");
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

/// One agent of a run's role, and one road a run going out as it may take — what a run reads off its role's
/// configuration in place of a slot (`docs/runner.md`, 「One run, step by step」): the agent's own road, or, on a
/// run a supervisor asked, one of that supervisor's roads the agent follows it on. Where a road the ask named
/// is one no agent of the role stands on, the seat names no agent and hands agency the road whole, which is then
/// walked alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
  pub agent: Option<String>,
  pub provider: String,
  pub model: String,
  /// The supervisor whose turn asked the run, named on every session of it; none for a research no supervisor
  /// asked.
  pub asked_by: Option<String>,
  /// Why the seat stands in the walk, which the run's log says of the road it went out on and of each it passed.
  pub ground: Ground,
}

/// Why a seat stands in a run's walk, in the order the walk gives them: the road the research named, then the
/// research setting of the supervisor that asked it, then that supervisor's roads an agent follows it on, then
/// an agent's own road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
  Named,
  Setting,
  Follows,
  Own,
  Checking,
}

impl Ground {
  /// The words the run's log says the ground in.
  pub fn said(self) -> &'static str {
    match self {
      Ground::Named => "the road the research named",
      Ground::Setting => "the research setting of the supervisor that asked it",
      Ground::Follows => "the asking supervisor's road its agent follows",
      Ground::Own => "its agent's own road",
      Ground::Checking => "the research settings' checking road",
    }
  }
}

impl Seat {
  /// What a session's start names of this seat: its role, its agent where it has one, its road whole where it
  /// has none, and the supervisor that asked the run where one did. A seat with an agent goes out on that
  /// agent's own road, so its road is named with it only on a run a supervisor asked, where it may be one of
  /// that supervisor's roads instead.
  pub fn start(&self, role: &str) -> Value {
    let mut asked = json!({ "scope": "role", "role": role });
    if let Some(agent) = &self.agent {
      asked["agent"] = json!(agent);
    }
    if self.agent.is_none() || self.asked_by.is_some() {
      asked["provider"] = json!(self.provider);
      asked["model"] = json!(self.model);
    }
    if let Some(supervisor) = &self.asked_by {
      asked["askedBy"] = json!(supervisor);
    }
    asked
  }

  fn road(&self) -> (&str, &str) {
    (self.provider.as_str(), self.model.as_str())
  }
}

/// The seats a run may go out on, in the order its role's configuration gives them (`docs/runner.md`, 「One run,
/// step by step」): on a run a supervisor asked, where the role was read for one, the roads that supervisor's
/// research setting names first, each naming no agent and that road whole; then every agent switched on, on the
/// roads of that supervisor it follows first and on its own road after them, an agent naming no road and
/// following none going out on nothing; and where the ask named a road, only those standing on it, since a road
/// named outright is walked alone. One seat naming that road and no agent stands where no seat holds it.
pub fn seats(held: &Value, named: Option<(&str, &str)>) -> Vec<Seat> {
  let asked_by = held["askedBy"].as_str().filter(|name| !name.is_empty()).map(str::to_owned);
  let listed = |field: &str, of: &Value| of[field].as_array().cloned().unwrap_or_default();
  let mut seated: Vec<Seat> = Vec::new();
  let mut sit = |agent: Option<String>, road: &Value, ground: Ground| {
    let part = |field: &str| road[field].as_str().filter(|word| !word.is_empty()).map(str::to_owned);
    let (Some(provider), Some(model)) = (part("provider"), part("model")) else {
      return;
    };
    let seat = Seat {
      agent,
      provider,
      model,
      asked_by: asked_by.clone(),
      ground,
    };
    if !seated.iter().any(|held| held.agent == seat.agent && held.road() == seat.road()) {
      seated.push(seat);
    }
  };
  if asked_by.is_some() {
    for road in listed("askerResearchRoads", held) {
      sit(None, &road, Ground::Setting);
    }
  }
  for agent in listed("agents", held) {
    if agent["enabled"].as_bool() == Some(false) {
      continue;
    }
    let name = agent["name"].as_str().filter(|word| !word.is_empty()).map(str::to_owned);
    for road in listed("askerRoads", &agent) {
      sit(name.clone(), &road, Ground::Follows);
    }
    sit(name, &agent, Ground::Own);
  }
  let Some((provider, model)) = named else {
    return seated;
  };
  let on: Vec<Seat> = seated
    .into_iter()
    .filter(|seat| seat.road() == (provider, model))
    .map(|seat| Seat {
      ground: Ground::Named,
      ..seat
    })
    .collect();
  match on.is_empty() {
    true => vec![Seat {
      agent: None,
      provider: provider.to_owned(),
      model: model.to_owned(),
      asked_by,
      ground: Ground::Named,
    }],
    false => on,
  }
}

/// The seat a document's review goes out on: no agent, the settings' checking road named whole, asked by whom
/// the run is; none where the settings name no road, so the review goes out on the run's own seat.
pub fn review_seat(held: &Held, asked_by: Option<String>) -> Option<Seat> {
  let provider = held.verify_provider.as_deref().filter(|word| !word.is_empty())?;
  let model = held.verify_model.as_deref().filter(|word| !word.is_empty())?;
  Some(Seat {
    agent: None,
    provider: provider.to_owned(),
    model: model.to_owned(),
    asked_by,
    ground: Ground::Checking,
  })
}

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
  /// The arbiter demand every turn of the session stands on, where its run or branch holds one.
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

/// The seats a run may go out on, read off its role's configuration (`docs/runner.md`, 「One run, step by
/// step」): the agents of its role that are switched on and name a road of their own, in the order the role
/// gives them. Where the ask named both a provider and a model, only those standing on that road; where it
/// named a model alone, those standing on it under the provider an agent of the role holds it
/// (`provider_holding`), which may be none, and then the run goes out on the named road alone.
pub async fn run_seats(app: &App, role: &str, ask: &ResearchRunAsk) -> Result<Vec<Seat>, Fault> {
  let held = app.peers.role(role, said(&ask.asked_by)).await?;
  let named = match (said(&ask.provider), said(&ask.model)) {
    (Some(provider), Some(model)) => Some((provider.to_owned(), model.to_owned())),
    (None, Some(model)) => Some((provider_holding(&held, model).unwrap_or_default(), model.to_owned())),
    (Some(_), None) | (None, None) => None,
  };
  Ok(seats(
    &held,
    named.as_ref().map(|(provider, model)| (provider.as_str(), model.as_str())),
  ))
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
  if let Err(why) = app.store.log_research(run, kind, text) {
    eprintln!("bmo-research: research {run}'s log: {why}");
  }
}

/// Who a run is asked for, which decides how its result is filed and told: a room, told its end with a link
/// to a document of the result; or the daemon's deep dive, whose result is held to its shape and filed as a
/// page the daemon finishes (`docs/runner.md`, 「The deep dive's page」).
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
  /// The account or the unit the run is asked for, its document filed for; none files nothing.
  owner: Option<Owner>,
}

impl Going {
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

/// A turn sent into a session and answered once it ends, sent again for as long as it ends with its card taken:
/// what such a turn wrote is unfinished, and agency holds the next until its demand is granted again
/// (`docs/runner.md`, 「A turn's send」).
pub async fn sent_turn(app: &App, run: i64, session: &str, body: &Value) -> Result<Value, Fault> {
  loop {
    let answered = app.peers.send_turn(session, body).await?;
    if answered["ending"].as_str() != Some(CARD_TAKEN) {
      return Ok(answered);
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
  let prompt = match &reference {
    Some(reference) => Some(references_request(&ask, &question, reference, kept)),
    None if !chooses => Some(request(&ask, &question, kept, mapped.as_ref().map(|m| &m.map))),
    None => None,
  };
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
  let seats = match run_seats(&app, &role, &ask).await {
    Ok(seats) => seats,
    Err(fault) => {
      return Err(refuse(format!("agency's role {role} was not read: {fault}"), fault.lost));
    }
  };
  // Nothing stands for the run at agency yet: its first session starts once a road of its role can carry it,
  // which the walk in `go` settles. The answer names the road of the first seat it was read for, empty where
  // its role names no road at all; the road the run went out on stands in its row from its first session.
  let first = seats.first();
  let launched = ResearchRun {
    run_id: run,
    key: ask.key.clone(),
    state: ResearchRunState::Waiting,
    provider: first.map(|seat| seat.provider.clone()).unwrap_or_default(),
    model: first.map(|seat| seat.model.clone()).unwrap_or_default(),
  };
  let capabilities = capabilities(&app, kept.branches > 0, !rulebooks.is_empty());
  let going = Going {
    run,
    ask,
    question,
    filing,
    line,
    seats,
    role,
    system,
    review,
    prompt: prompt.map(OnceLock::from).unwrap_or_default(),
    held,
    kept,
    rulebooks,
    capabilities,
    reference,
    continued,
    mapped: mapped.map(OnceLock::from).unwrap_or_default(),
    chooses,
    lost: Mutex::new(None),
    owner,
  };
  let signal = app.run_stop_signal(run);
  tokio::spawn(go(app, going, signal));
  Ok(launched)
}

/// The run to its end: its seat settled and its first session started, its first answer, its rounds, its
/// sessions ended, its document filed, closed in the ledger and told to its room.
async fn go(app: Arc<App>, going: Going, signal: Arc<tokio::sync::Notify>) {
  let run = going.run;
  let mut sitting = Sitting::new();
  let settled = tokio::select! {
    settled = settled(&app, &going, &mut sitting) => settled,
    () = signal.notified() => Err(STOPPED.to_owned()),
  };
  let model = match &settled {
    Ok(road) => road.model.clone(),
    Err(_) => said(&going.ask.model).unwrap_or_default().to_owned(),
  };
  let result = match settled {
    Ok(road) => tokio::select! {
      carried = carried(&app, &going, &road, &mut sitting) => carried,
      () = signal.notified() => Err(STOPPED.to_owned()),
    },
    Err(why) => Err(why),
  };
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
/// first turn goes out in, its card asked of the arbiter first where its road is one the engine watch names. A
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

/// The seats to walk now: the run's role read again, which is where a change of its model, its provider or its
/// agents reaches a run that has not gone out yet; its seats as the run was asked for where the role cannot be
/// read or names none.
async fn seats_of(app: &App, going: &Going) -> Vec<Seat> {
  match run_seats(app, &going.role, &going.ask).await {
    Ok(seats) if !seats.is_empty() => seats,
    Ok(_) => going.seats.clone(),
    Err(fault) => {
      eprintln!("bmo-research: research {}: its role was not read again: {fault}", going.run);
      going.seats.clone()
    }
  }
}

/// The card a run's own road needs: none where the watch names no master or the road is not one it watches, and
/// else the arbiter's grant for that engine, waited on however long it takes (`docs/design.md`, 「The engine a
/// run needs」).
async fn card_for(app: &App, going: &Going, seat: &Seat) -> Option<i64> {
  let model = crate::engine::watched(app, &seat.provider, &seat.model)?;
  crate::engine::run_card(app, going.run, &(seat.provider.clone(), seat.model.clone()), &model).await
}

/// The run's road as one seat gives it, its record composed on it (`docs/runner.md`, 「One run, step by
/// step」). Nothing is kept in the ledger here: the walk keeps the road of the seat that carried the run, and a
/// seat passed over leaves no road behind.
async fn road_of(app: &App, going: &Going, seat: &Seat) -> Result<Road, String> {
  let run = going.run;
  let (provider, model) = (seat.provider.clone(), seat.model.clone());
  if model.is_empty() {
    return Err("the run's role names no road to go out on".to_string());
  }
  let record = record(
    app,
    &Recorded {
      run,
      ask: &going.ask,
      held: &going.held,
      kept: going.kept,
      provider: &provider,
      model: &model,
      rulebooks: &going.rulebooks,
      owner: going.owner,
    },
  );
  Ok(Road {
    provider,
    model,
    record,
  })
}

/// What a session of the run is filled with: the instructions it is composed of, the record it carries and the
/// capabilities it holds. A session started again after agency lost the run's is filled with the same as the
/// session it replaces, so a review's session never comes back holding the search's instructions
/// (`docs/runner.md`, 「Agency lost the session」).
#[derive(Clone, PartialEq)]
struct Seating {
  /// A seat of the standing's own, on which it stands on no demand; none for the run's seat and demand.
  seat: Option<Seat>,
  system: String,
  record: Value,
  capabilities: Vec<String>,
}

impl Seating {
  /// The run's own standing: its instructions, its record whole, and every capability it was given. The
  /// first answer, a document sent back for its rewrite and the run's branches all go out on it.
  fn of(road: &Road, going: &Going) -> Seating {
    Seating {
      seat: None,
      system: going.system.clone(),
      record: road.record.clone(),
      capabilities: going.capabilities.clone(),
    }
  }

  /// The same standing opening no branch and reading no rulebook, which is what a round and a result asked
  /// again whole go out on.
  fn bounded(&self) -> Seating {
    Seating {
      seat: self.seat.clone(),
      system: self.system.clone(),
      record: round_record(&self.record),
      capabilities: self
        .capabilities
        .iter()
        .filter(|c| c.as_str() != BRANCHES && c.as_str() != RULEBOOKS)
        .cloned()
        .collect(),
    }
  }

  /// The standing of the node passes and of the fill: this one with a page budget of `pages` and the rulebook
  /// reader kept. Each goes out in a session of its own, which read none of what the task turn read, and it is
  /// held to what the products and pictures rulebooks set (`docs/runner.md`, 「The fill」).
  fn paged(&self, pages: u64) -> Seating {
    let mut paged = self.clone();
    if let Some(fields) = paged.record.as_object_mut() {
      fields.insert("pages".into(), json!(pages));
    }
    if !paged.capabilities.iter().any(|c| c == RULEBOOKS) {
      paged.capabilities.push(RULEBOOKS.to_owned());
    }
    paged
  }

  /// A review's standing: the settings' checking road, the review's instructions, the run's record opening no branch, and the reading
  /// capabilities the settings grant alone — the reviewer opens the pages a document cites and reads its
  /// rulebooks, and holds nothing that files or tells.
  fn review(app: &App, going: &Going, road: &Road) -> Seating {
    let asked_by = going.seats.first().and_then(|seat| seat.asked_by.clone());
    let mut reader = Seating {
      seat: review_seat(&going.held, asked_by),
      system: going.review.clone(),
      record: round_record(&road.record),
      capabilities: app
        .settings
        .runner
        .capabilities
        .iter()
        .filter(|c| READER.contains(&c.as_str()))
        .cloned()
        .collect(),
    };
    if let Some(fields) = reader.record.as_object_mut() {
      fields.insert("pages".into(), json!(words::runner().review.pages));
    }
    reader
  }
}

/// What the run stands on in agency now (`docs/runner.md`, 「The run's sessions」): the session it works in, what
/// that session was started with, the seat it goes out as, the demand its sessions stand on and the card it
/// asked for itself. A session started again after agency lost the run's is started as the standing it replaces,
/// so a review's session never comes back holding the search's instructions.
struct Sitting {
  session: Option<String>,
  started: Option<Seating>,
  seat: Option<Seat>,
  /// The demand every session of the run stands on: the card its road needed, granted by the arbiter.
  demand: Option<i64>,
  /// The same card, which the run gives back at its end while its road may still stand.
  asked: Option<i64>,
}

impl Sitting {
  fn new() -> Sitting {
    Sitting {
      session: None,
      started: None,
      seat: None,
      demand: None,
      asked: None,
    }
  }

  /// The session the run stood in is gone: it and what that was started with let go, so the next session is
  /// started afresh rather than handed an id agency no longer holds.
  fn lost(&mut self) {
    self.session = None;
    self.started = None;
  }
}

/// The session the run works in for `seating`: the one it stands in already where that session holds this
/// standing, else a new one started as it, the session the run worked in before then ended (`docs/runner.md`,
/// 「The run's sessions」). Where agency starts none because it lost the session the run stood in — its restart
/// ends every one — a second is started as the same standing, and a second refusal is the run's own
/// (「Agency lost the session」). Answers why there is none, said after `what`.
async fn seated(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  seating: &Seating,
  what: &str,
) -> Result<String, String> {
  if let Some(session) = &sitting.session
    && sitting.started.as_ref() == Some(seating)
  {
    return Ok(session.clone());
  }
  let mut standing = seating.clone();
  let mut opened = opened_on(app, going, sitting, &standing, what).await?;
  if let Err(fault) = &opened
    && standing.seat.is_some()
    && !fault.lost
  {
    note(
      app,
      going.run,
      "review",
      &format!(
        "Agency refused the checking road, so the review goes out on the run's own seat: {}",
        fault.why
      ),
    );
    standing.seat = None;
    opened = opened_on(app, going, sitting, &standing, what).await?;
  }
  let started = match opened {
    Ok(session) => session,
    Err(fault) => return Err(going.met(fault, what)),
  };
  if let Some(before) = sitting.session.replace(started.clone()) {
    end_session(app, going.run, &before).await;
  }
  sitting.started = Some(standing);
  Ok(started)
}

/// A session opened for `seating`, on its own seat where it has one and on the run's seat and demand
/// otherwise, a second one asked where agency lost the session the run stood in.
async fn opened_on(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  seating: &Seating,
  what: &str,
) -> Result<Result<String, Fault>, String> {
  let (seat, demand) = match &seating.seat {
    Some(own) => (own.clone(), None),
    None => {
      let seat = sitting.seat.clone().ok_or_else(|| format!("{what}: the run has no seat"))?;
      (seat, sitting.demand)
    }
  };
  match started_on(app, going, &seat, demand, seating).await {
    Err(fault) if fault.lost && !fault.away => {
      // Agency's restart took the session from under the run: the run goes on in one started again.
      if let Some(before) = sitting.session.take() {
        end_session(app, going.run, &before).await;
      }
      sitting.started = None;
      Ok(started_on(app, going, &seat, demand, seating).await)
    }
    opened => Ok(opened),
  }
}

/// A session started on the run's line as `seat`, carrying `seating` and standing on `demand`
/// (`docs/runner.md`, 「One run, step by step」).
async fn started_on(
  app: &App,
  going: &Going,
  seat: &Seat,
  demand: Option<i64>,
  seating: &Seating,
) -> Result<String, Fault> {
  start_session(
    app,
    going.run,
    &Start {
      line: going.line,
      role: &going.role,
      seat,
      system: &seating.system,
      record: &seating.record,
      capabilities: &seating.capabilities,
      demand,
    },
  )
  .await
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
      whole(app, going, sitting, first).await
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
    let mut holds = node.holds.clone();
    if language == "ko" && !document::has_hangul(&holds) {
      match translation::section(app, subject, &holds).await {
        Ok(korean) => holds = korean,
        Err(why) => note(
          app,
          run,
          "node",
          &format!("What the node {} holds was not translated, so it stands as written: {why}", node.key),
        ),
      }
    }
    sections.push(format!("SECTION: {name}{}\nNODE: {}\n- {holds}\n", unestablished(language), node.key));
    named.push(mindmap::node_label(&node.key, name));
  }
  let kept = mindmap::with_sections(&document, &sections.join("\n"));
  if let Err(why) = app.store.keep_research_written(run, &kept) {
    eprintln!("bmo-research: research {run}'s marked result was not kept: {why}");
  }
  note(
    app,
    run,
    "node",
    &format!("These nodes stand in the document marked as not established: {}.", named.join(", ")),
  );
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
  let name = format!("research-{}-preset", going.run);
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
/// is what the run wrote or its judging of it.
async fn turn(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  name: &str,
  prompt: &str,
  keeps: Kept,
) -> Result<String, String> {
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
  let session = sitting.session.clone().ok_or_else(|| format!("{what}: the run holds no session"))?;
  let answered = match sent_turn(app, going.run, &session, &body).await {
    Ok(answered) => answered,
    Err(fault) if fault.lost && !fault.away => {
      let Some(started) = sitting.started.clone() else {
        return Err(going.met(fault, &what));
      };
      // Agency's restart took the session from under the run: its end is asked all the same, so the hold is
      // let go, and the turn goes again on one started afresh.
      let gone = sitting.session.clone();
      sitting.lost();
      if let Some(before) = gone.as_deref() {
        end_session(app, going.run, before).await;
      }
      let session = seated(app, going, sitting, &started, "agency started no session again")
        .await
        .map_err(|why| format!("{}; {why}", going.met(fault.clone(), &what)))?;
      note(
        app,
        going.run,
        "turn",
        &format!("The turn {name} is sent again on a session started again."),
      );
      sent_turn(app, going.run, &session, &body)
        .await
        .map_err(|fault| going.met(fault, &what))?
    }
    Err(fault) => return Err(going.met(fault, &what)),
  };
  let text = written(&answered);
  let wrote = (keeps == Kept::Result)
    .then_some(&text)
    .filter(|t| !t.trim().is_empty())
    .map(String::as_str);
  let _ = app.store.keep_research_turn(going.run, name, wrote);
  if text.trim().is_empty() {
    let outcome = answered["outcome"].as_str().unwrap_or("no outcome");
    return Err(format!("the turn {name} wrote nothing ({outcome})"));
  }
  Ok(text)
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

/// The node passes (`docs/runner.md`, 「The node passes」): each node of the run's map dug into by a turn of its
/// own before the rounds, all in one session with the passes' page budget, every answer the whole result again.
/// A continuing run digs what the passes before added and left first, and once a round was answered only that.
/// A pass that does not answer, or whose answer lost every section, leaves the result standing and ends them.
/// Answers the result.
async fn node_passes(
  app: &App,
  going: &Going,
  writer: &Seating,
  sitting: &mut Sitting,
  first: String,
) -> String {
  let Some(held) = going.map() else {
    return first;
  };
  if crate::fill::studies(&first) {
    return first;
  }
  let run = going.run;
  let words = &words::runner().nodes;
  let most = held.map.nodes.len() * words.per_node;
  let preset: Vec<String> = held.map.nodes.iter().map(|node| node.key.clone()).collect();
  let keys = |result: &str| -> Vec<String> {
    mindmap::read(result).nodes.into_iter().map(|node| node.key).collect()
  };
  let stood = keys(&first);
  let earlier = going.continued.as_ref();
  let rounded = earlier.is_some_and(|earlier| earlier.round > 0);
  let mut dug = earlier.map(|earlier| earlier.dug.clone()).unwrap_or_default();
  let mut left = earlier.map(|earlier| earlier.added.clone()).unwrap_or_default();
  left.retain(|key| stood.contains(key));
  let digging = writer.bounded().paged(words.pages);
  let language = document::run_language(going.ask.language.as_deref(), &going.ask.query);
  let mut last = first;
  for pass in 1.. {
    let standing = keys(&last);
    let (required, added) = match rounded {
      true => (Vec::new(), Vec::new()),
      false => (preset.clone(), standing.iter().filter(|key| !stood.contains(key)).cloned().collect()),
    };
    let Some(key) = node_order(&left, &required, &added, &dug, most).into_iter().next() else {
      break;
    };
    if let Err(why) =
      seated(app, going, sitting, &digging, "agency started no session for the passes").await
    {
      note(app, run, "node", &format!("The node passes' session did not start: {why}"));
      break;
    }
    let (node, holds) = match held.map.nodes.iter().find(|node| node.key == key) {
      Some(node) => (mindmap::node_label(&key, mindmap::node_name(node, language)), node.holds.as_str()),
      None => (format!("{key:?}"), words.added.as_str()),
    };
    let question = fill(
      &words.question,
      &[("node", &node), ("holds", holds), ("pages", &words.pages.to_string())],
    );
    let prompt = round_prompt(&question, going.task(), &last);
    let name = format!("research-{run}-node-{pass}");
    let answer = match turn(app, going, sitting, &name, &prompt, Kept::Named).await {
      Ok(answer) => answer,
      Err(why) => {
        note(app, run, "node", &format!("The pass over {node} did not answer: {why}"));
        break;
      }
    };
    let answered = keys(&answer);
    if !standing.is_empty() && answered.is_empty() {
      note(
        app,
        run,
        "node",
        &format!("The pass over {node} answered with no sections, so the result before it stands."),
      );
      break;
    }
    last = answer;
    if let Err(why) = app.store.keep_research_written(run, &last) {
      eprintln!("bmo-research: research {run}'s dug result was not kept: {why}");
    }
    let _ = app.store.keep_round_answered(run, &format!("{PASS_OF}{key}"));
    for new in answered.iter().filter(|new| !standing.contains(new) && !preset.contains(new)) {
      let _ = app.store.keep_round_answered(run, &format!("{ADDED}{new}"));
    }
    note(app, run, "node", &format!("The pass over {node} answered."));
    dug.push(key);
  }
  last
}

/// The prompt one round is asked with: the question, the task as the run was given it, and the answer the
/// run wrote last.
pub fn round_prompt(question: &str, task: &str, last: &str) -> String {
  format!("{question}\n\n## The task\n\n{task}\n\n## What you wrote last\n\n{last}")
}

/// The key's rounds after the first answer, in a session of their own started as the run's seat, the session
/// before it then ended, each asked in turn to the last; a round that does not answer leaves the last answer
/// standing. The fill and a result asked again whole go out on the same standing, which the run keeps until the
/// review starts a session of its own. Answers the run's result, or why the run ends without one.
async fn rounds(
  app: &App,
  going: &Going,
  writer: &Seating,
  process: &Rounds,
  first: String,
  sitting: &mut Sitting,
) -> Result<String, String> {
  let run = going.run;
  let runner = words::runner();
  let rounds = writer.bounded();
  match seated(app, going, sitting, &rounds, "agency started no session for the rounds").await {
    Ok(_) => {}
    Err(why) => {
      note(
        app,
        run,
        "round",
        &format!("The rounds' session did not start, so the first answer stands: {why}"),
      );
      return Ok(first);
    }
  }
  let mut last = first;
  let mut asking = going.continued.as_ref().map_or(0, |earlier| earlier.round);
  while asking < process.rounds.len() {
    let name = process.rounds[asking].as_str();
    let Some(question) = runner.questions.get(name) else {
      asking += 1;
      continue;
    };
    let prompt = round_prompt(question, going.task(), &last);
    match turn(app, going, sitting, &format!("research-{run}-{name}"), &prompt, Kept::Result).await {
      Ok(answer) => {
        note(app, run, "round", &format!("The round {name} answered."));
        let _ = app.store.keep_round_answered(run, name);
        last = answer;
      }
      Err(why) => {
        note(app, run, "round", &format!("The round {name} did not answer: {why}"));
        break;
      }
    }
    if name == FINAL {
      break;
    }
    asking += 1;
  }
  let last = if going.reference.is_some() {
    last
  } else {
    filled(app, going, &rounds, sitting, last).await
  };
  let last = whole(app, going, sitting, last).await;
  if going.reference.is_some() {
    return Ok(reference_whole(app, going, sitting, last).await);
  }
  Ok(last)
}

/// A search's result checked for what it left unfilled (`docs/runner.md`, 「The fill」) and, once the rounds
/// are done, said for the run's log how its sections and its products stand as to being seen.
async fn filled(
  app: &App,
  going: &Going,
  rounds: &Seating,
  sitting: &mut Sitting,
  result: String,
) -> String {
  let run = going.run;
  let best = fill_rounds(app, going, rounds, sitting, result).await;
  let reading = crate::fill::Reading::read(&best);
  if reading.holds_sections() {
    note(app, run, "fill", &sections_said(&reading));
  }
  if reading.holds_entries() {
    note(app, run, "fill", &pictures_said(&reading.pictures()));
  }
  best
}

/// How the sections of the result that stands are shown, said for the run's log: how many carry a picture
/// or say where one was looked for, and which carry neither (`docs/runner.md`, 「The fill」).
fn sections_said(reading: &crate::fill::Reading) -> String {
  let unshown = reading.unshown_sections();
  let count = reading.section_count();
  let mut said = format!(
    "{} of the result's {} {} a picture or say where one was looked for",
    count - unshown.len(),
    count,
    if count == 1 { "section shows" } else { "sections show" }
  );
  match unshown.is_empty() {
    true => said.push('.'),
    false => said.push_str(&format!(
      "; {} {} neither: {}.",
      unshown.len(),
      if unshown.len() == 1 { "carries" } else { "carry" },
      unshown.iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(", ")
    )),
  }
  said
}

/// The fill's rounds: where the result lacks a node of the run's map, leaves a section with no picture, whatever
/// reason it states, or carries product entries and leaves cells `unchecked`, rows without their product's page or
/// products with no picture of their own, a session of its own started as the run's seat, with the fill's page
/// budget and the rulebook reader, is asked to fill them. What its answer filled is read off the list it was
/// asked, and the answer stands while it fills at least one of them; it is then asked again, of what that answer
/// itself leaves, at most the fill's rounds.
async fn fill_rounds(
  app: &App,
  going: &Going,
  rounds: &Seating,
  sitting: &mut Sitting,
  result: String,
) -> String {
  let run = going.run;
  let ask = &words::runner().fill;
  let mut best = result;
  let mut before = going.reading(&best);
  let mut asked = before.gaps().to_vec();
  if asked.is_empty() {
    return best;
  }
  let filler = rounds.paged(ask.pages);
  for times in 1..=ask.rounds {
    note(
      app,
      run,
      "fill",
      &format!(
        "The result leaves {} unfilled, so it is asked to fill them: {}.",
        asked.len(),
        crate::fill::Reading::said(&asked)
      ),
    );
    if let Err(why) = seated(app, going, sitting, &filler, "agency started no session for the fill").await {
      note(
        app,
        run,
        "fill",
        &format!("The fill's session did not start, so the result stands: {why}"),
      );
      break;
    }
    let question = fill(
      &ask.question,
      &[("gaps", &crate::fill::Reading::said(&asked)), ("orders", &fill_orders(ask, &asked))],
    );
    let prompt = round_prompt(&question, going.task(), &best);
    let answer = match turn(
      app,
      going,
      sitting,
      &format!("research-{run}-fill-{times}"),
      &prompt,
      Kept::Named,
    )
    .await
    {
      Ok(answer) => answer,
      Err(why) => {
        note(app, run, "fill", &format!("The fill did not answer, so the result stands: {why}"));
        break;
      }
    };
    let reading = going.reading(&answer);
    let lost = match (
      before.holds_entries() && !reading.holds_entries(),
      before.holds_sections() && !reading.holds_sections(),
    ) {
      (true, _) => Some("no product entries"),
      (false, true) => Some("no sections"),
      (false, false) => None,
    };
    if let Some(lost) = lost {
      note(
        app,
        run,
        "fill",
        &format!("The fill's answer carries {lost}, so it is no result and the one before it stands."),
      );
      break;
    }
    let judged = reading.judged(&asked);
    note(app, run, "fill", &fill_said(&judged, asked.len()));
    if !judged.improved() {
      break;
    }
    best = answer;
    if let Err(why) = app.store.keep_research_written(run, &best) {
      eprintln!("bmo-research: research {run}'s filled result was not kept: {why}");
    }
    asked = reading.gaps().to_vec();
    before = reading;
    if asked.is_empty() {
      note(app, run, "fill", "The fill left nothing unfilled.");
      return best;
    }
  }
  if !asked.is_empty() {
    note(
      app,
      run,
      "fill",
      &format!("What stays unfilled: {}.", crate::fill::Reading::said(&asked)),
    );
  }
  best
}

/// What one fill round came to, said for the run's log: the answer against the list it was asked, with what
/// it left out and what it leaves that it was never asked about (`docs/runner.md`, 「The fill」).
fn fill_said(judged: &crate::fill::Judged, asked: usize) -> String {
  let mut said = format!("The fill filled {} of the {} it was asked", judged.filled.len(), asked);

  if judged.unfilled.is_empty() {
    said.push('.');
  } else {
    said.push_str(&format!(
      "; {} of them {} unfilled: {}.",
      judged.unfilled.len(),
      if judged.unfilled.len() == 1 { "stands" } else { "stand" },
      crate::fill::Reading::said(&judged.unfilled)
    ));
  }

  let pictures = |gaps: &[crate::fill::Gap]| gaps.iter().filter(|gap| gap.is_picture()).count();
  let asked_pictures = pictures(&judged.filled) + pictures(&judged.unfilled) + pictures(&judged.left_out);
  if asked_pictures > 0 {
    said.push_str(&format!(
      " Its answer filled {} of the {} product {} it was asked for, leaving {} without one",
      pictures(&judged.filled),
      asked_pictures,
      if asked_pictures == 1 { "picture" } else { "pictures" },
      pictures(&judged.unfilled) + pictures(&judged.left_out)
    ));
    let reasoned = judged.unfilled.iter().filter(|gap| gap.is_reasoned_picture()).count();
    match reasoned {
      0 => said.push('.'),
      _ => said.push_str(&format!(", {reasoned} of them stating only why none could be found.")),
    }
  }

  let sections = |gaps: &[crate::fill::Gap]| gaps.iter().filter(|gap| gap.is_section()).count();
  let asked_sections = sections(&judged.filled) + sections(&judged.unfilled) + sections(&judged.left_out);
  if asked_sections > 0 {
    said.push_str(&format!(
      " Its answer showed {} of the {} {} it was asked to show.",
      sections(&judged.filled),
      asked_sections,
      if asked_sections == 1 { "section" } else { "sections" },
    ));
  }

  if !judged.left_out.is_empty() {
    let mut subjects: Vec<&str> = Vec::new();
    for gap in &judged.left_out {
      if !subjects.contains(&gap.subject.as_str()) {
        subjects.push(&gap.subject);
      }
    }
    said.push_str(&format!(
      " Its answer carries none of the {} it was asked about: {}.",
      subjects.len(),
      subjects.iter().map(|subject| format!("{subject:?}")).collect::<Vec<_>>().join(", ")
    ));
  }

  if !judged.added.is_empty() {
    said.push_str(&format!(
      " Its answer leaves {} it was not asked about: {}.",
      judged.added.len(),
      crate::fill::Reading::said(&judged.added)
    ));
  }

  if !judged.improved() {
    said.push_str(" It filled nothing of what it was asked, so the answer before it stands.");
  }

  said
}

/// How the products of the result that stands are given to be seen, said for the run's log: how many carry a
/// picture of their own, and which of the rest say why none could be found (`docs/runner.md`, 「The fill」).
fn pictures_said(pictures: &crate::fill::Pictures) -> String {
  let named = |products: &[String]| {
    products.iter().map(|product| format!("{product:?}")).collect::<Vec<_>>().join(", ")
  };

  let mut said = format!(
    "The result gives a picture to {} of its {} {}, leaving {} without one.",
    pictures.with,
    pictures.products,
    if pictures.products == 1 { "product" } else { "products" },
    pictures.left()
  );

  if !pictures.reasoned.is_empty() {
    said.push_str(&format!(
      " {} {} only why none could be found: {}.",
      pictures.reasoned.len(),
      if pictures.reasoned.len() == 1 { "states" } else { "state" },
      named(&pictures.reasoned)
    ));
  }
  if !pictures.without.is_empty() {
    said.push_str(&format!(
      " {} {} neither a picture nor a reason: {}.",
      pictures.without.len(),
      if pictures.without.len() == 1 { "carries" } else { "carry" },
      named(&pictures.without)
    ));
  }

  said
}

/// A references run's result held to the dossier's shape: where its last fenced block is not the JSON the
/// drawing service reads, `session` is asked once for the whole dossier, its problems set in, and that turn's
/// text is the result judged. A turn that writes nothing leaves the result as it stands, and the filing
/// judges it then.
async fn reference_whole(app: &App, going: &Going, sitting: &mut Sitting, result: String) -> String {
  let run = going.run;
  let Some(reference) = &going.reference else {
    return result;
  };
  let Err(problems) = references::dossier(&result, reference, now_ms()) else {
    return result;
  };
  note(
    app,
    run,
    "whole",
    &format!("The dossier is not whole, so it is asked again whole: {problems}."),
  );
  let question = fill(&words::runner().references.whole, &[("problems", &problems)]);
  let prompt = round_prompt(&question, going.task(), &result);
  let name = format!("research-{run}-whole");
  match turn(app, going, sitting, &name, &prompt, Kept::Result).await {
    Ok(text) => {
      note(app, run, "whole", "The whole dossier was asked again and came back.");
      text
    }
    Err(why) => {
      note(app, run, "whole", &format!("The whole dossier did not come: {why}"));
      result
    }
  }
}

/// The prompt a run's missing narration is asked with: the narration question and the rulebook's section on
/// the narration, the task as the run was given it, and the answer the run wrote last.
pub fn narration_prompt(task: &str, last: &str) -> Result<String, String> {
  let ask = &words::runner().narration;
  let rule = rulebook_sections(&ask.rulebook, std::slice::from_ref(&ask.section))?;
  Ok(round_prompt(&format!("{}\n\n{rule}", ask.question), task, last))
}

/// A narration turn's text as the script: a `LISTEN:` line it wrote itself dropped, its edges trimmed.
pub fn narration_script(text: &str) -> String {
  let lines: Vec<&str> = text.lines().filter(|line| line.trim() != "LISTEN:").collect();
  lines.join("\n").trim().to_owned()
}

/// A run's result with its narration (`docs/runner.md`, 「The narration」): where it carries no `LISTEN:`
/// script, a session of the standing `writer` names is asked one more turn for the narration alone, and its
/// text set after the result as the script and kept as what the run wrote. A result that has its script, or a
/// turn that writes none, leaves the result as it stands.
async fn narrated(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  writer: &Seating,
  result: String,
) -> String {
  let run = going.run;
  let language = document::run_language(going.ask.language.as_deref(), &going.ask.query);
  let drawn = document::draw(&result, words::search_document(language));
  if drawn.narration.is_some() {
    return result;
  }
  // The narration is the document writer's own work, and the review's session stood on the seat before it.
  if let Err(why) = seated(app, going, sitting, writer, "agency started no session for the narration").await
  {
    note(app, run, "narration", &format!("The narration's session did not start: {why}"));
  }
  let prompt = match narration_prompt(going.task(), &result) {
    Ok(prompt) => prompt,
    Err(why) => {
      note(app, run, "narration", &format!("The narration was not asked: {why}"));
      return result;
    }
  };
  let name = format!("research-{run}-narration");
  // A script alone is not the run's result: what the ledger keeps is set below, the script after the document.
  let script = match turn(app, going, sitting, &name, &prompt, Kept::Named).await {
    Ok(text) => narration_script(&text),
    Err(why) => {
      note(app, run, "narration", &format!("The narration did not come: {why}"));
      return result;
    }
  };
  let whole = if script.is_empty() {
    note(app, run, "narration", "The narration turn wrote no script.");
    result
  } else {
    note(app, run, "narration", "The narration was asked apart and came back.");
    format!("{}\n\nLISTEN:\n{script}\n", result.trim_end())
  };
  if let Err(why) = app.store.keep_research_written(run, &whole) {
    eprintln!("bmo-research: research {run}'s result was not kept: {why}");
  }
  whole
}

/// The instructions a review session is started with: the search-kinds rulebook's section on the shape of a
/// body, which is the shape the document is judged against, and the rulebook against destroying the system.
pub fn review_instructions() -> Result<String, String> {
  let ask = &words::runner().review;
  let rule = rulebook_sections(&ask.rulebook, std::slice::from_ref(&ask.section))?;
  Ok(format!("{rule}\n\n{}", guard()))
}

/// The prompt a document is reviewed with: the review question, the task the run was asked with, and the
/// document as it stands.
pub fn review_prompt(task: &str, document: &str) -> String {
  format!(
    "{}\n\n## The task it was asked with\n\n{task}\n\n## The document under review\n\n{document}",
    words::runner().review.question
  )
}

/// The prompt a document the review sent back is rewritten with: the rewrite question with the findings set
/// in, the task as the run was given it, and the document as the review left it.
pub fn rewrite_prompt(findings: &str, task: &str, document: &str) -> String {
  let question = fill(&words::runner().review.rewrite, &[("findings", findings)]);
  round_prompt(&question, task, document)
}

/// A run's document reviewed (`docs/runner.md`, 「The review」): the review goes out as the run's own seat, in
/// a session of its own, whose answer is `PASS` or the faults that send the document back. Each finding sends
/// the whole document to a session of the run's own standing for a whole rewrite, at most `[review]` `sends`
/// times; once those are spent the run ends with the faults its review still names, and nothing is filed. A
/// references run is read by the drawing service and reviewed by no one. Answers the document to file, or why
/// there is none.
async fn reviewed(
  app: &App,
  going: &Going,
  road: &Road,
  sitting: &mut Sitting,
  writer: &Seating,
  result: String,
) -> Result<String, String> {
  if going.reference.is_some() {
    return Ok(result);
  }
  let (run, sends) = (going.run, words::runner().review.sends);
  let reader = Seating::review(app, going, road);
  let mut document = result;
  let mut ask = 0;
  loop {
    ask += 1;
    seated(app, going, sitting, &reader, "agency started no session for the review").await?;
    let name = format!("research-{run}-review-{ask}");
    let answer =
      turn(app, going, sitting, &name, &review_prompt(going.task(), &document), Kept::Named).await?;
    let mut found = match review::read(&answer) {
      review::Answer::Pass => {
        note(app, run, "review", &format!("The review passed the document, on its ask {ask}."));
        Vec::new()
      }
      review::Answer::Unread => {
        note(app, run, "review", "The review wrote neither PASS nor a finding, so it names no fault.");
        Vec::new()
      }
      review::Answer::Findings(found) => found,
    };
    let unshown = crate::fill::Reading::read(&document).unshown_sections();
    if ask > sends && !unshown.is_empty() {
      note(
        app,
        run,
        "review",
        &format!(
          "After {sends} rewrites these sections still show no picture and say nowhere where one was looked \
           for, which holds the document back no further: {}.",
          unshown.iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(", ")
        ),
      );
    } else {
      found.extend(unshown_findings(&unshown));
    }
    let lacking = going.lacking(&document);
    let language = document::run_language(going.ask.language.as_deref(), &going.ask.query);
    if ask > sends && !lacking.is_empty() {
      let named: Vec<String> = lacking
        .iter()
        .map(|node| mindmap::node_label(&node.key, mindmap::node_name(node, language)))
        .collect();
      note(
        app,
        run,
        "review",
        &format!(
          "After {sends} rewrites these nodes of the map still stand in no section, which holds the document \
           back no further: {}.",
          named.join(", ")
        ),
      );
    } else {
      found.extend(node_findings(&lacking, language));
    }
    if found.is_empty() {
      return Ok(document);
    }
    let said = review::list(&found);
    if ask > sends {
      let left: String = said.chars().take(1500).collect();
      if review::any_fatal(&found) {
        return Err(format!("the review still names faults after {sends} rewrites: {left}"));
      }
      return statements_settled(app, going, sitting, writer, &said, document, found.len()).await;
    }
    note(app, run, "review", &format!("The review sent the document back, {said}"));
    seated(app, going, sitting, writer, "agency started no session for the rewrite").await?;
    let rewrite = format!("research-{run}-rewrite-{ask}");
    let rewritten = turn(
      app,
      going,
      sitting,
      &rewrite,
      &rewrite_prompt(&said, going.task(), &document),
      Kept::Result,
    )
    .await?;
    document = whole(app, going, sitting, rewritten).await;
    if let Err(why) = app.store.keep_research_written(run, &document) {
      eprintln!("bmo-research: research {run}'s rewritten result was not kept: {why}");
    }
  }
}

/// The orders a fill is given for what it is asked: the section order where a section is to be shown, the
/// product order where a product's cells, link or pictures are asked for, the node order where a node of the
/// map stands in no section.
fn fill_orders(ask: &words::FillAsk, asked: &[crate::fill::Gap]) -> String {
  let sections = asked.iter().any(|gap| gap.is_section()).then_some(ask.section.as_str());
  let products = asked
    .iter()
    .any(|gap| !gap.is_section() && !gap.is_node())
    .then_some(ask.product.as_str());
  let nodes = asked.iter().any(|gap| gap.is_node()).then_some(ask.node.as_str());
  [sections, products, nodes].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// The faults the runner names for the nodes of the map a document lacks, each named as `language` names it.
fn node_findings(nodes: &[&PresetNode], language: &str) -> Vec<review::Finding> {
  let ask = &words::runner().review;
  nodes
    .iter()
    .map(|node| {
      let node = mindmap::node_label(&node.key, mindmap::node_name(node, language));
      review::Finding {
        fault: fill(&ask.node_missing, &[("node", &node)]),
        detail: format!("WHY: {}", ask.node_missing_why),
        fatal: false,
      }
    })
    .collect()
}

/// The faults the runner names of its own beside the review's (`docs/runner.md`, 「The review」): each section
/// of the document that shows no picture and says nowhere where one was looked for.
fn unshown_findings(sections: &[String]) -> Vec<review::Finding> {
  let ask = &words::runner().review;
  sections
    .iter()
    .map(|name| review::Finding {
      fault: fill(&ask.unshown, &[("section", &format!("{name:?}"))]),
      detail: format!("WHY: {}", ask.unshown_why),
      fatal: false,
    })
    .collect()
}

/// A document whose last allowed review still names faults of single statements alone, and none that leaves
/// it worth nothing (`docs/runner.md`, 「The review」): its writer is asked once, searching nothing more, to
/// take each named statement out or move it into the unconfirmed part, and that answer is filed, the log
/// saying what was settled so. A settle that does not answer ends the run with the faults still named.
async fn statements_settled(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  writer: &Seating,
  said: &str,
  document: String,
  faults: usize,
) -> Result<String, String> {
  let (run, sends) = (going.run, words::runner().review.sends);
  let left: String = said.chars().take(1500).collect();
  let failed =
    |why: String| format!("the review still names faults after {sends} rewrites: {left} ({why})");
  seated(app, going, sitting, writer, "agency started no session for the settle")
    .await
    .map_err(failed)?;
  let question = fill(&words::runner().review.settle, &[("findings", said)]);
  let prompt = format!(
    "{question}\n\n## The task it was asked with\n\n{}\n\n## The document\n\n{document}",
    going.task()
  );
  let answer = turn(app, going, sitting, &format!("research-{run}-settle"), &prompt, Kept::Result)
    .await
    .map_err(failed)?;
  let document = whole(app, going, sitting, answer).await;
  if let Err(why) = app.store.keep_research_written(run, &document) {
    eprintln!("bmo-research: research {run}'s settled result was not kept: {why}");
  }
  note(
    app,
    run,
    "review",
    &format!(
      "The review still named {faults} {} of single statements after {sends} rewrites and none that leaves \
       the document worth nothing, so the statements named were taken out or moved to the unconfirmed part \
       and the document is filed: {said}",
      if faults == 1 { "fault" } else { "faults" }
    ),
  );
  Ok(document)
}

/// The instructions a deep dive's page-check session is started with: the deep-dive rulebook's section on the
/// review of a page, and the rulebook against destroying the system.
pub fn check_instructions() -> Result<String, String> {
  let ask = &words::runner().check;
  let rule = rulebook_sections(&ask.rulebook, std::slice::from_ref(&ask.section))?;
  Ok(format!("{rule}\n\n{}", guard()))
}

/// The prompt a deep dive's page check is asked with: the check question, then the finished page.
pub fn check_prompt(page: &str) -> String {
  format!("{}\n\n{page}", words::runner().check.question)
}

/// One check of a run's finished page (`docs/runner.md`, 「The page check」): asked apart with `prompt` under
/// the check's instructions, each ask under a count of its own: a check asked again never runs under a name an
/// earlier ask's stop still stands over.
pub async fn check(app: &App, run: i64, prompt: &str) -> Result<String, String> {
  let system = check_instructions()?;
  let ask = app
    .store
    .count_check_ask(run)
    .map_err(|why| format!("the page check's ask was not counted: {why}"))?;
  ask_apart(app, run, &system, ("page check", &format!("research-{run}-check-{ask}")), prompt).await
}

/// A run's missing narration asked apart (`docs/runner.md`, 「The narration」): a session under the narration's
/// rulebook section is asked the narration alone, on try `tries` of the narration, and its script set after the
/// result's `LISTEN:` and kept as what the run wrote. Answers the result with its script, or why none came.
pub async fn narrate_apart(app: &App, run: i64, tries: i64) -> Result<String, String> {
  let row = app.store.research_run(run).map_err(|why| why.to_string())?;
  let Some(written) = row.written.clone().filter(|text| !text.trim().is_empty()) else {
    return Err("the run's result is not kept".to_owned());
  };
  let ask = &words::runner().narration;
  let rule = rulebook_sections(&ask.rulebook, std::slice::from_ref(&ask.section))?;
  let system = format!("{rule}\n\n{}", guard());
  let prompt = narration_prompt(&row.query, &written)?;
  let name = format!("research-{run}-narration-{tries}");
  let text = ask_apart(app, run, &system, ("narration", &name), &prompt).await?;
  let script = narration_script(&text);
  if script.is_empty() {
    return Err(format!("the turn {name} wrote no script"));
  }
  let whole = format!("{}\n\nLISTEN:\n{script}\n", written.trim_end());
  app.store.keep_research_written(run, &whole)?;
  Ok(whole)
}

/// One turn asked in a session of its own: a session of the run's role on the run's road, started as the seat
/// that road gives and held under the run, the turn `name` asked with `prompt` and waited on until it ends, the
/// session then ended. Where no road of the role can carry it now it is not asked. Answers what the turn
/// wrote, or why it wrote nothing; `what` names the ask in the reasons.
async fn ask_apart(
  app: &App,
  run: i64,
  system: &str,
  (what, name): (&str, &str),
  prompt: &str,
) -> Result<String, String> {
  let row = app.store.research_run(run).map_err(|why| why.to_string())?;
  let line = LINE;
  let role = app.settings.runner.role();
  let named = (!row.provider.is_empty() && !row.model.is_empty())
    .then_some((row.provider.as_str(), row.model.as_str()));
  let held = app
    .peers
    .role(role, row.asked_by.as_deref())
    .await
    .map_err(|fault| format!("agency's role {role} was not read for the {what}: {fault}"))?;
  let mut session: Option<String> = None;
  let answered = async {
    for seat in seats(&held, named) {
      let start = Start {
        line,
        role,
        seat: &seat,
        system,
        record: &row.record,
        capabilities: &[],
        demand: None,
      };
      match start_session(app, run, &start).await {
        Ok(started) => {
          session = Some(started);
          break;
        }
        // The road cannot carry the ask now: the next seat of it is asked in its place.
        Err(fault) if fault.closed => continue,
        Err(fault) => return Err(format!("agency started no session for the {what}: {fault}")),
      }
    }
    let started = session.clone().ok_or_else(|| format!("no road of the role can carry the {what} now"))?;
    let title = format!("{line} research {run} {what}");
    let body = turn_body(
      prompt,
      &Turn {
        name,
        title: &title,
        chat: 0,
      },
    );
    let turned = sent_turn(app, run, &started, &body).await;
    let _ = app.store.keep_research_turn(run, name, None);
    let turned = turned.map_err(|fault| format!("the turn {name} did not come back: {fault}"))?;
    let text = written(&turned);
    if text.trim().is_empty() {
      let outcome = turned["outcome"].as_str().unwrap_or("no outcome");
      return Err(format!("the turn {name} wrote nothing ({outcome})"));
    }
    Ok(text)
  }
  .await;
  if let Some(session) = &session {
    end_session(app, run, session).await;
  }
  answered
}

/// Why a deep dive's result is short of the shape its page asks (`docs/runner.md`, 「The deep dive's page」),
/// the answer's heading read in the question's language; none where it is whole.
fn short_of_shape(ask: &ResearchRunAsk, page: &PageAsk, result: &str) -> Option<String> {
  let words = words::search_document(document::run_language(ask.language.as_deref(), &ask.query));
  document::short_of(&document::draw(result, words), &page.sections, &page.opening, &words.answer)
}

/// The prompt a deep dive's result short of its shape is asked again with: the whole-document question with
/// what it lacks set in, the task as the run was given it, and the answer the run wrote last.
pub fn whole_prompt(missing: &str, task: &str, last: &str) -> String {
  let question = words::fill(&words::runner().whole.question, &[("missing", missing)]);
  round_prompt(&question, task, last)
}

/// A deep dive's result whole (`docs/runner.md`, 「The deep dive's page」): where it is short of its shape,
/// `session` is asked one more turn for the whole document, and that turn's text is the result judged. A run
/// told to a room, a whole result, or a turn that writes nothing leaves the result as it stands.
async fn whole(app: &App, going: &Going, sitting: &mut Sitting, result: String) -> String {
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
  let name = format!("research-{run}-whole");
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

/// The run's end: its result filed, the run closed in the ledger, and its room told.
async fn ended(app: &App, going: &Going, model: &str, result: Result<Finished, String>) {
  let run = going.run;
  let result = match result {
    Ok(Finished::Skipped(floor)) => {
      let said = format!("older than the age floor, {floor}");
      note(
        app,
        run,
        "ended",
        &format!("The advisory is skipped: {said}; no document and no notice."),
      );
      close(app, run, "skipped", Some(&said), None);
      return;
    }
    Ok(Finished::Written(text)) => Ok(text),
    Err(why) => Err(why),
  };
  match (&going.filing, result) {
    (Filing::Page(page), Ok(text)) => page_ended(app, going, page, &text).await,
    (Filing::References, result) => references_ended(app, going, result).await,
    (_, result) => room_ended(app, going, model, result).await,
  }
}

/// The run closed as `outcome`, its log saying so unless it was skipped. Answers false where the run had been
/// closed already.
fn close(app: &App, run: i64, outcome: &str, error: Option<&str>, filed: Option<&RunDocument>) -> bool {
  match app.store.close_research_run(run, outcome, error, filed) {
    Ok(true) if outcome != "skipped" => note(app, run, "ended", &format!("The research ended {outcome}.")),
    Ok(true) => {}
    Ok(false) => return false,
    Err(why) => eprintln!("bmo-research: research {run} was not closed: {why}"),
  }
  true
}

/// The outcome and error of a run that came to nothing for `why`: cut where the run was lost, else failed.
fn unfinished(going: &Going, why: &str) -> (&'static str, Option<String>) {
  match going.loss() {
    Some(loss) => ("cut", Some(cut_error(why, &loss))),
    None => ("failed", Some(why.to_owned())),
  }
}

/// A page's run ended on its result.
async fn page_ended(app: &App, going: &Going, page: &PageAsk, text: &str) {
  let (outcome, error, filed) = match file_page(app, going, page, text).await {
    ("failed", Some(why), None) => {
      let (outcome, error) = unfinished(going, &why);
      (outcome, error, None)
    }
    other => other,
  };
  close(app, going.run, outcome, error.as_deref(), filed.as_ref());
}

/// A references run ended: its dossier filed, where it came to a result.
async fn references_ended(app: &App, going: &Going, result: Result<String, String>) {
  let run = going.run;
  let reference = going.reference.as_ref().expect("a references filing holds its ask");
  let filed = match &result {
    Ok(text) => filed_dossier(app, going, reference, text).await.map_err(|why| {
      let why = format!("the dossier was not filed: {why}");
      note(app, run, "filed", &why);
      why
    }),
    Err(why) => Err(why.clone()),
  };
  let (outcome, error, filed) = match filed {
    Ok(filed) => {
      note(
        app,
        run,
        "filed",
        &format!("The dossier was filed as document {}: {}", filed.id, filed.link),
      );
      ("answered", None, Some(filed))
    }
    Err(why) => {
      let (outcome, error) = unfinished(going, &why);
      (outcome, error, None)
    }
  };
  close(app, run, outcome, error.as_deref(), filed.as_ref());
}

/// A room's run ended: its result filed as a document and its room told, each as far as it can be. A run that
/// could not be closed still tells its room.
async fn room_ended(app: &App, going: &Going, model: &str, result: Result<String, String>) {
  let run = going.run;
  let ask = &going.ask;
  let mut pending = Vec::new();
  let (told, outcome, error, filed) = match &result {
    Ok(text) => 'room: {
      let code = document::run_language(ask.language.as_deref(), &ask.query);
      let drawn = document::draw(text, words::search_document(code));
      let filing = match document::filing(&drawn, run, &ask.key, &ask.query, code, ask.room_id) {
        Ok(filing) => filing,
        Err(short) => {
          let why = format!("the result was not filed: {short}");
          note(app, run, "filed", &format!("The result was not filed, since {short}."));
          let told = whole_instruction(run, ask, model, &Err(why.clone()));
          break 'room (Some(told), "failed", Some(why), None);
        }
      };
      let filed = match crate::relations::owning(going.owner) {
        Ok(owner) => document::file(app, owner, &drawn, &filing, run).await,
        Err(why) => Err(why),
      };
      match filed {
        Ok(filed) => {
          note(
            app,
            run,
            "filed",
            &format!("The result was filed as document {}: {}", filed.id, filed.link),
          );
          // The document's page is opened before the run closes, so a restart finds what it lacks.
          pending = document::room_pending(code);
          let retry = (!pending.is_empty()).then(|| now_ms() + app.settings.retry_minutes * 60_000);
          if let Err(why) = app.store.open_page(filed.id, None, &[code.to_owned()], &pending, retry) {
            eprintln!("bmo-research: research {run}'s document {} was not kept as a page: {why}", filed.id);
          }
          let brief = brief_of(text).unwrap_or_else(|| text.clone());
          (Some(linked_instruction(run, ask, &brief, &filed.link)), "answered", None, Some(filed))
        }
        Err(why) => {
          note(
            app,
            run,
            "filed",
            &format!("The result was not filed, so it goes to the room whole: {why}"),
          );
          (Some(whole_instruction(run, ask, model, &result)), "answered", None, None)
        }
      }
    }
    Err(why) => match going.loss() {
      Some(loss) => {
        let told = match app.store.research_run(run) {
          Ok(row) => Some(cut_instruction(&row, &cut_error(why, &loss))),
          Err(why) => {
            eprintln!(
              "bmo-research: research {run} was cut and its row was not read, so its room is not told: {why:?}"
            );
            None
          }
        };
        (told, "cut", Some(cut_error(why, &loss)), None)
      }
      None => (Some(whole_instruction(run, ask, model, &result)), "failed", Some(why.clone()), None),
    },
  };
  if !close(app, run, outcome, error.as_deref(), filed.as_ref()) {
    return;
  }
  let row = match app.store.research_run(run) {
    Ok(row) => row,
    Err(why) => {
      eprintln!(
        "bmo-research: research {run} ended and its row was not read, so its room is not told: {why:?}"
      );
      return;
    }
  };
  if !row.tells {
    return;
  }
  let Some(told) = told else {
    return;
  };
  match (&filed, pending.first()) {
    (Some(_), Some(lacks)) => {
      let every = app.settings.retry_minutes;
      let said = format!(
        "The room is told once the document has its narration ({lacks}), asked again every {every} minutes \
         until it is attached."
      );
      note(app, run, "filed", &said);
      finish_told(app, &row).await;
    }
    _ => {
      tell(app, run, &told).await;
    }
  }
}

/// A room's document finished as far as it can be now (`docs/runner.md`, 「The narration's sound」): its
/// narration, where its result has a script and it lacks the sound, spoken as written in the question's
/// language and attached at the document's head; what it still lacks kept, to be asked again
/// `retry_minutes` from now; and, once it lacks nothing, its labels set without `pending` and its room told,
/// once, with the document's live link. A document being finished now is left to that finishing. Every call
/// of the archive acts for the run's owner; where none is had, the document is asked again on the next retry
/// wait.
pub async fn finish_told(app: &App, row: &ResearchRunRow) {
  let (run, Some(document_id)) = (row.id, row.document_id) else {
    return;
  };
  let Some(_held) = app.pages.hold(document_id) else {
    return;
  };
  let owner = match crate::relations::owning(row.owner) {
    Ok(owner) => owner,
    Err(why) => {
      eprintln!("bmo-research: research {run}'s document {document_id} is asked again later: {why}");
      let next = now_ms() + app.settings.retry_minutes * 60_000;
      let Some(state) = crate::unread(
        &format!("research {run}'s document {document_id}'s page state was not read"),
        app.store.page_state(document_id),
      ) else {
        return;
      };
      let _ = app.store.pend_page(document_id, &state.pending, Some(next));
      return;
    }
  };
  let Some(written) = row.written.clone() else {
    eprintln!("bmo-research: research {run}'s document {document_id} is not told: the run kept no result");
    return;
  };
  let ask = ResearchRunAsk {
    key: row.key.clone(),
    query: row.query.clone(),
    language: row.language.clone(),
    room_id: row.room_id,
    ..ResearchRunAsk::default()
  };
  // A document gone before its room was told leaves the result to be told whole, once.
  if dive::gone(app, owner, run, document_id).await {
    note(app, run, "filed", "The document is gone, so its room is told the result whole.");
    tell(app, run, &whole_instruction(run, &ask, &row.model, &Ok(written))).await;
    return;
  }
  let state = match app.store.page_state(document_id) {
    Ok(state) => state,
    Err(why) => {
      eprintln!("bmo-research: research {run}'s document {document_id} could not be read: {why}");
      return;
    }
  };
  let code = document::run_language(row.language.as_deref(), &row.query);
  let mut written = written;
  let mut drawn = document::draw(&written, words::search_document(code));
  let script = drawn.narration.clone().filter(|script| !script.trim().is_empty());
  let lacking = !state.narrations.iter().any(|had| had == code);
  let next = now_ms() + app.settings.retry_minutes * 60_000;
  let claimed = match app.store.claim_page(document_id, next, false, lacking) {
    Ok(claimed) => claimed,
    Err(why) => {
      eprintln!("bmo-research: research {run}'s document {document_id} could not be claimed: {why}");
      return;
    }
  };
  let mut narrations = state.narrations.clone();
  // The room told already, at a sound's earlier failure, is not told again.
  let Some(log) = crate::unread(&format!("research {run}'s log was not read"), app.store.research_log(run))
  else {
    return;
  };
  let told_before = log.iter().any(|line| line.kind == "told");
  let mut failed_first = false;
  let mut unheard = None;
  let mut told_early = false;
  if lacking {
    let name = dive::sound_name(code);
    let narrate = async {
      let (whole, script) = match script.clone() {
        Some(script) => (written.clone(), script),
        None => {
          let whole = narrate_apart(app, run, claimed.narration_tries).await?;
          let drawn = document::draw(&whole, words::search_document(code));
          let script = drawn
            .narration
            .filter(|script| !script.trim().is_empty())
            .ok_or_else(|| "the narration asked apart left no script in the result".to_owned())?;
          (whole, script)
        }
      };
      dive::narration(
        app,
        owner,
        (run, document_id),
        (code, Speech::Written(&script)),
        &name,
        Some("head"),
        row.asked_by.as_deref(),
      )
      .await?;
      Ok::<String, String>(whole)
    };
    let made = {
      tokio::pin!(narrate);
      let patience = Duration::from_secs(words::runner().narration.tell_after_minutes * 60);
      tokio::select! {
        made = &mut narrate => made,
        () = tokio::time::sleep(patience) => {
          if !told_before {
            note(app, run, "filed", "The narration has not come yet, so the room is told now without its sound.");
            tell_linked(app, owner, row, &ask, &written, document_id).await;
            told_early = true;
          }
          narrate.await
        }
      }
    };
    match made {
      Ok(whole) => {
        if whole != written {
          drawn = document::draw(&whole, words::search_document(code));
          written = whole;
        }
        narrations.push(code.to_owned());
        let _ = app.store.keep_narrations(document_id, &narrations);
        note(app, run, "narration", &format!("The {code} narration was attached."));
      }
      Err(why) => {
        eprintln!("bmo-research: research {run}'s {code} narration was not made: {why}");
        note(app, run, "narration", &format!("The {code} narration was not made: {why}"));
        failed_first = !told_before && !told_early;
        unheard = Some(why);
      }
    }
  }
  if let Some(why) = unheard
    && claimed.narration_tries >= words::runner().narration.tell_failing_after_tries
    && !log.iter().any(|line| line.kind == UNHEARD)
  {
    let link = match app.peers.share(owner, document_id).await {
      Ok(link) => link,
      Err(_) => row.link.clone().unwrap_or_default(),
    };
    let said = fill(
      &words::report().unheard,
      &[
        ("name", &row.query),
        ("tries", &claimed.narration_tries.to_string()),
        ("why", &why),
        ("link", &link),
      ],
    );
    if tell(app, run, &unheard_instruction(run, ask.room_id, said)).await {
      note(
        app,
        run,
        UNHEARD,
        &format!("The room was told the narration has failed {} times.", claimed.narration_tries),
      );
    }
  }
  let pending = if narrations.iter().any(|had| had == code) {
    Vec::new()
  } else {
    vec![format!("narration-{code}")]
  };
  let _ = app.store.pend_page(document_id, &pending, (!pending.is_empty()).then_some(next));
  if failed_first {
    note(
      app,
      run,
      "filed",
      "The narration's first try failed, so the room is told now without its sound.",
    );
    tell_linked(app, owner, row, &ask, &written, document_id).await;
  }
  if pending == state.pending {
    return;
  }
  let labels = document::room_labels(&drawn, run, &row.key, &row.query, code, &pending);
  let set = app
    .peers
    .artifact_send(
      owner,
      reqwest::Method::PATCH,
      &format!("/documents/{document_id}"),
      &json!({ "labels": labels }),
    )
    .await;
  if let Err(why) = set {
    eprintln!("bmo-research: research {run}'s document {document_id}'s labels were not set: {why}");
  }
  if !pending.is_empty() {
    return;
  }
  if told_before || told_early {
    note(app, run, "filed", "The document has its narration; its room was told before it came.");
    return;
  }
  note(app, run, "filed", "The document has its narration, so its room is told.");
  tell_linked(app, owner, row, &ask, &written, document_id).await;
}

// The room told the answer in brief and the document's live link, else the link it was filed with.
async fn tell_linked(
  app: &App,
  owner: Owner,
  row: &ResearchRunRow,
  ask: &ResearchRunAsk,
  written: &str,
  document_id: i64,
) {
  let run = row.id;
  let link = match app.peers.share(owner, document_id).await {
    Ok(link) => link,
    Err(why) => {
      eprintln!("bmo-research: research {run}'s document {document_id} has no live link now: {why}");
      row.link.clone().unwrap_or_default()
    }
  };
  let brief = brief_of(written).unwrap_or_else(|| written.to_owned());
  tell(app, run, &linked_instruction(run, ask, &brief, &link)).await;
}

/// Why a run that met a loss was cut: its own failure, and the loss where that was not the failure itself.
fn cut_error(why: &str, loss: &str) -> String {
  if why == loss { why.to_owned() } else { format!("{why}; {loss}") }
}

/// The room a run's end is told in: the one it names, else its owning account's private room. A run a unit
/// owns, or one naming no owner, that names no room has none to tell, and its log says so.
async fn tell(app: &App, run: i64, told: &Value) -> bool {
  let _telling = app.stop.tell();
  let mut told = told.clone();
  if told["room"].is_null() {
    let room = match app.store.research_run(run).map(|row| row.owner) {
      Ok(Some(Owner::Account(account))) => app.peers.private_room(account).await,
      Ok(Some(Owner::Unit(unit))) => Err(format!("it names no room, and unit {unit} has none of its own")),
      Ok(None) => Err("it names no room and no owner".to_owned()),
      Err(refusal) => Err(format!("{refusal:?}")),
    };
    match room {
      Ok(room) => told["room"] = json!(room),
      Err(why) => {
        note(app, run, "told", &format!("The room was not told: {why}"));
        return false;
      }
    }
  }
  match app.peers.instruct_end(&told).await {
    Ok(()) => {
      note(app, run, "told", "The room was told.");
      true
    }
    Err(why) => {
      note(app, run, "told", &format!("The room was not told: {why}"));
      false
    }
  }
}

// What the room is told.

/// The structure lines a result's blocks open with, which end the block before them.
const BLOCK_OPENERS: [&str; 6] =
  ["VERDICT:", "SUMMARY:", "SECTION:", "UNCONFIRMED:", "===ITEM===", "SOURCE "];

// The value of a head line, such as `TITLE: <it>`, where the result writes one.
fn head_line<'a>(result: &'a str, name: &str) -> Option<&'a str> {
  result
    .lines()
    .find_map(|line| line.trim().strip_prefix(name).map(str::trim))
    .filter(|value| !value.is_empty())
}

// The block a structure line opens, to the next one, where the result writes it.
fn block(result: &str, opener: &str) -> Option<String> {
  let mut lines = result.lines().skip_while(|line| line.trim() != opener);
  lines.next()?;
  let text: Vec<&str> = lines
    .take_while(|line| !BLOCK_OPENERS.iter().any(|next| line.trim_start().starts_with(next)))
    .collect();
  Some(text.join("\n").trim().to_owned()).filter(|text| !text.is_empty())
}

/// The answer in brief a result gives the room: its verdict, else a summary it still writes, else its title.
pub fn brief_of(result: &str) -> Option<String> {
  block(result, "VERDICT:")
    .or_else(|| block(result, "SUMMARY:"))
    .or_else(|| head_line(result, "TITLE:").map(str::to_owned))
}

/// An instruction for the room, its words said: as a notice of the run's end, for the room the run names, or
/// for none, which `tell` fills with the run's owning account's private room.
fn instruction(run: i64, room: Option<i64>, said: String, summary: String) -> Value {
  json!({
    "room": room.filter(|room| *room != 0),
    "said": { "order": said },
    "sort": "notice",
    "kind": format!("research-ended:{run}"),
    "summary": summary,
    "events": [format!("research-ended:{run}")],
  })
}

/// The instruction of a run that ended without an answer, with the receiver's fixed line saying so at once.
fn failed_instruction(run: i64, room: Option<i64>, said: String, summary: String, why: &str) -> Value {
  let mut body = instruction(run, room, said, summary);
  body["line"] = json!({ "code": "research-failed", "run": run, "why": why });
  body
}

/// The run's log kind of the notice that its narration keeps failing, told once.
pub const UNHEARD: &str = "unheard";

/// The notice that a run's document has no narration yet and the daemon goes on trying, for the room the run
/// names or its owning account's private room.
fn unheard_instruction(run: i64, room: Option<i64>, said: String) -> Value {
  let kind = format!("research-unheard:{run}");
  json!({
    "room": room.filter(|room| *room != 0),
    "said": { "order": said },
    "sort": "notice",
    "kind": kind,
    "summary": format!("The research {run}'s narration is not made"),
    "events": [kind],
  })
}

/// An answered run whose document was filed: the answer in brief and the one link, with the shape the chat
/// agent answers in.
pub fn linked_instruction(run: i64, ask: &ResearchRunAsk, brief: &str, link: &str) -> Value {
  let said = format!(
    "The research on {} answered \"{}\". The answer in brief:\n\n{brief}\n\nIts document, with the grounds and \
     the sources: {link}\n\nTell the person who asked the answer in one or two short lines, in their language and your own \
     voice, saying what was found and never how, then this one link on a line of its own. Put no grounds, \
     sources or document text in the chat: they stand in the document.",
    ask.key,
    ask.query.trim()
  );
  instruction(run, ask.room_id, said, format!("The research {run} ended"))
}

/// A run whose result could not be filed, told whole, or a run that ended with no answer.
pub fn whole_instruction(
  run: i64,
  ask: &ResearchRunAsk,
  model: &str,
  result: &Result<String, String>,
) -> Value {
  let said = match result {
    Ok(text) => format!(
      "The research on {} ({model}) answered: \"{}\".\n\nIts result, as the run wrote it:\n\n{text}\n\nTell the \
       person who asked this result in their language, whole, keeping every figure, source and address as it stands.",
      ask.key,
      ask.query.trim()
    ),
    Err(why) => format!(
      "The research on {} (\"{}\") ended with no answer: {why}\n\nTell the person who asked what it could not do, and what \
       was tried.",
      ask.key,
      ask.query.trim()
    ),
  };
  let summary = format!("The research {run} ended");
  match result {
    Ok(_) => instruction(run, ask.room_id, said, summary),
    Err(why) => failed_instruction(run, ask.room_id, said, summary, why),
  }
}

/// A cut run: what it had written, handed back as unfinished, or one line saying the work was cut off.
pub fn cut_instruction(row: &ResearchRunRow, why: &str) -> Value {
  let asked = Some(row.query.trim())
    .filter(|q| !q.is_empty())
    .map(|q| format!(" (\"{q}\")"))
    .unwrap_or_default();
  let said = match row.written.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
    Some(text) => format!(
      "The research on {}{asked} was cut off before it finished. What it had written:\n\n{text}\n\nHand the \
       person who asked what it had written, in their language, saying it is unfinished.",
      row.key
    ),
    None => format!(
      "The research on {}{asked} was cut off before it wrote anything.\n\nTell the person who asked in one line that the work \
       was cut off.",
      row.key
    ),
  };
  failed_instruction(row.id, row.room_id, said, format!("The research {} was cut", row.id), why)
}

/// Everything an owner held of agency given back by the owner's release; the sessions agency ended with it, or
/// none where the release did not go through.
async fn release_owner(peers: &Peers, owner: &str) -> Option<Vec<String>> {
  match peers.release_owner(owner).await {
    Ok(ended) => Some(ended),
    Err(fault) => {
      eprintln!("bmo-research: what {owner} held of agency was not given back: {fault}");
      None
    }
  }
}

/// A daemon's start (`docs/runner.md`, 「A restart」): every run its store holds open closed as cut and its room
/// told, each session a run left standing ended once its turn is over, and each notice to an agent left under
/// way given back the same way. Answers how many were cut.
pub async fn sweep(app: &Arc<App>) -> usize {
  let (cut, sessions) =
    give_back_runs(app, "the research unit restarted while the run was under way").await;
  // A session left standing — the rounds' beside the first, or one still in a turn — is ended once its turn is
  // over; a page's check left pending is asked again on its retry wait.
  for (run, session) in sessions {
    let app = app.clone();
    tokio::spawn(async move { end_session(&app, run, &session).await });
  }
  // A notice to an agent under way holds a slot and a session under its item: the session is ended once its
  // turn is over, and only then is everything its owner holds given back, so the checkout is not let go under
  // a turn still going.
  let mut notices: BTreeMap<i64, Vec<(String, String)>> = BTreeMap::new();
  for (item, kind, value) in
    crate::unread("the notice holds were not read", app.store.notice_holds()).unwrap_or_default()
  {
    notices.entry(item).or_default().push((kind, value));
  }
  for (item, held) in notices {
    let app = app.clone();
    tokio::spawn(async move {
      let ground = (&app.peers, &app.store);
      for (kind, session) in held.iter().filter(|(kind, _)| kind == dive::NOTICE_SESSION) {
        end_session_held(ground, (item, kind), session).await;
      }
      if release_owner(&app.peers, &format!("research:notice:{item}")).await.is_none() {
        return;
      }
      for (kind, token) in held.iter().filter(|(kind, _)| kind == dive::NOTICE_SLOT) {
        let _ = app.store.let_go(item, kind, token);
      }
    });
  }
  cut
}

/// A daemon's stop once its drain has ended (`docs/runner.md`, 「A stop」): every run its store still holds open
/// closed as cut and its room told, and every session it held ended as a start would end it, those ends waited
/// on together up to `END_ON_STOP`. A session still in a turn by then keeps its hold for the next start.
/// Answers how many were cut.
pub async fn hand_back(app: &Arc<App>) -> usize {
  let (cut, sessions) = give_back_runs(app, "the research unit stopped while the run was under way").await;
  let ends: Vec<_> = sessions
    .into_iter()
    .map(|(run, session)| {
      let app = app.clone();
      tokio::spawn(async move { end_session(&app, run, &session).await })
    })
    .collect();
  let _ = tokio::time::timeout(END_ON_STOP, async move {
    for end in ends {
      let _ = end.await;
    }
  })
  .await;
  cut
}

/// One run stopped by its owner: its row closed as cut, its task told to leave its work, and every session it
/// holds interrupted, so a turn going answers and its session ends. No room is told. Answers false where the
/// run had closed already.
pub async fn stop_run(app: &Arc<App>, run: i64) -> Result<bool, String> {
  if !app.store.close_research_run(run, "cut", Some(STOPPED), None)? {
    return Ok(false);
  }
  note(app, run, "ended", &format!("The research was cut: {STOPPED}."));
  app.stop_run(run);
  for (_, session) in app.store.holds(run)? {
    if let Err(why) = app.peers.interrupt_session(&session).await {
      eprintln!("bmo-research: the session {session} of research {run} was not interrupted: {why}");
    }
  }
  Ok(true)
}

/// Every run held open closed as cut for `why` and its room told, and every session it or a closed run's page
/// check still held answered back, to be ended. A run is closed before what it held is let go, so its own task,
/// where one still goes, finds it closed and tells no room again. Answers how many were cut, and the sessions
/// still held, by run.
async fn give_back_runs(app: &Arc<App>, why: &str) -> (usize, Vec<(i64, String)>) {
  let open = match app.store.open_research_runs() {
    Ok(open) => open,
    Err(why) => {
      eprintln!("bmo-research: the open research runs could not be read: {why}");
      return (0, Vec::new());
    }
  };
  // What each run held is read before any is closed, so a run closed here is counted once.
  let mut held: Vec<(i64, String)> = Vec::new();
  for (run, _, value) in
    crate::unread("the closed runs' holds were not read", app.store.closed_holds()).unwrap_or_default()
  {
    held.push((run, value));
  }
  for row in &open {
    held.extend(
      crate::unread(&format!("run {}'s holds were not read", row.id), app.store.holds(row.id))
        .unwrap_or_default()
        .into_iter()
        .filter(|(kind, _)| kind == SESSION)
        .map(|(_, value)| (row.id, value)),
    );
  }
  for row in &open {
    let closed = crate::unread(
      &format!("run {} was not closed", row.id),
      app.store.close_research_run(row.id, "cut", Some(why), None),
    );
    if closed == Some(true) {
      note(app, row.id, "ended", &format!("The research was cut: {why}."));
      if row.tells {
        tell(app, row.id, &cut_instruction(row, why)).await;
      }
    }
  }
  (open.len(), held)
}
