//! A run's end: what is filed, how it closes and what its room is told.

use super::*;

/// The run's end: its result filed, the run closed in the ledger, and its room told.
pub(super) async fn ended(app: &App, going: &Going, model: &str, result: Result<Finished, String>) {
  let run = going.run;
  let result = match result {
    Ok(Finished::Skipped(floor)) => {
      let said = format!("older than the age floor, {floor}");
      note(
        app,
        run,
        "ended",
        &format!("The advisory is skipped: {said}; no document and no notice."),
      );
      close(app, run, "skipped", Some(&said), None);
      return;
    }
    Ok(Finished::Written(text)) => Ok(text),
    Err(why) => Err(why),
  };
  match (&going.filing, result) {
    (Filing::Page(page), Ok(text)) => page_ended(app, going, page, &text).await,
    (Filing::References, result) => references_ended(app, going, result).await,
    (_, result) => room_ended(app, going, model, result).await,
  }
}

/// The run closed as `outcome`, its log saying so unless it was skipped. Answers false where the run had been
/// closed already.
fn close(app: &App, run: i64, outcome: &str, error: Option<&str>, filed: Option<&RunDocument>) -> bool {
  match app.store.close_research_run(run, outcome, error, filed) {
    Ok(true) if outcome != "skipped" => note(app, run, "ended", &format!("The research ended {outcome}.")),
    Ok(true) => {}
    Ok(false) => return false,
    Err(why) => eprintln!("bmo-research: research {run} was not closed: {why}"),
  }
  true
}

/// The outcome and error of a run that came to nothing for `why`: cut where the run was lost, else failed.
fn unfinished(going: &Going, why: &str) -> (&'static str, Option<String>) {
  match going.loss() {
    Some(loss) => ("cut", Some(cut_error(why, &loss))),
    None => ("failed", Some(why.to_owned())),
  }
}

/// A page's run ended on its result.
async fn page_ended(app: &App, going: &Going, page: &PageAsk, text: &str) {
  let (outcome, error, filed) = match file_page(app, going, page, text).await {
    ("failed", Some(why), None) => {
      let (outcome, error) = unfinished(going, &why);
      (outcome, error, None)
    }
    other => other,
  };
  close(app, going.run, outcome, error.as_deref(), filed.as_ref());
}

/// A references run ended: its dossier filed, where it came to a result.
async fn references_ended(app: &App, going: &Going, result: Result<String, String>) {
  let run = going.run;
  let reference = going.reference.as_ref().expect("a references filing holds its ask");
  let filed = match &result {
    Ok(text) => filed_dossier(app, going, reference, text).await.map_err(|why| {
      let why = format!("the dossier was not filed: {why}");
      note(app, run, "filed", &why);
      why
    }),
    Err(why) => Err(why.clone()),
  };
  let (outcome, error, filed) = match filed {
    Ok(filed) => {
      note(
        app,
        run,
        "filed",
        &format!("The dossier was filed as document {}: {}", filed.id, filed.link),
      );
      ("answered", None, Some(filed))
    }
    Err(why) => {
      let (outcome, error) = unfinished(going, &why);
      (outcome, error, None)
    }
  };
  close(app, run, outcome, error.as_deref(), filed.as_ref());
}

/// A room's run ended: its result filed as a document and its room told, each as far as it can be. A run that
/// could not be closed still tells its room.
async fn room_ended(app: &App, going: &Going, model: &str, result: Result<String, String>) {
  let run = going.run;
  let ask = &going.ask;
  let mut pending = Vec::new();
  let (told, outcome, error, filed) = match &result {
    Ok(text) => 'room: {
      let code = document::run_language(ask.language.as_deref(), &ask.query);
      let drawn = document::draw(text, words::search_document(code));
      let lacks = match app.peers.lacks(SPEECH).await {
        true => Vec::new(),
        false => document::room_pending(code),
      };
      let filing = match document::filing(&drawn, run, &ask.key, &ask.query, code, ask.room_id, &lacks) {
        Ok(filing) => filing,
        Err(short) => {
          let why = format!("the result was not filed: {short}");
          note(app, run, "filed", &format!("The result was not filed, since {short}."));
          let told = whole_instruction(run, ask, model, &Err(why.clone()));
          break 'room (Some(told), "failed", Some(why), None);
        }
      };
      let filed = match crate::relations::owning(going.owner) {
        Ok(owner) => document::file(app, owner, &drawn, &filing, run).await,
        Err(why) => Err(why),
      };
      match filed {
        Ok(filed) => {
          note(
            app,
            run,
            "filed",
            &format!("The result was filed as document {}: {}", filed.id, filed.link),
          );
          // The document's page is opened before the run closes, so a restart finds what it lacks.
          pending = lacks;
          let retry = (!pending.is_empty()).then(|| now_ms() + app.settings.retry_minutes * 60_000);
          if let Err(why) = app.store.open_page(filed.id, None, &[code.to_owned()], &pending, retry) {
            eprintln!("bmo-research: research {run}'s document {} was not kept as a page: {why}", filed.id);
          }
          let brief = brief_of(text).unwrap_or_else(|| text.clone());
          (Some(linked_instruction(run, ask, &brief, &filed.link)), "answered", None, Some(filed))
        }
        Err(why) => {
          note(
            app,
            run,
            "filed",
            &format!("The result was not filed, so it goes to the room whole: {why}"),
          );
          (Some(whole_instruction(run, ask, model, &result)), "answered", None, None)
        }
      }
    }
    Err(why) => match going.loss() {
      Some(loss) => {
        let told = match app.store.research_run(run) {
          Ok(row) => Some(cut_instruction(&row, &cut_error(why, &loss))),
          Err(why) => {
            eprintln!(
              "bmo-research: research {run} was cut and its row was not read, so its room is not told: {why:?}"
            );
            None
          }
        };
        (told, "cut", Some(cut_error(why, &loss)), None)
      }
      None => (Some(whole_instruction(run, ask, model, &result)), "failed", Some(why.clone()), None),
    },
  };
  if !close(app, run, outcome, error.as_deref(), filed.as_ref()) {
    return;
  }
  let row = match app.store.research_run(run) {
    Ok(row) => row,
    Err(why) => {
      eprintln!(
        "bmo-research: research {run} ended and its row was not read, so its room is not told: {why:?}"
      );
      return;
    }
  };
  if !row.tells {
    return;
  }
  let Some(told) = told else {
    return;
  };
  match (&filed, pending.first()) {
    (Some(_), Some(lacks)) => {
      let every = app.settings.retry_minutes;
      let said = format!(
        "The room is told once the document has its narration ({lacks}), asked again every {every} minutes \
         until it is attached."
      );
      note(app, run, "filed", &said);
      finish_told(app, &row).await;
    }
    _ => {
      tell(app, run, &told).await;
    }
  }
}

/// A room's document finished as far as it can be now (`docs/runner.md`, 「The narration's sound」): its
/// narration, where its result has a script and it lacks the sound, spoken as written in the question's
/// language and attached at the document's head; what it still lacks kept, to be asked again
/// `retry_minutes` from now; and, once it lacks nothing, its labels set without `pending` and its room told,
/// once, with the document's live link. A document being finished now is left to that finishing. Every call
/// of the archive acts for the run's owner; where none is had, the document is asked again on the next retry
/// wait.
pub async fn finish_told(app: &App, row: &ResearchRunRow) {
  let (run, Some(document_id)) = (row.id, row.document_id) else {
    return;
  };
  let Some(_held) = app.pages.hold(document_id) else {
    return;
  };
  let owner = match crate::relations::owning(row.owner) {
    Ok(owner) => owner,
    Err(why) => {
      eprintln!("bmo-research: research {run}'s document {document_id} is asked again later: {why}");
      let next = now_ms() + app.settings.retry_minutes * 60_000;
      let Some(state) = crate::unread(
        &format!("research {run}'s document {document_id}'s page state was not read"),
        app.store.page_state(document_id),
      ) else {
        return;
      };
      let _ = app.store.pend_page(document_id, &state.pending, Some(next));
      return;
    }
  };
  let Some(written) = row.written.clone() else {
    eprintln!("bmo-research: research {run}'s document {document_id} is not told: the run kept no result");
    return;
  };
  let ask = ResearchRunAsk {
    key: row.key.clone(),
    query: row.query.clone(),
    language: row.language.clone(),
    room_id: row.room_id,
    ..ResearchRunAsk::default()
  };
  // A document gone before its room was told leaves the result to be told whole, once.
  if dive::gone(app, owner, run, document_id).await {
    note(app, run, "filed", "The document is gone, so its room is told the result whole.");
    tell(app, run, &whole_instruction(run, &ask, &row.model, &Ok(written))).await;
    return;
  }
  let state = match app.store.page_state(document_id) {
    Ok(state) => state,
    Err(why) => {
      eprintln!("bmo-research: research {run}'s document {document_id} could not be read: {why}");
      return;
    }
  };
  let code = document::run_language(row.language.as_deref(), &row.query);
  let mut written = written;
  let mut drawn = document::draw(&written, words::search_document(code));
  let script = drawn.narration.clone().filter(|script| !script.trim().is_empty());
  let speaks = !app.peers.lacks(SPEECH).await;
  let lacking = speaks && !state.narrations.iter().any(|had| had == code);
  let next = now_ms() + app.settings.retry_minutes * 60_000;
  let claimed = match app.store.claim_page(document_id, next, false, lacking) {
    Ok(claimed) => claimed,
    Err(why) => {
      eprintln!("bmo-research: research {run}'s document {document_id} could not be claimed: {why}");
      return;
    }
  };
  let mut narrations = state.narrations.clone();
  // The room told already, at a sound's earlier failure, is not told again.
  let Some(log) = crate::unread(&format!("research {run}'s log was not read"), app.store.research_log(run))
  else {
    return;
  };
  let told_before = log.iter().any(|line| line.kind == "told");
  let mut failed_first = false;
  let mut unheard = None;
  let mut told_early = false;
  if lacking {
    let name = dive::sound_name(code);
    let narrate = async {
      let (whole, script) = match script.clone() {
        Some(script) => (written.clone(), script),
        None => {
          let whole = narrate_apart(app, run, claimed.narration_tries).await?;
          let drawn = document::draw(&whole, words::search_document(code));
          let script = drawn
            .narration
            .filter(|script| !script.trim().is_empty())
            .ok_or_else(|| "the narration asked apart left no script in the result".to_owned())?;
          (whole, script)
        }
      };
      let attached = dive::narration(
        app,
        owner,
        (run, document_id),
        (code, Speech::Written(&script)),
        &name,
        Some("head"),
        row.asked_by.as_deref(),
      )
      .await?;
      Ok::<_, String>((whole, attached))
    };
    let made = {
      tokio::pin!(narrate);
      let patience = Duration::from_secs(words::runner().narration.tell_after_minutes * 60);
      tokio::select! {
        made = &mut narrate => made,
        () = tokio::time::sleep(patience) => {
          if !told_before {
            note(app, run, "filed", "The narration has not come yet, so the room is told now without its sound.");
            tell_linked(app, owner, row, &ask, &written, document_id).await;
            told_early = true;
          }
          narrate.await
        }
      }
    };
    match made {
      Ok((whole, attached)) => {
        if whole != written {
          drawn = document::draw(&whole, words::search_document(code));
          written = whole;
        }
        if attached {
          narrations.push(code.to_owned());
          let _ = app.store.keep_narrations(document_id, &narrations);
          note(app, run, "narration", &format!("The {code} narration was attached."));
        }
      }
      Err(why) => {
        eprintln!("bmo-research: research {run}'s {code} narration was not made: {why}");
        note(app, run, "narration", &format!("The {code} narration was not made: {why}"));
        failed_first = !told_before && !told_early;
        unheard = Some(why);
      }
    }
  }
  if let Some(why) = unheard
    && claimed.narration_tries >= words::runner().narration.tell_failing_after_tries
    && !log.iter().any(|line| line.kind == UNHEARD)
  {
    let link = match app.peers.share(owner, document_id).await {
      Ok(link) => link,
      Err(_) => row.link.clone().unwrap_or_default(),
    };
    let said = fill(
      &words::report().unheard,
      &[
        ("name", &row.query),
        ("tries", &claimed.narration_tries.to_string()),
        ("why", &why),
        ("link", &link),
      ],
    );
    if tell(app, run, &unheard_instruction(run, ask.room_id, said)).await {
      note(
        app,
        run,
        UNHEARD,
        &format!("The room was told the narration has failed {} times.", claimed.narration_tries),
      );
    }
  }
  let heard = narrations.iter().any(|had| had == code);
  let pending = if heard || app.peers.lacks(SPEECH).await {
    Vec::new()
  } else {
    vec![format!("narration-{code}")]
  };
  let _ = app.store.pend_page(document_id, &pending, (!pending.is_empty()).then_some(next));
  if failed_first {
    note(
      app,
      run,
      "filed",
      "The narration's first try failed, so the room is told now without its sound.",
    );
    tell_linked(app, owner, row, &ask, &written, document_id).await;
  }
  if pending == state.pending {
    return;
  }
  let labels = document::room_labels(&drawn, run, &row.key, &row.query, code, &pending);
  let set = app
    .peers
    .document_send(
      owner,
      reqwest::Method::PATCH,
      &format!("/documents/{document_id}"),
      &json!({ "labels": labels }),
    )
    .await;
  if let Err(why) = set {
    eprintln!("bmo-research: research {run}'s document {document_id}'s labels were not set: {why}");
  }
  if !pending.is_empty() {
    return;
  }
  if told_before || told_early {
    if heard {
      note(app, run, "filed", "The document has its narration; its room was told before it came.");
    }
    return;
  }
  let said = match heard {
    true => "The document has its narration, so its room is told.",
    false => "Nothing speaks the document's narration, so its room is told now.",
  };
  note(app, run, "filed", said);
  tell_linked(app, owner, row, &ask, &written, document_id).await;
}

// The room told the answer in brief and the document's live link, else the link it was filed with.
async fn tell_linked(
  app: &App,
  owner: Owner,
  row: &ResearchRunRow,
  ask: &ResearchRunAsk,
  written: &str,
  document_id: i64,
) {
  let run = row.id;
  let link = match app.peers.share(owner, document_id).await {
    Ok(link) => link,
    Err(why) => {
      eprintln!("bmo-research: research {run}'s document {document_id} has no live link now: {why}");
      row.link.clone().unwrap_or_default()
    }
  };
  let brief = brief_of(written).unwrap_or_else(|| written.to_owned());
  tell(app, run, &linked_instruction(run, ask, &brief, &link)).await;
}

/// Why a run that met a loss was cut: its own failure, and the loss where that was not the failure itself.
fn cut_error(why: &str, loss: &str) -> String {
  if why == loss { why.to_owned() } else { format!("{why}; {loss}") }
}

/// The room a run's end is told in: the one it names, else its owning account's private room. A run a unit
/// owns, or one naming no owner, that names no room has none to tell, and its log says so.
pub(super) async fn tell(app: &App, run: i64, told: &Value) -> bool {
  match instructed(app, run, told).await {
    Ok(()) => {
      note(app, run, "told", "The room was told.");
      true
    }
    Err(why) => {
      note(app, run, "told", &format!("The room was not told: {why}"));
      false
    }
  }
}

/// The room of a run told at once that a turn was lost for good while the run goes on with an earlier answer,
/// once a run. Its log kind is its own: a `told` line says the room has the run's result.
pub(super) async fn told_lost(app: &App, going: &Going, why: &str) {
  let run = going.run;
  let Some(log) = crate::unread(&format!("research {run}'s log was not read"), app.store.research_log(run))
  else {
    return;
  };
  if log.iter().any(|line| line.kind == STALLED) {
    return;
  }
  let Some(row) = crate::unread(&format!("research {run}'s row was not read"), app.store.research_run(run))
  else {
    return;
  };
  let answered = going.continued.is_some() || row.written.is_some();
  if !row.tells || !answered {
    return;
  }
  match instructed(app, run, &stalled_instruction(&row, why)).await {
    Ok(()) => note(app, run, STALLED, "The room was told a turn did not come back."),
    Err(unsent) => note(app, run, "turn", &format!("The room was not told of the lost turn: {unsent}")),
  }
}

// The instruction sent to the room it names, or to the run's owning account's private room.
async fn instructed(app: &App, run: i64, told: &Value) -> Result<(), String> {
  let _telling = app.stop.tell();
  let mut told = told.clone();
  if told["room"].is_null() {
    let room = match app.store.research_run(run).map(|row| row.owner) {
      Ok(Some(Owner::Account(account))) => app.peers.private_room(account).await,
      Ok(Some(Owner::Unit(unit))) => Err(format!("it names no room, and unit {unit} has none of its own")),
      Ok(None) => Err("it names no room and no owner".to_owned()),
      Err(refusal) => Err(format!("{refusal:?}")),
    };
    told["room"] = json!(room?);
  }
  app.peers.instruct_end(&told).await
}

/// The structure lines a result's blocks open with, which end the block before them.
const BLOCK_OPENERS: [&str; 7] = [
  "VERDICT:",
  "SUMMARY:",
  "SECTION:",
  "UNCONFIRMED:",
  document::UNFINISHED,
  "===ITEM===",
  "SOURCE ",
];

// The block a structure line opens, to the next one, where the result writes it.
fn block(result: &str, opener: &str) -> Option<String> {
  let mut lines = result.lines().skip_while(|line| line.trim() != opener);
  lines.next()?;
  let text: Vec<&str> = lines
    .take_while(|line| !BLOCK_OPENERS.iter().any(|next| line.trim_start().starts_with(next)))
    .collect();
  Some(text.join("\n").trim().to_owned()).filter(|text| !text.is_empty())
}

/// The answer in brief a result gives the room: its verdict, else a summary it still writes, else its title.
pub fn brief_of(result: &str) -> Option<String> {
  block(result, "VERDICT:")
    .or_else(|| block(result, "SUMMARY:"))
    .or_else(|| head_line(result, "TITLE:").map(str::to_owned))
}

/// An instruction for the room, its words said: as a notice of the run's end, for the room the run names, or
/// for none, which `tell` fills with the run's owning account's private room.
fn instruction(run: i64, room: Option<i64>, said: String, summary: String) -> Value {
  json!({
    "room": room.filter(|room| *room != 0),
    "said": { "order": said },
    "sort": "notice",
    "kind": format!("research-ended:{run}"),
    "summary": summary,
    "events": [format!("research-ended:{run}")],
  })
}

/// The instruction of a run that ended without an answer, with the receiver's fixed line saying so at once.
fn failed_instruction(run: i64, room: Option<i64>, said: String, summary: String, why: &str) -> Value {
  let mut body = instruction(run, room, said, summary);
  body["line"] = json!({ "code": "research-failed", "run": run, "why": why });
  body
}

/// The run's log kind of the notice that a turn was lost for good, told once.
const STALLED: &str = "stalled";

/// The notice that a turn of a run did not come back even asked again, the run going on without it.
fn stalled_instruction(row: &ResearchRunRow, why: &str) -> Value {
  let said = format!(
    "The research on {} (\"{}\") met a stall: {why}. Asking again did not bring that step back, so the \
     research goes on with the answer it wrote last.\n\nTell the person who asked, in one line in their \
     language, that a step stalled and the research goes on.",
    row.key,
    row.query.trim()
  );
  let kind = format!("research-stalled:{}", row.id);
  json!({
    "room": row.room_id.filter(|room| *room != 0),
    "said": { "order": said },
    "sort": "notice",
    "kind": kind,
    "summary": format!("A step of the research {} stalled", row.id),
    "events": [kind],
  })
}

/// The run's log kind of the notice that its narration keeps failing, told once.
pub const UNHEARD: &str = "unheard";

/// The notice that a run's document has no narration yet and the daemon goes on trying, for the room the run
/// names or its owning account's private room.
fn unheard_instruction(run: i64, room: Option<i64>, said: String) -> Value {
  let kind = format!("research-unheard:{run}");
  json!({
    "room": room.filter(|room| *room != 0),
    "said": { "order": said },
    "sort": "notice",
    "kind": kind,
    "summary": format!("The research {run}'s narration is not made"),
    "events": [kind],
  })
}

/// An answered run whose document was filed: the answer in brief and the one link, with the shape the chat
/// agent answers in.
pub fn linked_instruction(run: i64, ask: &ResearchRunAsk, brief: &str, link: &str) -> Value {
  let said = format!(
    "The research on {} answered \"{}\". The answer in brief:\n\n{brief}\n\nIts document, with the grounds and \
     the sources: {link}\n\nTell the person who asked the answer in one or two short lines, in their language and your own \
     voice, saying what was found and never how, then this one link on a line of its own. Put no grounds, \
     sources or document text in the chat: they stand in the document.",
    ask.key,
    ask.query.trim()
  );
  instruction(run, ask.room_id, said, format!("The research {run} ended"))
}

/// A run whose result could not be filed, told whole, or a run that ended with no answer.
pub fn whole_instruction(
  run: i64,
  ask: &ResearchRunAsk,
  model: &str,
  result: &Result<String, String>,
) -> Value {
  let said = match result {
    Ok(text) => format!(
      "The research on {} ({model}) answered: \"{}\".\n\nIts result, as the run wrote it:\n\n{text}\n\nTell the \
       person who asked this result in their language, whole, keeping every figure, source and address as it stands.",
      ask.key,
      ask.query.trim()
    ),
    Err(why) => format!(
      "The research on {} (\"{}\") ended with no answer: {why}\n\nTell the person who asked what it could not do, and what \
       was tried.",
      ask.key,
      ask.query.trim()
    ),
  };
  let summary = format!("The research {run} ended");
  match result {
    Ok(_) => instruction(run, ask.room_id, said, summary),
    Err(why) => failed_instruction(run, ask.room_id, said, summary, why),
  }
}

/// A cut run: what it had written, handed back as unfinished, or one line saying the work was cut off.
pub fn cut_instruction(row: &ResearchRunRow, why: &str) -> Value {
  let asked = Some(row.query.trim())
    .filter(|q| !q.is_empty())
    .map(|q| format!(" (\"{q}\")"))
    .unwrap_or_default();
  let said = match row.written.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
    Some(text) => format!(
      "The research on {}{asked} was cut off before it finished: {why}. What it had written:\n\n{text}\n\nHand the \
       person who asked what it had written, in their language, saying it is unfinished.",
      row.key
    ),
    None => format!(
      "The research on {}{asked} was cut off before it wrote anything: {why}.\n\nTell the person who asked in one line that the work \
       was cut off.",
      row.key
    ),
  };
  failed_instruction(row.id, row.room_id, said, format!("The research {} was cut", row.id), why)
}
