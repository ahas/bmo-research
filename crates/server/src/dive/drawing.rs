//! A deep dive's page: its sounds, its drawing, its check and fixes, and its finish.

use super::*;

/// The file a narration's sound is kept under beside its page.
pub fn sound_name(code: &str) -> String {
  format!("narration-{code}.ogg")
}

/// The file a narration's sound the page check had made again is kept under. The archive keeps one file under
/// each name and a page's listen band names this one, so the name is fixed.
pub fn checked_sound_name(code: &str) -> String {
  format!("narration-reviewed-{code}.ogg")
}

/// The file the page's narration in `code` is kept under now: the check's where it had it made again.
fn sound_of(check: Option<&PageCheck>, code: &str) -> String {
  match check.is_some_and(|check| check.remade.iter().any(|had| had == code)) {
    true => checked_sound_name(code),
    false => sound_name(code),
  }
}

/// The key a narration's synthesis is asked under, so the speaking service answers a repeat with the synthesis it
/// holds for it: the page's document and the narration's language, and how often the narration was asked anew
/// where it was.
pub fn synthesis_key(document_id: i64, code: &str, renewed: i64) -> String {
  match renewed {
    0 => format!("research:{document_id}:{code}"),
    n => format!("research:{document_id}:{code}:{n}"),
  }
}

/// A text as the speaking service can speak it: whole where it holds at most `most` characters, else up to the last
/// sentence that ends within them, the last word where no sentence does, or its first `most` characters.
pub fn speakable(text: &str, most: usize) -> &str {
  let text = text.trim();
  if text.chars().count() <= most {
    return text;
  }
  let within = |pieces: &mut dyn Iterator<Item = (usize, &str)>| {
    let mut end = 0;
    let mut count = 0;
    for (at, piece) in pieces {
      count += piece.chars().count();
      if count > most {
        break;
      }
      end = at + piece.len();
    }
    end
  };
  let end = match within(&mut text.split_sentence_bound_indices()) {
    0 => within(&mut text.split_word_bound_indices()),
    end => end,
  };
  let end = match end {
    0 => within(&mut text.char_indices().map(|(at, c)| (at, &text[at..at + c.len_utf8()]))),
    end => end,
  };
  text[..end].trim_end()
}

/// What a narration speaks: its script as written, or the script translated to be spoken, the researched
/// thing's name set in the translator's note, and the words kept once they are had.
pub enum Speech<'a> {
  Written(&'a str),
  Translated { name: &'a str, script: &'a str },
}

/// One narration's sound attached to its document under `name`, which the archive's reader plays: the one the
/// document already keeps, else the sound of the synthesis kept for it, else the speech spoken — as written,
/// or the words kept for it, else the script translated to be spoken and kept, and either cut to what the voice
/// unit speaks, the run's log saying so — its synthesis kept until its sound is attached, so the narration has
/// one synthesis living at a time. A kept synthesis that has failed or is gone is set aside and another asked;
/// the one followed is followed however long it waits, the run's log saying what on whenever that changes, and
/// attached under `role`, `head` for the sound heard at the document's head. The archive is called for
/// `owner`, the run's, and the synthesis names `asked_by`, the supervisor whose turn asked the run, where
/// one did. Answers whether the sound is attached: not where nothing fills the speech slot.
pub async fn narration(
  app: &App,
  owner: Owner,
  (run, document_id): (i64, i64),
  (code, speech): (&str, Speech<'_>),
  name: &str,
  role: Option<&str>,
  asked_by: Option<&str>,
) -> Result<bool, String> {
  if app.peers.attached(owner, document_id, name).await? {
    let _ = app.store.forget_synthesis(document_id, code);
    return Ok(true);
  }
  if app.peers.lacks(SPEECH).await {
    return Ok(false);
  }
  let mut kept = app.store.synthesis(document_id, code)?;
  if let Some((id, _)) = kept
    && matches!(app.peers.read_synthesis(id).await, Ok(Synthesis::Failed | Synthesis::Gone))
  {
    app.store.forget_synthesis(document_id, code)?;
    app.store.renew_narration(document_id, code)?;
    kept = None;
  }
  let (id, size) = match kept {
    Some(kept) => kept,
    None => {
      let text = match speech {
        Speech::Written(script) => script.to_string(),
        Speech::Translated { name, script } => match app.store.page_text(document_id, KOREAN_WORDS)? {
          Some(words) => words,
          None => {
            let words = translation::narration(app, name, script).await?;
            let _ = app.store.keep_page_text(document_id, KOREAN_WORDS, &words);
            words
          }
        },
      };
      let spoken = speakable(&text, VOICE_MOST_CHARACTERS);
      let (whole, kept) = (text.trim().chars().count(), spoken.chars().count());
      if kept < whole {
        let said = format!(
          "The {code} narration holds {whole} characters, more than the voice speaks, so the first {kept} \
           are spoken."
        );
        let _ = app.store.log_research(run, "narration", &said);
      }
      let key = synthesis_key(document_id, code, app.store.narration_renewed(document_id, code)?);
      let (id, instead) = app.peers.ask_synthesis(spoken, code, &key, asked_by).await?;
      if let Some(instead) = instead {
        let said = format!("The {code} narration is spoken in a voice that is served now: {instead}.");
        let _ = app.store.log_research(run, "narration", &said);
      }
      app.store.keep_synthesis(document_id, code, id, kept as i64)?;
      (id, kept as i64)
    }
  };
  let ended = app
    .peers
    .follow_synthesis(id, |on| {
      let said = format!("The {code} narration waits for the voice: {on}");
      let _ = app.store.log_research(run, "narration", &said);
    })
    .await?;
  if ended == Synthesis::Absent {
    return Ok(false);
  }
  if ended != Synthesis::Done {
    app.store.forget_synthesis(document_id, code)?;
    app.store.renew_narration(document_id, code)?;
    let how = if ended == Synthesis::Gone { "is gone" } else { "failed" };
    return Err(format!("the speaking service's synthesis {id} of {size} characters {how}"));
  }
  let (bytes, media_type) = app.peers.synthesis_sound(id).await?;
  app.peers.attach(owner, document_id, name, &media_type, role, &bytes).await?;
  app.store.forget_synthesis(document_id, code)?;
  Ok(true)
}

/// The page's English body: the check's rewrite where it rewrote one, else the run's result drawn as the
/// page holds it.
fn english_body(app: &App, lead: &Item, document_id: i64, source: &Source) -> Result<String, String> {
  Ok(match app.store.page_text(document_id, ENGLISH_BODY)? {
    Some(body) => body,
    None => document::page_body(&source.drawn, &source.title, words::document().opening.of(lead.shape)),
  })
}

/// The page's English script: the check's rewrite where it rewrote it, else the run's result's, or none
/// where the result has none.
fn english_script(app: &App, document_id: i64, source: &Source) -> Result<Option<String>, String> {
  let Some(script) = source.drawn.narration.clone().filter(|script| !script.trim().is_empty()) else {
    return Ok(None);
  };
  Ok(Some(app.store.page_text(document_id, ENGLISH_SCRIPT)?.unwrap_or(script)))
}

/// A page as it is drawn now: its HTML, the title it is set under and its document's labels.
struct Drawing {
  html: String,
  title: String,
  labels: Value,
}

/// The page drawn with the sides it holds, Korean first, its English body `english`, and its listen band
/// referring to each narration attached by the name it is kept under.
fn drawing(
  app: &App,
  lead: &Item,
  (source, english): (&Source, &str),
  rendering: Option<&Rendering>,
  narrations: &[(&str, String)],
  figures: &[Figure],
) -> Result<Drawing, String> {
  let origins = [origin_of(app, lead, LANGUAGES[0])?, origin_of(app, lead, LANGUAGES[1])?];
  let mut sides = Vec::new();
  if let Some(korean) = rendering {
    sides.push(Side {
      code: LANGUAGES[0],
      title: &korean.title,
      description: korean.description.as_deref(),
      origin: origins[0].as_deref(),
      body: &korean.body,
    });
  }
  sides.push(Side {
    code: LANGUAGES[1],
    title: &source.title,
    description: source.drawn.description.as_deref(),
    origin: origins[1].as_deref(),
    body: english,
  });
  let sounds: Vec<Sound<'_>> = LANGUAGES
    .into_iter()
    .filter_map(|code| narrations.iter().find(|(had, _)| *had == code))
    .map(|(code, name)| Sound { code, name })
    .collect();
  let languages: Vec<&str> = sides.iter().map(|side| side.code).collect();
  let labels = page_labels(source, lead, &languages, &lead.pending);
  Ok(Drawing {
    html: page::compose(&sides, &sounds, figures),
    title: sides[0].title.to_owned(),
    labels,
  })
}

/// A page's document's labels: its run's, with the languages the page holds, its lead item's shape as its
/// category, and what it still lacks as `pending`, left out where it lacks nothing (`docs/api.md`, 「The page」).
fn page_labels(source: &Source, lead: &Item, languages: &[&str], pending: &[String]) -> Value {
  let mut labels = source.labels.clone();
  labels["languages"] = languages.join(",").into();
  labels["category"] = lead.shape.as_str().into();
  if !pending.is_empty() {
    labels["pending"] = pending.join(",").into();
  }
  labels
}

/// A page's labels set in the archive alone, as what it lacks changes.
async fn set_labels(app: &App, owner: Owner, document_id: i64, labels: &Value) -> Result<(), String> {
  app
    .peers
    .document_send(
      owner,
      reqwest::Method::PATCH,
      &format!("/documents/{document_id}"),
      &json!({ "labels": labels }),
    )
    .await
    .map(|_| ())
}

/// A page drawn set in the archive.
async fn set_page(app: &App, owner: Owner, document_id: i64, drawn: &Drawing) -> Result<(), String> {
  app
    .peers
    .document_send(
      owner,
      reqwest::Method::PATCH,
      &format!("/documents/{document_id}"),
      &json!({ "title": drawn.title, "html": drawn.html, "labels": drawn.labels }),
    )
    .await
    .map(|_| ())
}

/// The page drawn again with the sides it holds, Korean first, its English body `english`, and its listen
/// band referring to each narration attached by the name it is kept under, and set in the archive.
async fn redraw(
  app: &App,
  owner: Owner,
  lead: &Item,
  document_id: i64,
  drawn_from: (&Source, &str),
  rendering: Option<&Rendering>,
  narrations: &[(&str, String)],
) -> Result<(), String> {
  let kept = document::kept_pictures(app, owner, document_id, &drawn_from.0.drawn).await;
  let figures = document::figures(&drawn_from.0.drawn, &kept);
  set_page(
    app,
    owner,
    document_id,
    &drawing(app, lead, drawn_from, rendering, narrations, &figures)?,
  )
  .await
}

/// The narrations a page plays, each by the name its sound is kept under now.
fn played<'a>(sounds: &[String], check: Option<&PageCheck>) -> Vec<(&'a str, String)> {
  LANGUAGES
    .into_iter()
    .filter(|code| sounds.iter().any(|had| had == code))
    .map(|code| (code, sound_of(check, code)))
    .collect()
}

/// Every filed page drawn as this binary draws it (`docs/api.md`, 「The page」): the page of every item holding
/// a document, for the item its document's run was asked for, drawn again from what is had of it and set where
/// its HTML or its labels differ from what the archive keeps; a page being finished now is left to its
/// finishing, which draws it the same way. Answers how many pages were set.
pub async fn redraw_filed(app: &App) -> usize {
  if app.peers.lacks(DOCUMENTS).await {
    return 0;
  }
  let items = match app.store.filed_pages() {
    Ok(items) => items,
    Err(why) => {
      eprintln!("bmo-research: the filed pages could not be read: {why}");
      return 0;
    }
  };
  let (mut set, mut asked_again) = (0, 0);
  for item in items {
    let (Some(document_id), Some(run_id)) = (item.document_id, item.run_id) else {
      continue;
    };
    let Some(_held) = app.pages.hold(document_id) else {
      continue;
    };
    let owner = match page_owner(app, run_id) {
      Ok(owner) => owner,
      Err(why) => {
        eprintln!("bmo-research: item {}'s page {document_id} was not drawn again: {why}", item.id);
        continue;
      }
    };
    if gone(app, owner, run_id, document_id).await {
      continue;
    }
    match drawn_again(app, owner, &item, document_id, run_id).await {
      Ok(again) => {
        set += again.set as usize;
        asked_again += again.asked_again as usize;
      }
      Err(why) => {
        eprintln!("bmo-research: item {}'s page {document_id} was not drawn again: {why}", item.id)
      }
    }
  }
  eprintln!("bmo-research: {set} filed pages were drawn again");
  eprintln!("bmo-research: {asked_again} Korean sides that did not agree with their English are had again");
  set
}

/// The owner a page's calls of the archive act for: the account or the unit its run was asked for; a run that
/// names neither files nothing (`docs/runner.md`, 「The document」).
fn page_owner(app: &App, run_id: i64) -> Result<Owner, String> {
  let row = app.store.research_run(run_id).map_err(|why| why.to_string())?;
  crate::relations::owning(row.owner)
}

/// Whether a page's document is gone, the page closed as failed where it is (`docs/runner.md`, 「The page」):
/// read with the document's `GET /documents/{id}`, and on its 404 the page closed, never asked again,
/// every item its document was filed for keeping why, one still `finishing` waiting for a try of its own, and
/// its run's log saying so. A read answered otherwise leaves the page to its work as it stands. The read acts
/// for `owner`, the run's, so a document it does not reach is never taken for gone.
pub async fn gone(app: &App, owner: Owner, run: i64, document_id: i64) -> bool {
  match app.peers.document_gone(owner, document_id).await {
    Ok(false) => false,
    Err(why) => {
      eprintln!("bmo-research: whether research {run}'s document {document_id} stands was not read: {why}");
      false
    }
    Ok(true) => {
      let why = format!("its document {document_id} is gone: the documents service answers 404 for it");
      let retry = now_ms() + app.settings.retry_minutes * 60_000;
      let said = match app.store.close_gone_page(document_id, &why, retry) {
        Ok(waiting) if waiting.is_empty() => {
          format!("The page was closed as failed and is not asked again, since {why}.")
        }
        Ok(waiting) => format!(
          "The page was closed as failed and is not asked again, since {why}; its items {waiting:?}, whose report \
           nobody was told, wait for a try of their own."
        ),
        Err(failed) => {
          eprintln!("bmo-research: research {run}'s page {document_id} was not closed: {failed}");
          format!("The page was not closed, though {why}: {failed}")
        }
      };
      eprintln!("bmo-research: research {run}: {said}");
      let _ = app.store.log_research(run, "filed", &said);
      true
    }
  }
}

/// What drawing a filed page again did: whether the page was set, and whether its Korean side is asked again.
struct DrawnAgain {
  set: bool,
  asked_again: bool,
}

/// The title a Korean side takes where its translation opens with no heading.
fn fallback_title(lead: &Item) -> String {
  words::page().title(LANGUAGES[0], lead.shape, &lead.name)
}

/// A Korean side that stands although it does not agree with its English, said once in the run's log.
fn say_disagreeing(app: &App, run: i64, document_id: i64, at: &str) {
  let said = format!("Document {document_id}'s Korean side does not agree with its English: {at}.");
  match app.store.log_research_once(run, "filed", &said) {
    Ok(true) => eprintln!("bmo-research: research {run}: {said}"),
    Ok(false) => {}
    Err(why) => eprintln!("bmo-research: research {run}'s log was not written: {why}: {said}"),
  }
}

/// An item's filed page drawn again from what is had of it — its English body as its check left it, its
/// Korean side kept and its narrations by the names their sounds are kept under — and set where its HTML or
/// its labels differ from what the archive keeps. A Korean side that does not agree with its English has the
/// parts that still agree kept first, and is asked again where the parts kept do not make the same side, the
/// page drawn with it meanwhile and its labels saying it lacks `korean` (`docs/api.md`, 「The page」).
async fn drawn_again(
  app: &App,
  owner: Owner,
  item: &Item,
  document_id: i64,
  run_id: i64,
) -> Result<DrawnAgain, String> {
  let source = source(app, run_id)?;
  let rendering = match item.languages.iter().any(|code| code == LANGUAGES[0]) {
    true => app.store.rendering(document_id)?,
    false => None,
  };
  let english = english_body(app, item, document_id, &source)?;
  let mut item = item.clone();
  let mut asked_again = false;
  let waiting = item.pending.iter().any(|lacks| lacks == KOREAN);
  if let Some(korean) = rendering.as_ref().filter(|_| !waiting) {
    let made_of = English {
      name: &item.name,
      title: &source.title,
      description: source.drawn.description.as_deref(),
      body: &english,
    };
    if let Some(at) = translation::difference(&made_of, korean) {
      let kept = translation::keep_agreeing(app, document_id, &made_of, korean);
      let made = translation::held(app, document_id, &made_of, &fallback_title(&item))?;
      if made.as_ref() == Some(korean) {
        say_disagreeing(app, run_id, document_id, &at);
      } else {
        app.store.ask_korean_again(document_id, now_ms())?;
        eprintln!(
          "bmo-research: item {}'s Korean side did not agree with its English and is had again, {kept} more \
           of its parts kept: {at}",
          item.id
        );
        item = app.store.item(item.id).map_err(|why| why.to_string())?;
        asked_again = true;
      }
    }
  }
  let check = app.store.check(document_id)?;
  let narrations = played(&item.narrations, check.as_ref());
  let kept = document::kept_pictures(app, owner, document_id, &source.drawn).await;
  let figures = document::figures(&source.drawn, &kept);
  let drawn = drawing(app, &item, (&source, &english), rendering.as_ref(), &narrations, &figures)?;
  if app.peers.kept_page(owner, document_id).await? == drawn.html
    && app.peers.kept_labels(owner, document_id).await? == drawn.labels
  {
    return Ok(DrawnAgain {
      set: false,
      asked_again,
    });
  }
  set_page(app, owner, document_id, &drawn).await?;
  Ok(DrawnAgain {
    set: true,
    asked_again,
  })
}

/// A narration that keeps failing told once to the category's recipients, once it has been tried
/// `tell_failing_after_tries` times, the run's log keeping that it was told.
async fn tell_unheard(app: &App, lead: &Item, run: i64, (tries, why): (i64, &str), link: &str) {
  if tries < words::runner().narration.tell_failing_after_tries {
    return;
  }
  let Some(log) = crate::unread(&format!("research {run}'s log was not read"), app.store.research_log(run))
  else {
    return;
  };
  if log.iter().any(|line| line.kind == runner::UNHEARD) {
    return;
  }
  let Some(category) = crate::unread(
    &format!(
      "item {}'s category {} was not read, so its unheard notice is not told",
      lead.id, lead.category_name
    ),
    app.store.category(&lead.category_name),
  ) else {
    return;
  };
  let notice = fill(
    &words::report().unheard,
    &[("name", &lead.name), ("tries", &tries.to_string()), ("why", why), ("link", link)],
  );
  notify(app, &category, lead, &notice, runner::UNHEARD).await;
  let said = format!("The recipients were told the narration has failed {tries} times.");
  let _ = app.store.log_research(run, runner::UNHEARD, &said);
}

/// The narrations a page lacks made and attached, each under the name it is kept under now: the page's
/// script, where it has one, spoken in each of `asked` that `sounds` does not hold yet. Answers whether any
/// was attached, each added to `sounds`, and the last failure of one that was not made.
async fn make_sounds(
  app: &App,
  owner: Owner,
  (run, lead, document_id): (i64, &Item, i64),
  (script, check): (Option<&str>, Option<&PageCheck>),
  asked: &[&str],
  sounds: &mut Vec<String>,
) -> (bool, Option<String>) {
  let Some(script) = script else {
    return (false, None);
  };
  if app.peers.lacks(SPEECH).await {
    return (false, None);
  }
  let mut failure = None;
  let asked_by = app.store.research_run(run).ok().and_then(|row| row.asked_by);
  let mut heard = false;
  let lacking: Vec<&str> =
    asked.iter().copied().filter(|code| !sounds.iter().any(|had| had == code)).collect();
  for code in lacking {
    let name = sound_of(check, code);
    // The Korean narration is the English script translated, and the one heard at the page's head.
    let (speech, role) = match code {
      "en" => (Speech::Written(script), None),
      _ => (
        Speech::Translated {
          name: &lead.name,
          script,
        },
        Some("head"),
      ),
    };
    match narration(app, owner, (run, document_id), (code, speech), &name, role, asked_by.as_deref()).await
    {
      Ok(false) => {}
      Ok(true) => {
        heard = true;
        sounds.push(code.to_owned());
        let _ = app.store.log_research(run, "narration", &format!("The {code} narration was attached."));
      }
      Err(why) => {
        eprintln!("bmo-research: item {}'s {code} narration was not made: {why}", lead.id);
        let said = format!("The {code} narration was not made: {why}");
        let _ = app.store.log_research(run, "narration", &said);
        failure = Some(why);
      }
    }
  }
  sounds.sort_by_key(|code| LANGUAGES.iter().position(|had| had == code));
  (heard, failure)
}

/// The page's one check asked (`docs/runner.md`, 「The page check」): the finished page handed to the run's
/// own model, and what it wrote kept. Answers the check kept, or none where it did not answer, the run's log
/// saying why under `check`.
async fn ask_check(
  app: &App,
  (run, lead, document_id): (i64, &Item, i64),
  source: &Source,
  english: &str,
  korean: &Rendering,
  script: Option<&str>,
) -> Option<PageCheck> {
  let words = crate::unread(
    &format!("item {}'s Korean narration words were not read", lead.id),
    app.store.page_text(document_id, KOREAN_WORDS),
  )?;
  let page = pagecheck::page(
    &Shown {
      title: &source.title,
      description: source.drawn.description.as_deref(),
      body: english,
    },
    &Shown {
      title: &korean.title,
      description: korean.description.as_deref(),
      body: &korean.body,
    },
    [script, words.as_deref()],
  );
  let answer = match runner::check(app, run, &runner::check_prompt(&page)).await {
    Ok(answer) => answer,
    Err(why) => {
      eprintln!("bmo-research: item {}'s page check is pending: {why}", lead.id);
      let _ = app.store.log_research(run, "check", &format!("The page check is pending: {why}"));
      return None;
    }
  };
  let said = match pagecheck::read(&answer) {
    Answer::Pass => "The page check passed the page.".to_string(),
    Answer::Fixes(fixes) => format!("The page check asked for {} fixes.", fixes.len()),
    Answer::Unread => "The page check wrote neither PASS nor a fix, so it asks for none.".to_string(),
  };
  let _ = app.store.log_research(run, "check", &said);
  if let Err(why) = app.store.keep_check(document_id, &answer) {
    eprintln!("bmo-research: item {}'s page check was not kept: {why}", lead.id);
    return None;
  }
  crate::unread(&format!("item {}'s page check was not read", lead.id), app.store.check(document_id))
    .flatten()
}

/// How many of a check's fixes are neither applied nor left out.
fn unapplied(check: &PageCheck) -> usize {
  match pagecheck::read(&check.answer) {
    Answer::Fixes(fixes) => (0..fixes.len()).filter(|at| !check.applied.contains(at)).count(),
    _ => 0,
  }
}

/// A fix done with without a change to the page, or a narration's fix applied: kept as applied at once.
fn settle(app: &App, document_id: i64, check: &mut PageCheck, at: usize) {
  check.applied.push(at);
  let _ = app.store.keep_check_applied(document_id, &check.applied, &check.remade);
}

/// The check's fixes not yet applied, each applied to the part it names alone (`docs/runner.md`, 「The page
/// check」): a section's set in place of its own on `english` and `korean`, an English one's Korean
/// translated from it alone; a narration's kept and its sounds dropped from `sounds`, to be made again under
/// the check's names. A fix that cannot be placed is left out; one whose translation cannot be had stays
/// pending. Answers the fixes whose change stands on the page drawn next, kept as applied once it is set.
async fn apply_fixes(
  app: &App,
  (run, lead, document_id): (i64, &Item, i64),
  check: &mut PageCheck,
  english: &mut String,
  korean: &mut Rendering,
  sounds: &mut Vec<String>,
) -> Vec<usize> {
  let Answer::Fixes(fixes) = pagecheck::read(&check.answer) else {
    return Vec::new();
  };
  let log = |said: String| {
    let _ = app.store.log_research(run, "check", &said);
  };
  let mut drawn = Vec::new();
  let open: Vec<usize> = (0..fixes.len()).filter(|at| !check.applied.contains(at)).collect();
  for (at, fix) in open.into_iter().map(|at| (at, &fixes[at])) {
    let why = fix.why.as_deref().map(|why| format!(" ({why})")).unwrap_or_default();
    match &fix.part {
      Part::English(heading) => {
        let Some(place) = pagecheck::place(english, heading) else {
          log(format!(
            "The fix of the English section {heading} was left out: no section has that heading."
          ));
          settle(app, document_id, check, at);
          continue;
        };
        let translated = match translation::section(app, &lead.name, &fix.text).await {
          Ok(translated) => translated,
          Err(why) => {
            log(format!(
              "The fix of the English section {heading} is pending: its Korean was not had: {why}"
            ));
            continue;
          }
        };
        let korean_at = pagecheck::korean_place(english, &korean.body, heading, None);
        if let Some(fixed) = pagecheck::replaced(english, place, &fix.text) {
          *english = fixed;
        }
        match korean_at.and_then(|place| pagecheck::replaced(&korean.body, place, &translated)) {
          Some(fixed) => korean.body = fixed,
          None => log(format!(
            "The Korean side holds no section at the place of {heading}, so only the English took its fix."
          )),
        }
        log(format!("The English section {heading} was fixed{why}."));
        drawn.push(at);
      }
      Part::Korean(heading) => {
        let place = pagecheck::korean_place(english, &korean.body, heading, Some(&fix.text));
        match place.and_then(|place| pagecheck::replaced(&korean.body, place, &fix.text)) {
          Some(fixed) => {
            korean.body = fixed;
            log(format!("The Korean section under {heading} was fixed{why}."));
            drawn.push(at);
          }
          None => {
            log(format!(
              "The fix of the Korean section under {heading} was left out: it could not be placed."
            ));
            settle(app, document_id, check, at);
          }
        }
      }
      Part::Narration(code) => {
        let remade: &[&str] = match *code {
          "en" => {
            let _ = app.store.keep_page_text(document_id, ENGLISH_SCRIPT, &fix.text);
            let _ = app.store.drop_page_text(document_id, KOREAN_WORDS);
            &["ko", "en"]
          }
          _ => {
            let _ = app.store.keep_page_text(document_id, KOREAN_WORDS, &fix.text);
            &["ko"]
          }
        };
        for code in remade {
          if !check.remade.iter().any(|had| had == code) {
            check.remade.push((*code).to_string());
          }
          let _ = app.store.forget_synthesis(document_id, code);
          let _ = app.store.renew_narration(document_id, code);
        }
        sounds.retain(|had| !remade.contains(&had.as_str()));
        let _ = app.store.keep_narrations(document_id, sounds);
        log(format!("The {code} narration was fixed{why}, and its sounds are made again."));
        settle(app, document_id, check, at);
      }
    }
  }
  drawn
}

/// An item's page finished as far as it can be now: its Korean side asked where it lacks one or is to be had
/// again, the parts had before kept and the side it holds drawn until the new one is had; each narration its script allows asked and attached where it lacks it; once whole, its one
/// check asked while its items stand `finishing`, and each of the check's fixes not yet applied applied to
/// the part it names alone, the narrations a fix had made again made; the page drawn again with what was had,
/// and what it still lacks kept, to be asked again `retry_minutes` from now. Answers how it stands, or none
/// where the store could not be read. The archive is called for `owner`, the run's.
pub(super) async fn finish(
  app: &App,
  owner: Owner,
  run: i64,
  lead: &Item,
  filed: &Filed,
  source: &Source,
) -> Option<Finished> {
  let document_id = filed.document_id;
  let unread = |why: String| eprintln!("bmo-research: item {}'s page could not be read: {why}", lead.id);
  let state = app.store.page_state(document_id).map_err(unread).ok()?;
  let mut check = app.store.check(document_id).map_err(unread).ok()?;
  let checking = crate::unread(&format!("item {} was not read", lead.id), app.store.item(lead.id))?.state
    == ItemState::Finishing;
  let had = state.languages.iter().any(|code| code == LANGUAGES[0]);
  let mut rendering = if had {
    crate::unread(
      &format!("item {}'s Korean side was not read", lead.id),
      app.store.rendering(document_id),
    )?
  } else {
    None
  };
  // The side held is to be had again, and stands until it is.
  let mut stale = rendering.is_some() && state.pending.iter().any(|lacks| lacks == KOREAN);
  let ask_korean = rendering.is_none() || stale;
  let held = rendering.clone();
  let mut english = crate::unread(
    &format!("item {}'s English body was not read", lead.id),
    english_body(app, lead, document_id, source),
  )?;
  let script = crate::unread(
    &format!("item {}'s English script was not read", lead.id),
    english_script(app, document_id, source),
  )?;
  // With nothing speaking, a page is whole without its sounds.
  let speaks = !app.peers.lacks(SPEECH).await;
  let lacking = speaks && LANGUAGES.into_iter().any(|code| !state.narrations.iter().any(|had| had == code));
  let next = now_ms() + app.settings.retry_minutes * 60_000;
  let claimed = app.store.claim_page(document_id, next, ask_korean, lacking).map_err(unread).ok()?;
  // A result with no script is asked for it apart, and the page goes on from the result that holds it.
  let mut script = script;
  let mut source = source;
  let refreshed;
  let mut missing = None;
  if script.is_none() && lacking {
    let asked = match runner::narrate_apart(app, run, claimed.narration_tries).await {
      Ok(_) => self::source(app, run),
      Err(why) => Err(why),
    };
    match asked {
      Ok(drawn) => {
        refreshed = drawn;
        source = &refreshed;
        script = crate::unread(
          &format!("item {}'s English script was not read", lead.id),
          english_script(app, document_id, source),
        )?;
        let _ = app.store.log_research(run, "narration", "The narration was asked apart and came back.");
      }
      Err(why) => {
        eprintln!("bmo-research: item {}'s narration was not asked: {why}", lead.id);
        let _ = app.store.log_research(run, "narration", &format!("The narration did not come: {why}"));
        missing = Some(why);
      }
    }
  }
  let mut fresh = false;
  if ask_korean {
    let english = English {
      name: &lead.name,
      title: &source.title,
      description: source.drawn.description.as_deref(),
      body: &english,
    };
    match translation::render(app, document_id, &english, &fallback_title(lead)).await {
      Ok(korean) => {
        if let Some(at) = translation::difference(&english, &korean) {
          say_disagreeing(app, run, document_id, &at);
        }
        rendering = Some(korean);
        (fresh, stale) = (true, false);
      }
      Err(why) => {
        let said = format!("The Korean side is pending: {why}");
        let written = match why {
          Unrendered::Disagrees(_) => app.store.log_research_once(run, "filed", &said),
          Unrendered::Failed(_) => app.store.log_research(run, "filed", &said).map(|()| true),
        };
        if !matches!(written, Ok(false)) {
          eprintln!("bmo-research: item {}'s Korean side is pending: {why}", lead.id);
        }
      }
    }
  }
  let page = (run, lead, document_id);
  let mut sounds: Vec<String> = state.narrations.clone();
  let (mut heard, mut unheard) =
    make_sounds(app, owner, page, (script.as_deref(), check.as_ref()), &LANGUAGES, &mut sounds).await;
  unheard = unheard.or(missing);
  let whole = !speaks || LANGUAGES.iter().all(|code| sounds.iter().any(|had| had == code));
  if checking
    && check.is_none()
    && whole
    && !stale
    && let Some(korean) = rendering.as_ref()
  {
    check = ask_check(app, page, source, &english, korean, script.as_deref()).await;
  }
  let before = rendering.clone();
  let mut fixed = Vec::new();
  let fixing = sounds.clone();
  if let (Some(had), Some(korean)) = (check.as_mut(), rendering.as_mut().filter(|_| !stale)) {
    fixed = apply_fixes(app, page, had, &mut english, korean, &mut sounds).await;
  }
  // A narration a fix had made again is made now, its words the fix's.
  let dropped: Vec<&str> = LANGUAGES
    .into_iter()
    .filter(|code| fixing.iter().any(|had| had == code) && !sounds.iter().any(|had| had == code))
    .collect();
  let script = crate::unread(
    &format!("item {}'s English script was not read", lead.id),
    english_script(app, document_id, source),
  )?;
  let (made, failed) =
    make_sounds(app, owner, page, (script.as_deref(), check.as_ref()), &dropped, &mut sounds).await;
  heard |= made;
  unheard = failed.or(unheard);
  if fresh || heard || !fixed.is_empty() {
    let names = played(&sounds, check.as_ref());
    match redraw(app, owner, lead, document_id, (source, &english), rendering.as_ref(), &names).await {
      Ok(()) => {
        if let Some(korean) = rendering.as_ref().filter(|_| fresh || !fixed.is_empty()) {
          let _ = app.store.keep_rendering(document_id, korean);
        }
        if heard {
          let _ = app.store.keep_narrations(document_id, &sounds);
        }
        if let Some(had) = check.as_mut().filter(|_| !fixed.is_empty())
          && let Some(kept) = crate::unread(
            &format!("item {}'s English body was not read, so its fixes stay unapplied", lead.id),
            english_body(app, lead, document_id, source),
          )
        {
          if english != kept {
            let _ = app.store.keep_page_text(document_id, ENGLISH_BODY, &english);
          }
          had.applied.extend(fixed.iter().copied());
          let _ = app.store.keep_check_applied(document_id, &had.applied, &had.remade);
        }
      }
      Err(why) => {
        // What the page was not drawn with is lacking still: a sound attached is found again on the next
        // try, the Korean side's parts are kept, and a fix drawn is applied again.
        eprintln!("bmo-research: item {}'s page was not drawn again: {why}", lead.id);
        let _ = app.store.log_research(run, "filed", &format!("The page was not drawn again: {why}"));
        if fresh {
          stale = held.is_some();
          rendering = held;
        } else {
          rendering = before;
        }
        // The narrations go back to those the store keeps, a narration's fix having dropped its own.
        sounds = crate::unread(
          &format!("item {}'s page state was not read, so its page is left as it stands", lead.id),
          app.store.page_state(document_id),
        )?
        .narrations;
      }
    }
  }
  if let Some(why) = unheard {
    tell_unheard(app, lead, run, (claimed.narration_tries, &why), &filed.share_url).await;
  }
  let mut pending = Vec::new();
  if rendering.is_none() || stale {
    pending.push(KOREAN.to_string());
  }
  for code in LANGUAGES.into_iter().filter(|code| speaks && !sounds.iter().any(|had| had == code)) {
    pending.push(format!("narration-{code}"));
  }
  match check.as_ref() {
    None if checking => pending.push(CHECK.to_string()),
    Some(had) if unapplied(had) > 0 => pending.push(CHECK_FIXES.to_string()),
    _ => {}
  }
  let retry = (!pending.is_empty()).then(|| now_ms() + app.settings.retry_minutes * 60_000);
  let _ = app.store.pend_page(document_id, &pending, retry);
  let changed = pending != state.pending;
  if changed {
    let languages: &[&str] = if rendering.is_some() { &LANGUAGES } else { &LANGUAGES[1..] };
    let labels = page_labels(source, lead, languages, &pending);
    if let Err(why) = set_labels(app, owner, document_id, &labels).await {
      eprintln!("bmo-research: item {}'s labels were not set: {why}", lead.id);
    }
  }
  Some(Finished {
    korean: rendering,
    pending,
    changed,
  })
}

/// What a filed item holds of its document, for a page finished on a later try.
fn filed_of(item: &Item, document_id: i64) -> Result<Filed, String> {
  let (Some(title), Some(share_url)) = (item.title.clone(), item.share_url.clone()) else {
    return Err(format!("item {} ({}) holds no title or share link of its document", item.id, item.name));
  };
  Ok(Filed {
    document_id,
    title,
    description: item.description.clone(),
    share_url,
    fit: item.fit,
    touches: item.touches.clone(),
    plan: item.plan.clone(),
  })
}

/// What a page still lacks asked again, unless it is being finished already, and its report told once the
/// page is whole. A page whose source cannot be read now is asked again on the next retry wait.
pub(super) async fn render_again(app: Arc<App>, item: Item) {
  let (Some(document_id), Some(run_id)) = (item.document_id, item.run_id) else {
    return;
  };
  let Some(_held) = app.pages.hold(document_id) else {
    return;
  };
  let owner = match page_owner(&app, run_id) {
    Ok(owner) => owner,
    Err(why) => {
      draw_later(&app, &item, document_id, &why);
      return;
    }
  };
  if gone(&app, owner, run_id, document_id).await {
    return;
  }
  let source = match source(&app, run_id) {
    Ok(source) => source,
    Err(why) => {
      draw_later(&app, &item, document_id, &why);
      return;
    }
  };
  let filed = match filed_of(&item, document_id) {
    Ok(filed) => filed,
    Err(why) => {
      draw_later(&app, &item, document_id, &why);
      return;
    }
  };
  let Some(page) = finish(&app, owner, run_id, &item, &filed, &source).await else {
    return;
  };
  match app.store.category(&item.category_name) {
    Ok(category) => {
      let exposure = exposure_of(&item, &source);
      report(&app, &category, run_id, &item, &filed, &page, &exposure).await;
    }
    Err(why) => eprintln!("bmo-research: item {}'s category could not be read: {why:?}", item.id),
  }
}

/// Says why the item's page cannot be drawn again now and keeps it to be drawn after the retry wait.
fn draw_later(app: &App, item: &Item, document_id: i64, why: &str) {
  eprintln!("bmo-research: item {}'s page cannot be drawn again now: {why}", item.id);
  let next = now_ms() + app.settings.retry_minutes * 60_000;
  let _ = app.store.pend_page(document_id, &item.pending, Some(next));
}
