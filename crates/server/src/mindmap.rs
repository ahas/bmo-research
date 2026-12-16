//! The mind map a research's result holds (`docs/runner.md`, 「The mind map」): each `SECTION:` block a node
//! around the subject, placed and linked by its `NODE:`, `UNDER:` and `LINK:` lines; what a result still lacks
//! of the nodes its run is held to; the map of a run; and the map as a Mermaid diagram, on each side of a page.

use std::collections::HashSet;

use bmo_research_client::{PresetLink, PresetMap, PresetNode, ResearchRunMap, RunMapNode};

use crate::document::{after, parts, section_heading};
use crate::fill::{section_spans, studies};
use crate::{reading, structure, words};

/// The line marking a section as one of the preset's nodes, by its key.
const NODE: &str = "NODE:";

/// The line hanging a section under another, by that one's name.
const UNDER: &str = "UNDER:";

/// The line linking a section to another, by that one's name and the relation.
const LINK: &str = "LINK:";

/// The lines that open what follows a result's body.
const CLOSING: [&str; 2] = ["UNCONFIRMED:", "LISTEN:"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MindMap {
  pub nodes: Vec<Node>,
  pub links: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
  /// The preset node's key where the section is marked as one, else the section's name.
  pub key: String,
  pub name: String,
  /// The key of the node it hangs under; none under the subject.
  pub parent: Option<String>,
  /// Whether the section is marked as a preset node.
  pub marked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
  pub from: String,
  pub to: String,
  /// Empty where the line says no relation.
  pub label: String,
}

// A section as its map lines write it, other sections still named and not yet found.
struct Written<'a> {
  name: String,
  node: Option<&'a str>,
  under: Option<&'a str>,
  links: Vec<(&'a str, &'a str)>,
}

/// The map a result holds. Sections of one name are one node, and a preset key marks the first section naming
/// it. An `UNDER` or `LINK` naming no other section is passed over, as is an `UNDER` that would close a circle.
pub fn read(result: &str) -> MindMap {
  let lines: Vec<&str> = result.lines().collect();
  let mut written: Vec<Written> = Vec::new();

  for (name, from, to) in section_spans(&lines) {
    if name.is_empty() {
      continue;
    }
    let at = written.iter().position(|section| section.name == name).unwrap_or_else(|| {
      written.push(Written {
        name,
        node: None,
        under: None,
        links: Vec::new(),
      });
      written.len() - 1
    });
    let section = &mut written[at];
    for line in &lines[from + 1..to.min(lines.len())] {
      if let Some(key) = after(line, NODE).filter(|key| !key.is_empty()) {
        section.node = Some(key);
      } else if let Some(parent) = after(line, UNDER) {
        section.under = Some(parent);
      } else if let Some(link) = after(line, LINK) {
        let link = parts(link);
        section.links.push((link[0], link.get(1).copied().unwrap_or_default()));
      }
    }
  }

  let named = |name: &str, but: usize| {
    written.iter().position(|section| section.name == name).filter(|at| *at != but)
  };
  let marked: Vec<Option<&str>> = written
    .iter()
    .enumerate()
    .map(|(at, section)| section.node.filter(|key| !written[..at].iter().any(|s| s.node == Some(*key))))
    .collect();
  let key_of = |at: usize| marked[at].map_or_else(|| written[at].name.clone(), str::to_owned);

  let mut parents: Vec<Option<usize>> = written
    .iter()
    .enumerate()
    .map(|(at, section)| section.under.and_then(|name| named(name, at)))
    .collect();
  for at in 0..parents.len() {
    let mut above = std::iter::successors(parents[at], |parent| parents[*parent]).take(parents.len());
    if above.any(|parent| parent == at) {
      parents[at] = None;
    }
  }

  let mut map = MindMap::default();
  for (at, section) in written.iter().enumerate() {
    map.nodes.push(Node {
      key: key_of(at),
      name: section.name.clone(),
      parent: parents[at].map(key_of),
      marked: marked[at].is_some(),
    });
    for (name, label) in &section.links {
      let Some(to) = named(name, at) else {
        continue;
      };
      let link = Link {
        from: key_of(at),
        to: key_of(to),
        label: (*label).to_owned(),
      };
      if !map.links.contains(&link) {
        map.links.push(link);
      }
    }
  }
  map
}

/// Where a result's map lines stand: those within a `SECTION:` block, which are the ones `read` takes.
pub fn map_lines(lines: &[&str]) -> HashSet<usize> {
  section_spans(lines)
    .into_iter()
    .flat_map(|(_, from, to)| from + 1..to.min(lines.len()))
    .filter(|at| [NODE, UNDER, LINK].iter().any(|word| after(lines[*at], word).is_some()))
    .collect()
}

impl MindMap {
  /// The links a node writes, each the name it links to with the relation in brackets; none where it writes
  /// none.
  pub fn links_of(&self, key: &str) -> Option<String> {
    let said: Vec<String> = self
      .links
      .iter()
      .filter(|link| link.from == key)
      .filter_map(|link| {
        let to = self.nodes.iter().find(|node| node.key == link.to)?;
        Some(match link.label.is_empty() {
          true => to.name.clone(),
          false => format!("{} ({})", to.name, link.label),
        })
      })
      .collect();
    (!said.is_empty()).then(|| said.join(", "))
  }
}

/// A run's map as its result holds it, against the nodes it was asked with: every section a node, then each of
/// the run's nodes no section is marked as. None for study material, which carries no map. `query` names the
/// subject where the result writes no `TITLE:` line, and `language` is the run's language.
pub fn of_run(written: &str, required: &PresetMap, query: &str, language: &str) -> Option<ResearchRunMap> {
  if studies(written) {
    return None;
  }
  let words = words::search_document(language);
  let map = read(written);
  let mut nodes: Vec<RunMapNode> = map
    .nodes
    .iter()
    .map(|node| RunMapNode {
      key: node.key.clone(),
      name: section_heading(&node.name, words).to_owned(),
      parent: node.parent.clone(),
      required: node.marked && required.nodes.iter().any(|held| held.key == node.key),
      stands: true,
    })
    .collect();
  nodes.extend(missing(&map, required).into_iter().map(|node| RunMapNode {
    key: node.key.clone(),
    name: node_name(node, language).to_owned(),
    parent: None,
    required: true,
    stands: false,
  }));
  let title = written.lines().find_map(|line| after(line, "TITLE:")).filter(|title| !title.is_empty());
  Some(ResearchRunMap {
    subject: title.unwrap_or(query.trim()).to_owned(),
    nodes,
    links: map
      .links
      .into_iter()
      .map(|link| PresetLink {
        from: link.from,
        to: link.to,
        label: link.label,
      })
      .collect(),
  })
}

/// A translated side's body with the map's diagram drawn under its own headings: each node named by the
/// heading of the side that stands where its English one does, the subject by the side's title. A node with no
/// such heading keeps its name, and a body without the English diagram stands as it is.
pub fn redrawn(map: &MindMap, (english, title): (&str, &str), (side, side_title): (&str, &str)) -> String {
  let (headings, lines): (Vec<String>, Vec<String>) = reading::sections(english)
    .into_iter()
    .filter_map(|(text, from, _)| Some((text, english[from..].split_inclusive('\n').next()?.to_owned())))
    .unzip();
  let places = structure::counterparts(english, side, &lines);
  let mut renamed = map.clone();
  for node in &mut renamed.nodes {
    let heading = reading::first_heading(&format!("## {}", node.name));
    let said = headings
      .iter()
      .zip(&places)
      .find(|(text, _)| Some(*text) == heading.as_ref())
      .and_then(|(_, place)| reading::first_heading(place.as_deref()?));
    if let Some(said) = said {
      node.name = said;
    }
  }
  side.replace(&mermaid(map, title), &mermaid(&renamed, side_title))
}

/// The nodes of `required`, a run's map, that do not stand: a node stands once a section is marked with its
/// key.
pub fn missing<'a>(map: &MindMap, required: &'a PresetMap) -> Vec<&'a PresetNode> {
  required
    .nodes
    .iter()
    .filter(|node| !map.nodes.iter().any(|stood| stood.marked && stood.key == node.key))
    .collect()
}

/// The nodes of `required` a result lacks: none for study material, which carries no map.
pub fn lacking<'a>(result: &str, required: &'a PresetMap) -> Vec<&'a PresetNode> {
  match studies(result) {
    true => Vec::new(),
    false => missing(&read(result), required),
  }
}

/// The result with `sections` at the end of its body, before the unconfirmed part and the narration.
pub fn with_sections(result: &str, sections: &str) -> String {
  let lines: Vec<&str> = result.trim_end().lines().collect();
  let at = lines
    .iter()
    .position(|line| CLOSING.iter().any(|closing| line.trim().starts_with(closing)))
    .unwrap_or(lines.len());
  let (body, closing) = lines.split_at(at);
  format!("{}\n\n{}\n\n{}", body.join("\n").trim_end(), sections.trim_end(), closing.join("\n"))
    .trim_end()
    .to_owned()
    + "\n"
}

/// The result less each node's section whose name ends with one of `marks`.
pub fn without_nodes(result: &str, marks: &[String]) -> String {
  let lines: Vec<&str> = result.lines().collect();
  let dropped: Vec<(usize, usize)> = section_spans(&lines)
    .into_iter()
    .map(|(name, from, to)| (name, from, to.min(lines.len())))
    .filter(|(name, from, to)| {
      marks.iter().any(|mark| name.ends_with(mark))
        && lines[*from..*to].iter().any(|line| after(line, NODE).is_some())
    })
    .map(|(_, from, to)| (from, to))
    .collect();
  lines
    .iter()
    .enumerate()
    .filter(|(at, _)| !dropped.iter().any(|(from, to)| (*from..*to).contains(at)))
    .map(|(_, line)| format!("{line}\n"))
    .collect()
}

/// A node as a run's log and its writer are told of it: its key and its name.
pub fn node_label(key: &str, name: &str) -> String {
  format!("{key} ({name:?})")
}

/// A preset node's name in a document of this language, `ko` or `en`.
pub fn node_name<'a>(node: &'a PresetNode, language: &str) -> &'a str {
  if language == "ko" { &node.ko } else { &node.en }
}

/// The map as a top-down Mermaid flowchart with the subject in the middle: the first half of the branches under
/// it stand below it and the rest above, tree edges solid and links dotted. A link takes a rank of its own,
/// which a page scrolls down to and would have to shrink to fit across.
pub fn mermaid(map: &MindMap, title: &str) -> String {
  let at = |key: &str| map.nodes.iter().position(|node| node.key == key);
  let above = |node: usize| map.nodes[node].parent.as_deref().and_then(at);
  let tops: Vec<usize> = (0..map.nodes.len()).filter(|node| above(*node).is_none()).collect();
  let below = &tops[..tops.len().div_ceil(2)];

  let mut lines = vec!["flowchart TD".to_owned(), format!("  subject([\"{}\"])", escaped(title))];
  for (n, node) in map.nodes.iter().enumerate() {
    lines.push(format!("  n{n}[\"{}\"]", escaped(&node.name)));
  }
  for n in 0..map.nodes.len() {
    let parent = above(n).map_or_else(|| "subject".to_owned(), |p| format!("n{p}"));
    let top = std::iter::successors(Some(n), |node| above(*node)).take(map.nodes.len()).last();
    lines.push(match top.is_some_and(|top| below.contains(&top)) {
      true => format!("  {parent} --- n{n}"),
      false => format!("  n{n} --- {parent}"),
    });
  }
  for link in &map.links {
    let (Some(from), Some(to)) = (at(&link.from), at(&link.to)) else {
      continue;
    };
    lines.push(match link.label.is_empty() {
      true => format!("  n{from} -.-> n{to}"),
      false => format!("  n{from} -. \"{}\" .-> n{to}", escaped(&link.label)),
    });
  }
  lines.join("\n")
}

// A label as Mermaid reads it between quotes: what it would take as markup or as the label's end written as
// its entity codes.
fn escaped(text: &str) -> String {
  text
    .chars()
    .map(|c| match c {
      '#' => "#35;".to_owned(),
      '"' => "#quot;".to_owned(),
      '&' => "#amp;".to_owned(),
      '<' => "#lt;".to_owned(),
      '>' => "#gt;".to_owned(),
      '`' => "#96;".to_owned(),
      other => other.to_string(),
    })
    .collect()
}
