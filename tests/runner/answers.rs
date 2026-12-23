//! How a turn's text is read into an answer: its blocks, its summary, its unestablished entries and its scope
//! marker.

use super::*;

#[test]
fn a_summary_a_result_still_writes_is_folded_into_the_answer() {
  let words = words::search_document("en");
  let answer = format!("## {}", words.answer);

  let drawn = draw(
    "TITLE: Pick\nTOPIC: What to buy\n\nVERDICT:\nBuy the B.\n\nSUMMARY:\n1. It is the cheapest.\n2. It ships \
     today.\n\nSECTION: Prices\nThe B costs less.\n\nUNCONFIRMED:\n1. Nothing.\n",
    words,
  );
  let body = &drawn.body;
  let (opened, prices) = (body.find(&answer).unwrap(), body.find("## Prices").unwrap());
  let held = &body[opened..prices];
  assert!(
    held.contains("Buy the B.")
      && held.contains("1. It is the cheapest.")
      && held.contains("2. It ships today."),
    "the summary stands in the answer's text: {body}"
  );
  assert_eq!(body.matches("## ").count(), 3, "no heading of its own: {body}");
  assert!(!body.contains("SUMMARY"), "{body}");

  let drawn = draw(
    "TITLE: Rate\nTOPIC: The rate\n\nSUMMARY:\n1. 1.25 as of today.\n\nSECTION: Grounds\nRead twice.\n",
    words,
  );
  assert!(
    drawn.body.starts_with(&format!("{answer}\n\n1. 1.25 as of today.")),
    "with no verdict the summary is the answer: {}",
    drawn.body
  );
}

#[test]
fn an_entry_that_states_why_it_carries_no_picture_draws_no_line_for_it() {
  let result = "TITLE: A cheap speaker\nTOPIC: Whether to buy it\n\nVERDICT:\nBuy the A.\n\n===ITEM===\n\
                NAME: Speaker A\nA cheap speaker.\nPICTURES: none :: the listing and two reviews were \
                opened, and neither shows the speaker itself\n";

  for language in ["en", "ko"] {
    let drawn = draw(result, words::search_document(language));
    assert!(!drawn.body.contains("PICTURES"), "the line itself stands nowhere: {}", drawn.body);
    assert!(!drawn.body.contains("neither shows"), "{}", drawn.body);
    assert!(drawn.body.contains("A cheap speaker."), "{}", drawn.body);
    assert!(drawn.pictures.is_empty(), "a reason fetches nothing: {:?}", drawn.pictures);
  }
}

#[test]
fn a_structure_line_that_says_only_that_nothing_is_there_is_not_drawn() {
  for language in ["en", "ko"] {
    let words = words::search_document(language);
    let none = &words.absent;
    let result = format!(
      "TITLE: Speakers\n\nVERDICT:\nBuy the A.\n\n===ITEM===\nNAME: Speaker A\nADDRESS: none\nMAP:\n\
       ROADVIEW: {none}\nRELEASED: none\nNEWER: {none}\nSTOCK: none :: x\nDEAL:\n\
       REVIEW: none :: Loud and clear. :: https://example.org/r\nSTOCK: in stock :: 12\nUNCONFIRMED:\n"
    );
    let drawn = draw(&result, words);
    for label in [&words.address, &words.map, &words.roadview, &words.released, &words.newer, &words.deal] {
      assert!(!drawn.body.contains(label.as_str()), "{label}: {}", drawn.body);
    }
    assert!(!drawn.body.contains(none.as_str()), "{}", drawn.body);
    assert!(
      drawn
        .body
        .contains(&format!("> Loud and clear.\n> — {}, [↗](https://example.org/r)", words.review)),
      "{}",
      drawn.body
    );
    assert!(drawn.body.contains(&format!("- {}: in stock · 12", words.stock)), "{}", drawn.body);
    assert_eq!(
      drawn.body.matches(&format!("- {}: ", words.stock)).count(),
      1,
      "the stock line is drawn once, for the value that has one: {}",
      drawn.body
    );
    assert!(
      !drawn.body.contains("none · x"),
      "the stock line that says only none is not drawn: {}",
      drawn.body
    );
    assert!(!drawn.body.contains(&words.unconfirmed), "{}", drawn.body);
  }
}

#[test]
fn a_node_marked_not_established_is_an_item_of_the_unconfirmed_list_and_no_section() {
  let en = words::search_document("en");
  let result = format!(
    "TITLE: Thing\n\nVERDICT:\nIt runs.\n\nSECTION: Claims\nFast.\n\nSECTION: Purpose ({})\nNODE: purpose\n\
     - What it is for\n\nSOURCE [1]: https://example.org/a :: the page\n",
    en.not_established
  );
  let drawn = draw(&result, en);
  assert!(!drawn.body.contains("## Purpose"), "{}", drawn.body);
  let unconfirmed = format!("## {}\n\n- Purpose: What it is for", en.unconfirmed);
  assert!(drawn.body.contains(&unconfirmed), "{}", drawn.body);
  assert!(
    drawn.body.find(&unconfirmed) < drawn.body.find(&format!("## {}", en.sources)),
    "{}",
    drawn.body
  );
  // A `PICTURES:` line standing before the section's content is dropped with the section: the content
  // stays its held line, and nothing of the section is drawn under the one before it.
  let pictured = format!(
    "TITLE: Thing\n\nVERDICT:\nIt runs.\n\nSECTION: Claims\nFast.\n\nSECTION: Purpose ({})\nPICTURES: none \
     :: nothing worth naming\n- What it is for\n\nSOURCE [1]: https://example.org/a :: the page\n",
    en.not_established
  );
  let drawn = draw(&pictured, en);
  assert!(!drawn.body.contains("## Purpose"), "{}", drawn.body);
  assert!(
    drawn.body.contains(&unconfirmed),
    "the content line is held, not the picture line: {}",
    drawn.body
  );
  assert!(!drawn.body.contains("nothing worth naming"), "{}", drawn.body);
  assert_eq!(
    drawn.body.matches("What it is for").count(),
    1,
    "the content stands once, in the unconfirmed list: {}",
    drawn.body
  );
  // An `IMAGE:` line inside the section is dropped with it too: no picture is drawn under the section
  // before it, while its `SOURCE` line still closes the sources.
  let imaged = format!(
    "TITLE: Thing\n\nVERDICT:\nIt runs.\n\nSECTION: Claims\nFast.\n\nSECTION: Purpose ({})\nIMAGE: \
     https://example.org/p.jpg :: its shape\nSOURCE [1]: https://example.org/a :: the page\n",
    en.not_established
  );
  let drawn = draw(&imaged, en);
  assert!(
    drawn.pictures.is_empty(),
    "the section's picture is dropped with it: {:?}",
    drawn.pictures
  );
  assert!(!drawn.body.contains("its shape"), "{}", drawn.body);
  assert!(drawn.body.contains("[the page](https://example.org/a)"), "{}", drawn.body);
}

#[test]
fn a_turn_s_text_is_read_from_its_last_head_its_answer_where_the_text_holds_no_more() {
  let head = "ANSWERED: yes :: it\nTITLE: A thing\n\nVERDICT:\nIt works.\n\nSECTION: Plan\nStage 1.";
  let tail = "SECTION: Plan (continued)\nStage 2.";
  let turn = json!({"answer": tail, "text": format!("I will read the card first.\n\n{head}\n\n{tail}")});
  assert_eq!(
    written(&turn),
    format!("{head}\n\n{tail}"),
    "the head on, the chatter before it left out"
  );
  let drafted = format!("TITLE: A draft\n\nIt reads.\n\n{head}\n\n{tail}");
  let turn = json!({"answer": tail, "text": drafted});
  assert_eq!(written(&turn), format!("{head}\n\n{tail}"), "the last head, whole");
  let parted = "ANSWERED: yes :: it\n\nTITLE: A thing\nVERDICT:\nIt works.";
  let turn = json!({"answer": "It works.", "text": format!("Now the result.\n\n{parted}")});
  assert_eq!(written(&turn), parted);
  let turn = json!({"answer": tail, "text": format!("The notes so far.\n\n{tail}")});
  assert_eq!(written(&turn), format!("The notes so far.\n\n{tail}"), "the whole where no head opens");
  let turn = json!({"answer": head, "text": head});
  assert_eq!(written(&turn), head);
  let turn = json!({"answer": "", "text": format!("{head}\n\n{tail}")});
  assert_eq!(written(&turn), format!("{head}\n\n{tail}"));
  let turn = json!({"answer": "The answer."});
  assert_eq!(written(&turn), "The answer.");
}

const CHATTER: &str = "I will read the card first.";

const HEAD_BLOCK: &str = "ANSWERED: yes :: the run\nTITLE: Research 1\nTOPIC: What run 1 found\n\nVERDICT:\nThe starter \
                          is worn.\n\nSECTION: Answer\nNODE: answer\nWorn.\nPICTURES: none :: nothing to \
                          show\n\nSECTION: Basis\nNODE: basis\nThe maker says so.\nPICTURES: none :: nothing \
                          to show";

const LAST_BLOCK: &str = "UNCONFIRMED:\n1. The bulb.\nSOURCE [1]: https://example.org/starter :: the cause";

#[tokio::test]
async fn a_room_s_first_answer_in_several_blocks_is_kept_from_its_head_to_its_end() {
  let (ground, _base, client) = served().await;
  {
    let mut world = ground.world.lock().unwrap();
    world.preset = Some("simple".into());
    world
      .blocks
      .insert("research-1".into(), [CHATTER, HEAD_BLOCK, LAST_BLOCK].map(str::to_owned).to_vec());
    // The turns after the first answer write nothing, so what the run keeps is that answer's.
    world.failing.insert(1);
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Why does the lamp flicker?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  for name in ["research-1-preset", "research-1"] {
    let sent = ground.turns_named(name);
    assert_eq!(sent.len(), 1, "{name} goes to the session's messages");
  }
  let written = ground.app.store.research_run(asked.run_id).unwrap().written.unwrap();
  assert!(written.starts_with(HEAD_BLOCK), "from the head, the chatter left out: {written}");
  assert!(written.contains(LAST_BLOCK), "to the last block: {written}");
}

#[tokio::test]
async fn a_turn_whose_output_names_another_run_is_read_from_its_answer_alone() {
  let ground = support::ground(|_| {}).await;
  ground
    .world
    .lock()
    .unwrap()
    .blocks
    .insert("research-1".into(), [HEAD_BLOCK, LAST_BLOCK].map(str::to_owned).to_vec());
  let body = json!({"prompt": "Look.", "name": "research-1"});
  let end = ground.app.peers.send_turn("voyager@run:1", &body).await.unwrap();
  assert_eq!(written(&end), format!("{HEAD_BLOCK}\n\n{LAST_BLOCK}"));
  ground.world.lock().unwrap().output_of_another_run = true;
  let end = ground.app.peers.send_turn("voyager@run:1", &body).await.unwrap();
  assert_eq!(written(&end), LAST_BLOCK);
}

#[test]
fn a_scope_marker_is_read_from_the_first_line_alone() {
  use research_server::runner::scope_marker;
  assert!(scope_marker("OUT OF SCOPE\n", "OUT OF SCOPE"));
  assert!(scope_marker("\n  OUT OF SCOPE: libexample 1.4.1\n", "OUT OF SCOPE"));
  assert!(!scope_marker("IN SCOPE\n", "OUT OF SCOPE"));
  assert!(!scope_marker("", "OUT OF SCOPE"));
  assert!(
    !scope_marker("A document says the advisory is OUT OF SCOPE.\n", "OUT OF SCOPE"),
    "a document that merely mentions the words is never read as a skip"
  );
}
