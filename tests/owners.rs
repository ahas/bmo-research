//! Whom the archive is called for (`docs/api.md`, 「The wire format」 and 「Calls this unit makes」): a run asked
//! for an account files, shares and finishes its document as that account; an ask queued for a unit has every
//! try's page filed and drawn again as that unit; a category's work goes as its owner, and a category nobody
//! owns is not worked at all; and the owner headers a call may name.

use crate::support;

use bmo_research_client::*;
use reqwest::StatusCode;
use research_server::dive::redraw_filed;
use research_server::words;
use serde_json::json;
use support::{Filed, Ground, Named, closed, settle};

async fn served() -> (Ground, String) {
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  (ground, base)
}

/// The owner every call of the archive named, each once, in the order first named.
fn archive_owners(ground: &Ground) -> Vec<Named> {
  let mut named: Vec<Named> = Vec::new();
  for asked in ground.asked("documents") {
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
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;

  assert_eq!(ground.app.store.research_run(asked.run_id).unwrap().owner, Some(Owner::Account(12)));
  assert!(!ground.asked_path("documents", "POST", "/documents").is_empty());
  assert!(!ground.asked_path("documents", "POST", "/shares").is_empty());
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
    !ground.asked_path("documents", "POST", "/documents/501/attachments").is_empty(),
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
  assert!(ground.asked("documents").is_empty(), "no call goes to the archive naming no owner");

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

/// Company 1, headed by the departing account and then 50, the departing account standing in its unit 11.
fn company(ground: &Ground, heads: &[i64]) {
  let mut world = ground.world.lock().unwrap();
  world.homes = [(support::ACCOUNT, 11), (50, 1)].into_iter().collect();
  let heads: Vec<String> = heads.iter().map(i64::to_string).collect();
  world.units.insert(1, json!({ "company": { "id": 1 }, "heads": heads, "left": [] }));
  world.units.insert(11, json!({ "company": { "id": 1 }, "heads": [], "left": [] }));
}

async fn removed(base: &str, account: i64) -> (StatusCode, serde_json::Value) {
  let request = reqwest::Client::new()
    .delete(format!("{base}/accounts/{account}"))
    .bearer_auth("test-token");
  let answer = request.send().await.unwrap();
  (answer.status(), answer.json().await.unwrap_or_default())
}

fn owner_of_category(ground: &Ground, category: &str) -> Option<Owner> {
  ground.app.store.category_owner(category).unwrap()
}

#[tokio::test]
async fn a_deleted_account_s_shared_work_passes_to_a_head_and_what_was_its_alone_to_nobody() {
  let (ground, base) = served().await;
  company(&ground, &[support::ACCOUNT, 50]);
  let store = &ground.app.store;
  ground.world.lock().unwrap().rooms.insert(30, vec![support::ACCOUNT, 51]);
  store.add_recipient("it", RecipientKind::Room, Some(30), None, "added").unwrap();
  store.add_recipient("security", RecipientKind::Room, Some(7), None, "owner").unwrap();
  ground.world.lock().unwrap().relate("unit:9", "viewer", "research/category:economy");
  let ask = |name: &str| store.ask("it", name, name, "https://example.org/thing", Shape::Manual).unwrap();
  let kept = ask("shared-thing");
  let private = store
    .ask("security", "own-thing", "own-thing", "https://example.org/own", Shape::Manual)
    .unwrap();
  store.settle(support::account(), &[]).unwrap();
  let alone = support::running(&ground, 0);

  let (status, said) = removed(&base, support::ACCOUNT).await;
  assert_eq!(status, StatusCode::OK, "{said}");

  let head = Some(Owner::Account(50));
  assert_eq!(owner_of_category(&ground, "it"), head);
  assert_eq!(owner_of_category(&ground, "economy"), head);
  assert_eq!(owner_of_category(&ground, "security"), None);
  let moved: Vec<i64> = store.held_by(50).unwrap().items.iter().map(|item| item.id).collect();
  assert_eq!(moved, vec![kept.id], "the item of the private category, {}, goes to nobody", private.id);
  assert!(store.held_by(support::ACCOUNT).unwrap().items.is_empty());
  assert_eq!(store.research_run(alone).unwrap().owner, None);
  assert!(store.recipients("security").unwrap().is_empty());
  assert_eq!(store.recipients("economy").unwrap().len(), 1, "the new owner's room is told");
  assert!(ground.world.lock().unwrap().holds("user:50", "owner", "research/category:it"));
}

#[tokio::test]
async fn a_room_the_removal_left_empty_shows_nobody_and_a_chat_of_several_does() {
  let (ground, base) = served().await;
  company(&ground, &[50]);
  {
    let mut world = ground.world.lock().unwrap();
    world.rooms.insert(31, Vec::new());
    world.rooms.insert(32, Vec::new());
    world.chats.insert(32, 3);
  }
  let store = &ground.app.store;
  store.add_recipient("it", RecipientKind::Room, Some(31), None, "added").unwrap();
  store.add_recipient("economy", RecipientKind::Room, Some(32), None, "added").unwrap();

  let (status, said) = removed(&base, support::ACCOUNT).await;
  assert_eq!(status, StatusCode::OK, "{said}");

  assert_eq!(owner_of_category(&ground, "it"), None);
  assert_eq!(owner_of_category(&ground, "economy"), Some(Owner::Account(50)));
}

#[tokio::test]
async fn a_removal_with_no_head_succeeds_and_one_unanswered_changes_nothing() {
  let (ground, base) = served().await;
  company(&ground, &[support::ACCOUNT]);
  ground.world.lock().unwrap().accounts_down = true;
  let (status, said) = removed(&base, support::ACCOUNT).await;
  assert_eq!(status, StatusCode::BAD_GATEWAY, "{said}");
  assert_eq!(owner_of_category(&ground, "it"), Some(support::account()));

  ground.world.lock().unwrap().accounts_down = false;
  let (status, said) = removed(&base, support::ACCOUNT).await;
  assert_eq!(status, StatusCode::OK, "{said}");
  assert_eq!(said["removed"]["categories"], 3);
  assert_eq!(owner_of_category(&ground, "it"), None);
}

#[tokio::test]
async fn an_owner_the_account_service_does_not_hold_is_asked_once_and_the_rest_are_written() {
  let ground = support::unowned(|_| {}).await;
  ground.world.lock().unwrap().gone.insert(99);
  ground.app.store.settle(Owner::Account(99), &["economy".into()]).unwrap();
  ground.app.store.settle(support::account(), &["it".into()]).unwrap();
  let asked = || ground.asked_path("accounts", "PUT", "/relations").len();

  assert_eq!(research_server::relations::write_owed(&ground.app).await, 1);
  let first = asked();
  assert_eq!(research_server::relations::write_owed(&ground.app).await, 0);
  assert_eq!(asked(), first);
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
      ("/research-runs", json!({"key": "search", "query": "Q"})),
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
