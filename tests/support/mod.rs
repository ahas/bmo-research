//! What the tests share: a scratch data root, the daemon's app over it, and the stand-ins it asks, each a
//! module of its own and keeping every request it was asked.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use bmo_research_client::{ResearchClient, ResearchRunState, ResearchRunView};
use research_server::App;
use research_server::config::{Paces, Settings};
use research_server::store::Store;
use research_server::structure::skeleton;
use research_server::words::{self, SeedPreset};
use serde_json::{Value, json};

mod accounts;
mod agency;
mod cards;
mod documents;
mod job;
mod receiver;
mod sources;
mod speech;
mod tool_host;

pub use accounts::{Owned, accounts};
use agency::{KeyedEnd, serve_agency};
pub use agency::{OPENING, OPENING_PICTURES, REVIEW_REFUSAL, Seat, VERDICT, checkout_of, result_text};
pub use cards::cards;
pub use documents::documents;
pub use job::{agenda, job};
pub use receiver::receiver;
pub use sources::sources;
pub use speech::speech;
pub use tool_host::{ISSUER, tool_host};

/// One request a stand-in was asked: the unit, the method, the path with its query, the body and, for the
/// archive, the owner its `Owner-Key` or `Owner-Unit` named.
#[derive(Debug, Clone)]
pub struct Asked {
  pub unit: &'static str,
  pub method: String,
  pub path: String,
  pub body: Value,
  pub owner: Named,
}

/// The owner headers a call of the archive named, each as written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
  pub key: Option<String>,
  pub unit: Option<String>,
}

impl Named {
  pub fn account(account: i64) -> Named {
    Named {
      key: Some(account.to_string()),
      unit: None,
    }
  }

  pub fn unit(unit: i64) -> Named {
    Named {
      key: None,
      unit: Some(unit.to_string()),
    }
  }
}

/// The account the ground's seed categories and research settings are settled to, which the tests' clients
/// call as.
pub const ACCOUNT: i64 = 41;

/// The account the ground's owner is, as the clients and the daemon name it.
pub fn account() -> bmo_research_client::Owner {
  bmo_research_client::Owner::Account(ACCOUNT)
}

/// A run's result as the stand-in agency's turns write it, and the document the archive files it as: its id,
/// its head and the text the archive answers for it.
#[derive(Debug, Clone)]
pub struct Filed {
  pub id: i64,
  pub title: String,
  pub description: String,
  pub content: String,
}

/// A file attached to a document: the document, the attachment's id, its name, its type, its role and its
/// bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
  pub document: i64,
  pub id: i64,
  pub name: String,
  pub media_type: String,
  pub role: Option<String>,
  pub bytes: Vec<u8>,
}

/// How the stand-ins answer, and what they were asked.
#[derive(Default)]
pub struct World {
  /// The documents the archive no longer holds, which it answers 404 for.
  pub gone_documents: BTreeSet<i64>,
  pub asked: Vec<Asked>,
  /// The statuses the next session starts are answered with; 201 once these run out.
  pub session_answers: VecDeque<u16>,
  /// The statuses the next reads of a role are answered with; 200 once these run out.
  pub role_answers: VecDeque<u16>,
  pub next_session: i64,
  pub next_slot: i64,
  /// Each slot's token and the road its ask fixed, by the request key it was first asked under, as agency
  /// keeps a key to its one request.
  pub slot_keys: BTreeMap<String, (String, Option<(String, String)>)>,
  /// Each slot's role, by token.
  pub slot_roles: BTreeMap<String, String>,
  /// The slots given back, by token, whose key an ask under it again is refused.
  pub slots_finished: BTreeSet<String>,
  /// Each slot's owner, by token, as its ask named it.
  pub slot_owners: BTreeMap<String, String>,
  /// The role session each slot is bound to, by token: the last one started on it.
  pub slot_sessions: BTreeMap<String, String>,
  /// How each slot was given back, by token: its state, who gave it back and the words it was given back
  /// with.
  pub given_back: BTreeMap<String, (String, String, String)>,
  /// Every owner whose release was asked, in order.
  pub owners_released: Vec<String>,
  /// The repositories agency holds no row of.
  pub repositories_missing: BTreeSet<String>,
  /// How many admission asks a slot waits through before it is let in.
  pub slot_waits: u32,
  /// The research runs whose turns end failed, having written nothing.
  pub failing: BTreeSet<i64>,
  /// The research runs whose turns agency cannot carry, answered 503 as agency failing on its side.
  pub turns_lost: BTreeSet<i64>,
  /// The role's agents as the stand-in holds them, in the order its role's configuration gives them;
  /// `role_agents()` while none are set. A test sets these to change a road between runs.
  pub agents: Option<Value>,
  /// The features a role's read tells; research on with nothing picked and its review on one picked road
  /// while none are set.
  pub functions: Option<Value>,
  /// The roads the stand-in answers carry no run now, whatever a start names.
  pub closed_roads: BTreeSet<(String, String)>,
  /// The supervisors the stand-in holds, each with its roads in order, for a run one of them asks.
  pub supervisor_roads: BTreeMap<String, Vec<Value>>,
  /// The roads each supervisor's research setting names, which a run it asks goes out on first; none where a
  /// supervisor's researches take the research agents' own.
  pub research_roads: BTreeMap<String, Vec<Value>>,
  /// The seat each session went out on, by session id.
  pub session_seats: BTreeMap<String, Seat>,
  /// What holds a launch on the machine the stand-in names; empty where launches are not held.
  pub launches_held: Vec<String>,
  /// The job items raised, with the next one's number.
  pub job_items: Vec<Value>,
  pub next_job_item: i64,
  /// Whether the job service refuses every item raised in it, so a repair does not reach the queue.
  pub job_failing: bool,
  /// Whether each refusal names a reason of its own, as the live job service's differ by column.
  pub job_reasons_differ: bool,
  /// The lead items (`research-item` labels) whose repairs the job service refuses while the rest are taken.
  pub job_refused: BTreeSet<String>,
  pub job_refusals: i64,
  /// While set, every research turn waits.
  pub holding: bool,
  /// The research runs whose turns wait while they are named here.
  pub held_runs: BTreeSet<i64>,
  /// The turns, by their whole names, that wait while they are named here.
  pub held_turns: BTreeSet<String>,
  /// How long a branch's turn takes, in milliseconds.
  pub branch_wait_ms: u64,
  /// While set, every branch's turn waits.
  pub branch_holding: bool,
  /// While set, the receiver holds every instruction it is sent before it answers.
  pub receiver_holding: bool,
  /// While set, the receiver refuses every instruction whose kind starts with it.
  pub receiver_refusing: Option<String>,
  /// How many ends of a session are answered busy before one is answered.
  pub busy_ends: u32,
  /// How many sends of a turn are answered busy, the session in a turn an earlier send lost, before one is
  /// carried.
  pub busy_turns: u32,
  /// The endings the sends of a turn, by its whole name, are given up with, one a send, before it answers.
  pub given_up: BTreeMap<String, Vec<&'static str>>,
  /// How many sends of a turn end `card-taken`, having written what is unfinished.
  pub taken_turns: u32,
  /// How many reads of a session's state name a run going in it before one names none.
  pub turn_running_reads: u32,
  /// Whether the tool host lists no web tool.
  pub no_listing: bool,
  /// What each research run's turns write, and the document the archive files it as.
  pub filed: BTreeMap<i64, Filed>,
  /// The share links made, by document.
  pub shares: Vec<(i64, String)>,
  /// The names the archive already holds.
  pub archived: Vec<String>,
  /// The room the receiver names as every account's private room.
  pub private_room: i64,
  /// The relations the stand-in account service holds: subject, relation and object.
  pub relations: BTreeSet<(String, String, String)>,
  /// The unit each account stands in, as the stand-in account service places it.
  pub homes: BTreeMap<i64, i64>,
  /// The accounts the account service holds no more.
  pub gone: BTreeSet<i64>,
  /// The organisation units the account service holds, each as it answers one.
  pub units: BTreeMap<i64, Value>,
  /// The rooms the receiver holds, each with the accounts in it.
  pub rooms: BTreeMap<i64, Vec<i64>>,
  /// How many people each room's chat lists; a room not named stands on the record alone.
  pub chats: BTreeMap<i64, usize>,
  /// While set, the account service answers every call 503.
  pub accounts_down: bool,
  /// The units' keys the stand-in account service knows, each with the unit it names.
  pub keys: BTreeMap<String, String>,
  /// The owner records the stand-in account service holds, by label.
  pub owners: BTreeMap<String, Owned>,
  pub shares_made: i64,
  /// The statuses the next translation asks are answered with; 200 once these run out.
  pub translation_answers: VecDeque<u16>,
  /// How long the next translation waits before it is answered, in milliseconds: a card granted late.
  pub translation_wait_ms: u64,
  /// A text longer than this many characters is refused 413 `too-large`.
  pub too_large_over: Option<usize>,
  /// A text longer than this many characters is answered with the first half of its translation, cut off
  /// mid-sentence.
  pub cut_over: Option<usize>,
  /// While set, a text of more than two paragraphs is answered with its first two joined into one.
  pub merging: bool,
  /// The script a narration turn writes; a short one where none is set.
  pub narration: Option<String>,
  /// How many narration turns write nothing before the script comes.
  pub narration_blank: usize,
  /// What each research run's turns write as it stands, in place of its filed result.
  pub raw: BTreeMap<i64, String>,
  /// What an advisory run's scope turn writes; `IN SCOPE` where it is not set.
  pub scope: Option<String>,
  /// What a room run's preset choice turn writes; `product` where it is not set.
  pub preset: Option<String>,
  /// What a deep dive's whole-document turn writes; none writes the run's result again.
  pub whole: Option<String>,
  /// What each review of a run's document answers, in the order they are asked; once they run out every
  /// review answers `PASS`.
  pub review: VecDeque<String>,
  /// How many review turns still end failed, having written nothing, each saying `REVIEW_REFUSAL` for why.
  pub reviews_failing: u32,
  /// The turns, by their whole names, that end failed with nothing written.
  pub turns_failing: Vec<String>,
  /// What a rewrite turn writes; none writes the run's own result again.
  pub rewrite: Option<String>,
  /// What a settle turn writes, once the last rewrite is spent; none writes the run's own result again.
  pub settle: Option<String>,
  /// What each fill turn of a run writes, in the order they are asked; once they run out the writes the run's
  /// result again, which fills nothing of what it was asked.
  pub fill: VecDeque<String>,
  /// What each node pass of a run writes, in the order they are asked; once they run out the run's
  /// result again.
  pub node: VecDeque<String>,
  /// What a deep dive's page-check turn writes; none writes `PASS`.
  pub check: Option<String>,
  /// While set, a page-check turn writes nothing.
  pub check_failing: bool,
  /// While set, a page-check turn waits.
  pub check_holding: bool,
  /// Whether a research turn writes its result as two text blocks, cut before its last section, its answer
  /// holding the second alone.
  pub two_blocks: bool,
  /// The text blocks the turn of each name writes, its answer the last block alone.
  pub blocks: BTreeMap<String, Vec<String>>,
  /// Each session's output as its last turn left it.
  pub outputs: BTreeMap<String, Value>,
  /// What each send under a key was answered, by its session and key.
  pub keyed: BTreeMap<(String, String), KeyedEnd>,
  /// The runs the turns carried were given, counted.
  pub runs_carried: i64,
  /// While set, a session's output names another run than the turn that ended.
  pub output_of_another_run: bool,
  /// The translations out at once now, and the most that ever were.
  pub translating: u32,
  pub translating_most: u32,
  /// While set, every document posted waits before it is filed.
  pub filing_holding: bool,
  /// The documents filed with `POST /documents`, as the archive answers them.
  pub posted: Vec<Value>,
  pub next_document: i64,
  /// Each page document's HTML as the archive keeps it: the last one filed or set.
  pub kept_pages: BTreeMap<i64, String>,
  /// Each document's labels as the archive keeps them: the last ones filed or set.
  pub kept_labels: BTreeMap<i64, Value>,
  /// The demands the stand-in master holds, by id, as it answers them.
  pub demands: BTreeMap<i64, Value>,
  pub next_demand: i64,
  /// While set, a demand asked waits for its card, every card in use, until it is granted.
  pub cards_busy: bool,
  /// While set, every demand read names a claimant that took its card.
  pub cards_taken: bool,
  /// Whether the translator answers each text with the note it was handed set before it.
  pub leaking: bool,
  /// The files attached to documents.
  pub attachments: Vec<Attached>,
  /// The service filling each slot, by the address it is called at.
  pub fillers: BTreeMap<String, String>,
  /// The slots no placed tool fills.
  pub unfilled_tools: Vec<String>,
  /// The syntheses the speaking service made, by id from 1: the key each was asked under and the text it speaks.
  pub syntheses: Vec<(Option<String>, String)>,
  /// Whether every synthesis the speaking service is asked fails.
  pub speech_failing: bool,
  /// A text whose synthesis fails while it is set.
  pub speech_failing_on: Option<String>,
  /// Whether the speaking service refuses every synthesis it is asked, as it refuses spoken words it cannot clear.
  pub speech_refusing: bool,
  /// The voice names the speaking service refuses with a status and a code, as it refuses one it has retired (422
  /// `retired-voice`) or does not know (404 `not-found`).
  pub speech_refused_names: Vec<(String, u16, String)>,
  /// What each synthesis waits on, one sentence for each reading of it in turn, before it is spoken.
  pub speech_waiting_on: Vec<String>,
  /// While set, every synthesis waits for its card, every card in use, however often it is read.
  pub speech_holding: bool,
  /// While set, the speaking service answers every reading of a synthesis 503.
  pub speech_down: bool,
  /// The syntheses read as failed, and those the speaking service holds no longer, by id.
  pub speech_failed: Vec<usize>,
  pub speech_gone: Vec<usize>,
  /// The markup the stand-in page reader answers each page address with; an address not here answers 404.
  pub pages: BTreeMap<String, String>,
  /// The picture the stand-in page reader answers each address with: its media type and its bytes; an address
  /// not here is refused.
  pub pictures: BTreeMap<String, (String, Vec<u8>)>,
  /// How many characters one slice of a page holds, however many were asked for.
  pub slice_chars: Option<usize>,
  /// The call that takes the stand-in agency away, by its method and the start of its path: it is answered
  /// 503 `stopping`, as agency's drain answers, and so is the next ask of it; then agency's process is gone
  /// for `agency_away_for` connections, every connection open to it cut, and it then stands again.
  pub agency_goes_away_on: Option<(String, String)>,
  pub agency_away_for: u32,
  /// The calls still to be answered 503 `stopping` while agency drains.
  pub agency_draining: u32,
  /// The connections still to be refused while agency's process is gone.
  pub agency_refusing: u32,
  /// Bumped to cut every connection open to the stand-in agency.
  pub agency_cut: tokio::sync::watch::Sender<u64>,
  /// The research turn agency restarts under, as a deployment restarts it: before the turn is carried, its
  /// session idle at the restart and the send answered 404; or once its end is handed back, as agency hands
  /// back a turn it picked up. Either way every session started before is gone and every slot bound to one is
  /// given back by `run-ended`.
  pub agency_restarts_before: Option<String>,
  pub agency_restarts_after: Option<String>,
  /// The sessions agency no longer holds, whose turns it answers 404.
  pub sessions_gone: BTreeSet<String>,
}

impl World {
  /// Agency restarted: every session it started is gone, whether it went out on a slot or as a seat of its
  /// role, and every slot bound to one given back.
  fn restarted(&mut self) {
    let bound: Vec<String> = self.slot_sessions.keys().cloned().collect();
    for session in self.session_seats.keys() {
      self.sessions_gone.insert(session.clone());
    }
    for token in bound {
      if self.slots_finished.insert(token.clone()) {
        self.given_back.insert(
          token,
          (
            "released".to_string(),
            "run-ended".to_string(),
            "its role session ended with the agency process that held it".to_string(),
          ),
        );
      }
    }
  }
}

pub type Shared = Arc<Mutex<World>>;

pub fn world() -> Shared {
  Arc::new(Mutex::new(World {
    private_room: 7,
    next_document: 900,
    next_demand: 4000,
    next_job_item: 600,
    ..World::default()
  }))
}

/// The mark the stand-in translator sets on every line it translates.
pub const KO: &str = "[ko] ";

/// What the stand-in translator answers for a text: every line marked as translated, a heading's after its
/// marks, so the text keeps its shape.
pub fn translated(text: &str) -> String {
  text
    .lines()
    .map(|line| {
      if line.trim().is_empty() {
        return line.to_string();
      }
      let marks = line.len() - line.trim_start_matches('#').len();
      if marks > 0 && line[marks..].starts_with(' ') {
        format!("{} {KO}{}", &line[..marks], line[marks..].trim_start())
      } else {
        format!("{KO}{line}")
      }
    })
    .collect::<Vec<_>>()
    .join("\n")
}

/// What the daemon sends the translator for a part: its pieces of prose, a blank line between two.
pub fn sent(part: &str) -> String {
  let pieces: Vec<String> = skeleton(part).pieces.into_iter().map(|piece| piece.text).collect();
  pieces.join("\n\n")
}

/// The Korean side the daemon sets back for a part the stand-in translator answered: each piece's
/// translation in its place, in the part's own structure.
pub fn korean_of(part: &str) -> String {
  let skeleton = skeleton(part);
  let said: Vec<String> = skeleton.pieces.iter().map(|piece| translated(&piece.text)).collect();
  skeleton.filled(&said)
}

/// The sound the stand-in speaking service speaks a text as.
pub fn spoken(text: &str) -> Vec<u8> {
  format!("OggS {text}").into_bytes()
}

fn keep(world: &Shared, unit: &'static str, method: &Method, uri: &Uri, body: &Bytes) {
  keep_named(world, unit, Named::default(), method, uri, body);
}

fn keep_named(world: &Shared, unit: &'static str, owner: Named, method: &Method, uri: &Uri, body: &Bytes) {
  let body = serde_json::from_slice(body).unwrap_or(Value::Null);
  world.lock().unwrap().asked.push(Asked {
    unit,
    method: method.to_string(),
    path: uri.to_string(),
    body,
    owner,
  });
}

/// Serves a router on a loopback port of its own: its address.
pub async fn serve(router: Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let addr = listener.local_addr().unwrap();
  tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
  format!("http://{addr}")
}

/// The stand-in skills a run is composed of, held as the folder every run of the process reads them from:
/// `prompts/skills/` holds the real ones, the plain-writing one placed there by the release build.
pub fn skills() -> PathBuf {
  let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/skills");
  research_server::words::hold_skills(folder.clone());
  folder
}

/// A fixture's text, from `tests/fixtures/`.
pub fn fixture(name: &str) -> String {
  std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name))
    .expect("the fixture reads")
}

/// A scratch data root, its own for each call.
pub fn scratch() -> PathBuf {
  static NEXT: AtomicU64 = AtomicU64::new(0);
  let n = NEXT.fetch_add(1, Ordering::SeqCst);
  let dir = std::env::temp_dir().join(format!("bmo-research-test-{}-{n}", std::process::id()));
  let _ = std::fs::remove_dir_all(&dir);
  std::fs::create_dir_all(dir.join("env")).unwrap();
  dir
}

/// The ground a test stands on: the stand-ins, the data root naming them, and the daemon's app over it.
pub struct Ground {
  pub world: Shared,
  pub app: Arc<App>,
  pub root: PathBuf,
  pub sources: String,
}

impl Ground {
  pub fn asked(&self, unit: &str) -> Vec<Asked> {
    self.world.lock().unwrap().asked.iter().filter(|a| a.unit == unit).cloned().collect()
  }

  pub fn asked_path(&self, unit: &str, method: &str, path: &str) -> Vec<Asked> {
    self
      .asked(unit)
      .into_iter()
      .filter(|a| a.method == method && a.path.starts_with(path))
      .collect()
  }

  /// The slots asked of agency for research work other than a notice: a research run, its branches and its
  /// page checks ask none, so this stands empty wherever those are what a test is about.
  pub fn run_slots(&self) -> Vec<Value> {
    self
      .asked_path("agency", "POST", "/slot-requests")
      .into_iter()
      .map(|a| a.body)
      .filter(|b| !b["requestKey"].as_str().unwrap_or_default().starts_with("research:notice:"))
      .collect()
  }

  /// The turns agency was sent whose name is the one given.
  pub fn turns_named(&self, name: &str) -> Vec<Value> {
    self
      .asked("agency")
      .into_iter()
      .filter(|a| a.method == "POST" && a.path.ends_with("/messages") && a.body["name"] == name)
      .map(|a| a.body)
      .collect()
  }

  /// The documents the research runs filed.
  pub fn run_documents(&self) -> Vec<Value> {
    self
      .asked_path("documents", "POST", "/documents")
      .into_iter()
      .map(|a| a.body)
      .filter(|b| b["actorName"] == "research")
      .collect()
  }

  /// The rewrites of a document that draw its page or set its body, in the order they were asked.
  pub fn rewrites(&self, document: i64) -> Vec<Value> {
    self
      .asked("documents")
      .into_iter()
      .filter(|a| a.method == "PATCH" && a.path == format!("/documents/{document}"))
      .filter(|a| a.body.get("html").is_some() || a.body.get("body").is_some())
      .map(|a| a.body)
      .collect()
  }

  /// The labels a document was set to alone, as what its page lacks changed, in order.
  pub fn label_sets(&self, document: i64) -> Vec<Value> {
    self
      .asked("documents")
      .into_iter()
      .filter(|a| a.method == "PATCH" && a.path == format!("/documents/{document}"))
      .filter(|a| a.body.get("html").is_none() && a.body.get("body").is_none())
      .map(|a| a.body["labels"].clone())
      .collect()
  }

  /// The keys the speaking service's syntheses were asked under, in order.
  pub fn synthesis_keys(&self) -> Vec<String> {
    self
      .asked_path("speech", "POST", "/syntheses")
      .into_iter()
      .map(|a| a.body["key"].as_str().unwrap_or_default().to_string())
      .collect()
  }

  /// The texts the speaking service was asked to speak, in order.
  pub fn spoken(&self) -> Vec<String> {
    self
      .asked_path("speech", "POST", "/syntheses")
      .into_iter()
      .map(|a| a.body["text"].as_str().unwrap_or_default().to_string())
      .collect()
  }
}

/// Each seed category holding no recipient given its owner's private room, as `bmo-research own` gives it.
pub async fn first_recipients(app: &App) {
  for category in app.store.bare_categories_of(account()).unwrap() {
    research_server::dive::first_recipient(app, &category, account()).await;
  }
}

/// A category's road set; empty words leave it naming none.
pub fn name_road(store: &Store, category: &str, provider: &str, model: &str) {
  let change = bmo_research_client::CategoryChange {
    provider: Some(provider.into()),
    model: Some(model.into()),
    ..Default::default()
  };
  store.change_category(category, &change).unwrap();
}

/// The names of every category the store keeps.
pub fn category_names(store: &Store) -> Vec<String> {
  store.categories().unwrap().into_iter().map(|category| category.name).collect()
}

/// A running run allowed `branches`.
pub fn running(ground: &Ground, branches: i64) -> i64 {
  let store = &ground.app.store;
  let run = store
    .open_research_run(&research_server::store::NewResearchRun {
      owner: Some(account()),
      key: "search",
      line: "search",
      query: "Q",
      language: None,
      asker: None,
      asked_by: None,
      options: None,
      room_id: Some(5),
      provider: "registered",
      model: "flash-next",
      branches_allowed: branches,
      tells: true,
      preset: None,
      nodes: None,
    })
    .unwrap();
  let record = json!({"run": run, "source": "search", "role": "voyager", "branches": branches, "pages": 8, "branchPages": 4, "branchesAt": "http://x"});
  store.keep_research_road(run, "registered", "flash-next", &record).unwrap();
  store.research_running(run).unwrap();
  ground
    .world
    .lock()
    .unwrap()
    .relate(&format!("user:{ACCOUNT}"), "owner", &format!("research/run:{run}"));
  run
}

/// The unit's own key written under `root`, which reading and following the owner records take.
pub fn keep_key(root: &std::path::Path) {
  std::fs::create_dir_all(root.join("env/identity")).unwrap();
  std::fs::write(root.join("env/identity/research.token"), "key-research\n").unwrap();
}

/// The stand-ins served, their addresses and tokens written into the data root's `env/` files the way each
/// unit keeps them, and the daemon's app over a fresh store.
pub async fn ground(change: impl FnOnce(&mut Settings)) -> Ground {
  let ground = unowned(change).await;
  // The seed categories and the research settings settled to the ground's account, as `bmo-research own`
  // settles a deployment's.
  ground.app.store.settle(account(), &[]).unwrap();
  // The seed categories name the watched road, so their tries stand on its engine's cards.
  for category in category_names(&ground.app.store) {
    name_road(&ground.app.store, &category, "registered", "flash-next");
  }
  ground
    .world
    .lock()
    .unwrap()
    .relate(&format!("user:{ACCOUNT}"), "owner", "research/settings:research");
  research_server::relations::write_owed(&ground.app).await;
  ground
}

/// The ground with nothing settled: the seed categories name no owner, as a store made before owners were
/// kept does.
pub async fn unowned(change: impl FnOnce(&mut Settings)) -> Ground {
  let world = world();
  let agency = serve_agency(world.clone()).await;
  let documents = serve(documents(world.clone())).await;
  let receiver = serve(receiver(world.clone())).await;
  let cards = serve(cards(world.clone())).await;
  let speech = serve(speech(world.clone())).await;
  let job = serve(job(world.clone())).await;
  let agenda = serve(agenda(world.clone())).await;
  let accounts = serve(accounts(world.clone())).await;
  let sources = serve(sources(world.clone())).await;
  let root = scratch();
  let port = agency.rsplit(':').next().unwrap();
  std::fs::write(
    root.join("env/agency.env"),
    format!("AGENCY_CONTROL_PORT={port}\nAGENCY_CONTROL_TOKEN=agency-test\n"),
  )
  .unwrap();
  std::fs::write(
    root.join("env/receiver.env"),
    format!("RECEIVER_ADDRESS={receiver}\nRECEIVER_TOKEN=receiver-test\n"),
  )
  .unwrap();
  std::fs::write(
    root.join("env/bmo-job.toml"),
    format!(
      "[server]\nlisten = \"{}\"\ntoken_file = \"job.token\"\n\n[database]\nurl = \"sqlite::memory:\"\n",
      job.trim_start_matches("http://")
    ),
  )
  .unwrap();
  std::fs::write(root.join("env/job.token"), "job-test\n").unwrap();
  std::fs::write(
    root.join("env/web.toml"),
    format!(
      "[server]\nlisten = \"{}\"\ntoken = \"web-test\"\n",
      accounts.trim_start_matches("http://")
    ),
  )
  .unwrap();
  std::fs::create_dir_all(root.join("tool-host")).unwrap();
  std::fs::write(root.join("tool-host/issuer-token"), format!("{ISSUER}\n")).unwrap();
  let socket = root.join("mcp-host.sock");
  let listener = tokio::net::UnixListener::bind(&socket).unwrap();
  let host = tool_host(world.clone());
  tokio::spawn(async move { axum::serve(listener, host).await.unwrap() });
  let mut settings = Settings::read("").unwrap();
  settings.data_root = root.clone();
  keep_key(&root);
  for (slot, address) in [
    ("common/documents", documents),
    ("common/agenda", agenda),
    ("agency/cards", cards),
    ("receiver/speech", speech),
  ] {
    world.lock().unwrap().fill(slot, &address);
  }
  // The engine watch names no model by default; the ground watches the road its runs go out on.
  settings.engine.models = vec![research_server::config::Watched {
    registration: "flash-next".into(),
    service: "local-llm".into(),
  }];
  settings.tool_host.socket = socket.to_string_lossy().into_owned();
  settings.poll_seconds = 0;
  let pace = std::time::Duration::from_millis(5);
  settings.paces = Paces {
    demand: pace,
    look: pace,
    end: pace,
    busy: pace,
    synthesis: pace,
    slots: std::time::Duration::ZERO,
  };
  settings.agency.away_first_ms = 1;
  settings.agency.away_most_ms = 5;
  settings.runner.skills = skills().to_string_lossy().into_owned();
  change(&mut settings);
  let store = Store::open(&settings.store_dir()).unwrap();
  let app = App::new(settings, store, "test-token".into()).unwrap();
  Ground {
    world,
    app,
    root,
    sources,
  }
}

impl World {
  /// The slot filled by the service at `address`.
  pub fn fill(&mut self, slot: &str, address: &str) {
    self.fillers.insert(slot.to_owned(), address.to_owned());
  }
}

/// Waits until the condition holds, at most a few seconds.
pub async fn until(what: &str, mut holds: impl FnMut() -> bool) {
  for _ in 0..1_000 {
    if holds() {
      return;
    }
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  panic!("{what} did not come");
}

/// A ground with the daemon's routes served, and the account's client of them.
pub async fn served() -> (Ground, String, ResearchClient) {
  let ground = ground(|_| {}).await;
  let base = serve(research_server::routes::router(ground.app.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(account()));
  (ground, base, client)
}

/// One pass of the daemon, the tries it takes carried to their ends.
pub async fn settle(ground: &Ground) {
  for handle in research_server::dive::tick(&ground.app).await {
    handle.await.unwrap();
  }
}

/// The run once it has closed and, where it tells its room, told it.
pub async fn closed(ground: &Ground, run: i64) -> ResearchRunView {
  for _ in 0..1500 {
    let row = ground.app.store.research_run(run).unwrap();
    let told = || ground.app.store.research_log(run).unwrap().iter().any(|line| line.kind == "told");
    if row.state == ResearchRunState::Closed && (!row.tells || told()) {
      return row.view();
    }
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  panic!("research run {run} did not close");
}

/// One of the seeded presets, by name.
pub fn seed_preset(name: &str) -> &'static SeedPreset {
  words::seed_presets()
    .iter()
    .find(|seed| seed.name == name)
    .unwrap_or_else(|| panic!("prompts/presets.toml holds no {name} preset"))
}
