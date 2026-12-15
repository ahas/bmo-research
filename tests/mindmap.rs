//! The mind map a result holds (docs/runner.md, 「The mind map」): its sections read as nodes placed and linked
//! by their map lines, the preset nodes it still lacks, and the map drawn as a Mermaid diagram.

use bmo_research_client::{PresetMap, PresetNode};
use research_server::mindmap::{self, Link, MindMap, Node};

const RESULT: &str = "TITLE: Thing-7B\n\
  VERDICT:\n\
  It serves.\n\
  SECTION: Claims\n\
  NODE: maker-claims\n\
  The maker says it is fast.\n\
  SECTION: Figures\n\
  NODE: maker-figures\n\
  UNDER: Claims\n\
  LINK: Claims :: backs\n\
  LINK: Claims :: backs\n\
  LINK: Nowhere :: lost\n\
  LINK: Figures :: itself\n\
  40 ms.\n\
  SECTION: Price\n\
  UNDER: Nowhere\n\
  LINK: Figures\n\
  9 USD.\n\
  UNCONFIRMED:\n\
  NODE: purpose\n";

fn node(key: &str, name: &str, parent: Option<&str>, marked: bool) -> Node {
  Node {
    key: key.to_owned(),
    name: name.to_owned(),
    parent: parent.map(str::to_owned),
    marked,
  }
}

fn link(from: &str, to: &str, label: &str) -> Link {
  Link {
    from: from.to_owned(),
    to: to.to_owned(),
    label: label.to_owned(),
  }
}

fn required(keys: &[&str]) -> PresetMap {
  PresetMap {
    nodes: keys
      .iter()
      .map(|key| PresetNode {
        key: (*key).to_owned(),
        ko: (*key).to_owned(),
        en: (*key).to_owned(),
        holds: "Something.".to_owned(),
        optional: false,
        x: None,
        y: None,
      })
      .collect(),
    links: Vec::new(),
  }
}

#[test]
fn each_section_is_a_node_placed_and_linked_by_its_map_lines() {
  let map = mindmap::read(RESULT);
  assert_eq!(
    map.nodes,
    [
      node("maker-claims", "Claims", None, true),
      node("maker-figures", "Figures", Some("maker-claims"), true),
      node("Price", "Price", None, false),
    ]
  );
  assert_eq!(
    map.links,
    [link("maker-figures", "maker-claims", "backs"), link("Price", "maker-figures", "")],
    "a link written twice stands once, and one naming no other section not at all"
  );
}

#[test]
fn an_under_that_closes_a_circle_is_passed_over_and_a_key_marks_one_section() {
  let map = mindmap::read(
    "SECTION: A\nNODE: purpose\nUNDER: B\nSECTION: B\nNODE: purpose\nUNDER: A\nSECTION: A\nUNDER: C\n\
     SECTION: C\n",
  );
  assert_eq!(
    map.nodes,
    [
      node("purpose", "A", Some("C"), true),
      node("B", "B", Some("purpose"), false),
      node("C", "C", None, false),
    ]
  );

  let circle = mindmap::read("SECTION: A\nUNDER: B\nSECTION: B\nUNDER: A\n");
  assert_eq!(circle.nodes, [node("A", "A", None, false), node("B", "B", Some("A"), false)]);
}

#[test]
fn a_node_is_missing_until_a_section_is_marked_with_its_key() {
  let mut map = mindmap::read(RESULT);
  map.nodes.push(node("purpose", "purpose", None, false));
  let held = required(&["maker-claims", "purpose", "community"]);
  let missing: Vec<&str> = mindmap::missing(&map, &held).iter().map(|n| n.key.as_str()).collect();
  assert_eq!(missing, ["purpose", "community"]);
}

#[test]
fn the_diagram_holds_the_subject_between_its_branches_with_links_dotted_and_labelled() {
  let drawn = mindmap::mermaid(&mindmap::read(RESULT), "Thing-7B");
  assert_eq!(
    drawn,
    "flowchart LR\n\
     \x20 subject([\"Thing-7B\"])\n\
     \x20 n0[\"Claims\"]\n\
     \x20 n1[\"Figures\"]\n\
     \x20 n2[\"Price\"]\n\
     \x20 subject --- n0\n\
     \x20 n0 --- n1\n\
     \x20 n2 --- subject\n\
     \x20 n1 -. \"backs\" .-> n0\n\
     \x20 n2 -.-> n1"
  );
}

#[test]
fn a_label_s_marks_are_written_as_the_diagram_s_entity_codes() {
  let map = MindMap {
    nodes: vec![node("a", "say \"no\" <b> & `c` #1", None, false)],
    links: Vec::new(),
  };
  assert!(
    mindmap::mermaid(&map, "S").contains("n0[\"say #quot;no#quot; #lt;b#gt; #amp; #96;c#96; #35;1\"]")
  );
}
