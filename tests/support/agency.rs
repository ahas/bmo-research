//! The stand-in agency: its role slots, its roles' agents, its role sessions and their turns, its translations
//! and its gate.

use super::*;

/// The roles the stand-in agency holds.
pub const ROLES: [&str; 3] = ["voyager", "seeker", "scout"];

/// The role a repository's worker runs as, which the stand-in agency holds beside the research roles.
pub const WORKER_ROLE: &str = "worker";

/// Why a failing review turn says it failed.
pub const REVIEW_REFUSAL: &str = "no login of it belongs to whom the run is for";

/// The seat a session goes out on: the agent of its role it is, where one was named, and the road it goes
/// out on.
#[derive(Debug, Clone, PartialEq)]
pub struct Seat {
  pub agent: Option<String>,
  pub provider: String,
  pub model: String,
}

/// Each role's agents in the stand-in agency: one on the slot's own road, one switched off on a model of its
/// own, then one on a second provider.
pub fn role_agents() -> Value {
  json!([
    {"name": "seat-01", "provider": "registered", "model": "slot-model", "enabled": true},
    {"name": "seat-02", "provider": "codex", "model": "deepseek-flash", "enabled": false},
    {"name": "seat-03", "provider": "deepseek", "model": "deepseek-flash", "enabled": true},
  ])
}

/// The checkout the stand-in agency names for a repository.
pub fn checkout_of(repository: &str) -> String {
  format!("/checkouts/{repository}")
}

impl World {
  /// The role's agents the stand-in holds.
  fn agents_of(&self) -> Vec<Value> {
    match &self.agents {
      Some(held) => held.as_array().map(Vec::as_slice).unwrap_or_default().to_vec(),
      None => role_agents().as_array().expect("the default agents are a list").clone(),
    }
  }

  /// The roads of the supervisor `asked_by` names that a run it asks of `agent` goes out on before the agent's
  /// own: all of them where the agent follows its asker (`followsAsker`) or names no road, none otherwise.
  fn asker_roads(&self, asked_by: &str, agent: &Value) -> Vec<Value> {
    let names_road = agent["model"].as_str().is_some_and(|model| !model.is_empty());
    match agent["followsAsker"].as_bool() == Some(true) || !names_road {
      true => self.supervisor_roads.get(asked_by).cloned().unwrap_or_default(),
      false => Vec::new(),
    }
  }

  /// The seat a start naming no slot asks to go out on, as agency reads its role's configuration: the agent of
  /// the role it names, or the road it names where it names none. Answers why a start is refused, with the
  /// status and the code agency answers it under.
  fn seat_of(&self, asked: &Value) -> Result<Seat, (u16, String, String)> {
    let unknown = |name: &str| {
      (
        422,
        "unknown-agent".to_string(),
        format!("{name} is no agent of the role the start names"),
      )
    };
    let agents = self.agents_of();
    let seat = match asked["agent"].as_str().filter(|name| !name.is_empty()) {
      Some(name) => {
        let Some(agent) = agents.iter().find(|agent| agent["name"].as_str() == Some(name)) else {
          return Err(unknown(name));
        };
        if agent["enabled"] == serde_json::Value::Bool(false) {
          return Err((422, "agent-off".to_string(), format!("{name} is switched off")));
        }
        let own = |field: &str| agent[field].as_str().unwrap_or_default().to_string();
        let named = (asked["provider"].as_str(), asked["model"].as_str());
        let followed = asked["askedBy"]
          .as_str()
          .map(|supervisor| self.asker_roads(supervisor, agent))
          .unwrap_or_default();
        let on_asker = followed
          .iter()
          .find(|road| (road["provider"].as_str(), road["model"].as_str()) == named);
        let road = |field: &str| match on_asker {
          Some(asked) => asked[field].as_str().unwrap_or_default().to_string(),
          None => own(field),
        };
        Seat {
          agent: Some(name.to_string()),
          provider: road("provider"),
          model: road("model"),
        }
      }
      None => match (asked["provider"].as_str(), asked["model"].as_str()) {
        (Some(provider), Some(model)) if !provider.is_empty() && !model.is_empty() => Seat {
          agent: None,
          provider: provider.to_string(),
          model: model.to_string(),
        },
        _ => {
          let role = asked["role"].as_str().unwrap_or_default();
          let first = agents
            .iter()
            .find(|agent| agent["enabled"] != serde_json::Value::Bool(false))
            .ok_or_else(|| {
              (
                422,
                "no-road".to_string(),
                format!("The {role} role has no agent to go out as and this start names no road"),
              )
            })?;
          let road = |field: &str| first[field].as_str().unwrap_or_default().to_string();
          Seat {
            agent: None,
            provider: road("provider"),
            model: road("model"),
          }
        }
      },
    };
    if self.closed_roads.contains(&(seat.provider.clone(), seat.model.clone())) {
      return Err((
        409,
        "road-closed".to_string(),
        format!("{} cannot carry the search line now", seat.model),
      ));
    }
    Ok(seat)
  }
}

/// A slot request's answer: its token, its role, its state, and the road it is let in on — the one its ask
/// fixed, else its role's order's first — empty while it waits unless its ask fixed one.
fn slot_of(token: &str, role: &str, state: &str, fixed: &Option<(String, String)>) -> Value {
  let (provider, model) = match (fixed, state) {
    (Some((provider, model)), _) => (provider.as_str(), model.as_str()),
    (None, "waiting") => ("", ""),
    (None, _) => ("registered", "slot-model"),
  };
  json!({
    "token": token,
    "role": role,
    "state": state,
    "provider": provider,
    "model": model,
    "effort": (!model.is_empty()).then_some("high"),
  })
}

async fn agency_slot(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let role = asked["role"].as_str().unwrap_or_default().to_string();
  if !ROLES.contains(&role.as_str()) && role != WORKER_ROLE {
    return (
      StatusCode::UNPROCESSABLE_ENTITY,
      axum::Json(json!({"code": "unknown-role", "error": format!("No role is named {role}")})),
    )
      .into_response();
  }
  let fixed = match (asked["provider"].as_str(), asked["model"].as_str()) {
    (Some(provider), Some(model)) => Some((provider.to_string(), model.to_string())),
    (None, None) => None,
    _ => {
      return (
        StatusCode::BAD_REQUEST,
        axum::Json(json!({"code": "bad-request", "error": "A slot's road names its provider and its model together"})),
      )
        .into_response();
    }
  };
  let mut world = w.lock().unwrap();
  let key = asked["requestKey"].as_str().unwrap_or_default().to_string();
  if let Some((token, fixed)) = world.slot_keys.get(&key).cloned() {
    if world.slots_finished.contains(&token) {
      return (
        StatusCode::UNPROCESSABLE_ENTITY,
        axum::Json(
          json!({"code": "unprocessable-entity", "error": format!("The request key {key} is spent")}),
        ),
      )
        .into_response();
    }
    return (StatusCode::CREATED, axum::Json(slot_of(&token, &role, "active", &fixed))).into_response();
  }
  world.next_slot += 1;
  let token = format!("slot-{}", world.next_slot);
  world.slot_keys.insert(key, (token.clone(), fixed.clone()));
  world.slot_roles.insert(token.clone(), role.clone());
  world
    .slot_owners
    .insert(token.clone(), asked["owner"].as_str().unwrap_or_default().to_string());
  let state = if world.slot_waits == 0 { "active" } else { "waiting" };
  (StatusCode::CREATED, axum::Json(slot_of(&token, &role, state, &fixed))).into_response()
}

async fn agency_slot_move(
  State(w): State<Shared>,
  Path(token): Path<String>,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let change: Value = serde_json::from_slice(&body).unwrap_or_default();
  let mut world = w.lock().unwrap();
  let fixed = world
    .slot_keys
    .values()
    .find(|(held, _)| *held == token)
    .and_then(|(_, fixed)| fixed.clone());
  match change["state"].as_str() {
    Some("finished") => {
      let held = !world.slots_finished.contains(&token);
      let cancel = change["cancel"].as_bool() == Some(true);
      let state = if cancel { "cancelled" } else { "released" };
      let outcome = change["outcome"].as_str().unwrap_or_default().to_string();
      world
        .given_back
        .entry(token.clone())
        .or_insert((state.to_string(), "holder".to_string(), outcome));
      world.slots_finished.insert(token);
      axum::Json(json!({"held": held, "stoodDown": false, "note": null})).into_response()
    }
    Some(other) => (
      StatusCode::BAD_REQUEST,
      axum::Json(
        json!({"code": "bad-request", "error": format!("{other} is no state a slot request is moved to")}),
      ),
    )
      .into_response(),
    None if world.given_back.contains_key(&token) => {
      let (state, by, outcome) = world.given_back[&token].clone();
      axum::Json(
        json!({"request": null, "state": state, "endedBy": by, "outcome": outcome, "demand": null}),
      )
      .into_response()
    }
    None if world.slot_waits > 0 => {
      world.slot_waits -= 1;
      axum::Json(
        json!({"request": null, "state": "waiting", "endedBy": null, "outcome": null, "demand": null}),
      )
      .into_response()
    }
    None => axum::Json(json!({
      "request": slot_of(&token, "", "active", &fixed),
      "state": "active",
      "endedBy": null,
      "outcome": null,
      "demand": null,
    }))
    .into_response(),
  }
}

async fn agency_session(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let mut world = w.lock().unwrap();
  let status = world.session_answers.pop_front().unwrap_or(201);
  if status != 201 {
    return (
      StatusCode::from_u16(status).unwrap(),
      axum::Json(json!({"code": "line-not-carried", "error": "no road of it carries the search line"})),
    )
      .into_response();
  }
  if asked["scope"] != "role" {
    return (
      StatusCode::BAD_REQUEST,
      axum::Json(json!({"code": "bad-request", "error": "scope is agent, room, role or conversation"})),
    )
      .into_response();
  }
  // A role's run names the slot it was let in on and goes out on that slot's road, or names no slot and goes
  // out as a seat of its role — which is how a research run's sessions start.
  let token = asked["slot"].as_str().unwrap_or_default();
  let (seat, role) = if token.is_empty() {
    match world.seat_of(&asked) {
      Ok(seat) => (seat, asked["role"].as_str().unwrap_or_default().to_string()),
      Err((status, code, error)) => {
        return (StatusCode::from_u16(status).unwrap(), axum::Json(json!({"code": code, "error": error})))
          .into_response();
      }
    }
  } else {
    let Some((_, fixed)) = world
      .slot_keys
      .values()
      .find(|(held, _)| held == token && !world.slots_finished.contains(token))
      .cloned()
    else {
      return (
        StatusCode::UNPROCESSABLE_ENTITY,
        axum::Json(json!({"code": "slot-not-active", "error": format!("No active slot request holds the token {token}")})),
      )
        .into_response();
    };
    let role = world.slot_roles.get(token).cloned().unwrap_or_default();
    let road = slot_of(token, &role, "active", &fixed);
    let seat = Seat {
      agent: None,
      provider: road["provider"].as_str().unwrap_or_default().to_string(),
      model: road["model"].as_str().unwrap_or_default().to_string(),
    };
    (seat, role)
  };
  let road = json!({ "role": role, "provider": seat.provider, "model": seat.model });
  for field in ["role", "provider", "model"] {
    if asked.get(field).is_some_and(|named| *named != road[field]) {
      let (code, what) = if token.is_empty() {
        ("contradicts-seat", "seat")
      } else {
        ("contradicts-slot", "slot")
      };
      return (
        StatusCode::UNPROCESSABLE_ENTITY,
        axum::Json(json!({"code": code, "error": format!("The {what} names another {field}")})),
      )
        .into_response();
    }
  }
  world.next_session += 1;
  let id = format!("{role}@run:{}", world.next_session);
  // A role's start moves the slot it names onto the session it opens, whatever it was bound to before.
  if !token.is_empty() {
    world.slot_sessions.insert(token.to_string(), id.clone());
  }
  world.session_seats.insert(id.clone(), seat);
  (
    StatusCode::CREATED,
    axum::Json(json!({"id": id, "agentName": role, "scope": "role", "provider": road["provider"], "model": road["model"], "boundMs": asked["boundMs"]})),
  )
    .into_response()
}

async fn agency_session_end(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let mut world = w.lock().unwrap();
  if world.busy_ends > 0 {
    world.busy_ends -= 1;
    return (
      StatusCode::CONFLICT,
      axum::Json(json!({"code": "session-busy", "error": "a turn runs"})),
    )
      .into_response();
  }
  // A slot bound to the session is given back as the session ends.
  let session = uri.path().trim_start_matches("/sessions/").to_string();
  let bound: Vec<String> = world
    .slot_sessions
    .iter()
    .filter(|(token, held)| **held == session && !world.slots_finished.contains(*token))
    .map(|(token, _)| token.clone())
    .collect();
  for token in bound {
    world.given_back.insert(
      token.clone(),
      ("released".to_string(), "run-ended".to_string(), "its role session ended".to_string()),
    );
    world.slots_finished.insert(token);
  }
  StatusCode::NO_CONTENT.into_response()
}

/// An owner's release: every slot the owner asked that still stands given back, and each session one of them
/// is bound to, ended.
async fn agency_owner_release(
  State(w): State<Shared>,
  axum::extract::Query(query): axum::extract::Query<BTreeMap<String, String>>,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let owner = query.get("owner").cloned().unwrap_or_default();
  if owner.is_empty() {
    return (
      StatusCode::BAD_REQUEST,
      axum::Json(json!({"code": "bad-request", "error": "owner is required"})),
    )
      .into_response();
  }
  let mut world = w.lock().unwrap();
  world.owners_released.push(owner.clone());
  let held: Vec<String> = world
    .slot_owners
    .iter()
    .filter(|(token, asker)| **asker == owner && !world.slots_finished.contains(*token))
    .map(|(token, _)| token.clone())
    .collect();
  let mut ended = vec![];
  for token in &held {
    if let Some(session) = world.slot_sessions.get(token) {
      ended.push(session.clone());
    }
    world.given_back.insert(
      token.clone(),
      (
        "released".to_string(),
        "owner".to_string(),
        "its owner gave back everything it held".to_string(),
      ),
    );
    world.slots_finished.insert(token.clone());
  }
  axum::Json(json!({"cancelled": 0, "released": held.len(), "reservations": 0, "sessionsEnded": ended}))
    .into_response()
}

/// An interrupt ends the turn a hold keeps going, as agency's does.
async fn agency_interrupt(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let mut world = w.lock().unwrap();
  world.holding = false;
  world.branch_holding = false;
  drop(world);
  axum::Json(json!({})).into_response()
}

async fn agency_session_state(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let mut world = w.lock().unwrap();
  let session = uri.path().trim_start_matches("/sessions/").to_string();
  let run = if world.turn_running_reads > 0 {
    world.turn_running_reads -= 1;
    json!("research-lost")
  } else {
    Value::Null
  };
  axum::Json(json!({"session": session, "run": run})).into_response()
}

async fn agency_roles(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let roles: Vec<Value> = ROLES.iter().map(|name| json!({"name": name, "code": name})).collect();
  axum::Json(json!({"roles": roles, "bundles": [], "lines": ["search", "browse"]})).into_response()
}

async fn agency_role(
  State(w): State<Shared>,
  Path(name): Path<String>,
  Query(query): Query<BTreeMap<String, String>>,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  if !ROLES.contains(&name.as_str()) {
    return (
      StatusCode::NOT_FOUND,
      axum::Json(json!({"code": "not-found", "error": format!("No role is named {name}")})),
    )
      .into_response();
  }
  let (agents, asked_by, research_roads, functions) = {
    let mut world = w.lock().unwrap();
    let status = world.role_answers.pop_front().unwrap_or(200);
    if status != 200 {
      return (
        StatusCode::from_u16(status).unwrap(),
        axum::Json(json!({"code": "unavailable", "error": "the role's configuration cannot be read now"})),
      )
        .into_response();
    }
    let asked_by = query.get("askedBy").cloned();
    let agents = match &asked_by {
      None => world.agents_of(),
      Some(supervisor) if !world.supervisor_roads.contains_key(supervisor) => {
        return (
          StatusCode::UNPROCESSABLE_ENTITY,
          axum::Json(json!({"code": "unknown-supervisor", "error": format!("No supervisor named {supervisor} is held")})),
        )
          .into_response();
      }
      Some(supervisor) => world
        .agents_of()
        .into_iter()
        .map(|mut agent| {
          agent["askerRoads"] = json!(world.asker_roads(supervisor, &agent));
          agent
        })
        .collect(),
    };
    let research_roads = asked_by
      .as_ref()
      .map(|supervisor| world.research_roads.get(supervisor).cloned().unwrap_or_default());
    let functions = world.functions.clone().unwrap_or_else(|| {
      json!([
        {"name": "research", "on": true, "why": null, "roads": []},
        {"name": "research-review", "on": true, "why": null,
          "roads": [{"provider": "claude-code", "model": "claude-sonnet-5-5"}]},
      ])
    });
    (agents, asked_by, research_roads, functions)
  };
  axum::Json(json!({
    "name": name,
    "agents": agents,
    "askedBy": asked_by,
    "askerResearchRoads": research_roads,
    "functions": functions,
    "provider": "registered",
    "maxConcurrent": 1,
  }))
  .into_response()
}

/// The machine's room across the boundary: what holds a launch now, which a deep dive reads before it takes a
/// try.
async fn agency_launch_room(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let world = w.lock().unwrap();
  axum::Json(json!({"held": !world.launches_held.is_empty(), "reasons": world.launches_held}))
    .into_response()
}

async fn agency_repository(
  State(w): State<Shared>,
  Path(name): Path<String>,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  if w.lock().unwrap().repositories_missing.contains(&name) {
    return (
      StatusCode::NOT_FOUND,
      axum::Json(json!({"code": "not-found", "error": format!("No repository is named {name}")})),
    )
      .into_response();
  }
  axum::Json(json!({"name": name, "path": checkout_of(&name)})).into_response()
}

/// The research run a turn's name is under: `research-<run>`, a round's or a branch's after it.
pub fn run_of(name: &str) -> Option<i64> {
  name.strip_prefix("research-")?.split('-').next()?.parse().ok()
}

/// The whole result a document is filed from: the head, the verdict, the opening saying what the subject is,
/// then the document's text.
pub fn result_text(doc: &Filed) -> String {
  format!(
    "ANSWERED: yes :: the document\nTITLE: {}\nTOPIC: {}\n\nVERDICT:\n{}\n\nSECTION: {}\n{}\n{}\n\n{}",
    doc.title,
    doc.description,
    VERDICT,
    research_server::words::document().opening.manual[0],
    OPENING,
    OPENING_PICTURES,
    doc.content
  )
}

/// The line a filed result's opening says where its pictures were looked for, so the review finds no fault in it.
pub const OPENING_PICTURES: &str =
  "PICTURES: none :: the maker's page and its repository carry text and code alone";

/// The verdict a filed result writes.
pub const VERDICT: &str = "It does what its maker says.";

/// What a filed result's opening says of its subject.
pub const OPENING: &str = "It is a small model that answers questions.";

/// What a research turn writes: what it writes as it stands, the run's filed result, or a result of its own
/// naming the run.
fn result_of(world: &World, run: i64) -> String {
  if let Some(raw) = world.raw.get(&run) {
    return raw.clone();
  }
  match world.filed.get(&run) {
    Some(doc) => result_text(doc),
    None => format!(
      "ANSWERED: yes :: the run\nTITLE: Research {run}\nTOPIC: What run {run} found\n\nVERDICT:\nRun {run} \
       answered.\n\nUNCONFIRMED:\n1. Nothing.\nSOURCE [1]: https://example.org/{run} :: the answer\n"
    ),
  }
}

async fn research_turn(w: &Shared, name: &str) -> Response {
  let Some(run) = run_of(name) else {
    return (
      StatusCode::CREATED,
      axum::Json(json!({"id": 1, "state": "ended", "outcome": "answered"})),
    )
      .into_response();
  };
  let branch = name.contains("-branch-");
  if branch {
    while w.lock().unwrap().branch_holding {
      tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let wait = w.lock().unwrap().branch_wait_ms;
    tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
    return axum::Json(json!({"outcome": "answered", "answer": format!("notes of {name}")}))
      .into_response();
  }
  let review = name.contains("-review-");
  let check = name.contains("-check-");
  while {
    let world = w.lock().unwrap();
    world.holding
      || world.held_runs.contains(&run)
      || world.held_turns.contains(name)
      || (check && world.check_holding)
  } {
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  let mut world = w.lock().unwrap();
  if name.ends_with("-scope") {
    let answer = world.scope.clone().unwrap_or_else(|| "IN SCOPE".into());
    return axum::Json(json!({"outcome": "answered", "answer": answer})).into_response();
  }
  if name.ends_with("-preset") {
    let answer = world.preset.clone().unwrap_or_else(|| "product".into());
    return axum::Json(json!({"outcome": "answered", "answer": answer})).into_response();
  }
  if name.contains("-narration") {
    let script = if world.narration_blank > 0 {
      world.narration_blank -= 1;
      String::new()
    } else {
      world.narration.clone().unwrap_or_else(|| "The answer is short and plain.".to_owned())
    };
    return axum::Json(json!({"outcome": "answered", "answer": script})).into_response();
  }
  if check {
    if world.check_failing {
      return axum::Json(json!({"state": "ended", "outcome": "failed", "answer": null, "text": []}))
        .into_response();
    }
    let answer = world.check.clone().unwrap_or_else(|| "PASS".into());
    return axum::Json(json!({"outcome": "answered", "answer": answer})).into_response();
  }
  let named = world.turns_failing.iter().any(|failing| failing == name);
  if named || review && world.reviews_failing > 0 {
    world.reviews_failing = world.reviews_failing.saturating_sub(u32::from(!named));
    return axum::Json(json!({"state": "ended", "outcome": "failed", "answer": null, "text": [],
      "reason": REVIEW_REFUSAL}))
    .into_response();
  }
  if review {
    let answer = world.review.pop_front().unwrap_or_else(|| "PASS".into());
    return axum::Json(json!({"outcome": "answered", "answer": answer})).into_response();
  }
  if name.ends_with("-settle") {
    let result = world.settle.clone().unwrap_or_else(|| result_of(&world, run));
    return axum::Json(json!({"outcome": "answered", "answer": result})).into_response();
  }
  if name.contains("-rewrite-") {
    let result = world.rewrite.clone().unwrap_or_else(|| result_of(&world, run));
    return axum::Json(json!({"outcome": "answered", "answer": result})).into_response();
  }
  if name.contains("-fill-") && world.fill.front().is_some() {
    let filled = world.fill.pop_front().unwrap_or_default();
    return axum::Json(json!({"outcome": "answered", "answer": filled})).into_response();
  }
  if name.contains("-node-") && world.node.front().is_some() {
    let dug = world.node.pop_front().unwrap_or_default();
    return axum::Json(json!({"outcome": "answered", "answer": dug})).into_response();
  }
  if world.turns_lost.contains(&run) {
    return (
      StatusCode::SERVICE_UNAVAILABLE,
      axum::Json(json!({"code": "unreachable", "error": "the session's program cannot be reached"})),
    )
      .into_response();
  }
  if world.failing.contains(&run) {
    return axum::Json(json!({"state": "ended", "outcome": "failed", "answer": null, "text": []}))
      .into_response();
  }
  let result = match world.whole.clone().filter(|_| name.contains("-whole")) {
    Some(whole) => whole,
    None => result_of(&world, run),
  };
  match result.rfind("\n## ").filter(|_| world.two_blocks) {
    Some(cut) => {
      let (first, second) = (&result[..cut], &result[cut + 1..]);
      axum::Json(json!({"outcome": "answered", "answer": second, "text": [first, second]})).into_response()
    }
    None => axum::Json(json!({"outcome": "answered", "answer": result})).into_response(),
  }
}

async fn agency_turn(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let session = uri.path().trim_start_matches("/sessions/").trim_end_matches("/messages").to_string();
  let name = asked["name"].as_str().unwrap_or_default().to_string();
  let key = asked["key"].as_str().map(|key| (session.clone(), key.to_string()));
  let standing = {
    let mut world = w.lock().unwrap();
    if world.agency_restarts_before.as_deref() == Some(name.as_str()) {
      world.agency_restarts_before = None;
      world.restarted();
    }
    if world.sessions_gone.contains(&session) {
      return (
        StatusCode::NOT_FOUND,
        axum::Json(json!({"code": "not-found", "error": format!("No session {session}")})),
      )
        .into_response();
    }
    let standing = key.as_ref().is_some_and(|key| world.keyed.contains_key(key));
    if !standing && world.busy_turns > 0 {
      world.busy_turns -= 1;
      return (
        StatusCode::CONFLICT,
        axum::Json(json!({"code": "session-busy", "error": "the session is in a turn"})),
      )
        .into_response();
    }
    if let Some(key) = key.as_ref().filter(|_| !standing) {
      world.keyed.insert(key.clone(), None);
    }
    standing
  };
  // Apart from the send: as agency's, a turn goes on without its sender.
  match key {
    Some(key) => {
      if !standing {
        tokio::spawn(carried_turn(w.clone(), name, key.clone()));
      }
      keyed_end(&w, &key).await
    }
    None => {
      let turn = tokio::spawn(async move { turn_end(&w, &session, &name).await });
      let (status, end) = turn.await.unwrap();
      (status, axum::Json(end)).into_response()
    }
  }
}

/// The answer of the turn standing under `key`, waited for while it goes.
async fn keyed_end(w: &Shared, key: &(String, String)) -> Response {
  loop {
    if let Some((status, end)) = w.lock().unwrap().keyed[key].clone() {
      return (status, axum::Json(end)).into_response();
    }
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
}

/// One turn carried to its end and kept under its session and key.
async fn carried_turn(w: Shared, name: String, key: (String, String)) {
  let answered = turn_end(&w, &key.0, &name).await;
  w.lock().unwrap().keyed.insert(key, Some(answered));
}

async fn turn_end(w: &Shared, session: &str, name: &str) -> (StatusCode, Value) {
  {
    let mut world = w.lock().unwrap();
    if world.taken_turns > 0 {
      world.taken_turns -= 1;
      let taken = json!({
        "outcome": "stopped", "ending": "card-taken", "answer": "an unfinished sentence",
        "reason": "the card was taken by a demand of a better rank",
      });
      return (StatusCode::CREATED, send_end(&mut world, session, taken));
    }
  }
  {
    let mut world = w.lock().unwrap();
    if let Some(ending) =
      world.given_up.get_mut(name).filter(|left| !left.is_empty()).map(|left| left.remove(0))
    {
      let end = json!({
        "outcome": "failed", "ending": ending, "answer": "an unfinished sentence", "reason": "no progress",
      });
      return (StatusCode::CREATED, send_end(&mut world, session, end));
    }
  }
  let blocks = w.lock().unwrap().blocks.get(name).cloned();
  let answer = match blocks {
    Some(blocks) => {
      axum::Json(json!({"outcome": "answered", "answer": blocks.last(), "text": blocks})).into_response()
    }
    None => research_turn(w, name).await,
  };
  let status = answer.status();
  let told = axum::body::to_bytes(answer.into_body(), usize::MAX).await.unwrap();
  let told: Value = serde_json::from_slice(&told).unwrap();
  let mut world = w.lock().unwrap();
  if world.agency_restarts_after.as_deref() == Some(name) {
    world.agency_restarts_after = None;
    world.restarted();
  }
  if !status.is_success() {
    return (status, told);
  }
  (StatusCode::CREATED, send_end(&mut world, session, told))
}

/// What a send was answered, none while its turn goes.
pub type KeyedEnd = Option<(StatusCode, Value)>;

/// A turn's end as agency answers a send, its blocks left standing as the session's output.
fn send_end(world: &mut World, session: &str, mut end: Value) -> Value {
  world.runs_carried += 1;
  let run = format!("run-{}", world.runs_carried);
  let blocks = end.as_object_mut().unwrap().remove("text").unwrap_or_else(|| json!([end["answer"]]));
  let text: Vec<&str> = blocks.as_array().unwrap().iter().filter_map(Value::as_str).collect();
  world
    .outputs
    .insert(session.to_string(), json!({"run": run, "running": false, "text": text.join("\n\n")}));
  end["run"] = json!(run);
  end
}

async fn agency_session_output(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let session = uri.path().trim_start_matches("/sessions/").trim_end_matches("/output");
  let world = w.lock().unwrap();
  let Some(mut output) = world.outputs.get(session).cloned() else {
    return (StatusCode::NOT_FOUND, axum::Json(json!({"code": "unknown-session"}))).into_response();
  };
  if world.output_of_another_run {
    output["run"] = json!("run-of-another-send");
  }
  axum::Json(output).into_response()
}

async fn agency_translation(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "agency", &method, &uri, &body);
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let text = asked["text"].as_str().unwrap_or_default().to_string();
  {
    let mut world = w.lock().unwrap();
    let status = world.translation_answers.pop_front().unwrap_or(200);
    if status != 200 {
      let code = if status == 413 { "too-large" } else { "no-login-open" };
      return (StatusCode::from_u16(status).unwrap(), axum::Json(json!({"code": code, "error": code})))
        .into_response();
    }
    if world.too_large_over.is_some_and(|most| text.chars().count() > most) {
      return (
        StatusCode::PAYLOAD_TOO_LARGE,
        axum::Json(json!({"code": "too-large", "error": "longer than the window"})),
      )
        .into_response();
    }
    world.translating += 1;
    world.translating_most = world.translating_most.max(world.translating);
  }
  let wait = std::mem::take(&mut w.lock().unwrap().translation_wait_ms);
  tokio::time::sleep(std::time::Duration::from_millis(20 + wait)).await;
  let mut world = w.lock().unwrap();
  world.translating -= 1;
  let mut answer = translated(&text);
  if world.merging && answer.split("\n\n").count() > 2 {
    answer = answer.replacen("\n\n", " ", 1);
  }
  if world.cut_over.is_some_and(|most| text.chars().count() > most) {
    let half: String = answer.chars().take(answer.chars().count() / 2).collect();
    answer = half.trim_end_matches(['.', '!', '?', ' ']).to_string();
  }
  if world.leaking {
    answer = format!("Note: {}\n\n{answer}", asked["note"].as_str().unwrap_or_default());
  }
  axum::Json(json!({"text": answer, "provider": "registered", "model": "translator"})).into_response()
}

/// The stand-in agency's drain and its going away (`World::agency_goes_away_on`): a call answered 503
/// `stopping` while agency drains, kept as `agency-away`, and every connection cut once the drain ends.
async fn agency_gate(
  State(w): State<Shared>,
  request: axum::extract::Request,
  next: axum::middleware::Next,
) -> Response {
  let draining = {
    let mut world = w.lock().unwrap();
    let method = request.method().to_string();
    let path = request.uri().path().to_string();
    let goes_away = world
      .agency_goes_away_on
      .as_ref()
      .is_some_and(|(m, p)| *m == method && path.starts_with(p.as_str()));
    if goes_away {
      world.agency_goes_away_on = None;
      world.agency_draining = 2;
    }
    let draining = world.agency_draining > 0;
    if draining {
      world.agency_draining -= 1;
      if world.agency_draining == 0 {
        world.agency_refusing = world.agency_away_for;
        world.agency_cut.send_modify(|cut| *cut += 1);
      }
    }
    draining
  };
  if draining {
    let (parts, body) = request.into_parts();
    let body = axum::body::to_bytes(body, usize::MAX).await.unwrap_or_default();
    keep(&w, "agency-away", &parts.method, &parts.uri, &body);
    return (
      StatusCode::SERVICE_UNAVAILABLE,
      [("retry-after", "1")],
      axum::Json(json!({"code": "stopping", "error": "the server is stopping"})),
    )
      .into_response();
  }
  next.run(request).await
}

/// Serves the stand-in agency behind a gate standing for its process: a connection is refused while
/// `agency_refusing` counts, and every open connection is cut when `agency_cut` is bumped. Its address.
pub(super) async fn serve_agency(world: Shared) -> String {
  let inner = serve(agency(world.clone())).await;
  let inner = inner.trim_start_matches("http://").to_string();
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let addr = listener.local_addr().unwrap();
  tokio::spawn(async move {
    loop {
      let Ok((mut outer, _)) = listener.accept().await else { return };
      let cut = {
        let mut w = world.lock().unwrap();
        if w.agency_refusing > 0 {
          w.agency_refusing -= 1;
          None
        } else {
          Some(w.agency_cut.subscribe())
        }
      };
      let Some(mut cut) = cut else { continue };
      let inner = inner.clone();
      tokio::spawn(async move {
        let Ok(mut agency) = tokio::net::TcpStream::connect(&inner).await else { return };
        tokio::select! {
          _ = tokio::io::copy_bidirectional(&mut outer, &mut agency) => {}
          _ = cut.changed() => {}
        }
      });
    }
  });
  format!("http://{addr}")
}

pub fn agency(world: Shared) -> Router {
  Router::new()
    .route("/slot-requests", post(agency_slot).delete(agency_owner_release))
    .route("/slot-requests/{token}", axum::routing::patch(agency_slot_move))
    .route("/sessions", post(agency_session))
    .route("/sessions/{session}", delete(agency_session_end).get(agency_session_state))
    .route("/roles", get(agency_roles))
    .route("/roles/{name}", get(agency_role))
    .route("/launch-room", get(agency_launch_room))
    .route("/repositories/{name}", get(agency_repository))
    .route("/translation-runs", post(agency_translation))
    .route("/sessions/{session}/messages", post(agency_turn))
    .route("/sessions/{session}/output", get(agency_session_output))
    .route("/sessions/{session}/interrupt", post(agency_interrupt))
    .layer(axum::middleware::from_fn_with_state(world.clone(), agency_gate))
    .with_state(world)
}
