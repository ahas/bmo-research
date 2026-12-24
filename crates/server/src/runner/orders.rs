//! A line's instructions, requests and prompts.

use super::*;

/// A rulebook whole: the skill of that name.
fn rulebook_whole(name: &str) -> Result<String, String> {
  Ok(format!("SKILL {name}:\n{}", words::rulebook(name)?))
}

/// The rule against destroying the system, which every run's instructions end with.
pub(super) fn guard() -> String {
  format!("RULEBOOK prompts/rules/self-preservation.md:\n{}", words::SELF_PRESERVATION)
}

/// The sections of a rulebook a run judges by, each from its `## ` heading to the next; a heading the
/// rulebook no longer carries is a broken prompt.
pub fn rulebook_sections(name: &str, headings: &[String]) -> Result<String, String> {
  let text = words::rulebook(name)?;
  let sections = headings
    .iter()
    .map(|heading| {
      let start = text
        .find(&format!("\n## {heading}\n"))
        .ok_or_else(|| format!("the skill {name} has no section \"{heading}\""))?;
      let end = text[start + 1..].find("\n## ").map_or(text.len(), |at| at + start + 1);
      Ok(text[start + 1..end].trim().to_owned())
    })
    .collect::<Result<Vec<_>, String>>()?;
  Ok(format!("SKILL {name} (sections: {}):\n{}", headings.join(", "), sections.join("\n\n")))
}

/// A search's instructions: the task with the web namespace's listing, the search rulebooks — the ones
/// binding only some searches by their deciding section — then plain writing and self-preservation.
pub fn search_instructions(tools: &str) -> Result<String, String> {
  let search = &words::runner().search;
  let mut parts = vec![fill(words::SEARCH_TASK, &[("tools", tools)]).trim().to_string()];
  for name in &search.rulebooks {
    parts.push(if search.on_request.contains(name) {
      rulebook_sections(name, std::slice::from_ref(&search.applies_section))?
    } else {
      rulebook_whole(name)?
    });
  }
  parts.push(rulebook_whole(&search.plain_writing)?);
  parts.push(guard());
  Ok(parts.join("\n\n"))
}

/// A branch's instructions, with the same listing the search is shown.
pub fn branch_instructions(tools: &str) -> Result<String, String> {
  Ok([fill(words::SEARCH_BRANCH, &[("tools", tools)]).trim().to_string(), guard()].join("\n\n"))
}

/// A references run's instructions: the references task with the web namespace's listing, the references
/// rulebook whole, then plain writing and self-preservation. It is handed that one rulebook, and no search
/// rulebook binds it.
pub fn references_instructions(tools: &str) -> Result<String, String> {
  Ok(
    [
      fill(words::REFERENCE_TASK, &[("tools", tools)]).trim().to_string(),
      rulebook_whole(&words::runner().search.references)?,
      rulebook_whole(&words::runner().search.plain_writing)?,
      guard(),
    ]
    .join("\n\n"),
  )
}

/// The budget a run is told as its ceiling: the pages its first answer may fetch and each branch's, or
/// nothing where the key names none.
pub fn budget_line(kept: KeyDefaults) -> String {
  let Some(pages) = kept.pages else { return String::new() };
  let branches = match (kept.branches, kept.branch_pages) {
    (0, _) => String::new(),
    (count, Some(each)) => format!(", and each of the {count} branches it may open at most {each}"),
    (count, None) => format!(", beside the {count} branches it may open"),
  };
  format!(
    "Its budget, a hard ceiling: the first answer fetches at most {pages} pages{branches}. Once it is spent, \
     fetch nothing more and write with what you have; what stays open goes under UNCONFIRMED."
  )
}

/// The request a run is put to, the search request template filled with the ask and the map the run is held
/// to, its nodes named in the language of the question as asked.
pub fn request(ask: &ResearchRunAsk, question: &str, kept: KeyDefaults, map: Option<&PresetMap>) -> String {
  let branches = match kept.branches {
    0 => "no branches".to_string(),
    1 => "one branch".to_string(),
    many => format!("up to {many} branches"),
  };
  let asked_at = chrono::Utc::now().to_rfc3339();
  let options = options_text(&ask.options).unwrap_or_else(|| "none".to_owned());
  let nodes = map
    .map(|map| nodes_asked(map, document::run_language(ask.language.as_deref(), &ask.query)))
    .unwrap_or_default();
  fill(
    words::SEARCH_REQUEST,
    &[
      ("query", question.trim()),
      ("asker", said(&ask.asker).unwrap_or(NOBODY)),
      ("askedAt", &asked_at),
      ("options", &options),
      ("branches", &branches),
      ("budget", &budget_line(kept)),
      ("nodes", &nodes),
    ],
  )
  .trim()
  .to_string()
}

// What a mapped run's request says of its nodes and links.
fn nodes_asked(map: &PresetMap, language: &str) -> String {
  let words = &words::runner().nodes;
  let name_of = |key: &str| {
    map
      .nodes
      .iter()
      .find(|node| node.key == key)
      .map(|node| mindmap::node_name(node, language))
  };
  let nodes: Vec<String> = map
    .nodes
    .iter()
    .map(|node| format!("- {} :: {} :: {}", node.key, mindmap::node_name(node, language), node.holds))
    .collect();
  let links: Vec<String> = map
    .links
    .iter()
    .filter_map(|link| {
      let (from, to) = (name_of(&link.from)?, name_of(&link.to)?);
      Some(match link.label.is_empty() {
        true => format!("- {from} -> {to}"),
        false => format!("- {from} -> {to} :: {}", link.label),
      })
    })
    .collect();
  let links = match links.is_empty() {
    true => String::new(),
    false => fill(&words.links, &[("links", &links.join("\n"))]),
  };
  fill(&words.request, &[("nodes", &nodes.join("\n")), ("links", &links)])
}

/// The asker a run that names none is written as.
pub const NOBODY: &str = "the person who asked";

/// The request a references run is put to, its template filled with the ask and the options it names.
pub fn references_request(
  ask: &ResearchRunAsk,
  question: &str,
  reference: &ReferenceAsk,
  kept: KeyDefaults,
) -> String {
  let asked_at = chrono::Utc::now().to_rfc3339();
  fill(
    words::REFERENCE_REQUEST,
    &[
      ("query", question.trim()),
      ("subjectKey", &reference.subject_key),
      ("kind", &reference.kind),
      ("asker", said(&ask.asker).unwrap_or(NOBODY)),
      ("askedAt", &asked_at),
      ("language", &reference.language),
      ("candidateLimit", &reference.candidate_limit.to_string()),
      ("engines", &reference.image_engines.join(", ")),
      ("budget", &budget_line(kept)),
    ],
  )
  .trim()
  .to_string()
}

/// The prompt one round is asked with: the question, the task as the run was given it, and the answer the
/// run wrote last.
pub fn round_prompt(question: &str, task: &str, last: &str) -> String {
  format!("{question}\n\n## The task\n\n{task}\n\n## What you wrote last\n\n{last}")
}

/// The prompt a run's missing narration is asked with: the narration question and the rulebook's section on
/// the narration, the task as the run was given it, and the answer the run wrote last.
pub fn narration_prompt(task: &str, last: &str) -> Result<String, String> {
  let ask = &words::runner().narration;
  let rule = rulebook_sections(&ask.rulebook, std::slice::from_ref(&ask.section))?;
  // A step left unfinished is said in the document alone and is no part of the script.
  let spoken: Vec<&str> = last
    .lines()
    .filter(|line| document::after(line, document::UNFINISHED).is_none())
    .collect();
  Ok(round_prompt(&format!("{}\n\n{rule}", ask.question), task, &spoken.join("\n")))
}

/// The instructions a review session is started with: the search-kinds rulebook's section on the shape of a
/// body, which is the shape the document is judged against, and the rulebook against destroying the system.
pub fn review_instructions() -> Result<String, String> {
  let ask = &words::runner().review;
  let rule = rulebook_sections(&ask.rulebook, std::slice::from_ref(&ask.section))?;
  Ok(format!("{rule}\n\n{}", guard()))
}

/// The prompt a document is reviewed with: the review question, the task the run was asked with, and the
/// document as it stands.
pub fn review_prompt(task: &str, document: &str) -> String {
  format!(
    "{}\n\n## The task it was asked with\n\n{task}\n\n## The document under review\n\n{document}",
    words::runner().review.question
  )
}

/// The prompt a document the review sent back is rewritten with: the rewrite question with the findings set
/// in, the task as the run was given it, and the document as the review left it.
pub fn rewrite_prompt(findings: &str, task: &str, document: &str) -> String {
  let question = fill(&words::runner().review.rewrite, &[("findings", findings)]);
  round_prompt(&question, task, document)
}

/// The instructions a deep dive's page-check session is started with: the deep-dive rulebook's section on the
/// review of a page, and the rulebook against destroying the system.
pub fn check_instructions() -> Result<String, String> {
  let ask = &words::runner().check;
  let rule = rulebook_sections(&ask.rulebook, std::slice::from_ref(&ask.section))?;
  Ok(format!("{rule}\n\n{}", guard()))
}

/// The prompt a deep dive's page check is asked with: the check question, then the finished page.
pub fn check_prompt(page: &str) -> String {
  format!("{}\n\n{page}", words::runner().check.question)
}

/// The prompt a deep dive's result short of its shape is asked again with: the whole-document question with
/// what it lacks set in, the task as the run was given it, and the answer the run wrote last.
pub fn whole_prompt(missing: &str, task: &str, last: &str) -> String {
  let question = words::fill(&words::runner().whole.question, &[("missing", missing)]);
  round_prompt(&question, task, last)
}
