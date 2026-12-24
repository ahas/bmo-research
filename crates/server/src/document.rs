//! A research run's document (`docs/runner.md`, 「The document」 and 「The deep dive's page」): the voyager's
//! structure lines made into a document written for its reader — its title, description, kind and labels from
//! the head, its body as headed sections in the question's language with the sources as links last, its
//! pictures kept beside it — and nothing of the structure lines themselves; a deep dive's held to its shape
//! and filed as a page; and the filing of it in the artifact service.

use std::collections::HashMap;
use std::time::Duration;

use base64::Engine;
use bmo_research_client::Owner;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::App;
use crate::mindmap;
use crate::page::{self, Figure, Side};
use crate::reading;
use crate::runner::PageAsk;
use crate::store::{RunDocument, now_ms};
use crate::tool_host::ToolHost;
use crate::words::SearchDocumentWords as Words;

// The name the product rulebook gives its news section, which a result writes in English.
const NEWS_SECTION: &str = "New products and prices";

// The word an entry's `PICTURES:` line gives where it searched for a picture and found none worth naming.
const NO_PICTURE: &str = "none";

// The line under an `IMAGE:` line that marks a place on its picture.
const MARK: &str = "MARK:";

/// Who a run's document is filed by.
pub const ACTOR: &str = "research";

/// The name a page's pending Korean side goes by, in the queue's `pending` and the document's label of it.
pub const PENDING_KOREAN: &str = "korean";

/// How long a run's document's share link opens.
pub const SHARE_LIFE: Duration = Duration::from_secs(24 * 3_600);

/// The language a question is asked in, as the words file names it: `ko` where it is written in Hangul, `en`
/// otherwise.
pub fn language_of(question: &str) -> &'static str {
  if has_hangul(question) { "ko" } else { "en" }
}

/// The language a run's document is written and narrated in: the language its ask named where it named one,
/// else the language of the question's script, which older rows and other callers keep to.
pub fn run_language<'a>(language: Option<&'a str>, question: &'a str) -> &'a str {
  language.unwrap_or_else(|| language_of(question))
}

/// Whether a text holds Hangul, the mark of the Korean a document is written in.
pub fn has_hangul(text: &str) -> bool {
  text
    .chars()
    .any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c) || ('\u{1100}'..='\u{11FF}').contains(&c))
}

/// The source entry a picture belongs to: its mark, the page it links and the words saying what it supports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureSource {
  pub mark: String,
  pub url: String,
  pub what: String,
}

/// A picture the result names, as the document draws it: its address, its caption, the name it is kept
/// under beside the document, and the source entry its block closes with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
  pub url: String,
  pub caption: String,
  pub name: String,
  pub source: Option<PictureSource>,
}

/// A picture fetched and kept beside a document: the name it is kept under, the type explorer answered and
/// its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptPicture {
  pub name: String,
  pub media_type: String,
  pub bytes: Vec<u8>,
}

/// A place marked on a picture: where it stands as shares of the picture's width and height from its top
/// left, and what it says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
  pub x: f64,
  pub y: f64,
  pub label: String,
}

impl Mark {
  fn on_picture(&self) -> bool {
    (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y)
  }
}

/// The JSON of a `figure` block, a picture with places marked on it, as the archive's reader reads it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annotated {
  pub image: String,
  #[serde(default)]
  pub caption: String,
  pub marks: Vec<Mark>,
}

impl Annotated {
  /// The figure a block's source writes, none where it writes none or marks a place off its picture.
  pub fn read(source: &str) -> Option<Annotated> {
    serde_json::from_str::<Annotated>(source)
      .ok()
      .filter(|figure| figure.marks.iter().all(Mark::on_picture))
  }
}

/// One `IMAGE:` line of a result: the line it stands on, the address and caption it gives, the entry its
/// fields name where they carry one, the places the `MARK:` lines under it mark, and the source entry the
/// block it stands in closes with where it closes with one.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureLine {
  /// Where the line stands among the result's lines, counted from nought.
  pub at: usize,
  pub url: String,
  /// What the line says the picture shows, its fields after the address joined for the reader.
  pub caption: String,
  /// The entry the line names its picture belongs to, which the form a comparison writes pictures in gives
  /// after the caption; none for a line that names no entry.
  pub entry: Option<String>,
  pub marks: Vec<Mark>,
  pub source: Option<PictureSource>,
}

impl PictureLine {
  /// Whether the document keeps the picture this line names: its line gives both an address and a caption,
  /// and the block it stands in closes with the source entry it belongs to. A picture the document keeps is
  /// what one product of a result can be seen by, so the fill counts pictures by this rule too
  /// (`docs/runner.md`, 「The document」 and 「The fill」).
  pub fn kept(&self) -> bool {
    !self.url.is_empty() && !self.caption.is_empty() && self.source.is_some()
  }
}

/// Every `IMAGE:` line of the result, in the order they stand, each read with the source entry the block it
/// stands in closes with — the block ending at the next line that opens one of its own.
pub fn picture_lines(result: &str) -> Vec<PictureLine> {
  let lines: Vec<&str> = result.lines().collect();
  let sources: Vec<(usize, PictureSource)> = lines
    .iter()
    .enumerate()
    .filter_map(|(at, raw)| source_at(raw).map(|(mark, url, what)| (at, PictureSource { mark, url, what })))
    .collect();

  lines
    .iter()
    .enumerate()
    .filter_map(|(at, raw)| after(raw, "IMAGE:").map(|value| (at, parts(value))))
    .map(|(at, fields)| PictureLine {
      at,
      url: fields.first().copied().unwrap_or_default().to_owned(),
      caption: fields[1..]
        .iter()
        .filter(|field| !field.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · "),
      entry: (fields.len() >= 5).then(|| fields[2].to_owned()).filter(|entry| !entry.is_empty()),
      marks: lines[at + 1..].iter().map_while(|line| after(line, MARK)).filter_map(mark).collect(),
      source: sources
        .iter()
        .find(|(later, _)| *later > at && !lines[at + 1..*later].iter().any(|line| boundary(line)))
        .map(|(_, source)| source.clone()),
    })
    .collect()
}

// A `MARK: <x> <y> :: <label>` line's value read as the place it marks, none where it names no place on the
// picture or says nothing of it.
fn mark(value: &str) -> Option<Mark> {
  let (place, label) = value.split_once("::")?;
  let mut shares = place.split_whitespace().map(str::parse::<f64>);
  let (Some(Ok(x)), Some(Ok(y)), None) = (shares.next(), shares.next(), shares.next()) else {
    return None;
  };
  let label = label.trim().to_owned();
  Some(Mark { x, y, label }).filter(|mark| mark.on_picture() && !mark.label.is_empty())
}

/// Whether a result's line states that the entry it stands in has no picture and says why none could be
/// found: a `PICTURES: none :: <the reason>` line, which is how a result closes off the demand for a
/// picture it searched for and did not get (`docs/runner.md`, 「The fill」). A line saying none with no reason
/// after it states the fact alone and closes off nothing.
pub(crate) fn reasons_no_picture(line: &str) -> bool {
  let Some(value) = after(line, "PICTURES:") else {
    return false;
  };
  let fields = parts(value);
  match fields.as_slice() {
    [state, reason, ..] => state.eq_ignore_ascii_case(NO_PICTURE) && !reason.is_empty(),
    _ => false,
  }
}

/// A result made into its document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
  /// Whether the result writes its `ANSWERED:` line, the run's own check, which stands nowhere in the document.
  pub answered: bool,
  pub title: Option<String>,
  pub description: Option<String>,
  pub learning: bool,
  pub keywords: Option<String>,
  pub rule: Option<String>,
  pub body: String,
  pub pictures: Vec<Picture>,
  /// The result's script for the ear, lifted out of the body.
  pub narration: Option<String>,
}

// The lines that open a block of the body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
  Body,
  Narration,
  Menu,
}

/// A line's value after the structure word it opens with, none for any other line.
pub(crate) fn after<'a>(line: &'a str, word: &str) -> Option<&'a str> {
  line.trim().strip_prefix(word).map(str::trim)
}

/// A structure line's value cut into the fields written between them.
pub(crate) fn parts(text: &str) -> Vec<&str> {
  text.split("::").map(str::trim).collect()
}

/// The line saying a step of the run did not finish, which the document draws as an item of its unconfirmed
/// part.
pub(crate) const UNFINISHED: &str = "UNFINISHED:";

// Whether a line opens a block or an entry line of its own, ending a menu.
fn opens(line: &str) -> bool {
  const OPENERS: [&str; 19] = [
    "VERDICT:",
    "SUMMARY:",
    "SECTION:",
    "UNCONFIRMED:",
    UNFINISHED,
    "===ITEM===",
    "SOURCE",
    "NAME:",
    "ADDRESS:",
    "MAP:",
    "ROADVIEW:",
    "MENU:",
    "RELEASED:",
    "NEWER:",
    "STOCK:",
    "DEAL:",
    "REVIEW:",
    "IMAGE:",
    "PICTURES:",
  ];
  let line = line.trim_start();
  OPENERS.iter().any(|opener| line.starts_with(opener))
}

// A `SOURCE` line read as its mark, the page it links and what it supports, none for any other line.
fn source_at(line: &str) -> Option<(String, String, String)> {
  let rest = line.trim().strip_prefix("SOURCE")?;
  let (mark, cited) = match rest.trim_start().strip_prefix('[') {
    Some(marked) => match marked.split_once("]:") {
      Some((mark, cited)) => (mark.trim().to_owned(), cited),
      None => (String::new(), rest),
    },
    None => (String::new(), rest.trim_start().trim_start_matches(':')),
  };
  let cited = parts(cited);
  let url = cited.first().copied().unwrap_or_default().to_owned();
  let what = cited.get(1).copied().filter(|what| !what.is_empty()).unwrap_or(url.as_str()).to_owned();
  (!url.is_empty()).then_some((mark, url, what))
}

// Whether a line opens a block of its own, so a picture and its source entry stand in one block.
fn boundary(line: &str) -> bool {
  let line = line.trim();
  [
    "VERDICT:",
    "SECTION:",
    "NAME:",
    "===ITEM===",
    "UNCONFIRMED:",
    UNFINISHED,
    "MENU:",
    "LISTEN:",
  ]
  .iter()
  .any(|opener| line.starts_with(opener))
}

// A picture's caption as its body writes it: what it shows, then the source entry it came from, so it reads
// on its own where the picture stands.
fn captioned(caption: &str, source: &PictureSource, words: &Words) -> String {
  let source = format!("{}: {}", words.picture_source, source.what.trim());
  match caption.trim().is_empty() {
    true => source,
    false => format!("{} — {source}", caption.trim()),
  }
}

// A picture's caption made to stand inside a markdown image's brackets, brackets and backslashes taken as
// text.
fn picture_text(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  for c in text.chars() {
    if matches!(c, '\\' | '[' | ']') {
      out.push('\\');
    }
    out.push(c);
  }
  out
}

// The name a kept picture is kept under without its extension, the name its body target gives it.
fn base_name(name: &str) -> &str {
  name.rsplit_once('.').map_or(name, |(base, _)| base)
}

// The extension a kept picture's name carries, by the type explorer answered.
fn extension(media_type: &str) -> &'static str {
  match media_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase().as_str() {
    "image/jpeg" | "image/jpg" => "jpg",
    "image/png" => "png",
    "image/gif" => "gif",
    "image/webp" => "webp",
    "image/avif" => "avif",
    "image/tiff" => "tiff",
    "image/svg+xml" => "svg",
    _ => "img",
  }
}

/// The heading a `SECTION:` name stands under in a document written in `words`: the name as written, save the
/// grounds and the news section.
pub(crate) fn section_heading<'a>(name: &'a str, words: &'a Words) -> &'a str {
  if name.eq_ignore_ascii_case("grounds") || name == words.grounds {
    &words.grounds
  } else if name.eq_ignore_ascii_case(NEWS_SECTION) {
    // The product rulebook names its news section in English, the one name a result writes as it stands.
    &words.news
  } else {
    name
  }
}

/// A result's structure lines made into its document in `words`.
pub fn draw(result: &str, words: &Words) -> Drawn {
  let mut drawn = Drawn::default();
  let mut body: Vec<String> = Vec::new();
  let mut sources: Vec<(String, String, String)> = Vec::new();
  let mut narration: Vec<String> = Vec::new();
  let mut mode = Mode::Body;
  let mut answered = false;
  // Where the unconfirmed heading opens.
  let mut unconfirmed_at = None;
  // The sections the runner marked as not established, each as its name and the one line it holds, which
  // the unconfirmed list carries in their place.
  let mut unestablished: Vec<(String, Option<String>)> = Vec::new();
  let mut skipping = false;
  // What the run left unfinished, each as its item of the unconfirmed list.
  let mut unfinished: Vec<String> = Vec::new();
  let heading = |body: &mut Vec<String>, text: &str| {
    body.push(String::new());
    body.push(format!("## {text}"));
    body.push(String::new());
  };
  let lines: Vec<&str> = result.lines().collect();
  let pictures: HashMap<usize, PictureLine> =
    picture_lines(result).into_iter().map(|line| (line.at, line)).collect();
  let mapping = mindmap::map_lines(&lines);
  for (index, raw) in lines.iter().enumerate() {
    if mapping.contains(&index) {
      continue;
    }
    let line = raw.trim_end();
    let trimmed = line.trim();
    // The skip of an unestablished section ends only at the next block's boundary or at its `SOURCE`
    // line, whose citation the sources list keeps; a structure line inside the section, a `PICTURES:`
    // or `IMAGE:` line first of all, is dropped with it and held for nothing.
    if skipping && !boundary(trimmed) && source_at(trimmed).is_none() {
      if let Some((_, held)) = unestablished.last_mut()
        && held.is_none()
        && !trimmed.is_empty()
        && !opens(trimmed)
      {
        *held = Some(trimmed.strip_prefix("- ").unwrap_or(trimmed).to_owned());
      }
      continue;
    }
    skipping = false;
    if mode == Mode::Narration && !opens(trimmed) {
      narration.push(line.to_owned());
      continue;
    }
    if mode == Mode::Menu && !opens(trimmed) {
      if trimmed.is_empty() {
        continue;
      }
      let item = parts(trimmed);
      body.push(match item.as_slice() {
        [dish, price] => format!("- {dish} — {price}"),
        [dish, price, note, ..] => format!("- {dish} — {price} ({note})"),
        _ => format!("- **{trimmed}**"),
      });
      continue;
    }
    mode = Mode::Body;
    if let Some(value) = after(trimmed, "TITLE:") {
      drawn.title = Some(value.to_owned()).filter(|value| !value.is_empty());
    } else if let Some(value) = after(trimmed, "TOPIC:") {
      drawn.description = Some(value.to_owned()).filter(|value| !value.is_empty());
    } else if let Some(value) = after(trimmed, "KEYWORDS:") {
      drawn.keywords = Some(value.to_owned()).filter(|value| !value.is_empty());
    } else if let Some(value) = after(trimmed, "RULE:") {
      drawn.rule = Some(value.to_owned()).filter(|value| !value.is_empty());
    } else if let Some(value) = after(trimmed, "KIND:") {
      drawn.learning = value == "learning";
    } else if after(trimmed, "ANSWERED:").is_some() {
      drawn.answered = true;
    } else if after(trimmed, "DOCUMENT:").is_some() {
    } else if trimmed == "LISTEN:" {
      mode = Mode::Narration;
    } else if trimmed == "VERDICT:" || trimmed == "SUMMARY:" {
      // A summary a result still writes is the answer's text where it stands, and the answer itself where no
      // verdict came before it.
      if answered {
        body.push(String::new());
      } else {
        heading(&mut body, &words.answer);
        answered = true;
      }
    } else if let Some(name) = after(trimmed, "SECTION:") {
      let mark = format!(" ({})", words.not_established);
      if let Some(bare) = name.strip_suffix(mark.as_str()) {
        unestablished.push((section_heading(bare.trim(), words).to_owned(), None));
        skipping = true;
      } else {
        heading(&mut body, section_heading(name, words));
      }
    } else if trimmed == "UNCONFIRMED:" {
      unconfirmed_at = Some(body.len());
      heading(&mut body, &words.unconfirmed);
    } else if let Some(said) = after(trimmed, UNFINISHED) {
      unfinished.push(format!("- {said}"));
    } else if trimmed == "===ITEM===" {
      body.push(String::new());
    } else if let Some(name) = after(trimmed, "NAME:") {
      body.push(String::new());
      body.push(format!("### {name}"));
      body.push(String::new());
    } else if let Some(value) = after(trimmed, "ADDRESS:") {
      if !absent(value, words) {
        body.push(format!("- {}: {value}", words.address));
      }
    } else if let Some(value) = after(trimmed, "MAP:") {
      if !absent(value, words) {
        body.push(format!("- [{}]({value})", words.map));
      }
    } else if let Some(value) = after(trimmed, "ROADVIEW:") {
      if !absent(value, words) {
        body.push(format!("- [{}]({value})", words.roadview));
      }
    } else if let Some(value) = after(trimmed, "MENU:") {
      body.push(String::new());
      body.push(format!("#### {}", words.menu));
      body.push(String::new());
      if !value.is_empty() {
        body.push(format!("_{value}_"));
      }
      mode = Mode::Menu;
    } else if let Some(value) = after(trimmed, "RELEASED:") {
      if !absent(value, words) {
        body.push(format!("- {}: {value}", words.released));
      }
    } else if let Some(value) = after(trimmed, "NEWER:") {
      if !absent(value, words) {
        body.push(format!("- {}: {value}", words.newer));
      }
    } else if let Some(value) = after(trimmed, "STOCK:") {
      if !absent(value, words) {
        body.push(format!("- {}: {}", words.stock, parts(value).join(" · ")));
      }
    } else if let Some(value) = after(trimmed, "DEAL:") {
      if !absent(value, words) {
        body.push(format!("- {}: {}", words.deal, parts(value).join(" · ")));
      }
    } else if let Some(value) = after(trimmed, "REVIEW:") {
      let review = parts(value);
      body.push(match review.as_slice() {
        [rating, said, page, ..] => format!("> {said}\n> — {}, [↗]({page})", rated(rating, words)),
        [rating, said] => format!("> {said}\n> — {}", rated(rating, words)),
        _ => format!("> {value}"),
      });
    } else if let Some(picture) = pictures.get(&index) {
      // A picture belongs to the block whose source entry names where it came from, and one that block
      // names no source for, or whose line writes no address or no caption, is left out.
      let Some(source) = picture.source.clone().filter(|_| picture.kept()) else {
        continue;
      };
      let name = format!("picture-{:02}", drawn.pictures.len() + 1);
      let caption = captioned(&picture.caption, &source, words);
      if picture.marks.is_empty() {
        body.push(format!("![{}]({name})", picture_text(&caption)));
      } else {
        let figure = Annotated {
          image: name.clone(),
          caption,
          marks: picture.marks.clone(),
        };
        body.extend([String::new(), "```figure".into(), json!(figure).to_string(), "```".into()]);
        body.push(String::new());
      }
      drawn.pictures.push(Picture {
        url: picture.url.clone(),
        caption: picture.caption.clone(),
        name,
        source: Some(source),
      });
    } else if after(trimmed, MARK).is_some() {
      // Read with the picture above it.
    } else if after(trimmed, "PICTURES:").is_some() {
      // Read by the run's own checks, never drawn.
    } else if let Some(value) = after(trimmed, "MORE:") {
      if !value.is_empty() {
        body.push(value.to_owned());
      }
    } else if let Some((mark, url, what)) = source_at(trimmed) {
      if !sources.iter().any(|(_, kept, _)| *kept == url) {
        sources.push((mark, url, what));
      }
    } else {
      body.push(line.to_owned());
    }
  }
  let mut held: Vec<String> = unestablished
    .into_iter()
    .map(|(name, held)| match held {
      Some(held) => format!("- {name}: {held}"),
      None => format!("- {name}"),
    })
    .collect();
  held.extend(unfinished);
  match unconfirmed_at {
    Some(at) => {
      let start = at;
      let end = (start + 3..body.len())
        .find(|line| body[*line].starts_with("## "))
        .map_or(body.len(), |line| line - 1);
      if held.is_empty()
        && body[start..end].iter().all(|line| line.starts_with("##") || line.trim().is_empty())
      {
        body.drain(start..end);
      } else {
        body.splice(end..end, held);
      }
    }
    None if !held.is_empty() => {
      heading(&mut body, &words.unconfirmed);
      body.extend(held);
    }
    None => {}
  }
  if !sources.is_empty() {
    heading(&mut body, &words.sources);
    for (mark, url, what) in &sources {
      let mark = if mark.is_empty() { String::new() } else { format!("[{mark}] ") };
      body.push(format!("- {mark}[{what}]({url})"));
    }
  }
  drawn.body = tidy(&body);
  drawn.narration = Some(narration.join("\n").trim().to_owned()).filter(|text| !text.is_empty());
  drawn
}

// Whether a structure line's value says only that there is nothing to show: its first field empty, or the
// word for none.
fn absent(value: &str, words: &Words) -> bool {
  let first = parts(value).first().copied().unwrap_or_default();
  first.is_empty() || first.eq_ignore_ascii_case("none") || first.eq_ignore_ascii_case(&words.absent)
}

// A review's attribution: its label, with the rating after it where there is one.
fn rated(rating: &str, words: &Words) -> String {
  match absent(rating, words) {
    true => words.review.clone(),
    false => format!("{}: {rating}", words.review),
  }
}

// The body's lines with runs of blank lines folded to one, none at either end.
fn tidy(lines: &[String]) -> String {
  let mut out: Vec<&str> = Vec::new();
  for line in lines {
    if line.trim().is_empty() && out.last().is_none_or(|last| last.trim().is_empty()) {
      continue;
    }
    out.push(line);
  }
  while out.last().is_some_and(|last| last.trim().is_empty()) {
    out.pop();
  }
  out.join("\n")
}

/// The labels a run's document carries: the run, its key, its question, the key again as the archive's
/// category for the document, and the keywords, the rule and the topic where the result writes them.
pub fn labels(drawn: &Drawn, run: i64, key: &str, query: &str) -> Value {
  let mut labels =
    json!({ "research": run.to_string(), "key": key, "query": query.trim(), "category": key });
  if let Some(keywords) = &drawn.keywords {
    labels["keywords"] = keywords.clone().into();
  }
  if let Some(rule) = &drawn.rule {
    labels["rule"] = rule.clone().into();
  }
  if let Some(topic) = &drawn.description {
    labels["topic"] = topic.clone().into();
  }
  labels
}

/// What a room's document lacks as it is filed (`docs/runner.md`, 「The narration's sound」): its narration's
/// sound in the run's language, whether or not the result carries the script yet.
pub fn room_pending(language: &str) -> Vec<String> {
  vec![format!("narration-{language}")]
}

/// The labels a room's document carries: a run's document's, with the language it is written in as
/// `languages`, and what it still lacks as `pending`, left out where it lacks nothing.
pub fn room_labels(
  drawn: &Drawn,
  run: i64,
  key: &str,
  query: &str,
  language: &str,
  pending: &[String],
) -> Value {
  let mut labels = labels(drawn, run, key, query);
  labels["languages"] = language.into();
  if !pending.is_empty() {
    labels["pending"] = pending.join(",").into();
  }
  labels
}

/// The document as the artifact service files it: its kind — `search`, or `learning` for study material —
/// title, description (the topic), body, scope and labels, its narration's sound pending; refused where the
/// result has no `TITLE:` line.
pub fn filing(
  drawn: &Drawn,
  run: i64,
  key: &str,
  query: &str,
  language: &str,
  room: Option<i64>,
) -> Result<Value, String> {
  let title = drawn
    .title
    .clone()
    .filter(|title| !title.trim().is_empty())
    .ok_or("it has no TITLE: line")?;
  let labels = room_labels(drawn, run, key, query, language, &room_pending(language));
  Ok(json!({
    "kind": if drawn.learning { "learning" } else { "search" },
    "title": title,
    "description": drawn.description,
    "body": drawn.body,
    "scope": room.filter(|room| *room != 0).map(|room| room.to_string()),
    "actorName": ACTOR,
    "labels": labels,
  }))
}

// How many pictures one document keeps.
const MOST_PICTURES: usize = 32;

/// The pictures a result names, fetched through the tool host's `explorer/fetch_raster` under the run's
/// pacing name, at most the bound: the name each is kept under beside its document, the type explorer
/// answered and its bytes. A picture explorer answers none for is not kept.
pub async fn fetch_pictures(app: &App, drawn: &Drawn, run: i64) -> Vec<KeptPicture> {
  let pacing = format!("research:{run}");
  let mut kept = Vec::new();
  for picture in drawn.pictures.iter().take(MOST_PICTURES) {
    let Ok((bytes, media_type)) = ToolHost::new(&app.settings).fetch_raster(&picture.url, &pacing).await
    else {
      continue;
    };
    if bytes.is_empty() || !media_type.starts_with("image/") {
      continue;
    }
    kept.push(KeptPicture {
      name: format!("{}.{}", picture.name, extension(&media_type)),
      media_type,
      bytes,
    });
  }
  kept
}

/// The figures a page draws from the pictures it names: each from the copy kept beside it as a data address,
/// else from the address the result gave, so a page needs no outside host for a picture it kept.
pub fn figures(drawn: &Drawn, kept: &[KeptPicture]) -> Vec<Figure> {
  drawn
    .pictures
    .iter()
    .map(|picture| {
      let one = kept.iter().find(|one| base_name(&one.name) == picture.name);
      let address = one.map_or_else(
        || picture.url.clone(),
        |one| {
          format!(
            "data:{};base64,{}",
            one.media_type,
            base64::engine::general_purpose::STANDARD.encode(&one.bytes)
          )
        },
      );
      Figure {
        target: picture.name.clone(),
        address,
        name: one.map_or_else(|| picture.name.clone(), |one| one.name.clone()),
      }
    })
    .collect()
}

/// The pictures kept beside a filed document, read back for a page drawn again: each picture the document
/// keeps by the name the result gave it, at most the bound. Empty where the archive cannot be read; a picture
/// whose bytes are not had is left out, and `figures` draws it from its address.
pub async fn kept_pictures(app: &App, owner: Owner, document: i64, drawn: &Drawn) -> Vec<KeptPicture> {
  if drawn.pictures.is_empty() {
    return Vec::new();
  }
  let Ok(attachments) = app.peers.attachments(owner, document).await else {
    return Vec::new();
  };
  let mut kept = Vec::new();
  for picture in drawn.pictures.iter().take(MOST_PICTURES) {
    let Some(one) = attachments.iter().find(|one| base_name(&one.name) == picture.name) else {
      continue;
    };
    let Ok((bytes, media_type)) = app.peers.attachment_bytes(owner, document, one.id).await else {
      continue;
    };
    kept.push(KeptPicture {
      name: one.name.clone(),
      media_type,
      bytes,
    });
  }
  kept
}

// A body with the picture it names `from` named `to`, in its markdown image or its figure block.
fn renamed(body: &str, from: &str, to: &str) -> String {
  body
    .replace(&format!("]({from})"), &format!("]({to})"))
    .replace(&format!("\"image\":{}", Value::from(from)), &format!("\"image\":{}", Value::from(to)))
}

// The body a room's document files with its pictures named by the files kept beside it, each picture not
// kept drawn from its address.
fn pictured_body(drawn: &Drawn, kept: &[KeptPicture]) -> String {
  let mut body = drawn.body.clone();
  for picture in &drawn.pictures {
    let name = kept
      .iter()
      .find(|one| base_name(&one.name) == picture.name)
      .map_or(picture.url.as_str(), |one| one.name.as_str());
    body = renamed(&body, &picture.name, name);
  }
  body
}

/// A result's document filed in the artifact service and given its share link, which ends a day after it is
/// made; the document stays in the archive. Its pictures are fetched and kept beside it before it is filed,
/// and one the archive refuses is drawn from its address instead. Every call acts for `owner`, the run's.
pub async fn file(
  app: &App,
  owner: Owner,
  drawn: &Drawn,
  filing: &Value,
  run: i64,
) -> Result<RunDocument, String> {
  let kept = fetch_pictures(app, drawn, run).await;
  let mut filing = filing.clone();
  let mut body = pictured_body(drawn, &kept);
  filing["body"] = body.clone().into();
  let filed = app.peers.artifact_send(owner, reqwest::Method::POST, "/documents", &filing).await?;
  let id = filed["id"].as_i64().ok_or("the artifact service named no document for the result")?;
  let mut patched = false;
  for picture in &drawn.pictures {
    let Some(one) = kept.iter().find(|one| base_name(&one.name) == picture.name) else {
      continue;
    };
    if app.peers.attach(owner, id, &one.name, &one.media_type, None, &one.bytes).await.is_err() {
      body = renamed(&body, &one.name, &picture.url);
      patched = true;
    }
  }
  if patched {
    app
      .peers
      .artifact_send(
        owner,
        reqwest::Method::PATCH,
        &format!("/documents/{id}"),
        &json!({ "body": body, "labels": filing["labels"] }),
      )
      .await?;
  }
  let link = share_for_a_day(app, owner, id).await?;
  Ok(RunDocument {
    id,
    title: filing["title"].as_str().unwrap_or_default().to_owned(),
    description: filing["description"].as_str().map(str::to_owned),
    link,
  })
}

/// Why a deep dive's result is not whole (`docs/runner.md`, 「The deep dive's page」), each thing it lacks: an
/// empty body, the `ANSWERED:` or the `TITLE:` line, a body opening with `answer`, the heading of the answer
/// in the question's language, a section under one of the `opening` headings where its shape names any, or
/// half the section headings its shape holds in one language; none where it may be filed.
pub fn short_of(drawn: &Drawn, sections: &[String], opening: &[String], answer: &str) -> Option<String> {
  if drawn.body.trim().is_empty() {
    return Some("its body is empty".into());
  }
  let mut short = Vec::new();
  if !drawn.answered {
    short.push("it has no ANSWERED: line".to_string());
  }
  if drawn.title.as_deref().is_none_or(|title| title.trim().is_empty()) {
    short.push("it has no TITLE: line".to_string());
  }
  match reading::first_heading(&drawn.body) {
    Some(first) if reading::heading_holds(&first, answer) => {}
    Some(first) => {
      short.push(format!("its body opens with \"{first}\", not with the answer, \"{answer}\""))
    }
    None => short.push(format!("its body has no heading, not even the answer, \"{answer}\"")),
  }
  if !opening.is_empty() && reading::headings_held(&drawn.body, opening) == 0 {
    short.push(format!(
      "its body has no opening section saying what the subject is and what it is for, under one of: {}",
      opening.join(", ")
    ));
  }
  let (korean, english): (Vec<String>, Vec<String>) =
    sections.iter().cloned().partition(|heading| language_of(heading) == "ko");
  let half_held = |listed: &[String]| {
    !listed.is_empty() && reading::headings_held(&drawn.body, listed) * 2 >= listed.len()
  };
  if !sections.is_empty() && !half_held(&english) && !half_held(&korean) {
    short.push(format!(
      "its body holds fewer than half of the section headings its shape holds in any one language: {}",
      sections.join(", ")
    ));
  }
  (!short.is_empty()).then(|| short.join("; "))
}

/// A deep dive's page's English body: each picture named where the body names it, the heading it opens with
/// taken out where it says the title, since the page's head says it, and the first section under one of the
/// `opening` headings set before the rest, so the page opens by saying what its subject is.
pub fn page_body(drawn: &Drawn, title: &str, opening: &[String]) -> String {
  let rest = reading::without_opening_heading(&drawn.body, title);
  reading::lifted(rest, opening)
}

/// A deep dive's page as the artifact service files it: kind `page`, the page drawn in English alone with the
/// line saying where the research came from and its opening first, the pictures `figures` names drawn where
/// the text names them, its head and its labels as a room's document's, with the languages it holds, its
/// item's shape as its category, and its Korean side pending.
pub fn page_filing(
  drawn: &Drawn,
  run: i64,
  key: &str,
  query: &str,
  title: &str,
  ask: &PageAsk,
  figures: &[Figure],
) -> Value {
  let body = page_body(drawn, title, &ask.opening);
  let html = page::compose(
    &[Side {
      code: "en",
      title,
      description: drawn.description.as_deref(),
      origin: ask.origin.as_deref(),
      body: &body,
    }],
    &[],
    figures,
  );
  let mut labels = labels(drawn, run, key, query);
  labels["languages"] = "en".into();
  labels["category"] = ask.category.clone().into();
  labels["pending"] = PENDING_KOREAN.into();
  json!({
    "kind": "page",
    "title": title,
    "description": drawn.description,
    "html": html,
    "actorName": ACTOR,
    "labels": labels,
  })
}

// A filed document's share link, ending a day after it is made.
async fn share_for_a_day(app: &App, owner: Owner, id: i64) -> Result<String, String> {
  let ends = now_ms() + SHARE_LIFE.as_millis() as i64;
  let shared = app
    .peers
    .artifact_send(owner, reqwest::Method::POST, "/shares", &json!({ "documentId": id, "expiresAt": ends }))
    .await?;
  Ok(shared["url"].as_str().ok_or("the artifact service named no link")?.to_owned())
}

/// A deep dive's page filed in the artifact service, its pictures kept beside it, and given its share link,
/// which ends a day after it is made. Every call acts for `owner`, the run's.
pub async fn file_page(
  app: &App,
  owner: Owner,
  filing: &Value,
  kept: &[KeptPicture],
) -> Result<RunDocument, String> {
  let filed = app.peers.artifact_send(owner, reqwest::Method::POST, "/documents", filing).await?;
  let id = filed["id"].as_i64().ok_or("the artifact service named no document for the result")?;
  for picture in kept {
    let _ = app
      .peers
      .attach(owner, id, &picture.name, &picture.media_type, None, &picture.bytes)
      .await;
  }
  let link = share_for_a_day(app, owner, id).await?;
  Ok(RunDocument {
    id,
    title: filing["title"].as_str().unwrap_or_default().to_owned(),
    description: filing["description"].as_str().map(str::to_owned),
    link,
  })
}
