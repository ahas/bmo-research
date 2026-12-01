//! The review every research's document is held to before it is filed (`docs/runner.md`, 「The review」):
//! what the reviewer answered, read as `PASS` or as its findings, and those findings as the document's writer
//! is handed them to rewrite the document whole. A reviewer names what is wrong and never rewrites the
//! document itself.

/// One fault the reviewer named: its `FINDING:` line, and everything it wrote under it, which is where the
/// reviewer says what the fault rests on and where the document must change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
  /// The fault, as its `FINDING:` line wrote it.
  pub fault: String,
  /// The lines under that line, as they were written.
  pub detail: String,
}

/// What the review answered: `PASS`, its findings, or neither, the review then counted as naming no fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
  Pass,
  Findings(Vec<Finding>),
  Unread,
}

const FINDING: &str = "FINDING:";

/// What the review wrote, read: `PASS` where it holds no finding and its first line says it; each block a
/// `FINDING:` line opens otherwise, its detail everything the reviewer wrote under that line; `Unread` where
/// it names no fault at all, whether it holds no block, a block whose line named nothing, or words of its own.
pub fn read(answer: &str) -> Answer {
  let mut found: Vec<Finding> = Vec::new();
  let mut open: Option<(&str, Vec<&str>)> = None;
  let close = |open: Option<(&str, Vec<&str>)>, found: &mut Vec<Finding>| {
    if let Some((fault, lines)) = open {
      let fault = fault.trim().to_string();
      if !fault.is_empty() {
        found.push(Finding {
          fault,
          detail: lines.join("\n").trim().to_string(),
        });
      }
    }
  };
  let mut blocks = 0;
  for line in answer.lines() {
    if let Some(named) = line.trim_start().strip_prefix(FINDING) {
      close(open.take(), &mut found);
      blocks += 1;
      open = Some((named, Vec::new()));
      continue;
    }
    if let Some((_, lines)) = open.as_mut() {
      lines.push(line);
    }
  }
  close(open.take(), &mut found);
  if blocks == 0 {
    let first = answer.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    let first = first.trim_matches(|c: char| c == '*' || c == '`' || c == '.');
    return if first.eq_ignore_ascii_case("PASS") { Answer::Pass } else { Answer::Unread };
  }
  match found.is_empty() {
    true => Answer::Unread,
    false => Answer::Findings(found),
  }
}

/// The findings as the document's writer is handed them: each fault on a line of its own with what the
/// reviewer wrote under it, indented under it.
pub fn list(findings: &[Finding]) -> String {
  findings
    .iter()
    .enumerate()
    .map(|(at, said)| {
      let detail = said.detail.lines().map(|line| format!("   {line}")).collect::<Vec<_>>().join("\n");
      match detail.is_empty() {
        true => format!("{}. {}", at + 1, said.fault),
        false => format!("{}. {}\n{}", at + 1, said.fault, detail),
      }
    })
    .collect::<Vec<_>>()
    .join("\n")
}
