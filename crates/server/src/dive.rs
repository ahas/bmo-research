//! The deep dive and its notices (`docs/api.md`, 「The deep dive」, 「The page」 and 「The notices」): the next
//! try on a road picked among the running categories, asked of the runner as that road's research, read until
//! it closes, its result read and its items filed, its page finished with its Korean
//! side and its narrations, then checked once and each of the check's fixes applied to the part it names
//! alone, and every recipient told once the page is whole; what a page still lacks asked again on every retry
//! wait until it is had, each part alone; a try asked again continuing from what the run before it wrote, or
//! taking up the document it filed; an interrupted try put back uncounted and asked again at once, a failed
//! one counted and waited, and an item stuck past its retries handed to the repair worker.

mod asking;
mod drawing;
mod notices;
mod repairing;

use asking::{origin_of, parent_korean_title, question};
pub use drawing::{
  Speech, checked_sound_name, gone, narration, redraw_filed, sound_name, speakable, synthesis_key,
};
use drawing::{finish, render_again};
pub use notices::{NOTICE_ROLE, NOTICE_SESSION, NOTICE_SLOT, notice, tell_by_run};
use notices::{notify, tell};
pub use repairing::repair;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bmo_research_client::{
  Category, CategoryShape, Item, ItemState, OriginKind, Owner, RecipientKind, ResearchRunAsk,
  ResearchRunState, Running, Shape,
};
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use unicode_segmentation::UnicodeSegmentation;

use crate::App;
use crate::document::{self, Drawn};
use crate::engine;
use crate::page::{self, Figure, Side, Sound};
use crate::pagecheck::{self, Answer, Part, Shown};
use crate::peers::{AGENDA, DOCUMENTS, Peers, SPEECH, Synthesis};
use crate::pull::{self, Road};
use crate::reading::{self, Exposure};
use crate::runner::{self, Filing, PageAsk, Refused};
use crate::store::{Filed, PageCheck, Store, now_ms};
use crate::translation::{self, English, Rendering, Unrendered};
use crate::words::{self, fill};

/// The most characters one synthesis speaks; a longer text is refused.
pub const VOICE_MOST_CHARACTERS: usize = 4_000;

/// The languages a page may hold, in the order it shows them.
const LANGUAGES: [&str; 2] = ["ko", "en"];

/// The name the queue gives a page's pending Korean side; a pending narration is named `narration-<code>`.
const KOREAN: &str = document::PENDING_KOREAN;

/// The names the queue gives a page's pending check, and its check's fixes not yet applied.
const CHECK: &str = "check";
const CHECK_FIXES: &str = "check-fixes";

/// The names a page's texts are kept under beside its run's result (`docs/store.md`, `page_texts`).
const ENGLISH_BODY: &str = "body-en";
const ENGLISH_SCRIPT: &str = "narration-en";
const KOREAN_WORDS: &str = "narration-ko";

/// The stuck groups whose repair is not filed, each by its lead item with the last reason its filing failed.
/// `failed` answers whether the group's failure is a new one, so the 「the repair failed」 telling is made once
/// per group and not repeated every pass while its filing keeps failing, whatever reason it gives and whatever
/// the other groups do. The record is memory only: a restart tells a group that still fails once more.
#[derive(Debug, Default)]
pub struct Repairs(Mutex<HashMap<i64, String>>);

impl Repairs {
  fn failed(&self, lead: i64, why: String) -> bool {
    let mut failures = self.0.lock().unwrap_or_else(|e| e.into_inner());
    let last = failures.insert(lead, why.clone());
    if last.as_deref() != Some(why.as_str()) {
      eprintln!("bmo-research: a repair was not filed for item {lead}: {why}");
    }
    last.is_none()
  }

  fn filed(&self, lead: i64) {
    self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&lead);
  }

  /// Forget the groups whose lead is no longer among the unrepaired items.
  fn keep_only(&self, leads: &HashSet<i64>) {
    self.0.lock().unwrap_or_else(|e| e.into_inner()).retain(|lead, _| leads.contains(lead));
  }
}

/// The pages being finished now, by their document, so a page whose finishing outlasts its retry wait is not
/// asked a second time beside it.
#[derive(Debug, Default)]
pub struct Pages(Mutex<HashSet<i64>>);

impl Pages {
  /// The document's page held for finishing, or none where it is being finished already.
  pub fn hold(&self, document: i64) -> Option<PageHold<'_>> {
    // Built only where it is taken: a hold refused and dropped would give back the page held already.
    let taken = self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(document);
    taken.then(|| PageHold {
      pages: self,
      document,
    })
  }
}

/// A page held for finishing, given back as it is dropped.
pub struct PageHold<'a> {
  pages: &'a Pages,
  document: i64,
}

impl Drop for PageHold<'_> {
  fn drop(&mut self) {
    self.pages.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.document);
  }
}

/// How an item's page stands once it is finished as far as it can be now: its Korean side where it is had,
/// what it still lacks, whole where that is nothing, and whether that changed on this call.
struct Finished {
  korean: Option<Rendering>,
  pending: Vec<String>,
  changed: bool,
}

/// What a page lacks, as the run's log says it.
fn lacking_said(pending: &[String]) -> String {
  let parts: Vec<String> = pending
    .iter()
    .map(|part| match (part.as_str(), part.strip_prefix("narration-")) {
      (_, Some(code)) => format!("the {code} narration"),
      (CHECK, None) => "its check".to_string(),
      (CHECK_FIXES, None) => "its check's fixes".to_string(),
      _ => "the Korean side".to_string(),
    })
    .collect();
  match parts.split_last() {
    Some((last, [])) => last.clone(),
    Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    None => String::new(),
  }
}

/// What a deep dive's page is drawn from: the run's result as the runner drew it, the page's English title and
/// the labels its document carries.
struct Source {
  drawn: Drawn,
  title: String,
  labels: Value,
}

/// The page's source, read from the research run's ledger row.
fn source(app: &App, run_id: i64) -> Result<Source, String> {
  let row = app.store.research_run(run_id).map_err(|why| why.to_string())?;
  let written = row
    .written
    .clone()
    .filter(|w| !w.trim().is_empty())
    .ok_or("the run's result is not kept")?;
  let drawn = document::draw(
    &written,
    words::search_document(document::run_language(row.language.as_deref(), &row.query)),
  );
  let title = row.title.clone().ok_or("the run's document title is not kept")?;
  let labels = document::labels(&drawn, run_id, &row.key, &row.query);
  Ok(Source {
    drawn,
    title,
    labels,
  })
}

/// The daemon's loop: the tries it left running taken up, every filed page drawn as this binary draws it, the
/// owner relations not yet written written and what names no owner said, the pull woken by what changes it,
/// then a scan and a pull every `tick_seconds`, until a stop is asked (`docs/runner.md`, 「A stop」).
pub async fn daemon(app: Arc<App>) {
  take_up(&app);
  let drawing = app.clone();
  tokio::spawn(async move { redraw_filed(&drawing).await });
  crate::relations::write_owed(&app).await;
  crate::relations::say_ownerless(&app);
  tokio::spawn(pull::wakes(app.clone()));
  while !app.stop.asked() {
    let _ = tick(&app).await;
    tokio::select! {
      () = tokio::time::sleep(Duration::from_secs(app.settings.tick_seconds.max(1))) => {}
      () = app.stop.wait() => {}
    }
  }
}

/// The tries a stopped daemon left running: one asked is read again, one never asked goes back as it stood.
pub fn take_up(app: &Arc<App>) {
  let runs = match app.store.open_runs() {
    Ok(r) => r,
    Err(why) => {
      eprintln!("bmo-research: the store: {why}");
      return;
    }
  };
  for run in runs {
    match run.run_id {
      None => {
        let why = "the daemon stopped before the run was asked";
        let _ = app.store.requeue(run.id, "failed", None, why, app.settings.retries);
      }
      Some(run_id) => {
        // A try taken up stands in its road's count as one the pull took, counted before any pull reads it.
        let category = crate::unread(
          &format!("try {}'s category was not read", run.id),
          app.store.category(&run.category_name),
        );
        let road = category.map(|category| road(&category));
        if let Some(road) = &road {
          app.places.take_out(road);
        }
        let app = app.clone();
        tokio::spawn(async move {
          carry(app.clone(), run.id, Some(run_id)).await;
          if let Some(road) = road {
            app.places.gave_back(&road);
            app.places.wake();
          }
        });
      }
    }
  }
}

/// A new category's first recipient: its owning account's private room. A category a unit owns starts with
/// none, since a unit has no room of its own.
pub async fn first_recipient(app: &App, category: &str, owner: Owner) {
  let Owner::Account(account) = owner else {
    return;
  };
  match app.peers.private_room(account).await {
    Ok(room) => {
      if let Err(refusal) =
        app.store.add_recipient(category, RecipientKind::Room, Some(room), None, "owner")
      {
        eprintln!("bmo-research: category {category}'s owner's room was not added: {refusal:?}");
      }
    }
    Err(why) => eprintln!("bmo-research: the private room of account {account} could not be read: {why}"),
  }
}

/// One pass of the loop: the demands left behind given back, a scan, a repair filed for every stuck item
/// holding none, every page whose pending part's retry is due asked again — a deep dive's and a room's
/// document's alike — then a pull, which asks a place for each try due that the search line's role has room
/// for (`docs/design.md`, 「A node pulls」). Answers the tasks started, each carried to its end on a task of
/// its own: a place's carries the try it takes.
pub async fn tick(app: &Arc<App>) -> Vec<JoinHandle<()>> {
  engine::give_back_left(app).await;
  crate::relations::write_owed(app).await;
  if let Err(why) = crate::scan::scan(app).await {
    eprintln!("bmo-research: the scan: {why}");
  }
  repair(app).await;
  let mut started = Vec::new();
  // A page stands in its document, so none is finished while nothing files them.
  if !app.peers.lacks(DOCUMENTS).await {
    for item in
      crate::unread("the pages due were not read", app.store.pages_due(now_ms())).unwrap_or_default()
    {
      let app = app.clone();
      started.push(tokio::spawn(async move { render_again(app, item).await }));
    }
    for row in crate::unread("the runs' pages due were not read", app.store.run_pages_due(now_ms()))
      .unwrap_or_default()
    {
      let app = app.clone();
      started.push(tokio::spawn(async move { runner::finish_told(&app, &row).await }));
    }
  }
  started.extend(pull::pull(app).await);
  started
}

// The items one gathered try takes: the lead's and those asked for the same owner as it, since a try files its one
// document for one owner (docs/runner.md, 「The document」); the others wait for a try of their own owner's.
fn same_owner(app: &App, items: Vec<Item>) -> Option<Vec<Item>> {
  let Some(lead) = items.first() else {
    return Some(items);
  };
  let owner =
    crate::unread(&format!("item {}'s owner was not read", lead.id), app.store.item_owner(lead.id))?;
  let mut kept = Vec::with_capacity(items.len());
  for item in items {
    if crate::unread(&format!("item {}'s owner was not read", item.id), app.store.item_owner(item.id))?
      == owner
    {
      kept.push(item);
    }
  }
  Some(kept)
}

/// The next try a place on `road` takes: in each running category on that road, its next waiting item whose
/// retry is due, or a brief's or a topic's whole gathering once it is due, a topic given its standing item
/// first so it runs on its instruction where nothing waits; among them, the category whose last try was
/// asked longest ago, one never tried first, so the categories take turns and an item's priority orders its
/// own category alone. None once a stop is asked, so a place let in then takes no try.
pub fn next(app: &App, road: &Road) -> Option<(Category, Vec<Item>)> {
  if app.stop.asked() {
    return None;
  }
  let now = now_ms();
  let mut best: Option<(Option<i64>, Category, Vec<Item>)> = None;
  for category in crate::unread("the categories were not read", app.store.owned_categories())? {
    if category.state == Running::Stopped || self::road(&category) != *road {
      continue;
    }
    let last = crate::unread(
      &format!("category {}'s last try was not read", category.name),
      app.store.last_try_at(&category.name),
    )?;
    let items = if category.shape.gathers() {
      if !gathering_due(app, &category, now)? {
        continue;
      }
      if category.shape == CategoryShape::Topic {
        stand_topic(app, &category, now);
      }
      same_owner(
        app,
        crate::unread(&waiting_unread(&category.name), app.store.waiting(&category.name, now, -1))?,
      )?
    } else {
      crate::unread(&waiting_unread(&category.name), app.store.waiting(&category.name, now, 1))?
    };
    if items.is_empty() {
      continue;
    }
    let sooner = match &best {
      None => true,
      Some((at, _, _)) => last.unwrap_or(i64::MIN) < at.unwrap_or(i64::MIN),
    };
    if sooner {
      best = Some((last, category, items));
    }
  }
  best.map(|(_, category, items)| (category, items))
}

fn waiting_unread(category: &str) -> String {
  format!("category {category}'s waiting items were not read")
}

// The key a topic's standing items are queued under.
fn standing_key(category: &str) -> String {
  format!("topic:{category}:")
}

/// A topic's standing item, the one its gathered run is led by and named after (docs/design.md,
/// 「Categories」): queued as the topic's gathering comes due where none waits, under the topic's purpose, so
/// a topic with no source runs on its instruction alone and one with sources is still reported under its own
/// name. One whose try failed waits on and leads the next try, so no second one joins it.
fn stand_topic(app: &App, category: &Category, now: i64) {
  let prefix = standing_key(&category.name);
  let Some(waiting) =
    crate::unread(&waiting_unread(&category.name), app.store.waiting(&category.name, i64::MAX, -1))
  else {
    return;
  };
  if waiting.iter().any(|item| item.key.starts_with(&prefix)) {
    return;
  }
  if let Err(why) =
    app
      .store
      .ask(&category.name, &format!("{prefix}{now}"), &category.purpose, "", Shape::Topic)
  {
    eprintln!("bmo-research: topic {}'s standing item was not queued: {why:?}", category.name);
  }
}

/// Whether a brief's or a topic's gathering is due: its `gather_minutes` passed since the last of its tries that filed its
/// document was asked, or none has, so a try interrupted or failed since leaves it due; and no item of it still
/// waiting on a retry still to come, so a failed try's items are gathered whole.
pub fn gathering_due(app: &App, category: &Category, now: i64) -> Option<bool> {
  let gather = category.gather_minutes.unwrap_or(1440).max(1) * 60_000;
  let filed = crate::unread(
    &format!("category {}'s last filed try was not read", category.name),
    app.store.last_filed_at(&category.name),
  )?;
  let ahead = crate::unread(
    &format!("category {}'s retries ahead were not read", category.name),
    app.store.retry_ahead(&category.name, now),
  )?;
  Some(filed.is_none_or(|at| now - at >= gather) && !ahead)
}

/// The provider and the model a category's tries go out on, as far as it names them: both empty where it names
/// no model, so its runs name none, and the provider empty where it names a model alone.
pub fn road(category: &Category) -> (String, String) {
  match &category.model {
    Some(model) => (category.provider.clone().unwrap_or_default(), model.clone()),
    None => Default::default(),
  }
}

/// One try carried to its end, and the pull woken, a run of its having ended. The card the run asked for its
/// road belongs to the run and goes back with it.
pub async fn carry(app: Arc<App>, run: i64, asked: Option<i64>) {
  carried(app.clone(), run, asked).await;
  app.places.wake();
}

/// Whether a category stands stopped now, none where it was not read: its items are taken by no try, and a run of its own that has not
/// gone out yet is stood down (`docs/api.md`, 「The state」).
fn stopped(app: &App, category: &str) -> Option<bool> {
  let read = app.store.category(category);
  crate::unread(&format!("category {category} was not read"), read).map(|c| c.state == Running::Stopped)
}

/// One try carried to its end: asked of the runner as a research of the road its category goes out on, where
/// it was not asked before, read until its run closes, filed and told. A try that is interrupted goes back
/// uncounted; one that fails on its content is counted. A category stopped while its run still waits for a
/// road and a card starts no run at all, so the wait is ended and its try put back uncounted.
async fn carried(app: Arc<App>, run: i64, asked: Option<i64>) {
  let row = match app.store.run(run) {
    Ok(row) => row,
    Err(why) => {
      return eprintln!("bmo-research: try {run} was not read, so it is carried no further: {why:?}");
    }
  };
  let mut items: Vec<Item> = Vec::with_capacity(row.item_ids.len());
  for id in &row.item_ids {
    match app.store.item(*id) {
      Ok(item) => items.push(item),
      Err(why) => {
        let error = format!("item {id} of the try was not read: {why:?}, so the try is not counted");
        eprintln!("bmo-research: try {run}: {error}");
        let _ = app.store.requeue(run, "refused", None, &error, app.settings.retries);
        return;
      }
    }
  }
  let Some(lead) = items.first().cloned() else {
    let _ = app.store.end_run(run, "failed", None, Some("the try carries no item"));
    return;
  };
  let category = match app.store.category(&row.category_name) {
    Ok(category) => category,
    Err(why) => {
      let error = format!("the try's category {} was not read: {why:?}", row.category_name);
      let _ = app.store.end_run(run, "failed", None, Some(&error));
      return;
    }
  };
  let owner = match app.store.item_owner(lead.id) {
    Ok(owner) => owner,
    Err(why) => return interrupt(&app, run, &lead, "refused", None, &why),
  };
  let inventory = match lead.shape {
    Shape::Advisory => match crate::stack::inventory(&app, owner).await {
      Ok(inventory) => inventory,
      Err(why) => return interrupt(&app, run, &lead, "refused", None, &why),
    },
    _ => Vec::new(),
  };
  let earlier = match app.store.earlier_research_run(lead.id, run) {
    Ok(earlier) => earlier,
    Err(why) => {
      let why = format!("the research before item {}'s try was not read: {why}", lead.id);
      return interrupt(&app, run, &lead, "refused", None, &why);
    }
  };
  // A run before this try that filed its document for the same question is taken up rather than asked again.
  let filed_before = match earlier {
    Some(id) => match app.store.research_run(id) {
      Ok(row) => (row.state == ResearchRunState::Closed
        && row.document_id.is_some()
        && question(&app, &category, &items, &inventory)
          .is_ok_and(|asked| row.query.trim() == asked.trim()))
      .then_some(id),
      Err(why) => {
        let why = format!("research run {id}, before item {}'s try, was not read: {why:?}", lead.id);
        return interrupt(&app, run, &lead, "refused", None, &why);
      }
    },
    None => None,
  };
  let run_id = match asked.or(filed_before) {
    Some(id) => {
      if asked.is_none() {
        let _ = app.store.keep_run_id(run, id);
      }
      id
    }
    None => {
      let (provider, model) = road(&category);
      let query = match question(&app, &category, &items, &inventory) {
        Ok(query) => query,
        Err(why) => return fail(&app, run, &lead, None, "refused", None, &why).await,
      };
      let ask = ResearchRunAsk {
        key: runner::SEARCH.to_string(),
        query,
        provider: Some(provider).filter(|provider| !provider.is_empty()),
        model: Some(model).filter(|model| !model.is_empty()),
        preset: category.preset.clone(),
        ..ResearchRunAsk::default()
      };
      let floor = match lead.shape {
        Shape::Advisory => crate::stack::age_floor(&inventory).map(|floor| floor.line()),
        _ => None,
      };
      let origin = match origin_of(&app, &lead, LANGUAGES[1]) {
        Ok(origin) => origin,
        Err(why) => return fail(&app, run, &lead, None, "refused", None, &why).await,
      };
      let filing = Filing::Page(PageAsk {
        category: lead.shape.as_str().to_owned(),
        sections: words::document().sections.of(lead.shape).to_vec(),
        opening: words::document().opening.of(lead.shape).to_vec(),
        origin,
        continues: earlier,
        floor,
      });
      match runner::launch(app.clone(), ask, filing, owner, None).await {
        Ok(launched) => {
          let _ = app.store.keep_run_id(run, launched.run_id);
          launched.run_id
        }
        Err(Refused::Unavailable(why)) => {
          return interrupt(&app, run, &lead, "refused", None, &why);
        }
        Err(Refused::Ask(why) | Refused::Upstream(why) | Refused::Failed(why)) => {
          return fail(&app, run, &lead, None, "refused", None, &why).await;
        }
      }
    }
  };
  let closed = loop {
    let waits_for_a_road = match app.store.research_run(run_id) {
      Ok(row) if row.state == ResearchRunState::Closed => break row,
      Ok(row) => row.state == ResearchRunState::Waiting,
      Err(why) => {
        eprintln!("bmo-research: research run {run_id} could not be read: {why}");
        false
      }
    };
    // A run that has not gone out yet is one a stopped category never started: it is cut, the wait on its
    // card gives the card back when the run closes, and its items go back as they stood.
    if waits_for_a_road && stopped(&app, &category.name) == Some(true) {
      let why = format!("its category {} was stopped while the research waited for a road", category.name);
      if app.store.close_research_run(run_id, "cut", Some(&why), None).unwrap_or(false) {
        let _ = app.store.log_research(run_id, "ended", &format!("The research was cut: {why}."));
      }
    }
    tokio::time::sleep(Duration::from_millis((app.settings.poll_seconds * 1000).max(50))).await;
  };
  let outcome = closed.outcome.clone();
  if outcome.as_deref() == Some("skipped") {
    let why = closed.error.clone().unwrap_or_else(|| "older than the age floor".to_owned());
    eprintln!("bmo-research: skipped {}: {why}", lead.name);
    if let Err(why) = app.store.skip(lead.id, &why) {
      eprintln!("bmo-research: item {} was not marked skipped: {why}", lead.id);
    }
    let _ = app.store.end_run(run, "skipped", outcome.as_deref(), None);
    app.places.wake();
    return;
  }
  if outcome.as_deref() == Some("cut") {
    let why = closed.error.clone().unwrap_or_else(|| "the run was cut".into());
    return interrupt(&app, run, &lead, "cut", outcome.as_deref(), &why);
  }
  let Some(document_id) = closed.document_id else {
    let why = closed.error.clone().unwrap_or_else(|| "the run closed with no document filed".into());
    return fail(&app, run, &lead, Some(run_id), "failed", outcome.as_deref(), &why).await;
  };
  let source = match source(&app, run_id) {
    Ok(source) => source,
    Err(why) => return fail(&app, run, &lead, Some(run_id), "failed", outcome.as_deref(), &why).await,
  };
  let owner = match crate::relations::owning(closed.owner) {
    Ok(owner) => owner,
    Err(why) => return fail(&app, run, &lead, Some(run_id), "failed", outcome.as_deref(), &why).await,
  };
  let link = match app.peers.share(owner, document_id).await {
    Ok(link) => link,
    Err(why) => return fail(&app, run, &lead, Some(run_id), "failed", outcome.as_deref(), &why).await,
  };
  let content = source.drawn.body.clone();
  let _ = app.store.end_run(run, "closed", outcome.as_deref(), None);
  // The try no longer holds its place: the pull may ask another.
  app.places.wake();
  let mut filed = Filed {
    document_id,
    title: source.title.clone(),
    description: closed.description.clone(),
    share_url: link.clone(),
    ..Filed::default()
  };
  let mut exposure = Exposure::default();
  match lead.shape {
    Shape::Manual => {
      let read = reading::manual_fit(&content, &words::document().manual);
      filed.fit = read.fit;
      filed.plan = read.plan;
    }
    Shape::Advisory => {
      exposure = exposure_of(&lead, &source);
      filed.fit = !exposure.touches.is_empty();
      filed.touches = exposure.summary();
      filed.plan = exposure.plan.clone();
    }
    Shape::Brief => {
      for figure in reading::figures(&content, &words::document().brief) {
        let _ = app.store.keep_fact(
          &figure.name,
          &figure.value,
          figure.unit.as_deref(),
          figure.as_of.as_deref(),
          figure.source.as_deref(),
          Some(run_id),
          Some(document_id),
        );
      }
    }
    Shape::Topic => write_events(&app, &category, Some(owner), &content).await,
    Shape::Investigation => {}
  }
  // The page is opened first, so what it lacks is asked again on its retry wait where the daemon stops
  // before it is finished.
  let retry_at = now_ms() + app.settings.retry_minutes * 60_000;
  let english = [LANGUAGES[1].to_string()];
  let _ = app.store.open_page(document_id, Some(lead.id), &english, &[], Some(retry_at));
  let mut finishing = false;
  for item in &items {
    match app.store.file(item.id, &filed) {
      Ok(released) => finishing |= released && item.id == lead.id,
      Err(why) => {
        let why = format!("item {}'s filing was not kept: {why}", item.id);
        return fail(&app, run, &lead, Some(run_id), "failed", outcome.as_deref(), &why).await;
      }
    }
  }
  if !finishing {
    // The lead was dismissed while its run went on: nobody is told, and its gathering stands filed.
    let _ = app.store.finished(lead.id, document_id);
    return;
  }
  let Some(_held) = app.pages.hold(document_id) else {
    return;
  };
  if let Some(page) = finish(&app, owner, run_id, &lead, &filed, &source).await {
    report(&app, &category, run_id, &lead, &filed, &page, &exposure).await;
  }
}

/// What an advisory's document says it touches; nothing for another shape.
// The calendar event's id a topic's dated finding is written under: its topic and a digest of its title and
// its start, so the same finding written by a later run is the same event. The digest is FNV-1a over the
// bytes, the same on every machine and every build.
fn event_id(category: &str, title: &str, start: &str) -> String {
  let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
  for byte in title.bytes().chain(*b"\n").chain(start.bytes()) {
    digest ^= u64::from(byte);
    digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
  }
  format!("topic-{category}-{digest:016x}")
}

/// A topic's dated findings written to the calendar it names (docs/design.md, 「Categories」): each row of
/// its report's events table one event, keyed so a finding written again changes nothing. A row whose dates
/// do not read, and a write the calendar refuses, is said in the log; neither fails the run, whose document
/// stands whatever the calendar took.
async fn write_events(app: &App, category: &Category, owner: Option<Owner>, content: &str) {
  let Some(calendar) = &category.calendar else { return };
  if app.peers.lacks(AGENDA).await {
    return;
  }
  let Some(owner) = owner else {
    eprintln!("bmo-research: topic {} names no owner, so no calendar is written for it", category.name);
    return;
  };
  let (events, unread) = reading::events(content, &words::document().events);
  for title in unread {
    eprintln!(
      "bmo-research: topic {}: the dates of {title} do not read, so it was not written",
      category.name
    );
  }
  for event in events {
    let description = [event.place.clone(), event.source.clone()]
      .into_iter()
      .flatten()
      .collect::<Vec<_>>()
      .join("\n");
    let body = serde_json::json!({
      "id": event_id(&category.name, &event.title, &event.start),
      "calendarId": calendar.calendar_id,
      "title": event.title,
      "description": description,
      "start": event.start,
      "end": event.end,
      "allDay": event.all_day,
    });
    if let Err(why) = app.peers.write_event(&calendar.realm, owner, &body).await {
      eprintln!(
        "bmo-research: topic {}: {} was not written to the calendar: {why}",
        category.name, event.title
      );
    }
  }
}

fn exposure_of(lead: &Item, source: &Source) -> Exposure {
  match lead.shape {
    Shape::Advisory => reading::exposure(&source.drawn.body, &words::document().advisory),
    _ => Exposure::default(),
  }
}

/// A finished page's report: told to every recipient once the page is whole while its item stands
/// `finishing`, the run's log saying so under `told`; while it lacks a part, the run's log saying under `filed`
/// what it waits on each time that changes. A page whose report was told before is not told again.
async fn report(
  app: &App,
  category: &Category,
  run: i64,
  lead: &Item,
  filed: &Filed,
  page: &Finished,
  exposure: &Exposure,
) {
  let Some(finishing) = crate::unread(&format!("item {} was not read", lead.id), app.store.item(lead.id))
    .map(|item| item.state == ItemState::Finishing)
  else {
    return;
  };
  let every = app.settings.retry_minutes;
  match page.korean.as_ref().filter(|_| page.pending.is_empty()) {
    None if page.changed => {
      let lacks = lacking_said(&page.pending);
      let said = if finishing {
        format!(
          "The report waits for its page, which lacks {lacks}; what it lacks is asked again every {every} \
           minutes until it is had, and the report is told once the page is whole."
        )
      } else {
        format!(
          "The page lacks {lacks}, asked again every {every} minutes until it is had; its report was told before."
        )
      };
      let _ = app.store.log_research(run, "filed", &said);
    }
    None => {}
    Some(korean) if finishing => {
      let parent = match parent_korean_title(app, lead) {
        Ok(parent) => parent,
        Err(why) => return eprintln!("bmo-research: item {} is not told yet: {why}", lead.id),
      };
      if crate::unread(
        &format!("item {}'s finishing was not kept", lead.id),
        app.store.finished(lead.id, filed.document_id),
      ) == Some(true)
      {
        tell(app, category, lead, filed, (korean, parent.as_deref()), exposure).await;
        let _ = app.store.log_research(run, "told", "The page is whole, and its report was told.");
      }
    }
    Some(_) if page.changed => {
      let _ = app.store.log_research(run, "filed", "The page is whole; its report was told before.");
    }
    Some(_) => {}
  }
}

/// An interrupted try (`docs/api.md`, 「The deep dive」): something the run needs could not be reached or was
/// taken away, so the try is not counted and its items go back as they stood, asked again on the next pass.
fn interrupt(app: &App, run: i64, lead: &Item, state: &str, outcome: Option<&str>, why: &str) {
  let error = format!("{why}, so the try is not counted");
  eprintln!("bmo-research: item {}: {error}", lead.id);
  let _ = app.store.requeue(run, state, outcome, &error, app.settings.retries);
}

/// A failed try: the card's is interrupted instead; any other is counted and its items wait again after
/// `retry_minutes`, `stuck` once the lead's tries pass `retries`. The stuck telling is not made here: it is
/// made by `repair`, once the repair's filing outcome is known, so the recipients are told the truth about
/// whether the repair reached the queue.
async fn fail(
  app: &App,
  run: i64,
  lead: &Item,
  research: Option<i64>,
  state: &str,
  outcome: Option<&str>,
  why: &str,
) {
  if let Some(gone) = engine::evicted(app, research).await {
    return interrupt(app, run, lead, state, outcome, &format!("{why}; {gone}"));
  }
  let _ = app.store.end_run(run, state, outcome, Some(why));
  let Some(tries) =
    crate::unread(&format!("item {} was not read", lead.id), app.store.item(lead.id)).map(|i| i.tries)
  else {
    return;
  };
  let stuck = tries > app.settings.retries;
  let retry_at = now_ms() + app.settings.retry_minutes * 60_000;
  let Some(moved) = crate::unread(
    &format!("run {run}'s failed try was not kept"),
    app.store.fail_try(run, why, retry_at, stuck),
  ) else {
    return;
  };
  if tries == app.settings.retries + 1 && moved.contains(&lead.id) {
    eprintln!("bmo-research: item {} is stuck after {tries} tries: {why}", lead.id);
  }
}
