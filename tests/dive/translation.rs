//! The Korean side: translated in parts as the slots allow, halved or asked again where it fails, and drawn
//! into the same page.

use super::*;

#[tokio::test]
async fn the_translator_is_asked_no_more_at_once_than_its_slots_and_the_rest_wait_their_turn_here() {
  let ground = support::ground(|s| s.translation.parts_out_total = 3).await;
  let mut asked = tokio::task::JoinSet::new();
  for n in 0..9 {
    let app = ground.app.clone();
    asked.spawn(async move {
      app
        .peers
        .translate("Korean", &format!("Part {n} of a page."), (&note("Thing-7B"), &[]))
        .await
    });
  }
  let mut answered = 0;
  while let Some(done) = asked.join_next().await {
    done.unwrap().expect("every translation is answered in its turn");
    answered += 1;
  }

  assert_eq!(answered, 9);
  assert_eq!(translations(&ground).len(), 9, "each one asked once");
  assert_eq!(
    ground.world.lock().unwrap().translating_most,
    3,
    "never more out with agency at once than the translator's slots"
  );
}

#[tokio::test]
async fn a_note_the_translator_answers_as_text_never_reaches_the_page() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().leaking = true;

  settle(&ground).await;

  let rewrites = ground.rewrites(501);
  assert_eq!(rewrites[0]["title"], format!("{KO}Report 501").as_str());
  let html = rewrites[0]["html"].as_str().unwrap();
  assert!(!html.contains("Note: "), "the note was taken out");
  let order = orders(&ground)[0]["said"]["order"].as_str().unwrap().to_string();
  assert!(!order.contains("Note: "), "{order}");
}

#[tokio::test]
async fn a_part_the_translator_finds_too_large_or_cuts_short_is_halved_and_asked_again() {
  for too_large in [true, false] {
    let ground = support::ground(|s| s.translation.part_chars = 400).await;
    support::first_recipients(&ground.app).await;
    let item = ground
      .app
      .store
      .ask("it", "example.org/h", "H", "https://example.org/h", Shape::Investigation)
      .unwrap();
    let content = format!("## {}\n\n{}\n", answer_heading(), prose(150));
    file(&ground, 1, 60, content.clone());
    {
      let mut world = ground.world.lock().unwrap();
      let limit = if too_large { &mut world.too_large_over } else { &mut world.cut_over };
      *limit = Some(200);
    }

    settle(&ground).await;

    let asks = translations(&ground);
    let texts: Vec<&str> = asks.iter().map(|a| a["text"].as_str().unwrap()).collect();
    let part = format!("# Report 60\n\n{}", english_body(60, &content));
    let whole = texts.iter().position(|t| *t == sent(&part)).expect("the part was asked whole first");
    let kept = ground.app.store.rendering(60).unwrap().expect("the Korean side is kept");
    assert_eq!(format!("# {}\n\n{}", kept.title, kept.body), korean_of(&part).trim_end());
    assert_eq!(ground.app.store.item(item.id).unwrap().languages, ["ko", "en"]);
    if too_large {
      let taken: Vec<&str> = texts[whole + 1..]
        .iter()
        .copied()
        .filter(|t| t.chars().count() <= 200 && !t.contains("The answer is short and plain"))
        .collect();
      assert!(taken.len() >= 2, "{taken:#?}");
      assert_eq!(taken.join("\n\n"), sent(&part), "the halves are the part's pieces, in order");
      let html = ground.rewrites(60)[0]["html"].as_str().unwrap().to_string();
      assert!(html.contains(&format!("{KO}Report 60</h1>")));
    } else {
      assert!(texts.len() > whole + 1, "the part's pieces were asked again: {texts:#?}");
      assert!(kept.body.trim_end().ends_with('.'), "the Korean side is whole: {}", kept.body);
    }
  }
}

#[tokio::test]
async fn a_description_that_is_the_item_s_name_stands_untranslated_on_the_korean_side() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let name = "example-lab/Example-Model-7B";
  ground
    .app
    .store
    .ask("it", "example.org/model", name, "https://example.org/model", Shape::Manual)
    .unwrap();
  ground.world.lock().unwrap().filed.insert(
    1,
    Filed {
      id: 70,
      title: "Report 70".into(),
      description: name.into(),
      content: manual_document(),
    },
  );

  settle(&ground).await;

  assert!(translations(&ground).iter().all(|a| a["text"] != name), "the name is never translated");
  let kept = ground.app.store.rendering(70).unwrap().expect("the Korean side is kept");
  assert_eq!(kept.description.as_deref(), Some(name));
}

#[tokio::test]
async fn a_korean_side_no_road_carries_holds_the_report_until_a_retry_draws_it_into_the_same_page() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().translation_answers.push_back(503);
  let report = words::report();

  settle(&ground).await;

  assert!(orders(&ground).is_empty(), "nobody is told while the Korean side is pending");
  let pending = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (pending.state, pending.languages.clone()),
    (ItemState::Finishing, vec!["en".to_string()])
  );
  assert_eq!(
    pending.pending,
    ["korean", "check"],
    "its narration was made, and its check waits for the Korean side"
  );
  let state = page_of(&ground, item.id);
  assert_eq!(state.translation_tries, 1);
  assert!(state.retry_at.is_some());
  assert!(
    ground.rewrites(501).iter().all(|page| page["labels"]["languages"] == "en"),
    "the English page stands alone"
  );
  let filed = logged(&ground, "filed");
  assert!(filed.iter().any(|text| text.starts_with("The Korean side is pending:")), "{filed:?}");
  assert!(filed.iter().any(|text| text.contains("lacks the Korean side")), "{filed:?}");

  settle(&ground).await;

  assert_eq!(run_ids(&ground).len(), 1, "the run is not asked again");
  assert_eq!(ground.run_documents().len(), 1, "no second document is filed");
  let rewrites = ground.rewrites(501);
  assert!(!rewrites.is_empty(), "the same document is drawn again");
  assert_eq!(rewrites.last().unwrap()["labels"]["languages"], "ko,en");
  let told = orders(&ground);
  assert_eq!(told.len(), 1, "the report is told once its page is whole");
  assert_eq!(told[0]["kind"], format!("research-report:{}", item.id));
  let order = told[0]["said"]["order"].as_str().unwrap();
  assert!(
    order.starts_with(&format!("{KO}Report 501 — {KO}It is a thing. https://share.example/d501")),
    "{order}"
  );
  assert_eq!(order.matches("https://").count(), 1, "one link: {order}");
  assert!(order.contains(&report.fit), "a fit item's report keeps what acts on it: {order}");
  let rendered = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (rendered.state, rendered.languages.clone()),
    (ItemState::Fit, vec!["ko".to_string(), "en".to_string()])
  );
  assert!(rendered.pending.is_empty());
  let state = page_of(&ground, item.id);
  assert_eq!((state.translation_tries, state.retry_at), (2, None));
  let reports = ground.app.store.reports(item.id).unwrap();
  assert_eq!(reports, [("room:7".to_string(), "report".to_string(), "sent".to_string())]);

  settle(&ground).await;
  assert_eq!(orders(&ground).len(), 1, "a report is told once");
}

#[tokio::test]
async fn a_korean_side_failing_past_the_retries_is_still_asked_on_every_retry_wait() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 1;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/n", "N", "https://example.org/n", Shape::Investigation)
    .unwrap();
  file(&ground, 1, 70, format!("# N\n\n## {}\n\nIt is a thing.\n", answer_heading()));
  ground.world.lock().unwrap().translation_answers.extend([503, 503, 503, 503, 503, 503]);

  for _ in 0..3 {
    settle(&ground).await;
  }

  assert_eq!(
    translations(&ground).len(),
    6,
    "the first try and every retry, past `retries`, each with the script"
  );
  let state = page_of(&ground, item.id);
  assert_eq!(state.translation_tries, 3);
  assert!(state.retry_at.is_some(), "it is not given up");
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (waiting.state, waiting.languages.clone()),
    (ItemState::Finishing, vec!["en".to_string()])
  );
  assert!(ground.rewrites(70).iter().all(|page| page["labels"]["languages"] == "en"));

  settle(&ground).await;

  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (told.state, told.languages.clone()),
    (ItemState::Reported, vec!["ko".to_string(), "en".to_string()])
  );
  assert_eq!(ground.rewrites(70).last().unwrap()["labels"]["languages"], "ko,en");
  assert_eq!(orders(&ground).len(), 2, "the report, and the notice that the narration kept failing");
}

#[tokio::test(start_paused = true)]
async fn a_translation_answered_past_ten_minutes_is_waited_on_with_no_clock() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().translation_wait_ms = 700_000;
  let asked = tokio::time::Instant::now();
  let text =
    translate_part(&ground.app.peers, "Korean", ("", "A part whose card is granted late."), "", "Thing-7B")
      .await
      .unwrap();
  assert_eq!(text, translated("A part whose card is granted late."));
  assert!(
    asked.elapsed() >= std::time::Duration::from_secs(700),
    "the slow translation was waited on to its answer"
  );
  assert_eq!(translations(&ground).len(), 1, "one ask, never cut and asked again");
}

#[tokio::test]
async fn a_translation_part_that_fails_is_asked_again_alone_and_the_parts_had_are_kept() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.translation.part_chars = 400;
    s.translation.parts_out = 1;
  })
  .await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  let content = long_manual(300);
  file(&ground, 1, 501, content.clone());
  let parts = cut(&format!("# Report 501\n\n{}", english_body(501, &content)), 400);
  assert_eq!(parts.len(), 3);
  ground.world.lock().unwrap().translation_answers.extend([200, 200, 503]);

  settle(&ground).await;

  let first: Vec<String> =
    translations(&ground).iter().map(|a| a["text"].as_str().unwrap().to_string()).collect();
  let first: Vec<String> =
    first.into_iter().filter(|t| !t.contains("The answer is short and plain")).collect();
  assert_eq!(first, ["It is a thing. It does more.".to_string(), sent(&parts[0]), sent(&parts[1])]);
  assert!(orders(&ground).is_empty());

  settle(&ground).await;

  let again: Vec<String> = translations(&ground)[3..]
    .iter()
    .map(|a| a["text"].as_str().unwrap().to_string())
    .filter(|text| !text.contains("The answer is short and plain"))
    .collect();
  assert_eq!(again, [sent(&parts[1]), sent(&parts[2])], "only what it lacked is asked again");
  let korean = ground.app.store.rendering(501).unwrap().unwrap();
  assert!(korean.body.contains(korean_of(&parts[1]).trim()), "{}", korean.body);
  assert_eq!(orders(&ground).len(), 1);
}

/// A manual whose sections hold prose, and a section between them holding a table written without the row
/// under its head, its cells citing the sources.
fn manual_with_a_table() -> String {
  let w = &words::document().manual[0];
  format!(
    "# Thing-7B\n\n## 7. {}\n\n- {} n3, n9\n\n{}\n\n## Rivals\n\n| Route | Public code |\n| ERF | none found \
     [1] |\n| Duo | yes, github.com/s-sahoo/duo [2] |\n\n## 9. {}\n\n- re-measure\n\n{}\n\nSOURCE [1]: \
     https://example.org/erf :: the authors' text\nSOURCE [2]: https://example.org/duo :: its code\n",
    w.heading,
    w.label,
    prose(300),
    w.plan_heading,
    prose(300)
  )
}

#[tokio::test]
async fn a_table_with_citations_is_sent_cell_by_cell_and_stands_as_a_table_on_both_sides() {
  let ground = support::ground(|s| s.translation.part_chars = 400).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_with_a_table());

  settle(&ground).await;

  let asks = translations(&ground);
  assert!(
    asks.iter().all(|a| !a["text"].as_str().unwrap().contains('|')),
    "no pipe is sent: {asks:#?}"
  );
  assert!(
    asks.iter().any(|a| a["text"]
      .as_str()
      .unwrap()
      .split("\n\n")
      .any(|p| p == "yes, github.com/s-sahoo/duo")),
    "a cell is a piece of its own, its mark kept out"
  );
  let html = ground.rewrites(501).last().unwrap()["html"].as_str().unwrap().to_string();
  for side in ["ko", "en"] {
    let article = &html[html.find(&format!("<article data-language=\"{side}\"")).unwrap()..];
    let article = &article[..article.find("</article>").unwrap()];
    assert!(
      article.contains("<table>") && !article.contains("<p>|"),
      "{side} holds the table: {article}"
    );
    let cell = &article[article.find("github.com/s-sahoo/duo").unwrap()..];
    let cell = &cell[..cell.find("</td>").unwrap()];
    assert!(
      cell.contains(&format!("href=\"#{side}-source-2\"")),
      "{side}'s cell cites its source: {cell}"
    );
  }
  assert_eq!(orders(&ground).len(), 1);
}

#[tokio::test]
async fn pieces_the_translator_answers_in_another_number_are_halved_and_asked_again() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().merging = true;

  settle(&ground).await;

  let part = format!("# Report 501\n\n{}", english_body(501, &manual_document()));
  let texts: Vec<String> =
    translations(&ground).iter().map(|a| a["text"].as_str().unwrap().to_string()).collect();
  let whole = texts.iter().position(|t| *t == sent(&part)).expect("the part was asked whole first");
  assert!(texts.len() > whole + 2, "its pieces were halved and asked again: {texts:#?}");
  let kept = ground.app.store.rendering(501).unwrap().expect("the Korean side is kept");
  assert_eq!(format!("# {}\n\n{}", kept.title, kept.body), korean_of(&part).trim_end());
}

#[tokio::test]
async fn a_filed_korean_side_that_does_not_agree_is_drawn_until_only_its_broken_part_is_had_again() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.translation.part_chars = 400;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_with_a_table());
  settle(&ground).await;
  assert_eq!(orders(&ground).len(), 1);

  // A Korean side translated before its structure was kept: its parts not held, and a row of its table lost.
  let had = ground.app.store.rendering(501).unwrap().unwrap();
  let row = had.body.lines().find(|line| line.contains("Duo")).unwrap().to_string();
  let broken = Rendering {
    body: had.body.replace(&format!("{row}\n"), ""),
    ..had.clone()
  };
  ground.app.store.keep_rendering(501, &broken).unwrap();
  let db = rusqlite::Connection::open(ground.app.settings.store_dir().join("research.db")).unwrap();
  db.execute("delete from translated_parts", []).unwrap();
  let asked = translations(&ground).len();

  assert_eq!(redraw_filed(&ground.app).await, 1);

  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(waiting.languages, ["ko", "en"]);
  assert!(waiting.pending.contains(&"korean".to_string()), "{:?}", waiting.pending);
  let drawn = ground.rewrites(501).last().unwrap().clone();
  assert_eq!(drawn["labels"]["languages"], "ko,en", "the side held stays on the page");
  assert!(drawn["html"].as_str().unwrap().contains("<article data-language=\"ko\""));
  let pending = drawn["labels"]["pending"].as_str().unwrap_or_default();
  assert!(
    pending.split(',').any(|lacks| lacks == "korean"),
    "its labels say it lacks it: {pending}"
  );
  let english = english_body(501, &manual_with_a_table());
  let parts = cut(&format!("# Report 501\n\n{english}"), 400);
  assert!(parts.len() >= 3, "{parts:#?}");
  for part in &parts {
    let kept = ground.app.store.translated_part(501, part).unwrap();
    assert_eq!(kept.is_none(), part.contains("Duo"), "only the broken part takes no Korean: {part}");
  }
  assert_eq!(translations(&ground).len(), asked, "nothing is asked as the page is drawn again");

  settle(&ground).await;

  let again: Vec<String> = translations(&ground)[asked..]
    .iter()
    .map(|a| a["text"].as_str().unwrap().to_string())
    .collect();
  let broken_parts: Vec<String> = parts.iter().filter(|p| p.contains("Duo")).map(|p| sent(p)).collect();
  assert_eq!(again, broken_parts, "only the part that did not agree is asked again");
  let mended = ground.app.store.rendering(501).unwrap().unwrap();
  assert!(mended.body.contains(&row), "{}", mended.body);
  let item = ground.app.store.item(item.id).unwrap();
  assert_eq!(item.languages, ["ko", "en"]);
  assert!(!item.pending.contains(&"korean".to_string()));
  assert_eq!(orders(&ground).len(), 1, "the report is not told again");
}

/// A manual whose table of twenty rows is longer than one part.
fn manual_with_a_long_table() -> String {
  let rows: String = (1..=20).map(|n| format!("| Route {n} | yes, its code is out |\n")).collect();
  let w = &words::document().manual[0];
  format!(
    "# Thing-7B\n\n## 7. {}\n\n- {} n3, n9\n\n## Rivals\n\n| Route | Public code |\n|---|---|\n{rows}\n## 9. \
     {}\n\n- re-measure\n",
    w.heading, w.label, w.plan_heading
  )
}

/// A ground whose page of `content` is whole, document 501, its parts cut at 400 characters.
async fn whole_page(content: String) -> Ground {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.translation.part_chars = 400;
  })
  .await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, content);
  settle(&ground).await;
  ground
}

#[tokio::test]
async fn a_korean_side_whose_table_was_cut_between_parts_is_still_taken_when_the_page_is_drawn_again() {
  let content = manual_with_a_long_table();
  let ground = whole_page(content.clone()).await;
  let parts = cut(&format!("# Report 501\n\n{}", english_body(501, &content)), 400);
  assert!(parts.iter().any(|part| part.starts_with("| Route ")), "the table is cut: {parts:#?}");
  let had = ground.app.store.rendering(501).unwrap().unwrap();
  let asked = translations(&ground).len();

  assert_eq!(redraw_filed(&ground.app).await, 0, "the page is left as it stands");
  settle(&ground).await;

  assert_eq!(translations(&ground).len(), asked, "nothing is translated again");
  assert_eq!(ground.app.store.rendering(501).unwrap().unwrap(), had);
}

/// Every page set since the first `from` holds both sides.
fn assert_korean_stayed(ground: &Ground, from: usize) {
  let pages = ground.rewrites(501);
  assert!(pages.len() > from);
  for page in &pages[from..] {
    assert_eq!(page["labels"]["languages"], "ko,en");
    assert!(page["html"].as_str().unwrap().contains("<article data-language=\"ko\""));
  }
}

#[tokio::test]
async fn a_korean_side_kept_with_a_row_too_many_is_mended_from_its_parts_with_nothing_asked() {
  let content = manual_with_a_long_table();
  let ground = whole_page(content.clone()).await;
  let had = ground.app.store.rendering(501).unwrap().unwrap();
  let mut old = had.clone();
  for part in cut(&format!("# Report 501\n\n{}", english_body(501, &content)), 400) {
    if !part.starts_with("| Route ") {
      continue;
    }
    let kept = ground.app.store.translated_part(501, &part).unwrap().unwrap();
    let with_row = kept.replacen('\n', "\n| --- | --- |\n", 1);
    old.body = old.body.replace(kept.trim(), with_row.trim());
    ground.app.store.keep_translated_part(501, &part, &with_row).unwrap();
  }
  assert_ne!(old, had);
  ground.app.store.keep_rendering(501, &old).unwrap();
  let (asked, pages) = (translations(&ground).len(), ground.rewrites(501).len());

  assert_eq!(redraw_filed(&ground.app).await, 1);
  settle(&ground).await;

  assert_eq!(translations(&ground).len(), asked, "nothing is translated again");
  assert_eq!(ground.app.store.rendering(501).unwrap().unwrap(), had);
  assert_korean_stayed(&ground, pages);
  assert_eq!(redraw_filed(&ground.app).await, 0);
}

#[tokio::test]
async fn a_korean_side_whose_new_translation_fails_keeps_the_old_one_until_a_retry_has_it() {
  let ground = whole_page(manual_with_a_table()).await;
  let had = ground.app.store.rendering(501).unwrap().unwrap();
  let row = had.body.lines().find(|line| line.contains("Duo")).unwrap().to_string();
  let broken = Rendering {
    body: had.body.replace(&format!("{row}\n"), ""),
    ..had.clone()
  };
  ground.app.store.keep_rendering(501, &broken).unwrap();
  let db = rusqlite::Connection::open(ground.app.settings.store_dir().join("research.db")).unwrap();
  db.execute("delete from translated_parts", []).unwrap();
  let pages = ground.rewrites(501).len();
  assert_eq!(redraw_filed(&ground.app).await, 1);
  ground.world.lock().unwrap().translation_answers.push_back(503);

  settle(&ground).await;

  assert_eq!(ground.app.store.rendering(501).unwrap().unwrap(), broken);
  let state = ground.app.store.page_state(501).unwrap();
  assert!(state.pending.contains(&"korean".to_string()), "{:?}", state.pending);

  settle(&ground).await;

  assert!(ground.app.store.rendering(501).unwrap().unwrap().body.contains(&row));
  assert!(ground.app.store.page_state(501).unwrap().pending.is_empty());
  assert_korean_stayed(&ground, pages);
}

#[tokio::test]
async fn a_korean_side_whose_parts_agree_and_whole_does_not_is_left_alone_and_said_once() {
  let head = format!("| {}| {}|", "Route ".repeat(20), "Public code ".repeat(10));
  let row = format!("| {}| {}|\n", "the first route ".repeat(3), "its code is out ".repeat(3));
  let w = &words::document().manual[0];
  let content = format!(
    "# Thing-7B\n\n## 7. {}\n\n- {} n3, n9\n\n## Rivals\n\n{head}\n{row}{row}\n## 9. {}\n\n- re-measure\n",
    w.heading, w.label, w.plan_heading
  );
  let ground = whole_page(content.clone()).await;
  let text = format!("# Report 501\n\n{}", english_body(501, &content));
  let parts = cut(&text, 400);
  assert!(parts.iter().any(|part| part.trim_end().ends_with(head.as_str())), "{parts:#?}");
  let had = ground.app.store.rendering(501).unwrap().unwrap();
  assert!(!agrees(&text, &format!("# {}\n\n{}", had.title, had.body)));
  let asked = translations(&ground).len();

  for _ in 0..2 {
    assert_eq!(redraw_filed(&ground.app).await, 0);
    settle(&ground).await;
  }

  assert_eq!(translations(&ground).len(), asked, "nothing is translated again");
  assert_eq!(ground.app.store.rendering(501).unwrap().unwrap(), had);
  let said: Vec<String> = logged(&ground, "filed")
    .into_iter()
    .filter(|line| line.starts_with("Document 501's Korean side does not agree"))
    .collect();
  assert_eq!(said.len(), 1, "{said:#?}");
  assert!(said[0].contains("under the heading \"Rivals\""), "{said:?}");
}
