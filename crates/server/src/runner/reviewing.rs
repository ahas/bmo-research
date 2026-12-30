//! A result's narration, review and page check.

use super::*;

/// A narration turn's text as the script: a `LISTEN:` line it wrote itself dropped, its edges trimmed.
pub fn narration_script(text: &str) -> String {
  let lines: Vec<&str> = text.lines().filter(|line| line.trim() != "LISTEN:").collect();
  lines.join("\n").trim().to_owned()
}

/// A run's result with its narration (`docs/runner.md`, 「The narration」): where it carries no `LISTEN:`
/// script, a session of the standing `writer` names is asked one more turn for the narration alone, and its
/// text set after the result as the script and kept as what the run wrote. A result that has its script, or a
/// turn that writes none, leaves the result as it stands.
pub(super) async fn narrated(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  writer: &Seating,
  result: String,
) -> String {
  let run = going.run;
  let language = document::run_language(going.ask.language.as_deref(), &going.ask.query);
  let drawn = document::draw(&result, words::search_document(language));
  if drawn.narration.is_some() || app.peers.lacks(SPEECH).await {
    return result;
  }
  // The narration is the document writer's own work, and the review's session stood on the seat before it.
  if let Err(why) = seated(app, going, sitting, writer, "agency started no session for the narration").await
  {
    note(app, run, "narration", &format!("The narration's session did not start: {why}"));
  }
  let prompt = match narration_prompt(going.task(), &result) {
    Ok(prompt) => prompt,
    Err(why) => {
      note(app, run, "narration", &format!("The narration was not asked: {why}"));
      return result;
    }
  };
  let name = format!("research-{run}-narration");
  // A script alone is not the run's result: what the ledger keeps is set below, the script after the document.
  let script = match turn(app, going, sitting, &name, &prompt, Kept::Named).await {
    Ok(text) => narration_script(&text),
    Err(why) => {
      note(app, run, "narration", &format!("The narration did not come: {why}"));
      return result;
    }
  };
  let whole = if script.is_empty() {
    note(app, run, "narration", "The narration turn wrote no script.");
    result
  } else {
    note(app, run, "narration", "The narration was asked apart and came back.");
    format!("{}\n\nLISTEN:\n{script}\n", result.trim_end())
  };
  keep_written(app, run, "result", &whole);
  whole
}

/// A run's document reviewed (`docs/runner.md`, 「The review」): the review goes out as the run's own seat, in
/// a session of its own, whose answer is `PASS` or the faults that send the document back. Each finding sends
/// the whole document to a session of the run's own standing for a whole rewrite, at most `[review]` `sends`
/// times; once those are spent the run ends with the faults its review still names, and nothing is filed. A
/// room's run whose review or rewrite does not finish files the document as it stands (「A step left
/// unfinished」). A references run is read by the drawing service and reviewed by no one. Answers the document to
/// file, or why there is none.
pub(super) async fn reviewed(
  app: &App,
  going: &Going,
  road: &Road,
  sitting: &mut Sitting,
  writer: &Seating,
  result: String,
) -> Result<String, String> {
  if going.reference.is_some() {
    return Ok(result);
  }
  let (run, sends) = (going.run, words::runner().review.sends);
  let asked_by = sitting.seat.as_ref().and_then(|seat| seat.asked_by.clone());
  let seat = match app.peers.role(&going.role, said(&going.ask.asked_by)).await {
    Ok(held) => match reviewer(&held, asked_by) {
      Reviewer::Road(seat) => Some(seat),
      Reviewer::Own => None,
      Reviewer::Rests(why) => {
        note(app, run, "review", &format!("The document is filed unreviewed: {why}"));
        return Ok(result);
      }
    },
    Err(fault) => {
      let why = format!("agency's role {} was not read for the review: {fault}", going.role);
      note(app, run, "review", &format!("The review goes out on the run's own seat: {why}"));
      None
    }
  };
  let mut reader = Seating::review(app, going, road, seat);
  let mut document = result;
  let mut ask = 0;
  loop {
    ask += 1;
    let name = format!("research-{run}-review-{ask}");
    let prompt = review_prompt(going.task(), &document);
    let answer = match review_asked(app, going, sitting, &mut reader, &name, &prompt).await {
      Ok(answer) => answer,
      Err(why) => return left_as_it_stands(app, going, ("review", Step::Review), why, document),
    };
    let mut found = match review::read(&answer) {
      review::Answer::Pass => {
        note(app, run, "review", &format!("The review passed the document, on its ask {ask}."));
        Vec::new()
      }
      review::Answer::Unread => {
        note(app, run, "review", "The review wrote neither PASS nor a finding, so it names no fault.");
        Vec::new()
      }
      review::Answer::Findings(found) => found,
    };
    let unshown = crate::fill::Reading::read(&document).unshown_sections();
    if ask > sends && !unshown.is_empty() {
      note(
        app,
        run,
        "review",
        &format!(
          "After {sends} rewrites these sections still show no picture and say nowhere where one was looked \
           for, which holds the document back no further: {}.",
          unshown.iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(", ")
        ),
      );
    } else {
      found.extend(unshown_findings(&unshown));
    }
    let lacking = going.lacking(&document);
    let language = document::run_language(going.ask.language.as_deref(), &going.ask.query);
    if ask > sends && !lacking.is_empty() {
      let named: Vec<String> = lacking
        .iter()
        .map(|node| mindmap::node_label(&node.key, mindmap::node_name(node, language)))
        .collect();
      note(
        app,
        run,
        "review",
        &format!(
          "After {sends} rewrites these nodes of the map still stand in no section, which holds the document \
           back no further: {}.",
          named.join(", ")
        ),
      );
    } else {
      found.extend(node_findings(&lacking, language));
    }
    if found.is_empty() {
      return Ok(document);
    }
    let said = review::list(&found);
    if ask > sends {
      let left: String = said.chars().take(1500).collect();
      if review::any_fatal(&found) {
        return Err(format!("the review still names faults after {sends} rewrites: {left}"));
      }
      return statements_settled(app, going, sitting, writer, &found, document).await;
    }
    note(app, run, "review", &format!("The review sent the document back, {said}"));
    let name = format!("research-{run}-rewrite-{ask}");
    let prompt = rewrite_prompt(&said, going.task(), &document);
    let what = "agency started no session for the rewrite";
    let rewritten = match written_again(app, going, sitting, writer, (what, &name), &prompt).await {
      Ok(rewritten) => rewritten,
      Err(why) => {
        let step = Step::Rewrite(faults_of(&found));
        return left_as_it_stands(app, going, ("rewrite", step), why, document);
      }
    };
    document = whole(app, going, sitting, rewritten, Some(&ask.to_string())).await;
    keep_written(app, run, "rewritten result", &document);
  }
}

/// The review turn `name`, in a session of the reader's standing. A room's run whose turn on the review's road
/// does not come back asks it once more on the run's own seat, where the reader then stays.
async fn review_asked(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  reader: &mut Seating,
  name: &str,
  prompt: &str,
) -> Result<String, String> {
  let what = "agency started no session for the review";
  seated(app, going, sitting, reader, what).await?;
  match turn(app, going, sitting, name, prompt, Kept::Named).await {
    Err(why) if going.filing == Filing::Room && !app.stop.asked() && reader.leave_own_seat(sitting) => {
      note(
        app,
        going.run,
        "review",
        &format!("The review on its picked road failed, so it goes out on the run's own seat: {why}"),
      );
      seated(app, going, sitting, reader, what).await?;
      turn(app, going, sitting, &format!("{name}-own"), prompt, Kept::Named).await
    }
    answered => answered,
  }
}

/// The turn `name` that writes the document again, in a session of the writer's standing; `what` says of a
/// session agency did not start.
async fn written_again(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  writer: &Seating,
  (what, name): (&str, &str),
  prompt: &str,
) -> Result<String, String> {
  seated(app, going, sitting, writer, what).await?;
  turn(app, going, sitting, name, prompt, Kept::Result).await
}

/// What a step of the review that did not finish comes to: a room's run files the document as it stands, the
/// step kept for the document to say, and any other run, or one this unit's stop cut, ends with why.
fn left_as_it_stands(
  app: &App,
  going: &Going,
  (named, step): (&str, Step),
  why: String,
  document: String,
) -> Result<String, String> {
  if going.filing != Filing::Room || app.stop.asked() {
    return Err(why);
  }
  note(
    app,
    going.run,
    "review",
    &format!("The {named} did not finish, so the document is filed as it stands: {why}"),
  );
  going.leave(step);
  Ok(document)
}

/// The faults of the findings, each as its line wrote it.
fn faults_of(findings: &[review::Finding]) -> Vec<String> {
  findings.iter().map(|finding| finding.fault.clone()).collect()
}

/// The orders a fill is given for what it is asked: the section order where a section is to be shown, the
/// product order where a product's cells, link or pictures are asked for, the node order where a node of the
/// map stands in no section.
pub(super) fn fill_orders(ask: &words::FillAsk, asked: &[crate::fill::Gap]) -> String {
  let sections = asked.iter().any(|gap| gap.is_section()).then_some(ask.section.as_str());
  let products = asked
    .iter()
    .any(|gap| !gap.is_section() && !gap.is_node())
    .then_some(ask.product.as_str());
  let nodes = asked.iter().any(|gap| gap.is_node()).then_some(ask.node.as_str());
  [sections, products, nodes].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// The faults the runner names for the nodes of the map a document lacks, each named as `language` names it.
fn node_findings(nodes: &[&PresetNode], language: &str) -> Vec<review::Finding> {
  let ask = &words::runner().review;
  nodes
    .iter()
    .map(|node| {
      let node = mindmap::node_label(&node.key, mindmap::node_name(node, language));
      review::Finding {
        fault: fill(&ask.node_missing, &[("node", &node)]),
        detail: format!("WHY: {}", ask.node_missing_why),
        fatal: false,
      }
    })
    .collect()
}

/// The faults the runner names of its own beside the review's (`docs/runner.md`, 「The review」): each section
/// of the document that shows no picture and says nowhere where one was looked for.
fn unshown_findings(sections: &[String]) -> Vec<review::Finding> {
  let ask = &words::runner().review;
  sections
    .iter()
    .map(|name| review::Finding {
      fault: fill(&ask.unshown, &[("section", &format!("{name:?}"))]),
      detail: format!("WHY: {}", ask.unshown_why),
      fatal: false,
    })
    .collect()
}

/// A document whose last allowed review still names faults of single statements alone, and none that leaves
/// it worth nothing (`docs/runner.md`, 「The review」): its writer is asked once, searching nothing more, to
/// take each named statement out or move it into the unconfirmed part, and that answer is filed, the log
/// saying what was settled so. A settle that does not finish files a room's document as it stands and ends any
/// other run with the faults still named.
async fn statements_settled(
  app: &App,
  going: &Going,
  sitting: &mut Sitting,
  writer: &Seating,
  found: &[review::Finding],
  document: String,
) -> Result<String, String> {
  let (run, sends) = (going.run, words::runner().review.sends);
  let (said, faults) = (review::list(found), found.len());
  let question = fill(&words::runner().review.settle, &[("findings", &said)]);
  let prompt = format!(
    "{question}\n\n## The task it was asked with\n\n{}\n\n## The document\n\n{document}",
    going.task()
  );
  let name = format!("research-{run}-settle");
  let what = "agency started no session for the settle";
  let answer = match written_again(app, going, sitting, writer, (what, &name), &prompt).await {
    Ok(answer) => answer,
    Err(why) => {
      let left: String = said.chars().take(1500).collect();
      let why = format!("the review still names faults after {sends} rewrites: {left} ({why})");
      let step = Step::Rewrite(faults_of(found));
      return left_as_it_stands(app, going, ("settle", step), why, document);
    }
  };
  let document = whole(app, going, sitting, answer, Some("settled")).await;
  keep_written(app, run, "settled result", &document);
  note(
    app,
    run,
    "review",
    &format!(
      "The review still named {faults} {} of single statements after {sends} rewrites and none that leaves \
       the document worth nothing, so the statements named were taken out or moved to the unconfirmed part \
       and the document is filed: {said}",
      if faults == 1 { "fault" } else { "faults" }
    ),
  );
  Ok(document)
}

/// One check of a run's finished page (`docs/runner.md`, 「The page check」): asked apart with `prompt` under
/// the check's instructions, each ask under a count of its own: a check asked again never runs under a name an
/// earlier ask's stop still stands over.
pub async fn check(app: &App, run: i64, prompt: &str) -> Result<String, String> {
  let system = check_instructions()?;
  let ask = app
    .store
    .count_check_ask(run)
    .map_err(|why| format!("the page check's ask was not counted: {why}"))?;
  ask_apart(app, run, &system, ("page check", &format!("research-{run}-check-{ask}")), prompt).await
}

/// A run's missing narration asked apart (`docs/runner.md`, 「The narration」): a session under the narration's
/// rulebook section is asked the narration alone, on try `tries` of the narration, and its script set after the
/// result's `LISTEN:` and kept as what the run wrote. Answers the result with its script, or why none came.
pub async fn narrate_apart(app: &App, run: i64, tries: i64) -> Result<String, String> {
  let row = app.store.research_run(run).map_err(|why| why.to_string())?;
  let Some(written) = row.written.clone().filter(|text| !text.trim().is_empty()) else {
    return Err("the run's result is not kept".to_owned());
  };
  let ask = &words::runner().narration;
  let rule = rulebook_sections(&ask.rulebook, std::slice::from_ref(&ask.section))?;
  let system = format!("{rule}\n\n{}", guard());
  let prompt = narration_prompt(&row.query, &written)?;
  let name = format!("research-{run}-narration-{tries}");
  let text = ask_apart(app, run, &system, ("narration", &name), &prompt).await?;
  let script = narration_script(&text);
  if script.is_empty() {
    return Err(format!("the turn {name} wrote no script"));
  }
  let whole = format!("{}\n\nLISTEN:\n{script}\n", written.trim_end());
  app.store.keep_research_written(run, &whole)?;
  Ok(whole)
}

/// One turn asked in a session of its own: a session of the run's role on the run's road, started as the seat
/// that road gives and held under the run, the turn `name` asked with `prompt` and waited on until it ends, the
/// session then ended. Where no road of the role can carry it now it is not asked. Answers what the turn
/// wrote, or why it wrote nothing; `what` names the ask in the reasons.
async fn ask_apart(
  app: &App,
  run: i64,
  system: &str,
  (what, name): (&str, &str),
  prompt: &str,
) -> Result<String, String> {
  let row = app.store.research_run(run).map_err(|why| why.to_string())?;
  let line = LINE;
  let role = app.settings.runner.role();
  let named = (!row.provider.is_empty() && !row.model.is_empty())
    .then_some((row.provider.as_str(), row.model.as_str()));
  let held = app
    .peers
    .role(role, row.asked_by.as_deref())
    .await
    .map_err(|fault| format!("agency's role {role} was not read for the {what}: {fault}"))?;
  let mut session: Option<String> = None;
  let answered = async {
    for seat in seats(&held, named) {
      let start = Start {
        line,
        role,
        seat: &seat,
        system,
        record: &row.record,
        capabilities: &[],
        demand: None,
      };
      match start_session(app, run, &start).await {
        Ok(started) => {
          session = Some(started);
          break;
        }
        // The road cannot carry the ask now: the next seat of it is asked in its place.
        Err(fault) if fault.closed => continue,
        Err(fault) => return Err(format!("agency started no session for the {what}: {fault}")),
      }
    }
    let started = session.clone().ok_or_else(|| format!("no road of the role can carry the {what} now"))?;
    let title = format!("{line} research {run} {what}");
    let body = turn_body(
      prompt,
      &Turn {
        name,
        title: &title,
        chat: 0,
      },
    );
    let turned = sent_turn(app, run, &started, &body, None).await;
    let _ = app.store.keep_research_turn(run, name, None);
    let turned = turned.map_err(|fault| format!("the turn {name} did not come back: {fault}"))?;
    let text = written(&turned);
    if text.trim().is_empty() {
      return Err(wrote_nothing(name, &turned));
    }
    Ok(text)
  }
  .await;
  if let Some(session) = &session {
    end_session(app, run, session).await;
  }
  answered
}
