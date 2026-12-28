//! Agency going away or restarting under a run, waited out (`docs/runner.md`, 「Agency away」, 「Agency lost the
//! session」).

use super::*;

/// Agency going away while a run's first session is being asked for — its drain answering 503 `stopping`,
/// then its process gone, every connection refused — is waited out: the start is asked again once agency
/// stands, and the run goes on to its answer (`docs/runner.md`, 「Agency away」).
#[tokio::test]
async fn agency_going_away_while_a_run_s_first_session_is_asked_is_waited_out() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.agency_goes_away_on = Some(("POST".into(), "/sessions".into()));
    world.agency_away_for = 3;
  }
  client.ask_research(&basic_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert!(
    !ground.asked_path("agency-away", "POST", "/sessions").is_empty(),
    "the start was asked again"
  );
  assert!(ground.app.store.holds(1).unwrap().is_empty());
}

/// Agency going away under a run's turn is waited out: the turn is sent again under the key it was first
/// sent with, so agency attaches it to the turn it still carries, and the run goes on to its answer in the
/// same session (`docs/runner.md`, 「Agency away」, 「A turn's send」).
#[tokio::test]
async fn agency_going_away_under_a_run_s_turn_sends_it_again_under_its_key() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.agency_goes_away_on = Some(("POST".into(), "/sessions/".into()));
    world.agency_away_for = 3;
  }
  client.ask_research(&basic_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  let away = ground.asked_path("agency-away", "POST", "/sessions/");
  assert_eq!(away.len(), 2);
  let key = away[0].body["key"].clone();
  assert!(key.is_string(), "a turn is sent under a key: {:?}", away[0].body);
  let name = away[0].body["name"].as_str().unwrap();
  let sent = ground.turns_named(name);
  assert!(!sent.is_empty() && away.iter().map(|a| &a.body).chain(&sent).all(|b| b["key"] == key));
  let others: Vec<Value> =
    ground.asked_path("agency", "POST", "/sessions/").into_iter().map(|a| a.body).collect();
  assert!(
    others.iter().all(|b| b["name"] == name || b["key"] != key),
    "each turn has a key of its own"
  );
}

/// A turn sent under a key its body carries goes on without its sender, and a send of it again is answered
/// with that turn's end, which is how a turn in flight is taken up again; a send naming none is a turn of its
/// own.
#[tokio::test]
async fn a_turn_sent_again_under_its_key_is_the_turn_already_standing_under_it() {
  let (ground, _base, _client) = served().await;
  ground.world.lock().unwrap().holding = true;
  let peers = ground.app.peers.clone();
  let body = json!({"name": "research-1", "prompt": "Q", "key": turn_key().unwrap()});
  let (first_peers, first_body) = (peers.clone(), body.clone());
  let first = tokio::spawn(async move { first_peers.send_turn("session-1", &first_body).await });
  until("the turn is carried", || !ground.turns_named("research-1").is_empty()).await;
  first.abort();

  ground.world.lock().unwrap().holding = false;
  let taken_up = peers.send_turn("session-1", &body).await.unwrap();
  let after = peers
    .send_turn("session-1", &json!({"name": "research-1", "prompt": "Q"}))
    .await
    .unwrap();

  assert_eq!((&taken_up["run"], &after["run"]), (&json!("run-1"), &json!("run-2")));
}

/// A run keeps what a later process replays it from: what it was launched with, its seat, and each turn as it
/// was last sent, the row written before the send leaves and ended on agency's answer.
#[tokio::test]
async fn a_run_under_way_keeps_its_launch_its_seat_and_each_turn_as_it_was_sent() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.taken_turns = 1;
    world.held_turns = ["research-1-preset".to_owned(), "research-1-node-1".to_owned()].into();
  }
  client.ask_research(&basic_ask()).await.unwrap();
  let journal = |name: &str| {
    let turns = ground.app.store.research_turns(1).unwrap();
    turns.into_iter().find(|turn| turn.name == name)
  };
  let in_flight = |name: &str| {
    let sends = ground.asked_path("agency", "POST", "/sessions/");
    let sent = sends.iter().rfind(|a| a.body["name"] == name).unwrap();
    let turn = journal(name).unwrap();
    let path = format!("/sessions/{}/messages", turn.session.unwrap());
    assert_eq!(
      (path.as_str(), &json!(turn.key), turn.end),
      (sent.path.as_str(), &sent.body["key"], None)
    );
  };

  until("the choice is asked again", || ground.turns_named("research-1-preset").len() == 2).await;
  let sent = ground.turns_named("research-1-preset");
  assert_ne!(sent[0]["key"], sent[1]["key"], "a turn asked again for its card is a turn of its own");
  in_flight("research-1-preset");
  ground.world.lock().unwrap().held_turns.remove("research-1-preset");

  until("the first pass is sent", || !ground.turns_named("research-1-node-1").is_empty()).await;
  in_flight("research-1-node-1");
  assert!(matches!(journal("research-1").unwrap().end, Some(TurnEnd::Answered(_))));
  assert_eq!(ground.app.store.launched(1).unwrap().unwrap()["ask"]["key"], "search");
  assert!(ground.app.store.seat(1).unwrap().is_some());

  ground.world.lock().unwrap().held_turns.clear();
  let run = closed(&ground, 1).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
}

/// The stopped app's runs waited out of their work.
async fn left(ground: &support::Ground) {
  until("the run left at the stop", || ground.app.run_stops.lock().unwrap().is_empty()).await;
}

/// The daemon started again over the ground's store: its app, once it has swept what it found open.
async fn restarted(ground: &support::Ground) -> std::sync::Arc<App> {
  let settings = (*ground.app.settings).clone();
  let store = Store::open(&settings.store_dir()).unwrap();
  let app = App::new(settings, store, "test-token".into()).unwrap();
  research_server::engine::give_back_unclaimed(&app).await;
  assert_eq!(
    research_server::runner::sweep(&app).await,
    Swept {
      taken_up: 1,
      cut: 0
    }
  );
  app
}

/// A room's run stopped after its first answer and one node pass goes on after the start from the pass in
/// flight: nothing answered is asked or logged again, its card is the one it held, and its room is told once.
/// Where agency lost the session meanwhile, the pass goes again on one started afresh.
#[tokio::test]
async fn a_run_taken_up_asks_nothing_answered_again_and_tells_its_room_once() {
  for session_lost in [false, true] {
    let (ground, _base, client) = served().await;
    {
      let mut world = ground.world.lock().unwrap();
      world.held_turns = ["research-1-node-2".to_owned()].into();
      world.agents = Some(json!([
        {"name": "seat-01", "provider": "registered", "model": "flash-next", "enabled": true}
      ]));
    }
    let asked = ResearchRunAsk {
      room_id: Some(5),
      ..basic_ask()
    };
    client.ask_research(&asked).await.unwrap();
    until("the second pass is sent", || !ground.turns_named("research-1-node-2").is_empty()).await;
    ground.app.stop.ask();
    left(&ground).await;
    let lines = |ground: &support::Ground| -> Vec<String> {
      ground.app.store.research_log(1).unwrap().into_iter().map(|line| line.kind).collect()
    };
    let before = lines(&ground);
    let sends = || -> Vec<(String, Value)> {
      ground
        .asked_path("agency", "POST", "/sessions/")
        .into_iter()
        .filter(|a| a.body["name"] == "research-1-node-2")
        .map(|a| (a.path, a.body["key"].clone()))
        .collect()
    };
    if session_lost {
      let session = sends()[0].0.trim_start_matches("/sessions/").trim_end_matches("/messages").to_owned();
      ground.world.lock().unwrap().sessions_gone.insert(session);
    }

    let _next = restarted(&ground).await;
    let again = if session_lost { 3 } else { 2 };
    until("the pass is sent again", || sends().len() == again).await;
    ground.world.lock().unwrap().held_turns.clear();
    let run = closed(&ground, 1).await;

    assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
    let sent = sends();
    assert_eq!(sent[0], sent[1], "the turn in flight is sent again into its session under its key");
    if session_lost {
      assert_ne!(sent[2].0, sent[0].0, "on a session started again");
    }
    for name in ["research-1", "research-1-node-1"] {
      assert_eq!(ground.turns_named(name).len(), 1, "{name}");
    }
    let after = lines(&ground);
    assert_eq!(after[..before.len()], before);
    assert_eq!(after[before.len()], "resumed");
    assert_eq!(after.iter().filter(|kind| *kind == "answer" || *kind == "admitted").count(), 2);
    assert_eq!(ground.asked_path("cards", "POST", "/demands").len(), 1, "the card it held");
    assert_eq!(ground.asked_path("cards", "DELETE", "/demands/").len(), 1);
    assert_eq!(ground.asked_path("receiver", "POST", "/instructions").len(), 1);
  }
}

/// A branch nobody asks for again is ended once the turn sent before the restart has answered: its session
/// ended and its card given back.
#[tokio::test]
async fn a_branch_not_asked_again_is_ended_once_the_attached_turn_answers() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.held_turns = ["research-1".to_owned(), "research-1-node-1".to_owned()].into();
    world.branch_holding = true;
    world.agents = Some(json!([
      {"name": "seat-01", "provider": "registered", "model": "flash-next", "enabled": true}
    ]));
  }
  client.ask_research(&basic_ask()).await.unwrap();
  until("the run's first turn", || !ground.turns_named("research-1").is_empty()).await;
  let branching = tokio::spawn(async move {
    client
      .branch(&BranchAsk {
        run: 1,
        angle: "the prices".into(),
      })
      .await
  });
  until("the branch's turn", || !ground.turns_named("research-1-branch-1").is_empty()).await;
  ground.app.stop.ask();
  left(&ground).await;
  assert!(branching.await.unwrap().is_err());

  let _next = restarted(&ground).await;
  until("the turn attached to", || ground.turns_named("research-1").len() == 2).await;
  let interrupted = || {
    ground
      .asked_path("agency", "POST", "/sessions/")
      .iter()
      .any(|a| a.path.ends_with("/interrupt"))
  };
  assert!(!interrupted());
  assert!(
    ground.asked_path("cards", "DELETE", "/demands/").is_empty(),
    "the branch is still claimable"
  );
  ground.world.lock().unwrap().held_turns.remove("research-1");
  until("the next turn", || !ground.turns_named("research-1-node-1").is_empty()).await;

  let session = ground
    .asked_path("agency", "POST", "/sessions/")
    .into_iter()
    .find(|a| a.body["name"] == "research-1-branch-1")
    .unwrap()
    .path
    .trim_end_matches("/messages")
    .to_owned();
  assert!(interrupted());
  assert!(!ground.asked_path("agency", "DELETE", &session).is_empty(), "its session ended");
  assert_eq!(ground.asked_path("cards", "DELETE", "/demands/").len(), 1, "its card, not the run's");
  ground.world.lock().unwrap().held_turns.clear();
  let run = closed(&ground, 1).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
}

/// A deep dive's run no try holds is cut at the start, not taken up: its item is asked again.
#[tokio::test]
async fn a_page_run_no_try_holds_is_cut_at_the_start() {
  let (ground, _base, _client) = served().await;
  ground.world.lock().unwrap().holding = true;
  let filing = Filing::Page(PageAsk::default());
  launch(ground.app.clone(), basic_ask(), filing, Some(support::account()), None)
    .await
    .unwrap();
  until("the run's first turn", || !ground.turns_named("research-1").is_empty()).await;
  ground.app.stop.ask();
  left(&ground).await;

  let settings = (*ground.app.settings).clone();
  let store = Store::open(&settings.store_dir()).unwrap();
  let next = App::new(settings, store, "test-token".into()).unwrap();
  assert_eq!(
    research_server::runner::sweep(&next).await,
    Swept {
      taken_up: 0,
      cut: 1
    }
  );
  assert_eq!(next.store.research_run(1).unwrap().outcome.as_deref(), Some("cut"));
}

/// A session's end that agency never answers before this unit's stop keeps its hold in the store, for the
/// next start to end it (`docs/runner.md`, 「Agency away」, 「A restart」).
#[tokio::test]
async fn an_end_agency_never_answers_before_the_stop_keeps_its_hold() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.agency_goes_away_on = Some(("DELETE".into(), "/sessions/".into()));
    world.agency_away_for = u32::MAX;
  }
  client.ask_research(&basic_ask()).await.unwrap();
  for _ in 0..1500 {
    if ground.world.lock().unwrap().agency_refusing > 0 {
      break;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  ground.app.stop.ask();
  left(&ground).await;

  assert_ne!(ground.app.store.research_run(1).unwrap().state, ResearchRunState::Closed);
  let held = ground.app.store.holds(1).unwrap();
  assert!(held.iter().any(|(kind, _)| kind == "session"), "{held:?}");
}

/// A review's session on the settings' own checking road, as `started_on` names it.
const CHECKING: &str = "claude-code · claude-sonnet-5-5";

/// The seats each session the stand-in started went out on, in order.
fn started_on(ground: &support::Ground) -> Vec<String> {
  ground
    .world
    .lock()
    .unwrap()
    .session_seats
    .values()
    .map(|seat| seat.agent.clone().unwrap_or_else(|| format!("{} · {}", seat.provider, seat.model)))
    .collect()
}

/// A node pass agency gave up on, stalled or its program lost, is sent again on a new session: nothing
/// answered before is asked again, the document is filed and no stall is told (`docs/runner.md`, 「Agency lost
/// the session」).
#[tokio::test]
async fn a_turn_agency_gave_up_on_is_sent_again_on_a_new_session() {
  for ending in ["stalled", "program-lost"] {
    let (ground, _base, client) = served().await;
    ground.world.lock().unwrap().given_up.insert("research-1-node-1".into(), vec![ending]);
    let asked = ResearchRunAsk {
      room_id: Some(5),
      ..basic_ask()
    };
    client.ask_research(&asked).await.unwrap();

    let run = closed(&ground, 1).await;
    assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None), "{ending}");
    let sends: Vec<String> = ground
      .asked_path("agency", "POST", "/sessions/")
      .into_iter()
      .filter(|a| a.body["name"] == "research-1-node-1")
      .map(|a| a.path)
      .collect();
    assert_eq!(sends.len(), 2, "{ending}");
    assert_ne!(sends[0], sends[1], "{ending}");
    assert_eq!(ground.turns_named("research-1").len(), 1, "{ending}");
    assert!(run.document_id.is_some(), "{ending}");
    assert_eq!(told_kinds(&ground), ["research-ended:1"], "{ending}");
  }
}

fn told_kinds(ground: &support::Ground) -> Vec<String> {
  ground
    .asked_path("receiver", "POST", "/instructions")
    .into_iter()
    .map(|a| a.body["kind"].as_str().unwrap_or_default().to_owned())
    .collect()
}

/// Two turns that each stall twice tell the room once that a step stalled, and the run files the answer it had,
/// its end told all the same.
#[tokio::test]
async fn a_turn_lost_twice_tells_the_room_once_and_the_run_goes_on() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    for name in ["research-1-node-1", "research-1-final"] {
      world.given_up.insert(name.into(), vec!["stalled", "stalled"]);
    }
  }
  let asked = ResearchRunAsk {
    room_id: Some(5),
    ..basic_ask()
  };
  client.ask_research(&asked).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert!(run.document_id.is_some());
  assert_eq!(ground.turns_named("research-1-final").len(), 2);
  until("the run's end told", || told_kinds(&ground).len() == 2).await;
  assert_eq!(told_kinds(&ground), ["research-stalled:1", "research-ended:1"]);
}

/// Agency restarting once a turn's end is handed back drops the session that turn stood in: the run ends that
/// session all the same, its rounds go on in a session started as the same seat, and nothing is lost
/// (`docs/runner.md`, 「Agency lost the session」).
#[tokio::test]
async fn agency_restarting_after_a_turn_ends_the_session_it_dropped_and_the_rounds_go_on() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().agency_restarts_after = Some("research-1".into());
  ground.world.lock().unwrap().raw.insert(1, mapped_result(&USUAL, &[]));
  client.ask_research(&basic_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  assert_eq!(
    started_on(&ground),
    ["seat-01", "seat-01", "seat-01", CHECKING, "seat-01"],
    "the task turn's, the passes', the rounds' and the narration's sessions go out as the run's seat, the \
     review's on the checking road"
  );
  assert!(
    ground
      .asked_path("agency", "DELETE", "/sessions/voyager@run:1")
      .iter()
      .any(|a| a.method == "DELETE"),
    "the session agency dropped with its restart is ended all the same, so its hold is let go"
  );
  assert_eq!(ground.turns_named("research-1-final").len(), 1);
  assert!(ground.app.store.holds(1).unwrap().is_empty(), "no session is left standing");
}

/// Agency restarting while a run's session waits between its turns answers the next turn 404: the turn is
/// sent once more on a session started again as the same seat (`docs/runner.md`, 「Agency lost the
/// session」).
#[tokio::test]
async fn agency_restarting_between_turns_sends_the_turn_again_on_a_new_session() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().agency_restarts_before = Some("research-1-final".into());
  ground.world.lock().unwrap().raw.insert(1, mapped_result(&USUAL, &[]));
  client.ask_research(&basic_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.error.as_deref()), (Some("answered"), None));
  assert_eq!(
    started_on(&ground),
    ["seat-01", "seat-01", "seat-01", "seat-01", CHECKING, "seat-01"],
    "every session of the run, the one started again among them, goes out as its one seat, the review's on the \
     checking road"
  );
  let rounds = sessions(&ground);
  assert_eq!(rounds[2]["labels"], rounds[3]["labels"], "the session is started again the same way");
  let finals = ground
    .asked_path("agency", "POST", "/sessions/")
    .into_iter()
    .filter(|a| a.body["name"] == "research-1-final")
    .map(|a| a.path)
    .collect::<Vec<_>>();
  assert_eq!(finals, ["/sessions/voyager@run:3/messages", "/sessions/voyager@run:4/messages"]);
  assert!(ground.app.store.holds(1).unwrap().is_empty(), "no session is left standing");
}
