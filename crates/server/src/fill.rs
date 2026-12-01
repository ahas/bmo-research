//! What a search's result left unfilled, and what a fill's answer changed on it
//! (`docs/runner.md`, 「The fill」): read off a result that carries product entries, its tables read by the
//! markdown reader the document is drawn with.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// The word a result writes in a cell it could not check.
const UNCHECKED: &str = "unchecked";

/// The line a product entry opens with.
const ITEM: &str = "===ITEM===";

/// The line a picture is given on.
const IMAGE: &str = "IMAGE:";

/// How short of each other two product rows' names must be to be read as the same product's: a name this short
/// says nothing on its own, so only an identical one matches it.
const SHARED: usize = 3;

/// What one product of a result is short of, named by the row it stands in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
  /// The product's own cell: the first of the row the gap stands in. Empty for the pictures, which no row
  /// carries.
  pub product: String,
  pub short: Short,
}

/// Which thing of a product the gap is: one of its table's cells, the page its row names, or a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Short {
  /// The cell at this place in the table, whose column's head reads as this.
  Unchecked { head: String, at: usize },
  /// The row names no page the product is sold on.
  NoPage,
  /// No product of the result has a picture.
  NoPicture,
}

impl Gap {
  /// What the gap is called in the fill's question and in the run's log.
  pub fn says(&self) -> String {
    match &self.short {
      Short::Unchecked { head, .. } => format!("{} of {:?} is unchecked", head, self.product),
      Short::NoPage => format!("the row {:?} names no page it is sold on", self.product),
      Short::NoPicture => "no product has a picture".to_owned(),
    }
  }

  /// Whether this gap, read off the fill's answer, is the one that was asked about: the same product, and the
  /// same thing short of it. A row whose name the fill made more complete is the same product, and a column
  /// whose head it shortened is the same column only where it stands in the same place.
  pub fn asked_as(&self, asked: &Gap) -> bool {
    if !same_product(&self.product, &asked.product) {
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
      (Short::NoPage, Short::NoPage) | (Short::NoPicture, Short::NoPicture) => true,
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
  /// What it was asked of a product whose row the answer carries no more: leaving a product out is not
  /// filling what was asked of it, so these count for nothing filled.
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

/// A result as the fill reads it: whether it carries product entries at all, the product rows its tables
/// carry, and what those rows and its pictures leave unfilled. A result that carries none is read as nothing:
/// no rows, no gaps.
#[derive(Debug, Clone, Default)]
pub struct Reading {
  entries: bool,
  rows: Vec<String>,
  gaps: Vec<Gap>,
}

impl Reading {
  /// The result, read for what it left unfilled: nothing, and no product rows, for a result that carries no
  /// product entries, which the fill does not read.
  pub fn read(result: &str) -> Reading {
    if !result.lines().any(|line| line.trim() == ITEM) {
      return Reading::default();
    }

    let mut rows: Vec<String> = Vec::new();
    let mut gaps: Vec<Gap> = Vec::new();

    for table in tables(result) {
      for row in table.rows {
        let Some(first) = row.first() else {
          continue;
        };

        rows.push(first.text.clone());

        if !first.linked {
          gaps.push(Gap {
            product: first.text.clone(),
            short: Short::NoPage,
          });
        }

        for (at, cell) in row.iter().enumerate().skip(1) {
          if cell.text.trim().eq_ignore_ascii_case(UNCHECKED) || cell.text.contains(UNCHECKED) {
            let head = table.head.get(at).cloned().unwrap_or_else(|| "?".to_owned());
            gaps.push(Gap {
              product: first.text.clone(),
              short: Short::Unchecked { head, at },
            });
          }
        }
      }
    }

    if !result.lines().any(|line| line.trim_start().starts_with(IMAGE)) {
      gaps.push(Gap {
        product: String::new(),
        short: Short::NoPicture,
      });
    }

    Reading {
      entries: true,
      rows,
      gaps,
    }
  }

  /// Whether the result carries product entries at all, which is all the fill reads a result for.
  pub fn holds_entries(&self) -> bool {
    self.entries
  }

  /// What the result leaves unfilled, in the order they stand.
  pub fn gaps(&self) -> &[Gap] {
    &self.gaps
  }

  /// What these gaps are called, joined for the fill's question and the run's log.
  pub fn said(gaps: &[Gap]) -> String {
    gaps.iter().map(Gap::says).collect::<Vec<_>>().join("; ")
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

  // Whether the answer still carries a row of the product a gap is about.
  fn carries(&self, gap: &Gap) -> bool {
    match &gap.short {
      Short::NoPicture => self.entries,
      _ => self.rows.iter().any(|row| same_product(row, &gap.product)),
    }
  }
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
