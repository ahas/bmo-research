//! The calls made out under the unit's own key (`docs/api.md`, 「Calls this unit makes」): the key first and,
//! where the peer refuses it, the same request once more as it was made before there was one; and the tool's
//! calls under the agency's key.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use research_server::tool_host::ToolHost;
use serde_json::{Value, json};

use crate::support;

/// The call a stand-in was asked: its method and path, its bearer and the key beside it.
type Call = (String, Option<String>, Option<String>);

#[derive(Clone)]
struct Recorder {
  asked: Arc<Mutex<Vec<Call>>>,
  /// The bearers answered 401, and `caller-key` for a call carrying one answered 403.
  refuses: &'static [&'static str],
}

async fn record(State(peer): State<Recorder>, method: Method, uri: Uri, headers: HeaderMap) -> Response {
  let word = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
  let bearer = word("authorization").map(|value| value.trim_start_matches("Bearer ").to_owned());
  let key = word("caller-key");
  peer
    .asked
    .lock()
    .unwrap()
    .push((format!("{method} {}", uri.path()), bearer.clone(), key.clone()));

  if bearer.as_deref().is_some_and(|bearer| peer.refuses.contains(&bearer)) {
    return (StatusCode::UNAUTHORIZED, axum::Json(json!({"code": "unauthorized", "error": "no"})))
      .into_response();
  }
  if key.is_some() && peer.refuses.contains(&"caller-key") {
    return (StatusCode::FORBIDDEN, axum::Json(json!({"code": "forbidden", "error": "no"})))
      .into_response();
  }
  let answer: Value = json!({"roles": [], "allowed": [true], "items": [{"name": "web_search", "listing": {"line": "- web_search", "order": 1}}], "more": false});
  axum::Json(answer).into_response()
}

fn recorder(refuses: &'static [&'static str]) -> (Router, Arc<Mutex<Vec<Call>>>) {
  let asked = Arc::new(Mutex::new(Vec::new()));
  let peer = Recorder {
    asked: asked.clone(),
    refuses,
  };

  (Router::new().fallback(record).with_state(peer), asked)
}

fn call(path: &str, bearer: Option<&str>, key: Option<&str>) -> Call {
  (path.to_owned(), bearer.map(str::to_owned), key.map(str::to_owned))
}

#[tokio::test]
async fn a_peer_is_asked_under_the_key_and_once_under_its_token_where_refused() {
  let cases: [(&'static [&'static str], &[&str], bool); 3] = [
    (&[], &["key-research"], true),
    (&["key-research"], &["key-research", "agency-test"], true),
    (&["key-research", "agency-test"], &["key-research", "agency-test"], false),
  ];
  for (refuses, bearers, answered) in cases {
    let ground = support::ground(|_| {}).await;
    let (router, asked) = recorder(refuses);
    let base = support::serve(router).await;
    let port = base.rsplit_once(':').unwrap().1;
    std::fs::write(
      ground.root.join("env/agency.env"),
      format!("AGENCY_CONTROL_PORT={port}\nAGENCY_CONTROL_TOKEN=agency-test\n"),
    )
    .unwrap();

    assert_eq!(ground.app.peers.roles().await.is_ok(), answered, "{refuses:?}");
    let expected: Vec<Call> = bearers.iter().map(|bearer| call("GET /roles", Some(bearer), None)).collect();
    assert_eq!(*asked.lock().unwrap(), expected, "{refuses:?}");
  }
}

#[tokio::test]
async fn the_account_service_takes_the_key_beside_the_token_and_is_asked_once_without_where_refused() {
  for refused in [false, true] {
    let ground = support::ground(|_| {}).await;
    let (router, asked) = recorder(if refused { &["caller-key"] } else { &[] });
    let base = support::serve(router).await;
    std::fs::write(
      ground.root.join("env/web.toml"),
      format!("[server]\nlisten = \"{}\"\ntoken = \"web-test\"\n", base.trim_start_matches("http://")),
    )
    .unwrap();

    ground.app.peers.relation_checks(&[json!({})]).await.unwrap();
    let path = "POST /relations/checks";
    let mut expected = vec![call(path, Some("web-test"), Some("key-research"))];
    if refused {
      expected.push(call(path, Some("web-test"), None));
    }
    assert_eq!(*asked.lock().unwrap(), expected);
  }
}

#[tokio::test]
async fn a_peer_with_no_token_is_asked_again_with_no_credential() {
  let (router, asked) = recorder(&["key-research"]);
  let base = support::serve(router).await;
  let ground = support::ground(|_| {}).await;
  std::fs::write(ground.root.join("env/gate.toml"), format!("address = \"{base}\"\n")).unwrap();

  let _ = ground.app.peers.english_reading("one").await;
  let path = "POST /translations";
  assert_eq!(*asked.lock().unwrap(), [call(path, Some("key-research"), None), call(path, None, None)]);
}

#[tokio::test]
async fn a_slot_s_filler_is_asked_once_under_the_key_where_it_refuses() {
  let (router, asked) = recorder(&["key-research"]);
  let base = support::serve(router).await;
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().fill("agency/cards", &base);

  assert!(ground.app.peers.give_back_demand(4).await.is_err());
  assert_eq!(*asked.lock().unwrap(), [call("DELETE /demands/4", Some("key-research"), None)]);
}

#[tokio::test]
async fn the_tool_host_takes_the_key_or_the_issuer_token() {
  let cases: [(&'static [&'static str], &[&str]); 2] =
    [(&[], &["key-research"]), (&["key-research"], &["key-research", support::ISSUER])];
  for (refuses, bearers) in cases {
    let socket = support::scratch().join("host.sock");
    let (router, asked) = recorder(refuses);
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let ground =
      support::ground(|settings| settings.tool_host.socket = socket.to_string_lossy().into_owned()).await;

    ToolHost::new(&ground.app.settings).listing("web").await.unwrap();
    let expected: Vec<Call> = bearers
      .iter()
      .map(|bearer| call("GET /namespaces/web/tools", Some(bearer), None))
      .collect();
    assert_eq!(*asked.lock().unwrap(), expected, "{refuses:?}");
  }
}

#[tokio::test]
async fn the_tool_calls_under_the_agencys_key_and_under_the_daemons_token_where_it_is_refused() {
  for (key, known) in [("key-agency", true), ("key-unknown", false)] {
    let ground = support::ground(|_| {}).await;
    if known {
      ground.world.lock().unwrap().keys.insert(key.to_owned(), "service:agency".to_owned());
    }
    let base = support::serve(research_server::routes::router(ground.app.clone())).await;
    let root = ground.root.clone();
    std::fs::create_dir_all(root.join("research")).unwrap();
    std::fs::create_dir_all(root.join("env/identity")).unwrap();
    let listen = base.trim_start_matches("http://");
    std::fs::write(root.join("research/settings.toml"), format!("listen = \"{listen}\"\n")).unwrap();
    std::fs::write(root.join("env/research.token"), "test-token\n").unwrap();
    std::fs::write(root.join("env/identity/agency.token"), format!("{key}\n")).unwrap();

    let answer = research_tool::answer(json!({
      "protocol": 1,
      "kind": "call",
      "entry": "research/queue",
      "arguments": {},
      "session": {
        "holderName": "a-chat-agent",
        "ownerAccount": support::ACCOUNT,
        "namespaces": ["research"],
        "capabilities": ["research.ask"],
        "variables": { "BMO_DATA_DIR": root.to_string_lossy() },
        "labels": {},
      },
      "callback": null,
    }))
    .await;

    assert_eq!(answer["isError"], false, "{key}: {answer}");
    let checked = ground.asked_path("accounts", "POST", "/callers/check");
    assert!(checked.iter().any(|asked| asked.body["key"] == key), "{key}: {checked:?}");
  }
}
