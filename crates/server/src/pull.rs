//! A node pulls (`docs/design.md`, 「A node pulls」): a try due on a road started while the machine has room for
//! another launch — never more on a watched road than the cards its engine's pool may use, and on a road it does
//! not name no further than the machine's room read again for each launch — and none while agency holds launches;
//! the try taken only then, its run asking its own card and standing on it to its end; and the pull woken by what
//! changes it, or by the loop's pass when a launch hold is what stopped it, never by a clock of its own.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use bmo_research_client::{CategoryShape, Running};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::App;
use crate::dive;
use crate::peers::DOCUMENTS;
use crate::store::now_ms;

/// A road: the provider and the model a category's tries go out on.
pub type Road = (String, String);

/// The tries out on each road, from their take to their run's end; what wakes the pull; and the last failure to
/// read the machine's room and the last reason research rests, each said in the log once while it stays the
/// same.
#[derive(Default)]
pub struct Places {
  out: Mutex<BTreeMap<Road, i64>>,
  wake: Notify,
  failure: Mutex<Option<String>>,
  resting: Mutex<Option<String>>,
}

impl Places {
  /// The pull woken: an item arriving in the queue or a try's run ending.
  pub fn wake(&self) {
    self.wake.notify_one();
  }

  fn failed(&self, why: String) {
    let mut failure = self.failure.lock().unwrap_or_else(|e| e.into_inner());
    if failure.as_deref() != Some(why.as_str()) {
      eprintln!("bmo-research: the deep dive's pull: {why}");
      *failure = Some(why);
    }
  }

  fn reached(&self) {
    *self.failure.lock().unwrap_or_else(|e| e.into_inner()) = None;
  }

  fn rests(&self, why: Option<String>) {
    let mut resting = self.resting.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(why) = &why
      && resting.as_ref() != Some(why)
    {
      eprintln!("bmo-research: the deep dive's pull: research rests: {why}");
    }
    *resting = why;
  }

  /// The tries the daemon stands on a road with: taken, or waiting for a card.
  fn out(&self, road: &Road) -> i64 {
    *self.out.lock().unwrap_or_else(|e| e.into_inner()).get(road).unwrap_or(&0)
  }

  pub(crate) fn take_out(&self, road: &Road) {
    *self.out.lock().unwrap_or_else(|e| e.into_inner()).entry(road.clone()).or_default() += 1;
  }

  pub(crate) fn gave_back(&self, road: &Road) {
    let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(count) = out.get_mut(road) {
      *count -= 1;
      if *count <= 0 {
        out.remove(road);
      }
    }
  }
}

/// The running categories on a road, by name.
pub fn categories_on(app: &App, road: &Road) -> Vec<String> {
  crate::unread("the categories were not read", app.store.owned_categories())
    .unwrap_or_default()
    .into_iter()
    .filter(|category| category.state == Running::Running && dive::road(category) == *road)
    .map(|category| category.name)
    .collect()
}

/// The tries due on each road the running categories go out on, in the order the categories stand: each
/// waiting or stuck item whose retry is due, and a brief's whole gathering once it is due. None once a stop is
/// asked, so no try is taken.
fn due(app: &App) -> Vec<(Road, i64)> {
  if app.stop.asked() {
    return Vec::new();
  }
  let now = now_ms();
  let mut roads: Vec<(Road, i64)> = Vec::new();
  let Some(categories) = crate::unread("the categories were not read", app.store.owned_categories()) else {
    return Vec::new();
  };
  for category in categories {
    if category.state == Running::Stopped {
      continue;
    }
    let Some(items) = crate::unread(
      &format!("category {}'s due items were not counted", category.name),
      app.store.due_count(&category.name, now),
    ) else {
      continue;
    };
    // A brief is one try once it is due and something waits; a topic is one try once it is due, whether
    // anything waits or not, since it runs on its own instruction.
    let due = || dive::gathering_due(app, &category, now) == Some(true);
    let tries = match category.shape {
      CategoryShape::Brief if items > 0 && due() => 1,
      CategoryShape::Topic if due() => 1,
      CategoryShape::Brief | CategoryShape::Topic => 0,
      _ => items,
    };
    let road = dive::road(&category);
    match roads.iter_mut().find(|(standing, _)| *standing == road) {
      Some((_, count)) => *count += tries,
      None => roads.push((road, tries)),
    }
  }
  roads
}

/// Whether the machine has room for another launch now: its launch room read, a hold or a failure to read it
/// said in the log once while it stays the same.
async fn room_stands(app: &Arc<App>) -> bool {
  match app.peers.launch_room().await {
    Ok(room) if room.held => {
      app.places.failed(format!("launches are held: {}", room.reasons.join("; ")));
      false
    }
    Ok(_) => {
      app.places.reached();
      true
    }
    Err(why) => {
      app.places.failed(format!("the machine's launch room was not read: {why}"));
      false
    }
  }
}

/// The due roads research can go out on now: where it rests, or no agent takes a road naming no model, its
/// items wait untaken and uncounted, and why is said in the log once while it stays the same. A role not read
/// keeps every road, the try then meeting that at its launch.
async fn keep_open(app: &App, due: &mut Vec<(Road, i64)>) {
  if due.is_empty() {
    return;
  }
  let role = app.settings.runner.role();
  let Ok(held) = app.peers.role(role, None).await else {
    return;
  };
  let mut rests = None;
  due.retain(|((provider, model), _)| {
    let named = (!model.is_empty()).then_some((provider.as_str(), model.as_str()));
    let why = crate::runner::why_rests(&held, role, named);
    let open = why.is_none();
    rests = why.or(rests.take());
    open
  });
  app.places.rests(rests);
}

/// One pull: the machine's launch room read, then a try taken on each road for each try due that no try already
/// standing covers, while the watched roads stay within their cards. Answers the tries started, each carried to
/// its end. Where launches are held nothing is started: the room is read again on the loop's next pass, which
/// is what a hold waits on.
pub async fn pull(app: &Arc<App>) -> Vec<JoinHandle<()>> {
  // A try's result is filed as a document, so none is taken while nothing files them.
  if app.stop.asked() || app.peers.lacks(DOCUMENTS).await {
    return Vec::new();
  }
  let mut due = due(app);
  keep_open(app, &mut due).await;
  if due.is_empty() || !room_stands(app).await {
    return Vec::new();
  }
  let mut started = Vec::new();
  for (road, tries) in due {
    // A watched road's tries stand on cards its engine's pool may use at once. A road the watch does not name
    // is bounded by no count of this unit's, so the machine's room is read again before each launch of it.
    let watched = crate::engine::watched(app, &road.0, &road.1).await.is_some();
    let limit = if watched { i64::from(app.settings.engine.cards) } else { i64::MAX };
    let mut standing = app.places.out(&road);
    let mut taken = 0;
    while taken < tries && standing < limit {
      if !watched && !room_stands(app).await {
        return started;
      }
      standing += 1;
      taken += 1;
      app.places.take_out(&road);
      let (app, road) = (app.clone(), road.clone());
      started.push(tokio::spawn(async move { carry(app, road).await }));
    }
  }
  started
}

/// The pull, made each time it is woken, however long that takes, until a stop is asked.
pub async fn wakes(app: Arc<App>) {
  loop {
    tokio::select! {
      () = app.places.wake.notified() => {}
      () = app.stop.wait() => return,
    }
    drop(pull(&app).await);
  }
}

/// One try to its end: the next due on its road taken, its run carried on it, and the road's standing lessened
/// once the run ends, so the pull may take another. Where its road has nothing left to take the try was asked
/// for nothing, and the pull is woken to see it again.
async fn carry(app: Arc<App>, road: Road) {
  let taken = dive::next(&app, &road).and_then(|(category, items)| {
    let ids: Vec<i64> = items.iter().map(|item| item.id).collect();
    let started = app.store.start_try(&category.name, &ids);
    crate::unread(&format!("category {}'s try was not started", category.name), started)
      .flatten()
      .map(|(run, _)| (category.name, run))
  });
  match taken {
    Some((_, run)) => dive::carry(app.clone(), run, None).await,
    None => app.places.reached(),
  }
  app.places.gave_back(&road);
  app.places.wake();
}
