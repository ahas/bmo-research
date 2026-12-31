//! The calls this unit makes into other services (`docs/api.md`, 「Calls this unit makes」). A unit of the core
//! is called at the address its own files under the data root's `env/` name, under this unit's key first and
//! then the token those files hold, read afresh at every call. A service filling a slot is called at the
//! address the account service's attachments name, under this unit's key alone; a slot nothing fills is not
//! called.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use bmo_app_attach::{Account, Slots};
use bmo_research_client::Owner;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Semaphore, watch};

use crate::config::{Paces, Settings};
use crate::relations::{Object, VIEWER};

/// Where results are filed as documents.
pub const DOCUMENTS: &str = "common/documents";
/// Where a topic's dated findings are written.
pub const AGENDA: &str = "common/agenda";
/// Where the card a local model needs is asked.
pub const CARDS: &str = "agency/cards";
/// Where a narration is spoken.
pub const SPEECH: &str = "receiver/speech";

/// The code agency answers a call with while the session it names is in a turn.
const SESSION_BUSY: &str = "session-busy";
/// The speaking service's code for a voice it has retired, and for a name it does not know.
const RETIRED_VOICE: &str = "retired-voice";
const NOT_FOUND: &str = "not-found";

/// The code agency answers a call with while it drains for its stop.
const STOPPING: &str = "stopping";

/// The code agency answers a session's start with when no road of the role can carry the run now: the one
/// refusal of a start that is waited out rather than failed (`docs/runner.md`, 「One run, step by step」).
const ROAD_CLOSED: &str = "road-closed";
/// The code agency refuses a supervisor it does not hold with; a run asked by one reads its role as no one's.
const UNKNOWN_SUPERVISOR: &str = "unknown-supervisor";

/// A key for one turn, never drawn again by this process or a later one: agency keeps a key's end, and
/// answers a send under it with that end.
pub fn turn_key() -> Result<String, Fault> {
  let drawn = random_hex::<16>().map_err(|e| Fault::kept(format!("no turn key could be drawn: {e}")))?;
  Ok(format!("research:{drawn}"))
}

/// `N` random bytes as `2 * N` hex digits.
pub(crate) fn random_hex<const N: usize>() -> Result<String, getrandom::Error> {
  let mut drawn = [0u8; N];
  getrandom::fill(&mut drawn)?;
  Ok(drawn.iter().map(|b| format!("{b:02x}")).collect())
}

/// A call's answer as agency gave it: its status and its body.
struct Answered {
  status: u16,
  body: String,
}

/// The header this unit's key goes in where the peer takes its own token as the bearer.
const CALLER_KEY: &str = "caller-key";

/// How this unit's own key goes to a peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRides {
  /// As the call's bearer.
  Bearer,
  /// In `Caller-Key` beside the peer's token, which stays the bearer: the account service.
  Beside,
  /// As the call's bearer and nothing else: a service filling a slot.
  Alone,
}

/// A unit's address, the bearer it takes and how this unit's key goes to it.
#[derive(Debug, Clone)]
pub struct Peer {
  pub name: &'static str,
  pub address: String,
  pub token: Option<String>,
  pub rides: KeyRides,
}

// The request with the peer's own token as its bearer, where the peer has one.
fn under_token(peer: &Peer, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
  match &peer.token {
    Some(token) => request.bearer_auth(token),
    None => request,
  }
}

/// The variables an env file holds, read as the unit that keeps it writes it.
pub fn env_file(path: &Path) -> Result<BTreeMap<String, String>, String> {
  let lines = dotenvy::from_path_iter(path).map_err(|e| format!("{}: {e}", path.display()))?;
  lines.map(|line| line.map_err(|e| format!("{}: {e}", path.display()))).collect()
}

fn token_file(path: &Path) -> Result<String, String> {
  std::fs::read_to_string(path)
    .map(|t| t.trim().to_string())
    .map_err(|e| format!("{}: {e}", path.display()))
}

/// A filed document, the fields the daemon reads.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
  pub id: i64,
  pub title: String,
  #[serde(default)]
  pub description: Option<String>,
  #[serde(default)]
  pub labels: BTreeMap<String, Value>,
}

/// Why a part came back untranslated: the translator found it too long, so it is cut smaller; or anything
/// else, which leaves the rendering pending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Untranslated {
  TooLarge,
  Failed(String),
}

/// Why a call into agency for a run's session, a turn or a notice's slot brought no answer: the failure's
/// sentence, whether what the run stands on went away (`docs/runner.md`, 「A cut run」) — agency answered
/// with a failure of its own (5xx), or, for a call naming a session, answered that it no longer holds it
/// (404), or gave the turn up (`stalled`, `program-lost`) — whether agency never answered at all, which only a stop of this unit ends a call with
/// (「Agency away」), and whether agency refused what was asked for the one reason it waits out: no road of the
/// role can carry the run now (「One run, step by step」).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
  pub why: String,
  pub lost: bool,
  pub away: bool,
  pub closed: bool,
}

impl Fault {
  pub(crate) fn kept(why: String) -> Fault {
    Fault {
      why,
      lost: false,
      away: false,
      closed: false,
    }
  }

  /// A refusal to wait out: agency said no road of the role can carry the run now.
  pub(crate) fn closed(why: String) -> Fault {
    Fault {
      closed: true,
      ..Fault::kept(why)
    }
  }

  pub(crate) fn lost(why: String) -> Fault {
    Fault {
      why,
      lost: true,
      away: false,
      closed: false,
    }
  }

  fn away(why: String) -> Fault {
    Fault {
      why,
      lost: true,
      away: true,
      closed: false,
    }
  }
}

impl std::fmt::Display for Fault {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(&self.why)
  }
}

impl From<Fault> for String {
  fn from(fault: Fault) -> String {
    fault.why
  }
}

/// Why a relation was not written: the account service holds no such subject, so none will be, or it did not take it.
#[derive(Debug)]
pub enum Unwritten {
  NoSubject(String),
  Untaken(String),
}

impl std::fmt::Display for Unwritten {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Unwritten::NoSubject(why) | Unwritten::Untaken(why) => f.write_str(why),
    }
  }
}

/// How a synthesis stands as a reading finds it: waiting for its card or being spoken, with the speaking
/// service's sentence on what it waits on where it says one; spoken; failed; gone, the service holding none
/// under its id; or absent, nothing filling the slot it would be read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Synthesis {
  Going(Option<String>),
  Done,
  Failed,
  Gone,
  Absent,
}

/// The job service's own settings file, the part the daemon reads: where it listens and the file its token
/// stands in.
#[derive(Deserialize)]
struct JobFile {
  server: JobServer,
}

#[derive(Deserialize)]
struct JobServer {
  listen: String,
  #[serde(default)]
  token_file: Option<String>,
}

/// A unit's own settings file whose `[server]` table names where it listens and its token, as the account
/// service's does: the parts the daemon reads.
#[derive(Deserialize)]
struct ServerFile {
  server: ServerTable,
}

#[derive(Deserialize)]
struct ServerTable {
  listen: String,
  token: String,
}

/// The gate's own settings file, the parts the daemon reads: where it answers and the file under `env/` its token
/// stands in.
#[derive(Deserialize)]
struct GateFile {
  address: String,
  #[serde(default)]
  token_file: Option<String>,
}

/// The longest the gate is waited on for one reading; its translator works through a queue.
pub const GATE_CEILING: Duration = Duration::from_secs(120);

/// A file a document keeps: its number, the name it is kept under, its type, and what it is read as where
/// the archive says.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
  pub id: i64,
  pub name: String,
  #[serde(default)]
  pub media_type: String,
  #[serde(default)]
  pub kind: Option<String>,
}

#[derive(Deserialize)]
struct Listed<T> {
  items: Vec<T>,
}

#[derive(Deserialize)]
struct Share {
  url: String,
}

/// A demand as the card master answers it, the parts the daemon reads: its id, its state (`waiting`,
/// `granted`, `partly` or `lent`), who took its card where one did, and why a card waits.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Demand {
  pub id: i64,
  #[serde(default)]
  pub state: String,
  #[serde(default)]
  pub taken: Option<Value>,
  #[serde(default)]
  pub reason: Option<CardWait>,
}

/// What agency answers for the machine it launches on: whether a launch is held now, and every reason it is
/// held on — its memory, load or disk, the jobs at work, and the launcher's own notice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchRoom {
  pub held: bool,
  pub reasons: Vec<String>,
}

/// Why a demand's card waits, as the master says it: its code and its sentence.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CardWait {
  #[serde(default)]
  pub code: Option<String>,
  #[serde(default)]
  pub text: Option<String>,
}

impl Demand {
  pub fn granted(&self) -> bool {
    self.state == "granted"
  }

  /// Whether a claimant or a lower tier took its card: the master names who did, or its card is no longer
  /// granted or lent.
  pub fn taken(&self) -> bool {
    self.taken.as_ref().is_some_and(|who| !who.is_null())
      || !matches!(self.state.as_str(), "granted" | "lent")
  }
}

#[derive(Clone)]
pub struct Peers {
  settings: Arc<Settings>,
  /// Whether this unit's stop was asked, which ends a call's wait for agency to come back.
  stopping: watch::Receiver<bool>,
  /// The translations out with agency's translator at once, across every page: at most
  /// `translation.parts_out_total`, every other waiting its turn here in the order it was asked.
  translating: Arc<Semaphore>,
  /// The peers whose refusal of this unit's key has been said.
  refused: Arc<Mutex<BTreeSet<&'static str>>>,
  slots: Arc<OnceLock<Slots>>,
}

impl Peers {
  pub fn new(settings: Arc<Settings>, stopping: watch::Receiver<bool>) -> Peers {
    Peers {
      stopping,
      translating: Arc::new(Semaphore::new(settings.translation.parts_out_total.max(1))),
      refused: Arc::default(),
      slots: Arc::default(),
      settings,
    }
  }

  pub(crate) fn paces(&self) -> &Paces {
    &self.settings.paces
  }

  /// Agency at the loopback port its env file names, 3220 where it names none.
  pub fn agency(&self) -> Result<Peer, String> {
    let vars = env_file(&self.settings.env_file(&self.settings.agency.env))?;
    let port = vars
      .get("AGENCY_CONTROL_PORT")
      .map(|p| p.trim().to_string())
      .unwrap_or_else(|| "3220".into());
    Ok(Peer {
      name: "agency",
      address: format!("http://127.0.0.1:{port}"),
      token: vars.get("AGENCY_CONTROL_TOKEN").cloned(),
      rides: KeyRides::Bearer,
    })
  }

  pub fn receiver(&self) -> Result<Peer, String> {
    let path = self.settings.env_file(&self.settings.receiver.env);
    let vars = env_file(&path)?;
    let address = vars
      .get("RECEIVER_ADDRESS")
      .cloned()
      .ok_or_else(|| format!("{} names no RECEIVER_ADDRESS", path.display()))?;
    Ok(Peer {
      name: "the receiver",
      address,
      token: vars.get("RECEIVER_TOKEN").cloned(),
      rides: KeyRides::Bearer,
    })
  }

  /// The gate at the address its own settings file names, with the token of the file it names.
  pub fn gate(&self) -> Result<Peer, String> {
    let path = self.settings.env_file(&self.settings.gate.settings);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: GateFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let token = match file.token_file.as_deref().map(str::trim).filter(|name| !name.is_empty()) {
      Some(name) => Some(token_file(&self.settings.env_file(name))?),
      None => None,
    };
    Ok(Peer {
      name: "the gate",
      address: file.address,
      token,
      rides: KeyRides::Bearer,
    })
  }

  /// One text read into English by the gate's translator (its `docs/api.md`, 「Translations」), waited on for at
  /// most [`GATE_CEILING`]: the reading, and whether it is whole.
  pub async fn english_reading(&self, text: &str) -> Result<(String, bool), String> {
    let gate = self.gate()?;
    let request = self
      .request(&gate, reqwest::Method::POST, "/translations")
      .json(&json!({ "language": "en", "originals": [text] }))
      .timeout(GATE_CEILING);
    let read = self.call(&gate, request, "POST /translations").await?;
    let reading = &read["readings"][0];
    let english = reading["text"].as_str().ok_or_else(|| "the gate answered no reading".to_string())?;
    Ok((english.to_owned(), reading["whole"].as_bool().unwrap_or(false)))
  }

  /// The job service at the address its own settings file listens on, the loopback where it listens on every
  /// address, with the token of the file it names.
  pub fn job(&self) -> Result<Peer, String> {
    let path = self.settings.env_file(&self.settings.job.settings);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: JobFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let listen = file.server.listen.trim();
    let address = match listen.rsplit_once(':') {
      Some(("0.0.0.0" | "[::]", port)) => format!("http://127.0.0.1:{port}"),
      _ => format!("http://{listen}"),
    };
    let token = match file.server.token_file.as_deref().map(str::trim).filter(|name| !name.is_empty()) {
      Some(name) => Some(token_file(&self.settings.env_file(name))?),
      None => None,
    };
    Ok(Peer {
      name: "the job service",
      address,
      token,
      rides: KeyRides::Bearer,
    })
  }

  /// A unit read off its own settings file under `env/`, whose `[server]` table names where it listens and
  /// its token; a unit listening on every address is reached on this machine's loopback.
  fn served(&self, name: &'static str, settings: &str) -> Result<Peer, String> {
    let path = self.settings.env_file(settings);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: ServerFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let listen = file.server.listen.trim();
    let address = match listen.rsplit_once(':') {
      Some(("0.0.0.0" | "[::]", port)) => format!("http://127.0.0.1:{port}"),
      _ => format!("http://{listen}"),
    };
    Ok(Peer {
      name,
      address,
      token: Some(file.server.token),
      rides: KeyRides::Bearer,
    })
  }

  fn slots(&self) -> Result<&Slots, String> {
    if let Some(slots) = self.slots.get() {
      return Ok(slots);
    }
    let web = self.accounts()?;
    let key = crate::declared::own_key(&self.settings)?;
    let account = Account::new(&web.address, &web.token.unwrap_or_default(), &key);
    Ok(self.slots.get_or_init(|| Slots::new(account).reusing(self.settings.paces.slots)))
  }

  /// The first by name of the services filling `slot`, none where nothing does; an error is a list that was
  /// never read.
  async fn filler(&self, slot: &'static str) -> Result<Option<Peer>, String> {
    let filled = self
      .slots()?
      .first(slot)
      .await
      .map_err(|why| format!("who fills {slot} could not be read: {why}"))?;
    Ok(filled.map(|one| Peer {
      name: slot,
      address: one.address,
      token: None,
      rides: KeyRides::Alone,
    }))
  }

  /// Whether nothing fills `slot`, so its feature is not there. A list that could not be read says nothing of
  /// the kind: the call made on it fails as any call does.
  pub async fn lacks(&self, slot: &'static str) -> bool {
    matches!(self.filler(slot).await, Ok(None))
  }

  async fn filled(&self, slot: &'static str) -> Result<Peer, String> {
    self.filler(slot).await?.ok_or_else(|| format!("nothing fills {slot}"))
  }

  /// The account service, whose relation store decides who reaches what this unit keeps, at the address and
  /// with the token its own settings file names.
  pub fn accounts(&self) -> Result<Peer, String> {
    Ok(Peer {
      rides: KeyRides::Beside,
      ..self.served("the account service", &self.settings.accounts.settings)?
    })
  }

  /// Whether each relation holds, in the order asked, as the account service's relation store answers.
  pub async fn relation_checks(&self, asked: &[Value]) -> Result<Vec<bool>, String> {
    let accounts = self.accounts()?;
    let body = json!({ "checks": asked });
    let request = self.request(&accounts, reqwest::Method::POST, "/relations/checks").json(&body);
    let answer = self.call(&accounts, request, "POST /relations/checks").await?;
    let allowed: Vec<bool> = answer["allowed"]
      .as_array()
      .map(|all| all.iter().map(|one| one.as_bool().unwrap_or(false)).collect())
      .unwrap_or_default();
    if allowed.len() != asked.len() {
      return Err(format!(
        "the account service answered {} of {} relation checks: {answer}",
        allowed.len(),
        asked.len()
      ));
    }
    Ok(allowed)
  }

  /// Whether the unit behind `key` holds `relation` on `object`, and for `person` also acts for them and they
  /// hold it, as the account service answers it.
  pub async fn caller_holds(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    person: Option<&str>,
  ) -> Result<bool, String> {
    let accounts = self.accounts()?;
    let mut body = json!({ "key": key, "relation": relation, "object": object });
    if let Some(person) = person {
      body["for"] = json!(person);
    }
    let request = self.request(&accounts, reqwest::Method::POST, "/callers/check").json(&body);
    let answer = self.call(&accounts, request, "POST /callers/check").await?;
    answer["holds"]
      .as_bool()
      .ok_or_else(|| format!("the account service's answer to a caller check holds no word: {answer}"))
  }

  /// A relation written to the account service's relation store; one that stands already changes nothing.
  pub async fn write_relation(&self, relation: &Value) -> Result<(), Unwritten> {
    let accounts = self.accounts().map_err(Unwritten::Untaken)?;
    let request = self.request(&accounts, reqwest::Method::PUT, "/relations").json(relation);
    let (status, said) =
      self.answered(&accounts, request, "PUT /relations").await.map_err(Unwritten::Untaken)?;
    if status.is_success() {
      return Ok(());
    }
    let why = format!("{} PUT /relations: answered {status}: {said}", accounts.name);
    let gone = status == reqwest::StatusCode::NOT_FOUND
      && matches!(said["code"].as_str(), Some("no-such-user" | "no-such-unit"));
    Err(if gone { Unwritten::NoSubject(why) } else { Unwritten::Untaken(why) })
  }

  /// One call answered whatever its status, its body read where it is JSON.
  async fn answered(
    &self,
    peer: &Peer,
    request: reqwest::RequestBuilder,
    what: &str,
  ) -> Result<(reqwest::StatusCode, Value), String> {
    let answer = self.sent(peer, request).await.map_err(|e| format!("{} {what}: {e}", peer.name))?;
    let status = answer.status();
    Ok((status, answer.json().await.unwrap_or_default()))
  }

  /// The unit the account stands in; none only where the account service says it names no user.
  pub async fn home_unit(&self, account: i64) -> Result<Option<i64>, String> {
    let accounts = self.accounts()?;
    let path = format!("/users/{account}/unit");
    let what = format!("GET {path}");
    let request = self.request(&accounts, reqwest::Method::GET, &path);
    let (status, said) = self.answered(&accounts, request, &what).await?;
    match (status.as_u16(), crate::removal::id(&said["unit"]["id"])) {
      (200, Some(unit)) => Ok(Some(unit)),
      (404, _) if said["code"] == "no-such-user" => Ok(None),
      _ => Err(format!("{} {what}: answered {status}: {said}", accounts.name)),
    }
  }

  /// One organisation unit as the account service answers it.
  pub async fn unit(&self, unit: i64) -> Result<Value, String> {
    let accounts = self.accounts()?;
    let path = format!("/units/{unit}");
    let what = format!("GET {path}");
    self.call(&accounts, self.request(&accounts, reqwest::Method::GET, &path), &what).await
  }

  /// Who holds `viewer` on the object, as the account service writes each holder.
  pub async fn viewers(&self, object: &Object) -> Result<Vec<String>, String> {
    let accounts = self.accounts()?;
    let body = json!({ "relation": VIEWER, "object": object.name() });
    let request = self.request(&accounts, reqwest::Method::POST, "/relations/subjects").json(&body);
    let answer = self.call(&accounts, request, "POST /relations/subjects").await?;
    let subjects = answer["subjects"]
      .as_array()
      .ok_or_else(|| format!("the account service named no holders: {answer}"))?;
    Ok(subjects.iter().filter_map(|one| one.as_str().map(str::to_owned)).collect())
  }

  /// Whether the room shows someone beside `account`: it is another's private one, another account is in it, or its
  /// chat holds more people. A room the receiver does not hold reaches nobody, and neither does a private room whose
  /// account is not known. An empty list of accounts shows nobody, since a removal takes the account out first.
  pub async fn room_reaches_another(&self, room: i64, account: i64) -> Result<bool, String> {
    let receiver = self.receiver()?;
    let path = format!("/rooms/{room}");
    let what = format!("GET {path}");
    let request = self.request(&receiver, reqwest::Method::GET, &path);
    let (status, standing) = self.answered(&receiver, request, &what).await?;
    if status == reqwest::StatusCode::NOT_FOUND {
      return Ok(false);
    }
    if !status.is_success() {
      return Err(format!("{} {what}: answered {status}: {standing}", receiver.name));
    }
    if let Some(private_of) = crate::removal::id(&standing["privateOf"]) {
      return Ok(private_of != account);
    }
    if standing["sealed"] == true {
      return Ok(false);
    }
    let accounts = format!("{path}/accounts");
    let what = format!("GET {accounts}");
    let request = self.request(&receiver, reqwest::Method::GET, &accounts);
    let answer = self.call(&receiver, request, &what).await?;
    let held = answer["accounts"]
      .as_array()
      .ok_or_else(|| format!("{} {what}: named no accounts: {answer}", receiver.name))?;
    if held.iter().any(|member| crate::removal::id(&member["account"]) != Some(account)) {
      return Ok(true);
    }
    self.chats_with_others(&receiver, &path).await
  }

  /// Whether the room's chat service lists more people than one person and the one answering them. A room no chat
  /// service lists, answered 409, shows nobody.
  async fn chats_with_others(&self, receiver: &Peer, room: &str) -> Result<bool, String> {
    let path = format!("{room}/members");
    let what = format!("GET {path}");
    let request = self.request(receiver, reqwest::Method::GET, &path);
    let (status, said) = self.answered(receiver, request, &what).await?;
    match (status, said["members"].as_array()) {
      (reqwest::StatusCode::CONFLICT, _) => Ok(false),
      (status, Some(people)) if status.is_success() => Ok(people.len() > 2),
      _ => Err(format!("{} {what}: answered {status}: {said}", receiver.name)),
    }
  }

  /// A relation taken out of the account service's relation store; one that does not stand changes nothing.
  pub async fn remove_relation(&self, relation: &Value) -> Result<(), String> {
    let accounts = self.accounts()?;
    let request = self.request(&accounts, reqwest::Method::DELETE, "/relations").json(relation);
    self.call(&accounts, request, "DELETE /relations").await.map(|_| ())
  }

  /// A call on the documents acting for `owner`, named in its header.
  fn archive(
    &self,
    documents: &Peer,
    owner: Owner,
    method: reqwest::Method,
    path: &str,
  ) -> reqwest::RequestBuilder {
    let (name, value) = owner.header();
    self.request(documents, method, path).header(name, value)
  }

  /// A request with no clock of this unit's, waited on until its unit answers or its connection breaks.
  /// The road is the base's: the unit's socket where one answers beside the port of its address on
  /// this machine, the address itself everywhere else; a client is cheap, so each call takes its own.
  fn request(&self, peer: &Peer, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
    let road = bmo_app_transport::apply(reqwest::Client::builder(), &peer.address)
      .build()
      .expect("a client with no TLS always builds");
    road.request(method, format!("{}{path}", peer.address.trim_end_matches('/')))
  }

  /// A request sent under this unit's own key alone to a slot's filler. To a unit of the core it goes under the
  /// key first and, where that is refused (401 or 403), once more with the token the unit's own files hold and
  /// no key; a unit with no token is then asked with no credential.
  async fn sent(&self, peer: &Peer, request: reqwest::RequestBuilder) -> Result<reqwest::Response, String> {
    if peer.rides == KeyRides::Alone {
      let key = crate::declared::own_key(&self.settings)?;
      return request.bearer_auth(key).send().await.map_err(|e| e.to_string());
    }
    if let Ok(key) = crate::declared::own_key(&self.settings)
      && let Some(again) = request.try_clone()
    {
      let keyed = match peer.rides {
        KeyRides::Bearer | KeyRides::Alone => again.bearer_auth(&key),
        KeyRides::Beside => under_token(peer, again).header(CALLER_KEY, &key),
      };
      let answer = keyed.send().await.map_err(|e| e.to_string())?;
      if !matches!(answer.status().as_u16(), 401 | 403) {
        return Ok(answer);
      }
      if self.refused.lock().is_ok_and(|mut said| said.insert(peer.name)) {
        eprintln!(
          "bmo-research: {} refused a call under this unit's key; asked under its token",
          peer.name
        );
      }
    }
    under_token(peer, request).send().await.map_err(|e| e.to_string())
  }

  /// One call answered with a success, its body read as JSON; any other answer is the failure's sentence.
  async fn call(&self, peer: &Peer, request: reqwest::RequestBuilder, what: &str) -> Result<Value, String> {
    self.held_call(peer, request, what, false).await.map_err(String::from)
  }

  /// One call answered with a success, its body read as JSON; any other answer is the failure, lost where
  /// the call or its answer did not come through, the unit answered 5xx, or — for a call that `names_held`,
  /// naming something the unit holds — 404.
  async fn held_call(
    &self,
    peer: &Peer,
    request: reqwest::RequestBuilder,
    what: &str,
    names_held: bool,
  ) -> Result<Value, Fault> {
    let answer = self
      .sent(peer, request)
      .await
      .map_err(|e| Fault::lost(format!("{} {what}: {e}", peer.name)))?;
    held_answer(peer, answer, what, names_held).await
  }

  /// One call into agency answered as `held_call` answers it, asked again while agency is away
  /// (`docs/runner.md`, 「Agency away」).
  async fn agency_call(
    &self,
    what: &str,
    names_held: bool,
    request: impl Fn(&Self, &Peer) -> reqwest::RequestBuilder,
  ) -> Result<Value, Fault> {
    let (agency, answered) = self.agency_answer(what, request).await?;
    judged(&agency, answered, what, names_held)
  }

  /// One call into agency, asked again for as long as agency is away — the call or its answer did not come
  /// through, or agency answered that it drains for its stop — each wait twice the one before from
  /// `away_first_ms` up to `away_most_ms`, until agency answers or this unit's stop is asked. The same call
  /// goes again each time, so a slot is asked under its key and a turn sent under its key, which agency
  /// answers with what already stands under them.
  async fn agency_answer(
    &self,
    what: &str,
    request: impl Fn(&Self, &Peer) -> reqwest::RequestBuilder,
  ) -> Result<(Peer, Answered), Fault> {
    let settings = &self.settings.agency;
    let mut wait = Duration::from_millis(settings.away_first_ms);
    let most = Duration::from_millis(settings.away_most_ms.max(settings.away_first_ms));
    let mut was_away = false;
    loop {
      let agency = self.agency().map_err(Fault::kept)?;
      let why = match self.sent(&agency, request(self, &agency)).await {
        Ok(answer) => {
          let status = answer.status().as_u16();
          match answer.text().await {
            Ok(body) if status != 503 || code_of(&body).as_deref() != Some(STOPPING) => {
              if was_away {
                eprintln!("bmo-research: agency answers again; {what} went through");
              }
              return Ok((agency, Answered { status, body }));
            }
            Ok(body) => format!("agency {what} answered 503: {body}"),
            Err(e) => format!("agency {what}: the answer did not come: {e}"),
          }
        }
        Err(e) => format!("agency {what}: {e}"),
      };
      if !was_away {
        eprintln!("bmo-research: agency is away, {what} is asked again until it answers: {why}");
        was_away = true;
      }
      let mut stopping = self.stopping.clone();
      if *stopping.borrow() {
        return Err(Fault::away(why));
      }
      tokio::select! {
        () = tokio::time::sleep(wait) => {}
        _ = stopping.wait_for(|asked| *asked) => return Err(Fault::away(why)),
      }
      wait = (wait * 2).min(most);
    }
  }

  /// A demand asked of the card master, answered as it stands: granted, or waiting.
  pub async fn ask_demand(&self, body: &Value) -> Result<Demand, String> {
    let cards = self.filled(CARDS).await?;
    let answer = self
      .call(
        &cards,
        self.request(&cards, reqwest::Method::POST, "/demands").json(body),
        "POST /demands",
      )
      .await?;
    serde_json::from_value(answer).map_err(|e| format!("the card master's demand did not read: {e}"))
  }

  /// A demand read, its answer held open at the master up to `wait_ms` for a change and waited on until it
  /// comes; none where the master no longer holds it.
  pub async fn read_demand(&self, id: i64, wait_ms: u64) -> Result<Option<Demand>, String> {
    let cards = self.filled(CARDS).await?;
    let path = format!("/demands/{id}");
    let request = self.request(&cards, reqwest::Method::GET, &path).query(&[("waitMs", wait_ms)]);
    let answer = self
      .sent(&cards, request)
      .await
      .map_err(|e| format!("the card master GET {path}: {e}"))?;
    let status = answer.status().as_u16();
    let body = answer.text().await.unwrap_or_default();
    match status {
      404 => Ok(None),
      200..300 => serde_json::from_str(&body)
        .map(Some)
        .map_err(|e| format!("the card master GET {path}: the answer did not read: {e}")),
      _ => Err(format!("the card master GET {path} answered {status}: {body}")),
    }
  }

  /// A demand given back; one the master no longer holds is given back already.
  pub async fn give_back_demand(&self, id: i64) -> Result<(), String> {
    let cards = self.filled(CARDS).await?;
    let path = format!("/demands/{id}");
    let answer = self
      .sent(&cards, self.request(&cards, reqwest::Method::DELETE, &path))
      .await
      .map_err(|e| format!("the card master DELETE {path}: {e}"))?;
    match answer.status().as_u16() {
      200..300 | 404 => Ok(()),
      status => Err(format!(
        "the card master DELETE {path} answered {status}: {}",
        answer.text().await.unwrap_or_default()
      )),
    }
  }

  /// One text translated by agency's translator, with the note that gives it its context and the terms it keeps
  /// exactly as written: sent once fewer than `translation.parts_out_total` others are out, and waited on until
  /// agency answers, however long the card the translations share takes to be granted.
  pub async fn translate(
    &self,
    language: &str,
    text: &str,
    (note, terms): (&str, &[String]),
  ) -> Result<String, Untranslated> {
    let _out = self
      .translating
      .acquire()
      .await
      .map_err(|e| Untranslated::Failed(format!("the translator's turns are closed: {e}")))?;
    let agency = self.agency().map_err(Untranslated::Failed)?;
    let terms: Vec<Value> = terms.iter().map(|term| json!({ "source": term })).collect();
    let body = json!({
      "purpose": "document", "language": language, "text": text, "note": note, "terms": terms,
    });
    let request = self.request(&agency, reqwest::Method::POST, "/translation-runs").json(&body);
    let answer = self
      .sent(&agency, request)
      .await
      .map_err(|e| Untranslated::Failed(format!("agency POST /translation-runs: {e}")))?;
    let status = answer.status().as_u16();
    let said = answer.text().await.unwrap_or_default();
    if status == 413 {
      return Err(Untranslated::TooLarge);
    }
    if !(200..300).contains(&status) {
      return Err(Untranslated::Failed(format!("agency POST /translation-runs answered {status}: {said}")));
    }
    let read: Value = serde_json::from_str(&said).map_err(|e| {
      Untranslated::Failed(format!("agency POST /translation-runs: the answer did not read: {e}"))
    })?;
    read["text"]
      .as_str()
      .map(str::to_string)
      .ok_or_else(|| Untranslated::Failed("agency's translation answered no text".into()))
  }

  /// One text asked to be spoken in the settings' voice, else the first voice it serves now, as
  /// a line of `language`: the synthesis's id, answered at once while it waits for its card, and the voice
  /// spoken in where that is not the one the settings name. A named voice that is retired or not
  /// known is replaced by the first it serves, asked once more under the same `key`. `asked_by`, where a
  /// supervisor's turn asked the run, is sent as `askedBy`.
  pub async fn ask_synthesis(
    &self,
    text: &str,
    language: &str,
    key: &str,
    asked_by: Option<&str>,
  ) -> Result<(i64, Option<String>), String> {
    let voice = self.filled(SPEECH).await?;
    let named = self.settings.voice.name.trim();
    let first = if named.is_empty() { self.served_voice(&voice).await? } else { named.to_owned() };
    let mut body = json!({ "voiceName": first, "text": text, "language": language, "key": key });
    if let Some(supervisor) = asked_by {
      body["askedBy"] = json!(supervisor);
    }
    let mut instead = None;
    let made = match self.post_synthesis(&voice, &body).await? {
      Ok(made) => made,
      Err((status, code, said)) => {
        let replaceable = (status == 422 && code.as_deref() == Some(RETIRED_VOICE))
          || (status == 404 && code.as_deref() == Some(NOT_FOUND));
        if named.is_empty() || !replaceable {
          return Err(said);
        }
        let served = self.served_voice(&voice).await?;
        body["voiceName"] = json!(served);
        instead = Some(format!("{named} -> {served}"));
        self.post_synthesis(&voice, &body).await?.map_err(|(_, _, said)| said)?
      }
    };
    let id = made["id"]
      .as_i64()
      .ok_or_else(|| "the speaking service answered the synthesis with no id".to_string())?;
    Ok((id, instead))
  }

  /// The first voice listed that it serves now, its pages read through.
  async fn served_voice(&self, voice: &Peer) -> Result<String, String> {
    let mut after: Option<String> = None;
    loop {
      let path = match &after {
        Some(name) => {
          format!(
            "/voices?after={}",
            url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>()
          )
        }
        None => "/voices".to_owned(),
      };
      let listed = self
        .call(voice, self.request(voice, reqwest::Method::GET, &path), "GET /voices")
        .await?;
      let items = listed["items"].as_array().cloned().unwrap_or_default();
      if let Some(name) = items
        .iter()
        .find(|item| item["served"].as_bool() == Some(true))
        .and_then(|item| item["name"].as_str())
      {
        return Ok(name.to_owned());
      }
      let last = items.last().and_then(|item| item["name"].as_str()).map(str::to_owned);
      match (listed["more"].as_bool() == Some(true), last) {
        (true, Some(last)) => after = Some(last),
        _ => return Err("the speaking service lists no voice it serves".to_string()),
      }
    }
  }

  /// One `POST /syntheses` asked: the answer read, or the refusal's status, code and words for the caller to
  /// judge; a call that did not come through is the error.
  async fn post_synthesis(
    &self,
    voice: &Peer,
    body: &Value,
  ) -> Result<Result<Value, (u16, Option<String>, String)>, String> {
    let request = self.request(voice, reqwest::Method::POST, "/syntheses").json(body);
    let answer = self
      .sent(voice, request)
      .await
      .map_err(|e| format!("{} POST /syntheses: {e}", voice.name))?;
    let status = answer.status().as_u16();
    let said = answer
      .text()
      .await
      .map_err(|e| format!("{} POST /syntheses: the answer did not come: {e}", voice.name))?;
    if !(200..300).contains(&status) {
      let why = format!("{} POST /syntheses answered {status}: {said}", voice.name);
      return if status >= 500 { Err(why) } else { Ok(Err((status, code_of(&said), why))) };
    }
    serde_json::from_str(&said)
      .map(Ok)
      .map_err(|e| format!("{} POST /syntheses: the answer did not read: {e}", voice.name))
  }

  /// One reading of a synthesis: how it stands, or the failure, lost where the speaking service was not reached
  /// or answered 5xx.
  pub async fn read_synthesis(&self, id: i64) -> Result<Synthesis, Fault> {
    let Some(voice) = self.filler(SPEECH).await.map_err(Fault::lost)? else {
      return Ok(Synthesis::Absent);
    };
    let path = format!("/syntheses/{id}");
    let lost = Fault::lost;
    let answer = self
      .sent(&voice, self.request(&voice, reqwest::Method::GET, &path))
      .await
      .map_err(|e| lost(format!("{} GET {path}: {e}", voice.name)))?;
    let status = answer.status().as_u16();
    if status == 404 {
      return Ok(Synthesis::Gone);
    }
    let body = answer
      .text()
      .await
      .map_err(|e| lost(format!("{} GET {path}: the answer did not come: {e}", voice.name)))?;
    if !(200..300).contains(&status) {
      let why = format!("{} GET {path} answered {status}: {body}", voice.name);
      return Err(if status >= 500 { Fault::lost(why) } else { Fault::kept(why) });
    }
    let read: Value = serde_json::from_str(&body)
      .map_err(|e| Fault::kept(format!("{} GET {path}: the answer did not read: {e}", voice.name)))?;
    Ok(match read["state"].as_str() {
      Some("done") => Synthesis::Done,
      Some("failed") => Synthesis::Failed,
      _ => Synthesis::Going(
        read["waitingOn"].as_str().map(str::trim).filter(|on| !on.is_empty()).map(str::to_owned),
      ),
    })
  }

  /// A synthesis followed until it is spoken, has failed or is gone, however long that takes: read every
  /// second, a reading that did not come through read again a second later. `waiting` is handed what it waits
  /// on each time the speaking service's sentence for it changes. Answers how it ended; a refusal other than a lost
  /// one is the failure.
  pub async fn follow_synthesis(
    &self,
    id: i64,
    mut waiting: impl FnMut(&str),
  ) -> Result<Synthesis, String> {
    let mut told: Option<String> = None;
    loop {
      match self.read_synthesis(id).await {
        Ok(Synthesis::Going(on)) => {
          if let Some(on) = on
            && told.as_deref() != Some(on.as_str())
          {
            waiting(&on);
            told = Some(on);
          }
        }
        Ok(ended) => return Ok(ended),
        Err(fault) if fault.lost => {}
        Err(fault) => return Err(fault.why),
      }
      tokio::time::sleep(self.settings.paces.synthesis).await;
    }
  }

  /// A spoken synthesis's sound and its media type.
  pub async fn synthesis_sound(&self, id: i64) -> Result<(Vec<u8>, String), String> {
    let voice = self.filled(SPEECH).await?;
    let sound = format!("/syntheses/{id}/sound");
    self
      .bytes(&voice, self.request(&voice, reqwest::Method::GET, &sound), &format!("GET {sound}"))
      .await
  }

  // One call answered with a success, its body read as bytes with its media type.
  async fn bytes(
    &self,
    peer: &Peer,
    request: reqwest::RequestBuilder,
    what: &str,
  ) -> Result<(Vec<u8>, String), String> {
    let answer = self.sent(peer, request).await.map_err(|e| format!("{} {what}: {e}", peer.name))?;
    let status = answer.status().as_u16();
    let media = answer
      .headers()
      .get(reqwest::header::CONTENT_TYPE)
      .and_then(|value| value.to_str().ok())
      .unwrap_or("application/octet-stream")
      .to_owned();
    let body = answer.bytes().await.map_err(|e| format!("{} {what}: {e}", peer.name))?;
    if !(200..300).contains(&status) {
      return Err(format!("{} {what} answered {status}: {}", peer.name, String::from_utf8_lossy(&body)));
    }
    Ok((body.to_vec(), media))
  }

  /// A file attached to a document under its name, with the role a reader is shown it under where one is
  /// named.
  pub async fn attach(
    &self,
    owner: Owner,
    document_id: i64,
    name: &str,
    media_type: &str,
    role: Option<&str>,
    content: &[u8],
  ) -> Result<(), String> {
    use base64::Engine;
    let mut body = json!({
      "name": name,
      "mediaType": media_type,
      "content": base64::engine::general_purpose::STANDARD.encode(content),
    });
    if let Some(role) = role {
      body["role"] = json!(role);
    }
    self
      .document_send(owner, reqwest::Method::POST, &format!("/documents/{document_id}/attachments"), &body)
      .await
      .map(|_| ())
  }

  /// A page document's HTML as the archive keeps it.
  pub async fn kept_page(&self, owner: Owner, document_id: i64) -> Result<String, String> {
    let documents = self.filled(DOCUMENTS).await?;
    let path = format!("/documents/{document_id}/content");
    let request = self
      .archive(&documents, owner, reqwest::Method::GET, &path)
      .query(&[("download", "true")]);
    let (bytes, _) = self.bytes(&documents, request, &format!("GET {path}")).await?;
    String::from_utf8(bytes).map_err(|e| format!("the filed page did not read as text: {e}"))
  }

  /// A document's labels as the archive keeps them.
  pub async fn kept_labels(&self, owner: Owner, document_id: i64) -> Result<Value, String> {
    let documents = self.filled(DOCUMENTS).await?;
    let path = format!("/documents/{document_id}");
    let answer = self
      .call(
        &documents,
        self.archive(&documents, owner, reqwest::Method::GET, &path),
        &format!("GET {path}"),
      )
      .await?;
    Ok(answer["labels"].clone())
  }

  /// Whether the archive no longer holds a document: true where `GET /documents/{id}` answers 404, false where
  /// it answers it; any other answer is the failure's sentence.
  pub async fn document_gone(&self, owner: Owner, document_id: i64) -> Result<bool, String> {
    let documents = self.filled(DOCUMENTS).await?;
    let path = format!("/documents/{document_id}");
    let answer = self
      .sent(&documents, self.archive(&documents, owner, reqwest::Method::GET, &path))
      .await
      .map_err(|e| format!("{} GET {path}: {e}", documents.name))?;
    match answer.status().as_u16() {
      404 => Ok(true),
      200..300 => Ok(false),
      status => Err(format!(
        "{} GET {path} answered {status}: {}",
        documents.name,
        answer.text().await.unwrap_or_default()
      )),
    }
  }

  /// A document's files, in the order the archive keeps them.
  pub async fn attachments(&self, owner: Owner, document_id: i64) -> Result<Vec<Attachment>, String> {
    let documents = self.filled(DOCUMENTS).await?;
    let path = format!("/documents/{document_id}/attachments");
    let answer = self
      .call(
        &documents,
        self.archive(&documents, owner, reqwest::Method::GET, &path).query(&[("limit", "1000")]),
        &format!("GET {path}"),
      )
      .await?;
    let listed: Listed<Attachment> = serde_json::from_value(answer)
      .map_err(|e| format!("the document's attachments did not read: {e}"))?;
    Ok(listed.items)
  }

  /// One file a document keeps, by its number: its bytes and the type the archive serves it as.
  pub async fn attachment_bytes(
    &self,
    owner: Owner,
    document_id: i64,
    attachment: i64,
  ) -> Result<(Vec<u8>, String), String> {
    let documents = self.filled(DOCUMENTS).await?;
    let path = format!("/documents/{document_id}/attachments/{attachment}");
    self
      .bytes(
        &documents,
        self.archive(&documents, owner, reqwest::Method::GET, &path),
        &format!("GET {path}"),
      )
      .await
  }

  /// Whether a document keeps a file under a name.
  pub async fn attached(&self, owner: Owner, document_id: i64, name: &str) -> Result<bool, String> {
    Ok(self.attachments(owner, document_id).await?.iter().any(|kept| kept.name == name))
  }

  async fn documents(&self, owner: Owner, query: &[(&str, &str)]) -> Result<Vec<Document>, String> {
    let documents = self.filled(DOCUMENTS).await?;
    let answer = self
      .call(
        &documents,
        self.archive(&documents, owner, reqwest::Method::GET, "/documents").query(query),
        "GET /documents",
      )
      .await?;
    let listed: Listed<Document> =
      serde_json::from_value(answer).map_err(|e| format!("the filed documents did not read: {e}"))?;
    Ok(listed.items)
  }

  /// Whether the archive holds a document saying the name, among those `owner` reaches.
  pub async fn archive_holds(&self, owner: Owner, name: &str) -> Result<bool, String> {
    if self.lacks(DOCUMENTS).await {
      return Ok(false);
    }
    let phrase: String = name.chars().take(200).collect();
    Ok(!self.documents(owner, &[("q", phrase.as_str()), ("limit", "1")]).await?.is_empty())
  }

  /// The document's live share link, made where none stands.
  pub async fn share(&self, owner: Owner, document_id: i64) -> Result<String, String> {
    let documents = self.filled(DOCUMENTS).await?;
    let id = document_id.to_string();
    let standing = self
      .call(
        &documents,
        self
          .archive(&documents, owner, reqwest::Method::GET, "/shares")
          .query(&[("documentId", id.as_str())]),
        "GET /shares",
      )
      .await?;
    let listed: Listed<Share> =
      serde_json::from_value(standing).map_err(|e| format!("the document's shares did not read: {e}"))?;
    if let Some(share) = listed.items.into_iter().next() {
      return Ok(share.url);
    }
    let made = self
      .call(
        &documents,
        self
          .archive(&documents, owner, reqwest::Method::POST, "/shares")
          .json(&json!({ "documentId": document_id })),
        "POST /shares",
      )
      .await?;
    let share: Share =
      serde_json::from_value(made).map_err(|e| format!("the document's share did not read: {e}"))?;
    Ok(share.url)
  }

  /// An account's own private room, as the receiver answers it.
  pub async fn private_room(&self, account: i64) -> Result<i64, String> {
    let receiver = self.receiver()?;
    let path = format!("/accounts/{account}/private-room");
    let what = format!("GET {path}");
    let answer = self
      .call(&receiver, self.request(&receiver, reqwest::Method::GET, &path), &what)
      .await?;
    answer["room"]
      .as_i64()
      .ok_or_else(|| format!("the receiver named no private room of account {account}"))
  }

  /// A notice queued for a room's answerer under its kind: the instruction's id.
  pub async fn instruct(
    &self,
    room: i64,
    kind: &str,
    notice: &str,
    summary: &str,
  ) -> Result<Option<i64>, String> {
    let receiver = self.receiver()?;
    let body = json!({
      "room": room,
      "sort": "notice",
      "kind": kind,
      "said": { "order": notice },
      "summary": summary,
    });
    let answer = self
      .call(
        &receiver,
        self.request(&receiver, reqwest::Method::POST, "/instructions").json(&body),
        "POST /instructions",
      )
      .await?;
    Ok(answer["id"].as_i64())
  }

  // Agency's role sessions, as the runner asks them (`docs/runner.md`): each call waited on until agency
  // answers, however long a card it waits on takes, a turn's send among them. Its slot line is asked of no
  // research work but a notice to a repository's worker, which holds a slot as the lock of one checkout
  // (`docs/api.md`, 「The notices」).

  /// A slot asked of a role: the request as agency answers it. A notice's lock on a checkout, nothing else.
  pub async fn ask_slot(&self, ask: &Value) -> Result<Value, Fault> {
    self
      .agency_call("POST /slot-requests", false, |peers, agency| {
        peers.request(agency, reqwest::Method::POST, "/slot-requests").json(ask)
      })
      .await
  }

  /// One role as agency answers it, its agents' roads among its fields: the configuration every run of it goes
  /// out on, read in place of a slot (`docs/runner.md`, 「One run, step by step」). Read for the supervisor that
  /// asked the run, where one did, it answers only the seats that supervisor may take, each with the supervisor's
  /// roads it goes out on before its own; a supervisor agency does not hold is logged and the role read as for a
  /// run no supervisor asked, whose answer names no `askedBy`.
  pub async fn role(&self, name: &str, asked_by: Option<&str>) -> Result<Value, Fault> {
    let path = format!("/roles/{}", segment(name));
    let what = format!("GET {path}");
    if let Some(supervisor) = asked_by {
      let (agency, answered) = self
        .agency_answer(&what, |peers, agency| {
          peers.request(agency, reqwest::Method::GET, &path).query(&[("askedBy", supervisor)])
        })
        .await?;
      if answered.status != 422 || code_of(&answered.body).as_deref() != Some(UNKNOWN_SUPERVISOR) {
        return judged(&agency, answered, &what, false);
      }
      eprintln!(
        "bmo-research: agency holds no supervisor {supervisor}; the role {name} is read as no one's ask"
      );
    }
    self
      .agency_call(&what, false, |peers, agency| peers.request(agency, reqwest::Method::GET, &path))
      .await
  }

  /// One repository as agency answers it, the path of its checkout among its fields.
  pub async fn repository(&self, name: &str) -> Result<Value, Fault> {
    let path = format!("/repositories/{}", segment(name));
    self
      .agency_call(&format!("GET {path}"), false, |peers, agency| {
        peers.request(agency, reqwest::Method::GET, &path)
      })
      .await
  }

  /// A slot moved: asked for its place, or given back. A notice's lock on a checkout, nothing else.
  pub async fn move_slot(&self, token: &str, change: &Value) -> Result<Value, Fault> {
    let path = format!("/slot-requests/{}", segment(token));
    self
      .agency_call(&format!("PATCH {path}"), true, |peers, agency| {
        peers.request(agency, reqwest::Method::PATCH, &path).json(change)
      })
      .await
  }

  /// Everything an owner holds of agency given back (`docs/runner.md`, 「A restart」): each slot it asked,
  /// waiting or let in, and each session agency bound one of them to, ended. Answers the sessions agency
  /// ended.
  pub async fn release_owner(&self, owner: &str) -> Result<Vec<String>, Fault> {
    let answer = self
      .agency_call("DELETE /slot-requests", false, |peers, agency| {
        peers
          .request(agency, reqwest::Method::DELETE, "/slot-requests")
          .query(&[("owner", owner)])
      })
      .await?;
    Ok(
      answer["sessionsEnded"]
        .as_array()
        .map(|ended| ended.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default(),
    )
  }

  /// A role's session started: its id.
  pub async fn start_session(&self, start: &Value) -> Result<String, Fault> {
    let answer = self
      .agency_call("POST /sessions", false, |peers, agency| {
        peers.request(agency, reqwest::Method::POST, "/sessions").json(start)
      })
      .await?;
    answer["id"]
      .as_str()
      .filter(|id| !id.is_empty())
      .map(str::to_string)
      .ok_or_else(|| Fault::kept("agency answered the session with no id".to_string()))
  }

  /// One turn into a session, answered once it ends however long that takes: the turn's end as agency
  /// answers it, with every text block the turn wrote as `text`. A send answered busy waits for the end of
  /// the turn the session is in, then is sent again (`docs/runner.md`, 「A turn's send」); a send agency did
  /// not answer goes again under the same key, which attaches to the turn already standing under it. The turn
  /// goes under the `key` the body carries, else one of its own.
  pub async fn send_turn(&self, session: &str, body: &Value) -> Result<Value, Fault> {
    let path = format!("/sessions/{}/messages", segment(session));
    let what = format!("POST {path}");
    let mut body = body.clone();
    if !body["key"].is_string() {
      body["key"] = json!(turn_key()?);
    }
    let body = &body;
    loop {
      let (agency, answered) = self
        .agency_answer(&what, |peers, agency| {
          peers.request(agency, reqwest::Method::POST, &path).json(body)
        })
        .await?;
      if answered.status != 409 {
        let mut end = judged(&agency, answered, &what, true)?;
        if let Some(text) = self.output_of(session, &end["run"]).await {
          end["text"] = json!(text);
        }
        return Ok(end);
      }
      if code_of(&answered.body).as_deref() != Some(SESSION_BUSY) {
        return Err(Fault::kept(format!("{} {what} answered 409: {}", agency.name, answered.body)));
      }
      self.turn_over(session).await?;
    }
  }

  /// What the ended run `run` wrote, as the session's output reads it; none where the read fails or names
  /// another run, agency holding an output in its memory alone.
  async fn output_of(&self, session: &str, run: &Value) -> Option<String> {
    let path = format!("/sessions/{}/output", segment(session));
    let what = format!("GET {path}");
    let read = self
      .agency_call(&what, true, |peers, agency| peers.request(agency, reqwest::Method::GET, &path))
      .await;
    let why = match read {
      Ok(output) if output["run"] == *run && output["running"] == false => {
        return output["text"].as_str().map(str::to_owned);
      }
      Ok(_) => format!("agency {what} holds another run's output"),
      Err(fault) => fault.why,
    };
    eprintln!("bmo-research: the turn's answer alone is read: {why}");
    None
  }

  /// The turn a session is in waited on until the session's state names no run.
  async fn turn_over(&self, session: &str) -> Result<(), Fault> {
    let path = format!("/sessions/{}", segment(session));
    let what = format!("GET {path}");
    loop {
      tokio::time::sleep(self.settings.paces.busy).await;
      let state = self
        .agency_call(&what, true, |peers, agency| peers.request(agency, reqwest::Method::GET, &path))
        .await?;
      if state["run"].is_null() {
        return Ok(());
      }
    }
  }

  /// An item raised in the job service: its number.
  pub async fn file_item(&self, item: &Value) -> Result<i64, String> {
    let job = self.job()?;
    let request = self.request(&job, reqwest::Method::POST, "/items").json(item);
    let answer = self.call(&job, request, "POST /items").await?;
    answer["id"]
      .as_i64()
      .ok_or_else(|| "the job service answered the item with no id".to_string())
  }

  /// A session ended; `Busy` while a turn of it still runs.
  pub async fn end_session(&self, session: &str) -> Result<(), Ending> {
    let path = format!("/sessions/{}", segment(session));
    let what = format!("DELETE {path}");
    let (_, answered) = self
      .agency_answer(&what, |peers, agency| peers.request(agency, reqwest::Method::DELETE, &path))
      .await
      .map_err(|fault| if fault.away { Ending::Away(fault.why) } else { Ending::Failed(fault.why) })?;
    match answered.status {
      200..=299 | 404 => Ok(()),
      409 => Err(Ending::Busy),
      status => Err(Ending::Failed(format!("agency {what} answered {status}: {}", answered.body))),
    }
  }

  /// A session's turn interrupted, so that it answers with what it wrote by then. A session already ended, or
  /// in no turn, is no failure.
  pub async fn interrupt_session(&self, session: &str) -> Result<(), String> {
    let path = format!("/sessions/{}/interrupt", segment(session));
    let what = format!("POST {path}");
    let (_, answered) = self
      .agency_answer(&what, |peers, agency| peers.request(agency, reqwest::Method::POST, &path))
      .await
      .map_err(|fault| fault.why)?;
    match answered.status {
      200..=299 | 404 | 409 | 410 => Ok(()),
      status => Err(format!("agency {what} answered {status}: {}", answered.body)),
    }
  }

  /// Whether a launch may start now, and what holds it: agency's read of the machine it runs jobs on, which is
  /// the limit a deep dive waits on besides a card (`docs/design.md`, 「A node pulls」).
  pub async fn launch_room(&self) -> Result<LaunchRoom, String> {
    let agency = self.agency()?;
    let answer = self
      .call(&agency, self.request(&agency, reqwest::Method::GET, "/launch-room"), "GET /launch-room")
      .await?;
    Ok(LaunchRoom {
      held: answer["held"].as_bool().unwrap_or(false),
      reasons: answer["reasons"]
        .as_array()
        .map(|reasons| reasons.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default(),
    })
  }

  /// The roles agency's store holds, by name.
  pub async fn roles(&self) -> Result<Vec<String>, String> {
    let agency = self.agency()?;
    let answer = self
      .call(&agency, self.request(&agency, reqwest::Method::GET, "/roles"), "GET /roles")
      .await?;
    Ok(
      answer["roles"]
        .as_array()
        .map(|roles| roles.iter().filter_map(|r| r["name"].as_str().map(str::to_string)).collect())
        .unwrap_or_default(),
    )
  }

  /// The roles a research branch may go out as, by name: those with an agent switched on, since a branch is a
  /// run of its role.
  pub async fn branch_roles(&self) -> Result<Vec<String>, String> {
    let agency = self.agency()?;
    let answer = self
      .call(&agency, self.request(&agency, reqwest::Method::GET, "/roles"), "GET /roles")
      .await?;
    Ok(
      answer["roles"]
        .as_array()
        .map(|roles| {
          roles
            .iter()
            .filter(|role| {
              role["agents"]
                .as_array()
                .is_some_and(|agents| agents.iter().any(|agent| agent["enabled"].as_bool() == Some(true)))
            })
            .filter_map(|role| role["name"].as_str().map(str::to_string))
            .collect()
        })
        .unwrap_or_default(),
    )
  }

  /// A research run's end queued for its room's answerer, the body as the runner composed it.
  pub async fn instruct_end(&self, body: &Value) -> Result<(), String> {
    let receiver = self.receiver()?;
    let request = self.request(&receiver, reqwest::Method::POST, "/instructions").json(body);
    self.call(&receiver, request, "POST /instructions").await.map(|_| ())
  }

  /// One event written to a calendar, in the realm named, acting for `owner`: an account
  /// by `account`, a unit by `company` in the organization realm, a unit having no `mine` realm of its own; the
  /// same `id` written again is answered as the event stands (`docs/api.md`, 「Calls this unit makes」).
  pub async fn write_event(&self, realm: &str, owner: Owner, event: &Value) -> Result<Value, String> {
    let calendar = self.filled(AGENDA).await?;
    let acting = match (owner, realm) {
      (Owner::Account(account), _) => format!("account={account}"),
      (Owner::Unit(unit), "organization") => format!("company={unit}"),
      (Owner::Unit(unit), _) => {
        return Err(format!("unit {unit} has no {realm} calendar realm of its own"));
      }
    };
    let path = format!("/{}/events?{acting}", segment(realm));
    let request = self.request(&calendar, reqwest::Method::POST, &path).json(event);
    self.call(&calendar, request, &format!("POST {path}")).await
  }

  /// One call of the document routes with a JSON body, acting for `owner`: its answer.
  pub async fn document_send(
    &self,
    owner: Owner,
    method: reqwest::Method,
    path: &str,
    body: &Value,
  ) -> Result<Value, String> {
    let documents = self.filled(DOCUMENTS).await?;
    let what = format!("{method} {path}");
    self
      .call(&documents, self.archive(&documents, owner, method, path).json(body), &what)
      .await
  }
}

/// A call's answer read as `held_call` reads it: a success's body as JSON, any other answer the failure.
async fn held_answer(
  peer: &Peer,
  answer: reqwest::Response,
  what: &str,
  names_held: bool,
) -> Result<Value, Fault> {
  let status = answer.status().as_u16();
  let succeeded = (200..300).contains(&status);
  let body = match answer.text().await {
    Ok(body) => body,
    Err(e) if succeeded => {
      return Err(Fault::lost(format!("{} {what}: the answer did not come: {e}", peer.name)));
    }
    Err(_) => String::new(),
  };
  judged(peer, Answered { status, body }, what, names_held)
}

/// An answer read whole judged: a success's body as JSON; any other answer the failure, lost where the unit
/// answered 5xx or — for a call that `names_held` — 404.
fn judged(peer: &Peer, answered: Answered, what: &str, names_held: bool) -> Result<Value, Fault> {
  let Answered { status, body } = answered;
  if !(200..300).contains(&status) {
    let why = format!("{} {what} answered {status}: {body}", peer.name);
    let lost = status >= 500 || (names_held && status == 404);
    let closed = status == 409 && code_of(&body).as_deref() == Some(ROAD_CLOSED);
    return Err(match (lost, closed) {
      (true, _) => Fault::lost(why),
      (false, true) => Fault::closed(why),
      (false, false) => Fault::kept(why),
    });
  }
  if body.trim().is_empty() {
    return Ok(Value::Null);
  }
  serde_json::from_str(&body)
    .map_err(|e| Fault::kept(format!("{} {what}: the answer did not read: {e}", peer.name)))
}

/// The `code` an answer's body names, where it reads as JSON and names one.
fn code_of(body: &str) -> Option<String> {
  serde_json::from_str::<Value>(body)
    .ok()
    .and_then(|v| v["code"].as_str().map(str::to_owned))
}

/// Why a session was not ended: a turn of it still runs, the call failed, or agency never answered before
/// this unit's stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
  Busy,
  Failed(String),
  Away(String),
}

/// An identifier agency gave, written into a path as one segment: what a segment cannot hold encoded, and the
/// rest — a session id's `@` and `:` among it — as given, which is how agency's routes match it.
fn segment(identifier: &str) -> String {
  let mut address = url::Url::parse("http://agency/").expect("the base reads");
  address.path_segments_mut().expect("the base has a path").push(identifier);
  address.path().trim_start_matches('/').to_owned()
}
