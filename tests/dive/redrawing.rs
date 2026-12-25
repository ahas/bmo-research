//! A filed page drawn again where the archive keeps it drawn otherwise, and a document gone from the archive.

use super::*;

#[tokio::test]
async fn a_filed_page_drawn_otherwise_is_drawn_again_and_one_drawn_alike_is_left_alone() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  let cited = manual_document().replacen(
    "- re-measure",
    "- re-measure [1]\nSOURCE [1]: https://example.org/card :: the card",
    1,
  );
  file(&ground, 1, 501, narrated(cited));
  settle(&ground).await;
  let drawn = ground.rewrites(501).last().expect("the page is drawn with its Korean side")["html"].clone();
  let html = drawn.as_str().unwrap().to_owned();
  assert!(html.contains("href=\"#en-source-1\""), "the page holds its footnotes: {html}");

  assert_eq!(redraw_filed(&ground.app).await, 0, "a page drawn alike is not set");
  let rewrites = ground.rewrites(501).len();
  let read = ground.asked_path("documents", "GET", "/documents/501/content");
  assert!(
    read.iter().any(|a| a.path.ends_with("?download=true")),
    "the page is read as the archive keeps it"
  );

  ground
    .world
    .lock()
    .unwrap()
    .kept_pages
    .insert(501, "<!doctype html>\n<p>drawn otherwise</p>\n".into());
  assert_eq!(redraw_filed(&ground.app).await, 1);
  let again = ground.rewrites(501);
  assert_eq!(again.len(), rewrites + 1, "the page drawn otherwise is set once");
  assert_eq!(again.last().unwrap()["html"], drawn, "as the page was drawn");
  assert_eq!(again.last().unwrap()["labels"]["languages"], "ko,en");

  let labelled = again.last().unwrap()["labels"].clone();
  let mut otherwise = labelled.clone();
  otherwise.as_object_mut().unwrap().remove("category");
  ground.world.lock().unwrap().kept_labels.insert(501, otherwise);
  assert_eq!(redraw_filed(&ground.app).await, 1, "a page whose labels differ is set");
  let labels = ground.rewrites(501).last().unwrap()["labels"].clone();
  assert_eq!((labels.clone(), labels["category"].as_str()), (labelled, Some("manual")));
  assert_eq!(redraw_filed(&ground.app).await, 0, "and left alone once they match");
}

#[tokio::test]
async fn a_page_whose_document_is_gone_is_closed_as_failed_and_never_drawn_again() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  settle(&ground).await;
  let told = ground.app.store.item(item.id).unwrap().state;
  ground.world.lock().unwrap().gone_documents.insert(501);

  assert_eq!(redraw_filed(&ground.app).await, 0);
  let kept = ground.app.store.item(item.id).unwrap();
  assert_eq!(kept.state, told, "an item whose report was told keeps its state");
  assert!(
    kept.error.as_deref().is_some_and(|e| e.contains("document 501 is gone")),
    "{:?}",
    kept.error
  );
  assert!(kept.pending.is_empty(), "a closed page lacks nothing");
  let filed = logged(&ground, "filed");
  assert!(filed.iter().any(|text| text.starts_with("The page was closed as failed")), "{filed:?}");
  let read = ground.asked_path("documents", "GET", "/documents/501").len();

  assert_eq!(redraw_filed(&ground.app).await, 0);
  assert_eq!(
    ground.asked_path("documents", "GET", "/documents/501").len(),
    read,
    "a closed page is not read again"
  );
  assert!(ground.app.store.filed_pages().unwrap().is_empty());
}

#[tokio::test]
async fn a_finishing_item_whose_document_is_gone_waits_for_a_try_of_its_own() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().translation_answers.push_back(503);
  settle(&ground).await;
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Finishing);
  ground.world.lock().unwrap().gone_documents.insert(501);
  // Its category stopped, so no place takes it again before it is looked at.
  ground.app.store.set_running(&["it".into()], Running::Stopped).unwrap();

  let started = tick(&ground.app).await;
  for handle in started {
    let _ = handle.await;
  }

  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(waiting.state, ItemState::Waiting, "nobody was told, so it is researched again");
  assert!(waiting.error.as_deref().is_some_and(|e| e.contains("document 501 is gone")));
  assert!(orders(&ground).is_empty(), "nobody is told of a page that is gone");
  assert!(ground.app.store.pages_due(i64::MAX).unwrap().is_empty(), "the page is not asked again");
}
