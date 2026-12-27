//! A stop (`docs/runner.md`, 「A stop」) against stand-in agency, documents and receiver servers: the routes
//! accept no connection once it is asked; a run filing its end and a room's tell in hand are waited on; a run
//! still at its work is left open with what it holds; a waiting branch's ask is answered 503 `stopping` and the
//! branch gone on with when asked again; and the daemon as its own process, stopped by SIGTERM in the middle of a deep dive and started
//! again, goes on with the same run.

use crate::support;

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use bmo_research_client::*;
use research_server::App;
use research_server::stop;
use research_server::store::Store;
use research_server::words;
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

/// The routes served under the stop, with their address and the task that ends once the stop has.
async fn served(ground: &support::Ground) -> (std::net::SocketAddr, JoinHandle<Result<(), String>>) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = listener.local_addr().unwrap();
  let serving = tokio::spawn(stop::serve(ground.app.clone(), listener));
  (address, serving)
}

/// Waits until the condition holds, at most `seconds`.
async fn until(what: &str, seconds: u64, mut holds: impl AsyncFnMut() -> bool) {
  for _ in 0..seconds * 100 {
    if holds().await {
      return;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  panic!("{what} did not come");
}

fn client(address: std::net::SocketAddr) -> ResearchClient {
  ResearchClient::new(format!("http://{address}"))
    .with_token("test-token")
    .for_owner(Some(support::account()))
}

/// A research run asked through the routes, once its first turn is sent.
async fn asked(ground: &support::Ground, address: std::net::SocketAddr, room: Option<i64>) {
  client(address)
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      room_id: room,
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  until("the run's first turn", 5, async || !ground.turns_named("research-1-preset").is_empty()).await;
}

async fn refusing(address: std::net::SocketAddr) {
  until("the routes refusing connections", 5, async || {
    TcpStream::connect(address).await.is_err()
  })
  .await;
}

#[tokio::test]
async fn a_run_at_its_work_is_left_open_with_its_session_and_card_and_no_room_told() {
  let ground = support::ground(|s| s.stop_seconds = 600).await;
  let (address, serving) = served(&ground).await;
  {
    let mut world = ground.world.lock().unwrap();
    world.holding = true;
    world.agents = Some(serde_json::json!([
      {"name": "seat-01", "provider": "registered", "model": "flash-next", "enabled": true}
    ]));
  }
  asked(&ground, address, Some(5)).await;

  ground.app.stop.ask();
  tokio::time::timeout(Duration::from_secs(10), serving).await.unwrap().unwrap().unwrap();

  assert_eq!(ground.app.store.research_run(1).unwrap().state, ResearchRunState::Running);
  assert_eq!(ground.app.store.holds(1).unwrap().len(), 1, "its session stays held");
  assert_eq!(ground.app.store.demands().unwrap().len(), 1, "its card stays asked");
  assert!(ground.asked_path("agency", "DELETE", "/sessions/").is_empty());
  assert!(ground.asked_path("cards", "DELETE", "/demands/").is_empty());
  assert!(ground.asked_path("receiver", "POST", "/instructions").is_empty(), "no room is told");
  assert!(TcpStream::connect(address).await.is_err(), "the routes accept no connection");
}

#[tokio::test]
async fn a_run_filing_its_end_within_the_bound_closes_as_it_would_while_no_connection_is_accepted() {
  let ground = support::ground(|s| s.stop_seconds = 600).await;
  let (address, serving) = served(&ground).await;
  ground.world.lock().unwrap().filing_holding = true;
  asked(&ground, address, None).await;
  until("the run's filing", 30, async || {
    !ground.asked_path("documents", "POST", "/documents").is_empty()
  })
  .await;

  ground.app.stop.ask();
  refusing(address).await;
  assert!(!serving.is_finished(), "the stop waits for the run filing its end");
  ground.world.lock().unwrap().filing_holding = false;
  tokio::time::timeout(Duration::from_secs(30), serving).await.unwrap().unwrap().unwrap();

  let run = ground.app.store.research_run(1).unwrap();
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!(ground.world.lock().unwrap().posted.len(), 1, "filed once");
}

#[tokio::test]
async fn a_branch_under_way_at_the_stop_is_answered_stopping_and_gone_on_with_when_asked_again() {
  let ground = support::ground(|s| s.stop_seconds = 600).await;
  let (address, serving) = served(&ground).await;
  let run = support::running(&ground, 1);
  ground.app.store.keep_demand(3000, Some(run), None, "local-llm").unwrap();
  ground.world.lock().unwrap().branch_holding = true;
  let ask = BranchAsk {
    run,
    angle: "the prices".into(),
  };
  let asking = tokio::spawn({
    let ask = ask.clone();
    async move { client(address).branch(&ask).await }
  });
  until("the branch's turn", 5, async || !ground.turns_named("research-1-branch-1").is_empty()).await;

  ground.app.stop.ask();
  let refused = tokio::time::timeout(Duration::from_secs(10), asking)
    .await
    .unwrap()
    .unwrap()
    .unwrap_err();
  assert!(refused.contains("stopping"), "{refused}");
  tokio::time::timeout(Duration::from_secs(10), serving).await.unwrap().unwrap().unwrap();
  assert!(
    ground.asked_path("agency", "DELETE", "/sessions/").is_empty(),
    "its session is left standing"
  );
  assert!(ground.asked_path("cards", "DELETE", "/demands/").is_empty(), "and its card");

  let settings = (*ground.app.settings).clone();
  let store = Store::open(&settings.store_dir()).unwrap();
  let next = App::new(settings, store, "test-token".into()).unwrap();
  assert_eq!(research_server::engine::give_back_unclaimed(&next).await, 0);
  let base = support::serve(research_server::routes::router(next.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(support::account()));
  let again = tokio::spawn({
    let (client, ask) = (client.clone(), ask.clone());
    async move { client.branch(&ask).await }
  });
  until("the turn attached to", 10, async || {
    ground.turns_named("research-1-branch-1").len() == 2
  })
  .await;
  ground.world.lock().unwrap().branch_holding = false;
  let end = tokio::time::timeout(Duration::from_secs(10), again).await.unwrap().unwrap().unwrap();

  assert_eq!(
    (end.index, end.state, end.notes.as_str()),
    (1, BranchState::Completed, "notes of research-1-branch-1")
  );
  assert_eq!(client.branch(&ask).await.unwrap(), end, "an ended branch answers its kept end");
  assert_eq!(next.store.research_run(run).unwrap().branches, 1, "not counted again");
  let sends: Vec<(String, serde_json::Value)> = ground
    .asked_path("agency", "POST", "/sessions/")
    .into_iter()
    .map(|a| (a.path, a.body["key"].clone()))
    .collect();
  assert_eq!(sends[0], sends[1], "into the same session under the same key");
  let posted = |unit: &str, path: &str| {
    ground.asked_path(unit, "POST", path).into_iter().filter(|a| a.path == path).count()
  };
  assert_eq!(posted("agency", "/sessions"), 1, "one branch session");
  assert_eq!(posted("cards", "/demands"), 1, "on the card it held");
  assert_eq!(ground.asked_path("cards", "DELETE", "/demands/").len(), 1);
}

#[tokio::test]
async fn a_room_s_tell_in_hand_at_the_stop_is_waited_on_to_its_answer() {
  let ground = support::ground(|s| s.stop_seconds = 0).await;
  {
    let mut world = ground.world.lock().unwrap();
    world.turns_lost.insert(1);
    world.receiver_holding = true;
  }
  let (address, serving) = served(&ground).await;
  asked(&ground, address, Some(5)).await;
  until("the cut run's tell", 5, async || {
    !ground.asked_path("receiver", "POST", "/instructions").is_empty()
  })
  .await;
  let run = ground.app.store.research_run(1).unwrap();
  assert_eq!(run.outcome.as_deref(), Some("cut"), "the run closed itself before its tell");

  ground.app.stop.ask();
  until("the cut run's session ended", 5, async || {
    !ground.asked_path("agency", "DELETE", "/sessions/").is_empty()
  })
  .await;
  tokio::pin!(serving);
  assert!(
    tokio::time::timeout(Duration::from_millis(200), &mut serving).await.is_err(),
    "the stop does not end while the room's tell is unanswered"
  );
  ground.world.lock().unwrap().receiver_holding = false;
  tokio::time::timeout(Duration::from_secs(10), serving).await.unwrap().unwrap().unwrap();

  let log = ground.app.store.research_log(1).unwrap();
  let told: Vec<&str> =
    log.iter().filter(|line| line.kind == "told").map(|line| line.text.as_str()).collect();
  assert_eq!(told, ["The room was told."], "told once, and answered before the stop ended");
  assert_eq!(ground.asked_path("receiver", "POST", "/instructions").len(), 1);
}

/// What tells the daemon's own process below that it is one.
const DAEMON: &str = "RESEARCH_TEST_DAEMON";

/// The daemon as `bmo-research serve` runs it, in a process of its own: this harness started again on this
/// test alone by the test below, over the data root it names. Run any other way it does nothing, so it never
/// opens the installation's own store.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "the daemon's own process, started by the test that stops it"]
async fn the_daemon() {
  if std::env::var_os(DAEMON).is_some() {
    research_server::daemon::run().await.unwrap();
  }
}

/// The daemon started as its own process over the data root, its log written beside the store.
fn start(root: &Path, start: u32) -> Child {
  let log = std::fs::File::create(root.join(format!("daemon-{start}.log"))).unwrap();
  Command::new(std::env::current_exe().unwrap())
    .args(["--exact", "stop::the_daemon", "--ignored", "--test-threads=1", "--nocapture"])
    .env("BMO_DATA_DIR", root)
    .env_remove("BMO_RESEARCH_SETTINGS")
    .env(DAEMON, "1")
    .stdin(Stdio::null())
    .stdout(log.try_clone().unwrap())
    .stderr(log)
    .kill_on_drop(true)
    .spawn()
    .unwrap()
}

/// The daemon's process stopped by SIGTERM, and its exit once it has drained.
async fn terminate(mut daemon: Child) -> std::process::ExitStatus {
  let pid = i32::try_from(daemon.id().unwrap()).unwrap();
  // SAFETY: `kill` reads its two integers alone; the pid is the child's own, still unreaped.
  assert_eq!(unsafe { libc::kill(pid, libc::SIGTERM) }, 0);
  tokio::time::timeout(Duration::from_secs(30), daemon.wait()).await.unwrap().unwrap()
}

#[tokio::test]
async fn a_daemon_stopped_by_sigterm_in_a_deep_dive_and_started_again_goes_on_with_the_same_run() {
  let ground = support::ground(|_| {}).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/a", "A", "https://example.org/a", Shape::Investigation)
    .unwrap()
    .id;
  let heading = words::document().sections.investigation[0].clone();
  {
    let mut world = ground.world.lock().unwrap();
    world.holding = true;
    world.filed.insert(
      1,
      support::Filed {
        id: 702,
        title: "Report A".into(),
        description: "It is a thing.".into(),
        content: format!("# An investigation\n\n## {heading}\n\nIt is a thing.\n"),
      },
    );
  }
  let port = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
  let settings = &ground.app.settings;
  std::fs::create_dir_all(ground.root.join("research")).unwrap();
  std::fs::write(
    ground.root.join("research/settings.toml"),
    format!(
      "listen = \"127.0.0.1:{port}\"\ntick_seconds = 1\npoll_seconds = 0\nstop_seconds = 0\n\n[tool_host]\nsocket = \"{}\"\n\n[runner]\nskills = \"{}\"\n",
      settings.tool_host.socket,
      settings.runner.skills
    ),
  )
  .unwrap();
  let address: std::net::SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
  let first = start(&ground.root, 1);
  until("the first process's routes", 30, async || TcpStream::connect(address).await.is_ok()).await;
  until("the deep dive's first turn", 30, async || !ground.turns_named("research-1").is_empty()).await;
  let stopped = terminate(first).await;
  assert!(stopped.success(), "the first process drained and ended on SIGTERM: {stopped}");

  let store = &ground.app.store;
  assert_eq!(store.research_run(1).unwrap().state, ResearchRunState::Running);
  assert!(
    ground.asked_path("agency", "DELETE", "/sessions/").is_empty(),
    "its session is left standing"
  );

  let second = start(&ground.root, 2);
  until("the turn in flight sent again", 30, async || {
    ground.turns_named("research-1").len() == 2
  })
  .await;
  let sends: Vec<(String, serde_json::Value)> = ground
    .asked_path("agency", "POST", "/sessions/")
    .into_iter()
    .filter(|a| a.body["name"] == "research-1")
    .map(|a| (a.path, a.body["key"].clone()))
    .collect();
  assert_eq!(sends[0], sends[1], "into the same session under the same key");
  ground.world.lock().unwrap().holding = false;
  until("the run's end taken by its try", 30, async || {
    store
      .runs(Some(item), None, None, 10)
      .unwrap()
      .items
      .iter()
      .all(|run| run.state.as_str() != "running")
  })
  .await;
  let stopped = terminate(second).await;
  assert!(stopped.success(), "the second process drained and ended on SIGTERM: {stopped}");

  assert_eq!(store.research_run(1).unwrap().outcome.as_deref(), Some("answered"));
  assert!(store.research_run(2).is_err(), "no second run is asked");
  let tries = store.runs(Some(item), None, None, 10).unwrap().items;
  assert_eq!(tries.len(), 1, "the same try");
  assert_eq!(store.item(item).unwrap().tries, 1);
}
