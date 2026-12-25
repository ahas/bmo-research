//! The check of a whole page: its session, its fixes to either side and to the narration, and one that does not
//! answer or is cut.

use super::*;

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
  // the speaking service answers a repeat of a key with the synthesis done under it: the rewrite is asked under a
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
