//! What a start, a stop and a cancel give back.

use super::*;

/// Everything an owner held of agency given back by the owner's release; the sessions agency ended with it, or
/// none where the release did not go through.
async fn release_owner(peers: &Peers, owner: &str) -> Option<Vec<String>> {
  match peers.release_owner(owner).await {
    Ok(ended) => Some(ended),
    Err(fault) => {
      eprintln!("bmo-research: what {owner} held of agency was not given back: {fault}");
      None
    }
  }
}

/// What a start made of the runs it found open.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Swept {
  pub taken_up: usize,
  pub cut: usize,
}

/// A daemon's start (`docs/runner.md`, 「A restart」): every run its store holds open taken up where it stood, or,
/// where it cannot go on, closed as cut and its room told; each session no turn in flight stands in ended once
/// its turn is over; and each notice to an agent left under way given back the same way.
pub async fn sweep(app: &Arc<App>) -> Swept {
  // A closed run's page check may have left its session standing.
  for (run, _, session) in
    crate::unread("the closed runs' holds were not read", app.store.closed_holds()).unwrap_or_default()
  {
    end_left(app, run, session);
  }
  let mut swept = Swept::default();
  for row in crate::unread("the open research runs were not read", app.store.open_research_runs())
    .unwrap_or_default()
  {
    match take_up_run(app, &row) {
      Ok(()) => swept.taken_up += 1,
      Err(why) => {
        cut_left(app, &row, &format!("the research unit restarted and could not take the run up: {why}"))
          .await;
        swept.cut += 1;
      }
    }
  }
  // A notice to an agent under way holds a slot and a session under its item: the session is ended once its
  // turn is over, and only then is everything its owner holds given back, so the checkout is not let go under
  // a turn still going.
  let mut notices: BTreeMap<i64, Vec<(String, String)>> = BTreeMap::new();
  for (item, kind, value) in
    crate::unread("the notice holds were not read", app.store.notice_holds()).unwrap_or_default()
  {
    notices.entry(item).or_default().push((kind, value));
  }
  for (item, held) in notices {
    let app = app.clone();
    tokio::spawn(async move {
      let ground = (&app.peers, &app.store);
      for (kind, session) in held.iter().filter(|(kind, _)| kind == dive::NOTICE_SESSION) {
        end_session_held(ground, (item, kind), session).await;
      }
      if release_owner(&app.peers, &format!("research:notice:{item}")).await.is_none() {
        return;
      }
      for (kind, token) in held.iter().filter(|(kind, _)| kind == dive::NOTICE_SLOT) {
        let _ = app.store.let_go(item, kind, token);
      }
    });
  }
  swept
}

/// A run left open set going again from what was kept of it, on a task of its own; why it cannot go on where it
/// cannot.
fn take_up_run(app: &Arc<App>, row: &ResearchRunRow) -> Result<(), String> {
  let launched = app.store.launched(row.id)?.ok_or("what it was launched with is not kept")?;
  let launched: Launched = serde_json::from_value(launched)
    .map_err(|e| format!("what it was launched with does not read: {e}"))?;
  // A stop between a deep dive's launch and its try keeping the run leaves one no try waits on, and the try's
  // item is asked again.
  if matches!(launched.filing, Filing::Page(_)) && !app.store.research_run_tried(row.id)? {
    return Err("no deep dive's try holds it".to_owned());
  }
  let resumed = match row.state {
    ResearchRunState::Running => {
      let seat = app.store.seat(row.id)?.ok_or("the seat it went out on is not kept")?;
      let seat: Seat =
        serde_json::from_value(seat).map_err(|e| format!("the seat it went out on does not read: {e}"))?;
      let road = Road {
        provider: row.provider.clone(),
        model: row.model.clone(),
        record: row.record.clone(),
      };
      Some((road, seat))
    }
    _ => None,
  };
  let in_flight: Vec<String> = app
    .store
    .research_turns(row.id)?
    .into_iter()
    .filter(|turn| turn.end.is_none())
    .filter_map(|turn| turn.session)
    .collect();
  let held = app.store.holds(row.id)?;
  // Logged before the run is composed, which enters it as replaying, where nothing is logged.
  note(
    app,
    row.id,
    "resumed",
    "The research unit restarted, and the run goes on from where it stood.",
  );
  let going = assemble(app, row, launched, Vec::new())?;
  for (_, session) in held.into_iter().filter(|(_, session)| !in_flight.contains(session)) {
    end_left(app, row.id, session);
  }
  let signal = app.run_stop_signal(row.id);
  tokio::spawn(go(app.clone(), going, signal, resumed));
  Ok(())
}

// A session left standing ended once its turn is over, on a task of its own.
fn end_left(app: &Arc<App>, run: i64, session: String) {
  let app = app.clone();
  tokio::spawn(async move { end_session(&app, run, &session).await });
}

/// A run left open that cannot go on closed as cut for `why`, its sessions ended and its room told.
async fn cut_left(app: &Arc<App>, row: &ResearchRunRow, why: &str) {
  let held = crate::unread(&format!("run {}'s holds were not read", row.id), app.store.holds(row.id));
  for (_, session) in held.unwrap_or_default() {
    end_left(app, row.id, session);
  }
  let closed = crate::unread(
    &format!("run {} was not closed", row.id),
    app.store.close_research_run(row.id, "cut", Some(why), None),
  );
  if closed == Some(true) {
    note(app, row.id, "ended", &format!("The research was cut: {why}."));
    if row.tells {
      tell(app, row.id, &cut_instruction(row, why)).await;
    }
  }
}

/// One run stopped by its owner: its row closed as cut, its task told to leave its work, and every session it
/// holds interrupted, so a turn going answers and its session ends. No room is told. Answers false where the
/// run had closed already.
pub async fn stop_run(app: &Arc<App>, run: i64) -> Result<bool, String> {
  if !app.store.close_research_run(run, "cut", Some(STOPPED), None)? {
    return Ok(false);
  }
  note(app, run, "ended", &format!("The research was cut: {STOPPED}."));
  app.stop_run(run);
  for (_, session) in app.store.holds(run)? {
    if let Err(why) = app.peers.interrupt_session(&session).await {
      eprintln!("bmo-research: the session {session} of research {run} was not interrupted: {why}");
    }
  }
  Ok(true)
}
