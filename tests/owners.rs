//! Whom the archive is called for (`docs/api.md`, 「The wire format」 and 「Calls this unit makes」): a run asked
//! for an account files, shares and finishes its document as that account; an ask queued for a unit has every
//! try's page filed and drawn again as that unit; a category's work goes as its owner, and a category nobody
//! owns is not worked at all; and the owner headers a call may name.

use crate::support;

use std::time::Duration;

use bmo_research_client::*;
use reqwest::StatusCode;
use research_server::dive::{redraw_filed, tick};
use research_server::words;
use serde_json::json;
use support::{Filed, Ground, Named};

async fn served() -> (Ground, String) {
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  (ground, base)
}

async fn settle(ground: &Ground) {
  for handle in tick(&ground.app).await {
    handle.await.unwrap();
  }
}

/// The run once it has closed and, where it tells its room, told it.
async fn closed(ground: &Ground, run: i64) {
  for _ in 0..1500 {
    let row = ground.app.store.research_run(run).unwrap();
    let told = || ground.app.store.research_log(run).unwrap().iter().any(|line| line.kind == "told");
    if row.state == ResearchRunState::Closed && (!row.tells || told()) {
      return;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  panic!("research run {run} did not close");
}

/// The owner every call of the archive named, each once, in the order first named.
fn archive_owners(ground: &Ground) -> Vec<Named> {
  let mut named: Vec<Named> = Vec::new();
  for asked in ground.asked("artifact") {
    if !named.contains(&asked.owner) {
      named.push(asked.owner);
    }
  }
  named
}

/// A manual with the narration's script after it, so its page is given sounds as well as filed.
fn narrated_manual() -> String {
  let w = &words::document().manual[0];
  format!(
    "# Thing-7B\n\n## 7. {}\n\n- {} n3, n9\n\n## 9. {}\n\n- re-measure\n\nLISTEN:\nThing-7B fits one card.\n",
    w.heading, w.label, w.plan_heading
  )
}

fn file(ground: &Ground, run: i64, id: i64) {
  ground.world.lock().unwrap().filed.insert(
    run,
    Filed {
      id,
      title: format!("Report {id}"),
      description: "It is a thing. It does more.".into(),
      content: narrated_manual(),
    },
  );
}

#[tokio::test]
async fn a_research_asked_for_an_account_is_filed_shared_and_finished_as_that_account() {
  let (ground, base) = served().await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(Owner::Account(12)));
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search:thorough".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;

  assert_eq!(ground.app.store.research_run(asked.run_id).unwrap().owner, Some(Owner::Account(12)));
  assert!(!ground.asked_path("artifact", "POST", "/documents").is_empty());
  assert!(!ground.asked_path("artifact", "POST", "/shares").is_empty());
  assert_eq!(archive_owners(&ground), vec![Named::account(12)]);
  assert!(
    ground
      .world
      .lock()
      .unwrap()
      .holds("user:12", "owner", &format!("research/run:{}", asked.run_id)),
    "the run's owner relation is written as it is opened"
  );
}

#[tokio::test]
async fn an_ask_queued_for_a_unit_has_its_page_filed_finished_and_drawn_again_as_that_unit() {
  let (ground, base) = served().await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(Owner::Unit(9)));
  // The unit views the category its ask is queued in.
  ground.world.lock().unwrap().relate("unit:9", "viewer", "research/category:it");
  let item = client
    .ask(&Ask {
      name: "Thing-7B".into(),
      address: "https://example.org/thing".into(),
      ..Ask::default()
    })
    .await
    .unwrap();
  file(&ground, 1, 501);

  settle(&ground).await;
  let page = ground.app.store.item(item.id).unwrap();
  assert_eq!(page.document_id, Some(501));
  assert_eq!(ground.app.store.research_run(page.run_id.unwrap()).unwrap().owner, Some(Owner::Unit(9)));
  assert!(
    !ground.asked_path("artifact", "POST", "/documents/501/attachments").is_empty(),
    "its narration is attached"
  );

  ground.world.lock().unwrap().kept_pages.insert(501, "<p>drawn otherwise</p>".into());
  assert_eq!(redraw_filed(&ground.app).await, 1);
  assert_eq!(archive_owners(&ground), vec![Named::unit(9)]);
}

#[tokio::test]
async fn a_category_s_work_goes_as_its_owner_and_a_category_nobody_owns_is_not_worked() {
  let ground = support::unowned(|_| {}).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501);
  settle(&ground).await;
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (waiting.state, waiting.tries),
    (ItemState::Waiting, 0),
    "nobody owns it, so no try takes it"
  );
  assert!(ground.asked("artifact").is_empty(), "no call goes to the archive naming no owner");

  // Once the category is settled to an account, its work goes as that account.
  ground.app.store.settle(support::account(), &["it".into()]).unwrap();
  settle(&ground).await;
  assert_eq!(ground.app.store.item(item.id).unwrap().document_id, Some(501));
  assert_eq!(archive_owners(&ground), vec![Named::account(support::ACCOUNT)]);
  let world = ground.world.lock().unwrap();
  let owner = format!("user:{}", support::ACCOUNT);
  assert!(world.holds(&owner, "owner", "research/category:it"));
  assert!(world.holds(&owner, "owner", &format!("research/item:{}", item.id)));
}

#[tokio::test]
async fn what_owns_nothing_is_named_until_it_is_settled() {
  let ground = support::unowned(|_| {}).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  let named = ground.app.store.ownerless().unwrap();
  for category in ["category economy", "category it", "category security"] {
    assert!(named.iter().any(|one| one == category), "{named:?}");
  }
  assert!(named.iter().any(|one| one == "1 items"), "{named:?}");

  ground.app.store.settle(support::account(), &[]).unwrap();
  assert!(ground.app.store.ownerless().unwrap().is_empty());
}

#[tokio::test]
async fn an_ask_naming_both_owners_or_no_number_is_refused() {
  let (_ground, base) = served().await;
  let http = reqwest::Client::new();
  for (headers, said) in [
    (vec![("Owner-Key", "12"), ("Owner-Unit", "9")], "both"),
    (vec![("Owner-Key", "twelve")], "no positive whole number"),
    (vec![("Owner-Unit", "0")], "no positive whole number"),
  ] {
    for (path, body) in [
      ("/research-runs", json!({"key": "search:basic", "query": "Q"})),
      ("/queue", json!({"name": "Thing-7B", "address": "https://example.org/thing"})),
    ] {
      let mut request = http.post(format!("{base}{path}")).bearer_auth("test-token").json(&body);
      for (name, value) in &headers {
        request = request.header(*name, *value);
      }
      let answer = request.send().await.unwrap();
      assert_eq!(answer.status(), StatusCode::BAD_REQUEST, "{path} {headers:?}");
      let refused: serde_json::Value = answer.json().await.unwrap();
      assert!(refused["error"].as_str().unwrap().contains(said), "{refused}");
    }
  }
}

#[test]
fn a_session_record_asks_for_its_account_else_its_unit() {
  let owner = |record| research_tool::record_owner(&record);
  assert_eq!(owner(json!({"ownerAccount": 12, "labels": {"unit": 9}})), Ok(Some(Owner::Account(12))));
  assert_eq!(owner(json!({"ownerAccount": "12"})), Ok(Some(Owner::Account(12))));
  assert_eq!(owner(json!({"labels": {"unit": 9}})), Ok(Some(Owner::Unit(9))));
  assert_eq!(owner(json!({"ownerAccount": null, "labels": {"unit": "9"}})), Ok(Some(Owner::Unit(9))));
  assert_eq!(owner(json!({"labels": {}})), Ok(None));
  assert!(owner(json!({"ownerAccount": true})).is_err());
  assert!(owner(json!({"labels": {"unit": "-3"}})).is_err());
}
