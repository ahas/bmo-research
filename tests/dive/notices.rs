//! The notices: an advisory's parts to the workers of its repositories, the slot and session a notice runs on,
//! and an advisory older than the floor.

use super::*;

#[tokio::test]
async fn an_advisory_tells_each_touched_repository_s_worker_its_part_and_the_recipients_the_whole() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  store
    .add_recipient("security", RecipientKind::Agent, None, Some("watcher"), "added")
    .unwrap();
  for (component, repository, worker) in [
    ("libexample", "services/alpha", Some("worker-a")),
    ("libexample", "services/beta", None),
  ] {
    store
      .add_stack_row(
        &NewStackRow {
          component: component.into(),
          version: Some("1.4.1".into()),
          place: None,
          repository: Some(repository.into()),
          worker: worker.map(String::from),
        },
        support::account(),
      )
      .unwrap();
  }
  let item = store
    .ask("security", "example.org/sa-1", "SA-1", "https://example.org/sa-1", Shape::Advisory)
    .unwrap();
  let w = &words::document().advisory[0];
  let flaw = &words::document().sections.advisory[0];
  let document = format!(
    "# SA-1\n\n## {flaw}\n\nIt overflows.\n\n| {} | {} | {} | {} | {} |\n|---|---|---|---|---|\n| libexample | 1.4.1 | services/alpha | node-a | {} |\n| libexample | 1.4.1 | services/beta | | {} |\n\n## {}\n\n1. upgrade\n",
    w.component, w.version, w.repository, w.host, w.touched, w.yes, w.yes, w.plan_heading
  );
  file(&ground, 1, 77, document);

  settle(&ground).await;

  let query = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(
    query.contains("libexample 1.4.1 (services/alpha)"),
    "the stack is in the question: {query}"
  );
  assert!(
    query.contains("The oldest recorded component is libexample 1.4.1"),
    "the age floor is in the question: {query}"
  );
  let filed = store.item(item.id).unwrap();
  assert_eq!(filed.state, ItemState::Fit);
  assert_eq!(filed.touches.as_deref(), Some("services/alpha, node-a, services/beta"));

  let room = orders(&ground);
  assert_eq!(room.len(), 1);
  let room_notice = room[0]["said"]["order"].as_str().unwrap();
  assert!(room_notice.contains("services/beta"));
  for data in [
    "services/alpha",
    "node-a",
    "services/beta",
    "SA-1",
    words::document().advisory[0].plan_heading.as_str(),
  ] {
    assert!(room_notice.contains(data), "{data} missing from the whole notice: {room_notice}");
  }
  assert_eq!(
    research_server::reading::first_sentence(&words::report().touches),
    words::report().touches.trim(),
    "the touches line is the advisory's data alone"
  );
  assert_eq!(
    room_notice.lines().count(),
    4,
    "the room's notice carries its data alone, with no instruction sentence: {room_notice}"
  );
  // An agent's notice goes out on a task of its own, its report row kept once agency answers the turn.
  for _ in 0..500 {
    if store
      .reports(item.id)
      .unwrap()
      .iter()
      .filter(|(who, _, _)| who.starts_with("agent:"))
      .count()
      == 2
    {
      break;
    }
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  assert!(
    ground.asked("agency").iter().all(|a| !a.path.contains("@worker")),
    "no turn goes to a worker's address"
  );
  let part = ground.turns_named(&format!("research-notice-{}-worker-a", item.id));
  assert_eq!(part.len(), 1);
  let prompt = part[0]["prompt"].as_str().unwrap();
  assert!(prompt.contains("services/alpha") && !prompt.contains("services/beta"), "{prompt}");
  for data in [
    "Security notice:",
    "SA-1",
    "libexample 1.4.1 node-a",
    "https://share.example/d77",
    words::document().advisory[0].plan_heading.as_str(),
  ] {
    assert!(prompt.contains(data), "{data} missing from the worker's part: {prompt}");
  }
  for instruction in ["not an order", "your own rules", "what you do with it"] {
    assert!(!prompt.contains(instruction), "the worker's turn carries its data alone: {prompt}");
  }
  assert_eq!(
    prompt.lines().count(),
    4,
    "the worker's part is its data alone, with no instruction sentence: {prompt}"
  );
  let whole = ground.turns_named(&format!("research-notice-{}-watcher", item.id));
  assert_eq!(whole.len(), 1);
  assert_eq!(whole[0]["prompt"], room[0]["said"]["order"]);
  let reports = store.reports(item.id).unwrap();
  assert!(reports.contains(&("agent:worker-a".into(), "part".into(), "sent".into())));

  // Each notice is a run of the worker role at its repository's checkout, on a slot asked for it alone.
  let slots: Vec<Value> = ground
    .asked_path("agency", "POST", "/slot-requests")
    .into_iter()
    .map(|a| a.body)
    .filter(|b| b["role"] == "worker")
    .collect();
  assert_eq!(slots.len(), 2, "one slot for each agent told: {slots:?}");
  let slot = slots.iter().find(|b| b["placeKey"] == "worker-a").unwrap();
  assert_eq!(
    (slot["path"].as_str(), slot["source"].as_str(), slot["owner"].as_str()),
    (
      Some(support::checkout_of("worker-a").as_str()),
      Some("notice"),
      Some(format!("research:notice:{}", item.id).as_str())
    )
  );
  let key = slot["requestKey"].as_str().unwrap();
  assert!(key.starts_with(&format!("research:notice:{}:worker-a:", item.id)), "{key}");
  assert_ne!(slots[0]["requestKey"], slots[1]["requestKey"], "no two notices share a key");
  let started: Vec<Value> = ground
    .asked_path("agency", "POST", "/sessions")
    .into_iter()
    .filter(|a| a.path == "/sessions" && a.body["slot"].is_string() && a.body.get("line").is_none())
    .map(|a| a.body)
    .collect();
  assert_eq!(started.len(), 2);
  for session in &started {
    assert_eq!(
      session.as_object().unwrap().len(),
      2,
      "a notice's session names its scope and slot: {session}"
    );
  }
  let worker_sessions = ground.asked_path("agency", "DELETE", "/sessions/worker@run:");
  assert_eq!(worker_sessions.len(), 2, "each notice's session is ended");
  assert!(store.notice_holds().unwrap().is_empty(), "nothing of a notice is held once it is told");
}

#[tokio::test]
async fn a_notice_to_an_agent_with_no_repository_asks_no_slot_and_is_kept_refused() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().repositories_missing.insert("nowhere".into());
  let said = research_server::dive::tell_by_run(
    (&ground.app.peers, &ground.app.store),
    "nowhere",
    "Read this.",
    41,
    "report",
  )
  .await;
  let why = said.unwrap_err();
  assert!(why.contains("no repository nowhere"), "{why}");
  assert!(ground.asked_path("agency", "POST", "/slot-requests").is_empty());
  assert!(ground.app.store.notice_holds().unwrap().is_empty());
}

#[tokio::test]
async fn a_notice_waits_for_its_slot_then_runs_and_gives_everything_back() {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().slot_waits = 2;
  research_server::dive::tell_by_run(
    (&ground.app.peers, &ground.app.store),
    "worker-a",
    "Patch it.",
    42,
    "part",
  )
  .await
  .unwrap();
  let moves: Vec<Value> = ground
    .asked_path("agency", "PATCH", "/slot-requests/slot-1")
    .into_iter()
    .map(|a| a.body)
    .collect();
  let admissions = moves.iter().filter(|b| **b == serde_json::json!({})).count();
  assert!(admissions >= 2, "asked for its place until let in: {moves:?}");
  assert!(
    moves.iter().all(|b| b["state"] != "bound"),
    "agency binds the slot at the session's start"
  );
  assert_eq!(moves.last().unwrap()["state"], "finished");
  let turn = &ground.turns_named("research-notice-42-worker-a")[0];
  assert_eq!(turn["prompt"], "Patch it.");
  for part in ["provider", "model", "mapping", "workKey", "cwd"] {
    assert!(turn.get(part).is_none(), "a notice's turn names no {part}");
  }
  let order: Vec<String> = ground
    .asked("agency")
    .into_iter()
    .filter(|a| a.path.starts_with("/sessions/worker@run:") || a.path == "/slot-requests/slot-1")
    .filter(|a| a.method == "DELETE" || a.body["state"] == "finished")
    .map(|a| a.method)
    .collect();
  assert_eq!(order, ["DELETE", "PATCH"], "the session is ended before the slot is given back");
  assert!(ground.app.store.notice_holds().unwrap().is_empty());
}

#[tokio::test]
async fn a_restart_ends_a_notice_s_session_then_gives_back_its_slot() {
  let ground = support::ground(|_| {}).await;
  let store = &ground.app.store;
  store.hold(43, research_server::dive::NOTICE_SLOT, "slot-notice").unwrap();
  store.hold(43, research_server::dive::NOTICE_SESSION, "worker@run:7").unwrap();

  assert_eq!(
    research_server::runner::sweep(&ground.app).await,
    Default::default(),
    "a notice is no run"
  );
  for _ in 0..200 {
    if store.notice_holds().unwrap().is_empty() {
      break;
    }
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  assert!(store.notice_holds().unwrap().is_empty());
  let order: Vec<String> = ground
    .asked("agency")
    .into_iter()
    .filter(|a| a.path == "/sessions/worker@run:7" || a.path == "/slot-requests/slot-notice")
    .map(|a| a.method)
    .collect();
  assert_eq!(order, ["DELETE"], "the slot is given back by its owner, not by its token");
  let order: Vec<String> = ground
    .asked("agency")
    .into_iter()
    .filter(|a| {
      a.path == "/sessions/worker@run:7" || a.path.starts_with("/slot-requests?owner=research%3Anotice")
    })
    .map(|a| format!("{} {}", a.method, a.path))
    .collect();
  assert_eq!(
    order,
    ["DELETE /sessions/worker@run:7", "DELETE /slot-requests?owner=research%3Anotice%3A43"],
    "the session is ended before everything the notice's owner holds is given back"
  );
}

#[tokio::test]
async fn an_advisory_whose_inventory_records_no_version_is_told_no_floor_stands() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  store
    .add_stack_row(
      &NewStackRow {
        component: "libexample".into(),
        version: None,
        place: None,
        repository: Some("services/alpha".into()),
        worker: None,
      },
      support::account(),
    )
    .unwrap();
  store
    .ask("security", "example.org/sa-2", "SA-2", "https://example.org/sa-2", Shape::Advisory)
    .unwrap();
  settle(&ground).await;

  let query = ground.turns_named("research-1")[0]["prompt"].as_str().unwrap().to_string();
  assert!(query.contains("- libexample unknown (services/alpha)"), "{query}");
  assert!(query.contains("No age floor stands"), "{query}");
}

#[tokio::test]
async fn an_advisory_older_than_the_floor_is_skipped_with_no_document_and_no_notice() {
  let ground = support::ground(|_| {}).await;
  support::first_recipients(&ground.app).await;
  let store = &ground.app.store;
  store
    .add_stack_row(
      &NewStackRow {
        component: "libexample".into(),
        version: Some("1.4.1".into()),
        place: Some("node-a".into()),
        repository: Some("services/alpha".into()),
        worker: None,
      },
      support::account(),
    )
    .unwrap();
  let item = store
    .ask("security", "example.org/sa-3", "SA-3", "https://example.org/sa-3", Shape::Advisory)
    .unwrap();
  ground.world.lock().unwrap().scope = Some("OUT OF SCOPE".into());
  settle(&ground).await;

  let skipped = store.item(item.id).unwrap();
  assert_eq!(skipped.state, ItemState::Skipped);
  let line = skipped.error.clone().unwrap_or_default();
  assert!(line.starts_with("older than the age floor, libexample 1.4.1"), "{line}");
  assert!(skipped.retry_at.is_none(), "a skipped advisory waits for no retry");
  assert!(skipped.document_id.is_none(), "no document stands for it");

  assert_eq!(ground.turns_named("research-1-scope").len(), 1, "the scope is judged before research");
  assert!(ground.turns_named("research-1").is_empty(), "the research is never asked");
  assert!(ground.run_documents().is_empty(), "no document is filed");
  assert!(orders(&ground).is_empty(), "no room is told");
  assert!(
    ground.asked("agency").iter().all(|a| !a.path.contains("research-notice-")),
    "no worker is told either"
  );
}
