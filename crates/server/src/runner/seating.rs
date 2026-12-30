//! The seat a run goes out as, and the session it sits in.

use super::*;

// The two features of this unit a role's read tells, by agency's names.
const RESEARCH: &str = "research";
const REVIEW: &str = "research-review";

/// One agent of a run's role, and one road a run going out as it may take — what a run reads off its role's
/// configuration in place of a slot (`docs/runner.md`, 「One run, step by step」): the agent's own road, or, on a
/// run a supervisor asked, one of that supervisor's roads the agent follows it on. Where a road the ask named
/// is one no agent of the role stands on, the seat names no agent and hands agency the road whole, which is then
/// walked alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
  pub agent: Option<String>,
  pub provider: String,
  pub model: String,
  /// The supervisor whose turn asked the run, named on every session of it; none for a research no supervisor
  /// asked.
  pub asked_by: Option<String>,
  /// Why the seat stands in the walk, which the run's log says of the road it went out on and of each it passed.
  pub ground: Ground,
}

/// Why a seat stands in a run's walk, in the order the walk gives them: the road the research named, then the
/// research setting of the supervisor that asked it, then the roads picked for research in the console; where
/// none is picked, that supervisor's roads an agent follows it on, then an agent's own road.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ground {
  Named,
  Setting,
  Picked,
  Follows,
  Own,
  Checking,
}

impl Ground {
  /// The words the run's log says the ground in.
  pub fn said(self) -> &'static str {
    match self {
      Ground::Named => "the road the research named",
      Ground::Setting => "the research setting of the supervisor that asked it",
      Ground::Picked => "the road picked for research in the console",
      Ground::Follows => "the asking supervisor's road its agent follows",
      Ground::Own => "its agent's own road",
      Ground::Checking => "the road picked to review research documents",
    }
  }
}

impl Seat {
  /// What a session's start names of this seat: its role, its agent where it has one, its road whole where it
  /// has none, and the supervisor that asked the run where one did. A seat with an agent goes out on that
  /// agent's own road, so its road is named with it only on a run a supervisor asked, where it may be one of
  /// that supervisor's roads instead.
  pub fn start(&self, role: &str) -> Value {
    let mut asked = json!({ "scope": "role", "role": role });
    if let Some(agent) = &self.agent {
      asked["agent"] = json!(agent);
    }
    if self.agent.is_none() || self.asked_by.is_some() {
      asked["provider"] = json!(self.provider);
      asked["model"] = json!(self.model);
    }
    if let Some(supervisor) = &self.asked_by {
      asked["askedBy"] = json!(supervisor);
    }
    asked
  }

  fn road(&self) -> (&str, &str) {
    (self.provider.as_str(), self.model.as_str())
  }
}

/// The seats a run may go out on, in the order its role's configuration gives them (`docs/runner.md`, 「One run,
/// step by step」): on a run a supervisor asked, where the role was read for one, the roads that supervisor's
/// research setting names first, each naming no agent and that road whole; then, where the ask named no road,
/// the roads picked for research, each the same way; where none is picked, every agent switched on, on the
/// roads of that supervisor it follows first and on its own road after them, an agent naming no road and
/// following none going out on nothing; and where the ask named a road, only those standing on it, since a road
/// named outright is walked alone. One seat naming that road and no agent stands where no seat holds it.
pub fn seats(held: &Value, named: Option<(&str, &str)>) -> Vec<Seat> {
  let asked_by = held["askedBy"].as_str().filter(|name| !name.is_empty()).map(str::to_owned);
  let listed = |field: &str, of: &Value| of[field].as_array().cloned().unwrap_or_default();
  let mut seated: Vec<Seat> = Vec::new();
  let mut sit = |agent: Option<String>, road: &Value, ground: Ground| {
    let part = |field: &str| road[field].as_str().filter(|word| !word.is_empty()).map(str::to_owned);
    let (Some(provider), Some(model)) = (part("provider"), part("model")) else {
      return;
    };
    let seat = Seat {
      agent,
      provider,
      model,
      asked_by: asked_by.clone(),
      ground,
    };
    if !seated.iter().any(|held| held.agent == seat.agent && held.road() == seat.road()) {
      seated.push(seat);
    }
  };
  if asked_by.is_some() {
    for road in listed("askerResearchRoads", held) {
      sit(None, &road, Ground::Setting);
    }
  }
  let picked = match named {
    Some(_) => Vec::new(),
    None => function(held, RESEARCH).map(|told| listed("roads", told)).unwrap_or_default(),
  };
  for road in &picked {
    sit(None, road, Ground::Picked);
  }
  let agents = if picked.is_empty() { listed("agents", held) } else { Vec::new() };
  for agent in agents {
    if agent["enabled"].as_bool() == Some(false) {
      continue;
    }
    let name = agent["name"].as_str().filter(|word| !word.is_empty()).map(str::to_owned);
    for road in listed("askerRoads", &agent) {
      sit(name.clone(), &road, Ground::Follows);
    }
    sit(name, &agent, Ground::Own);
  }
  let Some((provider, model)) = named else {
    return seated;
  };
  let on: Vec<Seat> = seated
    .into_iter()
    .filter(|seat| seat.road() == (provider, model))
    .map(|seat| Seat {
      ground: Ground::Named,
      ..seat
    })
    .collect();
  match on.is_empty() {
    true => vec![Seat {
      agent: None,
      provider: provider.to_owned(),
      model: model.to_owned(),
      asked_by,
      ground: Ground::Named,
    }],
    false => on,
  }
}

/// The feature of this name as a role's read tells it.
fn function<'a>(held: &'a Value, name: &str) -> Option<&'a Value> {
  held["functions"].as_array()?.iter().find(|told| told["name"] == name)
}

/// Why the feature `name` rests, in agency's words, where the role's read says it is off.
fn resting(held: &Value, name: &str) -> Option<String> {
  let told = function(held, name).filter(|told| told["on"] == false)?;
  Some(told["why"].as_str().map_or_else(|| format!("{name} is off"), str::to_owned))
}

/// Why no research can be started on `role` as read: the feature rests, or an ask naming no road has no seat.
pub fn why_rests(held: &Value, role: &str, named: Option<(&str, &str)>) -> Option<String> {
  resting(held, RESEARCH).or_else(|| {
    seats(held, named).is_empty().then(|| {
      format!(
        "No agent takes research: pick one in the console's agent policy under agents by feature, or switch on \
         an agent of the {role} role"
      )
    })
  })
}

/// What a role's read says of the review of a run's document.
#[derive(Debug, PartialEq, Eq)]
pub enum Reviewer {
  /// The first road agency tells for the review: the console's pick, else the research-reviewer role's.
  Road(Seat),
  /// Agency tells no road, so the run's own seat reviews.
  Own,
  /// It is off or its agent rests, so the document is filed unreviewed.
  Rests(String),
}

/// Who reviews a run's document, its session naming the supervisor that asked the run where one did.
pub fn reviewer(held: &Value, asked_by: Option<String>) -> Reviewer {
  if let Some(why) = resting(held, REVIEW) {
    return Reviewer::Rests(why);
  }
  let first = function(held, REVIEW).map(|told| &told["roads"][0]);
  let part = |field: &str| first?[field].as_str().filter(|word| !word.is_empty()).map(str::to_owned);
  match (part("provider"), part("model")) {
    (Some(provider), Some(model)) => Reviewer::Road(Seat {
      agent: None,
      provider,
      model,
      asked_by,
      ground: Ground::Checking,
    }),
    _ => Reviewer::Own,
  }
}

/// The seats to walk now: the run's role read again, which is where a change of its model, its provider or its
/// agents reaches a run that has not gone out yet; its seats as the run was asked for where the role cannot be
/// read or names none.
pub(super) async fn seats_of(app: &App, going: &Going) -> Vec<Seat> {
  match app.peers.role(&going.role, said(&going.ask.asked_by)).await {
    // A feature switched off stops no run already asked, which goes on as it was seated.
    Ok(held) if resting(&held, RESEARCH).is_none() => {
      let seats = run_seats(&held, &going.ask);
      if seats.is_empty() { going.seats.clone() } else { seats }
    }
    Ok(_) => going.seats.clone(),
    Err(fault) => {
      eprintln!("bmo-research: research {}: its role was not read again: {fault}", going.run);
      going.seats.clone()
    }
  }
}

/// The card a run's own road needs: none where nothing fills the card slot or the road is not one the watch
/// names, and else the master's grant for that engine, waited on however long it takes (`docs/design.md`, 「The engine a
/// run needs」).
pub(super) async fn card_for(app: &App, going: &Going, seat: &Seat) -> Option<i64> {
  let Some(model) = crate::engine::watched(app, &seat.provider, &seat.model).await else {
    // A card a run held before a restart is no use on a road the watch no longer names.
    if let Ok(Some(kept)) = app.store.run_demand(going.run) {
      crate::engine::give_back(app, kept).await;
    }
    return None;
  };
  crate::engine::run_card(app, going.run, &(seat.provider.clone(), seat.model.clone()), &model).await
}

/// The run's road as one seat gives it, its record composed on it (`docs/runner.md`, 「One run, step by
/// step」). Nothing is kept in the ledger here: the walk keeps the road of the seat that carried the run, and a
/// seat passed over leaves no road behind.
pub(super) async fn road_of(app: &App, going: &Going, seat: &Seat) -> Result<Road, String> {
  let run = going.run;
  let (provider, model) = (seat.provider.clone(), seat.model.clone());
  if model.is_empty() {
    return Err("the run's role names no road to go out on".to_string());
  }
  let record = record(
    app,
    &Recorded {
      run,
      ask: &going.ask,
      held: &going.held,
      kept: going.kept,
      provider: &provider,
      model: &model,
      rulebooks: &going.rulebooks,
      owner: going.owner,
    },
  );
  Ok(Road {
    provider,
    model,
    record,
  })
}

/// What a session of the run is filled with: the instructions it is composed of, the record it carries and the
/// capabilities it holds. A session started again after agency lost the run's is filled with the same as the
/// session it replaces, so a review's session never comes back holding the search's instructions
/// (`docs/runner.md`, 「Agency lost the session」).
#[derive(Clone, PartialEq)]
pub(super) struct Seating {
  /// A seat of the standing's own, on which it stands on no demand; none for the run's seat and demand.
  seat: Option<Seat>,
  system: String,
  record: Value,
  capabilities: Vec<String>,
}

impl Seating {
  /// The run's own standing: its instructions, its record whole, and every capability it was given. The
  /// first answer, a document sent back for its rewrite and the run's branches all go out on it.
  pub(super) fn of(road: &Road, going: &Going) -> Seating {
    Seating {
      seat: None,
      system: going.system.clone(),
      record: road.record.clone(),
      capabilities: going.capabilities.clone(),
    }
  }

  /// The same standing opening no branch and reading no rulebook, which is what a round and a result asked
  /// again whole go out on.
  pub(super) fn bounded(&self) -> Seating {
    Seating {
      seat: self.seat.clone(),
      system: self.system.clone(),
      record: round_record(&self.record),
      capabilities: self
        .capabilities
        .iter()
        .filter(|c| c.as_str() != BRANCHES && c.as_str() != RULEBOOKS)
        .cloned()
        .collect(),
    }
  }

  /// The standing of the node passes and of the fill: this one with a page budget of `pages` and the rulebook
  /// reader kept. Each goes out in a session of its own, which read none of what the task turn read, and it is
  /// held to what the products and pictures rulebooks set (`docs/runner.md`, 「The fill」).
  pub(super) fn paged(&self, pages: u64) -> Seating {
    let mut paged = self.clone();
    if let Some(fields) = paged.record.as_object_mut() {
      fields.insert("pages".into(), json!(pages));
    }
    if !paged.capabilities.iter().any(|c| c == RULEBOOKS) {
      paged.capabilities.push(RULEBOOKS.to_owned());
    }
    paged
  }

  /// A review's standing: the review's own seat where it has one, the review's instructions, the run's record opening no branch, and the reading
  /// capabilities the settings grant alone — the reviewer opens the pages a document cites and reads its
  /// rulebooks, and holds nothing that files or tells.
  pub(super) fn review(app: &App, going: &Going, road: &Road, seat: Option<Seat>) -> Seating {
    let mut reader = Seating {
      seat,
      system: going.review.clone(),
      record: round_record(&road.record),
      capabilities: app
        .settings
        .runner
        .capabilities
        .iter()
        .filter(|c| READER.contains(&c.as_str()))
        .cloned()
        .collect(),
    };
    if let Some(fields) = reader.record.as_object_mut() {
      fields.insert("pages".into(), json!(words::runner().review.pages));
    }
    reader
  }

  /// Where the session `sitting` stands in went out on a seat of its standing's own, this standing gives its
  /// seat up and goes out on the run's from now on. Answers whether it did.
  pub(super) fn leave_own_seat(&mut self, sitting: &Sitting) -> bool {
    let apart = sitting.started.as_ref().is_some_and(|started| started.seat.is_some());
    if apart {
      self.seat = None;
    }
    apart
  }
}

/// What the run stands on in agency now (`docs/runner.md`, 「The run's sessions」): the session it works in, what
/// that session was started with, the seat it goes out as, the demand its sessions stand on and the card it
/// asked for itself. A session started again after agency lost the run's is started as the standing it replaces,
/// so a review's session never comes back holding the search's instructions.
pub(super) struct Sitting {
  pub(super) session: Option<String>,
  pub(super) started: Option<Seating>,
  pub(super) seat: Option<Seat>,
  /// The demand every session of the run stands on: the card its road needed, as the master granted it.
  pub(super) demand: Option<i64>,
  /// The same card, which the run gives back at its end while its road may still stand.
  pub(super) asked: Option<i64>,
}

impl Sitting {
  pub(super) fn new() -> Sitting {
    Sitting {
      session: None,
      started: None,
      seat: None,
      demand: None,
      asked: None,
    }
  }

  /// The session the run stood in is gone: it and what that was started with let go, so the next session is
  /// started afresh rather than handed an id agency no longer holds.
  pub(super) fn lost(&mut self) {
    self.session = None;
    self.started = None;
  }
}

/// The run stood for `seating`: in the session it stands in already where that session holds this standing, else
/// in one started as it (`stood`). While a replay has journaled turns to come to and the run holds no session,
/// the standing alone is kept, the session being started by the first turn that has to be sent.
pub(super) async fn seated(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  seating: &Seating,
  what: &str,
) -> Result<(), String> {
  if sitting.session.is_some() && sitting.started.as_ref() == Some(seating) {
    return Ok(());
  }
  if sitting.session.is_none() && going.journaled() {
    sitting.started = Some(seating.clone());
    return Ok(());
  }
  stood(app, going, sitting, seating, what).await.map(drop)
}

/// A new session the run works in, started as `seating`, the session the run worked in before then ended
/// (`docs/runner.md`, 「The run's sessions」). Where agency starts none because it lost the session the run stood in — its restart
/// ends every one — a second is started as the same standing, and a second refusal is the run's own
/// (「Agency lost the session」). Answers why there is none, said after `what`.
pub(super) async fn stood(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  seating: &Seating,
  what: &str,
) -> Result<String, String> {
  let mut standing = seating.clone();
  let mut opened = opened_on(app, going, sitting, &standing, what).await?;
  if let Err(fault) = &opened
    && standing.seat.is_some()
    && !fault.lost
  {
    note(
      app,
      going.run,
      "review",
      &format!(
        "Agency refused the review's road, so the review goes out on the run's own seat: {}",
        fault.why
      ),
    );
    standing.seat = None;
    opened = opened_on(app, going, sitting, &standing, what).await?;
  }
  let started = match opened {
    Ok(session) => session,
    Err(fault) => return Err(going.met(fault, what)),
  };
  if let Some(before) = sitting.session.replace(started.clone()) {
    end_session(app, going.run, &before).await;
  }
  sitting.started = Some(standing);
  Ok(started)
}

/// A session opened for `seating`, on its own seat where it has one and on the run's seat and demand
/// otherwise, a second one asked where agency lost the session the run stood in.
async fn opened_on(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  seating: &Seating,
  what: &str,
) -> Result<Result<String, Fault>, String> {
  let (seat, demand) = match &seating.seat {
    Some(own) => (own.clone(), None),
    None => {
      let seat = sitting.seat.clone().ok_or_else(|| format!("{what}: the run has no seat"))?;
      (seat, sitting.demand)
    }
  };
  match started_on(app, going, &seat, demand, seating).await {
    Err(fault) if fault.lost && !fault.away => {
      // Agency's restart took the session from under the run: the run goes on in one started again.
      if let Some(before) = sitting.session.take() {
        end_session(app, going.run, &before).await;
      }
      sitting.started = None;
      Ok(started_on(app, going, &seat, demand, seating).await)
    }
    opened => Ok(opened),
  }
}

/// A session started on the run's line as `seat`, carrying `seating` and standing on `demand`
/// (`docs/runner.md`, 「One run, step by step」).
pub(super) async fn started_on(
  app: &App,
  going: &Going,
  seat: &Seat,
  demand: Option<i64>,
  seating: &Seating,
) -> Result<String, Fault> {
  let started = start_session(
    app,
    going.run,
    &Start {
      line: going.line,
      role: &going.role,
      seat,
      system: &seating.system,
      record: &seating.record,
      capabilities: &seating.capabilities,
      demand,
    },
  )
  .await;
  match started {
    Err(fault) if fault.away => left_to_the_stop().await,
    started => started,
  }
}
