//! What a search's result left unfilled, and what a fill's answer changed on it (docs/runner.md, 「The fill」):
//! the cells read `unchecked`, the product rows naming no page and a product result with no picture, read off
//! product results alone, and the answer read against the list it was asked.

use research_server::fill::{Gap, Reading, Short};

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
    product: product.to_owned(),
    short: Short::Unchecked {
      head: head.to_owned(),
      at,
    },
  }
}

fn no_page(product: &str) -> Gap {
  Gap {
    product: product.to_owned(),
    short: Short::NoPage,
  }
}

#[test]
fn a_product_result_names_each_unchecked_cell_each_row_without_its_page_and_no_picture() {
  let result = format!("TITLE: Speakers\n\nSECTION: Compared\n{TABLE}\n===ITEM===\nNAME: Speaker A\n");

  assert_eq!(
    said(&result),
    [
      "Latency of \"Speaker A\" is unchecked".to_owned(),
      "the row \"Receiver B\" names no page it is sold on".to_owned(),
      "Price of \"Receiver B\" is unchecked".to_owned(),
      "no product has a picture".to_owned(),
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
fn a_row_the_fill_named_more_fully_stands_where_the_row_it_asked_about_stood() {
  let asked = vec![no_page("1Mii B06Ultra (AliExpress)"), unchecked("Price", "1Mii B06Ultra (AliExpress)")];
  // The same row, named by its item number as well, its page now linked and its price still not settled.
  let answer = "| Product | Price |\n|---|---|\n| [1Mii B06Ultra (AliExpress 100500648)](https://aliexpress.example/100500648) | unchecked |\n\n===ITEM===\nNAME: 1Mii B06Ultra\nIMAGE: https://aliexpress.example/100500648.jpg :: front :: it :: front :: aliexpress\n";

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
  // candidate whose own cells it marks unchecked: more gaps in all, and a better result.
  let answer = "| Product | Price | Latency |\n|---|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD | unchecked (the listing says none) |\n| [Receiver B](https://shop.example/b) | 20 USD | 40 ms |\n| [Amp C](https://shop.example/c) | unchecked | unchecked |\n\n===ITEM===\nNAME: Speaker A\nIMAGE: https://shop.example/a.jpg :: front :: it :: front :: shop\n";

  let judged = Reading::read(answer).judged(&asked);

  assert_eq!(judged.filled, [no_page("Receiver B")]);
  assert_eq!(judged.unfilled, [unchecked("Latency", "Speaker A")]);
  assert!(judged.left_out.is_empty());
  assert!(
    judged.added.contains(&unchecked("Price", "Amp C")),
    "the product it brought in is said, not held against it: {:?}",
    judged.added
  );
  assert!(judged.improved());
}

#[test]
fn an_answer_that_only_leaves_out_the_products_it_was_asked_about_has_filled_nothing() {
  let asked = Reading::read(&format!("{TABLE}\n===ITEM===\nNAME: Speaker A\n")).gaps().to_vec();
  assert_eq!(asked.len(), 4, "both products' cells, the row without a page and no picture");

  // Every row of the first table is gone: what was asked of it is neither filled nor left standing.
  let answer = "| Product | Price | Latency |\n|---|---|---|\n| [Speaker A](https://shop.example/a) | 9 USD | unchecked |\n\n===ITEM===\nNAME: Speaker A\n";
  let judged = Reading::read(answer).judged(&asked);

  assert!(judged.filled.is_empty());
  assert_eq!(judged.left_out, [no_page("Receiver B"), unchecked("Price", "Receiver B")]);
  assert!(!judged.improved(), "leaving a product out is not filling what was asked of it");
}

#[test]
fn an_answer_that_lost_every_product_entry_is_no_result() {
  let reading = Reading::read("TITLE: Speakers\n\nVERDICT:\nTwo speakers, both cheap.\n");

  assert!(!reading.holds_entries());
  assert!(reading.gaps().is_empty());
}
