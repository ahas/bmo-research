//! The narration's sounds: its script asked for, a synthesis waited on however long with its reasons logged, a
//! missing sound logged and asked again on every retry wait, a long script cut to what the speaking service speaks, and
//! the report held until they are attached.

use super::*;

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
  ground.world.lock().unwrap().speech_failing = true;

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

  ground.world.lock().unwrap().speech_failing = false;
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
  ground.world.lock().unwrap().speech_failing = true;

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

  assert_eq!(ground.spoken().len(), 8, "each language on every try");
  let state = page_of(&ground, item.id);
  assert!(state.retry_at.is_some(), "no count of tries gives it up");
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Finishing);
  assert_eq!(ground.rewrites(501).len(), 1, "the Korean side alone");
  assert_eq!(
    orders(&ground).len(),
    unheard(&ground).len(),
    "no report, only the one notice of the failing"
  );
  let waits: Vec<String> = logged(&ground, "filed").into_iter().filter(|t| t.contains("waits")).collect();
  assert_eq!(waits.len(), 1, "what it waits on is said once while it stands: {waits:?}");

  ground.world.lock().unwrap().speech_failing = false;
  settle(&ground).await;

  assert_eq!(ground.spoken().len(), 10);
  let told = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (told.state, told.narrations.clone()),
    (ItemState::Fit, vec!["ko".to_string(), "en".to_string()])
  );
  assert_eq!(page_of(&ground, item.id).narration_tries, 5);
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
  ground.world.lock().unwrap().speech_refusing = true;

  settle(&ground).await;

  let asked = ground.asked_path("speech", "POST", "/syntheses");
  assert_eq!(asked.len(), 2, "each language asked once");
  for synthesis in &asked {
    assert!(
      synthesis.body.get("spoken").is_none(),
      "the speaking service derives the spoken words: {:?}",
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

  ground.world.lock().unwrap().speech_refusing = false;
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
    ground.world.lock().unwrap().speech_refused_names = vec![(name.to_string(), status, code.to_string())];
    let item = ground
      .app
      .store
      .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
      .unwrap();
    file(&ground, 1, 501, narrated(manual_document()));

    settle(&ground).await;

    let asked = ground.asked_path("speech", "POST", "/syntheses");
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
async fn a_missing_english_sound_is_logged_and_retried_on_the_retry_wait() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().speech_failing_on = Some(SCRIPT.to_string());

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

  ground.world.lock().unwrap().speech_failing_on = None;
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
  ground.world.lock().unwrap().speech_failing = true;
  settle(&ground).await;
  assert_eq!(ground.app.store.item(item.id).unwrap().state, ItemState::Finishing);
  ground.world.lock().unwrap().speech_failing = false;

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
  ground.world.lock().unwrap().speech_waiting_on =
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

/// How often the speaking service was asked how synthesis `id` stands.
fn readings(ground: &Ground, id: usize) -> usize {
  ground.asked_path("speech", "GET", &format!("/syntheses/{id}")).len()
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
  ground.world.lock().unwrap().speech_holding = true;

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

  ground.world.lock().unwrap().speech_holding = false;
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
    ground.world.lock().unwrap().speech_holding = true;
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
      world.speech_holding = false;
      if gone {
        world.speech_gone.push(1);
      } else {
        world.speech_failed.push(1);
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
  ground.world.lock().unwrap().speech_down = true;

  let started = tick(&ground.app).await;
  until("readings the speaking service does not answer", || readings(&ground, 1) >= 3).await;
  assert_eq!(ground.spoken().len(), 1);
  ground.world.lock().unwrap().speech_down = false;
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
async fn a_narration_s_synthesis_is_asked_under_its_key_and_under_a_new_one_once_it_failed() {
  let ground = support::ground(|s| s.retry_minutes = 0).await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/thing", "Thing-7B", "https://example.org/thing", Shape::Manual)
    .unwrap();
  file(&ground, 1, 501, narrated(manual_document()));
  ground.world.lock().unwrap().speech_failed.push(1);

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
