//! The deep dive and its notices (`docs/api.md`, 「The deep dive」, 「The page」 and 「The notices」): the next
//! try on a road picked among the running categories, asked of the runner as that road's research, read until
//! it closes, its result read and its items filed, its page finished with its Korean
//! side and its narrations, then checked once and each of the check's fixes applied to the part it names
//! alone, and every recipient told once the page is whole; what a page still lacks asked again on every retry
//! wait until it is had, each part alone; a try asked again continuing from what the run before it wrote, or
//! taking up the document it filed; an interrupted try put back uncounted and asked again at once, a failed
//! one counted and waited, and an item stuck past its retries handed to the repair worker.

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
use crate::peers::{Peers, Synthesis};
use crate::pull::{self, Road};
use crate::reading::{self, Exposure};
use crate::runner::{self, Filing, PageAsk, Refused};
use crate::store::{Filed, PageCheck, Store, now_ms};
use crate::translation::{self, English, Rendering};
use crate::words::{self, fill};

/// The most characters the voice unit speaks in one text; it refuses a longer one.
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

/// How many of the latest research run's log lines a repair carries.
const REPAIR_LOG_LINES: usize = 20;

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
        let app = app.clone();
        tokio::spawn(async move { carry(app, run.id, Some(run_id)).await });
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
    if category.state == Running::Stopped || self::road(app, &category) != *road {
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

/// The provider and the model a category's tries go out on: its own, else the settings' road.
pub fn road(app: &App, category: &Category) -> (String, String) {
  (
    category.provider.clone().unwrap_or_else(|| app.settings.road.provider.clone()),
    category.model.clone().unwrap_or_else(|| app.settings.road.model.clone()),
  )
}

/// The Korean title of the document a follow-up follows from, where its page has a Korean side.
fn parent_korean_title(app: &App, item: &Item) -> Result<Option<String>, String> {
  let Some(document) = item.origin.document_id else {
    return Ok(None);
  };
  let rendering = app.store.rendering(document).map_err(|why| {
    format!(
      "the Korean side of document {document}, which item {} follows, was not read: {why}",
      item.id
    )
  })?;
  Ok(rendering.map(|rendering| rendering.title))
}

/// The line under an item's page's title saying where its research came from, in one language, the parent's
/// Korean title named on the Korean side; none for a brief, which its category's sources gather.
fn origin_of(app: &App, item: &Item, code: &str) -> Result<Option<String>, String> {
  if item.shape == Shape::Brief {
    return Ok(None);
  }
  let title = if code == LANGUAGES[0] { parent_korean_title(app, item)? } else { None };
  Ok(page::origin_line(item, code, title.as_deref()))
}

/// The question a try is asked: one item's shape with its name, address and origin, an advisory's with the
/// stack its owner reaches, a brief's with every item it gathers.
fn question(
  app: &App,
  category: &Category,
  items: &[Item],
  inventory: &[crate::stack::Recorded],
) -> Result<String, String> {
  let lead = &items[0];
  let address = lead.address.clone().unwrap_or_default();
  let origin = origin_of(app, lead, LANGUAGES[1])?.unwrap_or_default();
  match lead.shape {
    Shape::Brief => {
      let lines: Vec<String> = items
        .iter()
        .map(|i| format!("- {} — {}", i.name, i.address.clone().unwrap_or_default()))
        .collect();
      Ok(words::question(Shape::Brief, &[("items", &lines.join("\n"))]))
    }
    Shape::Topic => {
      let instruction = category
        .instruction
        .clone()
        .ok_or_else(|| format!("the topic category {} names no instruction", category.name))?;
      // The standing item is the topic itself; every other item is something its sources turned up.
      let prefix = standing_key(&lead.category_name);
      let lines: Vec<String> = items
        .iter()
        .filter(|i| !i.key.starts_with(&prefix))
        .map(|i| format!("- {} — {}", i.name, i.address.clone().unwrap_or_default()))
        .collect();
      let topic = &words::document().topic;
      let found = match lines.is_empty() {
        true => String::new(),
        false => words::fill(&topic.items, &[("items", &lines.join("\n"))]),
      };
      let dated = match category.calendar.is_some() {
        true => topic.events.clone(),
        false => String::new(),
      };
      Ok(words::question(
        Shape::Topic,
        &[("instruction", instruction.trim()), ("items", &found), ("events", &dated)],
      ))
    }
    Shape::Advisory => {
      let floor = crate::stack::age_floor(inventory);
      let block = crate::stack::block(inventory);
      let floor_text = crate::stack::floor_text(floor.as_ref());
      Ok(words::question(
        Shape::Advisory,
        &[
          ("name", &lead.name),
          ("address", &address),
          ("origin", &origin),
          ("stack", &block),
          ("floor", &floor_text),
        ],
      ))
    }
    Shape::Investigation => {
      let prior = prior_lines(&prior_reports(app, lead)?)?;
      Ok(words::question(
        Shape::Investigation,
        &[("name", &lead.name), ("address", &address), ("origin", &origin), ("prior", &prior)],
      ))
    }
    shape => Ok(words::question(
      shape,
      &[("name", &lead.name), ("address", &address), ("origin", &origin)],
    )),
  }
}

/// The most earlier reports an investigation's brief brings, the nearest by subject.
const PRIOR_MOST: usize = 4;

/// The words that name nothing of a subject: the shape a report takes, and the words an English title
/// carries for every subject alike.
const PRIOR_COMMON: [&str; 16] = [
  "a",
  "an",
  "and",
  "advisory",
  "brief",
  "for",
  "how",
  "in",
  "investigation",
  "manual",
  "of",
  "on",
  "report",
  "the",
  "to",
  "what",
];

/// The earlier reports an investigation's brief brings: its category's reported items nearest by subject,
/// selected by their titles and subjects and at most `PRIOR_MOST`. A category holding no reported item
/// answers none.
fn prior_reports(app: &App, lead: &Item) -> Result<Vec<Item>, String> {
  let reported = app
    .store
    .reported(&lead.category_name)
    .map_err(|why| format!("category {}'s reported items were not read: {why:?}", lead.category_name))?;
  let terms = subject_terms(lead);
  let same_maker = |item: &Item| {
    item
      .maker
      .as_deref()
      .zip(lead.maker.as_deref())
      .is_some_and(|(one, other)| one.eq_ignore_ascii_case(other))
  };
  let mut ranked: Vec<(usize, Item)> = reported
    .into_iter()
    .filter(|item| item.id != lead.id)
    .map(|item| {
      let shared: usize = terms
        .intersection(&subject_terms(&item))
        .map(|term| if term.chars().count() >= 4 { 3 } else { 2 })
        .sum();
      (shared + if same_maker(&item) { 2 } else { 0 }, item)
    })
    .collect();
  ranked.sort_by(|(score, item), (other, other_item)| other.cmp(score).then(other_item.id.cmp(&item.id)));
  ranked.truncate(PRIOR_MOST);
  Ok(ranked.into_iter().map(|(_, item)| item).collect())
}

/// The terms a subject is known by: its name, its key, its maker and the head its report was given, each
/// kept whole and split where letters meet digits, so one model family's versions share `qwen`, less the
/// words every report shares.
fn subject_terms(item: &Item) -> HashSet<String> {
  let texts = [
    Some(item.name.as_str()),
    Some(item.key.as_str()),
    item.maker.as_deref(),
    item.title.as_deref(),
  ];
  let mut terms = HashSet::new();
  for text in texts.into_iter().flatten() {
    for word in text.split(|c: char| !c.is_alphanumeric()) {
      let word = word.to_lowercase();
      if subject_word(&word) {
        terms.insert(word.clone());
      }
      let mut letters = String::new();
      for c in word.chars() {
        match c.is_alphabetic() {
          true => letters.push(c),
          false => {
            if subject_word(&letters) {
              terms.insert(std::mem::take(&mut letters));
            }
            letters.clear();
          }
        }
      }
      if subject_word(&letters) {
        terms.insert(letters);
      }
    }
  }
  terms
}

/// Whether a word names part of a subject: two letters at least, no figure alone, and none of the words
/// every report shares.
fn subject_word(word: &str) -> bool {
  word.chars().count() >= 2 && !PRIOR_COMMON.contains(&word) && !word.chars().all(|c| c.is_ascii_digit())
}

/// The lines an investigation's brief gives its category's earlier reports, each by its document number,
/// title, subject and live link, or the one line saying none stands.
fn prior_lines(priors: &[Item]) -> Result<String, String> {
  if priors.is_empty() {
    return Ok("None. No earlier report in this category stands.".to_owned());
  }
  let lines = priors
    .iter()
    .map(|item| {
      let held = |value: &Option<String>| {
        value.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
      };
      let (Some(document), Some(title), Some(url)) =
        (item.document_id, held(&item.title), held(&item.share_url))
      else {
        return Err(format!(
          "the reported item {} ({}) holds no document, title or share link to list",
          item.id, item.name
        ));
      };
      Ok(format!("- document {document} \"{title}\" — {}, {url}", item.name))
    })
    .collect::<Result<Vec<String>, String>>()?;
  Ok(lines.join("\n"))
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
      let (provider, model) = road(&app, &category);
      let query = match question(&app, &category, &items, &inventory) {
        Ok(query) => query,
        Err(why) => return fail(&app, run, &lead, None, "refused", None, &why).await,
      };
      let ask = ResearchRunAsk {
        key: runner::SEARCH.to_string(),
        query,
        provider: Some(provider),
        model: Some(model),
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

/// The key a narration's synthesis is asked under, so the voice unit answers a repeat with the synthesis it
/// holds for it: the page's document and the narration's language, and how often the narration was asked anew
/// where it was.
pub fn synthesis_key(document_id: i64, code: &str, renewed: i64) -> String {
  match renewed {
    0 => format!("research:{document_id}:{code}"),
    n => format!("research:{document_id}:{code}:{n}"),
  }
}

/// A text as the voice unit can speak it: whole where it holds at most `most` characters, else up to the last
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
/// one did.
pub async fn narration(
  app: &App,
  owner: Owner,
  (run, document_id): (i64, i64),
  (code, speech): (&str, Speech<'_>),
  name: &str,
  role: Option<&str>,
  asked_by: Option<&str>,
) -> Result<(), String> {
  if app.peers.attached(owner, document_id, name).await? {
    let _ = app.store.forget_synthesis(document_id, code);
    return Ok(());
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
  if ended != Synthesis::Done {
    app.store.forget_synthesis(document_id, code)?;
    app.store.renew_narration(document_id, code)?;
    let how = if ended == Synthesis::Gone { "is gone" } else { "failed" };
    return Err(format!("the voice unit's synthesis {id} of {size} characters {how}"));
  }
  let (bytes, media_type) = app.peers.synthesis_sound(id).await?;
  app.peers.attach(owner, document_id, name, &media_type, role, &bytes).await?;
  app.store.forget_synthesis(document_id, code)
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
    html: page::compose_with(&sides, &sounds, figures),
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
    .artifact_send(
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
    .artifact_send(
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
  let items = match app.store.filed_pages() {
    Ok(items) => items,
    Err(why) => {
      eprintln!("bmo-research: the filed pages could not be read: {why}");
      return 0;
    }
  };
  let (mut set, mut set_aside) = (0, 0);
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
        set_aside += again.set_aside as usize;
      }
      Err(why) => {
        eprintln!("bmo-research: item {}'s page {document_id} was not drawn again: {why}", item.id)
      }
    }
  }
  eprintln!("bmo-research: {set} filed pages were drawn again");
  eprintln!("bmo-research: {set_aside} Korean sides that did not agree with their English were set aside");
  set
}

/// The owner a page's calls of the archive act for: the account or the unit its run was asked for; a run that
/// names neither files nothing (`docs/runner.md`, 「The document」).
fn page_owner(app: &App, run_id: i64) -> Result<Owner, String> {
  let row = app.store.research_run(run_id).map_err(|why| why.to_string())?;
  crate::relations::owning(row.owner)
}

/// Whether a page's document is gone, the page closed as failed where it is (`docs/runner.md`, 「The page」):
/// read with the artifact service's `GET /documents/{id}`, and on its 404 the page closed, never asked again,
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
      let why = format!("its document {document_id} is gone: the artifact service answers 404 for it");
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

/// What drawing a filed page again did: whether the page was set, and whether its Korean side was set aside.
struct DrawnAgain {
  set: bool,
  set_aside: bool,
}

/// An item's filed page drawn again from what is had of it — its English body as its check left it, its
/// Korean side kept and its narrations by the names their sounds are kept under — and set where its HTML or
/// its labels differ from what the archive keeps. A Korean side that does not agree with its English is set
/// aside first, the parts of it that still agree kept, and the page drawn without it, its labels saying it
/// lacks its Korean side (`docs/api.md`, 「The page」).
async fn drawn_again(
  app: &App,
  owner: Owner,
  item: &Item,
  document_id: i64,
  run_id: i64,
) -> Result<DrawnAgain, String> {
  let source = source(app, run_id)?;
  let mut rendering = match item.languages.iter().any(|code| code == LANGUAGES[0]) {
    true => app.store.rendering(document_id)?,
    false => None,
  };
  let english = english_body(app, item, document_id, &source)?;
  let mut item = item.clone();
  let mut set_aside = false;
  if let Some(korean) = rendering.as_ref() {
    let made_of = English {
      name: &item.name,
      title: &source.title,
      description: source.drawn.description.as_deref(),
      body: &english,
    };
    if !translation::agrees(&made_of, korean) {
      let kept = translation::keep_agreeing(app, document_id, &made_of, korean);
      app.store.set_aside_korean(document_id, now_ms())?;
      eprintln!(
        "bmo-research: item {}'s Korean side did not agree with its English and was set aside, {kept} of its \
         parts kept",
        item.id
      );
      item = app.store.item(item.id).map_err(|why| why.to_string())?;
      rendering = None;
      set_aside = true;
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
      set_aside,
    });
  }
  set_page(app, owner, document_id, &drawn).await?;
  Ok(DrawnAgain {
    set: true,
    set_aside,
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
      Ok(()) => {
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

/// An item's page finished as far as it can be now: its Korean side asked where it lacks one, the parts had
/// before kept; each narration its script allows asked and attached where it lacks it; once whole, its one
/// check asked while its items stand `finishing`, and each of the check's fixes not yet applied applied to
/// the part it names alone, the narrations a fix had made again made; the page drawn again with what was had,
/// and what it still lacks kept, to be asked again `retry_minutes` from now. Answers how it stands, or none
/// where the store could not be read. The archive is called for `owner`, the run's.
async fn finish(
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
  let ask_korean = rendering.is_none();
  let mut english = crate::unread(
    &format!("item {}'s English body was not read", lead.id),
    english_body(app, lead, document_id, source),
  )?;
  let script = crate::unread(
    &format!("item {}'s English script was not read", lead.id),
    english_script(app, document_id, source),
  )?;
  let lacking = LANGUAGES.into_iter().any(|code| !state.narrations.iter().any(|had| had == code));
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
    let fallback = words::page().title(LANGUAGES[0], lead.shape, &lead.name);
    match translation::render(app, document_id, &english, &fallback).await {
      Ok(korean) => {
        rendering = Some(korean);
        fresh = true;
      }
      Err(why) => {
        eprintln!("bmo-research: item {}'s Korean side is pending: {why}", lead.id);
        let _ = app.store.log_research(run, "filed", &format!("The Korean side is pending: {why}"));
      }
    }
  }
  let page = (run, lead, document_id);
  let mut sounds: Vec<String> = state.narrations.clone();
  let (mut heard, mut unheard) =
    make_sounds(app, owner, page, (script.as_deref(), check.as_ref()), &LANGUAGES, &mut sounds).await;
  unheard = unheard.or(missing);
  let whole = LANGUAGES.iter().all(|code| sounds.iter().any(|had| had == code));
  if checking
    && check.is_none()
    && whole
    && let Some(korean) = rendering.as_ref()
  {
    check = ask_check(app, page, source, &english, korean, script.as_deref()).await;
  }
  let before = rendering.clone();
  let mut fixed = Vec::new();
  let fixing = sounds.clone();
  if let (Some(had), Some(korean)) = (check.as_mut(), rendering.as_mut()) {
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
        rendering = if fresh { None } else { before };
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
  if rendering.is_none() {
    pending.push(KOREAN.to_string());
  }
  for code in LANGUAGES.into_iter().filter(|code| !sounds.iter().any(|had| had == code)) {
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
async fn render_again(app: Arc<App>, item: Item) {
  let (Some(document_id), Some(run_id)) = (item.document_id, item.run_id) else {
    return;
  };
  let Some(_held) = app.pages.hold(document_id) else {
    return;
  };
  let owner = match page_owner(&app, run_id) {
    Ok(owner) => owner,
    Err(why) => {
      eprintln!("bmo-research: item {}'s page cannot be drawn again now: {why}", item.id);
      let next = now_ms() + app.settings.retry_minutes * 60_000;
      let _ = app.store.pend_page(document_id, &item.pending, Some(next));
      return;
    }
  };
  if gone(&app, owner, run_id, document_id).await {
    return;
  }
  let source = match source(&app, run_id) {
    Ok(source) => source,
    Err(why) => {
      eprintln!("bmo-research: item {}'s page cannot be drawn again now: {why}", item.id);
      let next = now_ms() + app.settings.retry_minutes * 60_000;
      let _ = app.store.pend_page(document_id, &item.pending, Some(next));
      return;
    }
  };
  let filed = match filed_of(&item, document_id) {
    Ok(filed) => filed,
    Err(why) => {
      eprintln!("bmo-research: item {}'s page cannot be drawn again now: {why}", item.id);
      let next = now_ms() + app.settings.retry_minutes * 60_000;
      let _ = app.store.pend_page(document_id, &item.pending, Some(next));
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

/// A failed try: the arbiter's is interrupted instead; any other is counted and its items wait again after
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

/// A repair filed in the job service for the stuck items of each research run that hold none, and for each
/// stuck item with no run, the job item's number kept on each (`docs/api.md`, 「The repair」). The category's
/// recipients are told the outcome here, once the filing is known: 「handed off to the helper」 when the repair
/// reached the queue, and 「the repair failed」 when it did not. The telling is made once per stuck stretch —
/// a repair that is filed leaves the unrepaired set, so it is not told again; a filing that fails is told
/// once for each group and then kept quiet while it keeps failing (`Repairs`). A stopped category's stuck items are
/// left as they stand: no repair is filed for them and its recipients are told nothing, since no try asks
/// them again until the category runs again.
pub async fn repair(app: &App) {
  let mut groups: Vec<Vec<Item>> = Vec::new();
  let Some(unrepaired) = crate::unread("the unrepaired items were not read", app.store.unrepaired()) else {
    return;
  };
  app.repairs.keep_only(&unrepaired.iter().map(|item| item.id).collect());
  for item in unrepaired {
    if stopped(app, &item.category_name) != Some(false) {
      continue;
    }
    match groups.iter_mut().find(|group| item.run_id.is_some() && group[0].run_id == item.run_id) {
      Some(group) => group.push(item),
      None => groups.push(vec![item]),
    }
  }
  for group in groups {
    let lead = group[0].clone();
    let filed = match repair_item(app, &group) {
      Ok(item) => app.peers.file_item(&item).await,
      Err(why) => Err(why),
    };
    match filed {
      Ok(job_item) => {
        app.repairs.filed(lead.id);
        let ids: Vec<i64> = group.iter().map(|item| item.id).collect();
        eprintln!(
          "bmo-research: item {} is stuck; repair {job_item} was filed for the repair worker",
          ids[0]
        );
        let _ = app.store.keep_repair(&ids, job_item);
        tell_stuck(app, &lead, &words::report().stuck, "stuck").await;
      }
      Err(why) => {
        if app.repairs.failed(lead.id, why) {
          tell_stuck(app, &lead, &words::report().stuck_failed, "stuck_failed").await;
        }
      }
    }
  }
}

/// Tell the stuck item's category's recipients the notice, with the item's name and tries set in.
async fn tell_stuck(app: &App, lead: &Item, notice_words: &str, kind: &str) {
  let Some(category) = crate::unread(
    &format!(
      "item {}'s category {} was not read, so its stuck notice is not told",
      lead.id, lead.category_name
    ),
    app.store.category(&lead.category_name),
  ) else {
    return;
  };
  let notice = fill(notice_words, &[("name", &lead.name), ("tries", &lead.tries.to_string())]);
  notify(app, &category, lead, &notice, kind).await;
}

/// The job item a stuck group's repair is filed as: the words of `prompts/repair.toml` with the evidence set
/// in, for the settings' queue, worker and labels.
fn repair_item(app: &App, group: &[Item]) -> Result<Value, String> {
  let words = words::repair();
  let lead = &group[0];
  let mut labels = serde_json::Map::new();
  for label in &app.settings.job.labels {
    match label.split_once('=') {
      Some((key, value)) if !key.trim().is_empty() && !value.trim().is_empty() => {
        labels.insert(key.trim().to_owned(), json!(value.trim()));
      }
      _ => return Err(format!("the job label {label} is no key=value")),
    }
  }
  labels.insert("research-item".into(), json!(lead.id.to_string()));
  let items: Vec<String> = group
    .iter()
    .map(|item| {
      fill(
        &words.item,
        &[
          ("id", &item.id.to_string()),
          ("name", &item.name),
          ("address", item.address.as_deref().unwrap_or("none")),
          ("category", &item.category_name),
          ("shape", item.shape.as_str()),
          ("tries", &item.tries.to_string()),
          ("error", item.error.as_deref().unwrap_or("none")),
        ],
      )
    })
    .collect();
  let tries = app
    .store
    .runs(Some(lead.id), None, None, 10)
    .map(|page| page.items)
    .map_err(|why| format!("item {}'s tries were not read: {why:?}", lead.id))?;
  let runs: Vec<String> = tries
    .iter()
    .map(|attempt| {
      let run = attempt.run_id.map_or("none".to_string(), |id| id.to_string());
      let state = match attempt.outcome.as_deref() {
        Some(outcome) => format!("{} ({outcome})", attempt.state),
        None => attempt.state.clone(),
      };
      fill(
        &words.attempt,
        &[
          ("try", &attempt.attempt.to_string()),
          ("run", &run),
          ("state", &state),
          ("error", attempt.error.as_deref().unwrap_or("none")),
        ],
      )
    })
    .collect();
  let latest = lead.run_id.or_else(|| tries.iter().find_map(|attempt| attempt.run_id));
  let lines = match latest {
    Some(run) => app
      .store
      .research_log(run)
      .map_err(|why| format!("run {run}'s log was not read: {why:?}"))?,
    None => Vec::new(),
  };
  let log: Vec<String> = lines
    .iter()
    .skip(lines.len().saturating_sub(REPAIR_LOG_LINES))
    .map(|line| fill(&words.line, &[("kind", &line.kind), ("text", &line.text)]))
    .collect();
  let log = if log.is_empty() { words.no_log.clone() } else { log.join("\n") };
  let id = lead.id.to_string();
  let run = latest.map_or("none".to_string(), |run| run.to_string());
  let address = format!("http://{}", app.settings.listen);
  let goal = fill(
    &words.goal,
    &[
      ("items", &items.join("\n")),
      ("tries", &lead.tries.to_string()),
      ("runs", &runs.join("\n")),
      ("run", &run),
      ("log", &log),
      ("id", &id),
      ("address", &address),
    ],
  );
  Ok(json!({
    "title": fill(&words.title, &[("id", &id), ("name", &lead.name)]),
    "goal": goal,
    "queueName": app.settings.job.queue,
    "assigneeName": app.settings.job.assignee,
    "labels": labels,
  }))
}

/// The notice a whole page's recipients hear: the line of the page's Korean side and its one link, naming the
/// document a follow-up follows from by `parent`, its Korean title, else the title the item keeps, else its
/// number; then for a `fit` item what its recipient needs to act.
pub fn notice(lead: &Item, filed: &Filed, korean: &Rendering, parent: Option<&str>) -> String {
  let words = words::report();
  let summary = reading::first_sentence(korean.description.as_deref().unwrap_or_default());
  let origin = &lead.origin;
  let follows = match (origin.kind, parent.or(origin.title.as_deref()), origin.document_id) {
    (OriginKind::FollowUp, Some(title), _) if !title.trim().is_empty() => {
      fill(&words.follows, &[("parent", title.trim())])
    }
    (OriginKind::FollowUp, _, Some(document)) => {
      fill(&words.follows_document, &[("document", &document.to_string())])
    }
    _ => String::new(),
  };
  let mut lines = vec![fill(
    &words.line,
    &[
      ("title", &korean.title),
      ("follows", &follows),
      ("summary", &summary),
      ("link", &filed.share_url),
    ],
  )];
  lines.extend(acting(lead, filed));
  lines.join("\n")
}

/// What a `fit` item's recipient needs to act on it; nothing for another item.
fn acting(lead: &Item, filed: &Filed) -> Vec<String> {
  let words = words::report();
  let mut lines = Vec::new();
  if filed.fit {
    match lead.shape {
      Shape::Advisory => {
        lines.push(fill(&words.touches, &[("touches", filed.touches.as_deref().unwrap_or_default())]))
      }
      _ => lines.push(words.fit.clone()),
    }
    lines.push(fill(&words.name, &[("name", &lead.name)]));
    if let Some(plan) = &filed.plan {
      lines.push(fill(&words.plan, &[("plan", plan)]));
    }
  }
  lines
}

/// Every recipient told of a filed item, and for an advisory each touched repository's worker its part.
async fn tell(
  app: &App,
  category: &Category,
  lead: &Item,
  filed: &Filed,
  (korean, parent): (&Rendering, Option<&str>),
  exposure: &Exposure,
) {
  notify(app, category, lead, &notice(lead, filed, korean, parent), "report").await;
  if lead.shape != Shape::Advisory {
    return;
  }
  let Some(stack) = crate::unread("the stack was not read", app.store.stack()) else {
    return;
  };
  let words = words::report();
  for repository in exposure.repositories() {
    let mut workers: Vec<String> = stack
      .iter()
      .filter(|row| row.repository.as_deref() == Some(repository.as_str()))
      .filter_map(|row| row.worker.clone())
      .filter(|w| !w.is_empty())
      .collect();
    workers.sort();
    workers.dedup();
    if workers.is_empty() {
      continue;
    }
    let rows: Vec<String> = exposure
      .touches
      .iter()
      .filter(|t| t.repository.as_deref() == Some(repository.as_str()))
      .map(|t| {
        format!("- {} {} {}", t.component, t.version, t.host.clone().unwrap_or_default())
          .trim_end()
          .to_string()
      })
      .collect();
    let part = fill(
      &words.worker,
      &[
        ("name", &lead.name),
        ("repository", &repository),
        ("rows", &rows.join("\n")),
        ("link", &filed.share_url),
        ("plan", filed.plan.as_deref().unwrap_or_default()),
      ],
    );
    for worker in workers {
      tell_agent(app, &worker, &part, lead.id, "part");
    }
  }
}

/// A notice told to an agent on a task of its own, so the dive goes on while the agent's run works: the report
/// row is kept once the run ends, however long that takes.
fn tell_agent(app: &App, agent: &str, notice: &str, item: i64, kind: &str) {
  let (peers, store) = (app.peers.clone(), app.store.clone());
  let (agent, notice, kind) = (agent.to_string(), notice.to_string(), kind.to_string());
  tokio::spawn(async move {
    let said = tell_by_run((&peers, &store), &agent, &notice, item, &kind).await;
    if let Err(why) = &said {
      eprintln!("bmo-research: agent {agent} refused item {item}: {why}");
    }
    let _ = store.keep_report(item, &format!("agent:{agent}"), &kind, None, said.err().as_deref());
  });
}

/// The role a notice to an agent runs as.
pub const NOTICE_ROLE: &str = "worker";

/// The source a notice's slot is asked under.
const NOTICE_SOURCE: &str = "notice";

/// What a notice holds of agency under these kinds, kept under its item: its slot's token and its session.
pub const NOTICE_SLOT: &str = "notice-slot";
pub const NOTICE_SESSION: &str = "notice-session";

/// The notice's lock on one checkout, as agency answers its slot request: its token, its state, and who gave it
/// back and why where it was given back before the notice was told. A notice is the one research work that
/// stands in a role's line: its slot is the checkout's lock, not a place to run a model in, and it keeps a job
/// out of the checkout the notice is being read in (`docs/runner.md`, 「The notices」).
struct Notice {
  token: String,
  state: String,
  ended_by: Option<String>,
  outcome: Option<String>,
}

impl Notice {
  fn of(said: &Value) -> Option<Notice> {
    let text = |field: &str| said[field].as_str().filter(|value| !value.is_empty());
    Some(Notice {
      token: text("token")?.to_owned(),
      state: text("state").unwrap_or_default().to_owned(),
      ended_by: text("endedBy").map(str::to_owned),
      outcome: text("outcome").map(str::to_owned),
    })
  }

  /// The lock as an admission answers it: let in under `request`, else standing or given back in the `state`
  /// the answer names.
  fn moved(&mut self, said: &Value) {
    if let Some(held) = said.get("request").and_then(Notice::of) {
      *self = held;
      return;
    }
    let text = |field: &str| said[field].as_str().filter(|value| !value.is_empty()).map(str::to_owned);
    if let Some(state) = text("state") {
      self.state = state;
    }
    self.ended_by = text("endedBy");
    self.outcome = text("outcome");
  }

  fn let_in(&self) -> bool {
    self.state == "active"
  }

  fn given_back(&self) -> bool {
    matches!(self.state.as_str(), "released" | "cancelled")
  }

  /// Why a lock given back before the notice got the checkout ended the telling.
  fn words(&self) -> String {
    let by = self.ended_by.as_deref().unwrap_or("agency");
    match self.outcome.as_deref() {
      Some(outcome) => format!("the notice's lock was {} by {by}: {outcome}", self.state),
      None => format!("the notice's lock was {} by {by}", self.state),
    }
  }
}

/// The notice's lock given back with the word its telling came to, its hold let go once agency answered;
/// asked again while agency is away, so a hold is let go only once it was given back
/// (`docs/runner.md`, 「Agency away」).
async fn give_back_notice(
  (peers, store): (&Peers, &Store),
  item: i64,
  token: &str,
  outcome: &str,
  cancel: bool,
) {
  let outcome: String = outcome.chars().take(300).collect();
  let mut change = json!({ "state": "finished", "outcome": outcome });
  if cancel {
    change["cancel"] = json!(true);
  }
  if let Err(fault) = peers.move_slot(token, &change).await {
    eprintln!("bmo-research: the notice's lock {token} held under {item} was not given back: {fault}");
    if fault.away {
      return;
    }
  }
  let _ = store.let_go(item, NOTICE_SLOT, token);
}

/// A notice told to an agent by one run of agency's worker role at its repository's checkout (`docs/api.md`,
/// 「The notices」): a lock asked at the checkout under a key drawn for it and waited for however long the
/// role's line takes, a session started on it, which agency binds the slot to, the notice sent as the turn and
/// waited on until it ends, the session ended, which gives the slot back with it, and the slot finished. Each
/// is kept under the item while it stands, so a restart gives it back. Answers why it was not told, where it
/// was not.
pub async fn tell_by_run(
  (peers, store): (&Peers, &Store),
  agent: &str,
  notice: &str,
  item: i64,
  kind: &str,
) -> Result<(), String> {
  let repository = peers
    .repository(agent)
    .await
    .map_err(|fault| format!("agency named no repository {agent}: {fault}"))?;
  let checkout = repository["path"]
    .as_str()
    .filter(|path| !path.is_empty())
    .ok_or_else(|| format!("agency named no checkout of the repository {agent}"))?;
  let mut drawn = [0u8; 8];
  getrandom::fill(&mut drawn).map_err(|e| format!("no key could be drawn for the notice's slot: {e}"))?;
  let drawn: String = drawn.iter().map(|b| format!("{b:02x}")).collect();
  let asked = json!({
    "requestKey": format!("research:notice:{item}:{agent}:{drawn}"),
    "owner": format!("research:notice:{item}"),
    "role": NOTICE_ROLE,
    "source": NOTICE_SOURCE,
    "path": checkout,
    "placeKey": agent,
    "title": format!("research {kind} notice to {agent}"),
  });
  let said = peers
    .ask_slot(&asked)
    .await
    .map_err(|fault| format!("agency gave the notice no slot: {fault}"))?;
  let mut slot =
    Notice::of(&said).ok_or_else(|| "agency answered the notice's slot with no token".to_string())?;
  let _ = store.hold(item, NOTICE_SLOT, &slot.token);
  let mut session = None;
  let told = async {
    while !slot.let_in() {
      if slot.given_back() {
        return Err(slot.words());
      }
      tokio::time::sleep(runner::LOOK_EVERY).await;
      match peers.move_slot(&slot.token, &json!({})).await {
        Ok(said) => slot.moved(&said),
        Err(fault) => return Err(format!("the notice's slot could not be let in: {fault}")),
      }
    }
    let started = peers
      .start_session(&json!({ "scope": "role", "slot": slot.token }))
      .await
      .map_err(|fault| format!("agency started no session for the notice: {fault}"))?;
    let _ = store.hold(item, NOTICE_SESSION, &started);
    let started: &str = session.insert(started);
    let name = format!("research-notice-{item}-{agent}");
    let body = json!({
      "prompt": notice,
      "name": name,
      "title": format!("research {kind} notice"),
    });
    let turned = peers
      .send_turn(started, &body)
      .await
      .map_err(|fault| format!("the notice's turn did not come back: {fault}"))?;
    turned["outcome"]
      .as_str()
      .map(str::to_string)
      .ok_or_else(|| "the notice's turn came back with no outcome".to_string())
  }
  .await;
  if let Some(session) = &session {
    runner::end_session_held((peers, store), (item, NOTICE_SESSION), session).await;
  }
  let outcome = match &told {
    Ok(outcome) => outcome.clone(),
    Err(why) => format!("failed: {why}"),
  };
  give_back_notice((peers, store), item, &slot.token, &outcome, !slot.let_in()).await;
  told.map(|_| ())
}

/// One notice to every recipient of the category, each kept as a report row.
async fn notify(app: &App, category: &Category, lead: &Item, notice: &str, kind: &str) {
  let _telling = app.stop.tell();
  let recipients = match app.store.recipients(&category.name) {
    Ok(recipients) => recipients,
    Err(why) => {
      eprintln!(
        "bmo-research: category {}'s recipients were not read, so item {} told no one: {why}",
        category.name, lead.id
      );
      return;
    }
  };
  let summary = format!("research {kind}: {}", lead.name);
  for recipient in recipients {
    let (who, said) = match (recipient.kind, recipient.room_id, recipient.agent_name.as_deref()) {
      (RecipientKind::Room, Some(room), _) => (
        format!("room:{room}"),
        app
          .peers
          .instruct(room, &format!("research-report:{}", lead.id), notice, &summary)
          .await,
      ),
      (RecipientKind::Agent, _, Some(agent)) => {
        tell_agent(app, agent, notice, lead.id, kind);
        continue;
      }
      _ => continue,
    };
    if let Err(why) = &said {
      eprintln!("bmo-research: {who} refused item {}: {why}", lead.id);
    }
    let (instruction, error) = match said {
      Ok(id) => (id, None),
      Err(why) => (None, Some(why)),
    };
    let _ = app.store.keep_report(lead.id, &who, kind, instruction, error.as_deref());
  }
}
