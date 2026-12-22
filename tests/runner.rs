//! The research runner against stand-in agency, artifact, receiver and tool host servers (`docs/runner.md`,
//! `docs/api.md`, 「research runs」 and 「research settings」): a run end to end — its seat, its session's
//! start with its record and capabilities, its first turn, its rounds, its filing and its room's
//! instruction — a run agency refuses, a turn waited on however long it holds and through a session still
//! in a turn, the branches and their allowance, the settings' round trip, a summary a result still writes
//! folded into its document's answer, a turn's text read whole, and a room's document given its narration's
//! sound at its head before its room is told.

use crate::support;
use crate::support::running;

use std::time::Duration;

use bmo_research_client::*;
use reqwest::StatusCode;
use research_server::document::draw;
use research_server::mindmap;
use research_server::runner::{Filing, PageAsk, finish_told, launch, node_order, review_seat, written};
use research_server::store::{NewResearchRun, now_ms};
use research_server::words;
use serde_json::{Value, json};

async fn served() -> (support::Ground, String, ResearchClient) {
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(support::account()));
  (ground, base, client)
}

async fn raw(base: &str, method: reqwest::Method, path: &str, body: Value) -> (StatusCode, Value) {
  let answer = reqwest::Client::new()
    .request(method, format!("{base}{path}"))
    .bearer_auth("test-token")
    .header("Owner-Key", support::ACCOUNT.to_string())
    .json(&body)
    .send()
    .await
    .unwrap();
  let status = answer.status();
  (status, answer.json().await.unwrap_or_default())
}

/// The run once it has closed and, where it tells its room, told it.
async fn closed(ground: &support::Ground, run: i64) -> ResearchRunView {
  for _ in 0..1500 {
    let row = ground.app.store.research_run(run).unwrap();
    let told = || ground.app.store.research_log(run).unwrap().iter().any(|line| line.kind == "told");
    if row.state == ResearchRunState::Closed && (!row.tells || told()) {
      return row.view();
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  panic!("research run {run} did not close");
}

/// A picture a comparison's section shows, so a test of the products in it is not asked about the section.
const TABLE_PICTURE: &str = "IMAGE: https://shop.example/compared.jpg :: the speakers side by side\nSOURCE [2]: \
                             https://shop.example/compared :: the comparison";

fn sessions(ground: &support::Ground) -> Vec<Value> {
  ground
    .asked_path("agency", "POST", "/sessions")
    .into_iter()
    .filter(|a| a.path == "/sessions")
    .map(|a| a.body)
    .collect()
}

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
    ("branchesToken", json!("test-token")),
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
  assert!(rounds_session["labels"]["research"].get("branchesToken").is_none());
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
    "every session the run sits through goes out as its one seat, the review's on the checking road"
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
  let shared = ground.asked_path("artifact", "POST", "/shares");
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

/// Waits until the condition holds, at most a few seconds.
async fn until(what: &str, mut holds: impl FnMut() -> bool) {
  for _ in 0..1_000 {
    if holds() {
      return;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  panic!("{what} did not come");
}

/// Two runs of one role, held in their first turns so both stand in flight at once.
#[tokio::test]
async fn two_runs_go_at_once_and_no_slot_is_asked_for_either() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    // The role's line is held to one run at a time, as agency holds a capped role's line.
    world.lining = true;
    world.role_cap = 1;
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
  assert!(ground.run_slots().is_empty(), "neither run asks a slot");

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
  assert!(ground.run_slots().is_empty(), "a run naming its road asks no slot for it");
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
  tokio::time::sleep(Duration::from_millis(300)).await;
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

  assert!(
    ground.asked_path("agency", "POST", "/slot-requests").is_empty(),
    "a branch asks no slot"
  );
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
  assert!(
    record.get("branchPages").is_none()
      && record.get("branchesAt").is_none()
      && record.get("branchesToken").is_none()
  );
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

/// A branch's turn is waited on until it answers, and a branch whose road cannot carry it now waits for one
/// that can, however long that takes, rather than failing (`docs/runner.md`, 「Branches」).
#[tokio::test]
async fn a_slow_branch_is_waited_on_and_a_closed_road_still_carries_the_next() {
  let (ground, base, client) = served().await;
  ground.world.lock().unwrap().branch_wait_ms = 400;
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

#[tokio::test]
async fn the_research_settings_are_read_changed_and_refused_where_they_do_not_stand() {
  let (ground, base, client) = served().await;
  let read = client.research_settings().await.unwrap();
  assert_eq!(
    (read.source.as_str(), read.branch_role.as_str(), read.strategy.as_str()),
    ("default", "voyager", "direct-then-browser")
  );
  let keys: Vec<&str> = read.keys.iter().map(|k| k.key.as_str()).collect();
  assert_eq!(keys, ["search", "references"]);
  assert_eq!(read.keys[0].branches, 3);
  assert_eq!(
    (read.verify_provider.as_str(), read.verify_model.as_str()),
    ("claude-code", "claude-sonnet-5-5")
  );
  assert_eq!(read.engines.unwrap()[0].name, "example-engine");
  let issued = &ground.asked_path("tool-host", "POST", "/tool-sessions")[0].body;
  assert_eq!(issued["namespaces"], json!(["explorer"]));
  assert!(issued.get("ttlMs").is_none(), "the record stands until its call ends: {issued}");
  assert!(issued["variables"]["BMO_DATA_DIR"].as_str().is_some());
  assert_eq!(ground.asked_path("tool-host", "DELETE", "/tool-sessions/tool-session-1").len(), 1);

  let changed = client
    .set_research_settings(&ResearchSettingsChange {
      branch_role: Some("scout".into()),
      host_interval_ms: Some(Some(250)),
      verify_provider: Some(String::new()),
      verify_model: Some("tester-model".into()),
      keys: Some(vec![ResearchKeySettings {
        key: "search".into(),
        branches: 2,
        pages: None,
        branch_pages: Some(5),
      }]),
      ..ResearchSettingsChange::default()
    })
    .await
    .unwrap();
  assert_eq!(
    (changed.source.as_str(), changed.branch_role.as_str(), changed.host_interval_ms),
    ("set", "scout", Some(250))
  );
  let search = changed.keys.iter().find(|k| k.key == "search").unwrap();
  assert_eq!((search.branches, search.pages, search.branch_pages), (2, Some(20), Some(5)));
  let again = client.research_settings().await.unwrap();
  assert_eq!(again.keys, changed.keys);
  assert_eq!((again.verify_provider.as_str(), again.verify_model.as_str()), ("", "tester-model"));

  let (_, said) =
    raw(&base, reqwest::Method::PUT, "/research-settings", json!({"hostIntervalMs": null})).await;
  assert!(said["hostIntervalMs"].is_null(), "null returns to the web tools' default");
  for body in [
    json!({"branchRole": "nobody"}),
    json!({"strategy": "guess"}),
    json!({"engineIntervalMs": -1}),
    json!({"keys": [{"key": "search:deep", "branches": 1}]}),
    json!({"keys": [{"key": "browse", "branches": 1}]}),
  ] {
    let (status, said) = raw(&base, reqwest::Method::PUT, "/research-settings", body.clone()).await;
    assert_eq!(
      (status, said["code"].as_str()),
      (StatusCode::BAD_REQUEST, Some("bad-request")),
      "{body}"
    );
  }
}

#[tokio::test]
async fn settings_kept_before_the_checking_road_read_with_its_default() {
  let (ground, _, client) = served().await;
  let kept = json!({"branchRole": "scout", "strategy": "direct-only", "hostIntervalMs": null,
    "engineIntervalMs": null, "keys": {"search": {"branches": 5, "pages": 20, "branch_pages": 6}}});
  ground.app.store.keep_research_settings(&kept.to_string()).unwrap();

  let read = client.research_settings().await.unwrap();
  assert_eq!(
    (read.source.as_str(), read.branch_role.as_str(), read.keys[0].branches),
    ("set", "scout", 5)
  );
  assert_eq!(
    (read.verify_provider.as_str(), read.verify_model.as_str()),
    ("claude-code", "claude-sonnet-5-5")
  );
}

#[test]
fn a_summary_a_result_still_writes_is_folded_into_the_answer() {
  let words = words::search_document("en");
  let answer = format!("## {}", words.answer);

  let drawn = draw(
    "TITLE: Pick\nTOPIC: What to buy\n\nVERDICT:\nBuy the B.\n\nSUMMARY:\n1. It is the cheapest.\n2. It ships \
     today.\n\nSECTION: Prices\nThe B costs less.\n\nUNCONFIRMED:\n1. Nothing.\n",
    words,
  );
  let body = &drawn.body;
  let (opened, prices) = (body.find(&answer).unwrap(), body.find("## Prices").unwrap());
  let held = &body[opened..prices];
  assert!(
    held.contains("Buy the B.")
      && held.contains("1. It is the cheapest.")
      && held.contains("2. It ships today."),
    "the summary stands in the answer's text: {body}"
  );
  assert_eq!(body.matches("## ").count(), 3, "no heading of its own: {body}");
  assert!(!body.contains("SUMMARY"), "{body}");

  let drawn = draw(
    "TITLE: Rate\nTOPIC: The rate\n\nSUMMARY:\n1. 1.25 as of today.\n\nSECTION: Grounds\nRead twice.\n",
    words,
  );
  assert!(
    drawn.body.starts_with(&format!("{answer}\n\n1. 1.25 as of today.")),
    "with no verdict the summary is the answer: {}",
    drawn.body
  );
}

#[test]
fn an_entry_that_states_why_it_carries_no_picture_draws_no_line_for_it() {
  let result = "TITLE: A cheap speaker\nTOPIC: Whether to buy it\n\nVERDICT:\nBuy the A.\n\n===ITEM===\n\
                NAME: Speaker A\nA cheap speaker.\nPICTURES: none :: the listing and two reviews were \
                opened, and neither shows the speaker itself\n";

  for language in ["en", "ko"] {
    let drawn = draw(result, words::search_document(language));
    assert!(!drawn.body.contains("PICTURES"), "the line itself stands nowhere: {}", drawn.body);
    assert!(!drawn.body.contains("neither shows"), "{}", drawn.body);
    assert!(drawn.body.contains("A cheap speaker."), "{}", drawn.body);
    assert!(drawn.pictures.is_empty(), "a reason fetches nothing: {:?}", drawn.pictures);
  }
}

#[test]
fn a_structure_line_that_says_only_that_nothing_is_there_is_not_drawn() {
  for language in ["en", "ko"] {
    let words = words::search_document(language);
    let none = &words.absent;
    let result = format!(
      "TITLE: Speakers\n\nVERDICT:\nBuy the A.\n\n===ITEM===\nNAME: Speaker A\nADDRESS: none\nMAP:\n\
       ROADVIEW: {none}\nRELEASED: none\nNEWER: {none}\nSTOCK: none :: x\nDEAL:\n\
       REVIEW: none :: Loud and clear. :: https://example.org/r\nSTOCK: in stock :: 12\nUNCONFIRMED:\n"
    );
    let drawn = draw(&result, words);
    for label in [&words.address, &words.map, &words.roadview, &words.released, &words.newer, &words.deal] {
      assert!(!drawn.body.contains(label.as_str()), "{label}: {}", drawn.body);
    }
    assert!(!drawn.body.contains(none.as_str()), "{}", drawn.body);
    assert!(
      drawn
        .body
        .contains(&format!("> Loud and clear.\n> — {}, [↗](https://example.org/r)", words.review)),
      "{}",
      drawn.body
    );
    assert!(drawn.body.contains(&format!("- {}: in stock · 12", words.stock)), "{}", drawn.body);
    assert_eq!(
      drawn.body.matches(&format!("- {}: ", words.stock)).count(),
      1,
      "the stock line is drawn once, for the value that has one: {}",
      drawn.body
    );
    assert!(
      !drawn.body.contains("none · x"),
      "the stock line that says only none is not drawn: {}",
      drawn.body
    );
    assert!(!drawn.body.contains(&words.unconfirmed), "{}", drawn.body);
  }
}

#[test]
fn a_node_marked_not_established_is_an_item_of_the_unconfirmed_list_and_no_section() {
  let en = words::search_document("en");
  let result = format!(
    "TITLE: Thing\n\nVERDICT:\nIt runs.\n\nSECTION: Claims\nFast.\n\nSECTION: Purpose ({})\nNODE: purpose\n\
     - What it is for\n\nSOURCE [1]: https://example.org/a :: the page\n",
    en.not_established
  );
  let drawn = draw(&result, en);
  assert!(!drawn.body.contains("## Purpose"), "{}", drawn.body);
  let unconfirmed = format!("## {}\n\n- Purpose: What it is for", en.unconfirmed);
  assert!(drawn.body.contains(&unconfirmed), "{}", drawn.body);
  assert!(
    drawn.body.find(&unconfirmed) < drawn.body.find(&format!("## {}", en.sources)),
    "{}",
    drawn.body
  );
  // A `PICTURES:` line standing before the section's content is dropped with the section: the content
  // stays its held line, and nothing of the section is drawn under the one before it.
  let pictured = format!(
    "TITLE: Thing\n\nVERDICT:\nIt runs.\n\nSECTION: Claims\nFast.\n\nSECTION: Purpose ({})\nPICTURES: none \
     :: nothing worth naming\n- What it is for\n\nSOURCE [1]: https://example.org/a :: the page\n",
    en.not_established
  );
  let drawn = draw(&pictured, en);
  assert!(!drawn.body.contains("## Purpose"), "{}", drawn.body);
  assert!(
    drawn.body.contains(&unconfirmed),
    "the content line is held, not the picture line: {}",
    drawn.body
  );
  assert!(!drawn.body.contains("nothing worth naming"), "{}", drawn.body);
  assert_eq!(
    drawn.body.matches("What it is for").count(),
    1,
    "the content stands once, in the unconfirmed list: {}",
    drawn.body
  );
  // An `IMAGE:` line inside the section is dropped with it too: no picture is drawn under the section
  // before it, while its `SOURCE` line still closes the sources.
  let imaged = format!(
    "TITLE: Thing\n\nVERDICT:\nIt runs.\n\nSECTION: Claims\nFast.\n\nSECTION: Purpose ({})\nIMAGE: \
     https://example.org/p.jpg :: its shape\nSOURCE [1]: https://example.org/a :: the page\n",
    en.not_established
  );
  let drawn = draw(&imaged, en);
  assert!(
    drawn.pictures.is_empty(),
    "the section's picture is dropped with it: {:?}",
    drawn.pictures
  );
  assert!(!drawn.body.contains("its shape"), "{}", drawn.body);
  assert!(drawn.body.contains("[the page](https://example.org/a)"), "{}", drawn.body);
}

#[test]
fn a_turn_s_text_is_read_from_its_last_head_its_answer_where_the_text_holds_no_more() {
  let head = "ANSWERED: yes :: it\nTITLE: A thing\n\nVERDICT:\nIt works.\n\nSECTION: Plan\nStage 1.";
  let tail = "SECTION: Plan (continued)\nStage 2.";
  let turn = json!({"answer": tail, "text": format!("I will read the card first.\n\n{head}\n\n{tail}")});
  assert_eq!(
    written(&turn),
    format!("{head}\n\n{tail}"),
    "the head on, the chatter before it left out"
  );
  let drafted = format!("TITLE: A draft\n\nIt reads.\n\n{head}\n\n{tail}");
  let turn = json!({"answer": tail, "text": drafted});
  assert_eq!(written(&turn), format!("{head}\n\n{tail}"), "the last head, whole");
  let parted = "ANSWERED: yes :: it\n\nTITLE: A thing\nVERDICT:\nIt works.";
  let turn = json!({"answer": "It works.", "text": format!("Now the result.\n\n{parted}")});
  assert_eq!(written(&turn), parted);
  let turn = json!({"answer": tail, "text": format!("The notes so far.\n\n{tail}")});
  assert_eq!(written(&turn), format!("The notes so far.\n\n{tail}"), "the whole where no head opens");
  let turn = json!({"answer": head, "text": head});
  assert_eq!(written(&turn), head);
  let turn = json!({"answer": "", "text": format!("{head}\n\n{tail}")});
  assert_eq!(written(&turn), format!("{head}\n\n{tail}"));
  let turn = json!({"answer": "The answer."});
  assert_eq!(written(&turn), "The answer.");
}

const CHATTER: &str = "I will read the card first.";
const HEAD_BLOCK: &str = "ANSWERED: yes :: the run\nTITLE: Research 1\nTOPIC: What run 1 found\n\nVERDICT:\nThe starter \
                          is worn.\n\nSECTION: Answer\nNODE: answer\nWorn.\nPICTURES: none :: nothing to \
                          show\n\nSECTION: Basis\nNODE: basis\nThe maker says so.\nPICTURES: none :: nothing \
                          to show";
const LAST_BLOCK: &str = "UNCONFIRMED:\n1. The bulb.\nSOURCE [1]: https://example.org/starter :: the cause";

#[tokio::test]
async fn a_room_s_first_answer_in_several_blocks_is_kept_from_its_head_to_its_end() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.preset = Some("simple".into());
    world
      .blocks
      .insert("research-1".into(), [CHATTER, HEAD_BLOCK, LAST_BLOCK].map(str::to_owned).to_vec());
    // The turns after the first answer write nothing, so what the run keeps is that answer's.
    world.failing.insert(1);
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Why does the lamp flicker?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  for name in ["research-1-preset", "research-1"] {
    let sent = ground.turns_named(name);
    assert_eq!(sent.len(), 1, "{name} goes to the session's messages");
  }
  let written = ground.app.store.research_run(asked.run_id).unwrap().written.unwrap();
  assert!(written.starts_with(HEAD_BLOCK), "from the head, the chatter left out: {written}");
  assert!(written.contains(LAST_BLOCK), "to the last block: {written}");
}

#[tokio::test]
async fn a_turn_whose_output_names_another_run_is_read_from_its_answer_alone() {
  let ground = support::ground(|_| {}).await;
  ground
    .world
    .lock()
    .unwrap()
    .blocks
    .insert("research-1".into(), [HEAD_BLOCK, LAST_BLOCK].map(str::to_owned).to_vec());
  let body = json!({"prompt": "Look.", "name": "research-1"});
  let end = ground.app.peers.send_turn("voyager@run:1", &body).await.unwrap();
  assert_eq!(written(&end), format!("{HEAD_BLOCK}\n\n{LAST_BLOCK}"));
  ground.world.lock().unwrap().output_of_another_run = true;
  let end = ground.app.peers.send_turn("voyager@run:1", &body).await.unwrap();
  assert_eq!(written(&end), LAST_BLOCK);
}

/// A room's result whose script for the ear is `script`, written in the question's language.
fn narrated_result(run: i64, script: &str) -> String {
  format!(
    "ANSWERED: yes :: the run\nTITLE: Research {run}\nTOPIC: What run {run} found\n\nLISTEN:\n{script}\n\n\
     VERDICT:\nRun {run} answered.\n\nUNCONFIRMED:\n1. Nothing.\nSOURCE [1]: https://example.org/{run} :: the \
     answer\n"
  )
}

/// The run once it has closed and its log says `kind` with `words` in its text.
async fn closed_saying(ground: &support::Ground, run: i64, kind: &str, words: &str) -> ResearchRunView {
  for _ in 0..1500 {
    let row = ground.app.store.research_run(run).unwrap();
    let said = ground
      .app
      .store
      .research_log(run)
      .unwrap()
      .iter()
      .any(|l| l.kind == kind && l.text.contains(words));
    if row.state == ResearchRunState::Closed && said {
      return row.view();
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
  }
  panic!("research run {run} did not close saying {words}");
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
  let asked = ground.asked_path("voice", "POST", "/syntheses");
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
  let asked = ground.asked_path("voice", "POST", "/syntheses");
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
    world.voice_failing = true;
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

  ground.world.lock().unwrap().voice_failing = false;
  finish_told(&ground.app, &due[0]).await;
  assert_eq!(
    ground.synthesis_keys(),
    ["research:901:ko", "research:901:ko:1"],
    "a failed one asked anew"
  );
  assert_eq!(ground.spoken(), [script, script], "spoken as written, untranslated");
  let asked = ground.asked_path("voice", "POST", "/syntheses");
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
    world.voice_failing = true;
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
    world.voice_failing = true;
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
  let run = closed_saying(&ground, 1, "narration", "was not made").await;
  assert_eq!(run.pending, ["narration-en"]);
  closed_saying(&ground, 1, "told", "was told").await;
  assert_eq!(
    ground.asked_path("receiver", "POST", "/instructions").len(),
    1,
    "the room is told the link at the sound's first failure"
  );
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

/// Every search is told its title is a noun phrase naming the subject, never a sentence or a verdict, and
/// short enough for the archive to show it whole on a phone (`docs/design.md`, 「Reports and rooms」).
#[test]
fn a_search_is_told_its_title_names_its_subject_in_a_bounded_noun_phrase() {
  support::skills();
  let system = research_server::runner::search_instructions("- web_search").unwrap();
  let rule = system
    .lines()
    .find(|line| line.starts_with("- \"TITLE: "))
    .expect("the TITLE line's rule");
  for words in [
    "a noun phrase",
    "never a sentence",
    "no verdict",
    "At most 15 Korean syllables, spaces not counted, or 30 characters in English",
  ] {
    assert!(rule.contains(words), "{words} missing from {rule}");
  }
  assert!(!rule.contains("headline"), "{rule}");
}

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

/// A role whose first agent follows its asker on a road of its own, whose second names no road, and whose third
/// keeps to its own road; and a supervisor holding one road of its own.
fn asker_world(ground: &support::Ground) {
  let mut world = ground.world.lock().unwrap();
  world.agents = Some(json!([
    {"name": "seat-01", "provider": "registered", "model": "slot-model", "enabled": true, "followsAsker": true},
    {"name": "seat-02", "enabled": true},
    {"name": "seat-03", "provider": "deepseek", "model": "deepseek-flash", "enabled": true},
  ]));
  world
    .supervisor_roads
    .insert("sup-a".into(), vec![json!({"provider": "registered", "model": "flash-next"})]);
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

  // A research no supervisor asked reads the role as before and names no supervisor.
  let own = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What does the other one cost?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  assert_eq!(own.model, "", "no seat names a road of its own");
  assert_eq!(ground.app.store.research_run(own.run_id).unwrap().asked_by, None);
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
async fn a_room_s_document_keeps_the_pictures_it_read_and_names_their_source() {
  let (ground, _base, client) = served().await;
  let png = b"\x89PNG\r\n\x1a\nscreen".to_vec();
  ground
    .world
    .lock()
    .unwrap()
    .pictures
    .insert("https://example.org/screen.png".into(), ("image/png".into(), png.clone()));
  let result = "ANSWERED: yes :: the run\nTITLE: Research 1\nTOPIC: What run 1 found\n\n\
                VERDICT:\nRun 1 answered.\n\nSECTION: The screen\n\n\
                IMAGE: https://example.org/screen.png :: the settings screen\n\n\
                SOURCE [1]: https://example.org/page :: the product page\n\n\
                UNCONFIRMED:\n1. Nothing.\n";
  ground.world.lock().unwrap().raw.insert(1, result.into());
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
  let filed = ground.run_documents();
  let body = filed[0]["body"].as_str().unwrap();
  assert!(
    body.contains("![the settings screen — Source: the product page](picture-01.png)"),
    "{body}"
  );

  let attached: Vec<_> = ground
    .world
    .lock()
    .unwrap()
    .attachments
    .iter()
    .filter(|one| one.document == 901 && one.name.starts_with("picture"))
    .map(|one| (one.name.clone(), one.media_type.clone(), one.bytes.clone()))
    .collect();
  assert_eq!(attached, [("picture-01.png".to_string(), "image/png".to_string(), png)]);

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
}

#[tokio::test]
async fn a_marked_picture_s_figure_names_the_kept_file_and_the_address_where_the_archive_refuses_it() {
  for refused in [false, true] {
    let (ground, _base, client) = served().await;
    {
      let mut world = ground.world.lock().unwrap();
      world
        .pictures
        .insert("https://example.org/screen.png".into(), ("image/png".into(), b"screen".to_vec()));
      if refused {
        // A file already kept under the picture's name makes the archive refuse it.
        world.attachments.push(support::Attached {
          document: 901,
          id: 1,
          name: "picture-01.png".into(),
          media_type: "image/png".into(),
          role: None,
          bytes: Vec::new(),
        });
      }
      world.raw.insert(
        1,
        "ANSWERED: yes :: the run\nTITLE: Research 1\nTOPIC: What run 1 found\n\nVERDICT:\nRun 1 \
         answered.\n\nSECTION: The screen\n\nIMAGE: https://example.org/screen.png :: the settings screen\n\
         MARK: 0.2 0.8 :: the switch\nSOURCE [1]: https://example.org/page :: the product page\n\n\
         UNCONFIRMED:\n1. Nothing.\n"
          .into(),
      );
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
    closed(&ground, 1).await;

    let body = match refused {
      false => ground.run_documents()[0]["body"].clone(),
      true => ground.asked_path("artifact", "PATCH", "/documents/901")[0].body["body"].clone(),
    };
    let image = match refused {
      false => "\"image\":\"picture-01.png\"",
      true => "\"image\":\"https://example.org/screen.png\"",
    };
    let body = body.as_str().unwrap();
    assert!(body.contains("```figure\n") && body.contains(image), "{body}");
  }
}

#[tokio::test]
async fn a_picture_with_no_source_entry_is_left_out_and_nothing_is_fetched() {
  let (ground, _base, client) = served().await;
  ground
    .world
    .lock()
    .unwrap()
    .pictures
    .insert("https://example.org/screen.png".into(), ("image/png".into(), b"screen".to_vec()));
  let result = "ANSWERED: yes :: the run\nTITLE: Research 1\nTOPIC: What run 1 found\n\n\
                VERDICT:\nRun 1 answered.\n\nSECTION: The screen\n\n\
                IMAGE: https://example.org/screen.png :: the settings screen\n\n\
                UNCONFIRMED:\n1. Nothing.\n";
  ground.world.lock().unwrap().raw.insert(1, result.into());
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, 1).await;

  let filed = ground.run_documents();
  let body = filed[0]["body"].as_str().unwrap();
  assert!(!body.contains("picture-01"), "the picture is left out: {body}");
  assert!(
    ground
      .world
      .lock()
      .unwrap()
      .attachments
      .iter()
      .all(|one| !one.name.starts_with("picture"))
  );
  let calls = ground.asked_path("tool-host", "POST", "/tool-calls");
  assert!(
    calls.iter().all(|ask| ask.body["name"] != "fetch_raster"),
    "nobody fetches a picture the report does not source"
  );
}

#[test]
fn a_scope_marker_is_read_from_the_first_line_alone() {
  use research_server::runner::scope_marker;
  assert!(scope_marker("OUT OF SCOPE\n", "OUT OF SCOPE"));
  assert!(scope_marker("\n  OUT OF SCOPE: libexample 1.4.1\n", "OUT OF SCOPE"));
  assert!(!scope_marker("IN SCOPE\n", "OUT OF SCOPE"));
  assert!(!scope_marker("", "OUT OF SCOPE"));
  assert!(
    !scope_marker("A document says the advisory is OUT OF SCOPE.\n", "OUT OF SCOPE"),
    "a document that merely mentions the words is never read as a skip"
  );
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

/// The keys of the nodes a run is held to, as its row keeps them, and the preset they came from.
fn held_nodes(ground: &support::Ground, run: i64) -> (Option<String>, Vec<String>) {
  let row = ground.app.store.research_run(run).unwrap();
  let keys = row
    .nodes
    .map(|map| map.nodes.into_iter().map(|node| node.key).collect())
    .unwrap_or_default();
  (row.preset, keys)
}

#[tokio::test]
async fn a_run_carries_the_map_of_its_ask_and_the_one_round_list_of_its_key() {
  let (ground, _base, client) = served().await;
  let seeded: Vec<String> =
    words::seed_preset("default").map.nodes.iter().map(|node| node.key.clone()).collect();
  let usual: Vec<String> = seeded.iter().filter(|key| *key != "measurement").cloned().collect();
  let (usual, all): (&[String], &[String]) = (&usual, &seeded);
  let none: &[&str] = &[];
  let rounds = &words::runner().rounds["search"].rounds;
  let cases = [
    ("search", None, none, Some(usual)),
    ("search", Some("default"), none, Some(usual)),
    ("search", Some("default"), &["measurement"], Some(all)),
  ];
  for (key, preset, include, nodes) in cases {
    let asked = client
      .ask_research(&ResearchRunAsk {
        key: key.into(),
        preset: preset.map(str::to_owned),
        include: include.iter().map(|key| (*key).to_owned()).collect(),
        ..basic_ask()
      })
      .await
      .unwrap();
    let asked_id = asked.run_id;
    let run = closed(&ground, asked_id).await;
    let (held, keys) = held_nodes(&ground, asked_id);
    assert_eq!(held.as_deref(), nodes.map(|_| "default"), "{key} {preset:?}");
    assert_eq!(keys, nodes.unwrap_or_default(), "{key} {preset:?} {include:?}");
    let turn = &ground.turns_named(&format!("research-{asked_id}"))[0];
    let prompt = turn["prompt"].as_str().unwrap();
    for node in &seeded {
      assert_eq!(prompt.contains(&format!("- {node} :: ")), keys.contains(node), "{key}: {node}");
    }
    let asked: Vec<String> = run
      .turns
      .iter()
      .filter(|name| rounds.iter().any(|r| name.ends_with(&format!("-{r}"))))
      .cloned()
      .collect();
    let expected: Vec<String> = rounds.iter().map(|r| format!("research-{}-{r}", asked_id)).collect();
    assert_eq!(asked, expected, "one key carries one round list: {:?}", run.turns);
  }
}

/// The passes a mapped run takes are bounded by the map it carries: `per_node` of `[nodes]` for each node of
/// it, however many nodes its passes keep adding (`docs/runner.md`, 「The node passes」).
#[tokio::test]
async fn the_passes_a_run_takes_follow_the_size_of_its_map() {
  let (ground, _base, client) = served().await;
  let node = |key: &str| PresetNode {
    key: key.into(),
    ko: key.into(),
    en: key.into(),
    holds: "what it holds".into(),
    optional: false,
    x: None,
    y: None,
  };
  ground
    .app
    .store
    .put_preset(
      "pair",
      &PresetPut {
        purpose: "a question after one value".into(),
        map: PresetMap {
          nodes: vec![node("answer"), node("basis")],
          links: vec![],
        },
      },
    )
    .unwrap();
  let per_node = words::runner().nodes.per_node;
  for (preset, nodes) in [(None, 6), (Some("pair"), 2)] {
    let asked = client
      .ask_research(&ResearchRunAsk {
        key: "search".into(),
        preset: preset.map(str::to_owned),
        ..basic_ask()
      })
      .await
      .unwrap();
    let run = asked.run_id;
    // Every pass writes a result with one node of its own beside the map's, so the passes run to their bound.
    let added: Vec<String> = (1..=per_node * nodes * 2).map(|n| format!("extra-{n}")).collect();
    let added: Vec<&str> = added.iter().map(String::as_str).collect();
    ground.world.lock().unwrap().node = added
      .iter()
      .map(|extra| mapped_result(&USUAL, &[*extra]))
      .collect::<std::collections::VecDeque<String>>();
    let closed = closed(&ground, run).await;
    let passes = closed.turns.iter().filter(|name| name.contains("-node-")).count();
    assert_eq!(passes, per_node * nodes, "{preset:?}: {:?}", closed.turns);
  }
}

#[tokio::test]
async fn a_room_s_run_naming_no_preset_picks_one_in_its_choice_turn() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().preset = Some("troubleshoot".into());
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Why does the lamp flicker?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  let (held, keys) = held_nodes(&ground, asked.run_id);
  let expected: Vec<String> = words::seed_preset("troubleshoot")
    .map
    .nodes
    .iter()
    .map(|node| node.key.clone())
    .collect();
  assert_eq!(held.as_deref(), Some("troubleshoot"));
  assert_eq!(keys, expected);
  let choice = ground.turns_named("research-1-preset");
  assert_eq!(choice.len(), 1);
  let choice_prompt = choice[0]["prompt"].as_str().unwrap();
  for name in ["default", "simple", "survey", "troubleshoot"] {
    let preset = words::seed_preset(name);
    assert!(choice_prompt.contains(&format!("- {name} :: {}", preset.purpose)), "{choice_prompt}");
  }
  let task = ground.turns_named("research-1");
  assert_eq!(task.len(), 1);
  let prompt = task[0]["prompt"].as_str().unwrap();
  for key in &expected {
    assert!(prompt.contains(&format!("- {key} :: ")), "{key}: {prompt}");
  }
  assert_eq!(run.turns.first().map(String::as_str), Some("research-1-preset"));
}

#[tokio::test]
async fn a_run_is_mapped_by_its_owner_s_preset_named_by_the_ask_or_chosen_as_its_default() {
  let (ground, _base, client) = served().await;
  let map = words::seed_preset("simple").map.clone();
  let own = PresetPut {
    purpose: "An owner's.".into(),
    map,
  };
  client.put_owned_preset("group:1", "ours", &own).await.unwrap();
  client
    .change_owned_presets(
      "group:1",
      &OwnedPresetsChange {
        default: Some(Some("ours".into())),
        rooms: Some(vec![5]),
      },
    )
    .await
    .unwrap();
  let room = |id: i64, preset: Option<&str>| ResearchRunAsk {
    room_id: Some(id),
    preset: preset.map(str::to_owned),
    ..basic_ask()
  };

  // A paired room's run naming none takes the default with no choice turn; one naming it takes it too.
  for preset in [None, Some("ours")] {
    let asked = client.ask_research(&room(5, preset)).await.unwrap();
    closed(&ground, asked.run_id).await;
    assert_eq!(held_nodes(&ground, asked.run_id).0.as_deref(), Some("ours"));
    assert!(ground.turns_named(&format!("research-{}-preset", asked.run_id)).is_empty());
  }
  // The label of the route stands in for the room's.
  let asked = client.ask_owned_research("group:1", &room(8, None)).await.unwrap();
  closed(&ground, asked.run_id).await;
  assert_eq!(held_nodes(&ground, asked.run_id).0.as_deref(), Some("ours"));
  // A room paired with no owner, and another owner's label, reach no preset of this one.
  for refused in [
    client.ask_research(&room(8, Some("ours"))).await,
    client.ask_owned_research("group:2", &room(5, Some("ours"))).await,
  ] {
    let refused = refused.unwrap_err();
    assert!(
      refused.starts_with("400 bad-request") && refused.contains("no preset ours"),
      "{refused}"
    );
  }
}

#[tokio::test]
async fn a_choice_turn_naming_the_survey_preset_gives_the_run_the_survey_map() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().preset = Some("survey".into());
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "What do the official docs of three engines say about their context limits?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  let (held, keys) = held_nodes(&ground, asked.run_id);
  assert_eq!(held.as_deref(), Some("survey"));
  assert_eq!(keys, ["scope", "values", "comparison", "gaps"]);
}

#[tokio::test]
async fn a_choice_turn_naming_no_preset_takes_the_default_one() {
  for answer in ["", "I think the first one"] {
    let (ground, _base, client) = served().await;
    ground.world.lock().unwrap().preset = Some(answer.into());
    let asked = client.ask_research(&basic_ask()).await.unwrap();
    let run = closed(&ground, asked.run_id).await;
    assert_eq!(run.outcome.as_deref(), Some("answered"), "{answer:?}: {:?}", run.error);
    let (held, keys) = held_nodes(&ground, asked.run_id);
    let expected: Vec<String> = words::seed_preset("default")
      .map
      .nodes
      .iter()
      .filter(|node| !node.optional)
      .map(|node| node.key.clone())
      .collect();
    assert_eq!(held.as_deref(), Some("default"), "{answer:?}");
    assert_eq!(keys, expected, "{answer:?}");
    let log = ground.app.store.research_log(asked.run_id).unwrap();
    assert!(
      log.iter().any(|line| line.kind == "preset" && line.text.contains("default")),
      "{answer:?}: {log:?}"
    );
  }
}

#[tokio::test]
async fn a_run_whose_map_is_already_set_asks_no_choice_turn() {
  let (ground, _base, client) = served().await;
  let named = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      preset: Some("default".into()),
      ..basic_ask()
    })
    .await
    .unwrap();
  closed(&ground, named.run_id).await;
  assert!(ground.turns_named(&format!("research-{}-preset", named.run_id)).is_empty());

  let page = launch(
    ground.app.clone(),
    basic_ask(),
    Filing::Page(PageAsk {
      category: "manual".into(),
      ..PageAsk::default()
    }),
    None,
    None,
  )
  .await
  .ok()
  .unwrap();
  closed(&ground, page.run_id).await;
  assert!(ground.turns_named(&format!("research-{}-preset", page.run_id)).is_empty());

  let references = client
    .ask_research(&ResearchRunAsk {
      key: "references".into(),
      query: "A dossier".into(),
      options: Some(json!({
        "subjectKey": "s-1",
        "kind": "character",
        "language": "en",
        "candidateLimit": 4,
        "requireLicence": false
      })),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, references.run_id).await;
  assert!(ground.turns_named(&format!("research-{}-preset", references.run_id)).is_empty());
}

#[tokio::test]
async fn an_ask_its_map_cannot_stand_on_is_refused_before_a_run_is_opened() {
  let (ground, base, _client) = served().await;
  for (body, why) in [
    (json!({"key": "references", "query": "Q", "preset": "default"}), "carries no map"),
    (json!({"key": "references", "query": "Q", "include": ["measurement"]}), "carries no map"),
    (json!({"key": "search", "query": "Q", "preset": "nowhere"}), "no preset nowhere"),
    (json!({"key": "search", "query": "Q", "include": ["purpose"]}), "includes no node"),
    (json!({"key": "search", "query": "Q", "include": ["nothing"]}), "includes no node"),
    (
      json!({"key": "search", "query": "Q", "preset": "default", "include": ["purpose"]}),
      "no optional node",
    ),
    (
      json!({"key": "search", "query": "Q", "preset": "default", "include": ["nothing"]}),
      "no optional node",
    ),
  ] {
    let (status, said) = raw(&base, reqwest::Method::POST, "/research-runs", body.clone()).await;
    assert_eq!(
      (status, said["code"].as_str()),
      (StatusCode::BAD_REQUEST, Some("bad-request")),
      "{body}"
    );
    assert!(said["error"].as_str().unwrap().contains(why), "{body}: {said}");
  }
  assert!(ground.app.store.research_run(1).is_err(), "no run was opened");
}

#[tokio::test]
async fn a_run_s_language_is_ko_or_en() {
  let (ground, base, _client) = served().await;
  let (status, said) = raw(
    &base,
    reqwest::Method::POST,
    "/research-runs",
    json!({"key": "search", "query": "Q", "language": "fr"}),
  )
  .await;
  assert_eq!((status, said["code"].as_str()), (StatusCode::BAD_REQUEST, Some("bad-request")));
  assert!(said["error"].as_str().unwrap().contains("ko or en"), "{said}");
  assert!(ground.app.store.research_run(1).is_err(), "no run was opened");
}

#[test]
fn a_run_s_language_gives_a_room_s_document_its_narration_and_language() {
  let result = "TITLE: Thing\nLISTEN:\nIt is fast.\n\nVERDICT:\nIt is fast.\n";
  let drawn = draw(result, words::search_document("en"));
  let query = "Which is fastest?";
  let pending = research_server::document::room_pending("ko");
  assert_eq!(pending, ["narration-ko"]);
  let labels = research_server::document::room_labels(&drawn, 7, "search", query, "ko", &pending);
  assert_eq!(labels["languages"], "ko");
  assert_eq!(labels["pending"], "narration-ko");
  assert_eq!(labels["query"], query);
}

#[test]
fn a_mapped_request_names_each_node_and_link_in_the_language_of_the_question() {
  let map = &words::seed_preset("default").map;
  let kept = research_server::config::ResearchDefaults::default().keys["search"];
  let (claims, figures) = (&map.nodes[0], &map.nodes[1]);
  let korean = format!("{} Thing-7B?", claims.ko);
  for (query, from, to) in [
    ("Which is fastest?", &figures.en, &claims.en),
    (korean.as_str(), &figures.ko, &claims.ko),
  ] {
    let ask = ResearchRunAsk {
      query: query.into(),
      ..basic_ask()
    };
    let asked = research_server::runner::request(&ask, "The question.", kept, Some(map));
    assert!(asked.contains(&format!("- maker-claims :: {to} :: {}", claims.holds)), "{asked}");
    assert!(asked.contains(&format!("- {from} -> {to} :: {}", map.links[0].label)), "{asked}");

    let plain = research_server::runner::request(&ask, "The question.", kept, None);
    assert!(asked.starts_with(plain.split("Asked at").next().unwrap()), "{plain}");
    assert!(!plain.contains(&claims.holds) && !plain.contains('{'), "{plain}");
  }
}

// The node passes and the missing nodes of a mapped run (`docs/runner.md`, 「The node passes」 and 「The fill」).

fn keys(of: &[&str]) -> Vec<String> {
  of.iter().map(|key| (*key).to_owned()).collect()
}

/// A result holding a shown section per node, then one per name no preset node marks.
fn mapped_result(nodes: &[&str], others: &[&str]) -> String {
  let marked = nodes.iter().map(|key| (format!("SECTION: About {key}\nNODE: {key}\n"), *key));
  let free = others.iter().map(|name| (format!("SECTION: {name}\n"), *name));
  let sections: String = marked
    .chain(free)
    .map(|(head, part)| {
      let part = part.replace(' ', "-");
      format!(
        "{head}IMAGE: https://example.org/{part}.jpg :: {part}\nSOURCE [1]: https://example.org/1 :: the \
         answer\nIt says so [1].\n\n"
      )
    })
    .collect();
  format!(
    "ANSWERED: yes :: the run\nTITLE: Thing-7B\nTOPIC: What it is\n\nVERDICT:\nIt serves.\n\n{sections}\
     UNCONFIRMED:\n1. Nothing.\nSOURCE [1]: https://example.org/1 :: the answer\n"
  )
}

const USUAL: [&str; 6] =
  ["maker-claims", "maker-figures", "verification", "community", "capabilities", "purpose"];

/// The same result with a shown section standing for each node of the `default` map, so a test of the review or
/// the fill is held to what it is about and not to the nodes the map still lacks.
fn with_map(result: String) -> String {
  let sections: Vec<String> = USUAL
    .iter()
    .map(|key| {
      format!(
        "SECTION: About {key}\nNODE: {key}\nIMAGE: https://example.org/{key}.jpg :: {key}\nSOURCE [1]: \
         https://example.org/1 :: the answer\nIt says so [1].\n\n"
      )
    })
    .collect();
  mindmap::with_sections(&result, &sections.join("\n"))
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

#[test]
fn the_passes_take_what_was_left_then_the_run_s_nodes_then_the_added_ones_each_once_up_to_the_most() {
  let required = keys(&["a", "b", "c"]);
  let added = keys(&["b", "x", "y", "x"]);
  let order =
    |left: &[&str], dug: &[&str], most| node_order(&keys(left), &required, &added, &keys(dug), most);
  assert_eq!(order(&[], &[], 14), keys(&["a", "b", "c", "x", "y"]));
  assert_eq!(order(&[], &["a", "x"], 14), keys(&["b", "c", "y"]));
  assert_eq!(order(&[], &["a", "x"], 3), keys(&["b"]));
  assert_eq!(order(&["z", "x"], &["a", "x"], 4), keys(&["z", "b"]));
  assert!(order(&["z"], &[], 0).is_empty());
}

#[tokio::test]
async fn a_deep_run_digs_into_each_node_and_is_asked_to_fill_the_ones_left_out() {
  let (ground, _base, client) = served().await;
  let first = mapped_result(&["maker-claims"], &[]);
  let whole = mapped_result(&USUAL, &["Price"]);
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, first.clone());
    world.node = std::iter::repeat_n(whole.clone(), 7).collect();
    world.fill = std::collections::VecDeque::from(vec![whole.clone()]);
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      ..basic_ask()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);

  let row = ground.app.store.research_run(asked.run_id).unwrap();
  let kept: Vec<&str> = row.answered.iter().map(String::as_str).take(8).collect();
  assert_eq!(
    kept,
    [
      "node:maker-claims",
      "added:Price",
      "node:maker-figures",
      "node:verification",
      "node:community",
      "node:capabilities",
      "node:purpose",
      "node:Price",
    ],
    "the run's nodes, then the added one, up to seven, before the rounds"
  );

  let asked_of = |n: usize| {
    ground.turns_named(&format!("research-1-node-{n}"))[0]["prompt"]
      .as_str()
      .unwrap()
      .to_owned()
  };
  let claims = &words::seed_preset("default").map.nodes[0];
  assert!(asked_of(1).contains(&format!("maker-claims ({:?}). It holds: {}", claims.en, claims.holds)));
  assert!(
    asked_of(7).contains("\"Price\". It holds: what its section says so far."),
    "{}",
    asked_of(7)
  );
  assert!(asked_of(2).contains("SECTION: Price"), "each pass is handed what the one before wrote");
  assert!(ground.turns_named("research-1-node-8").is_empty());

  let digging: Vec<Value> = sessions(&ground)
    .into_iter()
    .filter(|s| s["labels"]["research"]["pages"] == json!(words::runner().nodes.pages))
    .collect();
  assert_eq!(digging.len(), 1, "the passes share one session: {digging:?}");

  let fill = ground.turns_named("research-1-fill-1")[0]["prompt"].as_str().unwrap().to_owned();
  assert!(
    fill.contains("no section stands for the node maker-figures (\"Maker's figures\")"),
    "{fill}"
  );
  assert!(fill.contains(&words::runner().fill.node), "{fill}");
  assert!(!fill.contains(&words::runner().fill.product), "{fill}");
  assert!(!fill.contains("for the node maker-claims"), "{fill}");
  assert!(ground.turns_named("research-1-rewrite-1").is_empty(), "the fill left no node missing");
}

#[tokio::test]
async fn a_node_still_missing_is_sent_back_and_holds_nothing_back_once_the_sends_are_spent() {
  let (ground, _base, client) = served().await;
  let short = mapped_result(&USUAL[..5], &[]);
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, short.clone());
    world.rewrite = Some(short.clone());
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      preset: Some("default".into()),
      ..basic_ask()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;

  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!(
    ground.turns_named("research-1-node-1").len(),
    1,
    "the map's nodes are dug into all the same"
  );
  let sends = words::runner().review.sends;
  let rewrite = ground.turns_named("research-1-rewrite-1")[0]["prompt"].as_str().unwrap().to_owned();
  assert!(
    rewrite.contains("The node purpose (\"What it is for\") of the map stands in no section."),
    "{rewrite}"
  );
  assert_eq!(ground.turns_named(&format!("research-1-rewrite-{sends}")).len(), 1);
  assert!(ground.turns_named("research-1-settle").is_empty());
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log.iter().any(|line| line.kind == "review"
      && line.text.contains("holds the document back no further: purpose (\"What it is for\").")),
    "{log:?}"
  );

  let words = words::search_document("en");
  let map = &words::seed_preset("default").map;
  let purpose = &map.nodes[6];
  let body = ground.run_documents()[0]["body"].as_str().unwrap().to_owned();
  let marked = format!("{} ({})", purpose.en, words.not_established);
  let held = format!("- {}: {}", purpose.en, purpose.holds);
  assert!(!body.contains(&format!("## {marked}")), "{body}");
  assert!(!body.contains(&format!("## {}", purpose.en)), "{body}");
  assert!(!body.contains("sent back"), "{body}");
  assert!(body.contains(&held), "{held}: {body}");
  assert!(
    body.find(&held).unwrap() > body.find(&format!("## {}", words.unconfirmed)).unwrap(),
    "{body}"
  );
  let written = ground.app.store.research_run(1).unwrap().written.unwrap();
  let read = mindmap::read(&written);
  let node = read.nodes.iter().find(|node| node.key == "purpose").unwrap();
  assert_eq!((node.name.as_str(), node.marked), (marked.as_str(), true));
  assert!(mindmap::lacking(&written, map).iter().all(|node| node.key == "measurement"));
}

#[tokio::test]
async fn a_korean_document_keeps_a_node_nothing_was_established_on_in_its_language() {
  let (ground, _base, client) = served().await;
  let short = mapped_result(&USUAL[..5], &[]);
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, short.clone());
    world.rewrite = Some(short);
  }
  let map = &words::seed_preset("default").map;
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: format!("{} Thing-7B?", map.nodes[0].ko),
      preset: Some("default".into()),
      ..basic_ask()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;

  let words = words::search_document("ko");
  let body = ground.run_documents()[0]["body"].as_str().unwrap().to_owned();
  let held = format!("- {}: {}", map.nodes[6].ko, support::translated(&map.nodes[6].holds).trim());
  assert!(body.contains(&held), "{held}: {body}");
  assert!(!body.contains(&format!("## {}", map.nodes[6].ko)), "{body}");
  assert!(body.contains(&format!("## {}", words.unconfirmed)), "{body}");
}

#[tokio::test]
async fn study_material_is_neither_dug_into_nor_held_to_nodes() {
  let (ground, _base, client) = served().await;
  let lesson = "ANSWERED: yes :: the run\nTITLE: Lesson\nTOPIC: A lesson\nKIND: learning\n\nVERDICT:\nRead on.\n\
                \n# Part\nIMAGE: https://example.org/part.jpg :: the part\nIt says so [1].\n\n# Unconfirmed\nNothing.\n\
                SOURCE [1]: https://example.org/1 :: the answer\n";
  ground.world.lock().unwrap().raw.insert(1, lesson.to_owned());
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      ..basic_ask()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;

  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  for turn in ["research-1-node-1", "research-1-fill-1", "research-1-rewrite-1"] {
    assert!(ground.turns_named(turn).is_empty(), "{turn}");
  }
}

#[tokio::test]
async fn a_continuing_run_digs_the_nodes_the_runs_before_it_left_and_the_added_ones_first() {
  let (ground, _base, _client) = served().await;
  let store = &ground.app.store;
  let mut map = words::seed_preset("default").map.clone();
  map.nodes.retain(|node| !node.optional);
  let written = mapped_result(&USUAL, &["Price"]);
  let earlier = |answered: &[&str], written: &str| {
    let run = store
      .open_research_run(&NewResearchRun {
        key: "search",
        line: "search",
        query: "What is it?",
        language: None,
        asker: None,
        asked_by: None,
        options: None,
        room_id: None,
        provider: "",
        model: "",
        branches_allowed: 0,
        tells: false,
        owner: None,
        preset: Some("default"),
        nodes: Some(&map),
      })
      .unwrap();
    store.keep_research_written(run, written).unwrap();
    for name in answered {
      store.keep_round_answered(run, name).unwrap();
    }
    store.close_research_run(run, "failed", None, None).unwrap();
    run
  };
  let dug_out: Vec<String> = USUAL.iter().chain(&["Other"]).map(|key| format!("node:{key}")).collect();
  let mut spent: Vec<&str> = dug_out.iter().map(String::as_str).collect();
  spent.push("added:Price");
  let cases: [(&[&str], &[&str]); 5] = [
    (
      &["node:maker-claims", "node:maker-figures"],
      &["verification", "community", "capabilities", "purpose"],
    ),
    (
      &["node:maker-claims", "added:Price", "added:Gone", "node:maker-figures"],
      &["Price", "verification", "community", "capabilities", "purpose"],
    ),
    (&["node:maker-claims", "what"], &[]),
    (&["node:maker-claims", "added:Price", "what"], &["Price"]),
    (&spent, &["Price"]),
  ];
  for (answered, passes) in cases {
    let from = earlier(answered, &written);
    ground.world.lock().unwrap().raw.insert(from + 1, written.clone());
    let run = continue_from(&ground, from).await;

    let prompts: Vec<String> = (1..=7)
      .flat_map(|n| ground.turns_named(&format!("research-{run}-node-{n}")))
      .map(|turn| turn["prompt"].as_str().unwrap().to_owned())
      .collect();
    assert_eq!(prompts.len(), passes.len(), "{answered:?}");
    for (prompt, node) in prompts.iter().zip(passes) {
      let named = match map.nodes.iter().find(|held| held.key == *node) {
        Some(held) => format!("{node} ({:?})", held.en),
        None => format!("{node:?}"),
      };
      let asked = format!("Dig into one node of the map now: {named}.");
      assert!(prompt.contains(&asked), "{answered:?}: {prompt}");
    }
  }

  let mark = format!(" ({})", words::search_document("en").not_established);
  let stubbed = mapped_result(&USUAL[..5], &[]).replace(
    "UNCONFIRMED:",
    &format!("SECTION: What it is for{mark}\nNODE: purpose\nNothing.\n\nUNCONFIRMED:"),
  );
  let from = earlier(&["what", "sources", "facts", "coverage", "establish", "final"], &stubbed);
  ground.world.lock().unwrap().raw.insert(from + 1, written.clone());
  let run = continue_from(&ground, from).await;
  let fill = ground.turns_named(&format!("research-{run}-fill-1"));
  let asked = fill[0]["prompt"].as_str().unwrap();
  assert!(asked.contains("no section stands for the node purpose"), "{asked}");
  assert!(!asked.contains(&mark), "{asked}");
}

/// A deep dive's run of the question continuing from run `from`, once it has closed.
async fn continue_from(ground: &support::Ground, from: i64) -> i64 {
  let ask = ResearchRunAsk {
    key: "search".into(),
    query: "What is it?".into(),
    ..ResearchRunAsk::default()
  };
  let page = PageAsk {
    category: "manual".into(),
    continues: Some(from),
    ..PageAsk::default()
  };
  let asked = launch(ground.app.clone(), ask, Filing::Page(page), None, None).await.ok().unwrap();
  closed(ground, asked.run_id).await;
  asked.run_id
}

fn basic_ask() -> ResearchRunAsk {
  ResearchRunAsk {
    key: "search".into(),
    query: "Which engine serves Thing-7B fastest?".into(),
    ..ResearchRunAsk::default()
  }
}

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
  assert!(ground.run_slots().is_empty(), "away agency starts no run's slot");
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
  assert!(ground.run_slots().is_empty(), "the run asked no slot on the way");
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

  closed(&ground, 1).await;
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
  assert!(ground.run_slots().is_empty(), "no slot is asked again, or at all");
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

#[tokio::test]
async fn a_product_result_left_unfilled_is_asked_to_fill_it_and_a_fill_no_better_stands_down() {
  let (ground, _base, client) = served().await;
  let result = format!(
    "{}\nSECTION: Compared\n| Product | Price |\n|---|---|\n| Speaker A | unchecked |\n\n{TABLE_PICTURE}\n===ITEM===\nNAME: Speaker A\n",
    mapped_result(&USUAL, &[])
  );
  ground.world.lock().unwrap().raw.insert(1, result);
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which speaker answers fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed_saying(&ground, 1, "fill", "filled nothing").await;
  assert!(run.turns.iter().any(|turn| turn == "research-1-fill-1"), "{:?}", run.turns);
  assert!(
    !run.turns.iter().any(|turn| turn == "research-1-fill-2"),
    "a fill that fills nothing of what it was asked is not asked again"
  );
  let log = ground.app.store.research_log(1).unwrap();
  let asked = log.iter().find(|line| line.kind == "fill").unwrap();
  assert!(asked.text.contains("Price of \"Speaker A\" is unchecked"), "{}", asked.text);
  assert!(
    asked.text.contains("names no page") && asked.text.contains("\"Speaker A\" has no picture"),
    "{}",
    asked.text
  );
  assert_eq!(run.outcome.as_deref(), Some("answered"), "the result before the fill is filed");
  let fill = log.iter().rev().find(|line| line.text.starts_with("What stays unfilled")).unwrap();
  assert_eq!(
    fill.text,
    "What stays unfilled: the row \"Speaker A\" names no page it is sold on; Price of \"Speaker A\" is \
     unchecked; \"Speaker A\" has no picture.",
    "the stand-down names what the result that was filed itself leaves"
  );
  let seen = log
    .iter()
    .rev()
    .find(|line| line.text.starts_with("The result gives a picture"))
    .unwrap();
  assert_eq!(
    seen.text,
    "The result gives a picture to 0 of its 1 product, leaving 1 without one. 1 carries neither a picture \
     nor a reason: \"Speaker A\".",
    "the fill's last word counts the products the filed result leaves without one"
  );
}

#[tokio::test]
async fn a_fill_that_fills_something_of_what_it_was_asked_becomes_the_result_and_is_asked_again() {
  let (ground, _base, client) = served().await;
  let result = format!(
    "{}\nSECTION: Compared\n| Product | Price |\n|---|---|\n| Speaker A | unchecked |\n\n{TABLE_PICTURE}\n===ITEM===\nNAME: Speaker A\n",
    mapped_result(&USUAL, &[])
  );
  ground.world.lock().unwrap().raw.insert(1, result);
  // The fill links the row it was asked about but settles no price, and brings in a second candidate whose
  // own price it marks unchecked: as many gaps in all, and a better result.
  ground.world.lock().unwrap().fill.push_back(format!(
    "{}\nSECTION: Compared\n| Product | Price |\n|---|---|\n| [Speaker \
     A](https://shop.example/filled) | unchecked |\n| [Amp \
     B](https://shop.example/b) | unchecked |\n\n{TABLE_PICTURE}\n===ITEM===\nNAME: Speaker A\n",
    mapped_result(&USUAL, &[])
  ));
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which speaker answers fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed_saying(&ground, 1, "fill", "filled 1 of the 3").await;
  assert!(
    run.turns.iter().any(|turn| turn == "research-1-fill-2"),
    "asked again of what its own answer leaves: {:?}",
    run.turns
  );
  let said = ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .iter()
    .filter(|line| line.kind == "fill")
    .map(|line| line.text.as_str())
    .collect::<Vec<_>>()
    .join("\n");
  assert!(
    said.contains("Its answer carries none of the"),
    "the second round's answer left out the product it was asked about: {said}"
  );
  let filed = ground.run_documents();
  let body = filed[0]["body"].as_str().unwrap();
  assert!(
    body.contains("shop.example/filled"),
    "the fill's answer is the result that was filed: {body}"
  );
  assert!(
    said.contains("\"Speaker A\" has no picture"),
    "what the fill could not settle is still named: {said}"
  );
  assert!(
    said.contains("Its answer filled 0 of the 1 product picture it was asked for, leaving 1 without one"),
    "the round says what it came to for the pictures it was asked for: {said}"
  );
  let pages = research_server::words::runner().fill.pages;
  let fill = sessions(&ground)
    .into_iter()
    .find(|session| session["labels"]["research"]["pages"] == serde_json::json!(pages))
    .expect("the fill goes out in a session with the fill's page budget");
  assert!(
    fill["toolsAllowed"]
      .as_array()
      .is_some_and(|tools| tools.iter().any(|tool| tool == "web.rulebooks")),
    "the fill reads the rulebooks it is held to: {fill}"
  );
}

#[tokio::test]
async fn a_product_that_only_says_why_it_has_no_picture_is_asked_for_it_and_the_log_counts_the_pictures() {
  let (ground, _base, client) = served().await;
  let table = "SECTION: Compared\n| Product | Price |\n|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD \
               |\n\n===ITEM===\nNAME: Speaker A\n";
  let result = format!(
    "{}\n{table}PICTURES: none :: one review was opened and shows only the box\n",
    mapped_result(&USUAL, &[])
  );
  ground.world.lock().unwrap().raw.insert(1, result);
  ground.world.lock().unwrap().fill.push_back(format!(
    "{}\n{table}IMAGE: https://shop.example/a.jpg :: the front :: Speaker A :: front :: shop\nSOURCE [9]: \
     https://shop.example/a :: the listing\n",
    mapped_result(&USUAL, &[])
  ));
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which speaker answers fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  closed_saying(&ground, 1, "fill", "The result gives a picture").await;
  let said = ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .iter()
    .filter(|line| line.kind == "fill")
    .map(|line| line.text.clone())
    .collect::<Vec<_>>();
  assert!(
    said[0].contains("\"Speaker A\" has no picture, only a reason it has none"),
    "a reason alone is asked to be filled: {said:?}"
  );
  assert!(
    said.iter().any(|line| line
      .contains("Its answer filled 1 of the 1 product picture it was asked for, leaving 0 without one.")),
    "the round counts the pictures filled and left: {said:?}"
  );
  assert_eq!(
    said.last().map(String::as_str),
    Some("The result gives a picture to 1 of its 1 product, leaving 0 without one."),
    "{said:?}"
  );
  let fill = &ground.turns_named("research-1-fill-1")[0];
  assert!(
    fill["prompt"].as_str().unwrap().contains("a reason alone fills nothing"),
    "the fill is told a reason does not stand for a picture"
  );
}

#[tokio::test]
async fn a_fill_asked_only_to_show_sections_is_given_no_product_orders() {
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(support::account()));
  ground.world.lock().unwrap().raw.insert(1, unshown_result(1));
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "When did it begin?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;

  let fill = &ground.turns_named("research-1-fill-1")[0];
  let prompt = fill["prompt"].as_str().unwrap();
  assert!(prompt.contains("Give every section it names one to three pictures"), "{prompt}");
  assert!(!prompt.contains("For a product, open the product's own listing"), "{prompt}");
}

// The review every research's document passes before it is filed (`docs/runner.md`, 「The review」).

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

fn review_sessions(ground: &support::Ground) -> Vec<Value> {
  sessions(ground)
    .into_iter()
    .filter(|s| {
      s["systemPrompt"]
        .as_str()
        .unwrap_or_default()
        .contains("SKILL bmo-research-kinds (sections: The shape of the body)")
    })
    .collect()
}

#[test]
fn the_review_is_told_a_candidate_shown_in_no_picture_is_a_fault_and_a_stated_absence_is_not() {
  let ask = &words::runner().review;

  assert!(
    ask.question.contains("shows it in no picture") && ask.question.contains("says nowhere that none"),
    "the reviewer names a candidate the document never shows: {}",
    ask.question
  );
  assert!(
    ask.question.contains("found none to show is not that fault"),
    "and is told a stated absence closes it: {}",
    ask.question
  );
  assert!(
    ask.rewrite.contains("in its own pictures or write inside it a PICTURES: none line"),
    "and the rewrite is given the way to settle it: {}",
    ask.rewrite
  );
}

#[test]
fn the_review_is_told_a_section_with_no_picture_and_no_reason_is_a_fault() {
  let ask = &words::runner().review;

  assert!(
    ask.question.contains(
      "A section of the body (a SECTION block, or in study material a part under its own heading)"
    ),
    "{}",
    ask.question
  );
  assert!(ask.rewrite.contains("give a section named its own pictures"), "{}", ask.rewrite);
  assert!(
    words::runner()
      .fill
      .section
      .contains("Give every section it names one to three pictures")
  );
}

/// A room's result with one section that shows nothing and says nowhere where it looked.
fn unshown_result(run: i64) -> String {
  with_map(format!(
    "ANSWERED: yes :: the run\nTITLE: Research {run}\nTOPIC: What run {run} found\n\nVERDICT:\nRun {run} \
     answered.\n\nSECTION: History\nIt began in 2019 [1].\nSOURCE [1]: https://example.org/{run} :: the \
     answer\n\nUNCONFIRMED:\n1. Nothing.\n"
  ))
}

#[tokio::test]
async fn a_section_with_no_picture_and_no_reason_is_sent_back_though_the_reviewer_passed_it() {
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(support::account()));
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
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(support::account()));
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
fn the_review_s_seat_is_the_checking_road_with_the_asker_kept_and_none_without_one() {
  let ground_held = |provider: &str| research_server::runner::Held {
    branch_role: "voyager".into(),
    strategy: "direct-only".into(),
    host_interval_ms: None,
    engine_interval_ms: None,
    verify_provider: Some(provider.into()),
    verify_model: Some("tester-model".into()),
    keys: Default::default(),
  };
  let seat = review_seat(&ground_held("tester-provider"), Some("sup-a".into())).unwrap();
  assert_eq!(
    seat.start("voyager"),
    json!({"scope": "role", "role": "voyager", "provider": "tester-provider", "model": "tester-model",
      "askedBy": "sup-a"})
  );
  assert_eq!(review_seat(&ground_held(""), None), None);
}

#[tokio::test]
async fn a_review_whose_checking_road_is_refused_goes_out_on_the_run_s_seat() {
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
    log.iter().any(|l| l.kind == "review" && l.text.contains("refused the checking road")),
    "{log:?}"
  );
}

#[tokio::test]
async fn a_document_the_review_sends_back_is_rewritten_and_passed_on_the_next_review() {
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(support::account()));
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
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(support::account()));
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
  let ground = support::ground(|_| {}).await;
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let client = ResearchClient::new(&base).with_token("test-token").for_owner(Some(support::account()));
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
async fn the_review_goes_out_on_the_checking_road_reads_alone_and_is_told_no_web_listing() {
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
  assert!(ground.run_slots().is_empty(), "a review asks nothing of its own");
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
  assert!(record.get("branchesAt").is_none() && record.get("branchesToken").is_none(), "{record}");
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

#[tokio::test]
async fn the_retired_browse_key_is_refused_and_answers_what_the_keys_are() {
  let (ground, base, _client) = served().await;
  let (status, said) = raw(
    &base,
    reqwest::Method::POST,
    "/research-runs",
    json!({"key": "browse", "query": "Open the page."}),
  )
  .await;
  assert_eq!(
    (status, said["code"].as_str()),
    (StatusCode::BAD_REQUEST, Some("bad-request")),
    "{said}"
  );
  assert!(said["error"].as_str().unwrap().contains("search"), "{}", said["error"]);
  assert!(!said["error"].as_str().unwrap().contains("browse:"), "{}", said["error"]);
  assert!(ground.asked_path("agency", "POST", "/slot-requests").is_empty(), "nothing is asked");
}

#[test]
fn the_task_and_the_fill_mark_an_unfound_node_as_the_document_reads_it() {
  let task = std::fs::read_to_string(
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("prompts/search/task.md"),
  )
  .unwrap();
  let en = words::search_document("en").not_established.clone();
  let ko = words::search_document("ko").not_established.clone();
  assert!(task.contains(&format!("\"({en})\"")), "task.md names the English mark");
  assert!(task.contains(&format!("\"({ko})\"")), "task.md names the Korean mark");
  let fill = words::runner().fill.node.clone();
  assert!(fill.contains(&format!("`({en})`")) && fill.contains(&format!("`({ko})`")), "{fill}");
  let why = words::runner().review.node_missing_why.clone();
  assert!(why.contains(&format!("`({en})`")), "{why}");
}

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
async fn a_room_s_run_handed_back_cut_tells_its_room_the_fixed_line_and_an_answer_carries_none() {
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

  let (ground, _base, client) = served().await;
  ground
    .world
    .lock()
    .unwrap()
    .raw
    .insert(1, narrated_result(1, "Thing-7B serves fastest on the second engine."));
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, 1).await;
  let told = ground.asked_path("receiver", "POST", "/instructions");
  assert!(told.iter().all(|asked| asked.body.get("line").is_none()), "an answer says no failure");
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
  tokio::time::sleep(Duration::from_millis(200)).await;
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
