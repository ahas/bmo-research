//! The research runner against stand-in agency, documents, receiver and tool host servers (`docs/runner.md`,
//! `docs/api.md`, 「research runs」 and 「research settings」): this file holds what its modules share, each module
//! one part of a run's life.

use crate::support;
use crate::support::running;
use crate::support::{closed, seed_preset, served, until};

use std::time::Duration;

use bmo_research_client::*;
use reqwest::StatusCode;
use research_server::App;
use research_server::document::draw;
use research_server::mindmap;
use research_server::peers::turn_key;
use research_server::runner::{
  Filing, PageAsk, Reviewer, Swept, finish_told, launch, node_order, reviewer, written,
};
use research_server::store::{NewResearchRun, Store, TurnEnd, now_ms};
use research_server::words;
use serde_json::{Value, json};

mod answers;
mod fills;
mod maps;
mod narration;
mod pictures;
mod restarts;
mod review;
mod roads;
mod settings;
mod stops;
mod turns;

async fn raw(base: &str, method: reqwest::Method, path: &str, body: Value) -> (StatusCode, Value) {
  let answer = reqwest::Client::new()
    .request(method, format!("{base}{path}"))
    .bearer_auth("test-token")
    .header("Owner-Key", support::ACCOUNT.to_string())
    .json(&body)
    .send()
    .await
    .unwrap();
  let status = answer.status();
  (status, answer.json().await.unwrap_or_default())
}

fn sessions(ground: &support::Ground) -> Vec<Value> {
  ground
    .asked_path("agency", "POST", "/sessions")
    .into_iter()
    .filter(|a| a.path == "/sessions")
    .map(|a| a.body)
    .collect()
}

/// The run once it has closed and its log says `kind` with `words` in its text.
async fn closed_saying(ground: &support::Ground, run: i64, kind: &str, words: &str) -> ResearchRunView {
  for _ in 0..1500 {
    let row = ground.app.store.research_run(run).unwrap();
    let said = ground
      .app
      .store
      .research_log(run)
      .unwrap()
      .iter()
      .any(|l| l.kind == kind && l.text.contains(words));
    if row.state == ResearchRunState::Closed && said {
      return row.view();
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  panic!("research run {run} did not close saying {words}");
}

/// A role whose first agent follows its asker on a road of its own, whose second names no road, and whose third
/// keeps to its own road; and a supervisor holding one road of its own.
fn asker_world(ground: &support::Ground) {
  let mut world = ground.world.lock().unwrap();
  world.agents = Some(json!([
    {"name": "seat-01", "provider": "registered", "model": "slot-model", "enabled": true, "followsAsker": true},
    {"name": "seat-02", "enabled": true},
    {"name": "seat-03", "provider": "deepseek", "model": "deepseek-flash", "enabled": true},
  ]));
  world
    .supervisor_roads
    .insert("sup-a".into(), vec![json!({"provider": "registered", "model": "flash-next"})]);
}

/// A result holding a shown section per node, then one per name no preset node marks.
fn mapped_result(nodes: &[&str], others: &[&str]) -> String {
  let marked = nodes.iter().map(|key| (format!("SECTION: About {key}\nNODE: {key}\n"), *key));
  let free = others.iter().map(|name| (format!("SECTION: {name}\n"), *name));
  let sections: String = marked
    .chain(free)
    .map(|(head, part)| {
      let part = part.replace(' ', "-");
      format!(
        "{head}IMAGE: https://example.org/{part}.jpg :: {part}\nSOURCE [1]: https://example.org/1 :: the \
         answer\nIt says so [1].\n\n"
      )
    })
    .collect();
  format!(
    "ANSWERED: yes :: the run\nTITLE: Thing-7B\nTOPIC: What it is\n\nVERDICT:\nIt serves.\n\n{sections}\
     UNCONFIRMED:\n1. Nothing.\nSOURCE [1]: https://example.org/1 :: the answer\n"
  )
}

const USUAL: [&str; 6] =
  ["maker-claims", "maker-figures", "verification", "community", "capabilities", "purpose"];

/// The same result with a shown section standing for each node of the `product` map, so a test of the review or
/// the fill is held to what it is about and not to the nodes the map still lacks.
fn with_map(result: String) -> String {
  let sections: Vec<String> = USUAL
    .iter()
    .map(|key| {
      format!(
        "SECTION: About {key}\nNODE: {key}\nIMAGE: https://example.org/{key}.jpg :: {key}\nSOURCE [1]: \
         https://example.org/1 :: the answer\nIt says so [1].\n\n"
      )
    })
    .collect();
  mindmap::with_sections(&result, &sections.join("\n"))
}

fn basic_ask() -> ResearchRunAsk {
  ResearchRunAsk {
    key: "search".into(),
    query: "Which engine serves Thing-7B fastest?".into(),
    ..ResearchRunAsk::default()
  }
}

fn review_sessions(ground: &support::Ground) -> Vec<Value> {
  sessions(ground)
    .into_iter()
    .filter(|s| {
      s["systemPrompt"]
        .as_str()
        .unwrap_or_default()
        .contains("SKILL bmo-research-kinds (sections: The shape of the body)")
    })
    .collect()
}

/// A room's result with one section that shows nothing and says nowhere where it looked.
fn unshown_result(run: i64) -> String {
  with_map(format!(
    "ANSWERED: yes :: the run\nTITLE: Research {run}\nTOPIC: What run {run} found\n\nVERDICT:\nRun {run} \
     answered.\n\nSECTION: History\nIt began in 2019 [1].\nSOURCE [1]: https://example.org/{run} :: the \
     answer\n\nUNCONFIRMED:\n1. Nothing.\n"
  ))
}
