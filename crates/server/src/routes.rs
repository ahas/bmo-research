//! The routes `docs/api.md` states.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use bmo_app_attach::OwnerRead;
use bmo_research_client::*;
use serde::de::DeserializeOwned;

use crate::App;
use crate::branches::Refusal as Branching;
use crate::document;
use crate::mindmap;
use crate::relations::{self, EDITOR, Object, VIEWER};
use crate::runner::Refused as Launch;
use crate::sources::{LinkPattern, SourceKind, Strategy, address_key};
use crate::store::{Asked, Refusal, item_shape};

type Shared = State<Arc<App>>;
type Queries = Query<BTreeMap<String, String>>;
/// The answer refusing a call, boxed so the results carrying it stay small.
pub(crate) type Refused = Box<Response>;

pub fn router(app: Arc<App>) -> Router {
  let face = crate::console::face(&app);
  let routes = Router::new()
    .route("/health", get(health))
    .route("/room-holdings/{room}", get(room_holding))
    .route("/state", get(get_state).patch(patch_state))
    .route("/categories", get(list_categories).post(create_category))
    .route(
      "/categories/{categoryName}",
      get(get_category).patch(patch_category).delete(delete_category),
    )
    .route("/categories/{categoryName}/recipients", get(list_recipients).post(create_recipient))
    .route("/categories/{categoryName}/recipients/{recipientId}", delete(delete_recipient))
    .route("/sources", get(list_sources).post(create_source))
    .route("/sources/{sourceId}", get(get_source).patch(patch_source).delete(delete_source))
    .route("/queue", get(list_queue).post(create_ask))
    .route("/queue/{itemId}", get(get_item).patch(patch_item))
    .route("/runs", get(list_runs))
    .route("/runs/{id}", get(get_run))
    .route("/stack", get(list_stack).post(create_stack_row))
    .route("/stack/{id}", delete(delete_stack_row))
    .route("/facts", get(list_facts))
    .route("/research-runs", post(create_research_run))
    .route("/research-runs/{runId}", get(get_research_run))
    .route("/research-runs/{runId}/stop", post(stop_research_run))
    .route("/research-runs/{runId}/log-lines", get(get_research_log))
    .route("/research-runs/{runId}/map", get(get_research_map))
    .route("/branches", post(create_branch))
    .route("/research-settings", get(get_research_settings).put(put_research_settings))
    .route("/presets", get(list_presets))
    .route("/presets/{name}", get(get_preset).put(put_preset).delete(delete_preset))
    .route(
      "/owned-presets/{owner}",
      get(list_owned_presets).patch(change_owned_presets).delete(delete_owned_presets),
    )
    .route("/owned-presets/{owner}/research-runs", post(create_owned_research_run))
    .route(
      "/owned-presets/{owner}/{name}",
      get(get_owned_preset).put(put_owned_preset).delete(delete_owned_preset),
    )
    .merge(crate::removal::routes())
    .fallback(no_route)
    .layer(axum::middleware::from_fn_with_state(app.clone(), auth))
    .with_state(app);
  // The face guards itself, so it stands outside the door of the routes.
  match face {
    Ok(face) => routes.merge(face.router()),
    Err(why) => {
      eprintln!("bmo-research: the console face is not served: {why}");
      routes
    }
  }
}

/// Every route takes the daemon's own token, or a unit's key the account service holds the call's relation for;
/// a person's call on an owner's presets is judged on the owner record too, which the route is handed.
async fn auth(
  State(app): Shared,
  mut req: axum::extract::Request,
  next: axum::middleware::Next,
) -> Response {
  let bearer = req
    .headers()
    .get(axum::http::header::AUTHORIZATION)
    .and_then(|v| v.to_str().ok())
    .and_then(|v| v.strip_prefix("Bearer "))
    .filter(|t| !t.is_empty());
  let Some(bearer) = bearer else {
    return failure(StatusCode::UNAUTHORIZED, "unauthorized", "the call carries no bearer");
  };
  let key = (app.token.is_empty() || bearer != app.token).then_some(bearer);
  let (method, path) = (req.method(), req.uri().path());
  if crate::callers::from_screen(req.headers()) && !crate::callers::screen_route(method, path) {
    return failure(StatusCode::FORBIDDEN, "forbidden", "no screen calls this route");
  }
  let judged = if path.starts_with("/owned-presets/") {
    crate::callers::presets(&app, key, method, path, req.headers()).await
  } else if let Some(key) = key {
    crate::callers::admit(&app, key, method, path, req.headers()).await.map(|()| None)
  } else {
    crate::callers::under_token(path, req.headers()).map(|()| None)
  };
  match judged {
    Ok(Some(record)) => {
      req.extensions_mut().insert(record);
    }
    Ok(None) => {}
    Err(refused) => return *refused,
  }
  next.run(req).await
}

pub fn failure(status: StatusCode, code: &str, error: impl Into<String>) -> Response {
  (
    status,
    Json(Failure {
      code: code.into(),
      error: error.into(),
    }),
  )
    .into_response()
}

/// The owner a call's `Owner-Key` or `Owner-Unit` names (`docs/api.md`, 「The wire format」): none where it
/// names neither; refused where it names both, or one that is no positive whole number.
pub(crate) fn owner(headers: &HeaderMap) -> Result<Option<Owner>, String> {
  let named = |name: &str| match headers.get(name) {
    None => Ok(None),
    Some(value) => value.to_str().map(Some).map_err(|_| format!("{name} is not readable text")),
  };
  Owner::named(named(OWNER_KEY)?, named(OWNER_UNIT)?)
}

/// The owner a call names, or the answer refusing a call whose owner headers do not read.
fn caller(headers: &HeaderMap) -> Result<Option<Owner>, Refused> {
  owner(headers).map_err(|why| bad(why).into())
}

/// The owner a call that makes something names, or the answer refusing it: a call naming no owner owns
/// nothing, so it makes nothing.
fn maker(headers: &HeaderMap) -> Result<Owner, Refused> {
  caller(headers)?.ok_or_else(|| {
    failure(
      StatusCode::FORBIDDEN,
      "forbidden",
      "a call naming no owner owns nothing, so it makes nothing",
    )
    .into()
  })
}

fn unchecked(why: impl Into<String>) -> Response {
  failure(StatusCode::BAD_GATEWAY, "upstream-failed", why)
}

/// Whether the caller may do an act needing `relation` on `object`, as the account service answers it
/// (`docs/design.md`, 「Who reaches what」): what the caller does not view is answered as one that does not
/// stand, what it views and may not change as forbidden, and an unanswered check allows nothing.
async fn reach(
  app: &App,
  caller: Option<Owner>,
  relation: &'static str,
  object: Object,
  what: &str,
) -> Result<(), Refused> {
  let mut asked = vec![(VIEWER, object.clone())];
  if relation != VIEWER {
    asked.push((relation, object));
  }
  let held = relations::holds_each(app, caller, &asked).await.map_err(unchecked)?;
  if !held.first().copied().unwrap_or(false) {
    return Err(failure(StatusCode::NOT_FOUND, "not-found", format!("no {what}")).into());
  }
  if !held.iter().all(|held| *held) {
    return Err(
      failure(
        StatusCode::FORBIDDEN,
        "forbidden",
        format!("the caller views {what} and does not hold the {relation} relation changing it asks"),
      )
      .into(),
    );
  }
  Ok(())
}

/// The members of `all` the caller views, each through the object it is reached by; a member reached by none
/// is nobody's.
async fn viewed<T>(
  app: &App,
  caller: Option<Owner>,
  all: Vec<T>,
  object: impl Fn(&T) -> Option<Object>,
) -> Result<Vec<T>, Refused> {
  let objects: Vec<Option<Object>> = all.iter().map(&object).collect();
  let asked: Vec<Object> = objects.iter().flatten().cloned().collect();
  let held = relations::holds(app, caller, VIEWER, &asked).await.map_err(unchecked)?;
  let mut held = held.into_iter();
  Ok(
    all
      .into_iter()
      .zip(objects)
      .filter_map(|(member, object)| match object {
        Some(_) => held.next().unwrap_or(false).then_some(member),
        None => None,
      })
      .collect(),
  )
}

/// A page of the members the caller views: the store's pages read on from `cursor`, each checked, until
/// `limit` of them are kept or the store holds no more. The next page goes on from the last member answered.
async fn viewed_page<T: serde::Serialize>(
  app: &App,
  caller: Option<Owner>,
  limit: i64,
  mut cursor: Option<i64>,
  fetch: impl Fn(Option<i64>) -> Result<Page<T>, String>,
  id: impl Fn(&T) -> i64,
  object: impl Fn(&T) -> Option<Object>,
) -> Response {
  let mut kept = Vec::new();
  let mut more = false;
  while caller.is_some() {
    let read = match fetch(cursor) {
      Ok(read) => read,
      Err(why) => return failed(why),
    };
    let Some(last) = read.items.last() else {
      break;
    };
    cursor = Some(id(last));
    match viewed(app, caller, read.items, &object).await {
      Ok(members) => kept.extend(members),
      Err(answer) => return *answer,
    }
    if kept.len() as i64 >= limit {
      more = kept.len() as i64 > limit || read.more;
      kept.truncate(limit as usize);
      break;
    }
    if !read.more {
      break;
    }
  }
  Json(Page { items: kept, more }).into_response()
}

/// The names of the categories the caller holds `relation` on.
async fn categories_held(app: &App, caller: Option<Owner>, relation: &str) -> Result<Vec<String>, Refused> {
  let names: Vec<String> = app.store.categories().map_err(failed)?.into_iter().map(|c| c.name).collect();
  let objects: Vec<Object> = names.iter().cloned().map(Object::Category).collect();
  let held = relations::holds(app, caller, relation, &objects).await.map_err(unchecked)?;
  Ok(names.into_iter().zip(held).filter_map(|(name, held)| held.then_some(name)).collect())
}

fn bad(why: impl Into<String>) -> Response {
  failure(StatusCode::BAD_REQUEST, "bad-request", why)
}

fn failed(why: impl Into<String>) -> Response {
  failure(StatusCode::INTERNAL_SERVER_ERROR, "failed", why)
}

fn refused(refusal: Refusal) -> Response {
  match refusal {
    Refusal::NotFound(why) => failure(StatusCode::NOT_FOUND, "not-found", why),
    Refusal::Conflict(why) => failure(StatusCode::CONFLICT, "conflict", why),
    Refusal::Failed(why) => failed(why),
  }
}

fn answered<T: serde::Serialize>(result: Result<T, Refusal>, status: StatusCode) -> Response {
  match result {
    Ok(member) => (status, Json(member)).into_response(),
    Err(refusal) => refused(refusal),
  }
}

fn listed<T: serde::Serialize>(result: Result<Page<T>, String>) -> Response {
  match result {
    Ok(page) => Json(page).into_response(),
    Err(why) => failed(why),
  }
}

/// A body read as the route's request type, or the sentence saying what is wrong with it.
fn body<T: DeserializeOwned>(bytes: &Bytes) -> Result<T, String> {
  serde_json::from_slice(bytes).map_err(|e| format!("the body does not read: {e}"))
}

fn number(word: &str, what: &str) -> Result<i64, String> {
  word.parse().map_err(|_| format!("{what} {word} is not a number"))
}

fn query_number(q: &BTreeMap<String, String>, key: &str) -> Result<Option<i64>, String> {
  q.get(key).map(|v| number(v, key)).transpose()
}

fn limit(q: &BTreeMap<String, String>) -> Result<i64, String> {
  Ok(query_number(q, "limit")?.unwrap_or(50).clamp(1, 200))
}

async fn no_route() -> Response {
  failure(StatusCode::NOT_FOUND, "no-route", "no route answers this method and path")
}

async fn health() -> Response {
  Json(Health {
    ready: true,
    reason: None,
    version: crate::VERSION.into(),
  })
  .into_response()
}

// state

async fn get_state(State(app): Shared, headers: HeaderMap) -> Response {
  let caller = match caller(&headers) {
    Ok(c) => c,
    Err(answer) => return *answer,
  };
  state_of(&app, caller).await
}

/// The state of the categories the caller views, with the holds on their roads.
async fn state_of(app: &App, caller: Option<Owner>) -> Response {
  let named = match categories_held(app, caller, VIEWER).await {
    Ok(named) => named,
    Err(answer) => return *answer,
  };
  match app.store.daemon_state(&named) {
    Ok(mut state) => {
      state.holds = crate::engine::holds(app)
        .into_iter()
        .filter_map(|mut hold| {
          hold.category_names.retain(|name| named.contains(name));
          (!hold.category_names.is_empty()).then_some(hold)
        })
        .collect();
      Json(state).into_response()
    }
    Err(why) => failed(why),
  }
}

async fn patch_state(State(app): Shared, headers: HeaderMap, bytes: Bytes) -> Response {
  let (change, caller) = match (body::<StateChange>(&bytes), caller(&headers)) {
    (Ok(c), Ok(o)) => (c, o),
    (Err(r), _) => return bad(r),
    (_, Err(answer)) => return *answer,
  };
  let named = match &change.category_name {
    Some(name) => {
      let what = format!("category {name}");
      if let Err(answer) = reach(&app, caller, EDITOR, Object::Category(name.clone()), &what).await {
        return *answer;
      }
      vec![name.clone()]
    }
    None => match categories_held(&app, caller, EDITOR).await {
      Ok(named) => named,
      Err(answer) => return *answer,
    },
  };
  if let Err(refusal) = app.store.set_running(&named, change.state) {
    return refused(refusal);
  }
  app.places.wake();
  state_of(&app, caller).await
}

// categories

fn valid_name(name: &str) -> bool {
  let mut chars = name.chars();
  name.len() <= 32
    && chars.next().is_some_and(|c| c.is_ascii_lowercase())
    && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

async fn list_categories(State(app): Shared, headers: HeaderMap) -> Response {
  let (caller, all) = match (caller(&headers), app.store.categories()) {
    (Ok(c), Ok(all)) => (c, all),
    (Err(answer), _) => return *answer,
    (_, Err(why)) => return failed(why),
  };
  match viewed(&app, caller, all, |c: &Category| Some(Object::Category(c.name.clone()))).await {
    Ok(items) => Json(Page { items, more: false }).into_response(),
    Err(answer) => *answer,
  }
}

async fn create_category(State(app): Shared, headers: HeaderMap, bytes: Bytes) -> Response {
  let (new, owner) = match (body::<NewCategory>(&bytes), maker(&headers)) {
    (Ok(c), Ok(o)) => (c, o),
    (Err(r), _) => return bad(r),
    (_, Err(answer)) => return *answer,
  };
  if !valid_name(&new.name) {
    return bad(
      "a category's name is a lower-case letter, then lower-case letters, digits and -, at most 32",
    );
  }
  if new.purpose.trim().is_empty() {
    return bad("a category needs a purpose");
  }
  if [new.cadence_minutes, new.gather_minutes].into_iter().flatten().any(|n| n < 1) {
    return bad("a category's numbers are 1 or more");
  }
  if new.gather_minutes.is_some() && !new.shape.gathers() {
    return bad("only a brief or a topic category gathers");
  }
  let topic = new.shape == CategoryShape::Topic;
  if !topic && crate::callers::from_screen(&headers) {
    return failure(StatusCode::FORBIDDEN, "forbidden", "a screen registers topics alone");
  }
  if topic && new.instruction.as_deref().is_none_or(|instruction| instruction.trim().is_empty()) {
    return bad("a topic category needs its instruction: what to look for and how to report it");
  }
  if !topic && (new.instruction.is_some() || new.calendar.is_some()) {
    return bad("only a topic category takes an instruction or a calendar");
  }
  if let Some(why) = new.calendar.as_ref().and_then(calendar_fault) {
    return bad(why);
  }
  if let Some(answer) = unknown_preset(&app, new.preset.as_deref()) {
    return answer;
  }
  let category = match app.store.add_category(&new, owner) {
    Ok(c) => c,
    Err(refusal) => return refused(refusal),
  };
  let object = Object::Category(category.name.clone());
  let take_back = || app.store.remove_category(&category.name);
  let named = format!("category {}", category.name);
  if let Err(answer) = owned(&app, owner, &object, "category", &named, take_back).await {
    return *answer;
  }
  crate::dive::first_recipient(&app, &category.name, owner).await;
  (StatusCode::CREATED, Json(category)).into_response()
}

// The owner written over a row just added and the row marked as related; a row its owner cannot reach is taken
// back.
async fn owned(
  app: &App,
  owner: Owner,
  object: &Object,
  kind: &str,
  named: &str,
  take_back: impl FnOnce() -> Result<(), Refusal>,
) -> Result<(), Box<Response>> {
  if let Err(why) = relations::give(app, owner, object).await {
    if let Err(refusal) = take_back() {
      eprintln!("bmo-research: {named} was not taken back: {refusal:?}");
    }
    return Err(Box::new(unchecked(format!(
      "the account service did not write the {kind}'s owner: {why}"
    ))));
  }
  if let Err(why) = app.store.mark_related(object) {
    eprintln!("bmo-research: the store: {why}");
  }
  Ok(())
}

// The owner's relation on a row about to be removed taken away, where the row names an owner.
async fn disowned(
  app: &App,
  owner: Result<Option<Owner>, Refusal>,
  object: &Object,
  kind: &str,
) -> Result<(), Box<Response>> {
  let Some(owner) = owner.map_err(|refusal| Box::new(refused(refusal)))? else {
    return Ok(());
  };
  relations::take_back(app, owner, object).await.map_err(|why| {
    Box::new(unchecked(format!("the account service did not remove the {kind}'s owner: {why}")))
  })
}

// Why a calendar a topic names does not stand, or none where it does.
fn calendar_fault(calendar: &CalendarTarget) -> Option<&'static str> {
  if !["mine", "organization"].contains(&calendar.realm.as_str()) {
    return Some("a calendar's realm is mine or organization");
  }
  calendar.calendar_id.trim().is_empty().then_some("a calendar names its calendarId")
}

// A screen changes and removes topics alone: to it, a category of another shape does not stand.
fn hidden_from_screen(app: &App, headers: &HeaderMap, name: &str) -> Option<Response> {
  let other = app.store.category(name).is_ok_and(|category| category.shape != CategoryShape::Topic);
  (other && crate::callers::from_screen(headers))
    .then(|| failure(StatusCode::NOT_FOUND, "not-found", format!("no topic {name}")))
}

// The answer refusing a category that names a preset which does not stand; an empty name names none.
fn unknown_preset(app: &App, name: Option<&str>) -> Option<Response> {
  let name = name.filter(|name| !name.is_empty())?;
  match app.store.preset(name) {
    Ok(_) => None,
    Err(Refusal::NotFound(why)) => Some(bad(why)),
    Err(refusal) => Some(refused(refusal)),
  }
}

/// The category the caller holds `relation` on, or the answer refusing the call.
async fn category_reached(
  app: &App,
  headers: &HeaderMap,
  relation: &'static str,
  name: &str,
) -> Result<Option<Owner>, Refused> {
  let caller = caller(headers)?;
  reach(app, caller, relation, Object::Category(name.to_owned()), &format!("category {name}")).await?;
  Ok(caller)
}

async fn get_category(State(app): Shared, headers: HeaderMap, Path(name): Path<String>) -> Response {
  if let Err(answer) = category_reached(&app, &headers, VIEWER, &name).await {
    return *answer;
  }
  answered(app.store.category(&name), StatusCode::OK)
}

async fn patch_category(
  State(app): Shared,
  headers: HeaderMap,
  Path(name): Path<String>,
  bytes: Bytes,
) -> Response {
  let change: CategoryChange = match body(&bytes) {
    Ok(c) => c,
    Err(r) => return bad(r),
  };
  if let Err(answer) = category_reached(&app, &headers, EDITOR, &name).await {
    return *answer;
  }
  if let Some(answer) = hidden_from_screen(&app, &headers, &name) {
    return answer;
  }
  if [change.cadence_minutes, change.gather_minutes].into_iter().flatten().any(|n| n < 1) {
    return bad("a category's numbers are 1 or more");
  }
  if let Ok(category) = app.store.category(&name) {
    if change.gather_minutes.is_some() && !category.shape.gathers() {
      return bad("only a brief or a topic category gathers");
    }
    if category.shape != CategoryShape::Topic && (change.instruction.is_some() || change.calendar.is_some())
    {
      return bad("only a topic category takes an instruction or a calendar");
    }
  }
  if change.instruction.as_deref().is_some_and(|instruction| instruction.trim().is_empty()) {
    return bad("a topic's instruction is never emptied");
  }
  if let Some(why) =
    change.calendar.as_ref().and_then(|calendar| calendar.as_ref()).and_then(calendar_fault)
  {
    return bad(why);
  }
  if let Some(answer) = unknown_preset(&app, change.preset.as_deref()) {
    return answer;
  }
  let changed = app.store.change_category(&name, &change);
  app.places.wake();
  answered(changed, StatusCode::OK)
}

async fn delete_category(State(app): Shared, headers: HeaderMap, Path(name): Path<String>) -> Response {
  if let Err(answer) = category_reached(&app, &headers, EDITOR, &name).await {
    return *answer;
  }
  if let Some(answer) = hidden_from_screen(&app, &headers, &name) {
    return answer;
  }
  if let Err(refusal) = app.store.removable_category(&name) {
    return refused(refusal);
  }
  let owner = app.store.category_owner(&name);
  if let Err(answer) = disowned(&app, owner, &Object::Category(name.clone()), "category").await {
    return *answer;
  }
  match app.store.remove_category(&name) {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(refusal) => refused(refusal),
  }
}

// recipients

async fn list_recipients(State(app): Shared, headers: HeaderMap, Path(name): Path<String>) -> Response {
  if let Err(answer) = category_reached(&app, &headers, VIEWER, &name).await {
    return *answer;
  }
  listed(app.store.recipients(&name).map(|items| Page { items, more: false }))
}

async fn create_recipient(
  State(app): Shared,
  headers: HeaderMap,
  Path(name): Path<String>,
  bytes: Bytes,
) -> Response {
  let new: NewRecipient = match body(&bytes) {
    Ok(r) => r,
    Err(r) => return bad(r),
  };
  if let Err(answer) = category_reached(&app, &headers, EDITOR, &name).await {
    return *answer;
  }
  let agent = new.agent_name.as_deref().map(str::trim).filter(|a| !a.is_empty());
  let added = match (new.kind, new.room_id, agent) {
    (RecipientKind::Room, Some(room), None) => {
      app.store.add_recipient(&name, RecipientKind::Room, Some(room), None, "added")
    }
    (RecipientKind::Agent, None, Some(agent)) => {
      app.store.add_recipient(&name, RecipientKind::Agent, None, Some(agent), "added")
    }
    _ => return bad("a room names its roomId alone, an agent its agentName alone"),
  };
  answered(added, StatusCode::CREATED)
}

async fn delete_recipient(
  State(app): Shared,
  headers: HeaderMap,
  Path((name, id)): Path<(String, String)>,
) -> Response {
  let id = match number(&id, "recipient") {
    Ok(i) => i,
    Err(r) => return bad(r),
  };
  if let Err(answer) = category_reached(&app, &headers, EDITOR, &name).await {
    return *answer;
  }
  match app.store.remove_recipient(&name, id) {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(refusal) => refused(refusal),
  }
}

// sources

async fn list_sources(State(app): Shared, headers: HeaderMap, Query(q): Queries) -> Response {
  let (after, limit) = match (query_number(&q, "after"), limit(&q)) {
    (Ok(a), Ok(l)) => (a, l),
    (Err(r), _) | (_, Err(r)) => return bad(r),
  };
  let caller = match caller(&headers) {
    Ok(c) => c,
    Err(answer) => return *answer,
  };
  let named = match q.get("categoryName") {
    Some(name) => {
      match reach(&app, caller, VIEWER, Object::Category(name.clone()), &format!("category {name}")).await {
        Ok(()) => vec![name.clone()],
        Err(answer) => return *answer,
      }
    }
    None => match categories_held(&app, caller, VIEWER).await {
      Ok(named) => named,
      Err(answer) => return *answer,
    },
  };
  listed(app.store.sources_in(&named, after, limit))
}

/// The source the caller holds `relation` on, through its category, or the answer refusing the call.
async fn source_reached(
  app: &App,
  headers: &HeaderMap,
  relation: &'static str,
  id: i64,
) -> Result<(), Refused> {
  let caller = caller(headers)?;
  let source = app.store.source(id).map_err(refused)?;
  reach(app, caller, relation, Object::Category(source.category_name), &format!("source {id}")).await
}

async fn create_source(State(app): Shared, headers: HeaderMap, bytes: Bytes) -> Response {
  let mut new: NewSource = match body(&bytes) {
    Ok(s) => s,
    Err(r) => return bad(r),
  };
  if let Err(answer) = category_reached(&app, &headers, EDITOR, &new.category_name).await {
    return *answer;
  }
  let Some(kind) = SourceKind::parse(&new.kind) else {
    let kinds: Vec<&str> = SourceKind::ALL.iter().map(|k| k.as_str()).collect();
    return bad(format!("{} is no source kind; the kinds are {}", new.kind, kinds.join(", ")));
  };
  if kind.takes_query() && new.query.as_deref().is_none_or(|q| q.trim().is_empty()) {
    return bad(format!("a {} source needs a query", new.kind));
  }
  match page_fields(kind, new.pattern.as_deref().or(Some("")), new.strategy.as_deref()) {
    Ok((pattern, strategy)) => {
      new.pattern = pattern;
      new.strategy =
        strategy.or_else(|| (kind == SourceKind::Page).then(|| Strategy::Direct.as_str().into()));
    }
    Err(r) => return bad(r),
  }
  if [new.every_minutes, new.limit].into_iter().flatten().any(|n| n < 1) {
    return bad("a source's numbers are 1 or more");
  }
  let address = match new
    .address
    .clone()
    .filter(|a| !a.trim().is_empty())
    .or(kind.default_address().map(String::from))
  {
    Some(a) => a,
    None => return bad(format!("a {} source needs an address", new.kind)),
  };
  answered(
    app.store.add_source(&new, &address, new.limit.unwrap_or(app.settings.source_limit)),
    StatusCode::CREATED,
  )
}

async fn get_source(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  let id = match number(&id, "source") {
    Ok(id) => id,
    Err(r) => return bad(r),
  };
  if let Err(answer) = source_reached(&app, &headers, VIEWER, id).await {
    return *answer;
  }
  answered(app.store.source(id), StatusCode::OK)
}

async fn patch_source(
  State(app): Shared,
  headers: HeaderMap,
  Path(id): Path<String>,
  bytes: Bytes,
) -> Response {
  let (id, change) = match (number(&id, "source"), body::<SourceChange>(&bytes)) {
    (Ok(i), Ok(c)) => (i, c),
    (Err(r), _) | (_, Err(r)) => return bad(r),
  };
  if let Err(answer) = source_reached(&app, &headers, EDITOR, id).await {
    return *answer;
  }
  if [change.every_minutes, change.limit].into_iter().flatten().any(|n| n < 1) {
    return bad("a source's numbers are 1 or more");
  }
  let mut change = change;
  if change.pattern.is_some() || change.strategy.is_some() {
    let kind = match app.store.source(id) {
      Ok(source) => SourceKind::parse(&source.kind),
      Err(refusal) => return refused(refusal),
    };
    match kind.map(|kind| page_fields(kind, change.pattern.as_deref(), change.strategy.as_deref())) {
      Some(Ok((pattern, strategy))) => (change.pattern, change.strategy) = (pattern, strategy),
      Some(Err(r)) => return bad(r),
      None => return bad("a pattern and a strategy are given to a page source alone"),
    }
  }
  answered(app.store.change_source(id, &change), StatusCode::OK)
}

/// A `page` source's pattern and strategy as they are kept, a pattern of none where none is named; for
/// another kind, both refused where either is named.
fn page_fields(
  kind: SourceKind,
  pattern: Option<&str>,
  strategy: Option<&str>,
) -> Result<(Option<String>, Option<String>), String> {
  if kind != SourceKind::Page {
    return match (pattern.filter(|p| !p.is_empty()), strategy) {
      (None, None) => Ok((None, None)),
      _ => Err(format!("a {} source takes no pattern and no strategy", kind.as_str())),
    };
  }
  let pattern = match pattern {
    Some(pattern) => Some(LinkPattern::parse(pattern)?.as_str().to_string()),
    None => None,
  };
  let strategy = match strategy {
    Some(word) => Some(
      Strategy::parse(word.trim())
        .ok_or_else(|| format!("{word} is no strategy; the strategies are direct and browser"))?
        .as_str()
        .to_string(),
    ),
    None => None,
  };
  Ok((pattern, strategy))
}

async fn delete_source(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  let id = match number(&id, "source") {
    Ok(i) => i,
    Err(r) => return bad(r),
  };
  if let Err(answer) = source_reached(&app, &headers, EDITOR, id).await {
    return *answer;
  }
  match app.store.remove_source(id) {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(refusal) => refused(refusal),
  }
}

// queue

async fn list_queue(State(app): Shared, headers: HeaderMap, Query(q): Queries) -> Response {
  let (after, limit) = match (query_number(&q, "after"), limit(&q)) {
    (Ok(a), Ok(l)) => (a, l),
    (Err(r), _) | (_, Err(r)) => return bad(r),
  };
  let mut states = Vec::new();
  for word in q
    .get("state")
    .map(String::as_str)
    .unwrap_or_default()
    .split(',')
    .filter(|w| !w.is_empty())
  {
    match ItemState::parse(word.trim()) {
      Some(state) => states.push(state),
      None => return bad(format!("{word} is no item state")),
    }
  }
  let caller = match caller(&headers) {
    Ok(c) => c,
    Err(answer) => return *answer,
  };
  let category = q.get("categoryName").map(String::as_str);
  viewed_page(
    &app,
    caller,
    limit,
    after,
    |after| app.store.queue(category, &states, after, limit),
    |item: &Item| item.id,
    |item: &Item| Some(Object::Item(item.id)),
  )
  .await
}

async fn create_ask(State(app): Shared, headers: HeaderMap, bytes: Bytes) -> Response {
  let (ask, owner) = match (body::<Ask>(&bytes), maker(&headers)) {
    (Ok(a), Ok(o)) => (a, o),
    (Err(r), _) => return bad(r),
    (_, Err(answer)) => return *answer,
  };
  let (name, address) = (ask.name.trim(), ask.address.trim());
  if name.is_empty() || address.is_empty() {
    return bad("an ask names the thing and its maker's address");
  }
  let named = ask.category_name.as_deref().unwrap_or("it");
  let what = format!("category {named}");
  if let Err(answer) = reach(&app, Some(owner), VIEWER, Object::Category(named.to_owned()), &what).await {
    return *answer;
  }
  let category = match app.store.category(named) {
    Ok(c) => c,
    Err(refusal) => return refused(refusal),
  };
  let shape = match (category.shape, ask.shape) {
    (CategoryShape::ManualOrInvestigation, Some(shape @ (Shape::Manual | Shape::Investigation))) => shape,
    (_, Some(shape)) => {
      return bad(format!("category {} does not take the shape {}", category.name, shape.as_str()));
    }
    (shape, None) => item_shape(shape, None),
  };
  let parent = match (ask.follows_item_id, ask.follows_document_id) {
    (None, None) => None,
    (item, document) => match follows(&app, owner, item, document).await {
      Ok(parent) => Some(parent),
      Err(answer) => return *answer,
    },
  };
  let asked = Asked {
    because: ask.because.as_deref().map(str::trim).filter(|b| !b.is_empty()).map(str::to_owned),
    parent,
    owner: Some(owner),
  };
  let made = app.store.ask_from(&category.name, &address_key(address), name, address, shape, &asked);
  if let Ok(item) = &made {
    relations::own(&app, Some(owner), &Object::Item(item.id)).await;
  }
  app.places.wake();
  answered(made, StatusCode::CREATED)
}

/// The earlier work a follow-up names, where its asker views it: the item named, else the item or research
/// run that filed the document named; a document neither filed is carried by its number alone.
async fn follows(
  app: &App,
  owner: Owner,
  item: Option<i64>,
  document: Option<i64>,
) -> Result<crate::store::Parent, Refused> {
  if let Some(item) = item {
    reach(app, Some(owner), VIEWER, Object::Item(item), &format!("item {item}")).await?;
  }
  let (parent, filer) = app.store.parent(item, document).map_err(refused)?;
  if let (Some(item), Some(document)) = (item, document)
    && parent.document_id != Some(document)
  {
    return Err(bad(format!("item {item} filed no document {document}")).into());
  }
  if let (None, Some(filer), Some(document)) = (item, filer, document) {
    reach(app, Some(owner), VIEWER, filer, &format!("document {document}")).await?;
  }
  Ok(parent)
}

async fn get_item(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  let id = match number(&id, "item") {
    Ok(id) => id,
    Err(r) => return bad(r),
  };
  let caller = match caller(&headers) {
    Ok(c) => c,
    Err(answer) => return *answer,
  };
  if let Err(answer) = reach(&app, caller, VIEWER, Object::Item(id), &format!("item {id}")).await {
    return *answer;
  }
  answered(app.store.item(id), StatusCode::OK)
}

async fn patch_item(
  State(app): Shared,
  headers: HeaderMap,
  Path(id): Path<String>,
  bytes: Bytes,
) -> Response {
  let (id, change) = match (number(&id, "item"), body::<ItemChange>(&bytes)) {
    (Ok(i), Ok(c)) => (i, c),
    (Err(r), _) | (_, Err(r)) => return bad(r),
  };
  let caller = match caller(&headers) {
    Ok(c) => c,
    Err(answer) => return *answer,
  };
  if let Err(answer) = reach(&app, caller, EDITOR, Object::Item(id), &format!("item {id}")).await {
    return *answer;
  }
  let answer = match (change.state, change.front) {
    (Some(ItemState::Dismissed), None) => answered(app.store.dismiss(id), StatusCode::OK),
    (Some(ItemState::Taken), None) => match change.job_item_id {
      Some(job) => answered(app.store.take(id, job), StatusCode::OK),
      None => bad("taken names the jobItemId the chat agent filed"),
    },
    (Some(ItemState::Waiting), None) => answered(app.store.ask_again(id), StatusCode::OK),
    (Some(state), None) => match app.store.item(id) {
      Ok(_) => {
        failure(StatusCode::CONFLICT, "conflict", format!("an item is not moved to {}", state.as_str()))
      }
      Err(refusal) => refused(refusal),
    },
    (None, Some(true)) => answered(app.store.front(id), StatusCode::OK),
    _ => bad("a change names a state, dismissed, taken or waiting, or front"),
  };
  app.places.wake();
  answer
}

// runs

async fn list_runs(State(app): Shared, headers: HeaderMap, Query(q): Queries) -> Response {
  let (item, before, limit) = match (query_number(&q, "itemId"), query_number(&q, "before"), limit(&q)) {
    (Ok(i), Ok(b), Ok(l)) => (i, b, l),
    (Err(r), _, _) | (_, Err(r), _) | (_, _, Err(r)) => return bad(r),
  };
  let caller = match caller(&headers) {
    Ok(c) => c,
    Err(answer) => return *answer,
  };
  let category = q.get("categoryName").map(String::as_str);
  viewed_page(
    &app,
    caller,
    limit,
    before,
    |before| app.store.runs(item, category, before, limit),
    |run: &Run| run.id,
    |run: &Run| Some(Object::Item(run.item_id)),
  )
  .await
}

async fn get_run(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  let id = match number(&id, "run") {
    Ok(id) => id,
    Err(r) => return bad(r),
  };
  let (caller, run) = match (caller(&headers), app.store.run(id)) {
    (Ok(c), Ok(run)) => (c, run),
    (Err(answer), _) => return *answer,
    (_, Err(refusal)) => return refused(refusal),
  };
  if let Err(answer) = reach(&app, caller, VIEWER, Object::Item(run.item_id), &format!("run {id}")).await {
    return *answer;
  }
  Json(run).into_response()
}

// rooms

async fn room_holding(State(app): Shared, Path(room): Path<String>) -> Response {
  let room = match number(&room, "room") {
    Ok(room) => room,
    Err(r) => return bad(r),
  };
  match app.store.room_held(room) {
    Ok(rows) => Json(RoomHeld { rows }).into_response(),
    Err(why) => failure(StatusCode::INTERNAL_SERVER_ERROR, "failed", why),
  }
}

// stack

async fn list_stack(State(app): Shared, headers: HeaderMap) -> Response {
  let (caller, all) = match (caller(&headers), app.store.stack()) {
    (Ok(c), Ok(all)) => (c, all),
    (Err(answer), _) => return *answer,
    (_, Err(why)) => return failed(why),
  };
  match viewed(&app, caller, all, |row: &StackRow| Some(Object::Stack(row.id))).await {
    Ok(items) => Json(Page { items, more: false }).into_response(),
    Err(answer) => *answer,
  }
}

async fn create_stack_row(State(app): Shared, headers: HeaderMap, bytes: Bytes) -> Response {
  let (row, owner) = match (body::<NewStackRow>(&bytes), maker(&headers)) {
    (Ok(r), Ok(o)) => (r, o),
    (Err(r), _) => return bad(r),
    (_, Err(answer)) => return *answer,
  };
  let named = |v: &Option<String>| v.as_deref().is_some_and(|v| !v.trim().is_empty());
  if row.component.trim().is_empty() || !(named(&row.place) || named(&row.repository)) {
    return bad("a stack row names its component and a place or a repository");
  }
  let added = match app.store.add_stack_row(&row, owner) {
    Ok(added) => added,
    Err(refusal) => return refused(refusal),
  };
  let object = Object::Stack(added.id);
  let take_back = || app.store.remove_stack_row(added.id);
  let named = format!("stack row {}", added.id);
  if let Err(answer) = owned(&app, owner, &object, "stack row", &named, take_back).await {
    return *answer;
  }
  (StatusCode::CREATED, Json(added)).into_response()
}

async fn delete_stack_row(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  let id = match number(&id, "stack row") {
    Ok(i) => i,
    Err(r) => return bad(r),
  };
  let caller = match caller(&headers) {
    Ok(c) => c,
    Err(answer) => return *answer,
  };
  if let Err(answer) = reach(&app, caller, EDITOR, Object::Stack(id), &format!("stack row {id}")).await {
    return *answer;
  }
  let owner = app.store.stack_owner(id);
  if let Err(answer) = disowned(&app, owner, &Object::Stack(id), "stack row").await {
    return *answer;
  }
  match app.store.remove_stack_row(id) {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(refusal) => refused(refusal),
  }
}

// facts

async fn list_facts(State(app): Shared, headers: HeaderMap, Query(q): Queries) -> Response {
  let (before, limit) = match (query_number(&q, "before"), limit(&q)) {
    (Ok(b), Ok(l)) => (b, l),
    (Err(r), _) | (_, Err(r)) => return bad(r),
  };
  let caller = match caller(&headers) {
    Ok(c) => c,
    Err(answer) => return *answer,
  };
  let name = q.get("name").map(String::as_str);
  viewed_page(
    &app,
    caller,
    limit,
    before,
    |before| app.store.facts(name, before, limit),
    |fact: &Fact| fact.id,
    |fact: &Fact| fact.run_id.map(Object::Run),
  )
  .await
}

// research runs

async fn create_research_run(State(app): Shared, headers: HeaderMap, bytes: Bytes) -> Response {
  asked_research(app, headers, bytes, None, None).await
}

async fn create_owned_research_run(
  State(app): Shared,
  headers: HeaderMap,
  Path(label): Path<String>,
  person: Option<Extension<OwnerRead>>,
  bytes: Bytes,
) -> Response {
  // A person's research that names no room is told in the owner's.
  let room = person.and_then(|Extension(record)| record.room?.parse().ok());
  match labelled(&label) {
    Ok(label) => asked_research(app, headers, bytes, Some(label), room).await,
    Err(answer) => *answer,
  }
}

// A research asked for the owner its headers name, mapped by the presets `label` owns where it names one and
// told in `room` where the ask names none.
async fn asked_research(
  app: Arc<App>,
  headers: HeaderMap,
  bytes: Bytes,
  label: Option<&str>,
  room: Option<i64>,
) -> Response {
  let (mut ask, owner) = match (body::<ResearchRunAsk>(&bytes), maker(&headers)) {
    (Ok(a), Ok(o)) => (a, o),
    (Err(r), _) => return bad(r),
    (_, Err(answer)) => return *answer,
  };
  if let Some(code) = ask.language.as_deref()
    && code != "ko"
    && code != "en"
  {
    return bad(format!("{code} is no research language: ko or en"));
  }
  ask.room_id = ask.room_id.or(room);
  let filing = if ask.key == crate::references::KEY {
    crate::runner::Filing::References
  } else {
    crate::runner::Filing::Room
  };
  match crate::runner::launch(app, ask, filing, Some(owner), label).await {
    Ok(run) => (StatusCode::ACCEPTED, Json(run)).into_response(),
    Err(Launch::Ask(why)) => bad(why),
    Err(Launch::Unavailable(why)) => failure(StatusCode::SERVICE_UNAVAILABLE, "unavailable", why),
    Err(Launch::Upstream(why)) => failure(StatusCode::BAD_GATEWAY, "upstream-failed", why),
    Err(Launch::Failed(why)) => failed(why),
  }
}

/// The research run the caller views, or the answer refusing the call.
async fn research_run_reached(app: &App, headers: &HeaderMap, id: &str) -> Result<i64, Refused> {
  let id = number(id, "research run").map_err(bad)?;
  let caller = caller(headers)?;
  reach(app, caller, VIEWER, Object::Run(id), &format!("research run {id}")).await?;
  Ok(id)
}

async fn get_research_run(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  match research_run_reached(&app, &headers, &id).await {
    Ok(id) => answered(app.store.research_run(id).map(|row| row.view()), StatusCode::OK),
    Err(answer) => *answer,
  }
}

async fn stop_research_run(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  let id = match number(&id, "research run").map_err(bad) {
    Ok(id) => id,
    Err(answer) => return answer,
  };
  let caller = match caller(&headers) {
    Ok(caller) => caller,
    Err(answer) => return *answer,
  };
  if let Err(answer) = reach(&app, caller, EDITOR, Object::Run(id), &format!("research run {id}")).await {
    return *answer;
  }
  let ended = || failure(StatusCode::CONFLICT, "run-ended", format!("research run {id} has ended"));
  match app.store.research_run(id) {
    Ok(row) if row.state == bmo_research_client::ResearchRunState::Closed => return ended(),
    Ok(_) => {}
    Err(refusal) => return refused(refusal),
  }
  match app.store.research_run_tried(id) {
    Ok(false) => {}
    Ok(true) => {
      return failure(
        StatusCode::CONFLICT,
        "daemon-run",
        format!(
          "research run {id} was asked by the daemon, whose next pull takes it again: stop its category"
        ),
      );
    }
    Err(why) => return failed(why),
  }
  match crate::runner::stop_run(&app, id).await {
    Ok(true) => answered(app.store.research_run(id).map(|row| row.view()), StatusCode::OK),
    Ok(false) => ended(),
    Err(why) => failed(why),
  }
}

async fn get_research_log(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  let id = match research_run_reached(&app, &headers, &id).await {
    Ok(id) => id,
    Err(answer) => return *answer,
  };
  if let Err(refusal) = app.store.research_run(id) {
    return refused(refusal);
  }
  match app.store.research_log(id) {
    Ok(items) => Json(ResearchLog { items }).into_response(),
    Err(why) => failed(why),
  }
}

async fn get_research_map(State(app): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
  let id = match research_run_reached(&app, &headers, &id).await {
    Ok(id) => id,
    Err(answer) => return *answer,
  };
  let row = match app.store.research_run(id) {
    Ok(row) => row,
    Err(refusal) => return refused(refusal),
  };
  let written = row.written.as_deref().filter(|written| !written.trim().is_empty());
  let language = document::run_language(row.language.as_deref(), &row.query);
  match written
    .zip(row.nodes.as_ref())
    .and_then(|(written, nodes)| mindmap::of_run(written, nodes, &row.query, language))
  {
    Some(map) => Json(map).into_response(),
    None => failure(StatusCode::NOT_FOUND, "not-found", format!("research run {id} has no map written")),
  }
}

async fn create_branch(State(app): Shared, bytes: Bytes) -> Response {
  let ask: BranchAsk = match body(&bytes) {
    Ok(a) => a,
    Err(r) => return bad(r),
  };
  match crate::branches::open(app, ask).await {
    Ok(end) => Json(end).into_response(),
    Err(Branching::NotFound(why)) => failure(StatusCode::NOT_FOUND, "not-found", why),
    Err(Branching::Bad(why)) => bad(why),
    Err(Branching::Refused(why)) => failure(StatusCode::CONFLICT, "branch-refused", why),
    Err(Branching::Stopping) => {
      failure(StatusCode::SERVICE_UNAVAILABLE, "stopping", "the research unit is stopping")
    }
  }
}

// research settings

/// Whether the caller holds `relation` on the research settings, or the answer refusing the call.
async fn settings_reached(app: &App, headers: &HeaderMap, relation: &'static str) -> Result<(), Refused> {
  let caller = caller(headers)?;
  reach(app, caller, relation, Object::Settings, "research settings this caller views").await
}

async fn get_research_settings(State(app): Shared, headers: HeaderMap) -> Response {
  if let Err(answer) = settings_reached(&app, &headers, VIEWER).await {
    return *answer;
  }
  match crate::runner::held(&app) {
    Ok((held, set)) => settings_answer(&app, &held, set).await,
    Err(why) => failed(why),
  }
}

// The settings as they stand, with the roles a branch may be started as beside them.
async fn settings_answer(app: &App, held: &crate::runner::Held, set: bool) -> Response {
  let (mut view, roles) = tokio::join!(crate::runner::view(app, held, set), app.peers.branch_roles());
  view.branch_roles = roles.unwrap_or_default();
  Json(view).into_response()
}

async fn put_research_settings(State(app): Shared, headers: HeaderMap, bytes: Bytes) -> Response {
  let change: ResearchSettingsChange = match body(&bytes) {
    Ok(c) => c,
    Err(r) => return bad(r),
  };
  if let Err(answer) = settings_reached(&app, &headers, EDITOR).await {
    return *answer;
  }
  let held = match crate::runner::held(&app) {
    Ok((held, _)) => held,
    Err(why) => return failed(why),
  };
  let roles = match &change.branch_role {
    Some(_) => match app.peers.roles().await {
      Ok(roles) => roles,
      Err(why) => return failure(StatusCode::BAD_GATEWAY, "upstream-failed", why),
    },
    None => Vec::new(),
  };
  let held = match crate::runner::changed(held, &change, &roles) {
    Ok(held) => held,
    Err(why) => return bad(why),
  };
  if let Err(why) = app.store.keep_research_settings(&serde_json::to_string(&held).unwrap_or_default()) {
    return failed(why);
  }
  settings_answer(&app, &held, true).await
}

// presets, reached as the research settings are

async fn list_presets(State(app): Shared, headers: HeaderMap) -> Response {
  if let Err(answer) = settings_reached(&app, &headers, VIEWER).await {
    return *answer;
  }
  listed(app.store.presets().map(|items| Page { items, more: false }))
}

async fn get_preset(State(app): Shared, headers: HeaderMap, Path(name): Path<String>) -> Response {
  if let Err(answer) = settings_reached(&app, &headers, VIEWER).await {
    return *answer;
  }
  answered(app.store.preset(&name), StatusCode::OK)
}

async fn put_preset(
  State(app): Shared,
  headers: HeaderMap,
  Path(name): Path<String>,
  bytes: Bytes,
) -> Response {
  let preset: PresetPut = match body(&bytes) {
    Ok(p) => p,
    Err(r) => return bad(r),
  };
  if let Err(answer) = settings_reached(&app, &headers, EDITOR).await {
    return *answer;
  }
  if let Some(why) = preset_fault(&name, &preset.map) {
    return bad(why);
  }
  answered(app.store.put_preset(&name, &preset), StatusCode::OK)
}

async fn delete_preset(State(app): Shared, headers: HeaderMap, Path(name): Path<String>) -> Response {
  if let Err(answer) = settings_reached(&app, &headers, EDITOR).await {
    return *answer;
  }
  match app.store.remove_preset(&name) {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(refusal) => refused(refusal),
  }
}

// an owner's presets, which the door leaves to the services holding their line and to the owner's people

/// The owner label a path names, which no answer says back.
pub(crate) fn labelled(label: &str) -> Result<&str, Refused> {
  let reads =
    !label.is_empty() && label.chars().count() <= 120 && !label.chars().any(|c| c == '/' || c.is_control());
  reads
    .then_some(label)
    .ok_or_else(|| bad("an owner's label is 1 to 120 characters with no slash or control character").into())
}

fn owned_listed(app: &App, label: &str) -> Response {
  let read = || -> Result<OwnedPresets, String> {
    let presets = app.store.owned_presets(label)?;
    let mut shared = app.store.presets()?;
    shared.retain(|preset| !presets.iter().any(|own| own.name == preset.name));
    let default = app
      .store
      .owned_default(label)?
      .map(|(name, shared)| OwnedPresetDefault { name, shared });
    Ok(OwnedPresets {
      default,
      presets,
      shared,
    })
  };
  match read() {
    Ok(owned) => Json(owned).into_response(),
    Err(why) => failed(why),
  }
}

async fn list_owned_presets(State(app): Shared, Path(label): Path<String>) -> Response {
  match labelled(&label) {
    Ok(label) => owned_listed(&app, label),
    Err(answer) => *answer,
  }
}

async fn change_owned_presets(
  State(app): Shared,
  Path(label): Path<String>,
  person: Option<Extension<OwnerRead>>,
  bytes: Bytes,
) -> Response {
  let label = match labelled(&label) {
    Ok(label) => label,
    Err(answer) => return *answer,
  };
  let change: OwnedPresetsChange = match body(&bytes) {
    Ok(change) => change,
    Err(why) => return bad(why),
  };
  if person.is_some() && change.rooms.is_some() {
    let why = "an owner's rooms follow its record, which no person writes";
    return failure(StatusCode::FORBIDDEN, "forbidden", why);
  }
  let default = change.default.as_ref().map(Option::as_deref);
  match app.store.change_owned(label, default, change.rooms.as_deref()) {
    Ok(()) => owned_listed(&app, label),
    Err(refusal) => refused(refusal),
  }
}

async fn delete_owned_presets(State(app): Shared, Path(label): Path<String>) -> Response {
  let label = match labelled(&label) {
    Ok(label) => label,
    Err(answer) => return *answer,
  };
  match app.store.remove_owner(label) {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(refusal) => refused(refusal),
  }
}

async fn get_owned_preset(State(app): Shared, Path((label, name)): Path<(String, String)>) -> Response {
  match labelled(&label) {
    Ok(label) => answered(
      app
        .store
        .preset_for(Some(label), &name)
        .map(|(preset, shared)| OwnedPreset { shared, preset }),
      StatusCode::OK,
    ),
    Err(answer) => *answer,
  }
}

async fn put_owned_preset(
  State(app): Shared,
  Path((label, name)): Path<(String, String)>,
  bytes: Bytes,
) -> Response {
  let label = match labelled(&label) {
    Ok(label) => label,
    Err(answer) => return *answer,
  };
  let preset: PresetPut = match body(&bytes) {
    Ok(preset) => preset,
    Err(why) => return bad(why),
  };
  if let Some(why) = preset_fault(&name, &preset.map) {
    return bad(why);
  }
  let put = app.store.put_owned_preset(label, &name, &preset);
  answered(
    put.map(|preset| OwnedPreset {
      shared: false,
      preset,
    }),
    StatusCode::OK,
  )
}

async fn delete_owned_preset(State(app): Shared, Path((label, name)): Path<(String, String)>) -> Response {
  let label = match labelled(&label) {
    Ok(label) => label,
    Err(answer) => return *answer,
  };
  match app.store.remove_owned_preset(label, &name) {
    Ok(()) => StatusCode::NO_CONTENT.into_response(),
    Err(refusal) => refused(refusal),
  }
}

// Why a preset does not stand as asked, or none where it does.
fn preset_fault(name: &str, map: &PresetMap) -> Option<String> {
  let slug = |word: &str| {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
  };
  if !slug(name) {
    return Some("a preset's name is lower-case letters, digits and -".into());
  }
  if map.nodes.is_empty() {
    return Some("a preset needs a node".into());
  }
  let mut keys = BTreeSet::new();
  for node in &map.nodes {
    let key = node.key.as_str();
    if !slug(key) {
      return Some(format!("a node's key is lower-case letters, digits and -, not {key:?}"));
    }
    if !keys.insert(key) {
      return Some(format!("the key {key} stands on two nodes"));
    }
    if [&node.ko, &node.en, &node.holds].iter().any(|text| text.trim().is_empty()) {
      return Some(format!("node {key} needs its ko and en names and what it holds"));
    }
  }
  for link in &map.links {
    if let Some(unknown) = [&link.from, &link.to].into_iter().find(|end| !keys.contains(end.as_str())) {
      return Some(format!("a link names {unknown:?}, which is no node of the preset"));
    }
    if link.from == link.to {
      return Some(format!("node {} is linked to itself", link.from));
    }
  }
  None
}
