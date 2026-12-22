//! What a start, a stop and a cancel give back.

use super::*;

/// How long a stop waits for the sessions its runs held to end once its drain has ended. The drain already gave
/// what was in flight its time, so a turn still running past it is not waited on again: the end stays asked, the
/// hold stays held, and the next start ends it once its turn is over (`docs/runner.md`, 「A stop」).
const END_ON_STOP: Duration = Duration::from_secs(10);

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

/// A daemon's start (`docs/runner.md`, 「A restart」): every run its store holds open closed as cut and its room
/// told, each session a run left standing ended once its turn is over, and each notice to an agent left under
/// way given back the same way. Answers how many were cut.
pub async fn sweep(app: &Arc<App>) -> usize {
  let (cut, sessions) =
    give_back_runs(app, "the research unit restarted while the run was under way").await;
  // A session left standing — the rounds' beside the first, a page check's, or one still in a turn — is ended
  // once its turn is over.
  for (run, session) in sessions {
    let app = app.clone();
    tokio::spawn(async move { end_session(&app, run, &session).await });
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
  cut
}

/// A daemon's stop once its drain has ended (`docs/runner.md`, 「A stop」): every run its store still holds open
/// closed as cut and its room told, and every session it held ended as a start would end it, those ends waited
/// on together up to `END_ON_STOP`. A session still in a turn by then keeps its hold for the next start.
/// Answers how many were cut.
pub async fn hand_back(app: &Arc<App>) -> usize {
  let (cut, sessions) = give_back_runs(app, "the research unit stopped while the run was under way").await;
  let ends: Vec<_> = sessions
    .into_iter()
    .map(|(run, session)| {
      let app = app.clone();
      tokio::spawn(async move { end_session(&app, run, &session).await })
    })
    .collect();
  let _ = tokio::time::timeout(END_ON_STOP, async move {
    for end in ends {
      let _ = end.await;
    }
  })
  .await;
  cut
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

/// Every run held open closed as cut for `why` and its room told, and every session it or a closed run's page
/// check still held answered back, to be ended. A run is closed before what it held is let go, so its own task,
/// where one still goes, finds it closed and tells no room again. Answers how many were cut, and the sessions
/// still held, by run.
async fn give_back_runs(app: &Arc<App>, why: &str) -> (usize, Vec<(i64, String)>) {
  let open = match app.store.open_research_runs() {
    Ok(open) => open,
    Err(why) => {
      eprintln!("bmo-research: the open research runs could not be read: {why}");
      return (0, Vec::new());
    }
  };
  // What each run held is read before any is closed, so a run closed here is counted once.
  let mut held: Vec<(i64, String)> = Vec::new();
  for (run, _, value) in
    crate::unread("the closed runs' holds were not read", app.store.closed_holds()).unwrap_or_default()
  {
    held.push((run, value));
  }
  for row in &open {
    held.extend(
      crate::unread(&format!("run {}'s holds were not read", row.id), app.store.holds(row.id))
        .unwrap_or_default()
        .into_iter()
        .filter(|(kind, _)| kind == SESSION)
        .map(|(_, value)| (row.id, value)),
    );
  }
  for row in &open {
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
  (open.len(), held)
}
