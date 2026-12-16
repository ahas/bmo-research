//! A question, a deep dive's question and a branch's angle reach the model in English (`docs/api.md`, 「Calls this
//! unit makes」, the gate): one written in another script is read into English by the gate before its turn is
//! sent, the question followed by the language it was asked in, while the run keeps the question as written.

use crate::support;
use crate::support::running;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use bmo_research_client::*;
use serde_json::{Value, json};

/// A question asked in Korean, and the English the stand-in gate reads every text as.
const KOREAN: &str = "\u{c0c8} \u{baa8}\u{b378}\u{c740} \u{c5bc}\u{b9c8}\u{c57c}?";
const ENGLISH: &str = "How much is the new model?";

/// The bodies the stand-in gate was asked with.
type Asked = Arc<Mutex<Vec<Value>>>;

async fn translations(State(asked): State<Asked>, Json(body): Json<Value>) -> Json<Value> {
  asked.lock().unwrap().push(body);
  Json(json!({ "readings": [{ "text": ENGLISH, "whole": true }] }))
}

/// The ground with a stand-in gate named in its own settings file under `env/`: the ground and what the gate is
/// asked.
async fn with_gate() -> (support::Ground, Asked) {
  let ground = support::ground(|_| {}).await;
  let asked = Asked::default();
  let gate =
    support::serve(Router::new().route("/translations", post(translations)).with_state(asked.clone()))
      .await;
  std::fs::write(
    ground.root.join("env/gate.toml"),
    format!("address = \"{gate}\"\ntoken_file = \"gate.token\"\n"),
  )
  .unwrap();
  std::fs::write(ground.root.join("env/gate.token"), "gate-test\n").unwrap();
  (ground, asked)
}

fn client(base: &str) -> ResearchClient {
  ResearchClient::new(base).with_token("test-token").for_owner(Some(support::account()))
}

/// The prompt of the first turn agency was sent under `name`, once it was sent.
async fn prompt_of(ground: &support::Ground, name: &str) -> String {
  for _ in 0..1500 {
    if let Some(turn) = ground.turns_named(name).first() {
      return turn["prompt"].as_str().unwrap_or_default().to_owned();
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  panic!("no turn named {name} was sent");
}

#[tokio::test]
async fn a_korean_question_reaches_the_model_in_english_and_the_run_keeps_it_as_asked() {
  let (ground, asked) = with_gate().await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let run = client(&base)
    .ask_research(&ResearchRunAsk {
      key: "search:basic".into(),
      query: KOREAN.into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let prompt = prompt_of(&ground, &format!("research-{}", run.run_id)).await;

  assert!(
    prompt.contains(&format!("{ENGLISH}\n\n(The question was asked in Korean.)")),
    "{prompt}"
  );
  assert!(!prompt.contains(KOREAN), "{prompt}");
  assert_eq!(*asked.lock().unwrap(), [json!({ "language": "en", "originals": [KOREAN] })]);
  assert_eq!(ground.app.store.research_run(run.run_id).unwrap().query, KOREAN);
}

#[tokio::test]
async fn an_english_question_asked_in_korean_carries_the_language_line() {
  let (ground, asked) = with_gate().await;
  let question = research_server::english::question(&ground.app.peers, ENGLISH, "the question", "ko").await;
  assert_eq!(question, format!("{ENGLISH}\n\n(The question was asked in Korean.)"));
  assert!(asked.lock().unwrap().is_empty(), "an English text asks no gate");
  let english = research_server::english::question(&ground.app.peers, ENGLISH, "the question", "en").await;
  assert_eq!(english, ENGLISH);
}

#[tokio::test]
async fn a_korean_angle_reaches_the_branch_in_english() {
  let (ground, asked) = with_gate().await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let run = running(&ground, 1);
  client(&base)
    .branch(&BranchAsk {
      run,
      angle: KOREAN.into(),
    })
    .await
    .unwrap();
  let prompt = prompt_of(&ground, &format!("research-{run}-branch-1")).await;

  assert!(prompt.contains(&format!("\n{ENGLISH}\n")), "{prompt}");
  assert!(!prompt.contains(KOREAN), "{prompt}");
  assert_eq!(asked.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_korean_name_asked_for_a_deep_dive_reaches_the_model_in_english() {
  let (ground, asked) = with_gate().await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", KOREAN, "https://example.org/thing", Shape::Manual)
    .unwrap();
  let _tries = research_server::dive::tick(&ground.app).await;
  let prompt = prompt_of(&ground, "research-1").await;

  assert!(prompt.contains(ENGLISH), "{prompt}");
  assert!(!prompt.contains(KOREAN), "{prompt}");
  assert!(!prompt.contains("The question was asked in"), "a page is written in English: {prompt}");
  assert_eq!(asked.lock().unwrap().len(), 1);
  assert!(
    ground.app.store.research_run(1).unwrap().query.contains(KOREAN),
    "the run keeps its question as asked"
  );
}
