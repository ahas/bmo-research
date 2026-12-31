//! What the unit declares to the account service: its own `relations.toml` read, the lines held to the unit's own
//! namespace and to the subjects a declaration may name, the declaration made under its key, asked again while the
//! account service fails and given up where it refuses (`docs/api.md`, 「Who calls」).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Json;
use axum::routing::put;
use research_server::App;
use research_server::config::Settings;
use research_server::declared::{declare, lines};
use research_server::store::Store;
use serde_json::{Value, json};

use crate::support;

#[test]
fn every_line_stands_in_the_units_own_namespace_with_a_subject_a_declaration_may_name() {
  let lines = lines().expect("relations.toml reads");

  assert!(!lines.is_empty());

  for line in &lines {
    // What it asks on another's object the account service judges (bmo-app-sdk's docs/attach.md).
    if !line.object.starts_with("research/") {
      assert_eq!(line.subject, "service:research", "{}", line.object);
      continue;
    }
    // A line opened to a slot names the slot's facet as its subject.
    if ["common/", "agency/", "receiver/", "approved:"]
      .iter()
      .any(|slot| line.subject.starts_with(slot))
    {
      continue;
    }
    let (namespace, rest) = line.object.split_once('/').expect("an object is <namespace>/<kind>:<id>");
    let (kind, id) = rest.split_once(':').expect("an object is <namespace>/<kind>:<id>");
    let subject = line.subject.as_str();
    let service = subject.strip_prefix("service:").is_some_and(|name| !name.is_empty());

    assert_eq!(namespace, "research", "{}", line.object);
    assert!(!line.why.trim().is_empty(), "{} has no why", line.object);
    assert!(service || ["public:anyone", "user:*", "system:root"].contains(&subject), "{subject}");

    if id == "*" {
      assert!(
        ["viewer", "editor", "member", "act_for"].contains(&line.relation.as_str()),
        "{}",
        line.object
      );
    }
    if line.relation == "act_for" {
      assert!(service && ["user", "unit"].contains(&kind) && id == "*", "{subject} {}", line.object);
    }
  }
}

/// Each declaration's bearer, `Caller-Key` and body.
type Declared = Arc<Mutex<Vec<(String, String, Value)>>>;

/// An account service answering each declaration with the next of `statuses`, and 200 past them.
async fn accounts(statuses: Vec<u16>) -> (String, Declared) {
  #[derive(Clone)]
  struct Accounts {
    statuses: Arc<Mutex<std::vec::IntoIter<u16>>>,
    declared: Declared,
  }
  async fn take(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
    Json(body): Json<Value>,
  ) -> (StatusCode, Json<Value>) {
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default();
    accounts.declared.lock().unwrap().push((
      header("authorization").to_owned(),
      header("caller-key").to_owned(),
      body,
    ));
    let status = accounts.statuses.lock().unwrap().next().unwrap_or(200);
    (StatusCode::from_u16(status).unwrap(), Json(json!({})))
  }
  let declared = Declared::default();
  let state = Accounts {
    statuses: Arc::new(Mutex::new(statuses.into_iter())),
    declared: declared.clone(),
  };
  let router = Router::new().route("/relations/designed", put(take)).with_state(state);
  (support::serve(router).await, declared)
}

/// The daemon over a data root whose `env/web.toml` names the account service at `address`.
fn app_over(address: &str) -> (Arc<App>, PathBuf) {
  let mut settings = Settings::read("").unwrap();
  settings.data_root = support::scratch();
  let root = settings.data_root.clone();
  let listen = address.trim_start_matches("http://");
  std::fs::write(
    root.join("env/web.toml"),
    format!("[server]\nlisten = \"{listen}\"\ntoken = \"web-test\"\n"),
  )
  .unwrap();
  let store = Store::open(&settings.store_dir()).unwrap();
  (App::new(settings, store, "test-token".into()).unwrap(), root)
}

fn keep_key(root: &std::path::Path) {
  std::fs::create_dir_all(root.join("env/identity")).unwrap();
  std::fs::write(root.join("env/identity/research.token"), "key-research\n").unwrap();
}

#[tokio::test]
async fn the_unit_declares_its_lines_under_its_key_asking_again_while_the_account_service_fails() {
  let (address, declared) = accounts(vec![503, 500]).await;
  let (app, root) = app_over(&address);
  keep_key(&root);

  declare(&app, Duration::ZERO).await.expect("the third ask is taken");

  let calls = declared.lock().unwrap().clone();
  assert_eq!(calls.len(), 3);
  assert_eq!((calls[2].0.as_str(), calls[2].1.as_str()), ("Bearer web-test", "key-research"));
  assert_eq!(calls[2].2["relations"].as_array().map(Vec::len), Some(lines().unwrap().len()));
}

#[tokio::test]
async fn a_refused_declaration_and_a_unit_with_no_key_ask_no_further() {
  let (address, declared) = accounts(vec![400]).await;
  let (app, root) = app_over(&address);

  assert!(declare(&app, Duration::ZERO).await.is_err_and(|why| why.contains("key")));
  assert!(declared.lock().unwrap().is_empty());

  keep_key(&root);

  assert!(declare(&app, Duration::ZERO).await.is_err_and(|why| why.contains("400")));
  assert_eq!(declared.lock().unwrap().len(), 1);
}

#[test]
fn a_removal_is_worded_in_every_language_of_the_console_bundle() {
  let words = research_server::attach::offer().words;
  for key in ["unit", "kind.categories", "kind.queue-items", "kind.research-runs", "kind.stack-rows"] {
    let said: Vec<&str> = words[&format!("removal.{key}")].keys().map(String::as_str).collect();
    assert_eq!(said, ["en", "ja", "ko", "zh-CN"], "{key}");
  }
}
