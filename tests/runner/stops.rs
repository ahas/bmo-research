//! A run that fails, is handed back cut or is stopped, and who may stop it.

use super::*;

#[tokio::test]
async fn a_room_s_run_that_fails_tells_its_room_the_receiver_s_fixed_line_with_its_reason() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().raw.insert(1, "Thing-7B is a model.".into());
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, 1).await;
  assert_eq!(run.outcome.as_deref(), Some("failed"), "{:?}", run.error);
  let told = ground.asked_path("receiver", "POST", "/instructions");
  assert_eq!(told.len(), 1);
  let line = &told[0].body["line"];
  assert_eq!(line["code"], "research-failed");
  assert_eq!(line["run"], 1);
  assert!(line["why"].as_str().unwrap().contains("no TITLE: line"), "{line}");
  assert_eq!(Some(line["why"].as_str().unwrap()), run.error.as_deref());
}

#[tokio::test]
async fn a_room_s_run_handed_back_cut_tells_its_room_the_fixed_line() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().holding = true;
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  while ground.turns_named("research-1-preset").is_empty() {
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  assert_eq!(research_server::runner::hand_back(&ground.app).await, 1);
  let told = ground.asked_path("receiver", "POST", "/instructions");
  assert_eq!(told.len(), 1);
  let line = &told[0].body["line"];
  assert_eq!((line["code"].as_str(), line["run"].as_i64()), (Some("research-failed"), Some(1)));
  assert!(line["why"].as_str().unwrap().contains("research unit stopped"), "{line}");
}

#[tokio::test]
async fn one_run_going_is_stopped_at_once_its_turn_interrupted_its_session_ended_and_no_room_told() {
  let (ground, base, client) = served().await;
  ground.world.lock().unwrap().holding = true;
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  while ground.turns_named("research-1-preset").is_empty() {
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  let stopped = client.stop_research_run(1).await.unwrap();
  assert_eq!(stopped.state, ResearchRunState::Closed);
  assert_eq!(stopped.outcome.as_deref(), Some("cut"));
  assert_eq!(stopped.error.as_deref(), Some("stopped by its owner"));

  for _ in 0..1500 {
    if ground.app.store.holds(1).unwrap().is_empty() {
      break;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  assert!(ground.app.store.holds(1).unwrap().is_empty(), "its session was ended");
  assert!(
    ground.asked("agency").iter().any(|asked| asked.path.ends_with("/interrupt")),
    "its turn was interrupted"
  );
  assert!(
    !ground.asked_path("agency", "DELETE", "/sessions/").is_empty(),
    "its session was ended through agency"
  );
  tokio::time::sleep(Duration::from_millis(50)).await;
  assert!(
    ground.turns_named("research-1").is_empty(),
    "no turn follows the choice turn once stopped"
  );
  assert!(ground.asked_path("receiver", "POST", "/instructions").is_empty(), "no room is told");
  let row = ground.app.store.research_run(1).unwrap();
  assert_eq!(row.error.as_deref(), Some("stopped by its owner"));

  let (status, said) = raw(&base, reqwest::Method::POST, "/research-runs/1/stop", json!(null)).await;
  assert_eq!((status, said["code"].as_str()), (StatusCode::CONFLICT, Some("run-ended")));
}

#[tokio::test]
async fn a_caller_who_only_views_a_run_is_refused_when_stopping_it() {
  let (ground, base, client) = served().await;
  ground.world.lock().unwrap().holding = true;
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  ground.world.lock().unwrap().relate("user:12", "viewer", "research/run:1");
  let viewer = ResearchClient::new(&base).with_token("test-token").for_owner(Some(Owner::Account(12)));
  let refused = viewer.stop_research_run(1).await.unwrap_err();
  assert!(refused.starts_with("403 forbidden"), "{refused}");
  assert_ne!(ground.app.store.research_run(1).unwrap().state, ResearchRunState::Closed);
  ground.world.lock().unwrap().holding = false;
}

#[tokio::test]
async fn a_run_the_daemon_asked_for_or_one_unknown_is_refused_when_stopped_one_by_one() {
  let (ground, base, client) = served().await;
  ground.world.lock().unwrap().holding = true;
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let item = ground
    .app
    .store
    .ask("it", "example.org/r1", "R1", "https://example.org/r1", Shape::Investigation)
    .unwrap();
  let (run, _) = ground.app.store.start_try("it", &[item.id]).unwrap().unwrap();
  ground.app.store.keep_run_id(run, 1).unwrap();
  let (status, said) = raw(&base, reqwest::Method::POST, "/research-runs/1/stop", json!(null)).await;
  assert_eq!((status, said["code"].as_str()), (StatusCode::CONFLICT, Some("daemon-run")));
  assert_ne!(ground.app.store.research_run(1).unwrap().state, ResearchRunState::Closed);
  let (status, _) = raw(&base, reqwest::Method::POST, "/research-runs/99/stop", json!(null)).await;
  assert_eq!(status, StatusCode::NOT_FOUND);
  ground.world.lock().unwrap().holding = false;
}
