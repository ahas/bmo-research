//! A call under a unit's own key (`docs/api.md`, 「Who calls」): the account service's word on the key, the owner
//! it acts for and what the unit's own design (`relations.toml`) gives it, over the stand-in answering
//! `POST /callers/check` from that design. The daemon's token stands as it did.

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::support::{self, ACCOUNT, Ground, Owned};

const KEYS: [(&str, &str); 9] = [
  ("key-project", "service:project"),
  ("key-half", "service:half"),
  ("key-web", "service:web"),
  ("key-agency", "service:agency"),
  ("key-paint", "service:paint"),
  ("key-explorer", "service:explorer"),
  ("key-testbed", "service:testbed"),
  ("key-other", "service:other"),
  ("key-acting", "service:acting"),
];

async fn served() -> (Ground, String) {
  let ground = support::ground(|_| {}).await;
  {
    let mut world = ground.world.lock().unwrap();
    world.keys = KEYS.iter().map(|(key, unit)| ((*key).to_owned(), (*unit).to_owned())).collect();
    world.relate("service:acting", "act_for", "research/user:*");
  }
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  (ground, base)
}

async fn asked(
  base: &str,
  method: Method,
  path: &str,
  bearer: &str,
  owner: Option<(&str, i64)>,
  body: Option<Value>,
) -> (StatusCode, Value) {
  let mut request = reqwest::Client::new().request(method, format!("{base}{path}")).bearer_auth(bearer);
  if let Some((header, id)) = owner {
    request = request.header(header, id.to_string());
  }
  if let Some(body) = body {
    request = request.json(&body);
  }
  let answer = request.send().await.unwrap();
  let status = answer.status();
  (status, answer.json().await.unwrap_or_default())
}

async fn read(base: &str, path: &str, bearer: &str, owner: Option<(&str, i64)>) -> (StatusCode, Value) {
  asked(base, Method::GET, path, bearer, owner, None).await
}

#[tokio::test]
async fn a_unit_with_its_line_reads_for_the_person_and_the_unit_it_acts_for() {
  let (_ground, base) = served().await;
  let person = Some(("Owner-Key", ACCOUNT));

  for key in ["key-web", "key-agency", "key-paint"] {
    let (status, page) = read(&base, "/categories", key, person).await;
    assert_eq!(status, StatusCode::OK, "{key}: {page}");
    assert_eq!(page["items"].as_array().map(Vec::len), Some(3), "{key}: {page}");
  }
  for key in ["key-web", "key-agency"] {
    assert_eq!(
      read(&base, "/categories", key, Some(("Owner-Unit", 5))).await.0,
      StatusCode::OK,
      "{key}"
    );
  }
  // What the person reaches of one thing is still judged on that thing.
  let (status, page) = read(&base, "/categories", "key-web", Some(("Owner-Key", 999))).await;
  assert_eq!((status, page["items"].as_array().map(Vec::len)), (StatusCode::OK, Some(0)), "{page}");
}

#[tokio::test]
async fn a_key_with_no_line_naming_no_owner_or_unknown_is_refused() {
  let (_ground, base) = served().await;
  let person = Some(("Owner-Key", ACCOUNT));

  // A unit that may act for people and holds no line of its own is refused as one that holds nothing.
  for key in ["key-acting", "key-other", "key-testbed", "key-explorer", "key-unknown"] {
    let (status, refusal) = read(&base, "/categories", key, person).await;
    assert_eq!((status, refusal["code"].as_str()), (StatusCode::FORBIDDEN, Some("forbidden")), "{key}");
  }
  for key in ["key-web", "key-agency"] {
    assert_eq!(read(&base, "/categories", key, None).await.0, StatusCode::FORBIDDEN, "{key}");
  }
  // Paint may act for people and for no organisation unit.
  assert_eq!(
    read(&base, "/categories", "key-paint", Some(("Owner-Unit", 5))).await.0,
    StatusCode::FORBIDDEN
  );
}

#[tokio::test]
async fn health_and_a_branch_open_to_the_unit_holding_their_line() {
  let (_ground, base) = served().await;

  for (key, expected) in [
    ("key-testbed", StatusCode::OK),
    ("key-web", StatusCode::FORBIDDEN),
    ("test-token", StatusCode::OK),
  ] {
    assert_eq!(read(&base, "/health", key, None).await.0, expected, "{key}");
  }
  let branch = json!({ "token": "none", "run": 1, "angle": "a side" });
  let opened = asked(&base, Method::POST, "/branches", "key-explorer", None, Some(branch.clone())).await;
  assert_eq!(opened.0, StatusCode::NOT_FOUND, "the door lets it in and no run stands: {}", opened.1);
  let refused = asked(&base, Method::POST, "/branches", "key-web", None, Some(branch)).await;
  assert_eq!(refused.0, StatusCode::FORBIDDEN, "{}", refused.1);
}

#[tokio::test]
async fn a_key_is_refused_where_the_account_service_answers_no_check() {
  let (ground, base) = served().await;
  ground.world.lock().unwrap().accounts_down = true;

  let (status, refusal) = read(&base, "/health", "key-testbed", None).await;
  assert_eq!((status, refusal["code"].as_str()), (StatusCode::BAD_GATEWAY, Some("upstream-failed")));
  assert_eq!(read(&base, "/health", "test-token", None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn an_owner_s_presets_open_to_the_unit_holding_their_line_and_a_run_with_them_asks_both() {
  let (ground, base) = served().await;
  let person = Some(("Owner-Key", ACCOUNT));
  let put =
    json!({ "map": { "nodes": [{ "key": "power", "ko": "name", "en": "Name", "holds": "Held." }] } });

  // No person is named: the line alone opens an owner's presets.
  let made = asked(
    &base,
    Method::PUT,
    "/owned-presets/group%3A1/gpu",
    "key-project",
    None,
    Some(put.clone()),
  )
  .await;
  assert_eq!(made.0, StatusCode::OK, "{}", made.1);
  assert_eq!(read(&base, "/owned-presets/group%3A1", "key-project", None).await.0, StatusCode::OK);
  // A screens' line opens to a person only what an owner record gives them, and none stands here.
  support::keep_key(&ground.root);
  for (key, listing) in [
    ("key-web", StatusCode::NOT_FOUND),
    ("key-agency", StatusCode::NOT_FOUND),
    ("key-paint", StatusCode::NOT_FOUND),
    ("key-other", StatusCode::FORBIDDEN),
  ] {
    let listed = read(&base, "/owned-presets/group%3A1", key, person).await;
    assert_eq!(listed.0, listing, "{key}");
    let kept = asked(&base, Method::DELETE, "/owned-presets/group%3A1", key, person, None).await;
    assert_eq!(kept.0, StatusCode::FORBIDDEN, "{key}");
  }

  let run = json!({ "key": "search", "query": " " });
  let path = "/owned-presets/group%3A1/research-runs";
  let post = |key: &'static str, owner| asked(&base, Method::POST, path, key, owner, Some(run.clone()));
  assert_eq!(post("key-project", None).await.0, StatusCode::FORBIDDEN);
  assert_eq!(post("key-project", person).await.0, StatusCode::BAD_REQUEST, "the door lets it in");
  assert_eq!(post("key-web", person).await.0, StatusCode::NOT_FOUND, "judged by the record alone");
  {
    let mut world = ground.world.lock().unwrap();
    world.relate("service:half", "editor", "research/owned:*");
  }
  assert_eq!(post("key-half", person).await.0, StatusCode::FORBIDDEN, "no line on the screens");
}

/// Owner records giving the ground's account each access, an archived one and a deleted one beside them.
fn owners(ground: &Ground) {
  support::keep_key(&ground.root);
  let mut world = ground.world.lock().unwrap();
  for (label, access, archived, deleted) in [
    ("group:read", Some("read"), false, false),
    ("group:edit", Some("edit"), false, false),
    ("group:archived", Some("owner"), true, false),
    ("group:others", None, false, false),
    ("group:gone", Some("owner"), false, true),
  ] {
    let record = Owned {
      room: Some("70".into()),
      archived,
      deleted,
      revision: 1,
      people: access.map(|access| (ACCOUNT, access)).into_iter().collect(),
    };
    world.owners.insert(label.to_owned(), record);
  }
}

#[tokio::test]
async fn a_person_reaches_an_owner_s_presets_as_far_as_its_record_gives_whichever_bearer_carries_them() {
  let (ground, base) = served().await;
  owners(&ground);
  let person = Some(("Owner-Key", ACCOUNT));
  let put =
    json!({ "map": { "nodes": [{ "key": "power", "ko": "name", "en": "Name", "holds": "Held." }] } });

  // The console's key, and the daemon's token the console tries where its key is refused.
  for key in ["key-web", "test-token"] {
    for (label, listed, saved) in [
      ("group:read", StatusCode::OK, StatusCode::FORBIDDEN),
      ("group:edit", StatusCode::OK, StatusCode::OK),
      ("group:archived", StatusCode::OK, StatusCode::FORBIDDEN),
      ("group:others", StatusCode::NOT_FOUND, StatusCode::NOT_FOUND),
      ("group:gone", StatusCode::NOT_FOUND, StatusCode::NOT_FOUND),
      ("group:never", StatusCode::NOT_FOUND, StatusCode::NOT_FOUND),
    ] {
      let path = format!("/owned-presets/{}", label.replace(':', "%3A"));
      assert_eq!(read(&base, &path, key, person).await.0, listed, "{key} {label}");
      let kept = asked(&base, Method::PUT, &format!("{path}/gpu"), key, person, Some(put.clone())).await;
      assert_eq!(kept.0, saved, "{key} {label}: {}", kept.1);
    }
    let path = "/owned-presets/group%3Aedit";
    let rooms = asked(&base, Method::PATCH, path, key, person, Some(json!({ "rooms": [1] }))).await;
    assert_eq!(rooms.0, StatusCode::FORBIDDEN, "{key}");
    assert_eq!(
      asked(&base, Method::DELETE, path, key, person, None).await.0,
      StatusCode::FORBIDDEN,
      "{key}"
    );
  }
  assert!(ground.app.store.owned_presets("group:read").unwrap().is_empty());

  let said = async |method: Method, path: &str, key: &str, person: bool| {
    let mut request = reqwest::Client::new()
      .request(method, format!("{base}{path}"))
      .bearer_auth(key)
      .header("Owner-Role", "administrator")
      .json(&put);
    if person {
      request = request.header("Owner-Key", ACCOUNT);
    }
    request.send().await.unwrap().status()
  };
  // A login with no account says its role alone, and reaches nothing under either bearer.
  for key in ["key-web", "test-token"] {
    let status = said(Method::GET, "/owned-presets/group%3Aedit", key, false).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{key}");
  }
  // An administrator reads an owner whose record names them nowhere, and changes nothing of it.
  let others = "/owned-presets/group%3Aothers";
  assert_eq!(said(Method::GET, others, "key-web", true).await, StatusCode::OK);
  let kept = format!("{others}/gpu");
  assert_eq!(said(Method::PUT, &kept, "key-web", true).await, StatusCode::FORBIDDEN);
  assert_eq!(said(Method::GET, others, "key-agency", true).await, StatusCode::NOT_FOUND, "no console");

  ground.world.lock().unwrap().accounts_down = true;
  let down = read(&base, "/owned-presets/group%3Aedit", "test-token", person).await;
  assert_eq!(down.0, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn the_bundle_and_its_manifest_open_to_the_console_alone() {
  let folder = support::scratch();
  for (file, text) in [
    ("layer.json", r#"{"layer":"1.1.0-0.nightly.20261223"}"#),
    ("bundle.js", "export default {}"),
    ("bundle.css", ""),
    ("words.json", r#"{"en":{}}"#),
  ] {
    std::fs::write(folder.join(file), text).unwrap();
  }
  let ground = support::ground(|settings| settings.console_folder = folder.display().to_string()).await;
  ground.world.lock().unwrap().keys =
    KEYS.iter().map(|(key, unit)| ((*key).to_owned(), (*unit).to_owned())).collect();
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;

  let (status, manifest) = read(&base, "/console-manifest", "key-web", None).await;
  assert_eq!(status, StatusCode::OK, "{manifest}");
  assert_eq!(manifest["apiPrefix"], "/");
  assert_eq!(manifest["screenPath"], "/research");
  let module = manifest["bundle"].as_str().unwrap().to_owned();
  let fetched = async |path: &str, key: &str| {
    reqwest::Client::new()
      .get(format!("{base}{path}"))
      .bearer_auth(key)
      .header("Owner-Role", "member")
      .header("Owner-Key", ACCOUNT)
      .send()
      .await
      .unwrap()
      .status()
  };
  assert_eq!(fetched(&module, "key-web").await, StatusCode::OK);
  for key in ["key-agency", "key-project", "key-unknown"] {
    assert_eq!(fetched("/console-manifest", key).await, StatusCode::UNAUTHORIZED, "{key}");
    assert_eq!(fetched(&module, key).await, StatusCode::UNAUTHORIZED, "{key}");
  }
}

// A call as a console relays it for a login: the role said beside the person.
async fn screen(
  base: &str,
  method: Method,
  path: &str,
  bearer: &str,
  person: i64,
  body: Option<Value>,
) -> (StatusCode, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("{base}{path}"))
    .bearer_auth(bearer)
    .header("Owner-Key", person.to_string())
    .header("Owner-Role", "member");
  if let Some(body) = body {
    request = request.json(&body);
  }
  let answer = request.send().await.unwrap();
  let status = answer.status();
  (status, answer.json().await.unwrap_or_default())
}

#[tokio::test]
async fn a_screen_s_call_changes_only_what_its_person_may_and_reaches_only_what_the_screens_call() {
  let (ground, base) = served().await;
  let (_, page) = read(&base, "/categories", "key-web", Some(("Owner-Key", ACCOUNT))).await;
  let name = page["items"][0]["name"].as_str().unwrap().to_owned();
  assert_ne!(page["items"][0]["shape"], "topic");
  let category = format!("/categories/{name}");

  // A person holding nothing changes nothing.
  let settings = json!({ "hostIntervalMs": 5 });
  let (status, refusal) =
    screen(&base, Method::PUT, "/research-settings", "key-web", 999, Some(settings)).await;
  assert_eq!(status, StatusCode::NOT_FOUND, "{refusal}");
  let stopped = json!({ "state": "stopped", "categoryName": name });
  let (status, refusal) = screen(&base, Method::PATCH, "/state", "key-web", 999, Some(stopped)).await;
  assert_eq!(status, StatusCode::NOT_FOUND, "{refusal}");

  // Under the console's key or the old token, the person's own call reaches no route and no category a screen
  // does not.
  for key in ["key-web", "test-token"] {
    let run = json!({ "question": "a question" });
    let (status, refusal) = screen(&base, Method::POST, "/research-runs", key, ACCOUNT, Some(run)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{key}: {refusal}");
    assert_eq!(
      screen(&base, Method::GET, "/stack", key, ACCOUNT, None).await.0,
      StatusCode::FORBIDDEN,
      "{key}"
    );
    let brief = json!({ "name": "other", "purpose": "p", "shape": "brief", "cadenceMinutes": 60 });
    let (status, refusal) = screen(&base, Method::POST, "/categories", key, ACCOUNT, Some(brief)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{key}: {refusal}");
    let change = json!({ "purpose": "changed" });
    let (status, refusal) = screen(&base, Method::PATCH, &category, key, ACCOUNT, Some(change)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{key}: {refusal}");
    let (status, refusal) = screen(&base, Method::DELETE, &category, key, ACCOUNT, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{key}: {refusal}");
  }
  assert!(ground.app.store.category(&name).is_ok());
  // A unit's call, saying no role, is as it was.
  assert_eq!(
    read(&base, "/stack", "key-agency", Some(("Owner-Key", ACCOUNT))).await.0,
    StatusCode::OK
  );
  assert_eq!(read(&base, "/stack", "test-token", None).await.0, StatusCode::OK);
}
