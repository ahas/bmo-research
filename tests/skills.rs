//! The skills this repository holds: each one `prompts/runner.toml` composes a run of, with the sections the
//! runner cuts out of it.

use std::path::Path;

use research_server::words;

#[test]
fn every_skill_a_run_is_composed_of_is_held_here_with_its_sections() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("prompts/skills");
  let runner = words::runner();
  let search = &runner.search;
  let read = |name: &str| words::skill_in(&folder, name).unwrap_or_else(|why| panic!("{why}"));
  for name in words::skills() {
    if name != search.plain_writing {
      read(&name);
    }
  }
  let sections =
    search.on_request.iter().map(|name| (name, &search.applies_section)).chain([
      (&runner.narration.rulebook, &runner.narration.section),
      (&runner.review.rulebook, &runner.review.section),
      (&runner.check.rulebook, &runner.check.section),
    ]);
  for (name, heading) in sections {
    assert!(read(name).contains(&format!("\n## {heading}\n")), "{name} has no section \"{heading}\"");
  }
}
