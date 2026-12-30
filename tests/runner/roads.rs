//! The road and seat a run goes out on: a named model, a supervisor's, a card taken, and the pool named to
//! agency.

use super::*;

#[tokio::test]
async fn a_run_naming_a_model_alone_goes_out_on_the_provider_an_agent_of_its_role_holds_it_under() {
  let (ground, _base, client) = served().await;
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      model: Some("deepseek-flash".into()),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  assert_eq!((asked.provider.as_str(), asked.model.as_str()), ("deepseek", "deepseek-flash"));
  assert!(
    !ground.asked_path("agency", "GET", "/roles/voyager").is_empty(),
    "the role's agents are read"
  );
  closed(&ground, asked.run_id).await;
  assert_eq!(
    seats_asked(&ground).first().map(|seat| seat.agent.clone()),
    Some(Some("seat-03".to_string())),
    "the run goes out as the switched-on agent naming that model, never the one switched off"
  );

  // A model no agent of the role names goes out on the provider the role stands on now.
  let other = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does the other one cost?".into(),
      model: Some("other-model".into()),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  assert_eq!((other.provider.as_str(), other.model.as_str()), ("registered", "other-model"));
  closed(&ground, other.run_id).await;
  let named = seats_asked(&ground).pop().unwrap();
  assert_eq!(
    (named.agent, named.provider, named.model),
    (None, "registered".to_string(), "other-model".to_string()),
    "a road no agent of the role names goes out on the provider the role stands on now"
  );
}

#[tokio::test]
async fn a_run_whose_role_agency_does_not_hold_is_refused_before_any_session_is_started() {
  let ground = support::ground(|s| s.runner.search_role = "nobody".into()).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let (status, said) = raw(
    &base,
    reqwest::Method::POST,
    "/research-runs",
    json!({"key": "search", "query": "What does it cost?", "model": "deepseek-flash"}),
  )
  .await;
  assert_eq!(status, StatusCode::BAD_GATEWAY, "{said}");
  assert!(ground.asked_path("agency", "POST", "/sessions").is_empty(), "nothing was started");
}

#[tokio::test]
async fn a_run_a_supervisor_asked_follows_it_where_its_seats_do_and_names_it_on_every_session() {
  let (ground, _base, client) = served().await;
  asker_world(&ground);
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      asked_by: Some("sup-a".into()),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  assert_eq!(
    (asked.provider.as_str(), asked.model.as_str()),
    ("registered", "flash-next"),
    "a seat that follows its asker goes out on the supervisor's road before its own"
  );
  assert!(
    ground
      .asked_path("agency", "GET", "/roles/voyager")
      .iter()
      .any(|asked| asked.path.contains("askedBy=sup-a")),
    "the role is read as the supervisor's runs see it"
  );
  let row = closed(&ground, asked.run_id).await;
  assert_eq!(row.asked_by.as_deref(), Some("sup-a"), "the run keeps the supervisor that asked it");
  let started = sessions(&ground);
  assert!(!started.is_empty());
  for body in &started {
    assert_eq!(body["askedBy"], "sup-a", "every session of the run names its supervisor: {body}");
    let seat = match review_sessions(&ground).contains(body) {
      true => (None, Some("claude-sonnet-5-5")),
      false => (Some("seat-01"), Some("flash-next")),
    };
    assert_eq!((body["agent"].as_str(), body["model"].as_str()), seat, "{body}");
  }

  // Where the supervisor's road cannot answer, the walk goes on to the seat's own road.
  ground
    .world
    .lock()
    .unwrap()
    .closed_roads
    .insert(("registered".into(), "flash-next".into()));
  let fallen = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does the other one cost?".into(),
      asked_by: Some("sup-a".into()),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let row = closed(&ground, fallen.run_id).await;
  assert_eq!((row.provider.as_str(), row.model.as_str()), ("registered", "slot-model"));
}

#[tokio::test]
async fn an_agent_naming_no_road_follows_the_supervisor_that_asked_and_answers_no_run_none_asked() {
  let (ground, _base, client) = served().await;
  asker_world(&ground);
  ground.world.lock().unwrap().agents = Some(json!([{"name": "seat-02", "enabled": true}]));
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      asked_by: Some("sup-a".into()),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let row = closed(&ground, asked.run_id).await;
  assert_eq!(
    (row.provider.as_str(), row.model.as_str(), row.outcome.as_deref()),
    ("registered", "flash-next", Some("answered"))
  );
  assert_eq!(
    seats_asked(&ground).first().and_then(|seat| seat.agent.clone()).as_deref(),
    Some("seat-02")
  );

  // A research no supervisor asked finds no seat with a road, and is refused saying where one is picked.
  let own = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does the other one cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap_err();
  assert!(own.to_string().contains("agents by feature"), "{own}");
  assert!(
    ground
      .asked_path("agency", "GET", "/roles/voyager")
      .iter()
      .any(|asked| !asked.path.contains("askedBy")),
  );
}

#[tokio::test]
async fn a_supervisor_agency_does_not_hold_is_kept_on_the_run_and_its_role_read_as_no_ones_ask() {
  let (ground, _base, client) = served().await;
  asker_world(&ground);
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      asked_by: Some("sup-gone".into()),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  assert_eq!((asked.provider.as_str(), asked.model.as_str()), ("registered", "slot-model"));
  let row = closed(&ground, asked.run_id).await;
  assert_eq!(row.outcome.as_deref(), Some("answered"), "{:?}", row.error);
  assert_eq!(row.asked_by.as_deref(), Some("sup-gone"));
  let started = sessions(&ground);
  assert!(!started.is_empty());
  assert!(started.iter().all(|body| body.get("askedBy").is_none()), "{started:?}");
}

#[tokio::test]
async fn a_supervisors_research_setting_wins_over_its_seats_and_yields_to_a_named_road_or_a_closed_one() {
  let (ground, _base, client) = served().await;
  asker_world(&ground);
  {
    let mut world = ground.world.lock().unwrap();
    world.supervisor_roads.insert("sup-b".into(), Vec::new());
    world
      .research_roads
      .insert("sup-b".into(), vec![json!({"provider": "registered", "model": "research-pick"})]);
  }
  let ask = |query: &str, supervisor: Option<&str>, model: Option<&str>| ResearchRunAsk {
    key: "search".into(),
    query: query.into(),
    asked_by: supervisor.map(str::to_owned),
    model: model.map(str::to_owned),
    ..ResearchRunAsk::default()
  };
  let admitted = |run: i64| {
    let log = ground.app.store.research_log(run).unwrap();
    log
      .into_iter()
      .find(|line| line.kind == "admitted")
      .map(|line| line.text)
      .unwrap_or_default()
  };

  // The setting comes first, and every session of the run goes out on it, naming no agent.
  let set = client.ask_research(&ask("What does it cost?", Some("sup-b"), None)).await.unwrap();
  let row = closed(&ground, set.run_id).await;
  assert_eq!((row.model.as_str(), row.outcome.as_deref()), ("research-pick", Some("answered")));
  assert!(admitted(set.run_id).contains("research setting"), "{}", admitted(set.run_id));
  let started = sessions(&ground);
  assert!(started.len() > 1, "the search and its review: {started:?}");
  let reviews = review_sessions(&ground);
  assert!(!reviews.is_empty(), "{started:?}");
  for body in &started {
    let model = match reviews.contains(body) {
      true => "claude-sonnet-5-5",
      false => "research-pick",
    };
    assert_eq!((body["model"].as_str(), body.get("agent")), (Some(model), None), "{body}");
    assert_eq!(body["askedBy"], "sup-b");
  }

  // A supervisor whose researches take the agents' own goes out on the road its seat follows it on.
  let other = client
    .ask_research(&ask("What does the other cost?", Some("sup-a"), None))
    .await
    .unwrap();
  assert_eq!(closed(&ground, other.run_id).await.model, "flash-next");
  assert!(admitted(other.run_id).contains("follows"), "{}", admitted(other.run_id));

  // A road the research names wins over the setting.
  let named = client
    .ask_research(&ask("What does a third cost?", Some("sup-b"), Some("deepseek-flash")))
    .await
    .unwrap();
  assert_eq!(closed(&ground, named.run_id).await.model, "deepseek-flash");
  assert!(admitted(named.run_id).contains("the road the research named"));

  // A setting whose road cannot carry the run is passed over for the agent's own, the log saying why.
  ground
    .world
    .lock()
    .unwrap()
    .closed_roads
    .insert(("registered".into(), "research-pick".into()));
  let fallen = client
    .ask_research(&ask("What does a fourth cost?", Some("sup-b"), None))
    .await
    .unwrap();
  assert_eq!(closed(&ground, fallen.run_id).await.model, "slot-model");
  let said = admitted(fallen.run_id);
  assert!(
    said.contains("its agent's own road") && said.contains("Passed over: registered · research-pick"),
    "{said}"
  );
  assert!(said.contains("cannot carry"), "agency's sentence is kept: {said}");

  // A research no supervisor asked never reads a setting.
  ground.world.lock().unwrap().closed_roads.clear();
  let own = client
    .ask_research(&ask("What does a fifth cost?", None, Some("slot-model")))
    .await
    .unwrap();
  assert_eq!(closed(&ground, own.run_id).await.model, "slot-model");
  assert!(admitted(own.run_id).contains("as seat-01"), "{}", admitted(own.run_id));
}

/// The seats the stand-in started sessions on, in the order they were started.
/// The seats each of the run's sessions went out on, in the order they were started.
fn seats_asked(ground: &support::Ground) -> Vec<support::Seat> {
  let mut seats: Vec<(i64, support::Seat)> = ground
    .world
    .lock()
    .unwrap()
    .session_seats
    .iter()
    .map(|(id, seat)| (id.rsplit(':').next().unwrap_or_default().parse().unwrap_or_default(), seat.clone()))
    .collect();
  seats.sort_by_key(|(started, _)| *started);
  seats.into_iter().map(|(_, seat)| seat).collect()
}

#[tokio::test]
async fn a_turn_whose_card_was_taken_is_sent_again_and_what_it_wrote_is_not_its_answer() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().taken_turns = 2;
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  let sends = ground.turns_named(&format!("research-{}-preset", asked.run_id));
  assert!(sends.len() >= 3, "the turn stopped twice was sent a third time: {}", sends.len());
  let said = ground.app.store.research_log(asked.run_id).unwrap();
  assert!(said.iter().any(|line| line.text.contains("card was taken")), "{said:?}");
}

#[tokio::test]
async fn a_session_with_no_demand_of_its_own_names_the_pool_to_agency() {
  let (ground, _base, client) = served().await;
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;
  let started = sessions(&ground);
  assert_eq!(started[0]["cardPool"], json!({ "key": "research", "cards": 1 }));
  assert!(started[0].get("cardRank").is_none(), "no rank is named while the setting names none");
}

#[tokio::test]
async fn a_run_walks_the_roads_picked_for_research_in_their_order_in_place_of_its_role_s_agents() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.functions = Some(json!([{"name": "research", "on": true, "roads": [
      {"provider": "tester-provider", "model": "first-model"},
      {"provider": "tester-provider", "model": "second-model"},
    ]}]));
    world.closed_roads.insert(("tester-provider".into(), "first-model".into()));
  }
  client.ask_research(&basic_ask()).await.unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.provider.as_str(), run.model.as_str()), ("tester-provider", "second-model"));
  let asked: Vec<_> = sessions(&ground).into_iter().take(2).map(|body| body["model"].clone()).collect();
  assert_eq!(asked, ["first-model", "second-model"]);
  assert!(sessions(&ground)[0].get("agent").is_none(), "a picked road names no agent");
}

#[tokio::test]
async fn research_that_rests_or_has_no_agent_is_refused_with_the_reason_and_starts_nothing() {
  let (ground, base, _client) = served().await;
  let ask = json!({"key": "search", "query": "What does it cost?"});
  ground.world.lock().unwrap().functions =
    Some(json!([{"name": "research", "on": false, "why": "Research is off.", "roads": []}]));
  let (status, said) = raw(&base, reqwest::Method::POST, "/research-runs", ask.clone()).await;
  assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{said}");
  assert!(said.to_string().contains("Research is off."), "{said}");

  {
    let mut world = ground.world.lock().unwrap();
    world.functions = None;
    world.agents = Some(json!([]));
  }
  let (status, said) = raw(&base, reqwest::Method::POST, "/research-runs", ask).await;
  assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{said}");
  assert!(said.to_string().contains("agents by feature"), "{said}");
  assert!(ground.asked_path("agency", "POST", "/sessions").is_empty(), "nothing was started");
}
