//! The owner records followed (`docs/api.md`, 「Owner records」): every record standing before the daemon first
//! asked is applied, a room is paired with its owner, a deleted owner keeps nothing and the others keep theirs.

use std::time::Duration;

use bmo_app_attach::Pace;
use bmo_research_client::{PresetMap, PresetPut};
use serde_json::json;

use crate::support::{self, Ground, Owned};

fn preset() -> PresetPut {
  let map: PresetMap = serde_json::from_value(
    json!({ "nodes": [{ "key": "power", "ko": "name", "en": "Name", "holds": "Held." }], "links": [] }),
  )
  .unwrap();
  PresetPut {
    purpose: "Cards.".into(),
    map,
  }
}

fn record(revision: i64, room: Option<&str>, deleted: bool) -> Owned {
  Owned {
    revision,
    room: room.map(str::to_owned),
    deleted,
    ..Owned::default()
  }
}

async fn followed(ground: &Ground, revision: i64) {
  for _ in 0..1000 {
    if ground.app.store.followed_owners().unwrap() == revision {
      return;
    }
    tokio::time::sleep(Duration::from_millis(5)).await;
  }
  panic!("the records were not followed to {revision}");
}

#[tokio::test]
async fn the_records_waiting_are_applied_and_a_deleted_owner_s_presets_alone_go() {
  let ground = support::ground(|_| {}).await;
  support::keep_key(&ground.root);
  let store = &ground.app.store;
  for owner in ["group:1", "group:2"] {
    store.put_owned_preset(owner, "gpu", &preset()).unwrap();
  }
  {
    let mut world = ground.world.lock().unwrap();
    world.owners.insert("group:2".into(), record(1, Some("41"), false));
    world.owners.insert("group:1".into(), record(2, Some("40"), true));
  }

  let pace = Pace {
    first: Duration::from_millis(5),
    most: Duration::from_millis(5),
    idle: Duration::from_millis(5),
  };
  let following = tokio::spawn(research_server::owners::follow(ground.app.clone(), pace));
  followed(&ground, 2).await;

  assert!(store.owned_presets("group:1").unwrap().is_empty());
  assert_eq!(store.owned_presets("group:2").unwrap().len(), 1);
  assert_eq!(store.room_owner(41).unwrap().as_deref(), Some("group:2"));
  assert_eq!(store.room_owner(40).unwrap(), None);

  ground.world.lock().unwrap().owners.insert("group:2".into(), record(3, None, false));
  followed(&ground, 3).await;
  assert_eq!(store.room_owner(41).unwrap(), None, "a record with no room pairs none");
  assert_eq!(store.owned_presets("group:2").unwrap().len(), 1);
  following.abort();
}

#[tokio::test]
async fn a_person_s_research_naming_no_room_is_told_in_the_owner_s() {
  let ground = support::ground(|_| {}).await;
  support::keep_key(&ground.root);
  {
    let mut world = ground.world.lock().unwrap();
    world.keys.insert("key-agency".into(), "service:agency".into());
    let mut owned = record(1, Some("70"), false);
    owned.people.insert(support::ACCOUNT, "edit");
    world.owners.insert("group:1".into(), owned);
  }
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;

  let answer = reqwest::Client::new()
    .post(format!("{base}/owned-presets/group%3A1/research-runs"))
    .bearer_auth("key-agency")
    .header("Owner-Key", support::ACCOUNT)
    .json(&json!({ "key": "search", "query": "Why does the lamp flicker?" }))
    .send()
    .await
    .unwrap();
  assert_eq!(answer.status(), reqwest::StatusCode::ACCEPTED);
  let run: serde_json::Value = answer.json().await.unwrap();
  let row = ground.app.store.research_run(run["runId"].as_i64().unwrap()).unwrap();

  assert_eq!(row.room_id, Some(70));
}
