//! A deep dive's notices to rooms and agents.

use super::*;

/// The notice a whole page's recipients hear: the line of the page's Korean side and its one link, naming the
/// document a follow-up follows from by `parent`, its Korean title, else the title the item keeps, else its
/// number; then for a `fit` item what its recipient needs to act.
pub fn notice(lead: &Item, filed: &Filed, korean: &Rendering, parent: Option<&str>) -> String {
  let words = words::report();
  let summary = reading::first_sentence(korean.description.as_deref().unwrap_or_default());
  let origin = &lead.origin;
  let follows = match (origin.kind, parent.or(origin.title.as_deref()), origin.document_id) {
    (OriginKind::FollowUp, Some(title), _) if !title.trim().is_empty() => {
      fill(&words.follows, &[("parent", title.trim())])
    }
    (OriginKind::FollowUp, _, Some(document)) => {
      fill(&words.follows_document, &[("document", &document.to_string())])
    }
    _ => String::new(),
  };
  let mut lines = vec![fill(
    &words.line,
    &[
      ("title", &korean.title),
      ("follows", &follows),
      ("summary", &summary),
      ("link", &filed.share_url),
    ],
  )];
  lines.extend(acting(lead, filed));
  lines.join("\n")
}

/// What a `fit` item's recipient needs to act on it; nothing for another item.
fn acting(lead: &Item, filed: &Filed) -> Vec<String> {
  let words = words::report();
  let mut lines = Vec::new();
  if filed.fit {
    match lead.shape {
      Shape::Advisory => {
        lines.push(fill(&words.touches, &[("touches", filed.touches.as_deref().unwrap_or_default())]))
      }
      _ => lines.push(words.fit.clone()),
    }
    lines.push(fill(&words.name, &[("name", &lead.name)]));
    if let Some(plan) = &filed.plan {
      lines.push(fill(&words.plan, &[("plan", plan)]));
    }
  }
  lines
}

/// Every recipient told of a filed item, and for an advisory each touched repository's worker its part.
pub(super) async fn tell(
  app: &App,
  category: &Category,
  lead: &Item,
  filed: &Filed,
  (korean, parent): (&Rendering, Option<&str>),
  exposure: &Exposure,
) {
  notify(app, category, lead, &notice(lead, filed, korean, parent), "report").await;
  if lead.shape != Shape::Advisory {
    return;
  }
  let Some(stack) = crate::unread("the stack was not read", app.store.stack()) else {
    return;
  };
  let words = words::report();
  for repository in exposure.repositories() {
    let mut workers: Vec<String> = stack
      .iter()
      .filter(|row| row.repository.as_deref() == Some(repository.as_str()))
      .filter_map(|row| row.worker.clone())
      .filter(|w| !w.is_empty())
      .collect();
    workers.sort();
    workers.dedup();
    if workers.is_empty() {
      continue;
    }
    let rows: Vec<String> = exposure
      .touches
      .iter()
      .filter(|t| t.repository.as_deref() == Some(repository.as_str()))
      .map(|t| {
        format!("- {} {} {}", t.component, t.version, t.host.clone().unwrap_or_default())
          .trim_end()
          .to_string()
      })
      .collect();
    let part = fill(
      &words.worker,
      &[
        ("name", &lead.name),
        ("repository", &repository),
        ("rows", &rows.join("\n")),
        ("link", &filed.share_url),
        ("plan", filed.plan.as_deref().unwrap_or_default()),
      ],
    );
    for worker in workers {
      tell_agent(app, &worker, &part, lead.id, "part");
    }
  }
}

/// A notice told to an agent on a task of its own, so the dive goes on while the agent's run works: the report
/// row is kept once the run ends, however long that takes.
fn tell_agent(app: &App, agent: &str, notice: &str, item: i64, kind: &str) {
  let (peers, store) = (app.peers.clone(), app.store.clone());
  let (agent, notice, kind) = (agent.to_string(), notice.to_string(), kind.to_string());
  tokio::spawn(async move {
    let said = tell_by_run((&peers, &store), &agent, &notice, item, &kind).await;
    if let Err(why) = &said {
      eprintln!("bmo-research: agent {agent} refused item {item}: {why}");
    }
    let _ = store.keep_report(item, &format!("agent:{agent}"), &kind, None, said.err().as_deref());
  });
}

/// The role a notice to an agent runs as.
pub const NOTICE_ROLE: &str = "worker";

/// The source a notice's slot is asked under.
const NOTICE_SOURCE: &str = "notice";

/// What a notice holds of agency under these kinds, kept under its item: its slot's token and its session.
pub const NOTICE_SLOT: &str = "notice-slot";

pub const NOTICE_SESSION: &str = "notice-session";

/// The notice's lock on one checkout, as agency answers its slot request: its token, its state, and who gave it
/// back and why where it was given back before the notice was told. A notice is the one research work that
/// stands in a role's line: its slot is the checkout's lock, not a place to run a model in, and it keeps a job
/// out of the checkout the notice is being read in (`docs/runner.md`, 「The notices」).
struct Notice {
  token: String,
  state: String,
  ended_by: Option<String>,
  outcome: Option<String>,
}

impl Notice {
  pub(super) fn of(said: &Value) -> Option<Notice> {
    let text = |field: &str| said[field].as_str().filter(|value| !value.is_empty());
    Some(Notice {
      token: text("token")?.to_owned(),
      state: text("state").unwrap_or_default().to_owned(),
      ended_by: text("endedBy").map(str::to_owned),
      outcome: text("outcome").map(str::to_owned),
    })
  }

  /// The lock as an admission answers it: let in under `request`, else standing or given back in the `state`
  /// the answer names.
  fn moved(&mut self, said: &Value) {
    if let Some(held) = said.get("request").and_then(Notice::of) {
      *self = held;
      return;
    }
    let text = |field: &str| said[field].as_str().filter(|value| !value.is_empty()).map(str::to_owned);
    if let Some(state) = text("state") {
      self.state = state;
    }
    self.ended_by = text("endedBy");
    self.outcome = text("outcome");
  }

  fn let_in(&self) -> bool {
    self.state == "active"
  }

  fn given_back(&self) -> bool {
    matches!(self.state.as_str(), "released" | "cancelled")
  }

  /// Why a lock given back before the notice got the checkout ended the telling.
  pub(super) fn words(&self) -> String {
    let by = self.ended_by.as_deref().unwrap_or("agency");
    match self.outcome.as_deref() {
      Some(outcome) => format!("the notice's lock was {} by {by}: {outcome}", self.state),
      None => format!("the notice's lock was {} by {by}", self.state),
    }
  }
}

/// The notice's lock given back with the word its telling came to, its hold let go once agency answered;
/// asked again while agency is away, so a hold is let go only once it was given back
/// (`docs/runner.md`, 「Agency away」).
async fn give_back_notice(
  (peers, store): (&Peers, &Store),
  item: i64,
  token: &str,
  outcome: &str,
  cancel: bool,
) {
  let outcome: String = outcome.chars().take(300).collect();
  let mut change = json!({ "state": "finished", "outcome": outcome });
  if cancel {
    change["cancel"] = json!(true);
  }
  if let Err(fault) = peers.move_slot(token, &change).await {
    eprintln!("bmo-research: the notice's lock {token} held under {item} was not given back: {fault}");
    if fault.away {
      return;
    }
  }
  let _ = store.let_go(item, NOTICE_SLOT, token);
}

/// A notice told to an agent by one run of agency's worker role at its repository's checkout (`docs/api.md`,
/// 「The notices」): a lock asked at the checkout under a key drawn for it and waited for however long the
/// role's line takes, a session started on it, which agency binds the slot to, the notice sent as the turn and
/// waited on until it ends, the session ended, which gives the slot back with it, and the slot finished. Each
/// is kept under the item while it stands, so a restart gives it back. Answers why it was not told, where it
/// was not.
pub async fn tell_by_run(
  (peers, store): (&Peers, &Store),
  agent: &str,
  notice: &str,
  item: i64,
  kind: &str,
) -> Result<(), String> {
  let repository = peers
    .repository(agent)
    .await
    .map_err(|fault| format!("agency named no repository {agent}: {fault}"))?;
  let checkout = repository["path"]
    .as_str()
    .filter(|path| !path.is_empty())
    .ok_or_else(|| format!("agency named no checkout of the repository {agent}"))?;
  let mut drawn = [0u8; 8];
  getrandom::fill(&mut drawn).map_err(|e| format!("no key could be drawn for the notice's slot: {e}"))?;
  let drawn: String = drawn.iter().map(|b| format!("{b:02x}")).collect();
  let asked = json!({
    "requestKey": format!("research:notice:{item}:{agent}:{drawn}"),
    "owner": format!("research:notice:{item}"),
    "role": NOTICE_ROLE,
    "source": NOTICE_SOURCE,
    "path": checkout,
    "placeKey": agent,
    "title": format!("research {kind} notice to {agent}"),
  });
  let said = peers
    .ask_slot(&asked)
    .await
    .map_err(|fault| format!("agency gave the notice no slot: {fault}"))?;
  let mut slot =
    Notice::of(&said).ok_or_else(|| "agency answered the notice's slot with no token".to_string())?;
  let _ = store.hold(item, NOTICE_SLOT, &slot.token);
  let mut session = None;
  let told = async {
    while !slot.let_in() {
      if slot.given_back() {
        return Err(slot.words());
      }
      tokio::time::sleep(peers.paces().look).await;
      match peers.move_slot(&slot.token, &json!({})).await {
        Ok(said) => slot.moved(&said),
        Err(fault) => return Err(format!("the notice's slot could not be let in: {fault}")),
      }
    }
    let started = peers
      .start_session(&json!({ "scope": "role", "slot": slot.token }))
      .await
      .map_err(|fault| format!("agency started no session for the notice: {fault}"))?;
    let _ = store.hold(item, NOTICE_SESSION, &started);
    let started: &str = session.insert(started);
    let name = format!("research-notice-{item}-{agent}");
    let body = json!({
      "prompt": notice,
      "name": name,
      "title": format!("research {kind} notice"),
    });
    let turned = peers
      .send_turn(started, &body)
      .await
      .map_err(|fault| format!("the notice's turn did not come back: {fault}"))?;
    turned["outcome"]
      .as_str()
      .map(str::to_string)
      .ok_or_else(|| "the notice's turn came back with no outcome".to_string())
  }
  .await;
  if let Some(session) = &session {
    runner::end_session_held((peers, store), (item, NOTICE_SESSION), session).await;
  }
  let outcome = match &told {
    Ok(outcome) => outcome.clone(),
    Err(why) => format!("failed: {why}"),
  };
  give_back_notice((peers, store), item, &slot.token, &outcome, !slot.let_in()).await;
  told.map(|_| ())
}

/// One notice to every recipient of the category, each kept as a report row.
pub(super) async fn notify(app: &App, category: &Category, lead: &Item, notice: &str, kind: &str) {
  let _telling = app.stop.tell();
  let recipients = match app.store.recipients(&category.name) {
    Ok(recipients) => recipients,
    Err(why) => {
      eprintln!(
        "bmo-research: category {}'s recipients were not read, so item {} told no one: {why}",
        category.name, lead.id
      );
      return;
    }
  };
  let summary = format!("research {kind}: {}", lead.name);
  for recipient in recipients {
    let (who, said) = match (recipient.kind, recipient.room_id, recipient.agent_name.as_deref()) {
      (RecipientKind::Room, Some(room), _) => (
        format!("room:{room}"),
        app
          .peers
          .instruct(room, &format!("research-report:{}", lead.id), notice, &summary)
          .await,
      ),
      (RecipientKind::Agent, _, Some(agent)) => {
        tell_agent(app, agent, notice, lead.id, kind);
        continue;
      }
      _ => continue,
    };
    if let Err(why) = &said {
      eprintln!("bmo-research: {who} refused item {}: {why}", lead.id);
    }
    let (instruction, error) = match said {
      Ok(id) => (id, None),
      Err(why) => (None, Some(why)),
    };
    let _ = app.store.keep_report(lead.id, &who, kind, instruction, error.as_deref());
  }
}
