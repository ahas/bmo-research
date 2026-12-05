//! A research document's review read (`docs/runner.md`, 「The review」): `PASS`, the findings a reviewer wrote
//! with what it said under each, an answer naming no fault, and the findings as the document's writer is
//! handed them.

use research_server::review::{Answer, Finding, any_fatal, list, read};

#[test]
fn a_pass_is_read_as_one_whatever_marks_stand_round_it() {
  assert_eq!(read("PASS"), Answer::Pass);
  assert_eq!(read("\n  **PASS**.\n"), Answer::Pass);
  assert_eq!(read("It reads well to me."), Answer::Unread);
  assert_eq!(read(""), Answer::Unread);
}

#[test]
fn each_finding_block_is_read_with_everything_written_under_its_line() {
  let answer = concat!(
    "FINDING: The verdict prices the engine with no date.\n",
    "WHY: The cited page states the price as of 2026-11-20.\n",
    "\n",
    "FINDING: A section answers nothing the question asked.\n",
    "WHY: The question's second part has no answer anywhere in the body.\n",
    "It stands after the verdict, under its own heading.\n",
  );
  assert_eq!(
    read(answer),
    Answer::Findings(vec![
      Finding {
        fault: "The verdict prices the engine with no date.".into(),
        detail: "WHY: The cited page states the price as of 2026-11-20.".into(),
        fatal: false,
      },
      Finding {
        fault: "A section answers nothing the question asked.".into(),
        detail: "WHY: The question's second part has no answer anywhere in the body.\nIt stands after the \
                 verdict, under its own heading."
          .into(),
        fatal: false,
      },
    ])
  );
}

#[test]
fn a_line_naming_no_fault_is_no_finding_and_an_answer_of_words_names_none() {
  assert_eq!(read("FINDING:\nWHY: nothing was named"), Answer::Unread);
  assert_eq!(read("PASS the document, but shorten its verdict"), Answer::Unread);
  assert_eq!(read("FINDING:   \n"), Answer::Unread);
}

#[test]
fn a_finding_may_hold_nothing_under_its_line() {
  assert_eq!(
    read("FINDING: Two."),
    Answer::Findings(vec![Finding {
      fault: "Two.".into(),
      detail: String::new(),
      fatal: false,
    }])
  );
}

#[test]
fn the_findings_are_handed_over_one_a_line_with_what_lies_under_each() {
  let Answer::Findings(found) = read(concat!(
    "FINDING: One.\nWHY: because one\n\nFINDING: Two.\nfirst line\nsecond line\n",
    "FINDING: Three.\n"
  )) else {
    panic!("the blocks are findings");
  };
  assert_eq!(
    list(&found),
    "1. One.\n   WHY: because one\n2. Two.\n   first line\n   second line\n3. Three."
  );
  assert_eq!(list(&[]), "");
}

#[test]
fn a_fatal_block_is_a_finding_marked_fatal_and_handed_over_as_one() {
  let Answer::Findings(found) = read(concat!(
    "FINDING: One statement has no source.\nWHY: none of the pages says it\n",
    "FATAL: The question is left unanswered.\nWHY: the verdict names no product\n",
  )) else {
    panic!("the blocks are findings");
  };
  assert_eq!(found.iter().map(|f| f.fatal).collect::<Vec<_>>(), [false, true]);
  assert!(any_fatal(&found));
  assert!(!any_fatal(&found[..1]), "single statements alone are not fatal");
  assert_eq!(
    list(&found),
    "1. One statement has no source.\n   WHY: none of the pages says it\n2. FATAL: The question is left \
     unanswered.\n   WHY: the verdict names no product"
  );
}
