//! What a slot nothing fills takes away (`docs/api.md`, 「Calls this unit makes」): its own feature and nothing
//! else, with no call made and no failure counted.

use std::time::Duration;

use bmo_research_client::{CalendarTarget, CategoryShape, ItemState, NewCategory, ResearchRunAsk, Shape};
use research_server::dive::tick;
use research_server::engine::holds;
use research_server::retired::drop_settings;

use crate::support::{self, Filed, Ground, settle, until};

// The deep dive's result: a document with a narration script and one dated event.
fn file(ground: &Ground, run: i64) {
  let words = research_server::words::document();
  let event = &words.events[0];
  let content = format!(
    "# AI events\n\n## {}\n\nWhat was found.\n\n| {} | {} | {} | {} | {} |\n|---|---|---|---|---|\n\
     | Summit A | 2026-11-20 | | Hall 1 | [page](https://example.org/a) |\n\nLISTEN:\nOne line.\n",
    words.sections.investigation[0], event.title, event.start, event.end, event.place, event.source
  );
  let filed = Filed {
    id: 300 + run,
    title: "Report".into(),
    description: "It is a thing.".into(),
    content,
  };
  ground.world.lock().unwrap().filed.insert(run, filed);
}

fn ask(ground: &Ground) -> i64 {
  let key = "example.org/a";
  let address = format!("https://{key}");
  ground.app.store.ask("it", key, "a", &address, Shape::Investigation).unwrap().id
}

fn unfill(ground: &Ground, slot: &str) {
  ground.world.lock().unwrap().fillers.remove(slot);
}

#[tokio::test]
async fn a_research_reaches_its_document_with_nothing_to_write_to_grant_or_speak() {
  let ground = support::ground(|_| {}).await;
  for slot in ["common/agenda", "agency/cards", "receiver/speech"] {
    unfill(&ground, slot);
  }
  let topic = NewCategory {
    name: "ai-events".into(),
    purpose: "AI events".into(),
    shape: CategoryShape::Topic,
    cadence_minutes: None,
    gather_minutes: Some(30),
    provider: None,
    model: None,
    instruction: Some("Find meetups.".into()),
    calendar: Some(CalendarTarget {
      realm: "mine".into(),
      calendar_id: "work".into(),
    }),
    preset: None,
  };
  ground.app.store.add_category(&topic, support::account()).unwrap();
  support::first_recipients(&ground.app).await;
  file(&ground, 1);

  settle(&ground).await;

  let page = ground.app.store.page_state(301).unwrap();
  assert!(page.pending.is_empty(), "{:?}", page.pending);
  for unit in ["agenda", "cards", "speech"] {
    assert!(ground.asked(unit).is_empty(), "{unit} was asked");
  }
}

#[tokio::test]
async fn a_run_waiting_for_its_card_goes_on_once_nothing_grants_cards() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().cards_busy = true;
  let item = ask(&ground);
  file(&ground, 1);
  let carried = tick(&ground.app).await;
  until("the hold", || holds(&ground.app).first().is_some_and(|hold| hold.demand_id.is_some())).await;

  unfill(&ground, "agency/cards");
  for handle in carried {
    tokio::time::timeout(Duration::from_secs(20), handle).await.unwrap().unwrap();
  }

  assert!(holds(&ground.app).is_empty());
  assert_eq!(ground.app.store.item(item).unwrap().state, ItemState::Reported);
}

#[tokio::test]
async fn with_nothing_filing_documents_no_research_is_taken_and_the_queue_waits() {
  let ground = support::ground(|_| {}).await;
  unfill(&ground, "common/documents");
  let item = ask(&ground);

  settle(&ground).await;
  let ask = ResearchRunAsk {
    key: "search".into(),
    query: "Q".into(),
    ..ResearchRunAsk::default()
  };
  let refused = research_server::runner::launch(
    ground.app.clone(),
    ask,
    research_server::runner::Filing::Room,
    None,
    None,
  )
  .await;

  assert!(matches!(refused, Err(research_server::runner::Refused::Unavailable(_))));
  assert!(ground.app.store.research_run(1).is_err(), "no run was opened");
  let waiting = ground.app.store.item(item).unwrap();
  assert_eq!((waiting.state, waiting.tries), (ItemState::Waiting, 0));
  assert!(ground.asked("documents").is_empty() && ground.asked("agency").is_empty());
}

#[tokio::test]
async fn a_key_the_release_dropped_is_taken_out_before_the_settings_are_read() {
  let file = support::scratch().join("settings.toml");
  let text =
    "listen = \"127.0.0.1:1\"\n[voice.settings]\nfile = \"a\"\n[engine]\naddress = \"x\"\npool = \"p\"\n";
  std::fs::write(&file, text).unwrap();
  let keys = ["voice.settings".to_owned(), "engine.address".to_owned(), "engine.token".to_owned()];
  assert!(research_server::config::Settings::read(text).is_err());

  assert_eq!(drop_settings(&file, &keys).unwrap(), ["voice.settings", "engine.address"]);
  let kept = std::fs::read_to_string(&file).unwrap();
  assert_eq!(research_server::config::Settings::read(&kept).unwrap().engine.pool, "p");
  assert_eq!(std::fs::read_to_string(file.with_extension("toml.before-drop")).unwrap(), text);
}
