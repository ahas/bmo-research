//! The review every research's document passes before it is filed (`docs/runner.md`, 「The review」).

use super::*;
use research_server::words::fill;

/// What a review answers when it sends a document back: one fault and what it rests on.
fn sent_back(fault: &str) -> String {
  format!(
    "FINDING: {fault}\nWHY: The page the document cites states otherwise, and this is no matter of taste."
  )
}

/// The whole document a rewrite answers with, marked so a test can tell it from the first.
fn rewritten(run: i64) -> String {
  format!(
    "ANSWERED: yes :: the run\nTITLE: Research {run}\nTOPIC: What the rewrite settled\n\nVERDICT:\nRun \
     {run} answered, at 12,000 won as of 2026-11-20, which the review sent back for.\n\nUNCONFIRMED:\n1. \
     Nothing.\nSOURCE [1]: https://example.org/{run} :: the answer\n"
  )
}

#[tokio::test]
async fn a_section_with_no_picture_and_no_reason_is_sent_back_though_the_reviewer_passed_it() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, unshown_result(1));
    world.rewrite = Some(unshown_result(1).replace(
      "It began in 2019 [1].\n",
      "It began in 2019 [1].\nPICTURES: none :: the maker's history page and two news pages carry text alone\n",
    ));
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "When did it begin?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;

  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!(
    ground.turns_named("research-1-fill-1").len(),
    1,
    "the fill is asked for the section first"
  );
  let rewrite = &ground.turns_named("research-1-rewrite-1")[0];
  let said = rewrite["prompt"].as_str().unwrap();
  assert!(
    said.contains("The section \"History\" shows no picture and says nowhere where one was looked for."),
    "the runner's own finding is handed to the writer: {said}"
  );
  assert!(said.contains("WHY: Every section carries one to three pictures"), "{said}");
  assert!(ground.turns_named("research-1-review-3").is_empty(), "the rewrite says where it looked");
  let written = ground.app.store.research_run(1).unwrap().written.unwrap();
  assert!(written.contains("two news pages carry text alone"), "the result kept is the rewrite");
  assert!(
    !ground.run_documents()[0]["body"].as_str().unwrap().contains("carry text alone"),
    "the document draws no line for it"
  );
}

#[tokio::test]
async fn a_section_still_unshown_once_the_sends_are_spent_is_logged_and_the_document_filed() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, unshown_result(1));
    world.rewrite = Some(unshown_result(1));
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "When did it begin?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;

  let sends = words::runner().review.sends;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!(ground.turns_named(&format!("research-1-rewrite-{sends}")).len(), 1);
  assert!(
    ground.turns_named("research-1-settle").is_empty(),
    "no statement is settled for a picture"
  );
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log
      .iter()
      .any(|l| l.kind == "review" && l.text.contains("holds the document back no further: \"History\"")),
    "{log:?}"
  );
}

#[test]
fn the_review_takes_its_first_road_keeps_the_run_s_seat_where_none_is_named_and_none_where_it_rests() {
  let told = |function: Value| reviewer(&json!({"functions": [function]}), Some("sup-a".into()));
  let roads = json!([{"provider": "tester-provider", "model": "tester-model"},
    {"provider": "other-provider", "model": "other-model"}]);
  let Reviewer::Road(seat) = told(json!({"name": "research-review", "on": true, "roads": roads})) else {
    panic!("a picked road reviews");
  };
  assert_eq!(
    seat.start("voyager"),
    json!({"scope": "role", "role": "voyager", "provider": "tester-provider", "model": "tester-model",
      "askedBy": "sup-a"})
  );
  assert_eq!(told(json!({"name": "research-review", "on": true, "roads": []})), Reviewer::Own);
  assert_eq!(reviewer(&json!({}), None), Reviewer::Own, "a role read telling no feature");
  assert_eq!(
    told(json!({"name": "research-review", "on": false, "why": "It is off.", "roads": []})),
    Reviewer::Rests("It is off.".into())
  );
}

#[tokio::test]
async fn a_review_switched_off_files_the_document_unreviewed_and_says_why() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().functions =
    Some(json!([{"name": "research-review", "on": false, "why": "The review is off.", "roads": []}]));
  ground.world.lock().unwrap().raw.insert(1, mapped_result(&USUAL, &[]));
  client.ask_research(&room_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  assert!(review_sessions(&ground).is_empty(), "no review's session is started");
  let body = ground.run_documents()[0]["body"].as_str().unwrap().to_owned();
  assert!(!body.contains(&words::search_document("en").unfinished_review), "{body}");
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log.iter().any(|l| l.kind == "review" && l.text.contains("The review is off.")),
    "{log:?}"
  );
}

#[tokio::test]
async fn a_review_whose_picked_road_is_refused_goes_out_on_the_run_s_seat() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().closed_roads =
    [("claude-code".to_string(), "claude-sonnet-5-5".to_string())].into();
  ground.world.lock().unwrap().raw.insert(1, mapped_result(&USUAL, &[]));
  client.ask_research(&basic_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  assert_eq!(ground.turns_named("research-1-review-1").len(), 1);
  let reviews = review_sessions(&ground);
  let used = reviews.last().unwrap();
  assert!(used["agent"].is_string(), "the run's own seat: {used}");
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log.iter().any(|l| l.kind == "review" && l.text.contains("refused the review's road")),
    "{log:?}"
  );
}

#[tokio::test]
async fn a_review_that_fails_on_its_picked_road_is_asked_once_more_on_the_run_s_seat() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().reviews_failing = 1;
  ground.world.lock().unwrap().raw.insert(1, mapped_result(&USUAL, &[]));
  client.ask_research(&basic_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  assert_eq!(ground.turns_named("research-1-review-1-own").len(), 1);
  let reviews = review_sessions(&ground);
  assert_eq!(reviews.len(), 2);
  assert!(reviews[1]["agent"].is_string(), "the run's own seat: {}", reviews[1]);
  assert_eq!(ground.run_documents().len(), 1);
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log.iter().any(|l| l.kind == "review" && l.text.contains(support::REVIEW_REFUSAL)),
    "{log:?}"
  );
}

#[tokio::test]
async fn a_document_the_review_sends_back_is_rewritten_and_passed_on_the_next_review() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world
      .raw
      .insert(1, mapped_result(&USUAL, &[]).replace("TITLE: Thing-7B", "TITLE: Research 1"));
    world.review = std::collections::VecDeque::from(vec![
      sent_back("The verdict prices the engine with no date."),
      "PASS".into(),
    ]);
    world.rewrite = Some(with_map(rewritten(1)));
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(
    (run.state, run.outcome.as_deref()),
    (ResearchRunState::Closed, Some("answered")),
    "{:?}",
    run.error
  );
  assert_eq!(ground.turns_named("research-1-review-1").len(), 1, "the first document is reviewed");
  assert_eq!(ground.turns_named("research-1-rewrite-1").len(), 1, "its faults are sent to its writer");
  assert_eq!(ground.turns_named("research-1-review-2").len(), 1, "the rewrite is reviewed again");
  assert!(ground.turns_named("research-1-review-3").is_empty(), "the second review passed it");

  let reviews = review_sessions(&ground);
  assert_eq!(reviews.len(), 2, "one session for each ask of the review");
  for body in &reviews {
    assert_eq!(
      (body["provider"].as_str(), body["model"].as_str()),
      (Some("claude-code"), Some("claude-sonnet-5-5")),
      "{body}"
    );
    assert!(body.get("agent").is_none() && body.get("demandId").is_none(), "{body}");
  }

  let first = &ground.turns_named("research-1-review-1")[0];
  let prompt = first["prompt"].as_str().unwrap();
  assert!(prompt.starts_with(&words::runner().review.question), "{prompt}");
  assert!(prompt.contains("## The task it was asked with"), "the reviewer reads what was asked");
  assert!(prompt.contains("TITLE: Research 1"), "the reviewer reads the document: {prompt}");

  let rewrite = &ground.turns_named("research-1-rewrite-1")[0];
  let said = rewrite["prompt"].as_str().unwrap();
  assert!(
    said.contains("The verdict prices the engine with no date."),
    "the faults are handed over: {said}"
  );
  assert!(said.contains("states otherwise"), "with what each rests on: {said}");
  assert!(said.contains("TITLE: Research 1"), "and the document as the review left it");

  let filed = ground.run_documents()[0].clone();
  assert!(
    filed["body"].as_str().unwrap().contains("as of 2026-11-20"),
    "the document filed is the rewrite: {}",
    filed["body"]
  );
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log.iter().any(|l| l.kind == "review" && l.text.contains("sent the document back")),
    "{log:?}"
  );
  assert!(
    log.iter().any(|l| l.kind == "review" && l.text.contains("passed the document")),
    "{log:?}"
  );
}

/// The whole document a settle answers with: the statement the review named moved to the unconfirmed part.
fn settled_document(run: i64) -> String {
  format!(
    "ANSWERED: yes :: the run\nTITLE: Research {run}\nTOPIC: What the settle kept\n\nVERDICT:\nRun {run} \
     answered.\n\nUNCONFIRMED:\n1. The verdict's price, which no source carries, settled by the settle.\nSOURCE \
     [1]: https://example.org/{run} :: the answer\n"
  )
}

#[tokio::test]
async fn a_document_whose_last_review_names_only_single_statements_is_settled_and_filed() {
  let (ground, _base, client) = served().await;
  let sends = words::runner().review.sends;
  {
    let mut world = ground.world.lock().unwrap();
    world.review = std::collections::VecDeque::from(
      (0..sends + 1)
        .map(|_| sent_back("No source carries the verdict's price."))
        .collect::<Vec<_>>(),
    );
    world.settle = Some(settled_document(1));
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!(ground.turns_named("research-1-rewrite-1").len(), 1);
  assert_eq!(
    ground.turns_named("research-1-rewrite-2").len(),
    1,
    "so many rewrites as `[review]` sends"
  );
  assert!(ground.turns_named("research-1-rewrite-3").is_empty(), "no rewrite past the sends");
  assert_eq!(ground.turns_named("research-1-review-3").len(), 1, "one review past the last rewrite");
  assert!(ground.turns_named("research-1-review-4").is_empty(), "the settle is not reviewed again");

  let settle = &ground.turns_named("research-1-settle");
  assert_eq!(settle.len(), 1, "the writer is asked once to settle what the review still names");
  let prompt = settle[0]["prompt"].as_str().unwrap();
  let head = words::runner().review.settle.split("{findings}").next().unwrap_or_default();
  assert!(prompt.starts_with(head), "the settle question opens it: {prompt}");
  assert!(
    prompt.contains("No source carries the verdict's price."),
    "the faults are handed over: {prompt}"
  );

  let filed = ground.run_documents();
  assert_eq!(filed.len(), 1, "the settled document is filed");
  assert!(
    filed[0]["body"].as_str().unwrap().contains("settled by the settle"),
    "the document filed is the settle's: {}",
    filed[0]["body"]
  );
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log.iter().any(|l| l.kind == "review"
      && l.text.contains("taken out or moved to the unconfirmed part")
      && l.text.contains("No source carries the verdict's price.")),
    "the log says what was settled so: {log:?}"
  );
}

#[tokio::test]
async fn a_document_whose_last_review_names_a_fatal_fault_files_nothing_and_names_the_faults() {
  let (ground, _base, client) = served().await;
  let sends = words::runner().review.sends;
  let fatal = "FATAL: The question is left unanswered.\nWHY: The verdict names no product at all.";
  ground.world.lock().unwrap().review = std::collections::VecDeque::from(
    (0..sends + 1)
      .map(|_| format!("{}\n\n{fatal}", sent_back("No source carries the verdict.")))
      .collect::<Vec<_>>(),
  );
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!((run.state, run.outcome.as_deref()), (ResearchRunState::Closed, Some("failed")));
  assert_eq!(run.document_id, None, "a document its review still holds worthless is not filed");
  assert!(ground.run_documents().is_empty());
  let error = run.error.unwrap_or_default();
  assert!(error.contains(&format!("after {sends} rewrites")), "{error}");
  assert!(
    error.contains("FATAL: The question is left unanswered"),
    "its faults are the error: {error}"
  );
  assert_eq!(
    ground.turns_named("research-1-rewrite-2").len(),
    1,
    "so many rewrites as `[review]` sends"
  );
  assert!(ground.turns_named("research-1-settle").is_empty(), "a fatal fault is not settled away");
  assert!(
    ground.turns_named("research-1-narration").is_empty(),
    "nothing is narrated for a document unfiled"
  );
}

#[tokio::test]
async fn the_review_goes_out_on_its_picked_road_reads_alone_and_is_told_no_web_listing() {
  let (ground, _base, client) = served().await;
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;
  let review = &review_sessions(&ground)[0];
  assert!(review.get("agent").is_none() && review["model"] == "claude-sonnet-5-5", "{review}");
  assert_eq!(
    review["toolsAllowed"],
    json!(["web.read", "web.rulebooks"]),
    "it reads the pages a document cites and its rulebooks, and holds nothing else"
  );
  let record = &review["labels"]["research"];
  assert_eq!(record["branches"], 0, "a review opens no branch");
  assert_eq!(
    record["pages"],
    json!(words::runner().review.pages),
    "it reads the pages a document cites, on a ceiling of its own"
  );
  assert!(record.get("branchesAt").is_none(), "{record}");
  assert_eq!(record["run"], 1, "it is the run's own record");
  let system = review["systemPrompt"].as_str().unwrap();
  assert!(system.contains("## The shape of the body"), "{system}");
  assert!(system.contains("RULEBOOK prompts/rules/self-preservation.md"), "{system}");
  assert!(!system.contains("- web_search"), "the reviewer is shown no web listing: {system}");
  assert!(!system.contains("ANSWERED:"), "and no search task: {system}");
}

#[tokio::test]
async fn the_review_passes_before_a_document_is_narrated_or_filed() {
  let (ground, _base, client) = served().await;
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  let at = |name: &str| run.turns.iter().position(|turn| turn == name);
  let (reviewed, narrated) = (at("research-1-review-1"), at("research-1-narration"));
  assert!(
    reviewed.is_some() && narrated.is_some() && reviewed < narrated,
    "the script is written from the document that passed: {:?}",
    run.turns
  );
  let filed = ground.app.store.research_log(1).unwrap();
  let filed_at = filed.iter().position(|l| l.kind == "filed").unwrap();
  let review_at = filed.iter().position(|l| l.kind == "review" && l.text.contains("passed")).unwrap();
  assert!(review_at < filed_at, "the review is over before the document is filed: {filed:?}");
}

/// A research a room asked, whose run is told there.
fn room_ask() -> ResearchRunAsk {
  ResearchRunAsk {
    room_id: Some(5),
    ..basic_ask()
  }
}

#[tokio::test]
async fn a_room_s_answer_reaches_it_whole_where_the_review_fails_twice() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().reviews_failing = 2;
  ground.world.lock().unwrap().raw.insert(1, mapped_result(&USUAL, &[]));
  client.ask_research(&room_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  let filed = ground.run_documents();
  assert_eq!(filed.len(), 1);
  let unfinished = &words::search_document("en").unfinished_review;
  assert!(
    filed[0]["body"].as_str().unwrap().contains(&format!("- {unfinished}")),
    "{}",
    filed[0]["body"]
  );
  assert_eq!(run.narrations, ["en".to_string()]);
  assert!(!ground.spoken().concat().contains(unfinished.as_str()), "the script says nothing of it");
  let narration = &ground.turns_named("research-1-narration")[0];
  assert!(!narration["prompt"].as_str().unwrap().contains("UNFINISHED:"), "nor is its writer told");
  let told = ground.asked_path("receiver", "POST", "/instructions");
  let order = told[0].body["said"]["order"].as_str().unwrap();
  assert!(order.contains("https://share.example/d901"), "{order}");
  assert!(!order.contains(unfinished.as_str()), "the answer in brief stays the answer: {order}");
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log.iter().any(|l| l.kind == "review"
      && l.text.contains("did not finish")
      && l.text.contains(support::REVIEW_REFUSAL)),
    "{log:?}"
  );
}

/// The body of the one document a room's run filed, once it closed answered with `failing` failed.
async fn filed_with_failing(failing: &str, faults: usize) -> String {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.turns_failing = vec![failing.into()];
    world.raw.insert(1, mapped_result(&USUAL, &[]));
    world.review = (0..faults).map(|_| sent_back("No source carries the verdict's price.")).collect();
  }
  client.ask_research(&room_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  let filed = ground.run_documents();
  assert_eq!(filed.len(), 1);
  filed[0]["body"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_rewrite_or_a_settle_that_fails_files_the_room_s_document_with_the_faults_left() {
  let unfinished = fill(
    &words::search_document("en").unfinished_rewrite,
    &[("faults", "No source carries the verdict's price.")],
  );
  let sends = words::runner().review.sends;
  for (failing, faults) in [("research-1-rewrite-1", 1), ("research-1-settle", sends + 1)] {
    let body = filed_with_failing(failing, faults).await;
    assert!(body.contains(&format!("- {unfinished}")), "{failing}: {body}");
  }
}

#[tokio::test]
async fn a_fill_that_fails_is_said_in_the_room_s_document() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.turns_failing = vec!["research-1-fill-1".into()];
    world.raw.insert(1, unshown_result(1));
    world.rewrite = Some(unshown_result(1).replace(
      "It began in 2019 [1].\n",
      "It began in 2019 [1].\nPICTURES: none :: the maker's history page carries text alone\n",
    ));
  }
  client.ask_research(&room_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  let body = ground.run_documents()[0]["body"].as_str().unwrap().to_owned();
  assert!(body.contains(&words::search_document("en").unfinished_fill), "{body}");
}

#[tokio::test]
async fn a_korean_document_says_the_faults_left_in_korean_though_they_quote_a_korean_name() {
  let (ground, _base, client) = served().await;
  let fault = format!("The section {:?} carries no source.", words::search_document("ko").grounds);
  {
    let mut world = ground.world.lock().unwrap();
    world.turns_failing = vec!["research-1-rewrite-1".into()];
    world.raw.insert(1, mapped_result(&USUAL, &[]));
    world.review = [sent_back(&fault)].into();
  }
  client
    .ask_research(&ResearchRunAsk {
      language: Some("ko".into()),
      ..room_ask()
    })
    .await
    .unwrap();

  closed(&ground, 1).await;
  let unfinished = fill(
    &words::search_document("ko").unfinished_rewrite,
    &[("faults", support::translated(&fault).trim())],
  );
  let body = ground.run_documents()[0]["body"].as_str().unwrap().to_owned();
  assert!(body.contains(&format!("- {unfinished}")), "{body}");
}

#[tokio::test]
async fn a_review_whose_role_is_not_read_goes_out_on_the_run_s_seat_and_the_document_is_filed() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().held_turns = ["research-1".to_owned()].into();
  ground.world.lock().unwrap().raw.insert(1, mapped_result(&USUAL, &[]));
  client.ask_research(&basic_ask()).await.unwrap();
  until("the first turn is sent", || !ground.turns_named("research-1").is_empty()).await;
  {
    let mut world = ground.world.lock().unwrap();
    world.role_answers.push_back(422);
    world.held_turns.clear();
  }

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  assert_eq!(ground.run_documents().len(), 1);
  assert!(review_sessions(&ground)[0]["agent"].is_string(), "the run's own seat");
  let log = ground.app.store.research_log(1).unwrap();
  assert!(log.iter().any(|l| l.text.contains("was not read for the review")), "{log:?}");
}
