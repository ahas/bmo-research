//! A result asked, read and filed, and its report told: a follow-up asked with the document it follows, a
//! result short of its shape or with no opening asked again whole and never filed short, a final answer in two
//! text blocks filed whole, and the one page with both languages and the pictures the report read.

use super::*;

/// A manual whose lab section carries a picture of the run screen, closed by the source it came from.
fn manual_with_picture() -> String {
  let w = &words::document().manual[0];
  format!(
    "# Thing-7B\n\n## 7. {}\n\n- {} n3, n9\n\nIMAGE: https://example.org/screen.png :: the run \
     screen\n\nSOURCE [1]: https://example.org/page :: the maker's page\n\n## 9. {}\n\n- re-measure\n",
    w.heading, w.label, w.plan_heading
  )
}

#[tokio::test]
async fn a_manual_is_asked_read_filed_and_told_with_what_the_owner_s_word_needs() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  for category in support::category_names(&ground.app.store) {
    support::name_road(&ground.app.store, &category, "", "");
  }
  file(&ground, 1, 501, manual_document());

  settle(&ground).await;

  assert!(
    ground.turns_named("research-1")[0].get("workKey").is_none(),
    "the turn's road is its session's"
  );
  let started = ground.asked_path("agency", "POST", "/sessions");
  let first = &started[0].body;
  assert_eq!(first["role"].as_str(), Some("voyager"));
  assert!(
    first["agent"].is_string() && first.get("provider").is_none() && first.get("model").is_none(),
    "a category naming no model has its run go out as an agent of the role: {first}"
  );
  assert!(first.get("slot").is_none(), "a deep dive's session names no slot");
  assert_eq!(started[0].body["labels"]["research"]["chat"], 0, "the run names no room");
  let query = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(query.contains("Thing-7B") && query.contains("https://example.org/thing"), "{query}");
  let run = ground.app.store.research_run(1).unwrap();
  assert_eq!(run.preset, None, "a category naming no preset has its deep dives mapped by none");
  assert_eq!(
    (run.outcome.as_deref(), run.document_id, run.tells),
    (Some("answered"), Some(501), false)
  );

  let filed = ground.run_documents();
  assert_eq!(filed.len(), 1, "one document");
  assert_eq!(
    (filed[0]["kind"].as_str(), filed[0]["title"].as_str()),
    (Some("page"), Some("Report 501"))
  );
  assert_eq!(filed[0]["labels"]["languages"], "en");
  assert_eq!(
    (filed[0]["labels"]["category"].as_str(), filed[0]["labels"]["pending"].as_str()),
    (Some("manual"), Some("korean")),
    "the page is filed under its item's shape, its Korean side pending"
  );
  assert!(filed[0]["html"].as_str().unwrap().contains(&words::document().manual[0].plan_heading));
  assert_eq!(ground.asked_path("documents", "GET", "/shares?documentId=501").len(), 1);
  let made = ground.asked_path("documents", "POST", "/shares");
  let english: Vec<_> = made.iter().filter(|a| a.body["documentId"] == 501).collect();
  assert_eq!(english.len(), 1, "the run's own link stands");
  assert!(english[0].body["expiresAt"].is_i64());

  let told = orders(&ground);
  assert_eq!(told.len(), 1);
  assert_eq!(told[0]["room"], 7);
  assert_eq!(told[0]["sort"], "notice");
  assert_eq!(told[0]["kind"], format!("research-report:{}", item.id));
  let order = told[0]["said"]["order"].as_str().unwrap();
  let report = words::report();
  for part in [
    "Report 501",
    "It is a thing.",
    "https://share.example/d501",
    report.fit.as_str(),
    "Thing-7B",
  ] {
    assert!(order.contains(part), "{part} missing from {order}");
  }
  assert!(!order.contains("It does more."), "only the first sentence is told");
  assert!(order.contains(&words::document().manual[0].plan_heading));
  assert!(told[0]["summary"].as_str().unwrap().contains("Thing-7B"));
  assert_eq!(
    research_server::reading::first_sentence(&report.fit),
    report.fit.trim(),
    "the fit line is the reading's data alone"
  );
  assert_eq!(
    order.lines().count(),
    4,
    "the notice carries its data alone, with no instruction sentence: {order}"
  );

  let filed = ground.app.store.item(item.id).unwrap();
  assert_eq!(filed.state, ItemState::Fit);
  assert_eq!(filed.run_id, Some(1));
  assert_eq!(filed.share_url.as_deref(), Some("https://share.example/d501"));
  let run = ground.app.store.runs(Some(item.id), None, None, 10).unwrap().items;
  assert_eq!((run[0].state.as_str(), run[0].outcome.as_deref()), ("closed", Some("answered")));
}

#[tokio::test]
async fn a_report_s_korean_side_is_drawn_into_the_same_page_with_a_switch_and_told_with_one_link() {
  let ground = support::ground(|s| {
    s.translation.part_chars = 400;
    s.translation.parts_out = 2;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  let content = long_manual(300);
  file(&ground, 1, 501, content.clone());

  settle(&ground).await;

  assert_eq!(ground.run_documents().len(), 1, "one document, not two");
  let text = format!("# Report 501\n\n{}", english_body(501, &content));
  let parts = cut(&text, 400);
  assert_eq!(parts.len(), 3, "the title's heading and two sections: {parts:#?}");
  let asks = translations(&ground);
  assert_eq!(asks.len(), 5, "the description, three parts and the narration's script");
  for ask in asks.iter().filter(|ask| !ask["text"].as_str().unwrap().contains("The answer is short")) {
    assert_eq!((ask["purpose"].as_str(), ask["language"].as_str()), (Some("document"), Some("Korean")));
    assert_eq!(ask["note"], note("Thing-7B").as_str());
    let terms = ask["terms"].as_array().expect("each part names its terms");
    assert_eq!(terms[0], serde_json::json!({"source": "Thing-7B"}), "the name is kept as written");
  }
  assert_eq!(asks[0]["text"], "It is a thing. It does more.");
  let mut sent: Vec<&str> = asks[1..]
    .iter()
    .map(|a| a["text"].as_str().unwrap())
    .filter(|text| !text.contains("The answer is short"))
    .collect();
  sent.sort();
  let mut expected: Vec<String> = parts.iter().map(|part| support::sent(part)).collect();
  expected.sort();
  assert_eq!(sent, expected, "each part's prose alone is sent");
  assert!(parts[0].starts_with("# Report 501"), "the title is the body's heading");
  assert!(ground.world.lock().unwrap().translating_most <= 2);

  let rewrites = ground.rewrites(501);
  assert_eq!(rewrites.len(), 1);
  let korean_title = format!("{KO}Report 501");
  assert_eq!(rewrites[0]["title"], korean_title.as_str());
  assert_eq!(rewrites[0]["labels"]["languages"], "ko,en");
  assert_eq!(rewrites[0]["labels"]["research"], "1");
  let html = rewrites[0]["html"].as_str().unwrap();
  let page = words::page();
  for part in [
    "<html lang=\"ko\" data-shown=\"ko\" data-languages=\"ko,en\" data-fallback=\"ko\">",
    "<style data-archive>",
    "data-show=\"ko\" lang=\"ko\" aria-pressed=\"true\"",
    "data-show=\"en\" lang=\"en\" aria-pressed=\"false\"",
    page.language("ko").unwrap().name.as_str(),
    page.language("en").unwrap().name.as_str(),
    &format!("<h1 data-language=\"ko\" lang=\"ko\">{korean_title}</h1>"),
    "<h1 data-language=\"en\" lang=\"en\">Report 501</h1>",
    "<article data-language=\"ko\" lang=\"ko\">",
    "<article data-language=\"en\" lang=\"en\">",
    "<script>",
  ] {
    assert!(html.contains(part), "{part} missing from the page");
  }
  assert!(html.find("data-show=\"ko\"") < html.find("data-show=\"en\""), "Korean first");
  assert!(html.contains("<audio"), "the page draws its narration's player");
  let shared = ground.asked_path("documents", "POST", "/shares");
  assert_eq!(shared.iter().map(|a| a.body["documentId"].clone()).collect::<Vec<_>>(), [501]);

  let told = orders(&ground);
  assert_eq!(told.len(), 1);
  let order = told[0]["said"]["order"].as_str().unwrap();
  assert_eq!(order.matches("https://").count(), 1, "one link: {order}");
  assert!(
    order.starts_with(&format!("{korean_title} — {KO}It is a thing. https://share.example/d501")),
    "{order}"
  );
  assert!(order.contains(&words::report().fit));

  let rendered = ground.app.store.item(item.id).unwrap();
  assert_eq!(rendered.languages, ["ko", "en"]);
  assert_eq!(rendered.narrations, ["ko", "en"]);
  assert_eq!(rendered.document_id, Some(501));
  let state = page_of(&ground, item.id);
  assert_eq!((state.translation_tries, state.retry_at), (1, None));
}

#[tokio::test]
async fn a_report_carries_the_pictures_it_read_with_the_source_they_came_from() {
  use base64::Engine;

  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let png = b"\x89PNG\r\n\x1a\nscreen".to_vec();
  ground
    .world
    .lock()
    .unwrap()
    .pictures
    .insert("https://example.org/screen.png".into(), ("image/png".into(), png.clone()));
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_with_picture());

  settle(&ground).await;

  let filed = ground.run_documents();
  let html = filed[0]["html"].as_str().unwrap();
  assert!(html.contains("class=\"picture\""), "{html}");
  assert!(html.contains("data-attachment=\"picture-01.png\""), "{html}");
  assert!(
    html.contains(&format!(
      "src=\"data:image/png;base64,{}\"",
      base64::engine::general_purpose::STANDARD.encode(&png)
    )),
    "the page draws its own kept copy: {html}"
  );
  assert!(
    html.contains("the run screen — Source: the maker&#39;s page"),
    "the caption names where it came from: {html}"
  );

  let attached: Vec<_> = ground
    .world
    .lock()
    .unwrap()
    .attachments
    .iter()
    .filter(|one| one.document == 501 && one.name.starts_with("picture"))
    .map(|one| (one.name.clone(), one.media_type.clone(), one.bytes.clone()))
    .collect();
  assert_eq!(attached, [("picture-01.png".to_string(), "image/png".to_string(), png.clone())]);

  let calls: Vec<Value> = ground
    .asked_path("tool-host", "POST", "/tool-calls")
    .into_iter()
    .map(|ask| ask.body)
    .collect();
  let picture = calls
    .iter()
    .find(|call| call["slot"] == "web/raster")
    .expect("the picture is read through its slot");
  assert_eq!(picture["input"]["address"], "https://example.org/screen.png");
  assert_eq!(picture["input"]["pacing"], "research:1");

  let rewrites = ground.rewrites(501);
  let last = rewrites.last().expect("the page is drawn again")["html"].as_str().unwrap();
  assert!(
    last.contains(&format!(
      "src=\"data:image/png;base64,{}\"",
      base64::engine::general_purpose::STANDARD.encode(&png)
    )),
    "a page drawn again draws its kept picture: {last}"
  );
}

#[tokio::test]
async fn a_result_holding_none_of_its_shape_s_sections_is_not_filed_or_told_and_the_try_waits() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, "<tool_call>\n<function=web_fetch>\n</function>\n</tool_call>\n".into());

  settle(&ground).await;

  assert!(ground.run_documents().is_empty(), "nothing is filed");
  let run = ground.app.store.research_run(1).unwrap();
  assert_eq!((run.outcome.as_deref(), run.document_id), (Some("failed"), None));
  let error = run.error.unwrap();
  let plan = &words::document().manual[0].plan_heading;
  assert!(error.contains(plan.as_str()), "the error names what was missing: {error}");
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(waiting.state, ItemState::Waiting);
  assert!(waiting.error.unwrap().contains(plan.as_str()));
  assert!(orders(&ground).is_empty(), "no notice goes out");
}

/// The words a follow-up of document 812 is asked with.
const BECAUSE: &str = "The manual names a lighter variant; what is it for?";

#[tokio::test]
async fn a_follow_up_is_asked_and_drawn_with_the_document_it_follows_and_told_naming_it() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let parent_korean = format!("{KO}Parent-7B manual");
  ground
    .app
    .store
    .keep_rendering(
      812,
      &Rendering {
        title: parent_korean.clone(),
        description: None,
        body: String::new(),
      },
    )
    .unwrap();
  let asked = Asked {
    owner: None,
    because: Some(BECAUSE.into()),
    parent: Some(Parent {
      item_id: Some(40),
      document_id: Some(812),
      title: Some("Parent-7B manual".into()),
      share_url: Some("https://share.example/d812".into()),
    }),
  };
  let item = ground
    .app
    .store
    .ask_from(
      "it",
      "example.org/thing",
      "Thing-7B",
      "https://example.org/thing",
      Shape::Manual,
      &asked,
    )
    .unwrap();
  file(&ground, 1, 501, manual_document());

  settle(&ground).await;

  let english = research_server::page::origin_line(&item, "en", None).unwrap();
  for part in ["812", "Parent-7B manual", "https://share.example/d812", BECAUSE] {
    assert!(english.contains(part), "{part} missing from {english}");
  }
  let query = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(query.contains(&english), "the question hands the run the origin: {query}");
  let asked_line = ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .into_iter()
    .find(|l| l.kind == "asked")
    .unwrap();
  assert!(asked_line.text.contains(&english), "the log's asked line says it: {}", asked_line.text);

  let filed = ground.run_documents();
  let html = filed[0]["html"].as_str().unwrap();
  let label = &words::page().language("en").unwrap().origin;
  let origin_at = html.find("<div class=\"origin\">").expect("the English page prints the origin");
  assert!(origin_at < html.find("</header>").unwrap(), "under the title, in the head");
  assert!(html.contains(&format!("<strong>{label}:</strong>")));
  assert!(html.contains("<a href=\"https://share.example/d812\">Parent-7B manual</a>"), "{html}");
  let opening = html.find(support::OPENING).unwrap();
  assert!(opening < html.find(support::VERDICT).unwrap(), "the page opens with what it is");

  let rewrites = ground.rewrites(501);
  let page = rewrites[0]["html"].as_str().unwrap();
  assert!(page.contains("<div class=\"origin\" data-language=\"ko\" lang=\"ko\">"));
  assert!(page.contains("<div class=\"origin\" data-language=\"en\" lang=\"en\">"));
  assert!(
    page.contains(&format!(">{parent_korean}</a>")),
    "the Korean side names the parent's: {page}"
  );

  let told = orders(&ground);
  assert_eq!(told.len(), 1);
  let order = told[0]["said"]["order"].as_str().unwrap();
  let follows = words::fill(&words::report().follows, &[("parent", &parent_korean)]);
  assert!(order.starts_with(&format!("{KO}Report 501{follows} — ")), "{order}");
  assert_eq!(order.matches("https://").count(), 1, "the parent's link stands on the page: {order}");
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Fit);
}

#[tokio::test]
async fn a_result_with_no_opening_is_asked_again_whole_and_filed_once_it_says_what_its_subject_is() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  let whole = result_text(&ground.world.lock().unwrap().filed[&1]);
  let headless = format!(
    "ANSWERED: yes :: the document\nTITLE: Report 501\nTOPIC: It is a thing.\n\nVERDICT:\n{}\n\n{}",
    support::VERDICT,
    narrated(manual_document())
  );
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, headless);
    world.whole = Some(whole);
  }

  settle(&ground).await;

  let asked = ground.turns_named("research-1-whole");
  assert_eq!(asked.len(), 1, "the whole document is asked once");
  let prompt = asked[0]["prompt"].as_str().unwrap();
  let opening = &words::document().opening.manual;
  assert!(
    prompt.contains("opening section") && prompt.contains(&opening[0]),
    "what it lacks: {prompt}"
  );
  assert!(!prompt.contains("ANSWERED: line"), "its head stands: {prompt}");
  let filed = ground.run_documents();
  assert_eq!(filed.len(), 1, "the whole answer is filed");
  assert!(filed[0]["html"].as_str().unwrap().contains(support::OPENING));
}

#[test]
fn a_result_without_its_opening_is_short_and_one_holding_it_in_either_language_is_not() {
  let opening = &words::document().opening.manual;
  let sections = words::document().sections.manual.clone();
  let answer = &words::search_document("en").answer;
  let w = &words::document().manual[0];
  let result = |opening_heading: Option<&str>| {
    let open = opening_heading.map(|h| format!("SECTION: {h}\nIt is a model.\n\n")).unwrap_or_default();
    format!(
      "ANSWERED: yes :: x\nTITLE: T\n\nVERDICT:\nIt works.\n\n{open}SECTION: 7. {}\n- {} n3\n\nSECTION: 9. {}\n- re-measure\n",
      w.heading, w.label, w.plan_heading
    )
  };
  let short = |text: String| {
    research_server::document::short_of(
      &draw(&text, words::search_document("en")),
      &sections,
      opening,
      answer,
    )
  };
  let lacking = short(result(None)).expect("a result with no opening is short");
  assert!(lacking.contains("opening section") && lacking.contains(&opening[1]), "{lacking}");
  assert_eq!(short(result(Some(&format!("0. {}", opening[0])))), None);
  assert_eq!(short(result(Some(&opening[1]))), None);
  let advisory = research_server::document::short_of(
    &draw(&result(None), words::search_document("en")),
    &[],
    words::document().opening.of(Shape::Advisory),
    answer,
  );
  assert_eq!(advisory, None, "a shape listing no opening asks for none");
}

#[tokio::test]
async fn a_final_answer_in_two_text_blocks_is_filed_whole() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().two_blocks = true;

  settle(&ground).await;

  assert!(ground.turns_named("research-1-whole").is_empty(), "nothing is asked again");
  let filed = ground.run_documents();
  assert_eq!(filed.len(), 1, "the page is filed");
  assert_eq!(filed[0]["title"], "Report 501");
  let html = filed[0]["html"].as_str().unwrap();
  let w = &words::document().manual[0];
  for held in [w.heading.as_str(), w.plan_heading.as_str(), support::VERDICT] {
    assert!(html.contains(held), "the first block stands with the second: {held}");
  }
  let written = ground.app.store.research_run(1).unwrap().written.unwrap();
  assert!(written.starts_with("ANSWERED:"), "the run keeps the whole: {written}");
  assert_eq!(ground.app.store.item(item.id).unwrap().title.as_deref(), Some("Report 501"));
}

#[tokio::test]
async fn a_result_holding_only_its_tail_is_asked_again_whole_and_filed_when_it_answers_whole() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  let whole = result_text(&ground.world.lock().unwrap().filed[&1]);
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, tail_only());
    world.whole = Some(whole);
  }

  settle(&ground).await;

  let asked = ground.turns_named("research-1-whole");
  assert_eq!(asked.len(), 1, "the whole document is asked once");
  let prompt = asked[0]["prompt"].as_str().unwrap();
  let question = &words::runner().whole.question;
  let opening = &question[..question.find("{missing}").unwrap()];
  assert!(prompt.starts_with(opening), "{prompt}");
  assert!(
    prompt.contains("ANSWERED: line") && prompt.contains("TITLE: line"),
    "what it lacks: {prompt}"
  );
  assert!(
    prompt.contains(&tail_only().trim().to_string()),
    "the answer written last is handed: {prompt}"
  );
  let filed = ground.run_documents();
  assert_eq!(filed.len(), 1, "the whole answer is filed");
  assert_eq!(filed[0]["title"], "Report 501");
  let html = filed[0]["html"].as_str().unwrap();
  assert!(!html.contains("(continued)"), "the tail is not what is filed");
  assert!(html.contains(&words::document().manual[0].heading));
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Fit);
  let logged = ground.app.store.research_log(1).unwrap();
  assert!(logged.iter().any(|line| line.kind == "whole"), "the log says it was asked again");
}

#[tokio::test]
async fn a_result_still_short_after_its_whole_ask_is_not_filed_and_names_what_it_lacks() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().raw.insert(1, tail_only());

  settle(&ground).await;

  assert_eq!(ground.turns_named("research-1-whole").len(), 1, "the whole document is asked once");
  assert!(ground.run_documents().is_empty(), "nothing is filed");
  let run = ground.app.store.research_run(1).unwrap();
  assert_eq!((run.outcome.as_deref(), run.document_id), (Some("failed"), None));
  let error = run.error.unwrap();
  let answer = &words::search_document("en").answer;
  for lacking in ["ANSWERED:", "TITLE:", answer.as_str(), "(continued)"] {
    assert!(error.contains(lacking), "the error names {lacking}: {error}");
  }
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(waiting.state, ItemState::Waiting);
  assert!(waiting.error.unwrap().contains("ANSWERED:"));
  assert!(orders(&ground).is_empty(), "no notice goes out");
}
