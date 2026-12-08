//! A node pulls (`docs/design.md`, 「A node pulls」) against stand-in agency and arbiter servers: a watched
//! road starts no more tries at once than its engine's pool may use, and an item waits until one of them ends;
//! no try is taken while agency holds the machine's launches; a stopped category's items are taken by no try
//! until it runs again; a daemon asked to stop takes no try; a try is taken on a road of its own asking no
//! slot; and no cap is answered anywhere.

use crate::support;

use std::time::Duration;

use bmo_research_client::{ItemState, Running, Shape};
use research_server::dive::tick;
use research_server::pull;
use research_server::words;
use serde_json::Value;
use support::{Filed, Ground};

/// Waits until the condition holds, at most a few seconds.
async fn until(what: &str, mut holds: impl FnMut() -> bool) {
  for _ in 0..1000 {
    if holds() {
      return;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  panic!("{what} did not come");
}

fn ask(ground: &Ground, category: &str, name: &str, shape: Shape) -> i64 {
  let key = format!("example.org/{name}");
  let address = format!("https://{key}");
  ground.app.store.ask(category, &key, name, &address, shape).unwrap().id
}

/// Each research run's result filed whole as an investigation.
fn file_all(ground: &Ground, runs: std::ops::RangeInclusive<i64>) {
  let heading = words::document().sections.investigation[0].clone();
  let mut world = ground.world.lock().unwrap();
  for run in runs {
    world.filed.insert(
      run,
      Filed {
        id: 700 + run,
        title: format!("Report {run}"),
        description: "It is a thing.".into(),
        content: format!("# An investigation\n\n## {heading}\n\nIt is a thing.\n"),
      },
    );
  }
}

fn state_of(ground: &Ground, id: i64) -> ItemState {
  ground.app.store.item(id).unwrap().state
}

fn count(ground: &Ground, state: ItemState) -> usize {
  ground.app.store.queue(None, &[state], None, 100).unwrap().items.len()
}

/// What the daemon ever asked of agency's slot line.
fn slots_asked(ground: &Ground) -> Vec<Value> {
  ground
    .asked_path("agency", "POST", "/slot-requests")
    .into_iter()
    .map(|a| a.body)
    .collect()
}

#[tokio::test]
async fn a_daemon_asked_to_stop_takes_no_try_and_leaves_its_items_waiting() {
  let ground = support::ground(|_| {}).await;
  let item = ask(&ground, "it", "a", Shape::Investigation);
  ground.app.stop.ask();
  assert!(tick(&ground.app).await.is_empty());
  assert_eq!(ground.app.store.item(item).unwrap().tries, 0, "no try is taken once a stop is");
  assert_eq!(state_of(&ground, item), ItemState::Waiting);
}

#[tokio::test]
async fn a_watched_road_starts_no_more_tries_than_its_pool_may_use() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().held_runs.insert(1);
  file_all(&ground, 1..=1);
  for name in ["a", "b"] {
    ask(&ground, "it", name, Shape::Investigation);
  }
  let started = tick(&ground.app).await;
  assert_eq!(started.len(), 1, "one card of the engine, one try, whatever the queue holds");
  assert_eq!(tick(&ground.app).await.len(), 0, "the try out counts until its run ends");

  // The run's end frees the road's standing, and the next pull takes what is left.
  ground.world.lock().unwrap().held_runs.clear();
  file_all(&ground, 2..=2);
  for handle in started {
    handle.await.unwrap();
  }
  let more = tick(&ground.app).await;
  assert_eq!(more.len(), 1, "the standing is free once the run its card stood on has ended");
  for handle in more {
    handle.await.unwrap();
  }
  until("both items reported", || count(&ground, ItemState::Reported) == 2).await;
}

#[tokio::test]
async fn two_tries_run_two_items_the_third_waits_until_one_of_them_ends() {
  let ground = support::ground(|s| s.engine.cards = 2).await;
  ground.world.lock().unwrap().held_runs.extend([1, 2]);
  file_all(&ground, 1..=3);
  let items: Vec<i64> = ["a", "b", "c"]
    .into_iter()
    .map(|name| ask(&ground, "it", name, Shape::Investigation))
    .collect();
  tokio::spawn(pull::wakes(ground.app.clone()));

  let started = tick(&ground.app).await;
  assert_eq!(started.len(), 2, "one try for each card the pool may use");
  until("two items running", || count(&ground, ItemState::Running) == 2).await;
  assert_eq!(count(&ground, ItemState::Waiting), 1, "the third waits in the queue");
  assert_eq!(state_of(&ground, items[2]), ItemState::Waiting);
  assert_eq!(ground.app.store.running_count().unwrap(), 2);

  // A pull while both cards are out takes nothing more.
  assert!(tick(&ground.app).await.is_empty());
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let state: Value = reqwest::Client::new()
    .get(format!("{base}/state"))
    .bearer_auth("test-token")
    .header("Owner-Key", support::ACCOUNT.to_string())
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  let it = state["categories"]
    .as_array()
    .unwrap()
    .iter()
    .find(|c| c["categoryName"] == "it")
    .unwrap();
  assert_eq!((it["waitingCount"].as_i64(), it["runningCount"].as_i64()), (Some(1), Some(2)));

  // The first run ends, its card given back: the pull it wakes takes the third.
  ground.world.lock().unwrap().held_runs.remove(&1);
  until("the third pulled and reported", || state_of(&ground, items[2]) == ItemState::Reported).await;
  until("the first reported", || state_of(&ground, items[0]) == ItemState::Reported).await;
  assert_eq!(state_of(&ground, items[1]), ItemState::Running, "the second still stands on its card");

  ground.world.lock().unwrap().held_runs.clear();
  for handle in started {
    handle.await.unwrap();
  }
  until("every item reported", || count(&ground, ItemState::Reported) == 3).await;
  assert!(slots_asked(&ground).is_empty(), "a try is taken and a run started with no slot asked");
}

#[tokio::test]
async fn no_try_is_taken_while_agency_holds_the_machine_s_launches() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().launches_held = vec!["the machine is out of room".into()];
  let item = ask(&ground, "it", "a", Shape::Investigation);

  assert!(tick(&ground.app).await.is_empty(), "a hold stops the pull before it takes a try");
  assert!(!ground.asked_path("agency", "GET", "/launch-room").is_empty(), "the room was read");
  let waiting = ground.app.store.item(item).unwrap();
  assert_eq!((waiting.state, waiting.tries), (ItemState::Waiting, 0), "nothing was taken");

  // The room returning is what the hold waits on: the next pass reads it and takes the try.
  ground.world.lock().unwrap().launches_held.clear();
  file_all(&ground, 1..=1);
  for handle in tick(&ground.app).await {
    handle.await.unwrap();
  }
  until("the item reported", || state_of(&ground, item) == ItemState::Reported).await;
}

/// A road the engine watch does not name is bounded by no count of this unit's, so the machine's room is read
/// again for each launch of it (`docs/design.md`, 「A node pulls」).
#[tokio::test]
async fn an_unwatched_road_reads_the_machine_s_room_again_for_each_launch() {
  let ground = support::ground(|s| s.engine.models.clear()).await;
  ground.world.lock().unwrap().held_runs.extend([1, 2]);
  file_all(&ground, 1..=2);
  for name in ["a", "b"] {
    ask(&ground, "it", name, Shape::Investigation);
  }

  let started = tick(&ground.app).await;
  assert_eq!(started.len(), 2, "both tries go out, the road standing on no card");
  let read = ground.asked_path("agency", "GET", "/launch-room").len();
  assert!(read >= 3, "the room is read for the pass and again for each launch: {read} reads");
  assert!(ground.app.store.demands().unwrap().is_empty(), "an unwatched road asks no card");

  ground.world.lock().unwrap().held_runs.clear();
  for handle in started {
    handle.await.unwrap();
  }
  until("both items reported", || count(&ground, ItemState::Reported) == 2).await;
}

#[tokio::test]
async fn a_stopped_category_s_items_are_taken_by_no_try_until_it_runs_again() {
  let ground = support::ground(|_| {}).await;
  file_all(&ground, 1..=2);
  let stopped = ask(&ground, "security", "a", Shape::Advisory);
  let running = ask(&ground, "it", "b", Shape::Investigation);
  ground.app.store.set_running(&["security".into()], Running::Stopped).unwrap();

  let started = tick(&ground.app).await;
  assert_eq!(started.len(), 1, "a try for the running category's item alone");
  for handle in started {
    handle.await.unwrap();
  }
  assert_eq!(state_of(&ground, running), ItemState::Reported);
  let waiting = ground.app.store.item(stopped).unwrap();
  assert_eq!((waiting.state, waiting.tries), (ItemState::Waiting, 0), "no try took it");

  ground.app.store.set_running(&["security".into()], Running::Running).unwrap();
  for handle in tick(&ground.app).await {
    handle.await.unwrap();
  }
  assert_eq!(ground.app.store.item(stopped).unwrap().tries, 1, "a try took it once it ran again");
}

#[tokio::test]
async fn no_cap_is_answered_or_described_anywhere() {
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let client = reqwest::Client::new();
  for path in ["/state", "/categories", "/categories/it"] {
    let body: String = client
      .get(format!("{base}{path}"))
      .bearer_auth("test-token")
      .header("Owner-Key", support::ACCOUNT.to_string())
      .send()
      .await
      .unwrap()
      .text()
      .await
      .unwrap();
    assert!(!body.contains("\"cap\""), "{path} answers a cap: {body}");
  }
  let document = research_server::openapi::openapi_json();
  assert!(!document.contains("\"cap\""), "the OpenAPI document names a cap");
}
