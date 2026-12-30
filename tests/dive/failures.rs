//! A try that fails: an interrupted one asked again at once uncounted, a failed one counted and waited, and an
//! item stuck past its retries told once, handed to the repair worker and still asked until it is filed or
//! dismissed.

use super::*;

/// A road that cannot be read is no fault of the item's: agency not being reached for it hands the try back
/// uncounted, and a refusal agency answers counts it as any other failure — either way the next pull asks the
/// item again (`docs/api.md`, 「The deep dive」).
#[tokio::test]
async fn a_run_agency_refuses_at_its_road_goes_back_uncounted_or_counts_its_try() {
  for (refused, counted) in [(503, 0), (422, 1)] {
    let ground = support::ground(|s| s.retry_minutes = 60).await;
    support::first_recipients(&ground.app).await;
    let item = ground
      .app
      .store
      .ask("it", "example.org/a", "A", "https://example.org/a", Shape::Investigation)
      .unwrap();
    // The pull reads the role first; the run's launch meets the refusal.
    ground.world.lock().unwrap().role_answers.extend([200, refused]);
    file(&ground, 1, 9, format!("# An investigation\n\n## {}\n\nIt is.\n", answer_heading()));
    file(&ground, 2, 10, format!("# An investigation\n\n## {}\n\nIt is.\n", answer_heading()));

    settle(&ground).await;
    let waiting = ground.app.store.item(item.id).unwrap();
    assert_eq!((waiting.state, waiting.tries), (ItemState::Waiting, counted), "{refused}");
    assert_eq!(waiting.retry_at.is_some(), counted > 0, "{refused}");
    assert!(
      ground.app.store.research_run(1).is_ok(),
      "the run was refused with what agency said, not left standing"
    );

    let tries = ground.app.store.runs(Some(item.id), None, None, 10).unwrap().items;
    assert_eq!(tries.len(), 1, "{refused}");

    if counted == 0 {
      // What agency was not reached for is no failure of the item's: the next pull asks it again at once.
      for handle in tick(&ground.app).await {
        handle.await.unwrap();
      }
      let reported = ground.app.store.item(item.id).unwrap();
      assert_eq!((reported.state, reported.tries), (ItemState::Reported, 1), "{refused}");
      let again = ground.app.store.runs(Some(item.id), None, None, 10).unwrap().items;
      assert_eq!(again.len(), 2, "the try was taken again");
      continue;
    }

    // What agency refused counts the try, and the item waits its retry like any other failure.
    assert!(ground.app.store.item(item.id).unwrap().retry_at.is_some(), "{refused}");
    assert_eq!(ground.app.store.running_count().unwrap(), 0, "{refused}");
  }
}

#[tokio::test]
async fn a_run_whose_turn_agency_cannot_carry_is_cut_and_asked_again_at_once_uncounted() {
  let ground = support::ground(|s| s.retry_minutes = 60).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/c", "C", "https://example.org/c", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().turns_lost.insert(1);
  file(&ground, 2, 9, format!("# An investigation\n\n## {}\n\nIt is.\n", answer_heading()));

  settle(&ground).await;
  let cut = ground.app.store.research_run(1).unwrap();
  assert_eq!(cut.outcome.as_deref(), Some("cut"));
  assert!(cut.error.unwrap().contains("503"));
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!((waiting.state, waiting.tries, waiting.retry_at), (ItemState::Waiting, 0, None));
  assert!(waiting.error.unwrap().contains("not counted"));

  settle(&ground).await;
  let reported = ground.app.store.item(item.id).unwrap();
  assert_eq!((reported.state, reported.tries), (ItemState::Reported, 1));
  let tries = ground.app.store.runs(Some(item.id), None, None, 10).unwrap().items;
  let states: Vec<&str> = tries.iter().map(|r| r.state.as_str()).collect();
  assert_eq!(states, ["closed", "cut"]);
}

#[tokio::test]
async fn an_item_failing_past_its_retries_is_stuck_told_once_handed_to_the_repair_worker_and_still_asked() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/b", "B", "https://example.org/b", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().failing.extend(1..=5);
  for _ in 0..4 {
    settle(&ground).await;
  }
  let stuck = ground.app.store.item(item.id).unwrap();
  assert_eq!((stuck.state, stuck.tries, stuck.repair_item_id), (ItemState::Stuck, 4, None));
  assert!(orders(&ground).is_empty(), "not told until the repair's filing outcome is known");

  // The next pass files the repair, and tells the recipients once the filing is known.
  settle(&ground).await;
  let items = ground.world.lock().unwrap().job_items.clone();
  assert_eq!(items.len(), 1);
  let repair = &items[0];
  assert_eq!(
    (repair["queueName"].as_str(), repair["assigneeName"].as_str()),
    (Some("todo"), Some("bmo-research"))
  );
  assert_eq!(repair["labels"]["lane"], "repair");
  assert_eq!(repair["labels"]["research-item"], item.id.to_string().as_str());
  assert!(repair["title"].as_str().unwrap().contains("B"));
  assert!(repair.get("brief").is_none(), "the job service refuses a raise naming brief");
  let goal = repair["goal"].as_str().unwrap();
  assert!(goal.contains("https://example.org/b") && goal.contains("research run 4"), "{goal}");
  assert!(goal.contains("wrote nothing") && goal.contains(&format!("PATCH /queue/{}", item.id)));
  assert_eq!(run_ids(&ground).len(), 5, "a stuck item is asked again on its retry wait");
  let still = ground.app.store.item(item.id).unwrap();
  assert_eq!((still.state, still.tries, still.repair_item_id), (ItemState::Stuck, 5, Some(601)));
  let told = orders(&ground);
  assert_eq!(told.len(), 1, "it is told once");
  let expected = words::fill(&words::report().stuck, &[("name", "B"), ("tries", "4")]);
  assert_eq!(told[0]["said"]["order"], expected.as_str());

  // The fix lands without a word: the next try files its document and the item is reported.
  file(&ground, 6, 9, format!("# An investigation\n\n## {}\n\nIt is.\n", answer_heading()));
  settle(&ground).await;
  assert_eq!(ground.world.lock().unwrap().job_items.len(), 1, "one repair for the stretch");
  let reported = ground.app.store.item(item.id).unwrap();
  assert_eq!((reported.state, reported.repair_item_id), (ItemState::Reported, Some(601)));
}

#[tokio::test]
async fn a_stuck_item_whose_repair_cannot_reach_the_queue_is_told_the_repair_failed() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/b", "B", "https://example.org/b", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().job_failing = true;
  ground.world.lock().unwrap().failing.extend(1..=5);
  for _ in 0..4 {
    settle(&ground).await;
  }
  let stuck = ground.app.store.item(item.id).unwrap();
  assert_eq!((stuck.state, stuck.tries, stuck.repair_item_id), (ItemState::Stuck, 4, None));
  assert!(orders(&ground).is_empty(), "not told until the repair's filing outcome is known");

  // The next pass tries to file the repair; the job service refuses it, so the recipients are told the
  // repair failed, not that it was handed off.
  settle(&ground).await;
  assert!(ground.world.lock().unwrap().job_items.is_empty(), "the repair did not reach the queue");
  let told = orders(&ground);
  assert_eq!(told.len(), 1, "it is told once");
  let expected = words::fill(&words::report().stuck_failed, &[("name", "B"), ("tries", "4")]);
  assert_eq!(told[0]["said"]["order"], expected.as_str());
  let kinds: Vec<String> = ground.app.store.reports(item.id).unwrap().into_iter().map(|r| r.1).collect();
  assert_eq!(kinds, ["stuck_failed"], "the failure notice is kept under its own kind");
}

/// Two items of two categories, each stuck with no run of its own so each is a group of its own, their repairs
/// not yet tried: each category is stopped as its item turns stuck, and both run again at the end.
async fn two_stuck_groups(ground: &Ground) -> (Item, Item) {
  support::first_recipients(&ground.app).await;
  ground.world.lock().unwrap().failing.extend(1..=60);
  let mut items = Vec::new();
  for (category, key, name) in [("it", "example.org/b", "B"), ("security", "example.org/c", "C")] {
    let item = ground
      .app
      .store
      .ask(category, key, name, &format!("https://{key}"), Shape::Investigation)
      .unwrap();
    for _ in 0..4 {
      settle(ground).await;
    }
    let stuck = ground.app.store.item(item.id).unwrap();
    assert_eq!((stuck.state, stuck.repair_item_id), (ItemState::Stuck, None), "item {}", item.id);
    ground.app.store.set_running(&[category.into()], Running::Stopped).unwrap();
    items.push(item);
  }
  assert!(orders(ground).is_empty(), "not told until the repairs' filing outcomes are known");
  ground
    .app
    .store
    .set_running(&["it".into(), "security".into()], Running::Running)
    .unwrap();
  let second = items.pop().unwrap();
  (items.pop().unwrap(), second)
}

fn told_names(ground: &Ground) -> Vec<String> {
  let mut names: Vec<String> = orders(ground)
    .iter()
    .map(|order| order["said"]["order"].as_str().unwrap_or_default().to_string())
    .collect();
  names.sort();
  names
}

#[tokio::test]
async fn groups_refused_for_different_reasons_over_many_passes_are_each_told_the_failure_once() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  let (first, second) = two_stuck_groups(&ground).await;
  {
    let mut world = ground.world.lock().unwrap();
    world.job_failing = true;
    world.job_reasons_differ = true;
  }
  for _ in 0..4 {
    settle(&ground).await;
  }
  assert!(ground.world.lock().unwrap().job_refusals >= 6, "every pass asked the job service again");
  let told = told_names(&ground);
  assert_eq!(told.len(), 2, "each group is told once, however its reason changes: {told:?}");
  for item in [&first, &second] {
    let reports = ground.app.store.reports(item.id).unwrap();
    assert_eq!(reports.len(), 1, "item {}", item.id);
    assert_eq!(reports[0].1, "stuck_failed");
  }
}

#[tokio::test]
async fn groups_refused_for_the_same_reason_are_each_told_the_failure_once() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  let (first, second) = two_stuck_groups(&ground).await;
  ground.world.lock().unwrap().job_failing = true;
  for _ in 0..3 {
    settle(&ground).await;
  }
  let told = told_names(&ground);
  assert_eq!(told.len(), 2, "the second group is told too, not only the first: {told:?}");
  for item in [&first, &second] {
    let kinds: Vec<String> = ground.app.store.reports(item.id).unwrap().into_iter().map(|r| r.1).collect();
    assert_eq!(kinds, ["stuck_failed"], "item {}", item.id);
  }
}

#[tokio::test]
async fn a_group_whose_repair_is_filed_does_not_have_the_failing_group_told_again() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  let (first, second) = two_stuck_groups(&ground).await;
  ground.world.lock().unwrap().job_refused.insert(first.id.to_string());
  for _ in 0..4 {
    settle(&ground).await;
  }
  let world_items = ground.world.lock().unwrap().job_items.len();
  assert_eq!(world_items, 1, "the other group's repair reached the queue once");
  let filed = ground.app.store.item(second.id).unwrap();
  assert!(filed.repair_item_id.is_some());
  let kinds =
    |id| -> Vec<String> { ground.app.store.reports(id).unwrap().into_iter().map(|r| r.1).collect() };
  assert_eq!(kinds(first.id), ["stuck_failed"], "the failing group is told once");
  assert_eq!(kinds(second.id), ["stuck"], "the filed group is told it was handed off, once");
}

#[tokio::test]
async fn a_stopped_categorys_stuck_item_is_left_unrepaired_and_untold_until_the_category_runs_again() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 3;
  })
  .await;
  support::first_recipients(&ground.app).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/b", "B", "https://example.org/b", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().failing.extend(1..=5);
  for _ in 0..4 {
    settle(&ground).await;
  }
  let stuck = ground.app.store.item(item.id).unwrap();
  assert_eq!((stuck.state, stuck.tries, stuck.repair_item_id), (ItemState::Stuck, 4, None));

  // The category is stopped: its stuck item is left as it stands — no repair filed, nobody told.
  ground.app.store.set_running(&["it".into()], Running::Stopped).unwrap();
  settle(&ground).await;
  settle(&ground).await;
  assert!(
    ground.world.lock().unwrap().job_items.is_empty(),
    "a stopped category's stuck item is repaired no more"
  );
  assert!(orders(&ground).is_empty(), "a stopped category's stuck item is told no more");
  let still = ground.app.store.item(item.id).unwrap();
  assert_eq!(
    (still.state, still.repair_item_id),
    (ItemState::Stuck, None),
    "it stands stuck and unrepaired"
  );

  // Resumed, the repair is filed and the recipients told, as for any running category.
  ground.app.store.set_running(&["it".into()], Running::Running).unwrap();
  settle(&ground).await;
  let filed = ground.world.lock().unwrap().job_items.len();
  assert_eq!(filed, 1, "the repair is filed once the category runs again");
  assert_eq!(orders(&ground).len(), 1, "the recipients are told once");
}

#[tokio::test]
async fn a_stuck_item_leaves_only_by_dismissal_and_is_asked_again_afresh() {
  let ground = support::ground(|s| {
    s.retry_minutes = 0;
    s.retries = 0;
  })
  .await;
  let store = &ground.app.store;
  let item = store
    .ask("it", "example.org/s", "S", "https://example.org/s", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().failing.extend(1..=3);
  settle(&ground).await;
  assert_eq!(store.item(item.id).unwrap().state, ItemState::Stuck);
  settle(&ground).await;
  let repaired = store.item(item.id).unwrap();
  assert_eq!(
    (repaired.state, repaired.tries, repaired.repair_item_id),
    (ItemState::Stuck, 2, Some(601))
  );

  let again = store.ask_again(item.id).unwrap();
  assert_eq!(
    (again.state, again.tries, again.retry_at, again.repair_item_id),
    (ItemState::Waiting, 0, None, None)
  );
  settle(&ground).await;
  assert_eq!(store.item(item.id).unwrap().state, ItemState::Stuck, "stuck anew after its retries");
  assert!(store.ask_again(item.id).is_ok());
  assert!(store.ask_again(item.id).is_err(), "only a stuck item is asked again");

  ground.world.lock().unwrap().failing.extend(4..=9);
  settle(&ground).await;
  store.dismiss(item.id).unwrap();
  let asked = run_ids(&ground).len();
  settle(&ground).await;
  settle(&ground).await;
  assert_eq!(store.item(item.id).unwrap().state, ItemState::Dismissed);
  assert_eq!(run_ids(&ground).len(), asked, "a dismissed item is asked no more");
}

#[tokio::test]
async fn an_item_waits_untaken_and_uncounted_while_research_rests() {
  let ground = support::ground(|_| {}).await;
  let item = ground
    .app
    .store
    .ask("it", "example.org/r", "R", "https://example.org/r", Shape::Investigation)
    .unwrap();
  ground.world.lock().unwrap().functions =
    Some(serde_json::json!([{"name": "research", "on": false, "why": "Research is off.", "roads": []}]));

  assert!(tick(&ground.app).await.is_empty(), "no try is taken");
  let waiting = ground.app.store.item(item.id).unwrap();
  assert_eq!((waiting.state, waiting.tries), (ItemState::Waiting, 0));
  assert!(ground.app.store.research_run(1).is_err(), "no run is opened");
}
