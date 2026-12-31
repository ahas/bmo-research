//! What a unit's own key reaches (`docs/api.md`, 「Who calls」): a call under a key is judged once, before its
//! route, on the relation the account service holds for the unit and, where an owner is named, for that owner
//! too. What the owner reaches of one thing is judged by the route, as for any caller. A person's call on an
//! owner's presets is judged on the owner record besides, under the daemon's token too.

use axum::http::{HeaderMap, Method, StatusCode};
use bmo_app_attach::{Access, OwnerRead};
use bmo_research_client::Owner;

use crate::App;
use crate::relations::{EDITOR, VIEWER};
use crate::routes::{Refused, failure, labelled, owner};

/// Every route made for an owner.
pub const SCREENS: &str = "research/screen:*";
/// Opening a run's branches.
pub const BRANCHES: &str = "research/branch:*";
pub const HEALTH: &str = "research/health:root";
/// The count of the records that name a room.
pub const ROOM_HOLDINGS: &str = "research/room-holding:root";
/// The deletion of an account or a unit for good.
pub const REMOVALS: &str = "research/removal:*";
/// The console's standing: its holder is answered the screens' bundle, and its word on who is an administrator
/// is taken.
pub const CONSOLE: &str = "research/console:root";
/// The header a console says the signed-in login's role in.
const OWNER_ROLE: &str = "owner-role";

/// Whether a console makes this call for a signed-in login: it says the login's role on every one, under its key
/// and under the daemon's old token alike. The header only ever narrows what the call reaches.
pub fn from_screen(headers: &HeaderMap) -> bool {
  headers.contains_key(OWNER_ROLE)
}

/// Whether the screens call this route. A console relays the whole API, since its manifest cannot name a path
/// holding an id, so a call from a screen is held to these.
pub fn screen_route(method: &Method, path: &str) -> bool {
  let method = if *method == Method::HEAD { "GET" } else { method.as_str() };
  let parts: Vec<&str> = path.split('/').skip(1).collect();

  match parts.as_slice() {
    ["owned-presets", ..] => true,
    ["accounts" | "org-units", _] => method == "DELETE",
    ["accounts" | "org-units", _, "removal"] => method == "GET",
    ["state"] => matches!(method, "GET" | "PATCH"),
    ["categories"] | ["sources"] | ["queue"] => matches!(method, "GET" | "POST"),
    ["categories", _] => matches!(method, "GET" | "PATCH" | "DELETE"),
    ["sources", _] => matches!(method, "PATCH" | "DELETE"),
    ["queue", _] => method == "PATCH",
    ["research-runs", _] | ["research-runs", _, "log-lines" | "map"] => method == "GET",
    ["research-settings"] => matches!(method, "GET" | "PUT"),
    ["presets"] => method == "GET",
    ["presets", _] => matches!(method, "GET" | "PUT" | "DELETE"),
    _ => false,
  }
}

fn removes(path: &str) -> bool {
  path.starts_with("/accounts/") || path.starts_with("/org-units/")
}

/// The door of a call under the daemon's own token: an operator's, which passes, or a console's for a signed-in
/// login, which removes an account or a unit for an administrator alone.
pub fn under_token(path: &str, headers: &HeaderMap) -> Result<(), Refused> {
  let other = headers.get(OWNER_ROLE).is_some_and(|role| role != "administrator");
  if removes(path) && other {
    return Err(refused("the administrator's role a removal asks"));
  }
  Ok(())
}

/// Refused unless the unit behind `key` may make the call: the health read, a branch and the count of a room's
/// records on the unit's own line alone, every other route for the owner the call names.
pub async fn admit(
  app: &App,
  key: &str,
  method: &Method,
  path: &str,
  headers: &HeaderMap,
) -> Result<(), Refused> {
  let relation = if matches!(*method, Method::GET | Method::HEAD) { VIEWER } else { EDITOR };
  let (relation, object, owner) = match path {
    "/health" => (VIEWER, HEALTH, None),
    "/branches" => (relation, BRANCHES, None),
    _ if path.starts_with("/room-holdings/") => (relation, ROOM_HOLDINGS, None),
    // The person named is the administrator asking, who holds it as every relation is theirs.
    _ if removes(path) => {
      let administrator =
        owner(headers).map_err(|why| Box::new(failure(StatusCode::BAD_REQUEST, "bad-request", why)))?;
      let Some(administrator @ Owner::Account(_)) = administrator else {
        return Err(refused(&format!("{relation} on {REMOVALS} with no person named")));
      };
      (relation, REMOVALS, Some(administrator))
    }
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

/// The door of a call on an owner's presets, whose bearer is `key`, or the daemon's own token where none is
/// given. A call is made for a person and judged by the owner record, whichever bearer it carries, and answers
/// the record; only the daemon's token naming no owner and saying no role passes without one, for the
/// operator's commands.
pub async fn presets(
  app: &App,
  key: Option<&str>,
  method: &Method,
  path: &str,
  headers: &HeaderMap,
) -> Result<Option<OwnerRead>, Refused> {
  let rest = path.strip_prefix("/owned-presets/").unwrap_or_default();
  let (label, rest) = rest.split_once('/').map_or((rest, None), |(label, rest)| (label, Some(rest)));
  let reads = matches!(*method, Method::GET | Method::HEAD);
  let relation = if reads { VIEWER } else { EDITOR };
  let named =
    owner(headers).map_err(|why| Box::new(failure(StatusCode::BAD_REQUEST, "bad-request", why)))?;
  let role = headers.get(OWNER_ROLE);
  if role.is_none() && named.is_none() && key.is_none() {
    return Ok(None);
  }

  let Some(Owner::Account(person)) = named else {
    return Err(refused("an owner's presets with no person named"));
  };
  if let Some(key) = key
    && !holds(app, key, relation, SCREENS, named).await.map_err(unanswered)?
  {
    return Err(refused(&format!("{relation} on {SCREENS}")));
  }
  if *method == Method::DELETE && rest.is_none() {
    return Err(refused("the removal of everything an owner keeps, which no person asks"));
  }
  // The path's segment as a route reads it, so what is judged is what is acted on.
  let label = percent_encoding::percent_decode_str(label).decode_utf8_lossy();
  let label = labelled(&label)?;
  let mut administrator = role.is_some_and(|role| role == "administrator");
  if administrator && let Some(key) = key {
    administrator = holds(app, key, EDITOR, CONSOLE, None).await.map_err(unanswered)?;
  }
  let record = crate::owners::read(app, label, person).await.map_err(|why| {
    Box::new(failure(
      StatusCode::BAD_GATEWAY,
      "upstream-failed",
      format!("the owner was not read: {why}"),
    ))
  })?;
  let unknown = || Box::new(failure(StatusCode::NOT_FOUND, "not-found", "no such owner"));
  let record = record.ok_or_else(unknown)?;
  let access = record.access.or(administrator.then_some(Access::Read)).ok_or_else(unknown)?;
  if !reads && (access < Access::Edit || record.archived) {
    return Err(refused("the edit access to a live owner that changing its presets asks"));
  }
  Ok(Some(record))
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
