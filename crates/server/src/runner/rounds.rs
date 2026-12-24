//! A run's rounds.

use super::*;

/// The node passes (`docs/runner.md`, 「The node passes」): each node of the run's map dug into by a turn of its
/// own before the rounds, all in one session with the passes' page budget, every answer the whole result again.
/// A continuing run digs what the passes before added and left first, and once a round was answered only that.
/// A pass that does not answer, or whose answer lost every section, leaves the result standing and ends them.
/// Answers the result.
pub(super) async fn node_passes(
  app: &App,
  going: &Going,
  writer: &Seating,
  sitting: &mut Sitting,
  first: String,
) -> String {
  let Some(held) = going.map() else {
    return first;
  };
  if crate::fill::studies(&first) {
    return first;
  }
  let run = going.run;
  let words = &words::runner().nodes;
  let most = held.map.nodes.len() * words.per_node;
  let preset: Vec<String> = held.map.nodes.iter().map(|node| node.key.clone()).collect();
  let keys = |result: &str| -> Vec<String> {
    mindmap::read(result).nodes.into_iter().map(|node| node.key).collect()
  };
  let stood = keys(&first);
  let earlier = going.continued.as_ref();
  let rounded = earlier.is_some_and(|earlier| earlier.round > 0);
  let mut dug = earlier.map(|earlier| earlier.dug.clone()).unwrap_or_default();
  let mut left = earlier.map(|earlier| earlier.added.clone()).unwrap_or_default();
  left.retain(|key| stood.contains(key));
  let digging = writer.bounded().paged(words.pages);
  let language = document::run_language(going.ask.language.as_deref(), &going.ask.query);
  let mut last = first;
  for pass in 1.. {
    let standing = keys(&last);
    let (required, added) = match rounded {
      true => (Vec::new(), Vec::new()),
      false => (preset.clone(), standing.iter().filter(|key| !stood.contains(key)).cloned().collect()),
    };
    let Some(key) = node_order(&left, &required, &added, &dug, most).into_iter().next() else {
      break;
    };
    if let Err(why) =
      seated(app, going, sitting, &digging, "agency started no session for the passes").await
    {
      note(app, run, "node", &format!("The node passes' session did not start: {why}"));
      going.leave(Step::Nodes);
      break;
    }
    let (node, holds) = match held.map.nodes.iter().find(|node| node.key == key) {
      Some(node) => (mindmap::node_label(&key, mindmap::node_name(node, language)), node.holds.as_str()),
      None => (format!("{key:?}"), words.added.as_str()),
    };
    let question = fill(
      &words.question,
      &[("node", &node), ("holds", holds), ("pages", &words.pages.to_string())],
    );
    let prompt = round_prompt(&question, going.task(), &last);
    let name = format!("research-{run}-node-{pass}");
    let answer = match turn(app, going, sitting, &name, &prompt, Kept::Named).await {
      Ok(answer) => answer,
      Err(why) => {
        note(app, run, "node", &format!("The pass over {node} did not answer: {why}"));
        going.leave(Step::Nodes);
        break;
      }
    };
    let answered = keys(&answer);
    if !standing.is_empty() && answered.is_empty() {
      note(
        app,
        run,
        "node",
        &format!("The pass over {node} answered with no sections, so the result before it stands."),
      );
      break;
    }
    last = answer;
    if let Err(why) = app.store.keep_research_written(run, &last) {
      eprintln!("bmo-research: research {run}'s dug result was not kept: {why}");
    }
    let _ = app.store.keep_round_answered(run, &format!("{PASS_OF}{key}"));
    for new in answered.iter().filter(|new| !standing.contains(new) && !preset.contains(new)) {
      let _ = app.store.keep_round_answered(run, &format!("{ADDED}{new}"));
    }
    note(app, run, "node", &format!("The pass over {node} answered."));
    dug.push(key);
  }
  last
}

/// The key's rounds after the first answer, in a session of their own started as the run's seat, the session
/// before it then ended, each asked in turn to the last; a round that does not answer leaves the last answer
/// standing. The fill and a result asked again whole go out on the same standing, which the run keeps until the
/// review starts a session of its own. Answers the run's result, or why the run ends without one.
pub(super) async fn rounds(
  app: &App,
  going: &Going,
  writer: &Seating,
  process: &Rounds,
  first: String,
  sitting: &mut Sitting,
) -> Result<String, String> {
  let run = going.run;
  let runner = words::runner();
  let rounds = writer.bounded();
  match seated(app, going, sitting, &rounds, "agency started no session for the rounds").await {
    Ok(_) => {}
    Err(why) => {
      note(
        app,
        run,
        "round",
        &format!("The rounds' session did not start, so the first answer stands: {why}"),
      );
      going.leave(Step::Rounds);
      return Ok(first);
    }
  }
  let mut last = first;
  let mut asking = going.continued.as_ref().map_or(0, |earlier| earlier.round);
  while asking < process.rounds.len() {
    let name = process.rounds[asking].as_str();
    let Some(question) = runner.questions.get(name) else {
      asking += 1;
      continue;
    };
    let prompt = round_prompt(question, going.task(), &last);
    match turn(app, going, sitting, &format!("research-{run}-{name}"), &prompt, Kept::Result).await {
      Ok(answer) => {
        note(app, run, "round", &format!("The round {name} answered."));
        let _ = app.store.keep_round_answered(run, name);
        last = answer;
      }
      Err(why) => {
        note(app, run, "round", &format!("The round {name} did not answer: {why}"));
        going.leave(Step::Rounds);
        break;
      }
    }
    if name == FINAL {
      break;
    }
    asking += 1;
  }
  let last = if going.reference.is_some() {
    last
  } else {
    filled(app, going, &rounds, sitting, last).await
  };
  let last = whole(app, going, sitting, last).await;
  if going.reference.is_some() {
    return Ok(reference_whole(app, going, sitting, last).await);
  }
  Ok(last)
}

/// A search's result checked for what it left unfilled (`docs/runner.md`, 「The fill」) and, once the rounds
/// are done, said for the run's log how its sections and its products stand as to being seen.
async fn filled(
  app: &App,
  going: &Going,
  rounds: &Seating,
  sitting: &mut Sitting,
  result: String,
) -> String {
  let run = going.run;
  let best = fill_rounds(app, going, rounds, sitting, result).await;
  let reading = crate::fill::Reading::read(&best);
  if reading.holds_sections() {
    note(app, run, "fill", &sections_said(&reading));
  }
  if reading.holds_entries() {
    note(app, run, "fill", &pictures_said(&reading.pictures()));
  }
  best
}

/// How the sections of the result that stands are shown, said for the run's log: how many carry a picture
/// or say where one was looked for, and which carry neither (`docs/runner.md`, 「The fill」).
fn sections_said(reading: &crate::fill::Reading) -> String {
  let unshown = reading.unshown_sections();
  let count = reading.section_count();
  let mut said = format!(
    "{} of the result's {} {} a picture or say where one was looked for",
    count - unshown.len(),
    count,
    if count == 1 { "section shows" } else { "sections show" }
  );
  match unshown.is_empty() {
    true => said.push('.'),
    false => said.push_str(&format!(
      "; {} {} neither: {}.",
      unshown.len(),
      if unshown.len() == 1 { "carries" } else { "carry" },
      unshown.iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(", ")
    )),
  }
  said
}

/// The fill's rounds: where the result lacks a node of the run's map, leaves a section with no picture, whatever
/// reason it states, or carries product entries and leaves cells `unchecked`, rows without their product's page or
/// products with no picture of their own, a session of its own started as the run's seat, with the fill's page
/// budget and the rulebook reader, is asked to fill them. What its answer filled is read off the list it was
/// asked, and the answer stands while it fills at least one of them; it is then asked again, of what that answer
/// itself leaves, at most the fill's rounds.
async fn fill_rounds(
  app: &App,
  going: &Going,
  rounds: &Seating,
  sitting: &mut Sitting,
  result: String,
) -> String {
  let run = going.run;
  let ask = &words::runner().fill;
  let mut best = result;
  let mut before = going.reading(&best);
  let mut asked = before.gaps().to_vec();
  if asked.is_empty() {
    return best;
  }
  let filler = rounds.paged(ask.pages);
  for times in 1..=ask.rounds {
    note(
      app,
      run,
      "fill",
      &format!(
        "The result leaves {} unfilled, so it is asked to fill them: {}.",
        asked.len(),
        crate::fill::Reading::said(&asked)
      ),
    );
    if let Err(why) = seated(app, going, sitting, &filler, "agency started no session for the fill").await {
      note(
        app,
        run,
        "fill",
        &format!("The fill's session did not start, so the result stands: {why}"),
      );
      going.leave(Step::Fill);
      break;
    }
    let question = fill(
      &ask.question,
      &[("gaps", &crate::fill::Reading::said(&asked)), ("orders", &fill_orders(ask, &asked))],
    );
    let prompt = round_prompt(&question, going.task(), &best);
    let answer = match turn(
      app,
      going,
      sitting,
      &format!("research-{run}-fill-{times}"),
      &prompt,
      Kept::Named,
    )
    .await
    {
      Ok(answer) => answer,
      Err(why) => {
        note(app, run, "fill", &format!("The fill did not answer, so the result stands: {why}"));
        going.leave(Step::Fill);
        break;
      }
    };
    let reading = going.reading(&answer);
    let lost = match (
      before.holds_entries() && !reading.holds_entries(),
      before.holds_sections() && !reading.holds_sections(),
    ) {
      (true, _) => Some("no product entries"),
      (false, true) => Some("no sections"),
      (false, false) => None,
    };
    if let Some(lost) = lost {
      note(
        app,
        run,
        "fill",
        &format!("The fill's answer carries {lost}, so it is no result and the one before it stands."),
      );
      break;
    }
    let judged = reading.judged(&asked);
    note(app, run, "fill", &fill_said(&judged, asked.len()));
    if !judged.improved() {
      break;
    }
    best = answer;
    if let Err(why) = app.store.keep_research_written(run, &best) {
      eprintln!("bmo-research: research {run}'s filled result was not kept: {why}");
    }
    asked = reading.gaps().to_vec();
    before = reading;
    if asked.is_empty() {
      note(app, run, "fill", "The fill left nothing unfilled.");
      return best;
    }
  }
  if !asked.is_empty() {
    note(
      app,
      run,
      "fill",
      &format!("What stays unfilled: {}.", crate::fill::Reading::said(&asked)),
    );
  }
  best
}

/// What one fill round came to, said for the run's log: the answer against the list it was asked, with what
/// it left out and what it leaves that it was never asked about (`docs/runner.md`, 「The fill」).
fn fill_said(judged: &crate::fill::Judged, asked: usize) -> String {
  let mut said = format!("The fill filled {} of the {} it was asked", judged.filled.len(), asked);

  if judged.unfilled.is_empty() {
    said.push('.');
  } else {
    said.push_str(&format!(
      "; {} of them {} unfilled: {}.",
      judged.unfilled.len(),
      if judged.unfilled.len() == 1 { "stands" } else { "stand" },
      crate::fill::Reading::said(&judged.unfilled)
    ));
  }

  let pictures = |gaps: &[crate::fill::Gap]| gaps.iter().filter(|gap| gap.is_picture()).count();
  let asked_pictures = pictures(&judged.filled) + pictures(&judged.unfilled) + pictures(&judged.left_out);
  if asked_pictures > 0 {
    said.push_str(&format!(
      " Its answer filled {} of the {} product {} it was asked for, leaving {} without one",
      pictures(&judged.filled),
      asked_pictures,
      if asked_pictures == 1 { "picture" } else { "pictures" },
      pictures(&judged.unfilled) + pictures(&judged.left_out)
    ));
    let reasoned = judged.unfilled.iter().filter(|gap| gap.is_reasoned_picture()).count();
    match reasoned {
      0 => said.push('.'),
      _ => said.push_str(&format!(", {reasoned} of them stating only why none could be found.")),
    }
  }

  let sections = |gaps: &[crate::fill::Gap]| gaps.iter().filter(|gap| gap.is_section()).count();
  let asked_sections = sections(&judged.filled) + sections(&judged.unfilled) + sections(&judged.left_out);
  if asked_sections > 0 {
    said.push_str(&format!(
      " Its answer showed {} of the {} {} it was asked to show.",
      sections(&judged.filled),
      asked_sections,
      if asked_sections == 1 { "section" } else { "sections" },
    ));
  }

  if !judged.left_out.is_empty() {
    let mut subjects: Vec<&str> = Vec::new();
    for gap in &judged.left_out {
      if !subjects.contains(&gap.subject.as_str()) {
        subjects.push(&gap.subject);
      }
    }
    said.push_str(&format!(
      " Its answer carries none of the {} it was asked about: {}.",
      subjects.len(),
      subjects.iter().map(|subject| format!("{subject:?}")).collect::<Vec<_>>().join(", ")
    ));
  }

  if !judged.added.is_empty() {
    said.push_str(&format!(
      " Its answer leaves {} it was not asked about: {}.",
      judged.added.len(),
      crate::fill::Reading::said(&judged.added)
    ));
  }

  if !judged.improved() {
    said.push_str(" It filled nothing of what it was asked, so the answer before it stands.");
  }

  said
}

/// How the products of the result that stands are given to be seen, said for the run's log: how many carry a
/// picture of their own, and which of the rest say why none could be found (`docs/runner.md`, 「The fill」).
fn pictures_said(pictures: &crate::fill::Pictures) -> String {
  let named = |products: &[String]| {
    products.iter().map(|product| format!("{product:?}")).collect::<Vec<_>>().join(", ")
  };

  let mut said = format!(
    "The result gives a picture to {} of its {} {}, leaving {} without one.",
    pictures.with,
    pictures.products,
    if pictures.products == 1 { "product" } else { "products" },
    pictures.left()
  );

  if !pictures.reasoned.is_empty() {
    said.push_str(&format!(
      " {} {} only why none could be found: {}.",
      pictures.reasoned.len(),
      if pictures.reasoned.len() == 1 { "states" } else { "state" },
      named(&pictures.reasoned)
    ));
  }
  if !pictures.without.is_empty() {
    said.push_str(&format!(
      " {} {} neither a picture nor a reason: {}.",
      pictures.without.len(),
      if pictures.without.len() == 1 { "carries" } else { "carry" },
      named(&pictures.without)
    ));
  }

  said
}

/// A references run's result held to the dossier's shape: where its last fenced block is not the JSON the
/// drawing service reads, `session` is asked once for the whole dossier, its problems set in, and that turn's
/// text is the result judged. A turn that writes nothing leaves the result as it stands, and the filing
/// judges it then.
async fn reference_whole(app: &App, going: &Going, sitting: &mut Sitting, result: String) -> String {
  let run = going.run;
  let Some(reference) = &going.reference else {
    return result;
  };
  let Err(problems) = references::dossier(&result, reference, now_ms()) else {
    return result;
  };
  note(
    app,
    run,
    "whole",
    &format!("The dossier is not whole, so it is asked again whole: {problems}."),
  );
  let question = fill(&words::runner().references.whole, &[("problems", &problems)]);
  let prompt = round_prompt(&question, going.task(), &result);
  let name = format!("research-{run}-whole");
  match turn(app, going, sitting, &name, &prompt, Kept::Result).await {
    Ok(text) => {
      note(app, run, "whole", "The whole dossier was asked again and came back.");
      text
    }
    Err(why) => {
      note(app, run, "whole", &format!("The whole dossier did not come: {why}"));
      result
    }
  }
}
