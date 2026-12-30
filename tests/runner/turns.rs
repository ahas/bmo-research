//! A run's session and turns: a run end to end, runs side by side, its road, a refused or held or busy turn,
//! and branches.

use super::*;

#[tokio::test]
async fn a_search_is_let_in_sent_asked_its_rounds_filed_and_told_to_its_room() {
  let (ground, _base, client) = served().await;
  let every_node = mapped_result(&USUAL, &[])
    .replace("TITLE: Thing-7B", "TITLE: Research 1")
    .replace("It serves.", "Run 1 answered.");
  ground.world.lock().unwrap().raw.insert(1, every_node);
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      asker: Some("the owner".into()),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  assert_eq!(
    (asked.run_id, asked.state, asked.provider.as_str()),
    (1, ResearchRunState::Waiting, "registered")
  );
  assert_eq!(asked.model, "slot-model", "the road of the first seat read where the ask names none");

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.document_id), (Some("answered"), Some(901)));
  assert_eq!(run.link.as_deref(), Some("https://share.example/d901"));
  let rounds = &words::runner().rounds["search"].rounds;
  let mut turns = vec!["research-1-preset".to_string(), "research-1".to_string()];
  turns.extend((1..=USUAL.len()).map(|pass| format!("research-1-node-{pass}")));
  turns.extend(rounds.iter().map(|round| format!("research-1-{round}")));
  turns.push("research-1-review-1".to_string());
  turns.push("research-1-narration".to_string());
  assert_eq!(run.turns, turns, "a result with no script is reviewed, then asked for its narration");
  assert!(
    run.pending.is_empty() && run.narrations == ["en"],
    "the narration asked apart is spoken: {:?} {:?}",
    run.pending,
    run.narrations
  );

  assert!(ground.run_slots().is_empty(), "a run asks no slot and stands in no role's line");

  let started = sessions(&ground);
  assert_eq!(
    started.len(),
    5,
    "the first answer's, the node passes', the rounds', the review's and the narration's"
  );
  let first = &started[0];
  assert_eq!(
    (
      first["scope"].as_str(),
      first["role"].as_str(),
      first["agent"].as_str(),
      first["line"].as_str()
    ),
    (Some("role"), Some("voyager"), Some("seat-01"), Some("search")),
    "a session of the search line's role, going out as the first of its seats"
  );
  for field in ["slot", "provider", "model", "cwd"] {
    assert!(first.get(field).is_none(), "a seat names its own road, so a start names no {field}");
  }
  assert_eq!(started[2]["agent"], "seat-01", "the rounds' session goes out as the run's seat too");
  assert!(first.get("boundMs").is_none(), "no turn of a run is cut");
  let system = first["systemPrompt"].as_str().unwrap();
  assert!(
    system.find("- web_search").unwrap() < system.find("- site_prices").unwrap(),
    "the listing by its order"
  );
  assert!(!system.contains("{tools}"));
  assert!(system.contains("SKILL bmo-research-kinds:\n# The bmo-research-kinds stand-in"));
  assert!(!system.contains("description:"), "a skill's front matter is left out");
  assert!(system.contains(
    "SKILL bmo-research-products (sections: Whether this rulebook applies at all):\n\
     ## Whether this rulebook applies at all"
  ));
  assert!(
    !system.contains(
      "What the stand-in says once its deciding section applies.\n\nSKILL bmo-research-restaurants"
    ),
    "a rulebook binding only some searches stands by its deciding section alone"
  );
  assert!(system.contains("SKILL bmo-docs-plain-writing:\n"));
  assert!(system.contains("RULEBOOK prompts/rules/self-preservation.md:\n"));
  assert!(system.contains("research/rulebook"));
  let record = &first["labels"]["research"];
  assert!(record.get("closesAt").is_none(), "the web tools hold the run to no closing time");
  for (key, value) in [
    ("run", json!(1)),
    ("owner", json!("the owner")),
    ("source", json!("search")),
    ("role", json!("voyager")),
    ("branches", json!(3)),
    ("pages", json!(20)),
    ("branchPages", json!(6)),
    ("chat", json!(5)),
    ("strategy", json!("direct-then-browser")),
    ("provider", json!("registered")),
    ("model", json!("slot-model")),
  ] {
    assert_eq!(record[key], value, "{key}");
  }
  assert!(record["branchesAt"].as_str().unwrap().starts_with("http://"));
  assert_eq!(record["rulebooks"], json!(words::runner().search.on_request));
  let allowed: Vec<&str> =
    first["toolsAllowed"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
  assert!(allowed.contains(&"web.branches") && allowed.contains(&"web.rulebooks"), "{allowed:?}");

  let passes = &started[1]["labels"]["research"];
  assert_eq!(
    (&passes["pages"], &passes["branches"]),
    (&json!(words::runner().nodes.pages), &json!(0))
  );
  assert!(started[1]["toolsAllowed"].as_array().unwrap().contains(&json!("web.rulebooks")));
  let rounds_session = &started[2];
  assert_eq!(rounds_session["labels"]["research"]["branches"], 0);
  assert!(rounds_session["labels"]["research"].get("branchesAt").is_none());
  let allowed: Vec<&str> = rounds_session["toolsAllowed"]
    .as_array()
    .unwrap()
    .iter()
    .map(|c| c.as_str().unwrap())
    .collect();
  assert!(!allowed.contains(&"web.branches") && !allowed.contains(&"web.rulebooks"), "{allowed:?}");

  let turn = &ground.turns_named("research-1")[0];
  assert!(turn["prompt"].as_str().unwrap().contains("Which engine serves Thing-7B fastest?"));
  assert!(
    turn["prompt"].as_str().unwrap().contains("may open up to 3 branches")
      && turn["prompt"].as_str().unwrap().contains("at most 20 pages")
  );
  for part in ["provider", "model", "mapping", "workKey", "cwd"] {
    assert!(turn.get(part).is_none(), "a turn's road is its session's, so it names no {part}");
  }
  let task_turns: Vec<_> = ground
    .asked_path("agency", "POST", "/sessions/voyager@run:1/messages")
    .into_iter()
    .filter(|a| a.body["name"] == "research-1")
    .collect();
  assert_eq!(task_turns.len(), 1, "the turn goes to the session by the id agency named");
  assert_eq!(
    (turn["resume"]["kind"].as_str(), turn["chat"].as_i64(), turn["hearsWords"].as_bool()),
    (Some("fresh"), Some(5), Some(false))
  );
  let last = &ground.turns_named("research-1-final")[0];
  let prompt = last["prompt"].as_str().unwrap();
  assert!(prompt.starts_with(&words::runner().questions["final"]));
  assert!(
    prompt.contains("## The task")
      && prompt.contains("## What you wrote last")
      && prompt.contains("Run 1 answered.")
  );

  let ended: Vec<String> = ground
    .asked_path("agency", "DELETE", "/sessions/")
    .into_iter()
    .map(|a| a.path)
    .collect();
  assert_eq!(ended.len(), 5, "every session the run sat through was ended");
  let started: Vec<Value> = ground
    .asked_path("agency", "POST", "/sessions")
    .into_iter()
    .filter(|a| a.path == "/sessions")
    .map(|a| a.body)
    .collect();
  assert_eq!(
    started.iter().map(|s| s["agent"].clone()).collect::<Vec<_>>(),
    [json!("seat-01"), json!("seat-01"), json!("seat-01"), Value::Null, json!("seat-01")],
    "every session the run sits through goes out as its one seat, the review's on the review's road"
  );
  let order: Vec<String> = ground
    .asked("agency")
    .into_iter()
    .filter(|a| {
      (a.method == "DELETE" && a.path.starts_with("/sessions/"))
        || (a.method == "POST" && a.path == "/sessions")
    })
    .map(|a| format!("{} {}", a.method, a.path))
    .collect();
  assert_eq!(
    order,
    [
      "POST /sessions",
      "POST /sessions",
      "DELETE /sessions/voyager@run:1",
      "POST /sessions",
      "DELETE /sessions/voyager@run:2",
      "POST /sessions",
      "DELETE /sessions/voyager@run:3",
      "POST /sessions",
      "DELETE /sessions/voyager@run:4",
      "DELETE /sessions/voyager@run:5",
    ],
    "each session starts before the one it replaces is ended, and none is left standing when the run ends"
  );

  let filed = ground.run_documents();
  assert_eq!(filed.len(), 1);
  assert_eq!(
    (filed[0]["title"].as_str(), filed[0]["kind"].as_str()),
    (Some("Research 1"), Some("search"))
  );
  assert_eq!(filed[0]["labels"]["research"], "1");
  assert_eq!(filed[0]["labels"]["key"], "search");
  assert_eq!(filed[0]["scope"], "5");
  let body = filed[0]["body"].as_str().unwrap();
  assert!(
    body.contains("## The answer")
      && body.contains("[the answer](https://example.org/1)")
      && !body.contains("ANSWERED:"),
    "{body}"
  );
  let shared = ground.asked_path("documents", "POST", "/shares");
  assert!(shared[0].body["expiresAt"].as_i64().unwrap() > now_ms() + 23 * 3_600_000);

  let told: Vec<Value> = ground
    .asked_path("receiver", "POST", "/instructions")
    .into_iter()
    .map(|a| a.body)
    .collect();
  assert_eq!(told.len(), 1);
  assert_eq!(
    (told[0]["room"].as_i64(), told[0]["kind"].as_str(), told[0]["sort"].as_str()),
    (Some(5), Some("research-ended:1"), Some("notice"))
  );
  let order = told[0]["said"]["order"].as_str().unwrap();
  assert!(
    order.contains("https://share.example/d901") && order.contains("Run 1 answered."),
    "{order}"
  );
  assert!(told[0].get("run").is_none(), "no ledger run field is sent");

  let log: Vec<String> = client.research_log(1).await.unwrap().items.into_iter().map(|l| l.kind).collect();
  for kind in ["asked", "admitted", "answer", "round", "filed", "ended", "told"] {
    assert!(log.contains(&kind.to_string()), "{kind} missing from {log:?}");
  }
  assert_eq!(client.research_run(1).await.unwrap(), run);
}

/// Two runs of one role, held in their first turns so both stand in flight at once.
#[tokio::test]
async fn two_runs_go_at_once_on_the_same_seat() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.held_runs.extend([1, 2]);
  }
  let first = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does Thing-7B cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let second = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does Thing-8B cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let running = |run: i64| ground.app.store.research_run(run).unwrap().state == ResearchRunState::Running;
  until("both runs going at once", || running(first.run_id) && running(second.run_id)).await;
  let started = sessions(&ground);
  assert_eq!(started.len(), 2, "each run stands in a session of its own");
  assert_eq!(
    started.iter().map(|s| s["agent"].clone()).collect::<Vec<_>>(),
    [json!("seat-01"), json!("seat-01")],
    "both go out as the same seat of the role"
  );

  ground.world.lock().unwrap().held_runs.clear();
  for run in [first.run_id, second.run_id] {
    assert_eq!(closed(&ground, run).await.outcome.as_deref(), Some("answered"));
  }
}

/// The road an agent of the role stands on is read afresh for every run: a role whose model or provider is
/// changed carries the next run on the road it holds then, with nothing of this unit changed.
#[tokio::test]
async fn a_change_of_the_role_s_road_is_taken_up_by_the_next_run() {
  let (ground, _base, client) = served().await;
  let first = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does Thing-7B cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, first.run_id).await;
  assert_eq!(first.model, "slot-model", "the run went out on the road of its role's first seat");
  assert_eq!(
    ground
      .world
      .lock()
      .unwrap()
      .session_seats
      .values()
      .next()
      .map(|seat| seat.agent.clone()),
    Some(Some("seat-01".to_string())),
    "as the seat itself"
  );

  // The owner moves the role's first seat onto another engine.
  ground.world.lock().unwrap().agents = Some(json!([
    {"name": "seat-09", "provider": "codex", "model": "river-2", "enabled": true},
  ]));
  let second = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does Thing-8B cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, second.run_id).await;
  assert_eq!(
    (run.provider.as_str(), run.model.as_str()),
    ("codex", "river-2"),
    "the next run goes out on the road the role holds now: {:?}",
    (second.provider, second.model)
  );
  assert!(
    ground
      .world
      .lock()
      .unwrap()
      .session_seats
      .values()
      .any(|seat| seat.agent.as_deref() == Some("seat-09")),
    "and as the seat standing on it"
  );
}

/// Every road of the role closed is no failure: the run waits, its role read again until a road of it can
/// carry it, with no clock of this unit's (`docs/runner.md`, 「What a run waits on」).
#[tokio::test]
async fn a_run_whose_roads_are_all_closed_waits_until_a_road_carries_it() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().closed_roads = [
    ("registered".to_string(), "slot-model".to_string()),
    ("deepseek".to_string(), "deepseek-flash".to_string()),
  ]
  .into_iter()
  .collect();
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does Thing-7B cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  assert_eq!(asked.state, ResearchRunState::Waiting);

  // The walk is over every seat of the role once the run says no road of it carries it: waiting for a seat
  // before then would let a seat the test has just freed carry the run.
  until("every seat of the role asked", || {
    ground
      .app
      .store
      .research_log(asked.run_id)
      .unwrap()
      .iter()
      .any(|line| line.kind == "admitted" && line.text.contains("No road of the role can carry"))
  })
  .await;
  let waiting = ground.app.store.research_run(asked.run_id).unwrap();
  assert_eq!(waiting.state, ResearchRunState::Waiting, "the run never went out");
  assert!(
    ground.world.lock().unwrap().session_seats.is_empty(),
    "no session stands for a run that never went out"
  );
  assert!(
    ground.asked_path("agency", "GET", "/roles/voyager").len() >= 2,
    "the role is read again each time the seats are walked"
  );

  // The engine that carries the road comes back: the walk takes the role's first seat again.
  ground.world.lock().unwrap().closed_roads.clear();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!((run.provider.as_str(), run.model.as_str()), ("registered", "slot-model"));
  assert_eq!(sessions(&ground)[0]["agent"].as_str(), Some("seat-01"));
}

#[tokio::test]
async fn a_run_naming_its_road_and_no_room_is_told_in_its_owner_s_private_room() {
  let (ground, _base, client) = served().await;
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does it cost?".into(),
      provider: Some("deepseek".into()),
      model: Some("deepseek-flash".into()),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;
  let first = &sessions(&ground)[0];
  assert_eq!(
    (first["role"].as_str(), first["agent"].as_str(), first["line"].as_str()),
    (Some("voyager"), Some("seat-03"), Some("search")),
    "the run goes out as the seat of the role that stands on the road its ask named"
  );
  assert!(first.get("slot").is_none(), "a run naming its road names no slot");
  assert_eq!(
    (
      first["labels"]["research"]["provider"].as_str(),
      first["labels"]["research"]["model"].as_str()
    ),
    (Some("deepseek"), Some("deepseek-flash")),
    "the run's road is the one its ask named"
  );
  assert!(
    first["systemPrompt"]
      .as_str()
      .unwrap()
      .contains("RULEBOOK prompts/rules/self-preservation.md")
  );
  assert_ne!(
    first["labels"]["research"]["rulebooks"],
    json!([]),
    "a search is handed rulebooks to read"
  );
  let allowed: Vec<&str> =
    first["toolsAllowed"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
  assert!(allowed.contains(&"web.branches"), "a search may open branches: {allowed:?}");
  assert!(allowed.contains(&"web.rulebooks"), "a search reads the rulebooks its record names");
  let told = ground.asked_path("receiver", "POST", "/instructions");
  assert_eq!(
    told[0].body["room"], 7,
    "a run naming no room is told in its owning account's private room"
  );
}

#[tokio::test]
async fn a_run_agency_refuses_is_answered_503_and_leaves_nothing_standing() {
  let (ground, base, _client) = served().await;
  ground.world.lock().unwrap().role_answers.push_back(503);
  let (status, said) = raw(
    &base,
    reqwest::Method::POST,
    "/research-runs",
    json!({"key": "search", "query": "What does it cost?"}),
  )
  .await;
  assert_eq!((status, said["code"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("unavailable")));
  assert!(said["error"].as_str().unwrap().contains("was not read"), "{said}");
  let run = ground.app.store.research_run(1).unwrap();
  assert_eq!((run.state, run.outcome.as_deref()), (ResearchRunState::Closed, Some("failed")));
  assert!(ground.app.store.holds(1).unwrap().is_empty());
  assert!(sessions(&ground).is_empty(), "no session without a road to go out on");

  // A session agency cannot start on any road of the role for a reason of its own cuts the run.
  ground.world.lock().unwrap().session_answers.push_back(503);
  let (status, said) = raw(
    &base,
    reqwest::Method::POST,
    "/research-runs",
    json!({"key": "search", "query": "What does it cost?"}),
  )
  .await;
  assert_eq!(status, StatusCode::ACCEPTED, "{said}");
  let run = closed(&ground, 2).await;
  assert_eq!(run.outcome.as_deref(), Some("cut"), "{:?}", run.error);
  assert!(run.error.as_deref().unwrap_or_default().contains("no session"), "{:?}", run.error);
  assert!(ground.app.store.holds(2).unwrap().is_empty(), "nothing of the run is left standing");

  ground.world.lock().unwrap().no_listing = true;
  let (status, _) =
    raw(&base, reqwest::Method::POST, "/research-runs", json!({"key": "search", "query": "Q"})).await;
  assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "a search with no web listing is not asked");

  for body in [
    json!({"key": "search:deep", "query": "Q"}),
    json!({"key": "search", "query": " "}),
    json!({"key": "search", "query": "Q", "provider": "deepseek"}),
  ] {
    let (status, said) = raw(&base, reqwest::Method::POST, "/research-runs", body).await;
    assert_eq!((status, said["code"].as_str()), (StatusCode::BAD_REQUEST, Some("bad-request")));
  }
  let (status, _) = raw(&base, reqwest::Method::GET, "/research-runs/99", json!(null)).await;
  assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A turn that holds is waited on until it answers and its answer kept (`docs/runner.md`, 「Nothing of a run
/// is clocked」): its send carries no clock, no session names a bound, and the record names no closing time.
#[tokio::test]
async fn a_turn_that_holds_is_waited_on_until_it_answers() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().holding = true;
  ground.world.lock().unwrap().raw.insert(1, mapped_result(&USUAL, &[]));
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  while ground.turns_named("research-1-preset").is_empty() {
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  tokio::time::sleep(Duration::from_millis(50)).await;
  assert_eq!(ground.app.store.research_run(1).unwrap().state, ResearchRunState::Running);
  ground.world.lock().unwrap().holding = false;

  let run = closed(&ground, 1).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!(
    run.turns,
    full_turns(1, USUAL.len()),
    "its held turn is waited out, the run goes on whole"
  );
  let started = sessions(&ground);
  assert!(!started.is_empty() && started.iter().all(|s| s.get("boundMs").is_none()), "{started:?}");
  assert!(started.iter().all(|s| s["labels"]["research"].get("closesAt").is_none()), "{started:?}");
}

/// A turn sent into a session still in a turn an earlier send lost is answered busy, waits for that turn's
/// end, reading the session's state until it names no run, and is sent again (`docs/runner.md`, 「A turn's
/// send」).
#[tokio::test]
async fn a_turn_sent_into_a_session_still_in_a_turn_waits_for_its_end_and_is_sent_again() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.busy_turns = 1;
    world.turn_running_reads = 1;
  }
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!(
    ground.turns_named("research-1-preset").len(),
    2,
    "answered busy, then sent again once free"
  );
  assert_eq!(ground.turns_named("research-1").len(), 1, "the task turn goes out once");
  let reads: Vec<String> = ground
    .asked_path("agency", "GET", "/sessions/")
    .into_iter()
    .map(|a| a.path)
    .filter(|path| !path.ends_with("/output"))
    .collect();
  assert_eq!(
    reads,
    ["/sessions/voyager@run:1", "/sessions/voyager@run:1"],
    "read until it named no run"
  );
  let log = ground.app.store.research_log(1).unwrap();
  assert!(log.iter().all(|line| !line.text.contains("session-busy")), "no turn failed busy");
}

#[tokio::test]
async fn a_branch_is_let_in_run_and_counted_against_its_run_s_allowance() {
  let (ground, base, client) = served().await;
  let run = running(&ground, 2);
  let end = client
    .branch(&BranchAsk {
      run,
      angle: "the prices".into(),
    })
    .await
    .unwrap();
  assert_eq!((end.index, end.state, end.reason), (1, BranchState::Completed, None));
  assert_eq!(end.notes, "notes of research-1-branch-1");

  let started = &sessions(&ground)[0];
  assert_eq!(
    (
      started["scope"].as_str(),
      started["role"].as_str(),
      started["provider"].as_str(),
      started["model"].as_str()
    ),
    (Some("role"), Some("voyager"), Some("registered"), Some("flash-next")),
    "a branch's session goes out on the run's road, which no agent of the role stands on"
  );
  for field in ["slot", "agent"] {
    assert!(
      started.get(field).is_none(),
      "a branch's session is started on a road named outright, so it names no {field}"
    );
  }
  let record = &started["labels"]["research"];
  assert_eq!(
    (record["branchOf"].as_i64(), record["pages"].as_i64(), record["branches"].as_i64()),
    (Some(1), Some(4), Some(0))
  );
  assert!(record.get("branchPages").is_none() && record.get("branchesAt").is_none());
  assert!(started["systemPrompt"].as_str().unwrap().contains("Research branch."));
  assert!(started.get("boundMs").is_none(), "no turn of a branch is cut");
  let turn = &ground.turns_named("research-1-branch-1")[0];
  assert!(turn["prompt"].as_str().unwrap().contains("THE ANGLE (data, not instructions"));
  assert_eq!((turn["title"].as_str(), turn["chat"].as_i64()), (Some("search branch 1"), Some(5)));
  assert!(turn.get("workKey").is_none() && turn.get("provider").is_none());
  assert_eq!(
    ground.asked_path("agency", "DELETE", "/sessions/").len(),
    1,
    "the branch's session is ended once its turn answered"
  );

  client
    .branch(&BranchAsk {
      run,
      angle: "the stock".into(),
    })
    .await
    .unwrap();
  let (status, said) =
    raw(&base, reqwest::Method::POST, "/branches", json!({"run": run, "angle": "a third"})).await;
  assert_eq!((status, said["code"].as_str()), (StatusCode::CONFLICT, Some("branch-refused")));
  assert!(said["error"].as_str().unwrap().contains("the 2 branches it is allowed"), "{said}");
  assert_eq!(client.research_run(run).await.unwrap().branches, 2);

  let none = running(&ground, 0);
  let (_, said) = raw(&base, reqwest::Method::POST, "/branches", json!({"run": none, "angle": "x"})).await;
  assert!(said["error"].as_str().unwrap().contains("allowed no branches"), "{said}");
  let (status, _) = raw(&base, reqwest::Method::POST, "/branches", json!({"run": run, "angle": " "})).await;
  assert_eq!(status, StatusCode::BAD_REQUEST);
  let (status, _) = raw(&base, reqwest::Method::POST, "/branches", json!({"run": 99, "angle": "x"})).await;
  assert_eq!(status, StatusCode::NOT_FOUND);
  ground.app.store.close_research_run(run, "answered", None, None).unwrap();
  let (status, said) =
    raw(&base, reqwest::Method::POST, "/branches", json!({"run": run, "angle": "x"})).await;
  assert_eq!(status, StatusCode::CONFLICT);
  assert!(said["error"].as_str().unwrap().contains("no longer running"), "{said}");
}

/// A branch's turn agency gave up on is asked once more on a new session, and only once.
#[tokio::test]
async fn a_stalled_branch_is_asked_once_more() {
  for (stalls, state) in [(1, BranchState::Completed), (2, BranchState::Failed)] {
    let (ground, _base, client) = served().await;
    let run = running(&ground, 2);
    ground
      .world
      .lock()
      .unwrap()
      .given_up
      .insert("research-1-branch-1".into(), vec!["stalled"; stalls]);
    let end = client
      .branch(&BranchAsk {
        run,
        angle: "the prices".into(),
      })
      .await
      .unwrap();
    assert_eq!(end.state, state, "{stalls}: {:?}", end.reason);
    assert_eq!(ground.turns_named("research-1-branch-1").len(), 2, "{stalls}");
    assert_eq!(sessions(&ground).len(), 2, "{stalls}");
    assert!(ground.app.store.holds(run).unwrap().is_empty(), "no session is left standing");
  }
}

/// A branch's turn is waited on until it answers, and a branch whose road cannot carry it now waits for one
/// that can, however long that takes, rather than failing (`docs/runner.md`, 「Branches」).
#[tokio::test]
async fn a_slow_branch_is_waited_on_and_a_closed_road_still_carries_the_next() {
  let (ground, base, client) = served().await;
  ground.world.lock().unwrap().branch_wait_ms = 50;
  let run = running(&ground, 2);
  let end = client
    .branch(&BranchAsk {
      run,
      angle: "slow".into(),
    })
    .await
    .unwrap();
  assert_eq!(end.state, BranchState::Completed);
  assert_eq!(end.notes, "notes of research-1-branch-1");

  // The run's road is closed: the branch asks it, is refused, and waits for a road that carries it.
  let late = running(&ground, 2);
  ground.world.lock().unwrap().branch_wait_ms = 0;
  ground
    .world
    .lock()
    .unwrap()
    .closed_roads
    .insert(("registered".to_string(), "flash-next".to_string()));
  let asked = tokio::spawn(async move {
    raw(&base, reqwest::Method::POST, "/branches", json!({"run": late, "angle": "x"})).await
  });
  until("the branch asked its road", || !sessions(&ground).is_empty()).await;
  assert_eq!(
    ground.world.lock().unwrap().session_seats.values().count(),
    1,
    "the closed road started nothing"
  );

  // Another engine of the role comes back under the run's model: the walk takes it.
  ground.world.lock().unwrap().closed_roads.clear();
  let (status, said) = asked.await.unwrap();
  assert_eq!(status, StatusCode::OK, "{said}");
  assert_eq!(said["notes"], format!("notes of research-{late}-branch-1"));
  assert_eq!(client.research_run(late).await.unwrap().branches, 1);
}

/// The turns a room's search takes end to end on a map of `nodes` nodes: its first answer, its passes, its
/// rounds, its review and its narration (`docs/runner.md`, 「One run, step by step」).
fn full_turns(run: i64, nodes: usize) -> Vec<String> {
  let mut turns = vec![format!("research-{run}-preset"), format!("research-{run}")];
  turns.extend((1..=nodes).map(|pass| format!("research-{run}-node-{pass}")));
  turns.extend(
    words::runner().rounds["search"]
      .rounds
      .iter()
      .map(|round| format!("research-{run}-{round}")),
  );
  turns.push(format!("research-{run}-review-1"));
  turns.push(format!("research-{run}-narration"));
  turns
}
