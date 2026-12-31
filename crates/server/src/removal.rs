//! The platform administrator's deletion of an account or an organisation unit for good (`docs/api.md`,
//! 「Removing an account」). What someone beside the deleted account read or received passes to a head of its
//! company; what was that account's alone is left naming no owner, so no work is done for it.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use bmo_research_client::{Owner, RecipientKind};
use serde_json::{Value, json};

use crate::App;
use crate::relations::{Object, say_ownerless, write_owed};
use crate::routes::failure;
use crate::store::{Held, Passed, Placed, Refusal};

/// The removal routes, judged by the door of every route.
pub fn routes() -> Router<Arc<App>> {
  Router::new()
    .route("/accounts/{account}/removal", get(account_removal))
    .route("/accounts/{account}", delete(remove_account))
    .route("/org-units/{unit}/removal", get(unit_removal))
    .route("/org-units/{unit}", delete(remove_unit))
}

fn key(given: &str) -> Result<i64, Box<Response>> {
  given.parse().ok().filter(|key| *key > 0).ok_or_else(|| {
    Box::new(failure(
      StatusCode::BAD_REQUEST,
      "bad-request",
      format!("{given:?} is no account's or unit's key"),
    ))
  })
}

fn counts(field: &str, held: &Held) -> Response {
  Json(json!({ field: {
    "categories": held.categories.len(),
    "queue-items": held.items.len(),
    "research-runs": held.runs.len(),
    "stack-rows": held.stack.len(),
  }}))
  .into_response()
}

fn broken(why: String) -> Response {
  failure(StatusCode::INTERNAL_SERVER_ERROR, "failed", why)
}

async fn account_removal(State(app): State<Arc<App>>, Path(account): Path<String>) -> Response {
  let account = match key(&account) {
    Ok(account) => account,
    Err(refused) => return *refused,
  };
  match app.store.held_by(account) {
    Ok(held) => counts("counts", &held),
    Err(why) => broken(why),
  }
}

/// Every word is read before anything is written, so one left unanswered changes nothing and the removal is asked
/// again.
async fn remove_account(State(app): State<Arc<App>>, Path(account): Path<String>) -> Response {
  let account = match key(&account) {
    Ok(account) => account,
    Err(refused) => return *refused,
  };
  let held = match app.store.held_by(account) {
    Ok(held) => held,
    Err(why) => return broken(why),
  };
  if held.categories.is_empty() && held.items.is_empty() && held.runs.is_empty() && held.stack.is_empty() {
    return counts("removed", &held);
  }
  let passed = match passing(&app, account, &held).await {
    Ok(passed) => passed,
    Err(why) => return failure(StatusCode::BAD_GATEWAY, "upstream-failed", why),
  };
  if let Err(why) = app.store.pass_owned(account, &passed) {
    return broken(why);
  }
  settle(&app, &passed).await;
  counts("removed", &held)
}

async fn unit_removal(Path(unit): Path<String>) -> Response {
  key(&unit).map_or_else(|refused| *refused, |_| Json(json!({ "counts": {} })).into_response())
}

async fn remove_unit(Path(unit): Path<String>) -> Response {
  key(&unit).map_or_else(|refused| *refused, |_| Json(json!({ "removed": {} })).into_response())
}

/// The head of `account`'s company who takes over from it; none where the company has none, or the account service
/// holds no such account any more and so names no company.
async fn heir(app: &App, account: i64) -> Result<Option<i64>, String> {
  let Some(home) = app.peers.home_unit(account).await? else {
    return Ok(None);
  };
  let company = id(&app.peers.unit(home).await?["company"]["id"])
    .ok_or_else(|| format!("the account service named no company of the unit {home}"))?;
  let top = app.peers.unit(company).await?;
  for head in ids(&top["heads"]).filter(|head| *head != account) {
    // A head standing in a unit below the company is named as left by that unit alone.
    let Some(home) = app.peers.home_unit(head).await? else {
      continue;
    };
    if !ids(&app.peers.unit(home).await?["left"]).any(|left| left == head) {
      return Ok(Some(head));
    }
  }
  Ok(None)
}

/// An id the account service or the receiver answers, a number or its text.
pub(crate) fn id(value: &Value) -> Option<i64> {
  value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn ids(list: &Value) -> impl Iterator<Item = i64> {
  list.as_array().into_iter().flatten().filter_map(id)
}

/// Whether a unit or every signed-in person reads `object`. The account service names the administrators among its
/// readers, so one person there shows nothing.
async fn read_widely(app: &App, object: &Object) -> Result<bool, String> {
  let readers = app.peers.viewers(object).await?;
  Ok(readers.iter().any(|reader| reader.starts_with("unit:") || reader == "user:*"))
}

/// Whether the room shows someone beside `account` what it is told.
async fn reaches_another(app: &App, room: Option<i64>, account: i64) -> Result<bool, String> {
  match room {
    Some(room) => app.peers.room_reaches_another(room, account).await,
    None => Ok(false),
  }
}

/// Whether someone beside its owner read the category or received its notices.
async fn shared(app: &App, category: &str, account: i64) -> Result<bool, String> {
  if read_widely(app, &Object::Category(category.to_owned())).await? {
    return Ok(true);
  }
  for recipient in app.store.recipients(category)? {
    // The owner's own room is the one added for them; which agent is whose is not told.
    if recipient.kind == RecipientKind::Room
      && recipient.origin != "owner"
      && reaches_another(app, recipient.room_id, account).await?
    {
      return Ok(true);
    }
  }
  Ok(false)
}

/// Whether an item or a run goes with its category: one that passes on, or another's. Elsewhere it goes where
/// someone beside its owner reads it.
async fn follows(
  app: &App,
  account: i64,
  passed: &BTreeSet<&String>,
  placed: &Placed,
  object: Object,
) -> Result<bool, String> {
  if let Some(category) = &placed.category {
    let owner = match app.store.category_owner(category) {
      Ok(owner) => owner,
      // One taken away since has no owner to read it.
      Err(Refusal::NotFound(_)) => None,
      Err(Refusal::Conflict(why) | Refusal::Failed(why)) => return Err(why),
    };
    return Ok(passed.contains(category) || owner.is_some_and(|owner| owner != Owner::Account(account)));
  }
  Ok(read_widely(app, &object).await? || reaches_another(app, placed.room, account).await?)
}

async fn passing(app: &App, account: i64, held: &Held) -> Result<Passed, String> {
  let Some(to) = heir(app, account).await? else {
    return Ok(Passed::default());
  };
  let mut passed = Passed {
    to: Some(to),
    ..Passed::default()
  };
  for category in &held.categories {
    if shared(app, category, account).await? {
      passed.categories.push(category.clone());
    }
  }
  let categories: BTreeSet<&String> = passed.categories.iter().collect();
  for item in &held.items {
    if follows(app, account, &categories, item, Object::Item(item.id)).await? {
      passed.items.push(item.id);
    }
  }
  for run in &held.runs {
    if follows(app, account, &categories, run, Object::Run(run.id)).await? {
      passed.runs.push(run.id);
    }
  }
  for row in &held.stack {
    if read_widely(app, &Object::Stack(*row)).await? {
      passed.stack.push(*row);
    }
  }
  Ok(passed)
}

/// Writes the new owner's relations, tells a passed category left with no recipient to its new owner's room, and
/// says what names no owner.
async fn settle(app: &App, passed: &Passed) {
  write_owed(app).await;
  if let Some(to) = passed.to {
    for category in &passed.categories {
      match app.store.recipients(category) {
        Ok(recipients) if recipients.is_empty() => {
          crate::dive::first_recipient(app, category, Owner::Account(to)).await;
        }
        Ok(_) => {}
        Err(why) => eprintln!("bmo-research: the store: {why}"),
      }
    }
  }
  say_ownerless(app);
}
