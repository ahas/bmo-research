//! A try taken up again: after a restart, and continuing from what the run before it wrote.

use super::*;

#[tokio::test]
async fn a_restarted_daemon_cuts_a_run_it_cannot_go_on_with_and_takes_up_its_tries() {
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
  let swept = research_server::runner::sweep(&ground.app).await;
  assert_eq!((swept.taken_up, swept.cut), (0, 2), "neither kept what it was launched with");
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
  let told = ground.asked_path("receiver", "POST", "/instructions");
  assert!(
    told[0].body["said"]["order"]
      .as_str()
      .is_some_and(|order| order.contains("launched with is not kept"))
  );
  assert!(
    cut.error.as_deref().is_some_and(|why| why.contains("launched with is not kept")),
    "{:?}",
    cut.error
  );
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
    preset: Some("product".into()),
    ..CategoryChange::default()
  };
  ground.app.store.change_category("it", &mapped).unwrap();

  settle(&ground).await;

  let first = ground.app.store.research_run(1).unwrap();
  assert_eq!(first.outcome.as_deref(), Some("failed"));
  assert_eq!(first.preset.as_deref(), Some("product"), "a try carries its category's preset");
  let mut changed = ground.app.store.preset("product").unwrap().map;
  changed.nodes.truncate(1);
  changed.links.clear();
  let changed = PresetPut {
    purpose: String::new(),
    map: changed,
  };
  ground.app.store.put_preset("product", &changed).unwrap();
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
