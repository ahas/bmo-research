//! The engine a run needs (`docs/api.md`, 「The engine」): a run going out on a watched road asks the card
//! master for one card of its engine's service and waits for the grant with no clock of its own, holds it for
//! its whole run and gives it back as the run ends; a branch of such a run asks its own within the run's; what
//! the daemon left behind given back; the holds the state answers; the waiting run's owner told once where a
//! card does not come; and why a failed try was the card's, where it was. With nothing filling the card slot
//! no card is asked, and a run waiting for one goes on without it.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use bmo_research_client::{Hold, HoldReason, Owner};
use serde_json::{Value, json};

use crate::App;
use crate::config::Watched;
use crate::peers::{CARDS, Demand};
use crate::pull::{self, Road};
use crate::store::now_ms;
use crate::words::{self, fill};

/// How long one reading of a demand that waits holds its answer open at the master.
const HOLD_OPEN_MS: u64 = 25_000;

/// A run waiting for its card.
#[derive(Debug, Clone)]
struct Waiting {
  /// The research run that waits.
  run: i64,
  road: Road,
  registration: String,
  service: String,
  demand: Option<i64>,
  cause: Option<String>,
  cause_text: Option<String>,
  since: i64,
  reported: bool,
}

/// What the engine watch keeps between its readings: each run waiting for its card, by its key, and the last
/// failure to reach the master, said once while it stays the same.
#[derive(Default)]
pub struct Waits {
  waiting: Mutex<BTreeMap<String, Waiting>>,
  failure: Mutex<Option<String>>,
  /// The runs whose card was taken away while they went on, each with the reason it was: kept for the try's
  /// end, which is judged on it and cannot read the demand afterwards.
  taken: Mutex<BTreeMap<i64, String>>,
}

impl Waits {
  fn change(&self, run: &str, change: impl FnOnce(&mut Waiting)) {
    if let Some(waiting) = self.waiting.lock().unwrap().get_mut(run) {
      change(waiting);
    }
  }

  /// A failure to reach the master, said in the log once while it stays the same.
  fn failed(&self, why: String) {
    let mut failure = self.failure.lock().unwrap();
    if failure.as_deref() != Some(why.as_str()) {
      eprintln!("bmo-research: the card master: {why}");
      *failure = Some(why);
    }
  }

  fn reached(&self) {
    *self.failure.lock().unwrap() = None;
  }
}

/// The watched model a road goes out on, or none where it is not watched or nothing fills the card slot.
pub async fn watched(app: &App, provider: &str, model: &str) -> Option<Watched> {
  let watched = app.settings.engine.model(provider, model)?.clone();
  (!app.peers.lacks(CARDS).await).then_some(watched)
}

/// A run's own card (`docs/design.md`, 「The engine a run needs」): what a run going out on a watched road asks
/// for itself, waited on until granted however long that takes and given back when the run ends. None where the
/// road is not one the watch names.
pub async fn run_card(app: &App, run: i64, road: &Road, model: &Watched) -> Option<i64> {
  let wanted = || {
    crate::unread(&format!("research run {run} was not read"), crate::runner::standing(app, run))
      .unwrap_or(true)
  };
  let held = match crate::unread("the run's demand was not read", app.store.run_demand_held(run)).flatten()
  {
    Some((id, service)) if service == model.service => Some(id),
    Some((id, _)) => {
      give_back(app, id).await;
      None
    }
    None => None,
  };
  asked(app, run, road, model, held, &wanted).await
}

/// What one asking of the master came to.
enum Card {
  Granted(i64),
  Waiting(Demand),
  /// The master no longer holds the demand, which is to be asked again.
  Gone,
  /// Nothing fills the card slot any longer.
  Absent,
  Failed(String),
}

/// The demand `held` read, or where none is held `ask` sent; `held` and the store then follow the answer.
async fn ask_once(
  app: &App,
  ask: &Value,
  held: &mut Option<i64>,
  run: i64,
  within: Option<i64>,
  service: &str,
) -> Card {
  if app.peers.lacks(CARDS).await {
    return Card::Absent;
  }
  let read = match *held {
    None => app.peers.ask_demand(ask).await.map(Some),
    Some(id) => app.peers.read_demand(id, HOLD_OPEN_MS).await,
  };
  let demand = match read {
    Ok(Some(demand)) => demand,
    Ok(None) => {
      if let Some(id) = held.take() {
        let _ = app.store.drop_demand(id);
      }
      return Card::Gone;
    }
    // The slot may have emptied between the look and the call, and an empty one is no failure.
    Err(why) => return if app.peers.lacks(CARDS).await { Card::Absent } else { Card::Failed(why) },
  };
  if *held != Some(demand.id) {
    let _ = app.store.keep_demand(demand.id, Some(run), within, service);
    *held = Some(demand.id);
  }
  if demand.granted() { Card::Granted(demand.id) } else { Card::Waiting(demand) }
}

/// One card asked of the master, or the demand `held` of an earlier process read, and waited on until it is
/// granted: the demand kept in the store the while, the
/// wait told to the run's owner once past `restore_wait_minutes`, and nothing left held where `wanted` answers that
/// the work it was asked for no longer stands.
async fn asked(
  app: &App,
  run: i64,
  road: &Road,
  model: &Watched,
  mut held: Option<i64>,
  wanted: &(dyn Fn() -> bool + Sync),
) -> Option<i64> {
  let (key, words) = (format!("run:{run}"), format!("research run {run}"));
  let since = now_ms();
  app.waits.waiting.lock().unwrap().insert(
    key.to_owned(),
    Waiting {
      run,
      road: road.clone(),
      registration: model.registration.clone(),
      service: model.service.clone(),
      demand: None,
      cause: None,
      cause_text: None,
      since,
      reported: false,
    },
  );
  let mut ask = json!({
    "serviceName": model.service,
    "count": 1,
    "workKey": format!("research:{key}"),
    "ref": words,
  });
  ask
    .as_object_mut()
    .expect("a demand is an object")
    .extend(app.settings.engine.demand_terms());
  let granted = loop {
    if !wanted() {
      if let Some(id) = held {
        give_back(app, id).await;
      }
      break None;
    }
    match ask_once(app, &ask, &mut held, run, None, &model.service).await {
      Card::Granted(id) => {
        app.waits.reached();
        break Some(id);
      }
      Card::Waiting(demand) => {
        app.waits.reached();
        waits(app, &key, &demand).await;
      }
      Card::Gone => {}
      Card::Absent => break None,
      Card::Failed(why) => {
        app.waits.failed(why);
        tokio::time::sleep(Duration::from_secs(app.settings.tick_seconds.max(1))).await;
        continue;
      }
    }
    tokio::time::sleep(app.settings.paces.demand).await;
  };
  app.waits.waiting.lock().unwrap().remove(&key);
  granted
}

/// A waiting run's hold set from its demand's answer, and its owner's room told once where the card has not
/// come past `restore_wait_minutes`.
async fn waits(app: &App, run: &str, demand: &Demand) {
  let reason = demand.reason.clone().unwrap_or_default();
  let due = app.settings.restore_wait_minutes.max(0) * 60_000;
  let mut told = None;
  app.waits.change(run, |waiting| {
    waiting.demand = Some(demand.id);
    waiting.cause = reason.code.clone();
    waiting.cause_text = reason.text.clone();
    let waited = now_ms() - waiting.since;
    if !waiting.reported && waited >= due {
      waiting.reported = true;
      told = Some((waiting.clone(), waited / 60_000));
    }
  });
  if let Some((waiting, minutes)) = told {
    tell(app, &waiting, minutes).await;
  }
}

/// The private room of the account that owns the waiting run told that its engine has not come. A run a unit
/// owns, or one naming no owner, has no room to tell, and the log says so.
async fn tell(app: &App, waiting: &Waiting, minutes: i64) {
  let notice = fill(
    &words::report().restore,
    &[
      ("model", &waiting.registration),
      ("service", &waiting.service),
      ("minutes", &minutes.to_string()),
    ],
  );
  let kind = format!("research-restore:{}", waiting.registration);
  let summary = format!("research restore: {}", waiting.registration);
  let said = match app.store.research_run(waiting.run).map(|row| row.owner) {
    Ok(Some(Owner::Account(account))) => match app.peers.private_room(account).await {
      Ok(room) => app.peers.instruct(room, &kind, &notice, &summary).await.map(|_| ()),
      Err(why) => Err(why),
    },
    Ok(Some(Owner::Unit(unit))) => Err(format!("its run is unit {unit}'s, which has no room of its own")),
    Ok(None) => Err("its run names no owner".to_owned()),
    Err(refusal) => Err(format!("{refusal:?}")),
  };
  if let Err(why) = said {
    eprintln!(
      "bmo-research: research run {}'s owner was not told {} has not come: {why}",
      waiting.run, waiting.registration
    );
  }
}

/// A demand given back to the master and taken out of the store; one the master could not be asked to take
/// back stays kept, given back on a later pass.
pub async fn give_back(app: &App, id: i64) {
  if app.peers.lacks(CARDS).await {
    return;
  }
  match app.peers.give_back_demand(id).await {
    Ok(()) => {
      let _ = app.store.drop_demand(id);
    }
    Err(why) => eprintln!("bmo-research: demand {id} was not given back: {why}"),
  }
}

/// At the daemon's start, every demand no run or branch will stand on again given back: one whose run is not
/// open, and a branch's that no turn in flight on a session names. A run taken up stands on its own again.
/// Answers how many were.
pub async fn give_back_unclaimed(app: &App) -> usize {
  let left =
    crate::unread("the demands unclaimed were not read", app.store.demands_unclaimed()).unwrap_or_default();
  for id in &left {
    give_back(app, *id).await;
  }
  left.len()
}

/// Every demand left behind given back: one whose run has closed, or whose run no longer stands.
pub async fn give_back_left(app: &App) {
  for id in crate::unread("the demands left were not read", app.store.demands_left()).unwrap_or_default() {
    give_back(app, id).await;
  }
}

/// Why a try that has just failed was the card master's, where it was: the fact kept as the run gave its card
/// back, or — where the run never paid one back — its demand read afresh, which names who took its card, or no
/// longer stands granted, or is no longer held. A run standing on no demand, and a try that never reached one,
/// never are.
pub async fn evicted(app: &App, run: Option<i64>) -> Option<String> {
  let run = run?;
  if let Some(why) = app.waits.taken.lock().unwrap().remove(&run) {
    return Some(why);
  }
  let Ok(Some(id)) = app.store.run_demand(run) else {
    return None;
  };
  if app.peers.lacks(CARDS).await {
    return None;
  }
  match app.peers.read_demand(id, 0).await {
    Ok(Some(demand)) if demand.taken() => Some("the engine's card was taken".into()),
    Ok(Some(_)) => None,
    Ok(None) => Some(format!("the card master no longer holds the run's demand {id}")),
    Err(why) => Some(format!("the card master could not be asked for the run's demand: {why}")),
  }
}

/// The fact that a turn of the run ended with its card taken, kept for the try's end.
pub fn card_taken(app: &App, run: i64) {
  taken_away(app, run, "the engine's card was taken");
}

fn taken_away(app: &App, run: i64, why: &str) {
  app.waits.taken.lock().unwrap().insert(run, why.to_owned());
}

/// The run's card read one last time before it is given back: the master cannot be asked for it once it is
/// back, so where it no longer carries the run the reason is kept here for the try's end (`evicted`).
pub async fn read_before_giving_back(app: &App, run: i64, demand: i64) {
  if app.peers.lacks(CARDS).await {
    return;
  }
  match app.peers.read_demand(demand, 0).await {
    Ok(Some(demand)) if demand.taken() => taken_away(app, run, "the engine's card was taken"),
    Ok(Some(_)) => {}
    Ok(None) => taken_away(app, run, &format!("the card master no longer holds the run's demand {demand}")),
    Err(why) => {
      taken_away(app, run, &format!("the card master could not be asked for the run's demand: {why}"))
    }
  }
}

/// Why a branch got no card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uncarded {
  /// The run stopped running before the card was granted.
  Ended,
  /// The master could not be asked.
  Failed(String),
}

/// A branch's card: none where its run holds no demand or the branch's road is not watched; else its own
/// demand, asked within the run's and kept in the store, waited on until it is granted, however long that
/// takes, while the run is running.
pub async fn branch_card(
  app: &App,
  run_id: i64,
  provider: &str,
  model: &str,
  index: i64,
  mut held: Option<i64>,
) -> Result<Option<i64>, Uncarded> {
  let Some(model) = watched(app, provider, model).await else {
    return Ok(None);
  };
  let Ok(Some(within)) = app.store.run_demand(run_id) else {
    return Ok(None);
  };
  let mut ask: Value = json!({
    "serviceName": model.service,
    "count": 1,
    "within": within,
    "workKey": format!("research:{run_id}:branch:{index}"),
    "ref": format!("research {run_id} branch {index}"),
  });
  ask
    .as_object_mut()
    .expect("a demand is an object")
    .extend(app.settings.engine.demand_terms());
  loop {
    if !crate::runner::runs(app, run_id).map_err(Uncarded::Failed)? {
      if let Some(id) = held {
        give_back(app, id).await;
      }
      return Err(Uncarded::Ended);
    }
    match ask_once(app, &ask, &mut held, run_id, Some(within), &model.service).await {
      Card::Granted(id) => return Ok(Some(id)),
      Card::Absent => return Ok(None),
      Card::Waiting(_) | Card::Gone => tokio::time::sleep(app.settings.paces.demand).await,
      Card::Failed(why) => {
        if let Some(id) = held {
          give_back(app, id).await;
        }
        return Err(Uncarded::Failed(why));
      }
    }
  }
}

/// The runs waiting for their card now, in the order they were asked, each with the running categories on its
/// road.
pub fn holds(app: &App) -> Vec<Hold> {
  let waiting: Vec<(String, Waiting)> = app
    .waits
    .waiting
    .lock()
    .unwrap()
    .iter()
    .map(|(run, waiting)| (run.clone(), waiting.clone()))
    .collect();
  let mut holds: Vec<Hold> = waiting
    .into_iter()
    .map(|(run, waiting)| Hold {
      reason: HoldReason::WaitingCard,
      category_names: pull::categories_on(app, &waiting.road),
      place: run,
      registration: waiting.registration.clone(),
      service_name: waiting.service.clone(),
      demand_id: waiting.demand,
      cause: waiting.cause.clone(),
      cause_text: waiting.cause_text.clone(),
      since: waiting.since,
      reported: waiting.reported,
    })
    .collect();
  holds.sort_by(|a, b| (a.since, &a.place).cmp(&(b.since, &b.place)));
  holds
}
