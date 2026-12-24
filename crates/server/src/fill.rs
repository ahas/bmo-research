//! What a search's result left unfilled, and what a fill's answer changed on it
//! (`docs/runner.md`, 「The fill」): its sections read for a picture of their own, and where it carries
//! product entries, its tables read by the markdown reader the document is drawn with and its products'
//! pictures by the rule the document keeps them by, so that what counts as a section's or a product's own
//! picture is what its reader is actually shown.

use bmo_research_client::PresetNode;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::{document, mindmap};

/// The word a result writes in a cell it could not check.
const UNCHECKED: &str = "unchecked";

/// The line a product entry opens with.
const ITEM: &str = "===ITEM===";

/// The line an entry names itself on.
const NAME: &str = "NAME:";

/// The line a section of the body opens with.
const SECTION: &str = "SECTION:";

/// The lines that close the section standing before them: another section, an entry, which carries pictures
/// of its own, the answer, the unconfirmed part, a step left unfinished and the narration.
const SECTION_ENDS: [&str; 6] =
  [SECTION, ITEM, "VERDICT:", "UNCONFIRMED:", document::UNFINISHED, "LISTEN:"];

/// The head line marking study material, whose parts are its markdown headings rather than `SECTION:` lines.
const LEARNING: &str = "KIND: learning";

/// How short of each other two product rows' names must be to be read as the same product's: a name this short
/// says nothing on its own, so only an identical one matches it.
const SHARED: usize = 3;

/// What one product or one section of a result is short of, named by what it is about: a product by the cell
/// of the table row it stands in, or by the name of the entry that carries it where no row names it; a
/// section by its `SECTION:` line's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
  pub subject: String,
  pub short: Short,
}

/// Which thing the gap is: one of a product's table cells, the page its row names or its picture, a
/// section's pictures, or a node of the run's map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Short {
  /// The cell at this place in the table, whose column's head reads as this.
  Unchecked { head: String, at: usize },
  /// The row names no page the product is sold on.
  NoPage,
  /// No picture the document keeps stands for the product. A reason its entry gives for standing without one
  /// (`reasoned`) is said with it, and the picture is asked for all the same: a reason alone fills nothing.
  NoPicture { reasoned: bool },
  /// No picture the document keeps stands in the section. A reason it gives for standing without one
  /// (`reasoned`) is said with it, and the picture is asked for all the same, as a product's is.
  Unshown { reasoned: bool },
  /// No section is marked as this node of the run's map.
  NoNode { key: String },
}

impl Gap {
  /// Whether this is the gap a product's picture leaves, which the run's log counts beside the rest.
  pub fn is_picture(&self) -> bool {
    matches!(self.short, Short::NoPicture { .. })
  }

  /// Whether this is a section standing with no picture, whether or not it says why.
  pub fn is_section(&self) -> bool {
    matches!(self.short, Short::Unshown { .. })
  }

  /// Whether this is a product's missing picture whose entry states only why none could be found.
  pub fn is_reasoned_picture(&self) -> bool {
    matches!(self.short, Short::NoPicture { reasoned: true })
  }

  /// Whether this is a node of the run's map no section stands for.
  pub fn is_node(&self) -> bool {
    matches!(self.short, Short::NoNode { .. })
  }

  /// What the gap is called in the fill's question and in the run's log.
  pub fn says(&self) -> String {
    match &self.short {
      Short::Unchecked { head, .. } => format!("{} of {:?} is unchecked", head, self.subject),
      Short::NoPage => format!("the row {:?} names no page it is sold on", self.subject),
      Short::NoPicture { reasoned: false } => format!("{:?} has no picture", self.subject),
      Short::NoPicture { reasoned: true } => {
        format!("{:?} has no picture, only a reason it has none", self.subject)
      }
      Short::Unshown { reasoned: false } => format!(
        "the section {:?} shows no picture and says nowhere where one was looked for",
        self.subject
      ),
      Short::Unshown { reasoned: true } => {
        format!("the section {:?} has no picture, only a reason it has none", self.subject)
      }
      Short::NoNode { key } => {
        format!("no section stands for the node {}", mindmap::node_label(key, &self.subject))
      }
    }
  }

  /// Whether this gap, read off the fill's answer, is the one that was asked about: the same product, and the
  /// same thing short of it. A row whose name the fill made more complete is the same product, and a column
  /// whose head it shortened is the same column only where it stands in the same place.
  pub fn asked_as(&self, asked: &Gap) -> bool {
    if self.is_node() || asked.is_node() {
      return self.short == asked.short;
    }
    if self.is_section() || asked.is_section() {
      return self.is_section() && asked.is_section() && same_name(&self.subject, &asked.subject);
    }
    if !same_product(&self.subject, &asked.subject) {
      return false;
    }

    match (&self.short, &asked.short) {
      (
        Short::Unchecked {
          head: mine,
          at: mine_at,
        },
        Short::Unchecked {
          head: theirs,
          at: theirs_at,
        },
      ) => mine_at == theirs_at && same_name(mine, theirs),
      (Short::NoPage, Short::NoPage) | (Short::NoPicture { .. }, Short::NoPicture { .. }) => true,
      _ => false,
    }
  }
}

/// What the fill was asked of a result, and what its answer changed.
#[derive(Debug, Default)]
pub struct Judged {
  /// What it was asked that no longer stands, on a product the answer still carries a row of.
  pub filled: Vec<Gap>,
  /// What it was asked that still stands.
  pub unfilled: Vec<Gap>,
  /// What it was asked of a product or a section the answer carries no more: leaving one out is not filling
  /// what was asked of it, so these count for nothing filled.
  pub left_out: Vec<Gap>,
  /// What the answer leaves that it was never asked about: the cells of a product it brought in, or a
  /// picture it lost. Said beside the answer, never held against it.
  pub added: Vec<Gap>,
}

impl Judged {
  /// Whether the answer is worth the result: it filled at least one of what it was asked.
  pub fn improved(&self) -> bool {
    !self.filled.is_empty()
  }
}

/// One product a result carries, and what the result gives it to be seen by.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Product {
  name: String,
  seen: Seen,
}

/// How a product or a section of a result stands as to being seen.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
  /// A picture the document keeps stands for it.
  Picture,
  /// Nothing is written to show it, and its entry says why none could be found.
  Reason,
  /// Nothing is written to show it, and nothing says why not.
  Neither,
}

/// How the products of a result stand as to being seen (`docs/runner.md`, 「The fill」).
#[derive(Debug, Default)]
pub struct Pictures {
  /// How many products the result carries.
  pub products: usize,
  /// How many of them a picture the document keeps stands for.
  pub with: usize,
  /// Which stand without one and state the reason for it, which still leaves them without one.
  pub reasoned: Vec<String>,
  /// Which stand without one and state nothing about it.
  pub without: Vec<String>,
}

impl Pictures {
  /// How many products stand without a picture of their own, whether or not their entry says why.
  pub fn left(&self) -> usize {
    self.reasoned.len() + self.without.len()
  }
}

/// A result as the fill reads it: the sections it carries with whether each is shown, whether it carries
/// product entries at all, the product rows its tables carry, the products those rows and its entries name
/// with what each can be seen by, and what all of that leaves unfilled. A result with no product entries has
/// no rows and no products, its sections alone read.
#[derive(Debug, Clone, Default)]
pub struct Reading {
  sections: Vec<Section>,
  entries: bool,
  rows: Vec<String>,
  products: Vec<Product>,
  gaps: Vec<Gap>,
}

/// One `SECTION:` block of a result: its name, and what the result gives it to be seen by.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Section {
  name: String,
  seen: Seen,
}

impl Reading {
  /// The result, read for what it left unfilled: each section that shows no picture, and where it carries
  /// product entries, what its products leave unfilled.
  pub fn read(result: &str) -> Reading {
    let sections = sections(result);
    let mut gaps: Vec<Gap> = sections
      .iter()
      .filter(|section| section.seen != Seen::Picture)
      .map(|section| Gap {
        subject: section.name.clone(),
        short: Short::Unshown {
          reasoned: section.seen == Seen::Reason,
        },
      })
      .collect();

    if !result.lines().any(|line| line.trim() == ITEM) {
      return Reading {
        sections,
        gaps,
        ..Reading::default()
      };
    }

    let mut rows: Vec<String> = Vec::new();

    for table in tables(result) {
      for row in table.rows {
        let Some(first) = row.first() else {
          continue;
        };

        rows.push(first.text.clone());

        if !first.linked {
          gaps.push(Gap {
            subject: first.text.clone(),
            short: Short::NoPage,
          });
        }

        for (at, cell) in row.iter().enumerate().skip(1) {
          if cell.text.trim().eq_ignore_ascii_case(UNCHECKED) || cell.text.contains(UNCHECKED) {
            let head = table.head.get(at).cloned().unwrap_or_else(|| "?".to_owned());
            gaps.push(Gap {
              subject: first.text.clone(),
              short: Short::Unchecked { head, at },
            });
          }
        }
      }
    }

    let products = seen(result, &rows);
    for product in products.iter().filter(|product| product.seen != Seen::Picture) {
      gaps.push(Gap {
        subject: product.name.clone(),
        short: Short::NoPicture {
          reasoned: product.seen == Seen::Reason,
        },
      });
    }

    Reading {
      sections,
      entries: true,
      rows,
      products,
      gaps,
    }
  }

  /// The reading with a gap for each of `nodes`, the ones of the run's map the result lacks, each named as
  /// `language` names it.
  pub fn lacking(mut self, nodes: &[&PresetNode], language: &str) -> Reading {
    self.gaps.extend(nodes.iter().map(|node| Gap {
      subject: mindmap::node_name(node, language).to_owned(),
      short: Short::NoNode {
        key: node.key.clone(),
      },
    }));
    self
  }

  /// Whether the result carries product entries at all.
  pub fn holds_entries(&self) -> bool {
    self.entries
  }

  /// Whether the result carries any section of the body.
  pub fn holds_sections(&self) -> bool {
    !self.sections.is_empty()
  }

  /// The sections that show no picture and say nowhere where one was looked for, by name.
  pub fn unshown_sections(&self) -> Vec<String> {
    self
      .sections
      .iter()
      .filter(|section| section.seen == Seen::Neither)
      .map(|section| section.name.clone())
      .collect()
  }

  /// How many sections the result carries.
  pub fn section_count(&self) -> usize {
    self.sections.len()
  }

  /// What the result leaves unfilled, in the order they stand.
  pub fn gaps(&self) -> &[Gap] {
    &self.gaps
  }

  /// What these gaps are called, joined for the fill's question and the run's log.
  pub fn said(gaps: &[Gap]) -> String {
    gaps.iter().map(Gap::says).collect::<Vec<_>>().join("; ")
  }

  /// How the result gives its products to be seen: which carry a picture of their own, which state that none
  /// could be found and which say nothing about it.
  pub fn pictures(&self) -> Pictures {
    let named = |seen: Seen| {
      self
        .products
        .iter()
        .filter(|product| product.seen == seen)
        .map(|product| product.name.clone())
        .collect()
    };
    Pictures {
      products: self.products.len(),
      with: self.products.iter().filter(|product| product.seen == Seen::Picture).count(),
      reasoned: named(Seen::Reason),
      without: named(Seen::Neither),
    }
  }

  /// How an answer stands against the gaps it was asked to fill.
  pub fn judged(&self, asked: &[Gap]) -> Judged {
    let mut judged = Judged::default();

    for gap in asked {
      if self.gaps.iter().any(|mine| mine.asked_as(gap)) {
        judged.unfilled.push(gap.clone());
      } else if self.carries(gap) {
        judged.filled.push(gap.clone());
      } else {
        judged.left_out.push(gap.clone());
      }
    }

    judged.added = self
      .gaps
      .iter()
      .filter(|mine| !asked.iter().any(|gap| mine.asked_as(gap)))
      .cloned()
      .collect();
    judged
  }

  // Whether the answer still carries the product or the section a gap is about: the row of one its table
  // names, the entry of one only its entries carry, the section of that name. A node of the run's map is
  // never left out, since a result cannot drop what the run is held to.
  fn carries(&self, gap: &Gap) -> bool {
    match &gap.short {
      Short::Unshown { .. } => self.sections.iter().any(|section| same_name(&section.name, &gap.subject)),
      Short::NoPicture { .. } => {
        self.products.iter().any(|product| same_product(&product.name, &gap.subject))
      }
      Short::NoNode { .. } => true,
      _ => self.rows.iter().any(|row| same_product(row, &gap.subject)),
    }
  }
}

/// The products a result carries: those its table rows name first, then those only its entries name, each
/// holding the name it first stands under, and what each of them can be seen by.
fn seen(result: &str, rows: &[String]) -> Vec<Product> {
  let lines: Vec<&str> = result.lines().collect();

  // The entry each line of the result stands in, by its `NAME:`. Nothing stands in an entry before the
  // first, and a line after an entry's last `NAME:` belongs to that entry.
  let mut owners: Vec<Option<String>> = Vec::with_capacity(lines.len());
  let mut opened = false;
  let mut entry: Option<String> = None;
  for line in &lines {
    let trimmed = line.trim();
    if trimmed == ITEM {
      opened = true;
      owners.push(None);
    } else if !opened {
      owners.push(None);
    } else {
      if let Some(name) = document::after(trimmed, NAME) {
        entry = Some(name.to_owned());
      }
      owners.push(entry.clone());
    }
  }

  let mut names: Vec<String> = Vec::new();
  let mut hold = |name: &str| {
    if !name.is_empty() && !names.iter().any(|held| same_product(held, name)) {
      names.push(name.to_owned());
    }
  };
  for row in rows {
    hold(row);
  }
  for owner in owners.iter().flatten() {
    hold(owner);
  }

  // Which of them a picture the document keeps stands for, and which state that none could be found.
  let mut states: Vec<Seen> = vec![Seen::Neither; names.len()];
  let given = |name: &str| names.iter().position(|held| same_product(held, name));
  for picture in document::picture_lines(result) {
    if !picture.kept() {
      continue;
    }
    // A picture stands for the product whose entry it is written in; written outside every entry, it stands
    // for the product its own line names, where it names one.
    let named = owners.get(picture.at).and_then(Option::as_deref).or(picture.entry.as_deref());
    if let Some(at) = named.and_then(given) {
      states[at] = Seen::Picture;
    }
  }
  for (at, owner) in owners.iter().enumerate() {
    if !document::reasons_no_picture(lines[at]) {
      continue;
    }
    // A reason counts only where it stands inside the entry it is about, so one written loose in the body
    // excuses nothing, and a picture shown for the entry outranks a reason written beside it.
    let Some(at) = owner.as_deref().and_then(given) else {
      continue;
    };
    if states[at] != Seen::Picture {
      states[at] = Seen::Reason;
    }
  }

  names.into_iter().zip(states).map(|(name, seen)| Product { name, seen }).collect()
}

/// Whether a result is study material, whose parts are its headings and which carries no map.
pub fn studies(result: &str) -> bool {
  result.lines().any(|line| line.trim() == LEARNING)
}

/// The sections a result carries, in order, each read for what it can be seen by: a picture the document
/// keeps standing within the section, or else a line there saying why none is shown and where one was looked
/// for. A block the document draws, a chart or a diagram, is no picture. A result's sections are its
/// `SECTION:` blocks; study material's are its markdown headings (「The fill」 in `docs/runner.md`).
fn sections(result: &str) -> Vec<Section> {
  let lines: Vec<&str> = result.lines().collect();
  let spans = match studies(result) {
    true => headed_spans(&lines, &headings(result)),
    false => section_spans(&lines),
  };

  let kept: Vec<usize> = document::picture_lines(result)
    .into_iter()
    .filter(|line| line.kept())
    .map(|line| line.at)
    .collect();
  spans
    .into_iter()
    .map(|(name, from, to)| {
      let within = |at: usize| at > from && at < to;
      let reasoned = lines
        .iter()
        .enumerate()
        .any(|(at, line)| within(at) && document::reasons_no_picture(line));
      let seen = match (kept.iter().any(|at| within(*at)), reasoned) {
        (true, _) => Seen::Picture,
        (false, true) => Seen::Reason,
        (false, false) => Seen::Neither,
      };
      Section { name, seen }
    })
    .collect()
}

// Each `SECTION:` block of a result: its name, its line and the line that closes it.
pub(crate) fn section_spans(lines: &[&str]) -> Vec<(String, usize, usize)> {
  let mut spans: Vec<(String, usize, usize)> = Vec::new();
  for (at, line) in lines.iter().enumerate() {
    let trimmed = line.trim();
    if SECTION_ENDS.iter().any(|end| trimmed.starts_with(end))
      && let Some(open) = spans.last_mut().filter(|span| span.2 == usize::MAX)
    {
      open.2 = at;
    }
    if let Some(name) = document::after(trimmed, SECTION) {
      spans.push((name.to_owned(), at, usize::MAX));
    }
  }
  spans
}

// Each part of study material that holds text of its own: a heading's block up to the next heading, leaving
// out a heading that only opens the ones under it and the last top-level heading, which lists what could not
// be confirmed in place of an unconfirmed part.
fn headed_spans(lines: &[&str], headings: &[(usize, usize, String)]) -> Vec<(String, usize, usize)> {
  let top = headings.iter().map(|(level, ..)| *level).min();
  let last_top = headings.iter().rposition(|(level, ..)| Some(*level) == top);
  headings
    .iter()
    .enumerate()
    .filter(|(index, _)| Some(*index) != last_top)
    .filter_map(|(index, (_, at, name))| {
      let to = headings.get(index + 1).map_or(lines.len(), |(_, next, _)| *next);
      let holds = lines[at + 1..to].iter().any(|line| !line.trim().is_empty());
      holds.then(|| (name.clone(), *at, to))
    })
    .collect()
}

/// Where a result's markdown places its headings, each with its level, its line and its text, a heading being
/// a `#` line as the study material rulebook writes its levels and never a line underlined, read by the
/// markdown reader the document is drawn with.
fn headings(result: &str) -> Vec<(usize, usize, String)> {
  let line_of = |offset: usize| result[..offset].matches('\n').count();
  let mut headings = Vec::new();
  let mut heading: Option<(usize, usize, String)> = None;
  for (event, range) in Parser::new_ext(result, Options::ENABLE_TABLES).into_offset_iter() {
    match event {
      Event::Start(Tag::Heading { level, .. }) if result[range.start..].starts_with('#') => {
        heading = Some((level as usize, line_of(range.start), String::new()))
      }
      Event::End(TagEnd::Heading(_)) => {
        if let Some((level, at, text)) = heading.take() {
          headings.push((level, at, text.trim().to_owned()));
        }
      }
      Event::Text(text) | Event::Code(text) => {
        if let Some((_, _, held)) = heading.as_mut() {
          held.push_str(&text);
        }
      }
      _ => {}
    }
  }
  headings
}

// Two products the same: named alike, or one named by a name the other's holds.
fn same_product(mine: &str, theirs: &str) -> bool {
  let (mine, theirs) = (name_of(mine), name_of(theirs));

  mine == theirs
    || (mine.chars().count() >= SHARED
      && theirs.chars().count() >= SHARED
      && (mine.contains(&theirs) || theirs.contains(&mine)))
}

// Two table heads the same, however one of them was written.
fn same_name(mine: &str, theirs: &str) -> bool {
  let (mine, theirs) = (name_of(mine), name_of(theirs));

  mine == theirs
    || (!mine.is_empty() && !theirs.is_empty() && (mine.contains(&theirs) || theirs.contains(&mine)))
}

// A name as a product or a column is known by: its letters and numbers alone, so a row written more fully or
// a head written shorter is still read as the one it is.
fn name_of(text: &str) -> String {
  text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[derive(Default)]
struct Cell {
  text: String,
  linked: bool,
}

#[derive(Default)]
struct Table {
  head: Vec<String>,
  rows: Vec<Vec<Cell>>,
}

// Every table of the result, its head's cells by text and each body row's cells with whether they link.
fn tables(result: &str) -> Vec<Table> {
  let mut tables = Vec::new();
  let mut table: Option<Table> = None;
  let mut row: Vec<Cell> = Vec::new();
  let mut cell: Option<Cell> = None;
  let mut in_head = false;

  for event in Parser::new_ext(result, Options::ENABLE_TABLES) {
    match event {
      Event::Start(Tag::Table(_)) => table = Some(Table::default()),
      Event::End(TagEnd::Table) => tables.extend(table.take()),
      Event::Start(Tag::TableHead) => in_head = true,
      Event::End(TagEnd::TableHead) => in_head = false,
      Event::Start(Tag::TableRow) => row = Vec::new(),
      Event::End(TagEnd::TableRow) => {
        if let Some(table) = table.as_mut() {
          table.rows.push(std::mem::take(&mut row));
        }
      }
      Event::Start(Tag::TableCell) => cell = Some(Cell::default()),
      Event::End(TagEnd::TableCell) => {
        if let (Some(done), Some(table)) = (cell.take(), table.as_mut()) {
          if in_head {
            table.head.push(done.text.trim().to_owned());
          } else {
            row.push(Cell {
              text: done.text.trim().to_owned(),
              linked: done.linked,
            });
          }
        }
      }
      Event::Start(Tag::Link { .. }) => {
        if let Some(cell) = cell.as_mut() {
          cell.linked = true;
        }
      }
      Event::Text(text) | Event::Code(text) => {
        if let Some(cell) = cell.as_mut() {
          cell.text.push_str(&text);
        }
      }
      _ => {}
    }
  }

  tables
}
