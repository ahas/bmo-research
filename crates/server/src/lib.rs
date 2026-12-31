//! The research unit's daemon: its settings, its store, the source readers and the scan, the places the nodes
//! pull the queue by, the deep dive and its notices, the engine a run needs, the readings of a filed document and its Korean rendering, the research
//! runner with its branches, its documents and the tool host it reads, the routes and the OpenAPI document
//! (`docs/api.md`).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

pub mod attach;
pub mod branches;
pub mod callers;
pub mod config;
pub mod console;
pub mod daemon;
pub mod declared;
pub mod dive;
pub mod document;
pub mod engine;
pub mod english;
pub mod fill;
pub mod mindmap;
pub mod openapi;
pub mod owners;
pub mod page;
pub mod pagecheck;
pub mod peers;
pub mod pull;
pub mod reading;
pub mod references;
pub mod relations;
pub mod removal;
pub mod review;
pub mod routes;
pub mod runner;
pub mod scan;
pub mod sources;
pub mod stack;
pub mod stop;
pub mod store;
pub mod structure;
pub mod tool_host;
pub mod translation;
pub mod words;

/// The version this build answers with: the set's, which the testbed hands the build as `BMO_VERSION`, else
/// the manifest's placeholder (bmo-chat's `docs/conventions.md`, 「Versions」).
pub const VERSION: &str = match option_env!("BMO_VERSION") {
  Some(version) => version,
  None => env!("CARGO_PKG_VERSION"),
};

type BranchLock = Arc<tokio::sync::Mutex<()>>;

/// Everything the routes and the loop share.
pub struct App {
  pub settings: Arc<config::Settings>,
  pub store: store::Store,
  pub peers: peers::Peers,
  /// The client the sources are read with, under the settings' `User-Agent`.
  pub http: reqwest::Client,
  pub token: String,
  /// The places waiting for their engine's card.
  pub waits: engine::Waits,
  /// The places asked and not yet holding a try, and what wakes the pull.
  pub places: pull::Places,
  /// The pages being finished now.
  pub pages: dive::Pages,
  /// The last failure to file a stuck item's repair.
  pub repairs: dive::Repairs,
  /// Whether a stop was asked, which every part that starts work reads.
  pub stop: stop::Stop,
  /// The signal of each research run going, which its owner's stop of that one run raises.
  pub run_stops: Mutex<HashMap<i64, Arc<tokio::sync::Notify>>>,
  /// The runs walking their flow again off their journal, whose writes were made the first time through.
  pub replaying: Mutex<HashSet<i64>>,
  /// One lock for each run's branch over an angle, so it has one carrier at a time.
  branch_locks: Mutex<HashMap<(i64, String), BranchLock>>,
}

impl App {
  pub fn new(settings: config::Settings, store: store::Store, token: String) -> Result<Arc<App>, String> {
    if !settings.runner.skills.trim().is_empty() {
      words::hold_skills(config::expand(settings.runner.skills.trim()));
    }
    let settings = Arc::new(settings);
    let http = reqwest::Client::builder()
      .user_agent(format!("{}/{}", settings.user_agent, VERSION))
      .build()
      .map_err(|why| {
        format!("the settings' user_agent \"{}\" builds no HTTP client: {why}", settings.user_agent)
      })?;
    let stop = stop::Stop::default();
    Ok(Arc::new(App {
      peers: peers::Peers::new(settings.clone(), stop.watch()),
      settings,
      store,
      http,
      token,
      waits: engine::Waits::default(),
      places: pull::Places::default(),
      pages: dive::Pages::default(),
      repairs: dive::Repairs::default(),
      stop,
      run_stops: Mutex::default(),
      replaying: Mutex::default(),
      branch_locks: Mutex::default(),
    }))
  }
}

impl App {
  /// The signal a run going waits on, made as the run is launched.
  pub fn run_stop_signal(&self, run: i64) -> Arc<tokio::sync::Notify> {
    let signal = Arc::new(tokio::sync::Notify::new());
    self.run_stops.lock().unwrap_or_else(|e| e.into_inner()).insert(run, signal.clone());
    signal
  }

  /// A run's signal raised; a run that has none going is none the worse.
  pub fn stop_run(&self, run: i64) {
    if let Some(signal) = self.run_stops.lock().unwrap_or_else(|e| e.into_inner()).get(&run) {
      signal.notify_one();
    }
  }

  pub(crate) fn branch_lock(&self, run: i64, angle: &str) -> BranchLock {
    let mut locks = self.branch_locks.lock().unwrap_or_else(|e| e.into_inner());
    locks.entry((run, angle.to_owned())).or_default().clone()
  }

  /// A run entered as walking its flow again.
  pub fn replay(&self, run: i64) {
    self.replaying.lock().unwrap_or_else(|e| e.into_inner()).insert(run);
  }

  /// A run's replay over: from now on what it does is new.
  pub fn replayed(&self, run: i64) {
    self.replaying.lock().unwrap_or_else(|e| e.into_inner()).remove(&run);
  }

  pub fn replaying(&self, run: i64) -> bool {
    self.replaying.lock().unwrap_or_else(|e| e.into_inner()).contains(&run)
  }

  /// A run's signal taken away once the run's task ends.
  pub fn run_stopped(&self, run: i64) {
    self.run_stops.lock().unwrap_or_else(|e| e.into_inner()).remove(&run);
  }
}

/// A call on the store that failed: said in the log, naming what it was for, and none; the caller acts on
/// nothing in its place and asks again next time.
pub fn unread<T, E: std::fmt::Debug>(what: &str, read: Result<T, E>) -> Option<T> {
  match read {
    Ok(value) => Some(value),
    Err(why) => {
      eprintln!("bmo-research: {what}: {why:?}");
      None
    }
  }
}
