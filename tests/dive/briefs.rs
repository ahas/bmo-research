//! A brief's gathering with its facts: one run for its category's items of one owner, a brief cut short
//! gathered again at once, a failed one waiting its retry whole, and the categories taking turns.

use super::*;

#[tokio::test]
async fn a_brief_gathers_its_category_s_items_into_one_run_and_keeps_the_figures() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  let one = store
    .ask("economy", "example.org/e1", "E1", "https://example.org/e1", Shape::Brief)
    .unwrap();
  let two = store
    .ask("economy", "example.org/e2", "E2", "https://example.org/e2", Shape::Brief)
    .unwrap();
  file(&ground, 1, 300, brief_document());

  settle(&ground).await;

  assert_eq!(run_ids(&ground).len(), 1, "one run for the gathering");
  let first = ground.turns_named("research-1");
  let query = first[0]["prompt"].as_str().unwrap();
  assert!(query.contains("https://example.org/e1") && query.contains("https://example.org/e2"));
  for id in [one.id, two.id] {
    assert_eq!(store.item(id).unwrap().state, ItemState::Reported);
  }
  assert_eq!(orders(&ground).len(), 1, "the brief is told once");
  let facts = store.facts(None, None, 10).unwrap().items;
  assert_eq!(facts.len(), 1);
  assert_eq!(
    (facts[0].name.as_str(), facts[0].value.as_str(), facts[0].run_id, facts[0].document_id),
    ("index-a", "2,650.1", Some(1), Some(300))
  );
  assert_eq!(facts[0].source_address.as_deref(), Some("https://example.org/e1"));

  // The next gathering waits its gathering time.
  store
    .ask("economy", "example.org/e3", "E3", "https://example.org/e3", Shape::Brief)
    .unwrap();
  settle(&ground).await;
  assert_eq!(run_ids(&ground).len(), 1, "the next gathering has started no run yet");
}

// A gathering holds the items asked for its first item's owner alone, since its one document is filed for that
// owner; an item of another owner's waits for a gathering of its own (docs/api.md, 「categories」).
#[tokio::test]
async fn a_brief_gathers_the_items_of_its_first_item_s_owner_alone() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  let platform = store
    .ask("economy", "example.org/e1", "E1", "https://example.org/e1", Shape::Brief)
    .unwrap();
  let asked = Asked {
    owner: Some(Owner::Account(12)),
    because: None,
    parent: None,
  };
  let owned = store
    .ask_from("economy", "example.org/e2", "E2", "https://example.org/e2", Shape::Brief, &asked)
    .unwrap();
  file(&ground, 1, 300, brief_document());

  settle(&ground).await;

  let query = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_owned();
  assert!(
    query.contains("https://example.org/e1") && !query.contains("https://example.org/e2"),
    "{query}"
  );
  assert_eq!(store.item(platform.id).unwrap().state, ItemState::Reported);
  assert_eq!(store.item(owned.id).unwrap().state, ItemState::Waiting);
}

/// A brief document holding one figure.
fn brief_document() -> String {
  let w = &words::document().brief[0];
  format!(
    "# Brief\n\n## {}\n\n| {} | {} | {} | {} | {} |\n|---|---|---|---|---|\n| index-a | 2,650.1 | pt | 2026-10-29 | [page](https://example.org/e1) |\n",
    words::document().sections.brief[0],
    w.name,
    w.value,
    w.unit,
    w.as_of,
    w.source
  )
}

#[tokio::test]
async fn a_brief_cut_short_is_gathered_again_on_the_next_pass_uncounted() {
  let ground = support::ground(|s| s.retry_minutes = 60).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  let one = store
    .ask("economy", "example.org/e1", "E1", "https://example.org/e1", Shape::Brief)
    .unwrap();
  let two = store
    .ask("economy", "example.org/e2", "E2", "https://example.org/e2", Shape::Brief)
    .unwrap();
  ground.world.lock().unwrap().turns_lost.insert(1);
  file(&ground, 2, 300, brief_document());

  settle(&ground).await;
  assert_eq!(store.research_run(1).unwrap().outcome.as_deref(), Some("cut"));
  for id in [one.id, two.id] {
    let waiting = store.item(id).unwrap();
    assert_eq!((waiting.state, waiting.tries, waiting.retry_at), (ItemState::Waiting, 0, None));
    assert!(waiting.error.unwrap().contains("not counted"));
    assert!(waiting.error_at.is_some(), "the cut try's outcome is dated");
  }

  // The gathering time counts from a brief that was filed, so the cut one is gathered again at once.
  settle(&ground).await;
  for id in [one.id, two.id] {
    let reported = store.item(id).unwrap();
    assert_eq!(
      (reported.state, reported.tries, reported.error, reported.error_at),
      (ItemState::Reported, 1, None, None)
    );
  }
  let tries = store.runs(None, Some("economy"), None, 10).unwrap().items;
  let states: Vec<&str> = tries.iter().map(|r| r.state.as_str()).collect();
  assert_eq!(states, ["closed", "cut"]);

  // Once one is filed, the next gathering waits its gathering time.
  store
    .ask("economy", "example.org/e3", "E3", "https://example.org/e3", Shape::Brief)
    .unwrap();
  settle(&ground).await;
  assert_eq!(store.runs(None, Some("economy"), None, 10).unwrap().items.len(), 2);
}

#[tokio::test]
async fn a_brief_that_failed_waits_its_retry_whole_and_is_gathered_again_with_what_came_since() {
  let ground = support::ground(|s| s.retry_minutes = 60).await;
  let store = &ground.app.store;
  let one = store
    .ask("economy", "example.org/e1", "E1", "https://example.org/e1", Shape::Brief)
    .unwrap();
  let (run, _) = store.start_try("economy", &[one.id]).unwrap().unwrap();
  store
    .end_run(run, "failed", None, Some("the run closed with no document filed"))
    .unwrap();
  store
    .fail_try(run, "the run closed with no document filed", now_ms() + 60 * 60_000, false)
    .unwrap();
  let two = store
    .ask("economy", "example.org/e2", "E2", "https://example.org/e2", Shape::Brief)
    .unwrap();

  settle(&ground).await;
  assert!(run_ids(&ground).is_empty(), "the gathering waits for the failed item's retry");
  assert_eq!(store.item(two.id).unwrap().state, ItemState::Waiting);

  // Its retry due, both are gathered into one run.
  let conn = rusqlite::Connection::open(ground.app.settings.store_dir().join("research.db")).unwrap();
  conn.execute("update queue set retry_at = 0 where id = ?1", [one.id]).unwrap();
  drop(conn);
  file(&ground, 1, 300, brief_document());
  settle(&ground).await;
  assert_eq!(run_ids(&ground).len(), 1, "both are gathered into one run");
  let query = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(query.contains("https://example.org/e1") && query.contains("https://example.org/e2"));
}

#[tokio::test]
async fn the_categories_take_turns_and_one_s_priority_never_takes_another_s_turn() {
  let ground = support::ground(|_| {}).await;
  let store = &ground.app.store;
  store.set_running(&["it".into()], Running::Stopped).unwrap();
  let it = store.ask("it", "example.org/i", "I", "https://example.org/i", Shape::Manual).unwrap();
  settle(&ground).await;
  assert!(run_ids(&ground).is_empty(), "a stopped category asked no run");
  store.set_running(&support::category_names(store), Running::Running).unwrap();

  // `it` ran a try a moment ago and now holds an item moved to its front; security has not run at all.
  let (run, _) = store.start_try("it", &[it.id]).unwrap().unwrap();
  store.end_run(run, "refused", None, Some("earlier")).unwrap();
  store.fail_try(run, "earlier", 0, false).unwrap();
  let fronted = store.front(it.id).unwrap();
  let sec = store
    .ask("security", "example.org/s", "S", "https://example.org/s", Shape::Advisory)
    .unwrap();
  assert!(fronted.priority > store.item(sec.id).unwrap().priority);

  let handles = tick(&ground.app).await;
  assert_eq!(handles.len(), 1, "one run at a time");
  for handle in handles {
    handle.await.unwrap();
  }
  let first = &ground.turns_named("research-1")[0];
  assert!(
    first["prompt"].as_str().unwrap().contains("https://example.org/s"),
    "security's turn comes first"
  );
  assert_eq!(store.item(sec.id).unwrap().tries, 1);
  assert_eq!(store.item(it.id).unwrap().tries, 1, "it waits its turn");
}
