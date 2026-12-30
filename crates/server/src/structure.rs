//! A markdown text's structure (`docs/api.md`, 「The page」; `docs/runner.md`, 「The page」): a table written
//! without the row under its head given that row; a part of a text that starts inside a table read in it; the pieces of prose a part sends the translator and the
//! structure their translations are set back in; the citation marks a text holds; whether two texts agree in
//! their blocks and their marks; and the Korean that stands in an English part's place on a Korean side
//! made of it. The markdown is read by `pulldown-cmark`.

use std::collections::HashMap;
use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// The markdown a page's body is read with: tables, strikethrough and task lists.
pub fn options() -> Options {
  Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// Every citation mark in a text, `[n]` or `[n†]`, by where it stands and its key, the mark without its
/// brackets.
pub fn marks(text: &str) -> Vec<(Range<usize>, &str)> {
  let mut found = Vec::new();
  let mut from = 0;
  while let Some(at) = text[from..].find('[').map(|at| from + at) {
    let key_from = at + 1;
    let digits = text[key_from..].bytes().take_while(u8::is_ascii_digit).count();
    let mut key_to = key_from + digits;
    if digits > 0 && text[key_to..].starts_with('\u{2020}') {
      key_to += '\u{2020}'.len_utf8();
    }
    if digits > 0 && text[key_to..].starts_with(']') {
      found.push((at..key_to + 1, &text[key_from..key_to]));
      from = key_to + 1;
    } else {
      from = key_from;
    }
  }
  found
}

// Tables.

/// Whether a line is a table's row: it opens and closes with a pipe, the closing one not escaped.
fn row_line(line: &str) -> bool {
  let line = line.trim();
  line.len() > 1 && line.starts_with('|') && line.ends_with('|') && !line.ends_with("\\|")
}

/// The cells of a table's row, split at its pipes outside an escape, the outer pipes' empty edges dropped.
fn cells_of(line: &str) -> Vec<&str> {
  let line = line.trim();
  let mut cells = Vec::new();
  let (mut from, mut escaped) = (0, false);
  for (at, c) in line.char_indices() {
    if escaped {
      escaped = false;
    } else if c == '\\' {
      escaped = true;
    } else if c == '|' {
      cells.push(&line[from..at]);
      from = at + 1;
    }
  }
  cells.push(&line[from..]);
  if cells.first().is_some_and(|cell| cell.trim().is_empty()) {
    cells.remove(0);
  }
  if cells.last().is_some_and(|cell| cell.trim().is_empty()) {
    cells.pop();
  }
  cells
}

/// Whether a row is the one under a table's head: every cell dashes, a colon at either end aside.
fn head_row(line: &str) -> bool {
  let cells = cells_of(line);
  !cells.is_empty()
    && cells.iter().all(|cell| {
      let dashes = cell.trim().trim_start_matches(':').trim_end_matches(':');
      !dashes.is_empty() && dashes.chars().all(|c| c == '-')
    })
}

/// What a paragraph's source lacks to stand as a table.
struct Lacking {
  /// Where the head row stands in the paragraph, its line's end with it.
  head: Range<usize>,
  /// The row to set under the head, a line.
  row: String,
}

/// The table a paragraph's source holds without the row under its head: its first run of two or more lines
/// that are rows, none of them that row already. None where it holds no such run.
fn table_lacks(paragraph: &str) -> Option<Lacking> {
  let mut lines = Vec::new();
  let mut at = 0;
  for line in paragraph.split_inclusive('\n') {
    lines.push((at, line));
    at += line.len();
  }
  let from = lines.windows(2).position(|pair| row_line(pair[0].1) && row_line(pair[1].1))?;
  let rows: Vec<&str> =
    lines[from..].iter().map(|(_, line)| *line).take_while(|line| row_line(line)).collect();
  if rows.iter().any(|line| head_row(line)) {
    return None;
  }
  let (start, head) = lines[from];
  let columns = cells_of(head).len();
  if columns == 0 {
    return None;
  }
  let next = rows[1];
  let indent = &next[..next.len() - next.trim_start().len()];
  Some(Lacking {
    head: start..start + head.len(),
    row: format!("{indent}|{}\n", " --- |".repeat(columns)),
  })
}

/// A text with every table written without the row under its head given that row (`docs/runner.md`, 「The
/// page」): in a paragraph the library reads, its first run of rows, set apart from any prose before it.
pub fn mended(markdown: &str) -> String {
  let mut set: Vec<(usize, String)> = Vec::new();
  for (event, range) in Parser::new_ext(markdown, options()).into_offset_iter() {
    if let Event::Start(Tag::Paragraph) = event
      && let Some(lacks) = table_lacks(&markdown[range.clone()])
    {
      if lacks.head.start > 0 {
        set.push((range.start + lacks.head.start, "\n".to_string()));
      }
      set.push((range.start + lacks.head.end, lacks.row));
    }
  }
  if set.is_empty() {
    return markdown.to_string();
  }
  let mut out = String::with_capacity(markdown.len() + set.iter().map(|(_, t)| t.len()).sum::<usize>());
  let mut from = 0;
  for (at, text) in set {
    out.push_str(&markdown[from..at]);
    out.push_str(&text);
    from = at;
  }
  out.push_str(&markdown[from..]);
  out
}

// Parts of a table.

/// A table where it stands in a text: its head row, the row under it, and where it ends.
struct Table {
  head: Range<usize>,
  row: String,
  end: usize,
}

fn tables_of(text: &str) -> Vec<Table> {
  let mut found = Vec::new();
  for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
    match event {
      Event::Start(Tag::Table(_)) => {
        let mut lines = text[range.clone()].split_inclusive('\n');
        let head = lines.next().unwrap_or_default();
        let row = lines.next().unwrap_or_default();
        found.push(Table {
          head: range.start..range.start + head.len(),
          row: format!("{}\n", row.trim()),
          end: range.end,
        });
      }
      Event::Start(Tag::Paragraph) => {
        if let Some(lacks) = table_lacks(&text[range.clone()]) {
          found.push(Table {
            head: range.start + lacks.head.start..range.start + lacks.head.end,
            row: format!("{}\n", lacks.row.trim()),
            end: range.end,
          });
        }
      }
      _ => {}
    }
  }
  found
}

/// For each of `parts`, pieces of `text` in its order, the rows it is read after: where it starts inside a
/// table, that table's head row and the row under it, or the head row alone where it starts with the latter;
/// else nothing (`docs/api.md`, 「The page」).
pub fn openings(text: &str, parts: &[String]) -> Vec<String> {
  let tables = tables_of(text);
  let mut at = 0;
  parts
    .iter()
    .map(|part| {
      let Some(start) = text[at..].find(part.as_str()).map(|found| at + found) else {
        return String::new();
      };
      at = start + part.len();
      let Some(table) = tables.iter().find(|table| table.head.start < start && start < table.end) else {
        return String::new();
      };
      let head = format!("{}\n", text[table.head.clone()].trim());
      match start == table.head.end {
        true => head,
        false => head + &table.row,
      }
    })
    .collect()
}

/// A part's translation without the row under a table's head it holds as its second line, though the part's
/// opening holds that row already: translations were kept with one.
pub fn without_row(opening: &str, translated: &str) -> String {
  let mut lines: Vec<&str> = translated.split_inclusive('\n').collect();
  if opening.lines().count() == 2 && lines.get(1).is_some_and(|line| head_row(line)) {
    lines.remove(1);
  }
  lines.concat()
}

// Blocks.

/// The name a block's start is told by in a text's shape, or none for a span.
fn block_name(tag: &Tag<'_>) -> Option<String> {
  Some(match tag {
    Tag::Paragraph => "p".into(),
    Tag::Heading { level, .. } => format!("{level:?}"),
    Tag::BlockQuote(_) => "quote".into(),
    Tag::CodeBlock(_) => "code".into(),
    Tag::HtmlBlock => "html".into(),
    Tag::List(Some(_)) => "ol".into(),
    Tag::List(None) => "ul".into(),
    Tag::Item => "li".into(),
    Tag::FootnoteDefinition(_) => "footnote".into(),
    Tag::DefinitionList => "dl".into(),
    Tag::DefinitionListTitle => "dt".into(),
    Tag::DefinitionListDefinition => "dd".into(),
    Tag::Table(columns) => format!("table{}", columns.len()),
    Tag::TableHead => "head".into(),
    Tag::TableRow => "row".into(),
    Tag::TableCell => "cell".into(),
    Tag::MetadataBlock(_) => "meta".into(),
    Tag::Emphasis
    | Tag::Strong
    | Tag::Strikethrough
    | Tag::Superscript
    | Tag::Subscript
    | Tag::Link { .. }
    | Tag::Image { .. } => return None,
  })
}

/// Whether an end closes a block rather than a span.
fn block_end(end: &TagEnd) -> bool {
  !matches!(
    end,
    TagEnd::Emphasis
      | TagEnd::Strong
      | TagEnd::Strikethrough
      | TagEnd::Superscript
      | TagEnd::Subscript
      | TagEnd::Link
      | TagEnd::Image
  )
}

/// A text's shape: its blocks in order and nesting, a list item's paragraphs aside, and the keys of the
/// citation marks its text holds, sorted, a mark in code aside.
struct Shape {
  blocks: Vec<String>,
  cited: Vec<String>,
  /// For each block, how many headings stand at or before it.
  under: Vec<usize>,
  headings: Vec<String>,
}

fn shape(markdown: &str) -> Shape {
  let text = mended(markdown);
  let (mut blocks, mut cited) = (Vec::new(), Vec::new());
  let (mut under, mut headings) = (Vec::new(), Vec::<String>::new());
  let mut heading = false;
  let mut run = String::new();
  let mut code = false;
  // The blocks open, each by its name, or none for one the shape does not tell.
  let mut open: Vec<Option<String>> = Vec::new();
  for event in Parser::new_ext(&text, options()) {
    if let Event::Text(said) = &event {
      if !code {
        run.push_str(said);
      }
      if let Some(words) = headings.last_mut().filter(|_| heading) {
        words.push_str(said);
      }
      continue;
    }
    cited.extend(marks(&run).into_iter().map(|(_, key)| key.to_string()));
    run.clear();
    match &event {
      Event::Start(tag) => {
        code |= matches!(tag, Tag::CodeBlock(_));
        if matches!(tag, Tag::Heading { .. }) {
          heading = true;
          headings.push(String::new());
        }
        if let Some(name) = block_name(tag) {
          // A list item's paragraph is how loose its list is written, not a block of its own.
          let loose =
            matches!(tag, Tag::Paragraph) && open.last().is_some_and(|had| had.as_deref() == Some("li"));
          if !loose {
            blocks.push(name.clone());
            under.push(headings.len());
          }
          open.push((!loose).then_some(name));
        }
      }
      Event::End(end) if block_end(end) => {
        code &= !matches!(end, TagEnd::CodeBlock);
        heading &= !matches!(end, TagEnd::Heading(_));
        if open.pop().flatten().is_some() {
          blocks.push("/".into());
          under.push(headings.len());
        }
      }
      Event::Rule => {
        blocks.push("rule".into());
        under.push(headings.len());
      }
      Event::Code(said) => {
        if let Some(words) = headings.last_mut().filter(|_| heading) {
          words.push_str(said);
        }
      }
      _ => {}
    }
  }
  cited.extend(marks(&run).into_iter().map(|(_, key)| key.to_string()));
  cited.sort();
  Shape {
    blocks,
    cited,
    under,
    headings,
  }
}

/// Whether a translation agrees with its English text (`docs/api.md`, 「The page」): both read with a table
/// without the row under its head given it, the same blocks in the same order and nesting, each heading at
/// its level and each table with its columns, and the same citation marks, each as often.
pub fn agrees(english: &str, translated: &str) -> bool {
  difference(english, translated).is_none()
}

/// A block of a shape in words.
fn block_said(name: Option<&String>) -> String {
  let Some(name) = name else {
    return "nothing more".into();
  };
  if let Some(columns) = name.strip_prefix("table") {
    return format!("a table of {columns} columns");
  }
  if let Some(level) = name.strip_prefix('H') {
    return format!("a level {level} heading");
  }
  match name.as_str() {
    "/" => "the end of a block",
    "p" => "a paragraph",
    "quote" => "a quote",
    "code" => "a code block",
    "html" => "raw HTML",
    "ol" | "ul" => "a list",
    "li" => "a list item",
    "head" => "a table's head",
    "row" => "a table row",
    "cell" => "a table cell",
    "rule" => "a rule",
    other => other,
  }
  .into()
}

/// The first place a translation does not agree with its English text, or none where it agrees: the block,
/// by the English heading it stands under, else the citation mark.
pub fn difference(english: &str, translated: &str) -> Option<String> {
  let (en, said) = (shape(english), shape(translated));
  if let Some(at) =
    (0..en.blocks.len().max(said.blocks.len())).find(|at| en.blocks.get(*at) != said.blocks.get(*at))
  {
    let under = en.under.get(at).or(en.under.last()).copied().unwrap_or_default();
    let place = match under.checked_sub(1).and_then(|heading| en.headings.get(heading)) {
      Some(heading) => format!("under the heading \"{heading}\""),
      None => "before any heading".into(),
    };
    return Some(format!(
      "{place} the English holds {} where the Korean holds {}",
      block_said(en.blocks.get(at)),
      block_said(said.blocks.get(at))
    ));
  }
  let times = |cited: &[String], key: &str| cited.iter().filter(|had| *had == key).count();
  let key = en
    .cited
    .iter()
    .chain(&said.cited)
    .find(|key| times(&en.cited, key) != times(&said.cited, key))?;
  Some(format!(
    "the citation [{key}] stands in the English {} and in the Korean {} times",
    times(&en.cited, key),
    times(&said.cited, key)
  ))
}

/// Whether a part's translation agrees with the part, both read after the part's `opening`.
pub fn agrees_within(opening: &str, english: &str, translated: &str) -> bool {
  agrees(&format!("{opening}{english}"), &format!("{opening}{translated}"))
}

/// A text's top-level blocks, each where it stands in the text and whether it is a heading.
fn top_blocks(text: &str) -> Vec<(Range<usize>, bool)> {
  let mut found = Vec::new();
  let mut depth = 0usize;
  for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
    match &event {
      Event::Start(tag) if block_name(tag).is_some() => {
        if depth == 0 {
          found.push((range, matches!(tag, Tag::Heading { .. })));
        }
        depth += 1;
      }
      Event::End(end) if block_end(end) => depth = depth.saturating_sub(1),
      Event::Rule if depth == 0 => found.push((range, false)),
      _ => {}
    }
  }
  found
}

/// A text's top-level blocks gathered into its sections, a section opening at each heading.
fn sections_of(blocks: &[(Range<usize>, bool)]) -> Vec<Range<usize>> {
  let mut found: Vec<Range<usize>> = Vec::new();
  for (at, (_, heading)) in blocks.iter().enumerate() {
    match found.last_mut() {
      Some(open) if !heading => open.end = at + 1,
      _ => found.push(at..at + 1),
    }
  }
  found
}

/// For each of `parts`, pieces of `english` in its order, the text of `translated`, a translation of it,
/// that stands in its place: where both texts hold as many sections, the same top-level blocks of the same
/// section, each agreeing with its English block, the part beginning and ending between blocks. None for a
/// part that has no such place.
pub fn counterparts(english: &str, translated: &str, parts: &[String]) -> Vec<Option<String>> {
  let (eb, tb) = (top_blocks(english), top_blocks(translated));
  let (es, ts) = (sections_of(&eb), sections_of(&tb));
  let mut paired: HashMap<usize, usize> = HashMap::new();
  if es.len() == ts.len() {
    for (e, t) in es.iter().zip(&ts) {
      if e.len() != t.len() {
        continue;
      }
      for (ei, ti) in e.clone().zip(t.clone()) {
        if agrees(&english[eb[ei].0.clone()], &translated[tb[ti].0.clone()]) {
          paired.insert(ei, ti);
        }
      }
    }
  }
  let mut at = 0;
  parts
    .iter()
    .map(|part| {
      let start = english[at..].find(part.as_str()).map(|found| at + found)?;
      let end = start + part.len();
      at = end;
      let mut inside = Vec::new();
      for (index, (range, _)) in eb.iter().enumerate() {
        let within = range.start >= start && range.end <= end;
        if within {
          inside.push(index);
        } else if range.start < end && range.end > start {
          return None;
        }
      }
      let mapped: Option<Vec<usize>> = inside.iter().map(|index| paired.get(index).copied()).collect();
      let mapped = mapped?;
      let (first, last) = (*mapped.first()?, *mapped.last()?);
      Some(translated[tb[first].0.start..tb[last].0.end].trim_end().to_string())
    })
    .collect()
}

// Pieces of prose.

/// One piece of a text's prose: its words as the text writes them on one line, and whether they are a
/// heading's words or a table cell's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
  pub text: String,
  pub heading: bool,
  pub cell: bool,
}

/// A text's prose apart from its structure: its pieces of prose in order, and the text around them, kept as
/// the text writes it, one more than the pieces.
#[derive(Debug, Clone)]
pub struct Skeleton {
  pub pieces: Vec<Piece>,
  around: Vec<String>,
}

/// Whether an event is a span's, part of the prose a block holds.
fn spans(event: &Event<'_>) -> bool {
  match event {
    Event::Text(_)
    | Event::Code(_)
    | Event::InlineMath(_)
    | Event::InlineHtml(_)
    | Event::FootnoteReference(_)
    | Event::SoftBreak
    | Event::HardBreak => true,
    Event::Start(tag) => block_name(tag).is_none(),
    Event::End(end) => !block_end(end),
    _ => false,
  }
}

/// The prose a block holds as it is gathered: where it stands, and each link at its top with where its words
/// stand.
struct Gathered {
  range: Range<usize>,
  links: Vec<(Range<usize>, Option<Range<usize>>)>,
}

fn widened(range: &mut Range<usize>, by: &Range<usize>) {
  range.start = range.start.min(by.start);
  range.end = range.end.max(by.end);
}

/// Where a piece of prose stands once its citation marks at either edge are set outside it, and the words
/// of a link that is the whole of it in its place; none where it holds no letter.
fn refined(text: &str, gathered: &Gathered) -> Option<Range<usize>> {
  let mut range = gathered.range.clone();
  loop {
    let said = &text[range.clone()];
    let Some((place, _)) = marks(said).into_iter().next().filter(|(place, _)| place.start == 0) else {
      break;
    };
    let rest = &said[place.end..];
    if !(rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('[')) {
      break;
    }
    range.start += place.end + (rest.len() - rest.trim_start().len());
  }
  loop {
    let said = &text[range.clone()];
    let trimmed = said.trim_end();
    let Some((place, _)) =
      marks(trimmed).into_iter().last().filter(|(place, _)| place.end == trimmed.len())
    else {
      break;
    };
    let before = &trimmed[..place.start];
    range.end = range.start + before.trim_end().len();
  }
  if let [(whole, Some(words))] = gathered.links.as_slice()
    && *whole == range
  {
    range = words.clone();
  }
  text[range.clone()].chars().any(char::is_alphabetic).then_some(range)
}

/// A piece of prose on one line: each line's end, and the indentation and quote marks after it, one space.
fn one_line(text: &str, quoted: bool) -> String {
  text
    .lines()
    .enumerate()
    .map(|(at, line)| {
      let line = if at == 0 { line } else { line.trim_start() };
      let line = if at > 0 && quoted { line.trim_start_matches(['>', ' ']) } else { line };
      line.trim_end()
    })
    .filter(|line| !line.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

/// A text's prose apart from its structure (`docs/api.md`, 「The page」), read once a table without the row
/// under its head is given it: each heading's words, each paragraph, each list item's words and each table
/// cell a piece, a citation mark at either edge of it and a link that is the whole of it but its words kept
/// around it, and a piece holding no letter, every code block, diagram and raw HTML kept as written.
pub fn skeleton(markdown: &str) -> Skeleton {
  skeleton_within("", markdown)
}

/// A part's prose apart from its structure, the part read after its `opening`, of which nothing is a piece
/// or kept around one.
pub fn skeleton_within(opening: &str, part: &str) -> Skeleton {
  let text = mended(&format!("{opening}{part}"));
  let mut found: Vec<(Range<usize>, Piece)> = Vec::new();
  let mut open: Option<Gathered> = None;
  let (mut heading, mut cell, mut code, mut quotes) = (false, false, false, 0usize);
  // How deep in spans the reading is, and whether it is inside a link at the top of its block's prose.
  let (mut depth, mut linked) = (0usize, false);
  let mut close = |open: &mut Option<Gathered>, heading: bool, cell: bool, quoted: bool| {
    if let Some(gathered) = open.take()
      && let Some(range) = refined(&text, &gathered)
    {
      let said = one_line(&text[range.clone()], quoted);
      found.push((
        range,
        Piece {
          text: said,
          heading,
          cell,
        },
      ));
    }
  };
  for (event, range) in Parser::new_ext(&text, options()).into_offset_iter() {
    if !code && spans(&event) {
      let gathered = open.get_or_insert_with(|| Gathered {
        range: range.clone(),
        links: Vec::new(),
      });
      widened(&mut gathered.range, &range);
      match &event {
        Event::Start(Tag::Link { .. }) if depth == 0 => {
          gathered.links.push((range.clone(), None));
          linked = true;
        }
        Event::End(_) if depth == 1 => linked = false,
        _ if depth > 0 && linked => {
          if let Some((_, words)) = gathered.links.last_mut() {
            match words {
              Some(words) => widened(words, &range),
              None => *words = Some(range.clone()),
            }
          }
        }
        _ => {}
      }
      match &event {
        Event::Start(_) => depth += 1,
        Event::End(_) => depth = depth.saturating_sub(1),
        _ => {}
      }
      continue;
    }
    close(&mut open, heading, cell, quotes > 0);
    (depth, linked) = (0, false);
    match &event {
      Event::Start(Tag::Heading { .. }) => heading = true,
      Event::End(TagEnd::Heading(_)) => heading = false,
      Event::Start(Tag::TableCell) => cell = true,
      Event::End(TagEnd::TableCell) => cell = false,
      Event::Start(Tag::CodeBlock(_)) => code = true,
      Event::End(TagEnd::CodeBlock) => code = false,
      Event::Start(Tag::BlockQuote(_)) => quotes += 1,
      Event::End(TagEnd::BlockQuote(_)) => quotes = quotes.saturating_sub(1),
      _ => {}
    }
  }
  close(&mut open, heading, cell, quotes > 0);
  let mut around = Vec::with_capacity(found.len() + 1);
  let mut pieces = Vec::with_capacity(found.len());
  let mut from = opening.len();
  for (range, piece) in found.into_iter().filter(|(range, _)| range.start >= opening.len()) {
    around.push(text[from..range.start].to_string());
    pieces.push(piece);
    from = range.end;
  }
  around.push(text[from..].to_string());
  Skeleton { pieces, around }
}

/// The mark a line of prose opens a block with, a heading's, a quote's, a list item's or a rule's: where
/// the mark stands to be escaped. None where it opens none.
fn block_mark(line: &str) -> Option<usize> {
  let first = line.chars().next()?;
  let rest = &line[first.len_utf8()..];
  match first {
    '#' | '>' => Some(0),
    '-' | '+' | '*' if rest.is_empty() || rest.starts_with(' ') => Some(0),
    '-' | '*' | '_' if line.starts_with("---") || line.starts_with("***") || line.starts_with("___") => {
      Some(0)
    }
    '0'..='9' => {
      let digits = line.bytes().take_while(u8::is_ascii_digit).count();
      let after = &line[digits..];
      (digits <= 9 && (after.starts_with(". ") || after.starts_with(") ") || after == "." || after == ")"))
        .then_some(digits)
    }
    _ => None,
  }
}

/// A translation with its citation marks its English piece's: a mark it added taken out, then each mark it
/// lost set at its end.
pub fn marked_as(english: &str, translated: &str) -> String {
  let mut owed: HashMap<&str, usize> = HashMap::new();
  for (_, key) in marks(english) {
    *owed.entry(key).or_default() += 1;
  }
  let mut out = String::with_capacity(translated.len());
  let mut from = 0;
  for (place, key) in marks(translated) {
    match owed.get_mut(key) {
      Some(left) if *left > 0 => *left -= 1,
      _ => {
        out.push_str(translated[from..place.start].trim_end_matches(' '));
        from = place.end;
      }
    }
  }
  out.push_str(&translated[from..]);
  let lost: Vec<&str> = marks(english)
    .into_iter()
    .filter_map(|(place, key)| {
      let left = owed.get_mut(key)?;
      (*left > 0).then(|| {
        *left -= 1;
        &english[place]
      })
    })
    .collect();
  let out = out.trim().to_string();
  match lost.is_empty() {
    true => out,
    false => format!("{out} {}", lost.concat()),
  }
}

impl Skeleton {
  /// The text with each piece's translation in its place, on one line, a pipe in a cell's escaped and a
  /// block's mark it opens with and its English piece does not escaped; a piece with no translation stands
  /// as written.
  pub fn filled(&self, said: &[String]) -> String {
    let mut out = String::new();
    for (at, piece) in self.pieces.iter().enumerate() {
      out.push_str(&self.around[at]);
      let mut text = match said.get(at) {
        Some(translated) => one_line(translated, false),
        None => piece.text.clone(),
      };
      if piece.cell {
        text = escaped_pipes(&text);
      }
      if let Some(mark) = block_mark(&text).filter(|_| block_mark(&piece.text).is_none()) {
        text.insert(mark, '\\');
      }
      out.push_str(&text);
    }
    out.push_str(self.around.last().map(String::as_str).unwrap_or_default());
    out
  }
}

/// A cell's text with every pipe not escaped yet escaped.
fn escaped_pipes(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  let mut escaped = false;
  for c in text.chars() {
    if c == '|' && !escaped {
      out.push('\\');
    }
    escaped = c == '\\' && !escaped;
    out.push(c);
  }
  out
}
