//! The deep dive against stand-in agency, artifact, receiver, voice and tool host servers (`docs/api.md`, 「The
//! deep dive」, 「The page」 and 「The notices」), with the bodies each unit is asked with: this file holds what its
//! modules share, each module one part of the dive. The filed documents are composed from the English words
//! `prompts/document.toml` holds, so these files hold none of them.

use crate::support;

use bmo_research_client::{
  CategoryChange, Item, ItemState, NewStackRow, Owner, PresetPut, RecipientKind, ResearchRunState, Running,
  Shape,
};
use research_server::App;
use research_server::dive::{VOICE_MOST_CHARACTERS, redraw_filed, speakable, take_up, tick};
use research_server::document::{draw, page_body};
use research_server::runner::narration_script;
use research_server::store::{Asked, NewResearchRun, PageState, Parent, Store, now_ms};
use research_server::translation::{Rendering, cut, narration_note, note, translate_part};
use research_server::words;
use serde_json::Value;
use support::{Filed, Ground, KO, korean_of, result_text, sent, settle, spoken, translated, until};

mod briefs;
mod continuing;
mod failures;
mod filing;
mod narration;
mod notices;
mod page_check;
mod redrawing;
mod topics;
mod translation;

fn manual_document() -> String {
  let w = &words::document().manual[0];
  format!(
    "# Thing-7B\n\n## 7. {}\n\n- {} n3, n9\n\n## 9. {}\n\n- re-measure\n",
    w.heading, w.label, w.plan_heading
  )
}

/// The script a result's narration says.
const SCRIPT: &str = "Thing-7B is a small model. It fits one card, and its maker's figures hold.";

/// A document with the narration's script after it.
fn narrated(content: String) -> String {
  format!("{content}\nLISTEN:\n{SCRIPT}\n")
}

/// A heading of the investigation's sections.
fn answer_heading() -> String {
  words::document().sections.investigation[0].clone()
}

/// The page's English body as the run drew it, for a document filed by `file`.
fn english_body(id: i64, content: &str) -> String {
  let result = result_text(&Filed {
    id,
    title: format!("Report {id}"),
    description: "It is a thing. It does more.".into(),
    content: content.to_string(),
  });
  let drawn = draw(&result, words::search_document("en"));
  page_body(&drawn, &format!("Report {id}"), &words::document().opening.manual)
}

/// Prose of at least `size` characters, in sentences.
fn prose(size: usize) -> String {
  let mut text = String::new();
  while text.chars().count() < size {
    text.push_str("The maker measured it on its own cards. ");
  }
  text.trim_end().to_string()
}

/// A manual whose two sections each hold `size` characters of prose beside the fit and the plan.
fn long_manual(size: usize) -> String {
  let w = &words::document().manual[0];
  format!(
    "# Thing-7B\n\n## 7. {}\n\n- {} n3, n9\n\n{}\n\n## 9. {}\n\n- re-measure\n\n{}\n",
    w.heading,
    w.label,
    prose(size),
    w.plan_heading,
    prose(size)
  )
}

/// The translation asks agency was handed, in the order they were asked.
fn translations(ground: &Ground) -> Vec<Value> {
  ground
    .asked_path("agency", "POST", "/translation-runs")
    .into_iter()
    .map(|a| a.body)
    .collect()
}

fn file(ground: &Ground, run: i64, id: i64, content: String) {
  ground.world.lock().unwrap().filed.insert(
    run,
    Filed {
      id,
      title: format!("Report {id}"),
      description: "It is a thing. It does more.".into(),
      content,
    },
  );
}

/// An item of `category` reported with a filed document, the earlier report an investigation compares with.
fn reported(ground: &Ground, category: &str, key: &str, name: &str, document: i64, title: &str) -> i64 {
  let item = ground
    .app
    .store
    .ask(category, key, name, &format!("https://example.org/{key}"), Shape::Investigation)
    .unwrap();
  let (run, _) = ground.app.store.start_try(category, &[item.id]).unwrap().unwrap();
  let filed = research_server::store::Filed {
    document_id: document,
    title: title.into(),
    share_url: format!("https://share.example/d{document}"),
    ..Default::default()
  };
  assert!(ground.app.store.file(item.id, &filed).unwrap());
  assert!(ground.app.store.finished(item.id, document).unwrap());
  ground.app.store.end_run(run, "closed", Some("answered"), None).unwrap();
  item.id
}

/// How the page of an item's document stands.
fn page_of(ground: &Ground, item: i64) -> PageState {
  let document = ground.app.store.item(item).unwrap().document_id.expect("the item holds a document");
  ground.app.store.page_state(document).unwrap()
}

fn orders(ground: &Ground) -> Vec<Value> {
  ground
    .asked_path("receiver", "POST", "/instructions")
    .into_iter()
    .map(|a| a.body)
    .collect()
}

/// The research runs the ledger holds, by id: how many runs the daemon asked, whatever became of them.
fn run_ids(ground: &support::Ground) -> Vec<i64> {
  (1..=60).filter(|id| ground.app.store.research_run(*id).is_ok()).collect()
}

/// The lines the first run's log holds under `kind`.
fn logged(ground: &Ground, kind: &str) -> Vec<String> {
  ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .into_iter()
    .filter(|line| line.kind == kind)
    .map(|line| line.text)
    .collect()
}

/// A daemon started over the same store and stand-ins, as after a restart.
fn restarted(ground: &Ground) -> std::sync::Arc<App> {
  let settings = (*ground.app.settings).clone();
  let store = Store::open(&settings.store_dir()).unwrap();
  App::new(settings, store, "test-token".into()).unwrap()
}

/// The tail of a manual: its plan's continuation alone, with no head and no answer.
fn tail_only() -> String {
  let w = &words::document().manual[0];
  format!(
    "SECTION: {} (continued)\nStage 2, the quality path.\n{}\n",
    w.plan_heading,
    support::OPENING_PICTURES
  )
}
