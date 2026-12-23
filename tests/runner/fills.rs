//! The fill of a product result left unfilled or without its pictures, and the mark an unfound node is asked
//! with.

use super::*;

/// A picture a comparison's section shows, so a test of the products in it is not asked about the section.
const TABLE_PICTURE: &str = "IMAGE: https://shop.example/compared.jpg :: the speakers side by side\nSOURCE [2]: \
                             https://shop.example/compared :: the comparison";

#[tokio::test]
async fn a_product_result_left_unfilled_is_asked_to_fill_it_and_a_fill_no_better_stands_down() {
  let (ground, _base, client) = served().await;
  let result = format!(
    "{}\nSECTION: Compared\n| Product | Price |\n|---|---|\n| Speaker A | unchecked |\n\n{TABLE_PICTURE}\n===ITEM===\nNAME: Speaker A\n",
    mapped_result(&USUAL, &[])
  );
  ground.world.lock().unwrap().raw.insert(1, result);
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which speaker answers fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed_saying(&ground, 1, "fill", "filled nothing").await;
  assert!(run.turns.iter().any(|turn| turn == "research-1-fill-1"), "{:?}", run.turns);
  assert!(
    !run.turns.iter().any(|turn| turn == "research-1-fill-2"),
    "a fill that fills nothing of what it was asked is not asked again"
  );
  let log = ground.app.store.research_log(1).unwrap();
  let asked = log.iter().find(|line| line.kind == "fill").unwrap();
  assert!(asked.text.contains("Price of \"Speaker A\" is unchecked"), "{}", asked.text);
  assert!(
    asked.text.contains("names no page") && asked.text.contains("\"Speaker A\" has no picture"),
    "{}",
    asked.text
  );
  assert_eq!(run.outcome.as_deref(), Some("answered"), "the result before the fill is filed");
  let fill = log.iter().rev().find(|line| line.text.starts_with("What stays unfilled")).unwrap();
  assert_eq!(
    fill.text,
    "What stays unfilled: the row \"Speaker A\" names no page it is sold on; Price of \"Speaker A\" is \
     unchecked; \"Speaker A\" has no picture.",
    "the stand-down names what the result that was filed itself leaves"
  );
  let seen = log
    .iter()
    .rev()
    .find(|line| line.text.starts_with("The result gives a picture"))
    .unwrap();
  assert_eq!(
    seen.text,
    "The result gives a picture to 0 of its 1 product, leaving 1 without one. 1 carries neither a picture \
     nor a reason: \"Speaker A\".",
    "the fill's last word counts the products the filed result leaves without one"
  );
}

#[tokio::test]
async fn a_fill_that_fills_something_of_what_it_was_asked_becomes_the_result_and_is_asked_again() {
  let (ground, _base, client) = served().await;
  let result = format!(
    "{}\nSECTION: Compared\n| Product | Price |\n|---|---|\n| Speaker A | unchecked |\n\n{TABLE_PICTURE}\n===ITEM===\nNAME: Speaker A\n",
    mapped_result(&USUAL, &[])
  );
  ground.world.lock().unwrap().raw.insert(1, result);
  // The fill links the row it was asked about but settles no price, and brings in a second candidate whose
  // own price it marks unchecked: as many gaps in all, and a better result.
  ground.world.lock().unwrap().fill.push_back(format!(
    "{}\nSECTION: Compared\n| Product | Price |\n|---|---|\n| [Speaker \
     A](https://shop.example/filled) | unchecked |\n| [Amp \
     B](https://shop.example/b) | unchecked |\n\n{TABLE_PICTURE}\n===ITEM===\nNAME: Speaker A\n",
    mapped_result(&USUAL, &[])
  ));
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which speaker answers fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed_saying(&ground, 1, "fill", "filled 1 of the 3").await;
  assert!(
    run.turns.iter().any(|turn| turn == "research-1-fill-2"),
    "asked again of what its own answer leaves: {:?}",
    run.turns
  );
  let said = ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .iter()
    .filter(|line| line.kind == "fill")
    .map(|line| line.text.as_str())
    .collect::<Vec<_>>()
    .join("\n");
  assert!(
    said.contains("Its answer carries none of the"),
    "the second round's answer left out the product it was asked about: {said}"
  );
  let filed = ground.run_documents();
  let body = filed[0]["body"].as_str().unwrap();
  assert!(
    body.contains("shop.example/filled"),
    "the fill's answer is the result that was filed: {body}"
  );
  assert!(
    said.contains("\"Speaker A\" has no picture"),
    "what the fill could not settle is still named: {said}"
  );
  assert!(
    said.contains("Its answer filled 0 of the 1 product picture it was asked for, leaving 1 without one"),
    "the round says what it came to for the pictures it was asked for: {said}"
  );
  let pages = research_server::words::runner().fill.pages;
  let fill = sessions(&ground)
    .into_iter()
    .find(|session| session["labels"]["research"]["pages"] == serde_json::json!(pages))
    .expect("the fill goes out in a session with the fill's page budget");
  assert!(
    fill["toolsAllowed"]
      .as_array()
      .is_some_and(|tools| tools.iter().any(|tool| tool == "web.rulebooks")),
    "the fill reads the rulebooks it is held to: {fill}"
  );
}

#[tokio::test]
async fn a_product_that_only_says_why_it_has_no_picture_is_asked_for_it_and_the_log_counts_the_pictures() {
  let (ground, _base, client) = served().await;
  let table = "SECTION: Compared\n| Product | Price |\n|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD \
               |\n\n===ITEM===\nNAME: Speaker A\n";
  let result = format!(
    "{}\n{table}PICTURES: none :: one review was opened and shows only the box\n",
    mapped_result(&USUAL, &[])
  );
  ground.world.lock().unwrap().raw.insert(1, result);
  ground.world.lock().unwrap().fill.push_back(format!(
    "{}\n{table}IMAGE: https://shop.example/a.jpg :: the front :: Speaker A :: front :: shop\nSOURCE [9]: \
     https://shop.example/a :: the listing\n",
    mapped_result(&USUAL, &[])
  ));
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which speaker answers fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  closed_saying(&ground, 1, "fill", "The result gives a picture").await;
  let said = ground
    .app
    .store
    .research_log(1)
    .unwrap()
    .iter()
    .filter(|line| line.kind == "fill")
    .map(|line| line.text.clone())
    .collect::<Vec<_>>();
  assert!(
    said[0].contains("\"Speaker A\" has no picture, only a reason it has none"),
    "a reason alone is asked to be filled: {said:?}"
  );
  assert!(
    said.iter().any(|line| line
      .contains("Its answer filled 1 of the 1 product picture it was asked for, leaving 0 without one.")),
    "the round counts the pictures filled and left: {said:?}"
  );
  assert_eq!(
    said.last().map(String::as_str),
    Some("The result gives a picture to 1 of its 1 product, leaving 0 without one."),
    "{said:?}"
  );
  let fill = &ground.turns_named("research-1-fill-1")[0];
  assert!(
    fill["prompt"].as_str().unwrap().contains("a reason alone fills nothing"),
    "the fill is told a reason does not stand for a picture"
  );
}

#[tokio::test]
async fn a_fill_asked_only_to_show_sections_is_given_no_product_orders() {
  let (ground, _base, client) = served().await;
  ground.world.lock().unwrap().raw.insert(1, unshown_result(1));
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "When did it begin?".into(),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;

  let fill = &ground.turns_named("research-1-fill-1")[0];
  let prompt = fill["prompt"].as_str().unwrap();
  assert!(prompt.contains("Give every section it names one to three pictures"), "{prompt}");
  assert!(!prompt.contains("For a product, open the product's own listing"), "{prompt}");
}

#[test]
fn the_task_and_the_fill_mark_an_unfound_node_as_the_document_reads_it() {
  let task = std::fs::read_to_string(
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("prompts/search/task.md"),
  )
  .unwrap();
  let en = words::search_document("en").not_established.clone();
  let ko = words::search_document("ko").not_established.clone();
  assert!(task.contains(&format!("\"({en})\"")), "task.md names the English mark");
  assert!(task.contains(&format!("\"({ko})\"")), "task.md names the Korean mark");
  let fill = words::runner().fill.node.clone();
  assert!(fill.contains(&format!("`({en})`")) && fill.contains(&format!("`({ko})`")), "{fill}");
  let why = words::runner().review.node_missing_why.clone();
  assert!(why.contains(&format!("`({en})`")), "{why}");
}
