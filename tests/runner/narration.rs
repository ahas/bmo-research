//! A room's document given its narration's sound, the room told, and a narration that fails.

use super::*;

/// A room's result whose script for the ear is `script`, written in the question's language.
fn narrated_result(run: i64, script: &str) -> String {
  format!(
    "ANSWERED: yes :: the run\nTITLE: Research {run}\nTOPIC: What run {run} found\n\nLISTEN:\n{script}\n\n\
     VERDICT:\nRun {run} answered.\n\nUNCONFIRMED:\n1. Nothing.\nSOURCE [1]: https://example.org/{run} :: the \
     answer\n"
  )
}

#[tokio::test]
async fn a_room_s_document_carries_its_narration_at_its_head_and_its_room_is_told_once_it_is_attached() {
  let (ground, _base, client) = served().await;
  let script = "Thing-7B serves fastest on the second engine, and that is the one thing to know.";
  ground.world.lock().unwrap().raw.insert(1, narrated_result(1, script));
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.document_id), (Some("answered"), Some(901)));
  assert!(
    ground.turns_named("research-1-narration").is_empty(),
    "a result with its script is asked none"
  );
  let filed = ground.run_documents();
  assert_eq!(
    (filed[0]["labels"]["languages"].as_str(), filed[0]["labels"]["pending"].as_str()),
    (Some("en"), Some("narration-en"))
  );
  assert!(
    !filed[0]["body"].as_str().unwrap().contains(script),
    "the script stands apart from the body"
  );

  let attached: Vec<(i64, String, Option<String>)> = ground
    .world
    .lock()
    .unwrap()
    .attachments
    .iter()
    .map(|a| (a.document, a.name.clone(), a.role.clone()))
    .collect();
  assert_eq!(attached, [(901, "narration-en.ogg".to_string(), Some("head".to_string()))]);
  assert_eq!(ground.spoken(), [script], "spoken as written");
  assert_eq!(ground.synthesis_keys(), ["research:901:en"]);
  let asked = ground.asked_path("speech", "POST", "/syntheses");
  assert_eq!(asked[0].body["language"], "en");
  assert!(
    asked[0].body.get("askedBy").is_none(),
    "no supervisor asked the run, so no askedBy is sent: {:?}",
    asked[0].body
  );
  assert!(
    ground.asked_path("agency", "POST", "/translation-runs").is_empty(),
    "nothing is translated"
  );

  let labels = ground.label_sets(901);
  let last = labels.last().expect("the labels are set again once the sound is attached");
  assert!(last.get("pending").is_none(), "{last}");
  assert_eq!(last["languages"], "en");
  let told = ground.asked_path("receiver", "POST", "/instructions");
  assert_eq!(told.len(), 1);
  let order = told[0].body["said"]["order"].as_str().unwrap();
  assert_eq!(order.matches("https://").count(), 1, "one link: {order}");
  assert!(
    order.contains("https://share.example/d901") && order.contains("Run 1 answered."),
    "{order}"
  );
  assert!(!order.contains(script), "the room hears nothing of the sound: {order}");
  assert!(told[0].body.get("line").is_none(), "an answer says no failure");
  assert_eq!((run.narrations, run.pending), (vec!["en".to_string()], Vec::<String>::new()));
  let log = ground.app.store.research_log(1).unwrap();
  let attached_at = log.iter().position(|l| l.kind == "narration" && l.text.contains("attached")).unwrap();
  let told_at = log.iter().position(|l| l.kind == "told").unwrap();
  assert!(attached_at < told_at, "the room is told after the sound is attached");
  assert!(
    ground.app.store.run_pages_due(now_ms() + 3_600_000_000).unwrap().is_empty(),
    "nothing is pending"
  );
}

#[tokio::test]
async fn the_voice_is_asked_as_the_supervisor_whose_turn_asked_the_run() {
  let (ground, _base, client) = served().await;
  asker_world(&ground);
  let script = "Thing-7B serves fastest on the second engine, and that is the one thing to know.";
  ground.world.lock().unwrap().raw.insert(1, narrated_result(1, script));
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      asked_by: Some("sup-a".into()),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!(run.asked_by.as_deref(), Some("sup-a"));
  let asked = ground.asked_path("speech", "POST", "/syntheses");
  assert_eq!(asked.len(), 1, "the narration is asked once");
  assert_eq!(asked[0].body["askedBy"], "sup-a", "the voice asks its seats as the run's supervisor");
  assert_eq!(ground.spoken(), [script]);
}

#[tokio::test]
async fn a_room_s_document_whose_sound_fails_is_told_at_once_and_its_narration_attached_later_without_a_second_telling()
 {
  let (ground, _base, client) = served().await;
  // A Korean question: its result and its script are Korean, and the sound is spoken as written. The
  // syllables are made from their code points, so the source holds no Hangul.
  let syllables = |points: &[u32]| points.iter().filter_map(|p| char::from_u32(*p)).collect::<String>();
  let query = format!("Thing-7B {}?", syllables(&[0xc5d4, 0xc9c4]));
  let script = format!(
    "Thing-7B{} {}.",
    syllables(&[0xb294]),
    syllables(&[0xbaa8, 0xb378, 0xc785, 0xb2c8, 0xb2e4])
  );
  let script = script.as_str();
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, narrated_result(1, script));
    world.speech_failing = true;
  }
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: query.clone(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed_saying(&ground, 1, "narration", "was not made").await;
  assert_eq!((run.outcome.as_deref(), run.document_id), (Some("answered"), Some(901)));
  assert_eq!(run.pending, ["narration-ko"]);
  closed_saying(&ground, 1, "told", "was told").await;
  let told = ground.asked_path("receiver", "POST", "/instructions");
  assert_eq!(told.len(), 1, "the room is told at the sound's first failure");
  assert!(told[0].body["said"]["order"].as_str().unwrap().contains("https://share.example/d901"));
  assert_eq!(ground.world.lock().unwrap().kept_labels[&901]["pending"], "narration-ko");
  assert!(
    ground
      .world
      .lock()
      .unwrap()
      .attachments
      .iter()
      .all(|one| !one.name.starts_with("picture"))
  );
  assert!(
    ground.app.store.run_pages_due(now_ms()).unwrap().is_empty(),
    "asked again on its retry wait"
  );
  let due = ground.app.store.run_pages_due(now_ms() + 3_600_000).unwrap();
  assert_eq!(due.iter().map(|row| row.id).collect::<Vec<_>>(), [1]);

  ground.world.lock().unwrap().speech_failing = false;
  finish_told(&ground.app, &due[0]).await;
  assert_eq!(
    ground.synthesis_keys(),
    ["research:901:ko", "research:901:ko:1"],
    "a failed one asked anew"
  );
  assert_eq!(ground.spoken(), [script, script], "spoken as written, untranslated");
  let asked = ground.asked_path("speech", "POST", "/syntheses");
  assert_eq!(asked[1].body["language"], "ko");
  let translated = ground.asked_path("agency", "POST", "/translation-runs");
  assert!(
    translated.iter().all(|a| a.body["text"].as_str().unwrap_or_default() != script),
    "the script is spoken as written, never translated: {translated:?}"
  );
  let attached: Vec<(String, Option<String>)> = ground
    .world
    .lock()
    .unwrap()
    .attachments
    .iter()
    .map(|a| (a.name.clone(), a.role.clone()))
    .collect();
  assert_eq!(attached, [("narration-ko.ogg".to_string(), Some("head".to_string()))]);
  assert!(ground.world.lock().unwrap().kept_labels[&901].get("pending").is_none());
  assert_eq!(
    ground.asked_path("receiver", "POST", "/instructions").len(),
    1,
    "the sound attached later is not told again"
  );
  let run = ground.app.store.research_run(1).unwrap().view();
  assert_eq!((run.narrations, run.pending), (vec!["ko".to_string()], Vec::<String>::new()));

  let row = ground.app.store.research_run(1).unwrap();
  finish_told(&ground.app, &row).await;
  assert_eq!(ground.asked_path("receiver", "POST", "/instructions").len(), 1, "told once");
  assert_eq!(ground.synthesis_keys().len(), 2, "a sound attached is not made again");
}

/// The instructions the receiver was asked that tell a run's narration keeps failing.
fn unheard_told(ground: &support::Ground) -> Vec<Value> {
  ground
    .asked_path("receiver", "POST", "/instructions")
    .into_iter()
    .map(|asked| asked.body)
    .filter(|body| body["kind"].as_str().is_some_and(|kind| kind.starts_with("research-unheard:")))
    .collect()
}

#[tokio::test]
async fn a_room_s_result_whose_narration_came_back_empty_is_asked_for_it_again_and_spoken() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world
      .raw
      .insert(1, mapped_result(&USUAL, &[]).replace("TITLE: Thing-7B", "TITLE: Research 1"));
    world.narration_blank = 1;
  }
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed_saying(&ground, 1, "told", "was told").await;
  for _ in 0..3000 {
    if ground.app.store.page_state(901).is_ok_and(|state| state.narrations == ["en"]) {
      break;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  let log: Vec<String> = ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .into_iter()
    .filter(|l| l.kind == "narration")
    .map(|l| l.text)
    .collect();
  assert_eq!(ground.app.store.page_state(901).unwrap().narrations, ["en"], "{log:?}");
}

#[tokio::test]
async fn a_room_whose_narration_keeps_failing_is_told_once_at_the_third_try_and_again_where_it_was_not_told()
 {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, narrated_result(1, "Thing-7B is a model."));
    world.speech_failing = true;
    world.receiver_refusing = Some("research-unheard:".to_string());
  }
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed_saying(&ground, 1, "told", "was told").await;
  assert_eq!(ground.app.store.page_state(901).unwrap().narration_tries, 1);
  assert!(unheard_told(&ground).is_empty(), "not at the first try");

  for tries in [2, 3, 4] {
    let row = ground.app.store.research_run(1).unwrap();
    finish_told(&ground.app, &row).await;
    assert_eq!(ground.app.store.page_state(901).unwrap().narration_tries, tries);
    let asked = unheard_told(&ground).len();
    assert_eq!(
      asked,
      usize::from(tries >= 3) * (tries as usize - 2),
      "after try {tries}: asked {asked}"
    );
    if tries == 3 {
      ground.world.lock().unwrap().receiver_refusing = None;
    }
  }
  // Try 3 was refused, try 4 asked again and delivered; after it none is asked.
  let told = unheard_told(&ground);
  assert_eq!(told.len(), 2);
  let order = told[1]["said"]["order"].as_str().unwrap();
  assert!(order.contains("https://share.example/d901") && !order.contains('{'), "{order}");
  assert_eq!(told[1]["room"], 5);
  let kept: Vec<String> = ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .into_iter()
    .filter(|line| line.kind == "unheard")
    .map(|line| line.text)
    .collect();
  assert_eq!(kept.len(), 1, "kept only once it was delivered: {kept:?}");

  let row = ground.app.store.research_run(1).unwrap();
  finish_told(&ground.app, &row).await;
  assert_eq!(unheard_told(&ground).len(), 2, "told once it was delivered, and not again");
}

#[tokio::test]
async fn a_room_s_document_gone_after_its_link_was_told_is_told_whole_once_and_not_asked_again() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, narrated_result(1, "Thing-7B is a model."));
    world.speech_failing = true;
  }
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed_saying(&ground, 1, "narration", "was not made").await;
  closed_saying(&ground, 1, "told", "was told").await;
  ground.world.lock().unwrap().gone_documents.insert(901);

  let due = ground.app.store.run_pages_due(now_ms() + 3_600_000).unwrap();
  finish_told(&ground.app, &due[0]).await;

  let told = ground.asked_path("receiver", "POST", "/instructions");
  assert_eq!(told.len(), 2, "the link gone, the room is told the result whole, once");
  let order = told[1].body["said"]["order"].as_str().unwrap();
  assert!(
    order.contains("Its result, as the run wrote it") && order.contains("Run 1 answered."),
    "{order}"
  );
  assert!(ground.synthesis_keys().len() == 1, "no sound is made for a document that is gone");
  assert!(
    ground.app.store.run_pages_due(i64::MAX).unwrap().is_empty(),
    "the page is not asked again"
  );
  let run = ground.app.store.research_run(1).unwrap().view();
  assert!(run.pending.is_empty());
}
