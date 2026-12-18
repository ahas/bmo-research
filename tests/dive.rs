//! The deep dive against stand-in agency, artifact, receiver, voice and tool host servers (`docs/api.md`, 「The
//! deep dive」, 「The page」 and 「The notices」): the bodies each unit is asked with, an interrupted try asked
//! again at once uncounted and a failed one counted and waited, an item stuck past its retries told once,
//! handed to the repair worker and still asked until it is filed or dismissed, a result short of its shape asked again whole and never filed short, a final answer in two
//! text blocks filed whole, the one page with both languages and its switch, the narration's sounds, a
//! missing one logged and asked again on every retry wait, a synthesis waited on however long with its
//! reasons logged, and a long script cut to what the voice speaks, the pending Korean side drawn into the
//! same page, the report held until the page is whole and told once, across a restart too, an advisory's
//! parts to the workers of its repositories, a brief's gathering with its facts, a brief cut short gathered
//! again at once and a failed one waiting its retry whole, the categories taking turns, the page opening with what
//! its subject is and saying under its title where the research came from, a result with no opening
//! asked again whole, and every filed page drawn again where the archive keeps it drawn otherwise. The filed documents are
//! composed from the English words `prompts/document.toml` holds, so this file holds none of them.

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
use support::{Filed, Ground, KO, korean_of, result_text, sent, spoken, translated};

async fn settle(ground: &Ground) {
  for handle in tick(&ground.app).await {
    handle.await.unwrap();
  }
}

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

/// A manual whose lab section carries a picture of the run screen, closed by the source it came from.
fn manual_with_picture() -> String {
  let w = &words::document().manual[0];
  format!(
    "# Thing-7B\n\n## 7. {}\n\n- {} n3, n9\n\nIMAGE: https://example.org/screen.png :: the run \
     screen\n\nSOURCE [1]: https://example.org/page :: the maker's page\n\n## 9. {}\n\n- re-measure\n",
    w.heading, w.label, w.plan_heading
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

/// The heading an investigation's comparison section stands under.
fn comparison_heading() -> String {
  words::document()
    .sections
    .investigation
    .iter()
    .find(|heading| heading.contains("earlier research"))
    .cloned()
    .expect("the investigation's comparison heading stands in prompts/document.toml")
}

/// A whole investigation document carrying the comparison section, under the answer's.
fn investigation_document(comparison: &str) -> String {
  format!(
    "# An investigation\n\n## {}\n\nIt is.\n\n## {}\n\n{comparison}\n",
    answer_heading(),
    comparison_heading()
  )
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

#[tokio::test]
async fn a_manual_is_asked_read_filed_and_told_with_what_the_owner_s_word_needs() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());

  settle(&ground).await;

  assert!(ground.run_slots().is_empty(), "a deep dive asks no slot");
  assert!(
    ground.turns_named("research-1")[0].get("workKey").is_none(),
    "the turn's road is its session's"
  );
  let started = ground.asked_path("agency", "POST", "/sessions");
  let first = &started[0].body;
  assert_eq!(
    (first["role"].as_str(), first["provider"].as_str(), first["model"].as_str()),
    (Some("voyager"), Some("registered"), Some("flash-next")),
    "the run goes out on its category's road, which no agent of the role stands on"
  );
  assert!(first.get("slot").is_none(), "a deep dive's session names no slot");
  assert_eq!(first["labels"]["research"]["model"], "flash-next");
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
  assert_eq!(ground.asked_path("artifact", "GET", "/shares?documentId=501").len(), 1);
  let made = ground.asked_path("artifact", "POST", "/shares");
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
  let shared = ground.asked_path("artifact", "POST", "/shares");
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
async fn a_mapped_report_s_two_sides_draw_no_map() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  let sections = "SECTION: Claims\nNODE: maker-claims\nThe maker says it is fast.\n";
  file(&ground, 1, 501, format!("{}\n{sections}", manual_document()));

  settle(&ground).await;

  let html = ground.rewrites(501)[0]["html"].as_str().unwrap().to_owned();
  let korean = html.split("<article data-language=\"ko\"").nth(1).unwrap();
  let korean = korean.split("</article>").next().unwrap();
  let english = html.split("<article data-language=\"en\"").nth(1).unwrap();
  for side in [korean, english] {
    assert!(!side.contains("mermaid"), "{side}");
  }
  assert!(korean.contains(&format!("{KO}Claims")), "{korean}");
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
    .find(|call| call["namespace"] == "explorer" && call["name"] == "fetch_raster")
    .expect("the picture is read through explorer");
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
async fn a_narration_is_spoken_in_both_languages_and_attached_the_korean_at_the_head() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));

  settle(&ground).await;

  let filed = ground.run_documents();
  assert!(
    !filed[0]["html"].as_str().unwrap().contains(SCRIPT),
    "the script is not the page's text"
  );
  let asks = translations(&ground);
  let script = asks.iter().find(|a| a["text"] == SCRIPT).expect("the script is translated");
  assert_eq!(script["note"], narration_note("Thing-7B").as_str());
  let korean = translated(SCRIPT);
  assert_eq!(ground.spoken(), [korean.clone(), SCRIPT.to_string()]);
  let kept = ground.world.lock().unwrap().attachments.clone();
  let sounds: Vec<_> = kept
    .iter()
    .filter(|a| a.document == 501)
    .map(|a| (a.name.as_str(), a.media_type.as_str(), a.role.as_deref(), a.bytes.clone()))
    .collect();
  assert_eq!(
    sounds,
    [
      ("narration-ko.ogg", "audio/ogg", Some("head"), spoken(&korean)),
      ("narration-en.ogg", "audio/ogg", None, spoken(SCRIPT)),
    ]
  );

  let rewrites = ground.rewrites(501);
  assert_eq!(rewrites.len(), 1, "the page is drawn again once, with both sides and both sounds");
  let html = rewrites[0]["html"].as_str().unwrap();
  assert!(html.contains("class=\"listen\""), "{html}");
  for code in ["ko", "en"] {
    let audio = format!("<audio src=\"attachment:narration-{code}.ogg\" data-language=\"{code}\"></audio>");
    assert!(html.contains(&audio), "{audio} missing from {html}");
  }
  assert!(!html.contains("data:audio"), "the page refers to its sounds by name");
  let rendered = ground.app.store.item(item.id).unwrap();
  assert_eq!(rendered.narrations, ["ko", "en"]);
  assert_eq!(page_of(&ground, item.id).retry_at, None);
  let order = orders(&ground)[0]["said"]["order"].as_str().unwrap().to_string();
  assert!(
    !order.contains("narration-") && !order.contains(SCRIPT),
    "the notice says nothing of it"
  );
}

#[tokio::test]
async fn a_result_with_no_narration_asks_its_session_for_one_before_it_is_filed() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().narration = Some(format!("LISTEN:\n{SCRIPT}\n"));

  settle(&ground).await;

  let turns = ground.asked("agency");
  let asked: Vec<&Value> = turns
    .iter()
    .filter(|a| a.path.ends_with("/messages") && a.body["name"] == "research-1-narration")
    .map(|a| &a.body)
    .collect();
  assert_eq!(asked.len(), 1, "the narration is asked once");
  let prompt = asked[0]["prompt"].as_str().unwrap();
  assert!(prompt.starts_with(&words::runner().narration.question), "{prompt}");
  assert!(prompt.contains("## The narration"), "the rule is handed: {prompt}");
  let last = turns
    .iter()
    .rposition(|a| {
      a.path.ends_with("/messages")
        && !a.body["name"].as_str().is_some_and(|name| name.starts_with("research-1-check"))
    })
    .unwrap();
  assert_eq!(turns[last].body["name"], "research-1-narration", "it is the session's last turn");
  assert!(
    turns[last + 1..]
      .iter()
      .any(|a| a.method == "DELETE" && a.path.starts_with("/sessions/")),
    "the session is ended after it"
  );
  let written = ground.app.store.research_run(1).unwrap().written.unwrap();
  assert!(written.trim_end().ends_with(&format!("LISTEN:\n{SCRIPT}")), "{written}");
  assert_eq!(ground.spoken(), [translated(SCRIPT), SCRIPT.to_string()]);
  assert_eq!(narration_script(&format!("LISTEN:\n\n{SCRIPT}\n")), SCRIPT);
}

#[tokio::test]
async fn a_result_carrying_its_narration_asks_for_none() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().narration = Some("Another script.".into());

  settle(&ground).await;

  assert!(
    ground.asked("agency").iter().all(|a| a.body["name"] != "research-1-narration"),
    "no narration is asked"
  );
  assert_eq!(ground.spoken(), [translated(SCRIPT), SCRIPT.to_string()]);
}

#[tokio::test]
async fn a_dive_s_result_whose_narration_came_back_empty_is_asked_apart_until_it_has_one() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().narration_blank = 1;

  settle(&ground).await;

  assert_eq!(ground.turns_named("research-1-narration").len(), 1, "the run's own ask came back empty");
  let apart = ground.turns_named("research-1-narration-1");
  assert_eq!(apart.len(), 1, "the missing script is asked apart, under the try's name");
  let script = "The answer is short and plain.";
  let written = ground.app.store.research_run(1).unwrap().written.unwrap();
  assert!(
    written.trim_end().ends_with(&format!("LISTEN:\n{script}")),
    "the script is kept after the result: {written}"
  );
  assert_eq!(
    ground.spoken(),
    [translated(script), script.to_string()],
    "both narrations speak the script"
  );
  let attached: Vec<String> = ground
    .world
    .lock()
    .unwrap()
    .attachments
    .iter()
    .filter(|a| a.document == 501)
    .map(|a| a.name.clone())
    .collect();
  assert_eq!(
    attached,
    ["narration-ko.ogg", "narration-en.ogg"],
    "both languages' sounds are attached"
  );
  assert_eq!(ground.app.store.item(item.id).unwrap().narrations, ["ko", "en"]);
  let said = logged(&ground, "narration");
  assert!(
    said.contains(&"The narration was asked apart and came back.".to_string()),
    "the log says the apart ask brought the script: {said:?}"
  );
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

/// How many of the `it` category's items are finishing, as the state answers it.
fn finishing(ground: &Ground) -> i64 {
  let state = ground.app.store.daemon_state(&support::category_names(&ground.app.store)).unwrap();
  state.categories.iter().find(|c| c.category_name == "it").unwrap().finishing_count
}

#[tokio::test]
async fn a_report_waits_while_a_narration_is_pending_and_is_told_once_it_is_attached() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_failing = true;

  settle(&ground).await;

  assert_eq!(ground.run_documents().len(), 1, "the page is filed");
  let rewrites = ground.rewrites(501);
  assert_eq!(rewrites.len(), 1, "drawn again with its Korean side");
  assert!(!rewrites[0]["html"].as_str().unwrap().contains("<audio"));
  assert!(ground.world.lock().unwrap().attachments.is_empty());
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (waiting.state, waiting.languages.clone()),
    (ItemState::Finishing, vec!["ko".to_string(), "en".to_string()])
  );
  assert!(waiting.narrations.is_empty());
  assert_eq!(waiting.pending, ["narration-ko", "narration-en", "check"]);
  let marked = ground.label_sets(501);
  assert_eq!(
    (marked.last().unwrap()["pending"].as_str(), marked.last().unwrap()["category"].as_str()),
    (Some("narration-ko,narration-en,check"), Some("manual")),
    "the archive marks the page in progress with what it lacks"
  );
  assert!(waiting.pending_retry_at.is_some(), "the narrations are asked again");
  assert_eq!(finishing(&ground), 1);
  assert!(orders(&ground).is_empty(), "nobody is told while a narration is pending");
  assert!(ground.app.store.reports(item.id).unwrap().is_empty());
  let waits = logged(&ground, "filed");
  assert!(
    waits.iter().any(
      |text| text.contains("waits") && text.contains("the ko narration, the en narration and its check")
    ),
    "the run's log says what the report waits on: {waits:?}"
  );
  assert!(logged(&ground, "told").is_empty());

  ground.world.lock().unwrap().voice_failing = false;
  settle(&ground).await;

  let rewrites = ground.rewrites(501);
  assert_eq!(rewrites.len(), 2, "a sound attached draws the page again with its band");
  let html = rewrites[1]["html"].as_str().unwrap();
  assert!(html.contains("attachment:narration-ko.ogg") && html.contains("attachment:narration-en.ogg"));
  assert!(html.contains("data-language=\"ko\" lang=\"ko\""), "the Korean side stays: {html}");
  let attached: Vec<String> =
    ground.world.lock().unwrap().attachments.iter().map(|a| a.name.clone()).collect();
  assert_eq!(attached, ["narration-ko.ogg", "narration-en.ogg"]);
  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!(told.narrations, ["ko", "en"]);
  assert_eq!(
    (told.state, told.pending.is_empty(), told.pending_retry_at),
    (ItemState::Fit, true, None)
  );
  assert_eq!(finishing(&ground), 0);
  let done = ground.label_sets(501).last().unwrap().clone();
  assert!(done.get("pending").is_none(), "a page lacking nothing is marked done: {done}");
  assert_eq!(done["languages"], "ko,en");
  let state = page_of(&ground, item.id);
  assert_eq!((state.narration_tries, state.translation_tries, state.retry_at), (2, 1, None));
  let said = orders(&ground);
  assert_eq!(said.len(), 1, "the report is told once the page is whole");
  assert_eq!(said[0]["kind"], format!("research-report:{}", item.id));
  let order = said[0]["said"]["order"].as_str().unwrap();
  assert!(
    order.starts_with(&format!("{KO}Report 501 — {KO}It is a thing. https://share.example/d501")),
    "{order}"
  );
  assert!(
    !order.contains("narration-") && !order.contains(SCRIPT),
    "the notice says nothing of it"
  );
  assert_eq!(logged(&ground, "told").len(), 1, "the run's log says when it was told");

  settle(&ground).await;
  assert_eq!(ground.rewrites(501).len(), 2, "nothing more is asked");
  assert_eq!(ground.world.lock().unwrap().attachments.len(), 2, "no sound is made again");
  assert_eq!(orders(&ground).len(), 1, "a report is told once");
}

#[tokio::test]
async fn a_failing_narration_is_asked_again_on_every_retry_wait_until_it_is_made() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_failing = true;

  for _ in 0..3 {
    settle(&ground).await;
  }

  assert_eq!(ground.spoken().len(), 6, "each language on every try, the third among them");
  let state = page_of(&ground, item.id);
  assert_eq!(state.narration_tries, 3);
  assert!(state.retry_at.is_some(), "no count of tries gives it up");
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Finishing);
  assert_eq!(ground.rewrites(501).len(), 1, "the Korean side alone");
  assert_eq!(
    orders(&ground).len(),
    unheard(&ground).len(),
    "no report, only the one notice of the failing"
  );
  assert_eq!(unheard(&ground).len(), 1);
  let waits: Vec<String> = logged(&ground, "filed").into_iter().filter(|t| t.contains("waits")).collect();
  assert_eq!(waits.len(), 1, "what it waits on is said once while it stands: {waits:?}");

  ground.world.lock().unwrap().voice_failing = false;
  settle(&ground).await;

  assert_eq!(ground.spoken().len(), 8);
  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (told.state, told.narrations.clone()),
    (ItemState::Fit, vec!["ko".to_string(), "en".to_string()])
  );
  assert_eq!(page_of(&ground, item.id).narration_tries, 4);
  assert_eq!(orders(&ground).len() - unheard(&ground).len(), 1, "the report, besides the one notice");
  assert_eq!(unheard(&ground).len(), 1, "the failing is told once");
}

#[tokio::test]
async fn a_narration_goes_to_the_voice_as_its_written_words_and_a_refusal_leaves_it_pending() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_refusing = true;

  settle(&ground).await;

  let asked = ground.asked_path("voice", "POST", "/syntheses");
  assert_eq!(asked.len(), 2, "each language asked once");
  for synthesis in &asked {
    assert!(
      synthesis.body.get("spoken").is_none(),
      "the voice unit derives the spoken words: {:?}",
      synthesis.body
    );
    assert!(
      synthesis.body.get("askedBy").is_none(),
      "a daemon deep dive's run names no supervisor: {:?}",
      synthesis.body
    );
  }
  let languages: Vec<&str> =
    asked.iter().filter_map(|synthesis| synthesis.body["language"].as_str()).collect();
  assert_eq!(languages, ["ko", "en"], "each narration is said in its own language");
  assert!(ground.world.lock().unwrap().attachments.is_empty());
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(waiting.state, ItemState::Finishing);
  assert_eq!(waiting.pending, ["narration-ko", "narration-en", "check"]);
  let narrated = logged(&ground, "narration");
  assert!(
    narrated
      .iter()
      .any(|text| text.contains("unconverted-run") && text.contains("Thing-7B")),
    "the run's log carries the refusal's code and sentence: {narrated:?}"
  );
  assert!(orders(&ground).is_empty());

  ground.world.lock().unwrap().voice_refusing = false;
  settle(&ground).await;

  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!(told.narrations, ["ko", "en"]);
  assert_eq!(orders(&ground).len(), 1);
}

/// The notices told that a narration keeps failing.
fn unheard(ground: &Ground) -> Vec<Value> {
  orders(ground)
    .into_iter()
    .filter(|order| order["summary"].as_str().is_some_and(|said| said.starts_with("research unheard")))
    .collect()
}

#[tokio::test]
async fn a_narration_is_spoken_in_a_served_voice_where_the_named_one_is_not() {
  for (name, status, code) in
    [("", 0, ""), ("voice-gone", 422, "retired-voice"), ("voice-unknown", 404, "not-found")]
  {
    let ground = support::ground(|s| {
      s.retry_minutes = 0;
      s.voice.name = name.to_string();
    })
    .await;
    support::first_recipients(&ground.app).await;
    ground.world.lock().unwrap().voice_refused_names = vec![(name.to_string(), status, code.to_string())];
    let item = ground
      .app
      .store
      .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
      .unwrap();
    file(&ground, 1, 501, narrated(manual_document()));

    settle(&ground).await;

    let asked = ground.asked_path("voice", "POST", "/syntheses");
    let voices: Vec<&str> = asked.iter().filter_map(|made| made.body["voiceName"].as_str()).collect();
    let expected: Vec<&str> = if name.is_empty() {
      vec!["voice-a"; 2]
    } else {
      vec![name, "voice-a", name, "voice-a"]
    };
    assert_eq!(voices, expected, "{name}");
    let keys: Vec<&str> = asked.iter().filter_map(|made| made.body["key"].as_str()).collect();
    if !name.is_empty() {
      assert_eq!(keys[0], keys[1], "the same key is asked again under the served voice: {keys:?}");
    }
    assert_eq!(ground.app.store.item(item.id).unwrap().narrations, ["ko", "en"], "{name}");
    let narrated = logged(&ground, "narration");
    let said = narrated.iter().any(|text| text.contains("voice that is served now"));
    assert_eq!(said, !name.is_empty(), "{name}: {narrated:?}");
    assert!(
      name.is_empty() || narrated.iter().any(|text| text.contains(&format!("{name} -> voice-a"))),
      "{name}: {narrated:?}"
    );
  }
}

#[tokio::test]
async fn a_narration_that_keeps_failing_is_told_once_after_its_third_try() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_failing = true;

  for tries in 1..=4 {
    settle(&ground).await;
    assert_eq!(page_of(&ground, item.id).narration_tries, tries);
    let told = unheard(&ground);
    assert_eq!(told.len(), usize::from(tries >= 3), "after try {tries}: {told:?}");
    assert_eq!(logged(&ground, "unheard").len(), usize::from(tries >= 3), "after try {tries}");
  }
  let said = unheard(&ground)[0]["said"]["order"].as_str().unwrap().to_string();
  assert!(said.contains("Thing-7B") && said.contains("3"), "{said}");
  assert!(!said.contains('{'), "{said}");
}

#[tokio::test]
async fn a_missing_english_sound_is_logged_and_retried_on_the_retry_wait() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_failing_on = Some(SCRIPT.to_string());

  settle(&ground).await;

  let attached: Vec<String> =
    ground.world.lock().unwrap().attachments.iter().map(|a| a.name.clone()).collect();
  assert_eq!(attached, ["narration-ko.ogg"], "the Korean sound alone");
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(waiting.narrations, ["ko"]);
  assert_eq!(
    (waiting.state, waiting.pending.clone()),
    (ItemState::Finishing, vec!["narration-en".to_string(), "check".to_string()])
  );
  let state = page_of(&ground, item.id);
  assert_eq!(state.narration_tries, 1);
  assert!(state.retry_at.is_some(), "the English sound is asked again");
  assert!(orders(&ground).is_empty(), "the report waits for the English sound");
  let narrated = logged(&ground, "narration");
  let failed = narrated.iter().find(|text| text.contains("en narration was not made"));
  let said = failed.unwrap_or_else(|| panic!("the run's log says why: {narrated:?}"));
  let size = SCRIPT.chars().count().to_string();
  assert!(said.contains(&size), "the synthesis is named with its text's length: {said}");

  ground.world.lock().unwrap().voice_failing_on = None;
  settle(&ground).await;

  let attached: Vec<String> =
    ground.world.lock().unwrap().attachments.iter().map(|a| a.name.clone()).collect();
  assert_eq!(attached, ["narration-ko.ogg", "narration-en.ogg"]);
  assert_eq!(ground.app.store.item(item.id).unwrap().narrations, ["ko", "en"]);
  assert_eq!(ground.spoken().iter().filter(|text| text.as_str() == SCRIPT).count(), 2);
  let state = page_of(&ground, item.id);
  assert_eq!((state.narration_tries, state.retry_at), (2, None));
  assert_eq!(orders(&ground).len(), 1);
}

#[tokio::test]
async fn a_page_a_stopped_daemon_left_finishing_is_finished_and_told_by_the_next() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_failing = true;
  settle(&ground).await;
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Finishing);
  ground.world.lock().unwrap().voice_failing = false;

  let settings = (*ground.app.settings).clone();
  let store = Store::open(&settings.store_dir()).unwrap();
  let next = App::new(settings, store, "test-token".into()).unwrap();
  take_up(&next);
  for handle in tick(&next).await {
    handle.await.unwrap();
  }

  let told = next.store.item(item.id).unwrap();
  assert_eq!(
    (told.state, told.narrations.clone()),
    (ItemState::Fit, vec!["ko".to_string(), "en".to_string()])
  );
  assert_eq!(run_ids(&ground).len(), 1, "the run is not asked again");
  assert_eq!(orders(&ground).len(), 1);
}

#[tokio::test]
async fn a_script_longer_than_the_voice_speaks_is_spoken_to_its_last_whole_sentence_and_logged() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  let script = prose(VOICE_MOST_CHARACTERS + 300);
  file(&ground, 1, 501, format!("{}\nLISTEN:\n{script}\n", manual_document()));

  settle(&ground).await;

  let spoken = ground.spoken();
  assert_eq!(spoken.len(), 2, "both languages are spoken");
  for text in &spoken {
    assert!(
      text.chars().count() <= VOICE_MOST_CHARACTERS,
      "within the voice: {}",
      text.chars().count()
    );
    assert!(text.ends_with('.'), "cut at a sentence's end");
  }
  let english = spoken.iter().find(|text| !text.starts_with(KO)).unwrap();
  assert!(script.starts_with(english.as_str()));
  assert_eq!(ground.world.lock().unwrap().attachments.len(), 2);
  let logged = ground.app.store.research_log(1).unwrap();
  assert!(
    logged
      .iter()
      .any(|line| line.kind == "narration" && line.text.contains("more than the voice speaks")),
    "the run's log says the script was cut"
  );
  assert_eq!(speakable("One. Two.", 5), "One.");
  assert_eq!(speakable("Onetwothree four", 5), "Onetw", "no sentence and no word fits");
  assert_eq!(speakable(" Short. ", 40), "Short.");
}

#[tokio::test]
async fn a_narration_waits_for_its_synthesis_however_long_and_logs_each_new_reason_once() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  let reasons = ["Every card of voice is in use.", "Voice is starting on a card."];
  ground.world.lock().unwrap().voice_waiting_on =
    vec![reasons[0].into(), reasons[0].into(), reasons[1].into()];

  settle(&ground).await;

  let attached: Vec<String> =
    ground.world.lock().unwrap().attachments.iter().map(|a| a.name.clone()).collect();
  assert_eq!(
    attached,
    ["narration-ko.ogg", "narration-en.ogg"],
    "both are spoken once their wait ends"
  );
  assert_eq!(ground.app.store.item(item.id).unwrap().narrations, ["ko", "en"]);
  let logged: Vec<String> = ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .into_iter()
    .filter(|line| line.kind == "narration")
    .map(|line| line.text)
    .collect();
  for code in ["ko", "en"] {
    let said: Vec<&String> = logged
      .iter()
      .filter(|text| text.starts_with(&format!("The {code} narration waits")))
      .collect();
    assert_eq!(said.len(), 2, "each reason once as it changes: {logged:?}");
    for (line, reason) in said.iter().zip(reasons) {
      assert!(line.ends_with(reason), "{line}");
    }
  }
}

/// Waits, a little at a time, until `done` holds.
async fn until(what: &str, done: impl Fn() -> bool) {
  for _ in 0..400 {
    if done() {
      return;
    }
    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
  }
  panic!("{what} never came");
}

/// How often the voice unit was asked how synthesis `id` stands.
fn readings(ground: &Ground, id: usize) -> usize {
  ground.asked_path("voice", "GET", &format!("/syntheses/{id}")).len()
}

/// A daemon started over the same store and stand-ins, as after a restart.
fn restarted(ground: &Ground) -> std::sync::Arc<App> {
  let settings = (*ground.app.settings).clone();
  let store = Store::open(&settings.store_dir()).unwrap();
  App::new(settings, store, "test-token".into()).unwrap()
}

#[tokio::test]
async fn a_narration_whose_synthesis_still_waits_is_asked_nothing_beside_it_on_any_pass_or_restart() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_holding = true;

  let mut started = tick(&ground.app).await;
  until("the Korean synthesis's wait", || readings(&ground, 1) > 0).await;
  for _ in 0..4 {
    started.extend(tick(&ground.app).await);
    let read = readings(&ground, 1);
    until("another reading", || readings(&ground, 1) > read).await;
  }

  assert_eq!(ground.spoken().len(), 1, "nothing is asked beside the synthesis on its way");
  let state = page_of(&ground, item.id);
  assert_eq!(state.narration_tries, 1, "the page is finished by one try at a time");

  // The daemon stops while the synthesis waits, and the next follows the one it kept.
  for handle in &started {
    handle.abort();
  }
  let next = restarted(&ground);
  let read = readings(&ground, 1);
  let mut again = tick(&next).await;
  until("the kept synthesis read again", || readings(&ground, 1) > read).await;
  again.extend(tick(&next).await);
  assert_eq!(ground.spoken().len(), 1, "the synthesis kept is followed, not asked again");

  ground.world.lock().unwrap().voice_holding = false;
  for handle in again {
    handle.await.unwrap();
  }

  let spoken = ground.spoken();
  assert_eq!(spoken.len(), 2, "one synthesis for each narration: {spoken:?}");
  assert!(spoken[0].starts_with(KO) && spoken[1] == SCRIPT);
  let attached: Vec<String> =
    ground.world.lock().unwrap().attachments.iter().map(|a| a.name.clone()).collect();
  assert_eq!(attached, ["narration-ko.ogg", "narration-en.ogg"]);
  assert_eq!(next.store.item(item.id).unwrap().narrations, ["ko", "en"]);
  assert_eq!(next.store.synthesis(501, "ko").unwrap(), None, "nothing is kept once attached");
  assert_eq!(orders(&ground).len(), 1);
}

#[tokio::test]
async fn a_kept_synthesis_that_failed_or_is_gone_is_asked_again_once() {
  for gone in [false, true] {
    let ground = support::ground(|s| s.retry_minutes = 0).await;
    support::first_recipients(&ground.app).await;
    let item = ground
      .app
      .store
      .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
      .unwrap();
    file(&ground, 1, 501, narrated(manual_document()));
    ground.world.lock().unwrap().voice_holding = true;
    let started = tick(&ground.app).await;
    until("the Korean synthesis's wait", || readings(&ground, 1) > 0).await;
    for handle in &started {
      handle.abort();
    }
    let kept = ground.app.store.synthesis(501, "ko").unwrap();
    let size = ground.spoken()[0].chars().count() as i64;
    assert_eq!(kept, Some((1, size)), "the synthesis is kept with its text's length");
    {
      let mut world = ground.world.lock().unwrap();
      world.voice_holding = false;
      if gone {
        world.voice_gone.push(1);
      } else {
        world.voice_failed.push(1);
      }
    }

    let next = restarted(&ground);
    for handle in tick(&next).await {
      handle.await.unwrap();
    }

    let spoken = ground.spoken();
    assert_eq!(spoken.len(), 3, "the Korean asked once more, the English once: {spoken:?}");
    assert_eq!(spoken[0], spoken[1]);
    assert_eq!(spoken[2], SCRIPT);
    let attached = ground.world.lock().unwrap().attachments.len();
    assert_eq!(attached, 2);
    assert_eq!(next.store.item(item.id).unwrap().narrations, ["ko", "en"]);
    assert_eq!(orders(&ground).len(), 1);
  }
}

#[tokio::test]
async fn a_synthesis_is_followed_through_readings_the_voice_unit_does_not_answer() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_down = true;

  let started = tick(&ground.app).await;
  until("readings the voice unit does not answer", || readings(&ground, 1) >= 3).await;
  assert_eq!(ground.spoken().len(), 1);
  ground.world.lock().unwrap().voice_down = false;
  for handle in started {
    handle.await.unwrap();
  }

  assert_eq!(ground.spoken().len(), 2, "no narration is asked twice");
  assert_eq!(ground.app.store.item(item.id).unwrap().narrations, ["ko", "en"]);
  assert_eq!(orders(&ground).len(), 1);
}

#[tokio::test]
async fn a_whole_page_finished_again_finds_its_sounds_attached_and_is_drawn_whole_untold() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  settle(&ground).await;
  assert_eq!(orders(&ground).len(), 1);
  let drawn = ground.rewrites(501).len();

  // What the store's eleventh step sets on a page that plays a narration.
  let db = ground.app.settings.store_dir().join("research.db");
  let conn = rusqlite::Connection::open(db).unwrap();
  conn
    .execute("update pages set narrations = '[]', pending_retry_at = 0 where item_id = ?1", [item.id])
    .unwrap();
  drop(conn);
  settle(&ground).await;

  let rewrites = ground.rewrites(501);
  assert_eq!(rewrites.len(), drawn + 1, "the page is drawn again");
  let html = rewrites.last().unwrap()["html"].as_str().unwrap();
  for name in ["narration-ko.ogg", "narration-en.ogg"] {
    assert!(html.contains(name), "the listen band plays {name}");
  }
  assert_eq!(rewrites.last().unwrap()["labels"]["languages"], "ko,en");
  assert_eq!(ground.spoken().len(), 2, "no sound is made again");
  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (told.narrations.clone(), told.pending.clone()),
    (vec!["ko".to_string(), "en".to_string()], vec![])
  );
  assert_eq!(orders(&ground).len(), 1, "a report told is not told again");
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

/// The tail of a manual: its plan's continuation alone, with no head and no answer.
fn tail_only() -> String {
  let w = &words::document().manual[0];
  format!(
    "SECTION: {} (continued)\nStage 2, the quality path.\n{}\n",
    w.plan_heading,
    support::OPENING_PICTURES
  )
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
async fn a_part_the_translator_finds_too_large_is_halved_and_asked_again() {
  let ground = support::ground(|s| s.translation.part_chars = 400).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/h", "H", "https://example.org/h", Shape::Investigation)
    .unwrap();
  let content = format!("## {}\n\n{}\n", answer_heading(), prose(150));
  file(&ground, 1, 60, content.clone());
  ground.world.lock().unwrap().too_large_over = Some(200);

  settle(&ground).await;

  let asks = translations(&ground);
  let texts: Vec<&str> = asks.iter().map(|a| a["text"].as_str().unwrap()).collect();
  let part = format!("# Report 60\n\n{}", english_body(60, &content));
  let whole = texts.iter().position(|t| *t == sent(&part)).expect("the part was asked whole first");
  let taken: Vec<&str> = texts[whole + 1..]
    .iter()
    .copied()
    .filter(|t| t.chars().count() <= 200 && !t.contains("The answer is short and plain"))
    .collect();
  assert!(taken.len() >= 2, "{taken:#?}");
  assert_eq!(taken.join("\n\n"), sent(&part), "the halves are the part's pieces, in order");
  let kept = ground.app.store.rendering(60).unwrap().expect("the Korean side is kept");
  assert_eq!(format!("# {}\n\n{}", kept.title, kept.body), korean_of(&part).trim_end());
  let html = ground.rewrites(60)[0]["html"].as_str().unwrap().to_string();
  assert!(html.contains(&format!("{KO}Report 60</h1>")));
  assert_eq!(ground.app.store.item(item.id).unwrap().languages, ["ko", "en"]);
}

#[tokio::test]
async fn a_part_the_translator_cuts_short_is_halved_and_asked_again() {
  let ground = support::ground(|s| s.translation.part_chars = 400).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/h", "H", "https://example.org/h", Shape::Investigation)
    .unwrap();
  let content = format!("## {}\n\n{}\n", answer_heading(), prose(150));
  file(&ground, 1, 60, content.clone());
  ground.world.lock().unwrap().cut_over = Some(200);

  settle(&ground).await;

  let asks = translations(&ground);
  let texts: Vec<&str> = asks.iter().map(|a| a["text"].as_str().unwrap()).collect();
  let part = format!("# Report 60\n\n{}", english_body(60, &content));
  let whole = texts.iter().position(|t| *t == sent(&part)).expect("the part was asked whole first");
  assert!(texts.len() > whole + 1, "the part's pieces were asked again: {texts:#?}");
  let kept = ground.app.store.rendering(60).unwrap().expect("the Korean side is kept");
  assert!(kept.body.trim_end().ends_with('.'), "the Korean side is whole: {}", kept.body);
  assert_eq!(format!("# {}\n\n{}", kept.title, kept.body), korean_of(&part).trim_end());
  assert_eq!(ground.app.store.item(item.id).unwrap().languages, ["ko", "en"]);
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

/// A road that cannot be read is no fault of the item's: agency not being reached for it hands the try back
/// uncounted, and a refusal agency answers counts it as any other failure — either way the next pull asks the
/// item again (`docs/api.md`, 「The deep dive」).
#[tokio::test]
async fn a_run_agency_refuses_at_its_road_goes_back_uncounted_or_counts_its_try() {
  for (refused, counted) in [(503, 0), (422, 1)] {
    let ground = support::ground(|s| s.retry_minutes = 60).await;
    support::first_recipients(&ground.app).await;
    let item = ground
      .app
      .store
      .ask("it", "example.org/a", "A", "https://example.org/a", Shape::Investigation)
      .unwrap();
    ground.world.lock().unwrap().role_answers.push_back(refused);
    file(&ground, 1, 9, format!("# An investigation\n\n## {}\n\nIt is.\n", answer_heading()));
    file(&ground, 2, 10, format!("# An investigation\n\n## {}\n\nIt is.\n", answer_heading()));

    settle(&ground).await;
    let waiting = ground.app.store.item(item.id).unwrap();
    assert_eq!((waiting.state, waiting.tries), (ItemState::Waiting, counted), "{refused}");
    assert_eq!(waiting.retry_at.is_some(), counted > 0, "{refused}");
    assert!(
      ground.app.store.research_run(1).is_ok(),
      "the run was refused with what agency said, not left standing"
    );
    assert!(ground.run_slots().is_empty(), "{refused} started no slot");

    let tries = ground.app.store.runs(Some(item.id), None, None, 10).unwrap().items;
    assert_eq!(tries.len(), 1, "{refused}");

    if counted == 0 {
      // What agency was not reached for is no failure of the item's: the next pull asks it again at once.
      for handle in tick(&ground.app).await {
        handle.await.unwrap();
      }
      let reported = ground.app.store.item(item.id).unwrap();
      assert_eq!((reported.state, reported.tries), (ItemState::Reported, 1), "{refused}");
      let again = ground.app.store.runs(Some(item.id), None, None, 10).unwrap().items;
      assert_eq!(again.len(), 2, "the try was taken again");
      continue;
    }

    // What agency refused counts the try, and the item waits its retry like any other failure.
    assert!(ground.app.store.item(item.id).unwrap().retry_at.is_some(), "{refused}");
    assert_eq!(ground.app.store.running_count().unwrap(), 0, "{refused}");
  }
}

#[tokio::test]
async fn a_run_whose_turn_agency_cannot_carry_is_cut_and_asked_again_at_once_uncounted() {
  let ground = support::ground(|s| s.retry_minutes = 60).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/c", "C", "https://example.org/c", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().turns_lost.insert(1);
  file(&ground, 2, 9, format!("# An investigation\n\n## {}\n\nIt is.\n", answer_heading()));

  settle(&ground).await;
  let cut = ground.app.store.research_run(1).unwrap();
  assert_eq!(cut.outcome.as_deref(), Some("cut"));
  assert!(cut.error.unwrap().contains("503"));
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!((waiting.state, waiting.tries, waiting.retry_at), (ItemState::Waiting, 0, None));
  assert!(waiting.error.unwrap().contains("not counted"));

  settle(&ground).await;
  let reported = ground.app.store.item(item.id).unwrap();
  assert_eq!((reported.state, reported.tries), (ItemState::Reported, 1));
  let tries = ground.app.store.runs(Some(item.id), None, None, 10).unwrap().items;
  let states: Vec<&str> = tries.iter().map(|r| r.state.as_str()).collect();
  assert_eq!(states, ["closed", "cut"]);
}

#[tokio::test]
async fn an_item_failing_past_its_retries_is_stuck_told_once_handed_to_the_repair_worker_and_still_asked() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/b", "B", "https://example.org/b", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().failing.extend(1..=5);
  for _ in 0..4 {
    settle(&ground).await;
  }
  let stuck = ground.app.store.item(item.id).unwrap();
  assert_eq!((stuck.state, stuck.tries, stuck.repair_item_id), (ItemState::Stuck, 4, None));
  assert!(orders(&ground).is_empty(), "not told until the repair's filing outcome is known");

  // The next pass files the repair, and tells the recipients once the filing is known.
  settle(&ground).await;
  let items = ground.world.lock().unwrap().job_items.clone();
  assert_eq!(items.len(), 1);
  let repair = &items[0];
  assert_eq!(
    (repair["queueName"].as_str(), repair["assigneeName"].as_str()),
    (Some("todo"), Some("bmo-research"))
  );
  assert_eq!(repair["labels"]["lane"], "repair");
  assert_eq!(repair["labels"]["research-item"], item.id.to_string().as_str());
  assert!(repair["title"].as_str().unwrap().contains("B"));
  assert!(repair.get("brief").is_none(), "the job service refuses a raise naming brief");
  let goal = repair["goal"].as_str().unwrap();
  assert!(goal.contains("https://example.org/b") && goal.contains("research run 4"), "{goal}");
  assert!(goal.contains("wrote nothing") && goal.contains(&format!("PATCH /queue/{}", item.id)));
  assert_eq!(run_ids(&ground).len(), 5, "a stuck item is asked again on its retry wait");
  let still = ground.app.store.item(item.id).unwrap();
  assert_eq!((still.state, still.tries, still.repair_item_id), (ItemState::Stuck, 5, Some(601)));
  let told = orders(&ground);
  assert_eq!(told.len(), 1, "it is told once");
  let expected = words::fill(&words::report().stuck, &[("name", "B"), ("tries", "4")]);
  assert_eq!(told[0]["said"]["order"], expected.as_str());

  // The fix lands without a word: the next try files its document and the item is reported.
  file(&ground, 6, 9, format!("# An investigation\n\n## {}\n\nIt is.\n", answer_heading()));
  settle(&ground).await;
  assert_eq!(ground.world.lock().unwrap().job_items.len(), 1, "one repair for the stretch");
  let reported = ground.app.store.item(item.id).unwrap();
  assert_eq!((reported.state, reported.repair_item_id), (ItemState::Reported, Some(601)));
}

#[tokio::test]
async fn a_stuck_item_whose_repair_cannot_reach_the_queue_is_told_the_repair_failed() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/b", "B", "https://example.org/b", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().job_failing = true;
  ground.world.lock().unwrap().failing.extend(1..=5);
  for _ in 0..4 {
    settle(&ground).await;
  }
  let stuck = ground.app.store.item(item.id).unwrap();
  assert_eq!((stuck.state, stuck.tries, stuck.repair_item_id), (ItemState::Stuck, 4, None));
  assert!(orders(&ground).is_empty(), "not told until the repair's filing outcome is known");

  // The next pass tries to file the repair; the job service refuses it, so the recipients are told the
  // repair failed, not that it was handed off.
  settle(&ground).await;
  assert!(ground.world.lock().unwrap().job_items.is_empty(), "the repair did not reach the queue");
  let told = orders(&ground);
  assert_eq!(told.len(), 1, "it is told once");
  let expected = words::fill(&words::report().stuck_failed, &[("name", "B"), ("tries", "4")]);
  assert_eq!(told[0]["said"]["order"], expected.as_str());
  let kinds: Vec<String> = ground.app.store.reports(item.id).unwrap().into_iter().map(|r| r.1).collect();
  assert_eq!(kinds, ["stuck_failed"], "the failure notice is kept under its own kind");
}

/// Two items of two categories, each stuck with no run of its own so each is a group of its own, their repairs
/// not yet tried: each category is stopped as its item turns stuck, and both run again at the end.
async fn two_stuck_groups(ground: &Ground) -> (Item, Item) {
  support::first_recipients(&ground.app).await;
  ground.world.lock().unwrap().failing.extend(1..=60);
  let mut items = Vec::new();
  for (category, key, name) in [("it", "example.org/b", "B"), ("security", "example.org/c", "C")] {
    let item = ground
      .app
      .store
      .ask(category, key, name, &format!("https://{key}"), Shape::Investigation)
      .unwrap();
    for _ in 0..4 {
      settle(ground).await;
    }
    let stuck = ground.app.store.item(item.id).unwrap();
    assert_eq!((stuck.state, stuck.repair_item_id), (ItemState::Stuck, None), "item {}", item.id);
    ground.app.store.set_running(&[category.into()], Running::Stopped).unwrap();
    items.push(item);
  }
  assert!(orders(ground).is_empty(), "not told until the repairs' filing outcomes are known");
  ground
    .app
    .store
    .set_running(&["it".into(), "security".into()], Running::Running)
    .unwrap();
  let second = items.pop().unwrap();
  (items.pop().unwrap(), second)
}

fn told_names(ground: &Ground) -> Vec<String> {
  let mut names: Vec<String> = orders(ground)
    .iter()
    .map(|order| order["said"]["order"].as_str().unwrap_or_default().to_string())
    .collect();
  names.sort();
  names
}

#[tokio::test]
async fn groups_refused_for_different_reasons_over_many_passes_are_each_told_the_failure_once() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  let (first, second) = two_stuck_groups(&ground).await;
  {
    let mut world = ground.world.lock().unwrap();
    world.job_failing = true;
    world.job_reasons_differ = true;
  }
  for _ in 0..4 {
    settle(&ground).await;
  }
  assert!(ground.world.lock().unwrap().job_refusals >= 6, "every pass asked the job service again");
  let told = told_names(&ground);
  assert_eq!(told.len(), 2, "each group is told once, however its reason changes: {told:?}");
  for item in [&first, &second] {
    let reports = ground.app.store.reports(item.id).unwrap();
    assert_eq!(reports.len(), 1, "item {}", item.id);
    assert_eq!(reports[0].1, "stuck_failed");
  }
}

#[tokio::test]
async fn groups_refused_for_the_same_reason_are_each_told_the_failure_once() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  let (first, second) = two_stuck_groups(&ground).await;
  ground.world.lock().unwrap().job_failing = true;
  for _ in 0..3 {
    settle(&ground).await;
  }
  let told = told_names(&ground);
  assert_eq!(told.len(), 2, "the second group is told too, not only the first: {told:?}");
  for item in [&first, &second] {
    let kinds: Vec<String> = ground.app.store.reports(item.id).unwrap().into_iter().map(|r| r.1).collect();
    assert_eq!(kinds, ["stuck_failed"], "item {}", item.id);
  }
}

#[tokio::test]
async fn a_group_whose_repair_is_filed_does_not_have_the_failing_group_told_again() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  let (first, second) = two_stuck_groups(&ground).await;
  ground.world.lock().unwrap().job_refused.insert(first.id.to_string());
  for _ in 0..4 {
    settle(&ground).await;
  }
  let world_items = ground.world.lock().unwrap().job_items.len();
  assert_eq!(world_items, 1, "the other group's repair reached the queue once");
  let filed = ground.app.store.item(second.id).unwrap();
  assert!(filed.repair_item_id.is_some());
  let kinds =
    |id| -> Vec<String> { ground.app.store.reports(id).unwrap().into_iter().map(|r| r.1).collect() };
  assert_eq!(kinds(first.id), ["stuck_failed"], "the failing group is told once");
  assert_eq!(kinds(second.id), ["stuck"], "the filed group is told it was handed off, once");
}

#[tokio::test]
async fn a_stopped_categorys_stuck_item_is_left_unrepaired_and_untold_until_the_category_runs_again() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/b", "B", "https://example.org/b", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().failing.extend(1..=5);
  for _ in 0..4 {
    settle(&ground).await;
  }
  let stuck = ground.app.store.item(item.id).unwrap();
  assert_eq!((stuck.state, stuck.tries, stuck.repair_item_id), (ItemState::Stuck, 4, None));

  // The category is stopped: its stuck item is left as it stands — no repair filed, nobody told.
  ground.app.store.set_running(&["it".into()], Running::Stopped).unwrap();
  settle(&ground).await;
  settle(&ground).await;
  assert!(
    ground.world.lock().unwrap().job_items.is_empty(),
    "a stopped category's stuck item is repaired no more"
  );
  assert!(orders(&ground).is_empty(), "a stopped category's stuck item is told no more");
  let still = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (still.state, still.repair_item_id),
    (ItemState::Stuck, None),
    "it stands stuck and unrepaired"
  );

  // Resumed, the repair is filed and the recipients told, as for any running category.
  ground.app.store.set_running(&["it".into()], Running::Running).unwrap();
  settle(&ground).await;
  let filed = ground.world.lock().unwrap().job_items.len();
  assert_eq!(filed, 1, "the repair is filed once the category runs again");
  assert_eq!(orders(&ground).len(), 1, "the recipients are told once");
}

#[tokio::test]
async fn a_stuck_item_leaves_only_by_dismissal_and_is_asked_again_afresh() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 0;
  })
  .await;
  let store = &ground.app.store;
  let item = store
    .ask("it", "example.org/s", "S", "https://example.org/s", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().failing.extend(1..=3);
  settle(&ground).await;
  assert_eq!(store.item(item.id).unwrap().state, ItemState::Stuck);
  settle(&ground).await;
  let repaired = store.item(item.id).unwrap();
  assert_eq!(
    (repaired.state, repaired.tries, repaired.repair_item_id),
    (ItemState::Stuck, 2, Some(601))
  );

  let again = store.ask_again(item.id).unwrap();
  assert_eq!(
    (again.state, again.tries, again.retry_at, again.repair_item_id),
    (ItemState::Waiting, 0, None, None)
  );
  settle(&ground).await;
  assert_eq!(store.item(item.id).unwrap().state, ItemState::Stuck, "stuck anew after its retries");
  assert!(store.ask_again(item.id).is_ok());
  assert!(store.ask_again(item.id).is_err(), "only a stuck item is asked again");

  ground.world.lock().unwrap().failing.extend(4..=9);
  settle(&ground).await;
  store.dismiss(item.id).unwrap();
  let asked = run_ids(&ground).len();
  settle(&ground).await;
  settle(&ground).await;
  assert_eq!(store.item(item.id).unwrap().state, ItemState::Dismissed);
  assert_eq!(run_ids(&ground).len(), asked, "a dismissed item is asked no more");
}

#[tokio::test]
async fn an_advisory_tells_each_touched_repository_s_worker_its_part_and_the_recipients_the_whole() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  store
    .add_recipient("security", RecipientKind::Agent, None, Some("watcher"), "added")
    .unwrap();
  for (component, repository, worker) in [
    ("libexample", "services/alpha", Some("worker-a")),
    ("libexample", "services/beta", None),
  ] {
    store
      .add_stack_row(
        &NewStackRow {
          component: component.into(),
          version: Some("1.4.1".into()),
          place: None,
          repository: Some(repository.into()),
          worker: worker.map(String::from),
        },
        support::account(),
      )
      .unwrap();
  }
  let item = store
    .ask("security", "example.org/sa-1", "SA-1", "https://example.org/sa-1", Shape::Advisory)
    .unwrap();
  let w = &words::document().advisory[0];
  let flaw = &words::document().sections.advisory[0];
  let document = format!(
    "# SA-1\n\n## {flaw}\n\nIt overflows.\n\n| {} | {} | {} | {} | {} |\n|---|---|---|---|---|\n| libexample | 1.4.1 | services/alpha | node-a | {} |\n| libexample | 1.4.1 | services/beta | | {} |\n\n## {}\n\n1. upgrade\n",
    w.component, w.version, w.repository, w.host, w.touched, w.yes, w.yes, w.plan_heading
  );
  file(&ground, 1, 77, document);

  settle(&ground).await;

  let query = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(
    query.contains("libexample 1.4.1 (services/alpha)"),
    "the stack is in the question: {query}"
  );
  assert!(
    query.contains("The oldest recorded component is libexample 1.4.1"),
    "the age floor is in the question: {query}"
  );
  let filed = store.item(item.id).unwrap();
  assert_eq!(filed.state, ItemState::Fit);
  assert_eq!(filed.touches.as_deref(), Some("services/alpha, node-a, services/beta"));

  let room = orders(&ground);
  assert_eq!(room.len(), 1);
  let room_notice = room[0]["said"]["order"].as_str().unwrap();
  assert!(room_notice.contains("services/beta"));
  for data in [
    "services/alpha",
    "node-a",
    "services/beta",
    "SA-1",
    words::document().advisory[0].plan_heading.as_str(),
  ] {
    assert!(room_notice.contains(data), "{data} missing from the whole notice: {room_notice}");
  }
  assert_eq!(
    research_server::reading::first_sentence(&words::report().touches),
    words::report().touches.trim(),
    "the touches line is the advisory's data alone"
  );
  assert_eq!(
    room_notice.lines().count(),
    4,
    "the room's notice carries its data alone, with no instruction sentence: {room_notice}"
  );
  // An agent's notice goes out on a task of its own, its report row kept once agency answers the turn.
  for _ in 0..500 {
    if store
      .reports(item.id)
      .unwrap()
      .iter()
      .filter(|(who, _, _)| who.starts_with("agent:"))
      .count()
      == 2
    {
      break;
    }
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  assert!(
    ground.asked("agency").iter().all(|a| !a.path.contains("@worker")),
    "no turn goes to a worker's address"
  );
  let part = ground.turns_named(&format!("research-notice-{}-worker-a", item.id));
  assert_eq!(part.len(), 1);
  let prompt = part[0]["prompt"].as_str().unwrap();
  assert!(prompt.contains("services/alpha") && !prompt.contains("services/beta"), "{prompt}");
  for data in [
    "Security notice:",
    "SA-1",
    "libexample 1.4.1 node-a",
    "https://share.example/d77",
    words::document().advisory[0].plan_heading.as_str(),
  ] {
    assert!(prompt.contains(data), "{data} missing from the worker's part: {prompt}");
  }
  for instruction in ["not an order", "your own rules", "what you do with it"] {
    assert!(!prompt.contains(instruction), "the worker's turn carries its data alone: {prompt}");
  }
  assert_eq!(
    prompt.lines().count(),
    4,
    "the worker's part is its data alone, with no instruction sentence: {prompt}"
  );
  let whole = ground.turns_named(&format!("research-notice-{}-watcher", item.id));
  assert_eq!(whole.len(), 1);
  assert_eq!(whole[0]["prompt"], room[0]["said"]["order"]);
  let reports = store.reports(item.id).unwrap();
  assert!(reports.contains(&("agent:worker-a".into(), "part".into(), "sent".into())));

  // Each notice is a run of the worker role at its repository's checkout, on a slot asked for it alone.
  let slots: Vec<Value> = ground
    .asked_path("agency", "POST", "/slot-requests")
    .into_iter()
    .map(|a| a.body)
    .filter(|b| b["role"] == "worker")
    .collect();
  assert_eq!(slots.len(), 2, "one slot for each agent told: {slots:?}");
  let slot = slots.iter().find(|b| b["placeKey"] == "worker-a").unwrap();
  assert_eq!(
    (slot["path"].as_str(), slot["source"].as_str(), slot["owner"].as_str()),
    (
      Some(support::checkout_of("worker-a").as_str()),
      Some("notice"),
      Some(format!("research:notice:{}", item.id).as_str())
    )
  );
  let key = slot["requestKey"].as_str().unwrap();
  assert!(key.starts_with(&format!("research:notice:{}:worker-a:", item.id)), "{key}");
  assert_ne!(slots[0]["requestKey"], slots[1]["requestKey"], "no two notices share a key");
  let started: Vec<Value> = ground
    .asked_path("agency", "POST", "/sessions")
    .into_iter()
    .filter(|a| a.path == "/sessions" && a.body["slot"].is_string() && a.body.get("line").is_none())
    .map(|a| a.body)
    .collect();
  assert_eq!(started.len(), 2);
  for session in &started {
    assert_eq!(
      session.as_object().unwrap().len(),
      2,
      "a notice's session names its scope and slot: {session}"
    );
  }
  let worker_sessions = ground.asked_path("agency", "DELETE", "/sessions/worker@run:");
  assert_eq!(worker_sessions.len(), 2, "each notice's session is ended");
  assert!(store.notice_holds().unwrap().is_empty(), "nothing of a notice is held once it is told");
}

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
  // `it` ran a try a moment ago and now holds an item moved to its front; security has not run at all.
  let it = store.ask("it", "example.org/i", "I", "https://example.org/i", Shape::Manual).unwrap();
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
  assert_eq!(store.item(it.id).unwrap().tries, 1, "it waits its turn");
}

#[tokio::test]
async fn a_stopped_category_starts_no_run_and_the_least_recent_category_goes_first() {
  let ground = support::ground(|_| {}).await;
  let store = &ground.app.store;
  store.set_running(&["it".into()], Running::Stopped).unwrap();
  let it = store.ask("it", "example.org/i", "I", "https://example.org/i", Shape::Manual).unwrap();
  settle(&ground).await;
  assert!(run_ids(&ground).is_empty(), "a stopped category asked no run");
  store.set_running(&support::category_names(store), Running::Running).unwrap();

  // `it` ran a try a moment ago; security has not run at all, so it goes first.
  let (run, _) = store.start_try("it", &[it.id]).unwrap().unwrap();
  store.end_run(run, "refused", None, Some("earlier")).unwrap();
  store.fail_try(run, "earlier", 0, false).unwrap();
  let sec = store
    .ask("security", "example.org/s", "S", "https://example.org/s", Shape::Advisory)
    .unwrap();
  let handles = tick(&ground.app).await;
  assert_eq!(handles.len(), 1, "one run at a time");
  for handle in handles {
    handle.await.unwrap();
  }
  let first = &ground.turns_named("research-1")[0];
  assert!(first["prompt"].as_str().unwrap().contains("https://example.org/s"));
  assert_eq!(store.item(sec.id).unwrap().tries, 1);
  assert_eq!(store.item(it.id).unwrap().tries, 1, "it waits its turn");
}

#[tokio::test]
async fn a_restarted_daemon_cuts_the_runs_it_left_open_and_takes_up_its_tries() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  let store = &ground.app.store;
  let asked = store
    .ask("it", "example.org/r1", "R1", "https://example.org/r1", Shape::Investigation)
    .unwrap();
  let never = store
    .ask("it", "example.org/r2", "R2", "https://example.org/r2", Shape::Investigation)
    .unwrap();
  let open = |tells: bool, room: Option<i64>| {
    store
      .open_research_run(&NewResearchRun {
        owner: None,
        key: "search",
        line: "search",
        query: "R1",
        language: None,
        asker: None,
        asked_by: None,
        options: None,
        room_id: room,
        provider: "registered",
        model: "flash-next",
        branches_allowed: 0,
        tells,
        preset: None,
        nodes: None,
      })
      .unwrap()
  };
  let research = open(false, None);
  store.hold(research, "session", "voyager@run:9").unwrap();
  let asked_by_room = open(true, Some(5));
  store.keep_research_turn(asked_by_room, "research-2", Some("Half of it.")).unwrap();
  let (run, _) = store.start_try("it", &[asked.id]).unwrap().unwrap();
  store.keep_run_id(run, research).unwrap();
  store.start_try("it", &[never.id]).unwrap().unwrap();

  let asked_before = run_ids(&ground).len();
  assert_eq!(research_server::runner::sweep(&ground.app).await, 2);
  take_up(&ground.app);
  for _ in 0..100 {
    if store.item(asked.id).unwrap().state == ItemState::Waiting {
      break;
    }
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
  }
  tokio::time::sleep(std::time::Duration::from_millis(50)).await;

  let cut = store.research_run(research).unwrap();
  assert_eq!((cut.state, cut.outcome.as_deref()), (ResearchRunState::Closed, Some("cut")));
  assert!(
    ground.world.lock().unwrap().owners_released.is_empty(),
    "a run holds nothing that is given back by an owner: only a notice's slot is"
  );
  // A start ends each session a cut run held once its turn is over, however long that takes.
  until("the cut run's session ended", || {
    store.holds(research).unwrap().is_empty()
      && ground.asked_path("agency", "DELETE", "/sessions/voyager@run:9").len() == 1
  })
  .await;
  assert!(store.holds(research).unwrap().is_empty(), "nothing of the run is kept held");
  let told = orders(&ground);
  assert_eq!(told.len(), 1, "a run the deep dive asked tells no room");
  assert_eq!(
    (told[0]["room"].as_i64(), told[0]["kind"].as_str()),
    (Some(5), Some("research-ended:2"))
  );
  assert!(told[0]["said"]["order"].as_str().unwrap().contains("Half of it."));
  assert!(told[0].get("run").is_none());

  let retried = store.item(asked.id).unwrap();
  assert_eq!(
    (retried.state, retried.tries, retried.retry_at),
    (ItemState::Waiting, 0, None),
    "uncounted"
  );
  let tries = store.runs(Some(asked.id), None, None, 10).unwrap().items;
  assert_eq!(tries[0].state.as_str(), "cut");
  assert_eq!(
    run_ids(&ground).len(),
    asked_before,
    "a try whose run was asked is carried on that run, not asked again"
  );
  let waiting = store.item(never.id).unwrap();
  assert_eq!((waiting.state, waiting.tries), (ItemState::Waiting, 0));
}

#[tokio::test(start_paused = true)]
async fn a_translation_answered_past_ten_minutes_is_waited_on_with_no_clock() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().translation_wait_ms = 700_000;
  let asked = tokio::time::Instant::now();
  let text =
    translate_part(&ground.app.peers, "Korean", "A part whose card is granted late.", "", "Thing-7B")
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
  let read = ground.asked_path("artifact", "GET", "/documents/501/content");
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
  let read = ground.asked_path("artifact", "GET", "/documents/501").len();

  assert_eq!(redraw_filed(&ground.app).await, 0);
  assert_eq!(
    ground.asked_path("artifact", "GET", "/documents/501").len(),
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

/// The page-check turns agency was sent for research run `run`.
fn check_turns(ground: &Ground, run: i64) -> Vec<Value> {
  let stem = format!("research-{run}-check");
  ground
    .asked("agency")
    .into_iter()
    .filter(|a| {
      a.method == "POST"
        && a.path.ends_with("/messages")
        && a.body["name"].as_str().is_some_and(|name| name.starts_with(&stem))
    })
    .map(|a| a.body)
    .collect()
}

/// The manual's reproduction plan's heading, as its section's heading says it.
fn plan_heading() -> String {
  format!("9. {}", words::document().manual[0].plan_heading)
}

#[tokio::test]
async fn a_whole_page_is_checked_once_in_a_session_of_its_own_and_its_report_told_once_it_passes() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));

  settle(&ground).await;

  assert!(
    ground.asked_path("agency", "POST", "/slot-requests").is_empty(),
    "a page check asks no slot"
  );
  let sessions: Vec<_> = ground
    .asked_path("agency", "POST", "/sessions")
    .into_iter()
    .filter(|a| a.path == "/sessions")
    .collect();
  let session = &sessions.last().unwrap().body;
  let system = session["systemPrompt"].as_str().unwrap();
  assert!(
    system.contains("## The review"),
    "the page check's rules are its instructions: {system}"
  );
  assert_eq!(session["toolsAllowed"], serde_json::json!([]), "the page check reads no tool");
  assert!(session.get("demandId").is_none(), "agency asks the page check's card");
  assert_eq!(
    (
      session["scope"].as_str(),
      session["role"].as_str(),
      session["provider"].as_str(),
      session["model"].as_str()
    ),
    (Some("role"), Some("voyager"), Some("registered"), Some("flash-next")),
    "the check goes out on the run's own road, in a session of its own"
  );
  assert!(session.get("slot").is_none(), "a check's session is started on a seat, not on a slot");
  let asked = check_turns(&ground, 1);
  assert_eq!(asked.len(), 1);
  let prompt = asked[0]["prompt"].as_str().unwrap();
  let check = &words::runner().check;
  assert!(prompt.starts_with(&check.question), "{prompt}");
  for part in [&check.english, &check.korean, &check.english_narration, &check.korean_narration] {
    assert!(prompt.contains(&format!("==== {part} ====")), "{part} is handed: {prompt}");
  }
  assert!(
    prompt.contains("# Report 501") && prompt.contains(&format!("# {KO}Report 501")),
    "{prompt}"
  );
  assert!(
    prompt.contains(SCRIPT) && prompt.contains(&translated(SCRIPT)),
    "both narrations: {prompt}"
  );
  assert!(logged(&ground, "check").iter().any(|text| text == "The page check passed the page."));
  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!((told.state, told.pending.clone()), (ItemState::Fit, Vec::<String>::new()));
  assert_eq!(orders(&ground).len(), 1, "told after the page check");
  let asked = ground.world.lock().unwrap().asked.clone();
  let checked = asked
    .iter()
    .position(|a| a.body["name"].as_str().is_some_and(|name| name.starts_with("research-1-check")));
  let told = asked.iter().position(|a| a.unit == "receiver" && a.path == "/instructions");
  assert!(checked.is_some() && checked < told, "the page check comes before the report");
  assert_eq!(ground.rewrites(501).len(), 1, "a page that passes is not drawn again");

  settle(&ground).await;
  assert_eq!(check_turns(&ground, 1).len(), 1, "the page is checked once");
}

#[tokio::test]
async fn a_page_check_s_english_fix_redraws_that_section_alone_and_translates_only_its_rewrite() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  let rewrite = format!("## {}\n\n- re-measure at 38.6 tokens/s on n3", plan_heading());
  ground.world.lock().unwrap().check = Some(format!(
    "FIX: en {}\nWHY: The figure differs from its source.\n{rewrite}\n",
    plan_heading()
  ));

  settle(&ground).await;

  let asks = translations(&ground);
  let before = asks.len() - 1;
  assert_eq!(asks[before]["text"], sent(&rewrite).as_str(), "the rewrite alone is translated");
  assert_eq!(asks[before]["note"], note("Thing-7B").as_str());
  assert!(asks[..before].iter().all(|a| a["text"] != sent(&rewrite).as_str()));
  let english = ground.app.store.page_text(501, "body-en").unwrap().unwrap();
  assert!(english.contains("38.6 tokens/s") && !english.contains("- re-measure\n"), "{english}");
  let first = english_body(501, &manual_document());
  let opening = &first[..first.find(&format!("## {}", plan_heading())).unwrap()];
  assert!(english.starts_with(opening), "the sections before it stand as they were");
  let korean = ground.app.store.rendering(501).unwrap().unwrap();
  assert!(korean.body.contains(korean_of(&rewrite).trim()), "{}", korean.body);
  let rewrites = ground.rewrites(501);
  assert_eq!(rewrites.len(), 1, "drawn once, with the Korean side and the fix");
  let html = rewrites[0]["html"].as_str().unwrap();
  assert!(html.contains("38.6 tokens/s"), "{html}");
  let item = ground.app.store.item(item.id).unwrap();
  assert_eq!((item.state, item.pending.clone()), (ItemState::Fit, Vec::<String>::new()));
  assert_eq!(orders(&ground).len(), 1);
  let check = ground.app.store.check(501).unwrap().unwrap();
  assert_eq!(check.applied, [0]);
  assert!(logged(&ground, "check").iter().any(|text| text.starts_with("The English section")));
}

#[tokio::test]
async fn a_page_check_s_korean_fix_keeps_the_checker_s_korean_and_asks_no_translation() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  let rewrite = format!("## {KO}{}\n\n{KO}- re-measured by hand", plan_heading());
  ground.world.lock().unwrap().check =
    Some(format!("FIX: ko {}\nWHY: It reads as machine output.\n{rewrite}\n", plan_heading()));

  settle(&ground).await;

  let asked = translations(&ground).len();
  let korean = ground.app.store.rendering(501).unwrap().unwrap();
  assert!(korean.body.contains(&rewrite), "{}", korean.body);
  assert!(!korean.body.contains(&format!("{KO}- re-measure\n")), "the section it replaced is gone");
  assert!(ground.app.store.page_text(501, "body-en").unwrap().is_none(), "the English stands");
  let html = ground.rewrites(501).last().unwrap()["html"].as_str().unwrap().to_string();
  assert!(html.contains("re-measured by hand"), "{html}");
  let english_side = &html[html.find("<article data-language=\"en\"").unwrap()..];
  assert!(!english_side.contains("re-measured by hand"), "the English side is not touched");
  settle(&ground).await;
  assert_eq!(translations(&ground).len(), asked, "nothing more is translated");
  assert_eq!(orders(&ground).len(), 1);
}

#[tokio::test]
async fn a_page_check_s_narration_fix_makes_that_sound_again_under_the_check_s_name() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  let words = format!("{KO}Thing-7B fits one card.");
  ground.world.lock().unwrap().check =
    Some(format!("FIX: narration-ko\nWHY: It reads as machine output.\n{words}\n"));

  settle(&ground).await;

  assert_eq!(ground.spoken(), [translated(SCRIPT), SCRIPT.to_string(), words.clone()]);
  // The voice unit answers a repeat of a key with the synthesis done under it: the rewrite is asked under a
  // key counted anew, so it is spoken rather than answered with the first sound.
  assert_eq!(ground.synthesis_keys(), ["research:501:ko", "research:501:en", "research:501:ko:1"]);
  assert_eq!(ground.world.lock().unwrap().syntheses.len(), 3);
  let names: Vec<String> =
    ground.world.lock().unwrap().attachments.iter().map(|a| a.name.clone()).collect();
  assert_eq!(names, ["narration-ko.ogg", "narration-en.ogg", "narration-reviewed-ko.ogg"]);
  let html = ground.rewrites(501).last().unwrap()["html"].as_str().unwrap().to_string();
  assert!(
    html.contains("attachment:narration-reviewed-ko.ogg") && html.contains("attachment:narration-en.ogg")
  );
  assert!(!html.contains("attachment:narration-ko.ogg"), "the band plays the check's sound");
  assert_eq!(ground.app.store.page_text(501, "narration-ko").unwrap(), Some(words));
  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (told.state, told.narrations.clone()),
    (ItemState::Fit, vec!["ko".to_string(), "en".to_string()])
  );
  assert_eq!(orders(&ground).len(), 1);
}

#[tokio::test]
async fn a_page_check_that_does_not_answer_holds_the_report_and_is_asked_again_on_the_retry_wait() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().check_failing = true;

  settle(&ground).await;

  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (waiting.state, waiting.pending.clone()),
    (ItemState::Finishing, vec!["check".to_string()])
  );
  assert!(orders(&ground).is_empty(), "nobody is told before the page check");
  assert!(
    logged(&ground, "check")
      .iter()
      .any(|text| text.starts_with("The page check is pending:"))
  );
  let asked = translations(&ground).len();

  ground.world.lock().unwrap().check_failing = false;
  settle(&ground).await;

  let turns = check_turns(&ground, 1);
  assert_eq!(turns.len(), 2);
  assert_eq!(turns[0]["name"], "research-1-check-1", "each ask runs under a name of its own");
  assert_eq!(
    turns[1]["name"], "research-1-check-2",
    "a stop over an earlier name cannot refuse this one"
  );
  assert_eq!(translations(&ground).len(), asked, "the Korean side is not asked again");
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Fit);
  assert_eq!(orders(&ground).len(), 1);
}

/// The names of a page's check's turns, in the order they were asked.
fn check_names(ground: &Ground) -> Vec<String> {
  check_turns(ground, 1)
    .into_iter()
    .map(|t| t["name"].as_str().unwrap_or_default().to_string())
    .collect()
}

#[tokio::test]
async fn a_page_check_that_wrote_nothing_asks_again_under_a_fresh_turn_name() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().check_failing = true;

  settle(&ground).await;
  assert_eq!(ground.app.store.item(item.id).unwrap().pending, ["check"]);
  ground.world.lock().unwrap().check_failing = false;
  settle(&ground).await;

  assert_eq!(check_names(&ground), ["research-1-check-1", "research-1-check-2"]);
  assert!(
    ground.asked_path("agency", "POST", "/slot-requests").is_empty(),
    "the check asked again asks no slot either"
  );
  assert_eq!(check_turns(&ground, 1).len(), 2, "the check asked again got its turn");
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Fit);
  assert_eq!(orders(&ground).len(), 1);
}

#[tokio::test]
async fn a_page_check_cut_by_a_restart_asks_again_under_a_fresh_turn_name() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().check_holding = true;

  let started = tick(&ground.app).await;
  until("the check's turn", || !check_turns(&ground, 1).is_empty()).await;
  for handle in &started {
    handle.abort();
  }
  ground.world.lock().unwrap().check_holding = false;
  let next = restarted(&ground);
  research_server::runner::sweep(&next).await;
  assert!(
    ground.world.lock().unwrap().owners_released.is_empty(),
    "a restart ends the check's session; it gives back no slot, for it holds none"
  );
  until("the check's session ended", || next.store.closed_holds().unwrap().is_empty()).await;
  assert!(next.store.closed_holds().unwrap().is_empty(), "nothing of the page check is kept held");
  for handle in tick(&next).await {
    handle.await.unwrap();
  }

  assert_eq!(check_names(&ground), ["research-1-check-1", "research-1-check-2"]);
  assert_eq!(check_turns(&ground, 1).len(), 2, "the check asked again got its turn");
  assert_eq!(next.store.item(item.id).unwrap().state, ItemState::Fit);
  assert_eq!(orders(&ground).len(), 1);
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

#[tokio::test]
async fn a_try_asked_again_continues_from_what_the_run_before_it_wrote() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, manual_document());
  ground.world.lock().unwrap().raw.insert(1, tail_only());
  let mapped = CategoryChange {
    preset: Some("default".into()),
    ..CategoryChange::default()
  };
  ground.app.store.change_category("it", &mapped).unwrap();

  settle(&ground).await;

  let first = ground.app.store.research_run(1).unwrap();
  assert_eq!(first.outcome.as_deref(), Some("failed"));
  assert_eq!(first.preset.as_deref(), Some("default"), "a try carries its category's preset");
  let mut changed = ground.app.store.preset("default").unwrap().map;
  changed.nodes.truncate(1);
  changed.links.clear();
  let changed = PresetPut {
    purpose: String::new(),
    map: changed,
  };
  ground.app.store.put_preset("default", &changed).unwrap();
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Waiting);
  let whole = result_text(&ground.world.lock().unwrap().filed[&1]);
  let nodes: String = first
    .nodes
    .iter()
    .flat_map(|map| &map.nodes)
    .map(|node| {
      format!("SECTION: About {}\nNODE: {}\n{}\n\n", node.key, node.key, support::OPENING_PICTURES)
    })
    .collect();
  ground.world.lock().unwrap().whole = Some(whole.replacen("SECTION:", &format!("{nodes}SECTION:"), 1));

  settle(&ground).await;

  let run = ground.app.store.research_run(2).unwrap();
  assert_eq!(run.continues, Some(1));
  assert_eq!(
    (run.preset, run.nodes),
    (first.preset, first.nodes),
    "a run that continues is held to the map the run before it was asked with"
  );
  let run = ground.app.store.research_run(2).unwrap();
  assert!(ground.turns_named("research-2").is_empty(), "no first turn is asked");
  let sessions = ground
    .asked_path("agency", "POST", "/sessions")
    .into_iter()
    .filter(|a| a.path == "/sessions" && a.body["labels"]["research"]["run"] == 2)
    .filter(|a| a.body["toolsAllowed"].as_array().is_some_and(|tools| !tools.is_empty()))
    .count();
  assert_eq!(
    sessions, 4,
    "the rounds' session, the fill's for the nodes run 1 left out, the review's and the narration's: no session is \
     started for a first turn it does not ask"
  );
  for round in &words::runner().rounds["search"].rounds {
    assert!(ground.turns_named(&format!("research-2-{round}")).is_empty(), "run 1 answered {round}");
  }
  let asked = ground.turns_named("research-2-whole");
  assert_eq!(asked.len(), 1);
  assert!(
    asked[0]["prompt"].as_str().unwrap().contains(tail_only().trim()),
    "it goes on from run 1's result"
  );
  let said = ground.app.store.research_log(2).unwrap();
  assert!(
    said
      .iter()
      .any(|line| line.text.starts_with("The research continues from what run 1 wrote")),
    "the run's log says which run it continues"
  );
  assert_eq!((run.outcome.as_deref(), run.document_id.is_some()), (Some("answered"), true));
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Fit);
}

#[tokio::test]
async fn a_continuing_run_asks_the_rounds_after_the_last_its_chain_answered() {
  let ground = support::ground(|_| {}).await;
  let store = &ground.app.store;
  let open = |query: &str| {
    store
      .open_research_run(&NewResearchRun {
        owner: None,
        key: "search",
        line: "search",
        query,
        language: None,
        asker: None,
        asked_by: None,
        options: None,
        room_id: None,
        provider: "registered",
        model: "flash-next",
        branches_allowed: 0,
        tells: false,
        preset: None,
        nodes: None,
      })
      .unwrap()
  };
  let rounds = &words::runner().rounds["search"].rounds;
  let (first, second, third) = (open("q"), open("q"), open("q"));
  store.keep_round_answered(first, "what").unwrap();
  store.keep_round_answered(first, "sources").unwrap();
  store.keep_continues(second, first).unwrap();
  store.keep_continues(third, second).unwrap();
  assert_eq!(research_server::runner::rounds_left(&ground.app, first, rounds), Ok(2));
  assert_eq!(
    research_server::runner::rounds_left(&ground.app, third, rounds),
    Ok(2),
    "read through the chain"
  );
  store.keep_round_answered(second, "facts").unwrap();
  assert_eq!(research_server::runner::rounds_left(&ground.app, third, rounds), Ok(3));
  store.keep_round_answered(third, "final").unwrap();
  assert_eq!(research_server::runner::rounds_left(&ground.app, third, rounds), Ok(rounds.len()));
  assert_eq!(research_server::runner::rounds_left(&ground.app, open("q"), rounds), Ok(0));
  let missing = research_server::runner::rounds_left(&ground.app, 999_999, rounds).unwrap_err();
  assert!(missing.contains("research run 999999") && missing.contains("was not read"), "{missing}");
}

#[tokio::test]
async fn a_narration_s_synthesis_is_asked_under_its_key_and_under_a_new_one_once_it_failed() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().voice_failed.push(1);

  settle(&ground).await;

  assert_eq!(ground.synthesis_keys(), ["research:501:ko", "research:501:en"]);
  assert_eq!(ground.app.store.item(item.id).unwrap().narrations, ["en"]);

  settle(&ground).await;

  assert_eq!(
    ground.synthesis_keys(),
    ["research:501:ko", "research:501:en", "research:501:ko:1"],
    "a failed synthesis is asked anew under a key of its own"
  );
  assert_eq!(ground.world.lock().unwrap().syntheses.len(), 3, "each ask made one synthesis");
  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (told.state, told.narrations.clone()),
    (ItemState::Fit, vec!["ko".to_string(), "en".to_string()])
  );

  // A repeat of a key whose synthesis is done is answered with it, and makes none.
  let (voice, instead) =
    ground.app.peers.ask_synthesis("again", "en", "research:501:en", None).await.unwrap();
  assert_eq!((voice, instead), (2, None));
  assert_eq!(ground.world.lock().unwrap().syntheses.len(), 3);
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
async fn a_filed_korean_side_that_does_not_agree_is_set_aside_and_only_its_broken_part_asked_again() {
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

  let set_aside = ground.app.store.item(item.id).unwrap();
  assert_eq!(set_aside.languages, ["en"]);
  assert!(set_aside.pending.contains(&"korean".to_string()), "{:?}", set_aside.pending);
  let drawn = ground.rewrites(501).last().unwrap().clone();
  assert_eq!(drawn["labels"]["languages"], "en", "drawn without the broken side");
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

#[tokio::test]
async fn a_notice_to_an_agent_with_no_repository_asks_no_slot_and_is_kept_refused() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().repositories_missing.insert("nowhere".into());
  let said = research_server::dive::tell_by_run(
    (&ground.app.peers, &ground.app.store),
    "nowhere",
    "Read this.",
    41,
    "report",
  )
  .await;
  let why = said.unwrap_err();
  assert!(why.contains("no repository nowhere"), "{why}");
  assert!(ground.asked_path("agency", "POST", "/slot-requests").is_empty());
  assert!(ground.app.store.notice_holds().unwrap().is_empty());
}

#[tokio::test]
async fn a_notice_waits_for_its_slot_then_runs_and_gives_everything_back() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().slot_waits = 2;
  research_server::dive::tell_by_run(
    (&ground.app.peers, &ground.app.store),
    "worker-a",
    "Patch it.",
    42,
    "part",
  )
  .await
  .unwrap();
  let moves: Vec<Value> = ground
    .asked_path("agency", "PATCH", "/slot-requests/slot-1")
    .into_iter()
    .map(|a| a.body)
    .collect();
  let admissions = moves.iter().filter(|b| **b == serde_json::json!({})).count();
  assert!(admissions >= 2, "asked for its place until let in: {moves:?}");
  assert!(
    moves.iter().all(|b| b["state"] != "bound"),
    "agency binds the slot at the session's start"
  );
  assert_eq!(moves.last().unwrap()["state"], "finished");
  let turn = &ground.turns_named("research-notice-42-worker-a")[0];
  assert_eq!(turn["prompt"], "Patch it.");
  for part in ["provider", "model", "mapping", "workKey", "cwd"] {
    assert!(turn.get(part).is_none(), "a notice's turn names no {part}");
  }
  let order: Vec<String> = ground
    .asked("agency")
    .into_iter()
    .filter(|a| a.path.starts_with("/sessions/worker@run:") || a.path == "/slot-requests/slot-1")
    .filter(|a| a.method == "DELETE" || a.body["state"] == "finished")
    .map(|a| a.method)
    .collect();
  assert_eq!(order, ["DELETE", "PATCH"], "the session is ended before the slot is given back");
  assert!(ground.app.store.notice_holds().unwrap().is_empty());
}

#[tokio::test]
async fn a_restart_ends_a_notice_s_session_then_gives_back_its_slot() {
  let ground = support::ground(|_| {}).await;
  let store = &ground.app.store;
  store.hold(43, research_server::dive::NOTICE_SLOT, "slot-notice").unwrap();
  store.hold(43, research_server::dive::NOTICE_SESSION, "worker@run:7").unwrap();

  assert_eq!(research_server::runner::sweep(&ground.app).await, 0, "a notice is no run");
  for _ in 0..200 {
    if store.notice_holds().unwrap().is_empty() {
      break;
    }
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  assert!(store.notice_holds().unwrap().is_empty());
  let order: Vec<String> = ground
    .asked("agency")
    .into_iter()
    .filter(|a| a.path == "/sessions/worker@run:7" || a.path == "/slot-requests/slot-notice")
    .map(|a| a.method)
    .collect();
  assert_eq!(order, ["DELETE"], "the slot is given back by its owner, not by its token");
  let order: Vec<String> = ground
    .asked("agency")
    .into_iter()
    .filter(|a| {
      a.path == "/sessions/worker@run:7" || a.path.starts_with("/slot-requests?owner=research%3Anotice")
    })
    .map(|a| format!("{} {}", a.method, a.path))
    .collect();
  assert_eq!(
    order,
    ["DELETE /sessions/worker@run:7", "DELETE /slot-requests?owner=research%3Anotice%3A43"],
    "the session is ended before everything the notice's owner holds is given back"
  );
}

#[tokio::test]
async fn an_advisory_whose_inventory_records_no_version_is_told_no_floor_stands() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  store
    .add_stack_row(
      &NewStackRow {
        component: "libexample".into(),
        version: None,
        place: None,
        repository: Some("services/alpha".into()),
        worker: None,
      },
      support::account(),
    )
    .unwrap();
  store
    .ask("security", "example.org/sa-2", "SA-2", "https://example.org/sa-2", Shape::Advisory)
    .unwrap();
  settle(&ground).await;

  let query = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(query.contains("- libexample unknown (services/alpha)"), "{query}");
  assert!(query.contains("No age floor stands"), "{query}");
}

#[tokio::test]
async fn an_advisory_older_than_the_floor_is_skipped_with_no_document_and_no_notice() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  store
    .add_stack_row(
      &NewStackRow {
        component: "libexample".into(),
        version: Some("1.4.1".into()),
        place: Some("node-a".into()),
        repository: Some("services/alpha".into()),
        worker: None,
      },
      support::account(),
    )
    .unwrap();
  let item = store
    .ask("security", "example.org/sa-3", "SA-3", "https://example.org/sa-3", Shape::Advisory)
    .unwrap();
  ground.world.lock().unwrap().scope = Some("OUT OF SCOPE".into());
  settle(&ground).await;

  let skipped = store.item(item.id).unwrap();
  assert_eq!(skipped.state, ItemState::Skipped);
  let line = skipped.error.clone().unwrap_or_default();
  assert!(line.starts_with("older than the age floor, libexample 1.4.1"), "{line}");
  assert!(skipped.retry_at.is_none(), "a skipped advisory waits for no retry");
  assert!(skipped.document_id.is_none(), "no document stands for it");

  assert_eq!(ground.turns_named("research-1-scope").len(), 1, "the scope is judged before research");
  assert!(ground.turns_named("research-1").is_empty(), "the research is never asked");
  assert!(ground.run_documents().is_empty(), "no document is filed");
  assert!(orders(&ground).is_empty(), "no room is told");
  assert!(
    ground.asked("agency").iter().all(|a| !a.path.contains("research-notice-")),
    "no worker is told either"
  );
}

#[tokio::test]
async fn an_investigation_brings_its_category_s_nearest_reports_into_its_brief_and_names_them() {
  let ground = support::ground(|s| s.retry_minutes = 60).await;
  support::first_recipients(&ground.app).await;
  reported(&ground, "it", "qwen2.5-7b", "Qwen2.5-7B", 811, "Qwen2.5-7B investigation");
  reported(&ground, "it", "qwen3-8b", "Qwen3-8B", 812, "Qwen3-8B investigation");
  reported(&ground, "it", "llama-3-70b", "Llama-3-70B", 813, "Llama-3-70B investigation");
  reported(&ground, "security", "qwen3-cost", "Qwen3 cost", 814, "Qwen3 cost advisory");
  let item = ground
    .app
    .store
    .ask("it", "qwen3-32b", "Qwen3-32B", "https://example.org/qwen3-32b", Shape::Investigation)
    .unwrap();
  let comparison = "It changes Qwen2.5-7B's figures and updates document 811; Qwen3-8B still holds.";
  file(&ground, 1, 900, investigation_document(comparison));

  settle(&ground).await;

  let prompt = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(
    prompt.contains("document 812 \"Qwen3-8B investigation\""),
    "the same family's report is in the brief: {prompt}"
  );
  assert!(
    prompt.contains("document 811 \"Qwen2.5-7B investigation\""),
    "the earlier version is in the brief: {prompt}"
  );
  assert!(prompt.contains("https://share.example/d811"), "its live link is in the brief: {prompt}");
  assert!(prompt.contains(&comparison_heading()), "the section is named: {prompt}");
  assert!(!prompt.contains("document 814"), "another category's report is not brought: {prompt}");
  let family = prompt.find("document 812").unwrap();
  let older = prompt.find("document 811").unwrap();
  let unrelated = prompt.find("document 813").unwrap();
  assert!(
    family < older && older < unrelated,
    "the nearest stands first, the unrelated last: {prompt}"
  );

  let filed = ground.app.store.item(item.id).unwrap();
  assert_eq!(filed.state, ItemState::Reported);
  let written = ground.app.store.research_run(1).unwrap().written.unwrap();
  assert!(written.contains(comparison), "the document names the reports it updates: {written}");
}

#[tokio::test]
async fn an_investigation_with_no_earlier_report_says_none_stands_and_proceeds() {
  let ground = support::ground(|s| s.retry_minutes = 60).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "only-1", "Only-1", "https://example.org/only-1", Shape::Investigation)
    .unwrap();
  let none = "No earlier report in this category stands.";
  file(&ground, 1, 901, investigation_document(none));

  settle(&ground).await;

  let prompt = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(
    prompt.contains("None. No earlier report in this category stands."),
    "the brief says none stands: {prompt}"
  );
  assert!(!prompt.contains("- document "), "no report is named where none stands: {prompt}");
  let filed = ground.app.store.item(item.id).unwrap();
  assert_eq!(filed.state, ItemState::Reported, "the research proceeds without a comparison");
  let written = ground.app.store.research_run(1).unwrap().written.unwrap();
  assert!(written.contains(none), "the document says none stands: {written}");
}

/// A topic's report holding its events table: one day-long event with its place and page, one with a time,
/// one over several days, one the stand-in calendar refuses and one whose date does not read.
fn topic_document() -> String {
  let w = &words::document().events[0];
  format!(
    "# AI events\n\nWhat was found.\n\n## Events\n\n| {} | {} | {} | {} | {} |\n|---|---|---|---|---|\n\
     | Summit A | 2026-11-20 | | Hall 1 | [page](https://example.org/a) |\n\
     | Meetup B | 2026-11-21 19:00 | | Cafe | [page](https://example.org/b) |\n\
     | Week C | 2026-12-01 | 2026-12-03 | | [page](https://example.org/c) |\n\
     | Day refused | 2026-12-05 | | | [page](https://example.org/d) |\n\
     | Someday | soon | | | [page](https://example.org/e) |\n",
    w.title, w.start, w.end, w.place, w.source
  )
}

fn topic(store: &Store, name: &str, calendar: bool) {
  store
    .add_category(
      &bmo_research_client::NewCategory {
        name: name.into(),
        purpose: "AI events in the country".into(),
        shape: bmo_research_client::CategoryShape::Topic,
        cadence_minutes: None,
        gather_minutes: Some(30),
        provider: None,
        model: None,
        instruction: Some("Find AI conferences and meetups announced for the coming months.".into()),
        calendar: calendar.then(|| bmo_research_client::CalendarTarget {
          realm: "mine".into(),
          calendar_id: "work".into(),
        }),
        preset: None,
      },
      support::account(),
    )
    .unwrap();
}

#[tokio::test]
async fn a_topic_with_no_source_runs_on_its_instruction_and_writes_its_dated_findings_to_its_calendar() {
  let ground = support::ground(|_| {}).await;
  let store = &ground.app.store;
  topic(store, "ai-events", true);
  support::first_recipients(&ground.app).await;
  file(&ground, 1, 300, topic_document());

  settle(&ground).await;

  // Nothing waited, so the topic's own standing item led the run, asked the instruction and the events
  // table, and nothing of a source.
  assert_eq!(run_ids(&ground).len(), 1, "one run for the topic");
  let prompt = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_owned();
  assert!(prompt.contains("Find AI conferences and meetups announced for the coming months."));
  assert!(prompt.contains("| Title | Start | End | Place | Source |"));
  assert!(!prompt.contains("came in from the topic's sources"));
  let items = store.queue(Some("ai-events"), &[], None, 10).unwrap().items;
  assert_eq!(items.len(), 1);
  assert_eq!(
    (items[0].name.as_str(), items[0].shape, items[0].state),
    ("AI events in the country", Shape::Topic, ItemState::Reported)
  );
  assert_eq!(orders(&ground).len(), 1, "the report is told once");

  // Each row whose dates read is one event of the calendar the topic names, written for the account owning
  // the topic: a day with no time takes the whole day, a time with no end an hour, a span its last day whole.
  let path = format!("/mine/events?account={}", support::ACCOUNT);
  let written = ground.asked_path("calendar", "POST", &path);
  let events: Vec<(&str, &str, &str, bool)> = written
    .iter()
    .map(|asked| {
      (
        asked.body["title"].as_str().unwrap(),
        asked.body["start"].as_str().unwrap(),
        asked.body["end"].as_str().unwrap(),
        asked.body["allDay"].as_bool().unwrap(),
      )
    })
    .collect();
  assert_eq!(
    events,
    [
      ("Summit A", "2026-11-20T00:00:00", "2026-11-21T00:00:00", true),
      ("Meetup B", "2026-11-21T19:00:00", "2026-11-21T20:00:00", false),
      ("Week C", "2026-12-01T00:00:00", "2026-12-04T00:00:00", true),
      // The calendar refused this one; the run's document stands all the same.
      ("Day refused", "2026-12-05T00:00:00", "2026-12-06T00:00:00", true),
    ]
  );
  assert_eq!(written[0].body["calendarId"], "work");
  assert_eq!(written[0].body["description"], "Hall 1\nhttps://example.org/a");
  // An event is keyed by its topic, its title and its start, so the same finding is the same event.
  let ids: Vec<&str> = written.iter().map(|asked| asked.body["id"].as_str().unwrap()).collect();
  assert!(ids.iter().all(|id| id.starts_with("topic-ai-events-") && id.len() <= 64));
  assert_eq!(ids.iter().collect::<std::collections::BTreeSet<_>>().len(), 4);

  // The next gathering waits the topic's own period: nothing runs again at once.
  settle(&ground).await;
  assert_eq!(run_ids(&ground).len(), 1, "the topic gathered once, no more");
}

#[tokio::test]
async fn a_topic_gathers_what_its_sources_turned_up_under_its_instruction_and_writes_no_calendar_it_names_none()
 {
  let ground = support::ground(|_| {}).await;
  let store = &ground.app.store;
  topic(store, "ai-news", false);
  support::first_recipients(&ground.app).await;
  let found = store
    .ask("ai-news", "example.org/n1", "N1", "https://example.org/n1", Shape::Topic)
    .unwrap();
  file(&ground, 1, 300, topic_document());

  settle(&ground).await;

  let prompt = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_owned();
  assert!(prompt.contains("came in from the topic's sources"));
  assert!(prompt.contains("- N1 — https://example.org/n1"));
  // It names no calendar, so its question asks no events table and nothing is written to one.
  assert!(!prompt.contains("| Title | Start | End | Place | Source |"));
  assert!(ground.asked("calendar").is_empty());
  // The standing item led the run, and what the source turned up is reported with it.
  let items = store.queue(Some("ai-news"), &[], None, 10).unwrap().items;
  assert_eq!(items.len(), 2);
  assert_eq!(store.item(found.id).unwrap().state, ItemState::Reported);
  assert!(
    !prompt.contains("- AI events in the country"),
    "the standing item is the topic, never an item of it"
  );
}
