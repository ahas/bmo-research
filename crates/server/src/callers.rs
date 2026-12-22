//! What a unit's own key reaches (`docs/api.md`, 「Who calls」): a call under a key is judged once, before its
//! route, on the relation the account service holds for the unit and, where an owner is named, for that owner
//! too. What the owner reaches of one thing is judged by the route, as for any caller.

use axum::http::{HeaderMap, Method, StatusCode};
use bmo_research_client::Owner;

use crate::App;
use crate::relations::{EDITOR, VIEWER};
use crate::routes::{Refused, failure, owner};

/// Every route made for an owner.
pub const SCREENS: &str = "research/screen:*";
/// The presets kept for an owner's label, which only a service holding this line reaches.
pub const OWNED: &str = "research/owned:*";
/// Opening a run's branches.
pub const BRANCHES: &str = "research/branch:*";
pub const HEALTH: &str = "research/health:root";

/// Refused unless the unit behind `key` may make the call: the health read, a branch and an owner's presets on
/// the unit's own line alone, every other route for the owner the call names, and a research asked with an
/// owner's presets on both.
pub async fn admit(
  app: &App,
  key: &str,
  method: &Method,
  path: &str,
  headers: &HeaderMap,
) -> Result<(), Refused> {
  let relation = if matches!(*method, Method::GET | Method::HEAD) { VIEWER } else { EDITOR };
  let owned = path.strip_prefix("/owned-presets/");
  let asks_research = *method == Method::POST
    && owned
      .and_then(|rest| rest.split_once('/'))
      .is_some_and(|(_, rest)| rest == "research-runs");
  if owned.is_some() && !holds(app, key, relation, OWNED, None).await.map_err(unanswered)? {
    return Err(refused(&format!("{relation} on {OWNED}")));
  }
  let (relation, object, owner) = match path {
    "/health" => (VIEWER, HEALTH, None),
    "/branches" => (relation, BRANCHES, None),
    _ if owned.is_some() && !asks_research => return Ok(()),
    _ => {
      let named =
        owner(headers).map_err(|why| Box::new(failure(StatusCode::BAD_REQUEST, "bad-request", why)))?;
      let Some(named) = named else {
        return Err(refused(&format!("{relation} on {SCREENS} with no owner named")));
      };
      (relation, SCREENS, Some(named))
    }
  };

  if holds(app, key, relation, object, owner).await.map_err(unanswered)? {
    Ok(())
  } else {
    Err(refused(&format!("{relation} on {object}")))
  }
}

/// Whether the unit behind `key` holds `relation` on `object` of its own and, where an owner is named, may act for
/// them: for a person it acts for them and they hold it, for an organisation unit it holds `act_for` on the unit.
async fn holds(
  app: &App,
  key: &str,
  relation: &str,
  object: &str,
  owner: Option<Owner>,
) -> Result<bool, String> {
  // The check for a person never reads the unit's line, so the unit's is asked beside it.
  let own = app.peers.caller_holds(key, relation, object, None);
  let Some(owner) = owner else {
    return own.await;
  };
  let theirs = async {
    match owner {
      Owner::Account(account) => {
        app.peers.caller_holds(key, relation, object, Some(&format!("user:{account}"))).await
      }
      Owner::Unit(unit) => {
        app.peers.caller_holds(key, "act_for", &format!("research/unit:{unit}"), None).await
      }
    }
  };
  let (own, theirs) = tokio::join!(own, theirs);

  Ok(own? & theirs?)
}

fn unanswered(why: String) -> Refused {
  Box::new(failure(
    StatusCode::BAD_GATEWAY,
    "upstream-failed",
    format!("the key was not checked: {why}"),
  ))
}

fn refused(what: &str) -> Refused {
  Box::new(failure(
    StatusCode::FORBIDDEN,
    "forbidden",
    format!("the call's key does not hold {what}"),
  ))
}
