//! The daemon's settings (`docs/settings.md`): where it listens, the loop's numbers, the road its runs go
//! out on where a category names none, how a document is cut for the translator, the models the engine
//! watch asks the arbiter's cards for, the roles the runner's runs hold and what they are held to where the
//! owner changed nothing, where the tool host answers, the voice a narration is spoken in, where a stuck
//! item's repair is filed, and the files its peers' addresses and tokens are read from.

use std::collections::BTreeMap;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
  pub listen: String,
  pub token_file: String,
  pub store: String,
  /// The folder the console bundle's build stands in, from the folder the daemon runs in.
  pub console_folder: String,
  pub tick_seconds: u64,
  pub retries: i64,
  pub retry_minutes: i64,
  pub restore_wait_minutes: i64,
  pub poll_seconds: u64,
  /// How long a stop waits for what is in flight before it hands back the rest (`docs/runner.md`, 「A stop」).
  pub stop_seconds: u64,
  pub user_agent: String,
  /// How many items one reading of a source asks for where the source is added naming no `limit`.
  pub source_limit: i64,
  pub road: Road,
  pub translation: Translation,
  pub engine: Engine,
  pub runner: Runner,
  pub research_settings: ResearchDefaults,
  pub tool_host: ToolHost,
  pub agency: Agency,
  pub receiver: Receiver,
  pub artifact: Artifact,
  pub voice: Voice,
  pub calendar: Calendar,
  pub accounts: Accounts,
  pub job: Job,
  pub gate: Gate,
  pub stack: Stack,
  /// The data root, read from the environment as the settings are loaded; never a key of the file, and empty
  /// until they are loaded.
  #[serde(skip)]
  pub data_root: PathBuf,
  #[serde(skip)]
  pub paces: Paces,
}

impl Default for Settings {
  fn default() -> Self {
    Settings {
      listen: "127.0.0.1:3238".into(),
      token_file: "research.token".into(),
      store: "research".into(),
      console_folder: "client/dist".into(),
      tick_seconds: 30,
      retries: 3,
      retry_minutes: 5,
      restore_wait_minutes: 20,
      poll_seconds: 30,
      stop_seconds: 20,
      user_agent: "bmo-research".into(),
      source_limit: 30,
      road: Road::default(),
      translation: Translation::default(),
      engine: Engine::default(),
      runner: Runner::default(),
      research_settings: ResearchDefaults::default(),
      tool_host: ToolHost::default(),
      agency: Agency::default(),
      receiver: Receiver::default(),
      artifact: Artifact::default(),
      voice: Voice::default(),
      calendar: Calendar::default(),
      accounts: Accounts::default(),
      job: Job::default(),
      gate: Gate::default(),
      stack: Stack::default(),
      data_root: PathBuf::new(),
      paces: Paces::default(),
    }
  }
}

/// How often the daemon looks again at what it waits on; no key of the file, a field so a test shortens it.
#[derive(Debug, Clone)]
pub struct Paces {
  /// A demand that answered still waiting, read again as the master's `Retry-After` says.
  pub demand: Duration,
  /// A branch for a road that can carry it, a notice for its slot, a stop for the runs still under way.
  pub look: Duration,
  /// An end answered busy, asked again.
  pub end: Duration,
  /// A session whose turn was answered busy, read for the end of the turn it is in.
  pub busy: Duration,
  /// A synthesis still going, read again.
  pub synthesis: Duration,
}

impl Default for Paces {
  fn default() -> Self {
    Paces {
      demand: Duration::from_secs(1),
      look: Duration::from_millis(500),
      end: Duration::from_secs(2),
      busy: Duration::from_secs(2),
      synthesis: Duration::from_secs(1),
    }
  }
}

/// The road a research run is asked on.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Road {
  pub provider: String,
  pub model: String,
}

impl Default for Road {
  fn default() -> Self {
    Road {
      provider: "registered".into(),
      model: "flash-next".into(),
    }
  }
}

/// How a filed document's body is cut for the translator, and how many translations are out with it at
/// once: of one page, and across the unit, the translator's slots.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Translation {
  pub part_chars: usize,
  pub parts_out: usize,
  pub parts_out_total: usize,
}

impl Default for Translation {
  fn default() -> Self {
    Translation {
      part_chars: 2500,
      parts_out: 2,
      parts_out_total: 4,
    }
  }
}

/// The registered models the runs stand on, the arbiter service each one's engine is, and the arbiter's
/// master that grants their cards; no master address asks no demand.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Engine {
  pub address: String,
  pub token: String,
  pub provider: String,
  pub models: Vec<Watched>,
  /// The key every demand of this unit's work is asked under; empty names none.
  pub pool: String,
  /// The most cards of each engine that pool uses at once.
  pub cards: u32,
  /// The rank every demand of this unit's work is asked at; none takes the master's default.
  pub rank: Option<u32>,
}

impl Default for Engine {
  fn default() -> Self {
    Engine {
      address: String::new(),
      token: String::new(),
      provider: "registered".into(),
      models: Vec::new(),
      pool: "research".into(),
      cards: 1,
      rank: None,
    }
  }
}

/// One watched model: its registration's name and the arbiter service its engine is.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Watched {
  pub registration: String,
  pub service: String,
}

impl Engine {
  /// The watched model a road goes out on, or none where the road is not watched or no master is named.
  pub fn model(&self, provider: &str, model: &str) -> Option<&Watched> {
    if self.address.trim().is_empty() || provider != self.provider {
      return None;
    }
    self.models.iter().find(|w| w.registration == model)
  }

  /// What a demand asked of the master carries of this unit's rank and pool.
  pub fn demand_terms(&self) -> serde_json::Map<String, serde_json::Value> {
    self.terms("rank", "pool")
  }

  /// What an ask of agency carries of this unit's rank and pool, for a demand agency asks for it.
  pub fn agency_terms(&self) -> serde_json::Map<String, serde_json::Value> {
    self.terms("cardRank", "cardPool")
  }

  fn terms(&self, rank: &str, pool: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut terms = serde_json::Map::new();
    if let Some(value) = self.rank {
      terms.insert(rank.to_owned(), value.into());
    }
    if !self.pool.trim().is_empty() {
      terms.insert(pool.to_owned(), serde_json::json!({ "key": self.pool, "cards": self.cards }));
    }
    terms
  }
}

/// The role the runner's runs hold, and what a run's session record keeps.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Runner {
  pub search_role: String,
  pub capabilities: Vec<String>,
  /// The folder the skills a run is composed of are read from; empty reads the `prompts/skills` folder the
  /// deployment places in the release the executable stands in (`docs/runner.md`, 「The line's instructions」).
  pub skills: String,
}

impl Runner {
  /// The role a run goes out as: its own sessions', its branches' and its page check's.
  pub fn role(&self) -> &str {
    &self.search_role
  }
}

impl Default for Runner {
  fn default() -> Self {
    Runner {
      search_role: "voyager".into(),
      capabilities: ["room.chat", "room.tools", "web.read", "web.sites", "web.branches", "web.rulebooks"]
        .map(String::from)
        .to_vec(),
      skills: String::new(),
    }
  }
}

/// One research key's branches and budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct KeyDefaults {
  pub branches: i64,
  #[serde(default)]
  pub pages: Option<i64>,
  #[serde(default)]
  pub branch_pages: Option<i64>,
}

/// What every research run is held to where the owner changed nothing.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ResearchDefaults {
  pub branch_role: String,
  pub strategy: String,
  pub host_interval_ms: Option<i64>,
  pub engine_interval_ms: Option<i64>,
  /// The road a document's review goes out on; an empty provider means the run's own seat.
  pub verify_provider: String,
  pub verify_model: String,
  pub keys: BTreeMap<String, KeyDefaults>,
}

impl Default for ResearchDefaults {
  fn default() -> Self {
    let key = |branches, pages, branch_pages| KeyDefaults {
      branches,
      pages,
      branch_pages,
    };
    ResearchDefaults {
      branch_role: "voyager".into(),
      strategy: "direct-then-browser".into(),
      host_interval_ms: None,
      engine_interval_ms: None,
      verify_provider: "claude-code".into(),
      verify_model: "claude-sonnet-5-5".into(),
      keys: BTreeMap::from([
        ("search".to_string(), key(3, Some(20), Some(6))),
        ("references".to_string(), key(0, Some(30), None)),
      ]),
    }
  }
}

/// Where the tool host's control socket answers, and the file its issuer token stands in.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ToolHost {
  pub socket: String,
  pub issuer_token: String,
}

impl Default for ToolHost {
  fn default() -> Self {
    ToolHost {
      socket: String::new(),
      issuer_token: "tool-host/issuer-token".into(),
    }
  }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Agency {
  pub env: String,
  /// The first wait before a call agency did not answer is asked again (`docs/runner.md`, 「Agency away」).
  pub away_first_ms: u64,
  /// The longest wait between two asks of a call while agency stays away; each wait doubles up to it.
  pub away_most_ms: u64,
}

impl Default for Agency {
  fn default() -> Self {
    Agency {
      env: "agency.env".into(),
      away_first_ms: 250,
      away_most_ms: 10_000,
    }
  }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Receiver {
  pub env: String,
}

impl Default for Receiver {
  fn default() -> Self {
    Receiver {
      env: "receiver.env".into(),
    }
  }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Artifact {
  pub address: String,
  pub token: String,
}

impl Default for Artifact {
  fn default() -> Self {
    Artifact {
      address: "http://127.0.0.1:3230".into(),
      token: "artifact.token".into(),
    }
  }
}

/// The voice unit a deep dive's narration is spoken by: its own settings file, which names its address and its
/// token's file, and the voice the narration is spoken in, empty for the first the unit lists.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Voice {
  pub settings: String,
  pub name: String,
}

impl Default for Voice {
  fn default() -> Self {
    Voice {
      settings: "voice.toml".into(),
      name: String::new(),
    }
  }
}

/// The gate whose translator puts a text a model is handed into English: its own settings file, whose `address` is
/// where it answers and whose `token_file` names the file under `env/` holding its token.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Gate {
  pub settings: String,
}

impl Default for Gate {
  fn default() -> Self {
    Gate {
      settings: "gate.toml".into(),
    }
  }
}

/// The calendar unit a topic's dated findings are written to: its own settings file, which names where it
/// listens and its token.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Calendar {
  pub settings: String,
}

impl Default for Calendar {
  fn default() -> Self {
    Calendar {
      settings: "calendar.toml".into(),
    }
  }
}

/// The account service, whose relation store decides who reaches what this unit keeps: its own settings
/// file, which names where it listens and its token.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Accounts {
  pub settings: String,
}

impl Default for Accounts {
  fn default() -> Self {
    Accounts {
      settings: "web.toml".into(),
    }
  }
}

/// The job service a stuck item's repair is filed in: its own settings file, which names where it listens and
/// its token's file, and the queue, the worker and the labels a repair is filed with.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Job {
  pub settings: String,
  pub queue: String,
  pub assignee: String,
  pub labels: Vec<String>,
}

impl Default for Job {
  fn default() -> Self {
    Job {
      settings: "bmo-job.toml".into(),
      queue: "todo".into(),
      assignee: "bmo-research".into(),
      labels: vec!["lane=repair".into()],
    }
  }
}

/// The platform's recorded stack: the folders its deploy records stand in. Empty reads the folders beside
/// the data root's own, where each unit's deployment leaves its record.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stack {
  pub roots: Vec<String>,
}

/// `~` at the front of a path stands for the home directory.
pub fn expand(path: &str) -> PathBuf {
  if let Some(rest) = path.strip_prefix("~/")
    && let Some(home) = std::env::var_os("HOME")
  {
    return Path::new(&home).join(rest);
  }
  PathBuf::from(path)
}

/// The data root `BMO_DATA_DIR` names, else the platform's own under the home folder (`docs/settings.md`); refused
/// where neither variable is set.
pub fn data_root() -> Result<PathBuf, String> {
  match std::env::var_os("BMO_DATA_DIR") {
    Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir)),
    _ => match std::env::var_os("HOME") {
      Some(home) if !home.is_empty() => Ok(Path::new(&home).join(".local/share/bmo/data")),
      _ => Err("the data root is not known: neither BMO_DATA_DIR nor HOME is set".to_owned()),
    },
  }
}

impl Settings {
  /// The settings file `BMO_RESEARCH_SETTINGS` names, else `research/settings.toml` under the data root, else
  /// the defaults (`docs/settings.md`).
  pub fn load() -> Result<Settings, String> {
    let root = data_root()?;
    let path = std::env::var_os("BMO_RESEARCH_SETTINGS")
      .filter(|p| !p.is_empty())
      .map(PathBuf::from)
      .unwrap_or_else(|| root.join("research/settings.toml"));
    let mut settings = match std::fs::read_to_string(&path) {
      Ok(text) => Settings::read(&text).map_err(|e| format!("{}: {e}", path.display()))?,
      Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
      Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    settings.data_root = root;
    Ok(settings)
  }

  /// Settings read from a file's text, every key it leaves out at its default.
  pub fn read(text: &str) -> Result<Settings, String> {
    toml::from_str(text).map_err(|e| e.to_string())
  }

  /// A file under the data root's `env/`, by its name; a name that is a path of its own stands as it is.
  pub fn env_file(&self, name: &str) -> PathBuf {
    let named = expand(name);
    if named.is_absolute() { named } else { self.data_root.join("env").join(named) }
  }

  pub fn token_path(&self) -> PathBuf {
    self.env_file(&self.token_file)
  }

  /// The folder the store stands in.
  pub fn store_dir(&self) -> PathBuf {
    let named = expand(&self.store);
    if named.is_absolute() { named } else { self.data_root.join(named) }
  }

  /// The tool host's control socket: the path the settings name, else `bmo/mcp-host.sock` under the runtime
  /// folder.
  pub fn tool_host_socket(&self) -> PathBuf {
    if !self.tool_host.socket.trim().is_empty() {
      return expand(self.tool_host.socket.trim());
    }
    let runtime = match std::env::var_os("XDG_RUNTIME_DIR") {
      Some(dir) if !dir.is_empty() => PathBuf::from(dir),
      // SAFETY: getuid only reads the process's own user id.
      _ => PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })),
    };
    runtime.join("bmo/mcp-host.sock")
  }

  /// The file the tool host's issuer token stands in, under the data root where it names no path of its own.
  pub fn tool_host_token_path(&self) -> PathBuf {
    let named = expand(&self.tool_host.issuer_token);
    if named.is_absolute() { named } else { self.data_root.join(named) }
  }

  /// The token the daemon's routes take, beside each unit's own key.
  pub fn read_token(&self) -> Result<String, String> {
    let path = self.token_path();
    std::fs::read_to_string(&path)
      .map(|t| t.trim().to_string())
      .map_err(|e| format!("{}: {e}", path.display()))
  }
}
