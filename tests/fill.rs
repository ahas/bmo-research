//! What a search's result left unfilled, and what a fill's answer changed on it (docs/runner.md, 「The fill」):
//! the sections showing no picture, whatever reason they state, and in a product result the
//! cells read `unchecked`, the product rows naming no page and the products with no picture of their own; and
//! the answer read against the list it was asked.

use bmo_research_client::PresetNode;
use research_server::fill::{Gap, Pictures, Reading, Short};
use research_server::mindmap;
use research_server::words;

const TABLE: &str = "| Product | Price | Latency |\n|---|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD | unchecked |\n| Receiver B | unchecked | 40 ms |\n";

fn said(result: &str) -> Vec<String> {
  Reading::read(result).gaps().iter().map(Gap::says).collect()
}

fn unchecked(head: &str, product: &str) -> Gap {
  let at = match head {
    "Price" => 1,
    "Latency" => 2,
    _ => panic!("{} is no column of the table under test", head),
  };
  Gap {
    subject: product.to_owned(),
    short: Short::Unchecked {
      head: head.to_owned(),
      at,
    },
  }
}

fn no_page(product: &str) -> Gap {
  Gap {
    subject: product.to_owned(),
    short: Short::NoPage,
  }
}

fn no_picture(product: &str) -> Gap {
  Gap {
    subject: product.to_owned(),
    short: Short::NoPicture { reasoned: false },
  }
}

fn reason_only(product: &str) -> Gap {
  Gap {
    subject: product.to_owned(),
    short: Short::NoPicture { reasoned: true },
  }
}

fn unshown(section: &str) -> Gap {
  Gap {
    subject: section.to_owned(),
    short: Short::Unshown { reasoned: false },
  }
}

fn reason_only_section(section: &str) -> Gap {
  Gap {
    subject: section.to_owned(),
    short: Short::Unshown { reasoned: true },
  }
}

fn seen(result: &str) -> Pictures {
  Reading::read(result).pictures()
}

#[test]
fn a_product_result_names_each_unchecked_cell_each_row_without_its_page_and_each_product_without_a_picture()
{
  let result = format!("TITLE: Speakers\n\nSECTION: Compared\n{TABLE}\n===ITEM===\nNAME: Speaker A\n");

  assert_eq!(
    said(&result),
    [
      "the section \"Compared\" shows no picture and says nowhere where one was looked for".to_owned(),
      "Latency of \"Speaker A\" is unchecked".to_owned(),
      "the row \"Receiver B\" names no page it is sold on".to_owned(),
      "Price of \"Receiver B\" is unchecked".to_owned(),
      "\"Speaker A\" has no picture".to_owned(),
      "\"Receiver B\" has no picture".to_owned(),
    ]
  );
}

#[test]
fn a_whole_product_result_and_a_result_with_no_product_entries_leave_nothing_unfilled() {
  let whole = "| Product | Price |\n|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD |\n\n===ITEM===\nNAME: Speaker A\nIMAGE: https://shop.example/a.jpg :: front :: Speaker A :: front :: shop\nSOURCE [1]: https://shop.example/a :: listing\n";

  assert!(Reading::read(whole).gaps().is_empty(), "{:?}", said(whole));
  assert!(
    !Reading::read(&format!("TITLE: Codecs\n\n{TABLE}")).holds_entries(),
    "no product entries, no fill"
  );
  assert!(Reading::read(&format!("TITLE: Codecs\n\n{TABLE}")).gaps().is_empty());
}

#[test]
fn one_product_s_picture_stands_for_that_product_alone() {
  // Three candidates, each with its row linked and its own entry, and a picture in the first entry alone: the
  // check once cleared by any picture anywhere now names the two that have none.
  let result = "| Product | Price |\n|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD |\n| [Amp \
                B](https://shop.example/b) | 20 USD |\n| [Cable \
                C](https://shop.example/c) | 3 USD |\n\n===ITEM===\nNAME: Speaker A\nIMAGE: \
                https://shop.example/a.jpg :: the front :: Speaker A :: front :: shop\nSOURCE [1]: \
                https://shop.example/a :: the listing\n===ITEM===\nNAME: Amp B\nOne small amp.\n===ITEM===\n\
                NAME: Cable C\nA braided cable.\n";

  assert_eq!(
    Reading::read(result)
      .gaps()
      .iter()
      .filter(|gap| gap.is_picture())
      .cloned()
      .collect::<Vec<_>>(),
    [no_picture("Amp B"), no_picture("Cable C")]
  );
}

#[test]
fn a_picture_the_document_would_leave_out_is_no_product_s_picture() {
  // The line names the product and its address, but its block closes with no source entry, so the document a
  // reader is shown carries nothing of it.
  let unsourced = "===ITEM===\nNAME: Speaker A\nIMAGE: https://shop.example/a.jpg :: the front\n";
  let sourced = format!("{unsourced}SOURCE [1]: https://shop.example/a :: the listing\n");

  assert_eq!(said(unsourced), ["\"Speaker A\" has no picture".to_owned()]);
  assert_eq!(seen(unsourced).with, 0);
  assert!(Reading::read(&sourced).gaps().is_empty(), "{:?}", said(&sourced));
  assert_eq!(seen(&sourced).with, 1);
}

#[test]
fn a_product_whose_entry_only_says_why_it_has_no_picture_is_still_a_gap() {
  let result = "===ITEM===\nNAME: Speaker A\nOne cheap speaker.\nPICTURES: none :: the listing's own page and \
                two reviews were opened and each carries no image of the speaker itself\n";
  let read = Reading::read(result);

  assert_eq!(read.gaps().to_vec(), [reason_only("Speaker A")], "a reason alone fills nothing");
  assert_eq!(said(result), ["\"Speaker A\" has no picture, only a reason it has none".to_owned()]);
  let pictures = read.pictures();
  assert_eq!((pictures.products, pictures.with, pictures.left()), (1, 0, 1));
  assert_eq!(pictures.reasoned, ["Speaker A".to_owned()]);
  assert!(pictures.without.is_empty());
}

#[test]
fn a_reason_the_fill_replaced_by_a_picture_is_filled_and_a_reason_written_again_is_not() {
  let asked = vec![reason_only("Speaker A"), no_picture("Amp B")];
  // The fill finds the speaker's picture and can only say again why the amp has none.
  let answer = "===ITEM===\nNAME: Speaker A\nIMAGE: https://shop.example/a.jpg :: the front :: Speaker A :: \
                front :: shop\nSOURCE [1]: https://shop.example/a :: the listing\n===ITEM===\nNAME: Amp \
                B\nPICTURES: none :: its listing and its maker's page show only the box\n";

  let judged = Reading::read(answer).judged(&asked);

  assert_eq!(judged.filled, [reason_only("Speaker A")]);
  assert_eq!(
    judged.unfilled,
    [no_picture("Amp B")],
    "a reason in place of nothing still fills nothing"
  );
  assert!(judged.left_out.is_empty() && judged.added.is_empty(), "{judged:?}");
  assert!(judged.improved());
}

#[test]
fn a_reason_written_loose_in_the_body_or_with_no_reason_after_it_excuses_nothing() {
  let loose = "SECTION: Compared\nPICTURES: none :: no page carried one\n===ITEM===\nNAME: Speaker A\n";
  let bare = "===ITEM===\nNAME: Speaker A\nPICTURES: none\n";

  assert_eq!(
    said(loose),
    [
      "the section \"Compared\" has no picture, only a reason it has none".to_owned(),
      "\"Speaker A\" has no picture".to_owned(),
    ]
  );
  assert_eq!(said(bare), ["\"Speaker A\" has no picture".to_owned()]);
  assert_eq!(seen(bare).reasoned, Vec::<String>::new());
}

#[test]
fn a_picture_written_outside_the_entries_stands_for_the_entry_its_own_line_names() {
  // The plenty form the pictures rulebook sets carries the entry's name among its fields; a field naming no
  // product of the result stands for nothing.
  let result = "SECTION: Galleries\nIMAGE: https://shop.example/a.jpg :: the front :: Speaker A :: front :: \
                official\nIMAGE: https://shop.example/b.jpg :: the side :: it :: side :: official\nSOURCE \
                [1]: https://shop.example/a :: the listing\n\n===ITEM===\nNAME: Speaker A\nA speaker.\n\
                ===ITEM===\nNAME: Amp B\nAn amp.\n";
  let read = Reading::read(result);

  assert_eq!(read.gaps().to_vec(), [no_picture("Amp B")]);
  let pictures = read.pictures();
  assert_eq!((pictures.products, pictures.with), (2, 1));
}

#[test]
fn a_table_row_and_an_entry_naming_the_same_product_are_one_product_asked_for_once() {
  let named = "| Product | Price |\n|---|---|\n| [1Mii B06Ultra (AliExpress)](https://ali.example/100500648) \
               | 39 USD |\n\n===ITEM===\nNAME: 1Mii B06Ultra\n";
  let shown = format!(
    "{named}IMAGE: https://ali.example/100500648.jpg :: the front :: 1Mii B06Ultra :: front :: shop\nSOURCE \
     [1]: https://ali.example/100500648 :: the listing\n"
  );

  assert_eq!(Reading::read(named).gaps().to_vec(), [no_picture("1Mii B06Ultra (AliExpress)")]);
  assert!(Reading::read(&shown).gaps().is_empty(), "{:?}", said(&shown));
}

#[test]
fn the_products_of_a_result_are_counted_as_to_being_seen() {
  let result = "===ITEM===\nNAME: Speaker A\nIMAGE: https://shop.example/a.jpg :: the front\nSOURCE [1]: \
                https://shop.example/a :: the listing\n===ITEM===\nNAME: Amp B\nPICTURES: none :: its page \
                shows only boxes\n===ITEM===\nNAME: Cable C\nA cable.\n";
  let pictures = seen(result);

  assert_eq!((pictures.products, pictures.with, pictures.left()), (3, 1, 2));
  assert_eq!(pictures.reasoned, ["Amp B".to_owned()]);
  assert_eq!(pictures.without, ["Cable C".to_owned()]);
}

#[test]
fn a_row_the_fill_named_more_fully_stands_where_the_row_it_asked_about_stood() {
  let asked = vec![no_page("1Mii B06Ultra (AliExpress)"), unchecked("Price", "1Mii B06Ultra (AliExpress)")];
  // The same row, named by its item number as well, its page now linked, its picture now kept and its price
  // still not settled.
  let answer = "| Product | Price |\n|---|---|\n| [1Mii B06Ultra (AliExpress \
                100500648)](https://aliexpress.example/100500648) | unchecked |\n\n===ITEM===\nNAME: 1Mii \
                B06Ultra\nIMAGE: https://aliexpress.example/100500648.jpg :: the front :: it :: front :: \
                aliexpress\nSOURCE [1]: https://aliexpress.example/100500648 :: the listing\n";

  let judged = Reading::read(answer).judged(&asked);

  assert_eq!(judged.filled, [no_page("1Mii B06Ultra (AliExpress)")], "the link it was asked for");
  assert_eq!(
    judged.unfilled,
    [unchecked("Price", "1Mii B06Ultra (AliExpress)")],
    "a fuller name for the same product does not carry its unchecked cell past the check"
  );
  assert!(judged.left_out.is_empty() && judged.added.is_empty(), "{judged:?}");
  assert!(judged.improved());
}

#[test]
fn an_answer_that_links_the_row_it_was_asked_about_stands_though_it_bring_in_a_further_product() {
  let asked = vec![no_page("Receiver B"), unchecked("Latency", "Speaker A")];
  // The fill links the row it was asked about, cannot settle its latency figure, and brings in a third
  // candidate whose own cells it marks unchecked and whose picture it neither shows nor excuses: more gaps in
  // all, and a better result.
  let answer = "| Product | Price | Latency |\n|---|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD | \
                unchecked (the listing says none) |\n| [Receiver \
                B](https://shop.example/b) | 20 USD | 40 ms |\n| [Amp \
                C](https://shop.example/c) | unchecked | unchecked |\n\n===ITEM===\nNAME: Speaker A\nIMAGE: \
                https://shop.example/a.jpg :: the front :: Speaker A :: front :: shop\nSOURCE [1]: \
                https://shop.example/a :: the listing\n";

  let judged = Reading::read(answer).judged(&asked);

  assert_eq!(judged.filled, [no_page("Receiver B")]);
  assert_eq!(judged.unfilled, [unchecked("Latency", "Speaker A")]);
  assert!(judged.left_out.is_empty());
  assert!(
    judged.added.contains(&unchecked("Price", "Amp C")),
    "the product it brought in is said, not held against it: {:?}",
    judged.added
  );
  assert!(
    judged.added.contains(&no_picture("Amp C")),
    "and so is the picture the new product has none of: {:?}",
    judged.added
  );
  assert!(
    !judged.added.iter().any(|gap| gap.is_picture() && gap.subject == "Speaker A"),
    "the picture it wrote for Speaker A is kept, so nothing stands against it: {:?}",
    judged.added
  );
  assert!(judged.improved());
}

#[test]
fn an_answer_that_only_leaves_out_the_products_it_was_asked_about_has_filled_nothing() {
  let asked = Reading::read(&format!("{TABLE}\n===ITEM===\nNAME: Speaker A\n")).gaps().to_vec();
  assert_eq!(
    asked.len(),
    5,
    "both products' cells, the row without a page and both products' pictures"
  );

  // Every row of the second product is gone: what was asked of it is neither filled nor left standing.
  let answer = "| Product | Price | Latency |\n|---|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD | \
                unchecked |\n\n===ITEM===\nNAME: Speaker A\n";
  let judged = Reading::read(answer).judged(&asked);

  assert!(judged.filled.is_empty());
  assert_eq!(
    judged.left_out,
    [no_page("Receiver B"), unchecked("Price", "Receiver B"), no_picture("Receiver B")]
  );
  assert!(
    judged.unfilled.contains(&no_picture("Speaker A")),
    "the product it kept still has no picture: {:?}",
    judged.unfilled
  );
  assert!(!judged.improved(), "leaving a product out is not filling what was asked of it");
}

#[test]
fn an_answer_that_lost_every_product_entry_is_no_result() {
  let reading = Reading::read("TITLE: Speakers\n\nVERDICT:\nTwo speakers, both cheap.\n");

  assert!(!reading.holds_entries());
  assert!(reading.gaps().is_empty());
}

#[test]
fn a_section_is_shown_by_a_kept_picture_alone_and_its_reason_is_said_beside_the_gap() {
  let result = "TITLE: Codecs\n\nVERDICT:\nOpus wins.\n\nSECTION: Pictured\nThe encoder.\nIMAGE: \
                https://codec.example/chart.png :: the bitrate chart\nSOURCE [1]: https://codec.example/a :: the \
                chart page\n\nSECTION: Reasoned\nThe licence.\nPICTURES: none :: the licence page and the \
                maker's page carry text alone\n\nSECTION: Unsourced\nIMAGE: https://codec.example/b.png :: a \
                screen\n\nSECTION: Bare\nPICTURES: none\n\nSECTION: Plain\nThe history.\n\nUNCONFIRMED:\n1. \
                Nothing.\nIMAGE: https://codec.example/c.png :: after the sections\nSOURCE [2]: \
                https://codec.example/c :: a page\n";
  let read = Reading::read(result);

  assert!(read.holds_sections() && !read.holds_entries());
  assert_eq!(read.section_count(), 5);
  assert_eq!(
    read.gaps().to_vec(),
    [reason_only_section("Reasoned"), unshown("Unsourced"), unshown("Bare"), unshown("Plain")],
    "a reason alone, a picture the document leaves out, a PICTURES line naming no place and a picture after \
     the section's close show nothing"
  );
  assert_eq!(
    read.unshown_sections(),
    ["Unsourced", "Bare", "Plain"],
    "a section saying where it looked is asked of the fill and is no fault of its own"
  );
}

#[test]
fn a_section_closes_at_its_first_entry_so_a_product_s_picture_shows_the_product_alone() {
  let result = "SECTION: Candidates\nTwo speakers.\n===ITEM===\nNAME: Speaker A\nIMAGE: \
                https://shop.example/a.jpg :: the front\nSOURCE [1]: https://shop.example/a :: the listing\n\
                ===ITEM===\nNAME: Amp B\nAn amp.\n";

  assert_eq!(Reading::read(result).gaps().to_vec(), [unshown("Candidates"), no_picture("Amp B")]);
}

#[test]
fn a_block_the_document_draws_shows_no_section() {
  let result = "SECTION: Pipeline\nThe stages.\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\nSECTION: \
                Speed\n```chart\n{\"mark\": \"bar\", \"data\": {\"values\": []}}\n```\n";

  assert_eq!(Reading::read(result).unshown_sections(), ["Pipeline", "Speed"]);
}

#[test]
fn study_material_is_read_by_its_headings_leaving_out_a_heading_with_no_text_and_its_unconfirmed_list() {
  let result = "KIND: learning\nTITLE: Codecs\n\n# Basics\n\n## Sampling\nA wave is measured.\n\
                IMAGE: https://codec.example/wave.png :: a sampled wave\nSOURCE [1]: https://codec.example/w :: \
                the primer\n\n## Frames\nSamples are grouped.\n\n```mermaid\nflowchart LR\n  S --> F\n```\n\n\
                ## Licences\nMostly free.\nPICTURES: none :: the licence pages carry text alone\n\n# Practice\n\
                \n## Encoding\nRun the encoder.\nA line underlined\n---\nis no heading of its own.\n\n# Not confirmed\n\
                1. The patent dates.\n";
  let read = Reading::read(result);

  assert_eq!(read.section_count(), 4, "Basics and Practice only open the chapters under them");
  assert_eq!(read.unshown_sections(), ["Frames", "Encoding"]);
  assert!(read.gaps().contains(&reason_only_section("Licences")), "{:?}", read.gaps());
}

#[test]
fn a_section_the_fill_showed_is_filled_and_one_it_dropped_is_left_out() {
  let asked =
    Reading::read("SECTION: History\nOld.\n\nSECTION: Licence\nFree.\n\nSECTION: Market\nSmall.\n")
      .gaps()
      .to_vec();
  assert_eq!(asked, [unshown("History"), unshown("Licence"), unshown("Market")]);

  let answer = "SECTION: History\nOld.\nIMAGE: https://codec.example/h.jpg :: the first release\nSOURCE [1]: \
                https://codec.example/h :: the history page\n\nSECTION: Licence\nFree.\n";
  let judged = Reading::read(answer).judged(&asked);

  assert_eq!(judged.filled, [unshown("History")]);
  assert_eq!(judged.unfilled, [unshown("Licence")]);
  assert_eq!(judged.left_out, [unshown("Market")]);
  assert!(judged.improved());
  assert_eq!(
    unshown("History").says(),
    "the section \"History\" shows no picture and says nowhere where one was looked for"
  );
}

#[test]
fn a_section_s_reason_is_filled_by_a_picture_alone() {
  let asked = vec![reason_only_section("History"), unshown("Licence")];
  let answer = "SECTION: History\nOld.\nIMAGE: https://codec.example/h.jpg :: the first release\nSOURCE [1]: \
                https://codec.example/h :: the history page\n\nSECTION: Licence\nFree.\nPICTURES: none :: the \
                licence page carries text alone\n";

  let judged = Reading::read(answer).judged(&asked);

  assert_eq!(judged.filled, [reason_only_section("History")]);
  assert_eq!(judged.unfilled, [unshown("Licence")], "a reason in place of nothing fills nothing");
  assert!(judged.added.is_empty(), "{judged:?}");
  assert_eq!(
    reason_only_section("History").says(),
    "the section \"History\" has no picture, only a reason it has none"
  );
}

#[test]
fn a_node_of_the_map_no_section_is_marked_as_is_a_gap_filled_once_it_stands() {
  let map = &words::seed_preset("default").map;
  let read = |result: &str| Reading::read(result).lacking(&mindmap::lacking(result, map), "en");
  let node = |key: &str| -> &PresetNode { map.nodes.iter().find(|node| node.key == key).unwrap() };
  let held =
    "IMAGE: https://example.org/thing.jpg :: the thing\nSOURCE [1]: https://example.org/1 :: the page\n";
  let before = read(&format!("SECTION: Claims\nNODE: maker-claims\n{held}"));
  let asked = before.gaps().to_vec();
  assert_eq!(asked.len(), map.nodes.len() - 1, "{asked:?}");
  assert_eq!(
    asked[0],
    Gap {
      subject: node("maker-figures").en.clone(),
      short: Short::NoNode {
        key: "maker-figures".into()
      },
    }
  );
  assert_eq!(asked[0].says(), "no section stands for the node maker-figures (\"Maker's figures\")");

  let judged = read(&format!("SECTION: Figures\nNODE: maker-figures\n{held}")).judged(&asked);
  assert_eq!(judged.filled, [asked[0].clone()]);
  assert_eq!(judged.unfilled, asked[1..]);
  assert!(judged.left_out.is_empty());
  assert_eq!(
    judged.added.iter().map(Gap::says).collect::<Vec<_>>(),
    ["no section stands for the node maker-claims (\"Maker's claims\")"]
  );

  assert!(read("KIND: learning\n# Part\nIMAGE: x\n").gaps().iter().all(|gap| !gap.is_node()));
}
