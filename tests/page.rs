//! A deep dive's page drawn (`docs/runner.md`, 「The page」): its diagrams written for Mermaid, which the page
//! loads only where it holds one, its charts written for Vega-Lite, its marked pictures, its listen band
//! referring to each narration attached by its name, and the line under its title saying where the research
//! came from.

use research_server::mindmap::{self, MindMap, Node};
use research_server::page::{
  Figure, Side, Sound, attachment_address, compose, compose_with, opening, origin_line,
};

const MERMAID: &str = "https://cdn.jsdelivr.net/npm/mermaid@12.0.0/dist/mermaid.min.js";

fn page(body: &str) -> String {
  compose(
    &[Side {
      code: "en",
      title: "Thing-7B",
      description: None,
      origin: None,
      body,
    }],
    &[],
  )
}

#[test]
fn a_mermaid_block_is_a_diagram_the_page_draws_with_mermaid_loaded_once() {
  let body = "## How it runs\n\n```mermaid\nflowchart TD\n  A[\"Ask <b>\"] --> B\n```\n\n```mermaid\ngraph LR\n  C --> D\n```\n\n```rust\nfn main() {}\n```\n";
  let html = page(body);
  assert!(
    html.contains("<pre class=\"mermaid\">flowchart TD\n  A[&quot;Ask &lt;b&gt;&quot;] --&gt; B\n</pre>"),
    "{html}"
  );
  assert!(!html.contains("language-mermaid"), "no code block stands for a diagram: {html}");
  assert!(html.contains("class=\"language-rust\""), "another fenced block stays code");
  assert_eq!(html.matches(&format!("<script src=\"{MERMAID}\"></script>")).count(), 1);
  for said in [
    "startOnLoad:true",
    "securityLevel:\"strict\"",
    "\"dark\"",
    "\"neutral\"",
    "prefers-color-scheme: dark",
  ] {
    assert!(html.contains(said), "{said}");
  }
}

#[test]
fn a_page_with_no_diagram_loads_nothing() {
  let html = page("## How it runs\n\n```text\nflowchart TD\n```\n\nIt runs.\n");
  assert!(!html.contains("class=\"mermaid\""));
  assert!(!html.contains("<script"), "{html}");
}

#[test]
fn the_listen_band_stands_under_the_title_with_a_reference_to_each_narration_attached() {
  let sides = [
    Side {
      code: "ko",
      title: "Thing-7B (ko)",
      description: None,
      origin: None,
      body: "The body (ko).",
    },
    Side {
      code: "en",
      title: "Thing-7B",
      description: None,
      origin: None,
      body: "The body.",
    },
  ];
  let sounds = [
    Sound {
      code: "ko",
      name: "narration-ko.ogg",
    },
    Sound {
      code: "en",
      name: "narration-en.ogg",
    },
  ];
  let html = compose(&sides, &sounds);
  let band = html.find("<section class=\"listen\">").expect("the band stands");
  assert!(
    html.find("</header>").unwrap() < band && band < html.find("<article").unwrap(),
    "{html}"
  );
  let words = research_server::words::page();
  for side in ["ko", "en"] {
    let heading = &words.language(side).unwrap().listen;
    let marked = format!("<p data-language=\"{side}\" lang=\"{side}\">{heading}</p>");
    assert!(html.contains(&marked), "{marked} missing from {html}");
  }
  assert!(
    html.contains("<audio src=\"attachment:narration-ko.ogg\" data-language=\"ko\"></audio>"),
    "{html}"
  );
  assert!(
    html.contains("<audio src=\"attachment:narration-en.ogg\" data-language=\"en\"></audio>"),
    "{html}"
  );
  assert!(!html.contains("data:"), "no sound is embedded: {html}");
  assert!(!html.contains("controls"), "the archive draws the player: {html}");
  assert!(
    html.contains("querySelectorAll(\"[data-language]\")"),
    "the switch finds the players by language"
  );
  assert!(!html.contains("audio[data-language]"));
}

#[test]
fn a_page_opens_on_the_reader_s_language_with_korean_as_its_fallback() {
  let codes = ["ko", "en"];
  assert_eq!(opening(&codes, &["en-US", "en"], None), Some("en"), "an English reader opens English");
  assert_eq!(opening(&codes, &["ko-KR", "ko"], None), Some("ko"), "a Korean reader opens Korean");
  assert_eq!(
    opening(&codes, &["fr-FR"], None),
    Some("ko"),
    "Korean stands where the language is not held"
  );
  assert_eq!(opening(&codes, &["ko-KR"], Some("en")), Some("en"), "the reader's named language wins");
  assert_eq!(opening(&codes, &[], None), Some("ko"), "the fallback is Korean");
  assert_eq!(opening(&["en"], &["ko-KR"], None), Some("en"), "the only side shows");
  assert_eq!(opening(&["ko", "en"], &["fr-FR"], Some("en")), Some("en"), "a named held side is taken");
  assert_eq!(opening(&[], &["en"], None), None, "no side opens");
}

#[test]
fn the_page_chooses_its_side_before_the_body_and_starts_the_switch_and_narration_on_it() {
  let sides = [
    Side {
      code: "ko",
      title: "Thing-7B (ko)",
      description: None,
      origin: None,
      body: "The body (ko).",
    },
    Side {
      code: "en",
      title: "Thing-7B",
      description: None,
      origin: None,
      body: "The body.",
    },
  ];
  let sounds = [
    Sound {
      code: "ko",
      name: "narration-ko.ogg",
    },
    Sound {
      code: "en",
      name: "narration-en.ogg",
    },
  ];
  let html = compose(&sides, &sounds);
  assert!(
    html.contains("<html lang=\"ko\" data-shown=\"ko\" data-languages=\"ko,en\" data-fallback=\"ko\">"),
    "{html}"
  );
  let reader = html.find("navigator.languages").expect("the reader's languages are read");
  assert!(reader < html.find("<body>").unwrap(), "the side is chosen before the body is drawn");
  assert!(
    html.contains("from_reader!==fallback"),
    "the reader's named language is not the fallback"
  );
  assert!(html.contains("navigator.language"), "the browser's language is read");
  assert!(
    html.contains("html[data-shown=\"en\"] [data-language]:not([data-language=\"en\"]){display:none}")
  );
  assert!(
    html.contains("var current=root.getAttribute(\"data-shown\");if(current){show(current);}"),
    "the switch starts on the side the page opened on: {html}"
  );
  for code in ["ko", "en"] {
    assert!(
      html.contains(&format!("data-language=\"{code}\"")),
      "the {code} side and its narration are marked"
    );
  }
}

#[test]
fn a_picture_the_page_kept_stands_where_the_body_names_it_with_its_caption() {
  let sides = [Side {
    code: "en",
    title: "Thing-7B",
    description: None,
    origin: None,
    body: "## How it looks\n\n![the settings screen — Source: the maker's page](picture-01)\n",
  }];
  let figures = [Figure {
    target: "picture-01".into(),
    address: "data:image/png;base64,iVBORw0KGgo=".into(),
    name: "picture-01.png".into(),
  }];
  let html = compose_with(&sides, &[], &figures);
  assert!(html.contains("<span class=\"picture\">"), "{html}");
  assert!(
    html.contains("<img src=\"data:image/png;base64,iVBORw0KGgo=\" alt=\"the settings screen — Source: the maker&#39;s page\" data-attachment=\"picture-01.png\">"),
    "{html}"
  );
  assert!(
    html.contains("<span class=\"caption\">the settings screen — Source: the maker&#39;s page</span>"),
    "{html}"
  );
  assert!(html.contains(".picture img{max-width:100%"), "the pictures' style is set: {html}");
  assert!(html.contains("data:image/png;base64"), "the page draws its own kept copy");
}

#[test]
fn a_picture_no_figure_names_is_drawn_from_its_own_address() {
  let html = page("![a screen](https://example.org/screen.png)\n");
  assert!(html.contains("<img src=\"https://example.org/screen.png\" alt=\"a screen\">"), "{html}");
  assert!(!html.contains("class=\"picture\""), "no caption is written around it: {html}");
  assert!(!html.contains(".picture img"), "the pictures' style stands only where a picture does");
}

#[test]
fn a_page_with_no_narration_attached_has_no_band_and_a_name_is_percent_encoded() {
  assert!(!page("The body.").contains("class=\"listen\""));
  assert_eq!(attachment_address("narration-ko.ogg"), "attachment:narration-ko.ogg");
  assert_eq!(attachment_address("a sound #1.ogg"), "attachment:a%20sound%20%231.ogg");
}

#[test]
fn the_line_saying_where_the_research_came_from_stands_under_the_title_its_marks_as_text() {
  use bmo_research_client::{Item, ItemState, Origin, OriginKind, Shape};
  let item = |origin: Origin, source_id: Option<i64>| Item {
    id: 3,
    category_name: "it".into(),
    key: "example.org/thing".into(),
    name: "Thing-7B".into(),
    maker: None,
    address: None,
    kind: "asked".into(),
    shape: Shape::Manual,
    source_id,
    asked: true,
    origin,
    priority: 1,
    state: ItemState::Waiting,
    tries: 0,
    retry_at: None,
    run_id: None,
    document_id: None,
    title: None,
    description: None,
    share_url: None,
    languages: vec![],
    narrations: vec![],
    pending: vec![],
    pending_retry_at: None,
    fit: false,
    touches: None,
    plan: None,
    job_item_id: None,
    repair_item_id: None,
    error: None,
    error_at: None,
    found_at: 0,
    created_at: 0,
    changed_at: 0,
  };
  let none = Origin {
    kind: OriginKind::Asked,
    source: None,
    because: None,
    item_id: None,
    document_id: None,
    title: None,
    share_url: None,
  };
  let words = research_server::words::page().language("en").unwrap();
  let asked = origin_line(&item(none.clone(), None), "en", None).unwrap();
  assert_eq!(asked, words.asked);
  let source = Origin {
    kind: OriginKind::Source,
    ..none.clone()
  };
  let found = origin_line(&item(source.clone(), Some(4)), "en", None).unwrap();
  assert!(found.contains("#4"), "a source that no longer stands is named by its number: {found}");
  let follow = Origin {
    kind: OriginKind::FollowUp,
    because: Some("Is *this* the [lighter] one?".into()),
    document_id: Some(812),
    title: Some("Parent_7B".into()),
    share_url: Some("https://share.example/d812".into()),
    ..none
  };
  let line = origin_line(&item(follow.clone(), None), "en", None).unwrap();
  let untitled = Origin {
    title: None,
    ..follow.clone()
  };
  assert!(
    origin_line(&item(untitled, None), "en", None)
      .unwrap()
      .starts_with(&research_server::words::fill(&words.follow_up_untitled, &[("document", "812")]))
  );
  let html = compose(
    &[Side {
      code: "en",
      title: "Thing-7B",
      description: Some("A thing."),
      origin: Some(&line),
      body: "The body.",
    }],
    &[],
  );
  let at = html.find("<div class=\"origin\">").expect("the line stands");
  assert!(html.find("A thing.").unwrap() < at && at < html.find("</header>").unwrap(), "{html}");
  assert!(html.contains(&format!("<strong>{}:</strong>", words.origin)));
  assert!(html.contains("<a href=\"https://share.example/d812\">Parent_7B</a>"), "{html}");
  assert!(html.contains("Is *this* the [lighter] one?"), "the marks stand as text: {html}");
  assert!(!page("The body.").contains("class=\"origin\""), "a page handed no origin prints none");
}

const CITED: &str = "## The answer\n\nIt runs on 8 GB. [1][2]\n\nIt was out in May [3\u{2020}], not June [9], and [1] again.\n\n```text\nThe [1] in code.\n```\n\nSee [the card [1]](https://example.org/card).\n\n## Sources\n\n- [1] [the card: memory and licence](https://example.org/card)\n- [2] [the release notes](https://example.org/notes)\n- [3\u{2020}] [a snippet <of> the date](https://example.org/date?a=1&b=2)\n- [4] [never cited](https://example.org/never)\n";

#[test]
fn a_citation_mark_links_to_its_source_entry_which_links_back_to_the_first_mark() {
  let html = page(CITED);
  assert!(
    html.contains(
      "<a class=\"cite\" id=\"en-cite-1\" href=\"#en-source-1\" aria-describedby=\"en-source-1\" \
       data-note=\"the card: memory and licence\" data-url=\"https://example.org/card\">[1]</a>"
    ),
    "{html}"
  );
  assert!(html.contains("id=\"en-cite-2\" href=\"#en-source-2\""), "{html}");
  assert!(
    html.contains("id=\"en-cite-3-snippet\" href=\"#en-source-3-snippet\""),
    "a snippet's mark is a footnote of its own: {html}"
  );
  assert!(
    html.contains(
      "data-note=\"a snippet &lt;of&gt; the date\" data-url=\"https://example.org/date?a=1&amp;b=2\""
    ),
    "{html}"
  );
  assert_eq!(html.matches("id=\"en-cite-1\"").count(), 1, "only the first mark is a target");
  assert_eq!(html.matches("href=\"#en-source-1\"").count(), 2, "both marks in the text link: {html}");
  assert!(html.contains("June [9]"), "a mark naming no entry stays as written: {html}");
  assert!(html.contains("The [1] in code."), "a mark in code stays as written");
  assert!(html.contains(">the card [1]</a>"), "a mark inside a link stays as written: {html}");
  assert!(
    html.contains(
      "<li id=\"en-source-1\"><a href=\"#en-cite-1\" title=\"Back to where the text cites it\">[1]</a> \
       <a href=\"https://example.org/card\">the card: memory and licence</a></li>"
    ),
    "{html}"
  );
  assert!(
    html.contains("<li id=\"en-source-4\">[4] <a href=\"https://example.org/never\">"),
    "an entry never cited links back to nothing: {html}"
  );
  assert!(html.contains("<style data-archive>"), "the footnotes' style is set: {html}");
  assert!(html.contains("a.cite:hover::after"), "the box shows on hover");
  assert!(html.contains("li:target"), "the entry jumped to is highlighted");
  assert!(!html.contains("<script"), "the footnotes run no script: {html}");
}

#[test]
fn each_side_names_its_footnotes_by_its_language() {
  let sides = [
    Side {
      code: "ko",
      title: "Thing-7B (ko)",
      description: None,
      origin: None,
      body: CITED,
    },
    Side {
      code: "en",
      title: "Thing-7B",
      description: None,
      origin: None,
      body: CITED,
    },
  ];
  let html = compose(&sides, &[]);
  for id in ["ko-cite-1", "ko-source-1", "en-cite-1", "en-source-1"] {
    assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1, "{id}: {html}");
  }
  assert_eq!(
    html.matches("<style data-archive>").count(),
    1,
    "one style holds the switch and the footnotes"
  );
}

#[test]
fn a_body_citing_no_entry_has_no_footnotes() {
  let html = page("## The answer\n\nIt runs [1].\n\n## Sources\n\n- the card\n");
  assert!(html.contains("It runs [1]."), "{html}");
  assert!(!html.contains("class=\"cite\""));
  assert!(!html.contains("<style"), "{html}");
}

#[test]
fn a_picture_belongs_to_the_source_entry_closing_its_block_and_one_without_a_source_is_left_out() {
  use research_server::document::draw;
  use research_server::words;

  let words = words::search_document("en");
  let sourced = "ANSWERED: yes :: the thing\nTITLE: Thing-7B\nVERDICT:\nIt runs.\n\nSECTION: The screen\n\n\
                 IMAGE: https://example.org/screen.png :: the settings screen\n\n\
                 SOURCE [2]: https://example.org/page :: the maker's page\n";
  let drawn = draw(sourced, words);
  assert_eq!(drawn.pictures.len(), 1);
  assert_eq!(
    drawn.pictures[0]
      .source
      .as_ref()
      .map(|source| (source.mark.as_str(), source.url.as_str())),
    Some(("2", "https://example.org/page"))
  );
  assert!(
    drawn.body.contains("![the settings screen — Source: the maker's page](picture-01)"),
    "{}",
    drawn.body
  );

  let unsourced = "ANSWERED: yes :: the thing\nTITLE: Thing-7B\nVERDICT:\nIt runs.\n\nSECTION: The screen\n\n\
                   IMAGE: https://example.org/screen.png :: the settings screen\n\n\
                   UNCONFIRMED:\n1. Nothing.\n";
  let drawn = draw(unsourced, words);
  assert!(drawn.pictures.is_empty(), "a picture with no source entry is left out");
  assert!(!drawn.body.contains("picture-01"), "{}", drawn.body);

  let another_block = "ANSWERED: yes :: the thing\nTITLE: Thing-7B\nVERDICT:\nIt runs.\n\nSECTION: The screen\n\n\
                       IMAGE: https://example.org/screen.png :: the settings screen\n\n\
                       SECTION: The maker\n\nThe page. [1]\n\n\
                       SOURCE [1]: https://example.org/page :: the maker's page\n";
  let drawn = draw(another_block, words);
  assert!(drawn.pictures.is_empty(), "a source in a later block names nothing here");
  assert!(!drawn.body.contains("picture-01"), "{}", drawn.body);
}

#[test]
fn an_entry_whose_link_the_translation_broke_is_still_a_target() {
  let html = page("It runs [13].\n\n- [13] the card's words](https://example.org/card)\n");
  assert!(html.contains("<li id=\"en-source-13\">"), "{html}");
  assert!(
    html.contains("data-note=\"the card&#39;s words](https://example.org/card)\" data-url=\"\""),
    "{html}"
  );
}

#[test]
fn a_section_s_reason_for_showing_no_picture_reaches_the_reader_as_words_and_never_as_its_line() {
  use research_server::document::draw;
  use research_server::words;

  let result = "ANSWERED: yes :: the thing\nTITLE: Thing-7B\nVERDICT:\nIt runs.\n\nSECTION: The licence\nIt is \
                free [1].\nPICTURES: none :: the licence page and the maker's page carry text alone\n\nSOURCE [1]: \
                https://example.org/licence :: the licence\n";
  let drawn = draw(result, words::search_document("en"));

  assert!(
    drawn
      .body
      .contains("- Pictures: None · the licence page and the maker's page carry text alone"),
    "{}",
    drawn.body
  );
  assert!(!drawn.body.contains("PICTURES:"), "{}", drawn.body);
}

#[test]
fn a_picture_with_marked_places_is_a_figure_block_and_a_mark_it_cannot_place_is_left_off() {
  use research_server::document::{Annotated, draw, picture_lines};
  use research_server::words;

  let result = "ANSWERED: yes :: the thing\nTITLE: Thing-7B\nVERDICT:\nIt runs.\n\nSECTION: The armour\n\n\
                IMAGE: https://example.org/tank.jpg :: the tank from the front\n\
                MARK: 0.42 0.31 :: upper front [1] 120 mm\nMARK: 1.4 0.2 :: off the picture\n\
                MARK: left top :: no shares\nMARK: 0.5 0.5 ::\nMARK: 1 0 :: the corner :: 30 mm\n\
                SOURCE [1]: https://example.org/page :: the maker's page\n\nSECTION: Plain\n\n\
                IMAGE: https://example.org/side.jpg :: the side\nMARK: 2 2 :: nowhere\n\
                SOURCE [1]: https://example.org/page :: the maker's page\n\nMARK: 0.1 0.1 :: under no picture\n";
  assert_eq!(picture_lines(result)[0].marks.len(), 2);

  let drawn = draw(result, words::search_document("en"));

  assert!(!drawn.body.contains("MARK:"), "no mark line reaches the reader: {}", drawn.body);
  let block = drawn
    .body
    .split_once("```figure\n")
    .and_then(|(_, after)| after.split_once("\n```"))
    .map(|(block, _)| block)
    .expect("a figure block");
  let figure = Annotated::read(block).expect("the block reads");
  assert_eq!(figure.image, "picture-01");
  assert_eq!(figure.caption, "the tank from the front — Source: the maker's page");
  assert_eq!(
    figure
      .marks
      .iter()
      .map(|mark| (mark.x, mark.y, mark.label.as_str()))
      .collect::<Vec<_>>(),
    [(0.42, 0.31, "upper front [1] 120 mm"), (1.0, 0.0, "the corner :: 30 mm")]
  );
  assert!(!drawn.body.contains("](picture-01)"), "the picture stands once: {}", drawn.body);
  assert!(
    drawn.body.contains("![the side — Source: the maker's page](picture-02)"),
    "a picture left with no mark is a picture: {}",
    drawn.body
  );
}

const SPEC: &str = r#"{"title": "Range", "mark": "bar", "data": {"values": [{"url": "a", "km": 5}]}}"#;

#[test]
fn a_chart_block_is_a_place_the_page_draws_with_vega_loaded_once() {
  let html = page(&format!("```chart\n{SPEC}\n```\n\nThen.\n\n```Chart\n{SPEC}\n```\n"));

  assert_eq!(html.matches("<div class=\"chart\"><pre><code>{&quot;title&quot;").count(), 2, "{html}");
  for script in [
    "vega@6.4.2/build/vega.min.js",
    "vega-lite@6.5.0/build/vega-lite.min.js",
    "vega-embed@7.5.0/build/vega-embed.min.js",
    "vega-interpreter@2.3.2/+esm",
  ] {
    assert_eq!(html.matches(&format!("https://cdn.jsdelivr.net/npm/{script}")).count(), 1, "{script}");
  }
  for said in ["ast: true", "expr: expressionInterpreter", "load: refuse"] {
    assert!(html.contains(said), "{said}");
  }
  assert!(html.contains("<style data-archive>.chart{"), "{html}");
}

#[test]
fn a_chart_that_reaches_outside_itself_or_is_no_spec_stays_code_and_loads_nothing() {
  for source in [
    "not json",
    "[1, 2]",
    r#"{"mark": "bar", "data": {"url": "https://example.org/rows.json"}}"#,
    r#"{"layer": [{"mark": "image", "encoding": {"url": {"value": "https://example.org/a.png"}}}]}"#,
  ] {
    let html = page(&format!("```chart\n{source}\n```\n"));
    assert!(html.contains("<pre><code class=\"language-chart\">"), "{html}");
    assert!(!html.contains("<script") && !html.contains("class=\"chart\""), "{html}");
  }
}

#[test]
fn a_figure_block_is_its_kept_picture_with_a_point_and_a_label_at_each_mark() {
  let sides = [Side {
    code: "en",
    title: "Thing-7B",
    description: None,
    origin: None,
    body: "```figure\n{\"image\":\"picture-01\",\"caption\":\"the <tank>\",\"marks\":[{\"x\":0.25,\"y\":0.315,\
           \"label\":\"front <120 mm>\"},{\"x\":0.8,\"y\":1,\"label\":\"rear\"}]}\n```\n",
  }];
  let figures = [Figure {
    target: "picture-01".into(),
    address: "data:image/png;base64,iVBORw0KGgo=".into(),
    name: "picture-01.png".into(),
  }];
  let html = compose_with(&sides, &[], &figures);

  assert!(
    html.contains(
      "<div class=\"figure\"><span class=\"stage\"><img src=\"data:image/png;base64,iVBORw0KGgo=\" alt=\"the \
       &lt;tank&gt;\" data-attachment=\"picture-01.png\"><span class=\"mark mark-right\" \
       style=\"left:25%;right:0;top:31.5%\"><span class=\"mark-label\">front &lt;120 mm&gt;</span></span><span \
       class=\"mark mark-left\" style=\"left:0;right:20%;top:100%\"><span class=\"mark-label\">rear</span></span>\
       </span><span class=\"caption\">the &lt;tank&gt;</span></div>"
    ),
    "{html}"
  );
  assert!(html.contains("<style data-archive>.figure{"), "{html}");
  assert!(!html.contains("<script"), "a marked picture runs no script: {html}");
}

#[test]
fn a_figure_block_with_a_mark_off_its_picture_or_no_picture_to_draw_stays_code() {
  for source in [
    r#"{"image": "https://example.org/a.png", "marks": [{"x": 1.2, "y": 0.5, "label": "off"}]}"#,
    r#"{"image": "picture-09", "marks": []}"#,
    "not json",
  ] {
    let html = page(&format!("```figure\n{source}\n```\n"));
    assert!(html.contains("<pre><code class=\"language-figure\">"), "{html}");
    assert!(!html.contains("class=\"figure\""), "{html}");
  }
  let web = page("```figure\n{\"image\": \"https://example.org/a.png\", \"marks\": []}\n```\n");
  assert!(web.contains("<img src=\"https://example.org/a.png\" alt=\"\">"), "{web}");
}

#[test]
fn a_translated_side_s_map_is_labelled_with_the_headings_standing_where_the_english_ones_do() {
  let node = |name: &str| Node {
    key: name.to_owned(),
    name: name.to_owned(),
    parent: None,
    marked: true,
  };
  let map = MindMap {
    nodes: vec![node("Claims"), node("Purpose"), node("Gone")],
    links: Vec::new(),
  };
  let diagram = mindmap::mermaid(&map, "Thing-7B");
  let english =
    format!("## Purpose\n\nIt serves.\n\n## Mind map\n\n```mermaid\n{diagram}\n```\n\n## Claims\n\nFast.");
  let korean = format!(
    "## Purpose (ko)\n\nIt serves.\n\n## Map\n\n```mermaid\n{diagram}\n```\n\n## Claims (ko)\n\nFast."
  );

  let drawn = mindmap::redrawn(&map, (&english, "Thing-7B"), (&korean, "Thing-7B (ko)"));
  let renamed = MindMap {
    nodes: vec![node("Claims (ko)"), node("Purpose (ko)"), node("Gone")],
    links: Vec::new(),
  };
  assert_eq!(drawn, korean.replace(&diagram, &mindmap::mermaid(&renamed, "Thing-7B (ko)")));
}
