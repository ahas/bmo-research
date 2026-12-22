//! The question a deep dive asks, and what was researched before it.

use super::*;

/// The Korean title of the document a follow-up follows from, where its page has a Korean side.
pub(super) fn parent_korean_title(app: &App, item: &Item) -> Result<Option<String>, String> {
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
pub(super) fn origin_of(app: &App, item: &Item, code: &str) -> Result<Option<String>, String> {
  if item.shape == Shape::Brief {
    return Ok(None);
  }
  let title = if code == LANGUAGES[0] { parent_korean_title(app, item)? } else { None };
  Ok(page::origin_line(item, code, title.as_deref()))
}

/// The question a try is asked: one item's shape with its name, address and origin, an advisory's with the
/// stack its owner reaches, a brief's with every item it gathers.
pub(super) fn question(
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
