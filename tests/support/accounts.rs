//! The stand-in account service: its relation store, its owner records and the keys it knows.

use super::*;

/// Whether a held relation grants the one asked, as the account service's store reads them: owning is
/// editing, and editing is viewing.
fn grants(held: &str, asked: &str) -> bool {
  let rank = |relation: &str| match relation {
    "owner" => 3,
    "editor" => 2,
    "viewer" => 1,
    _ => 0,
  };
  held == asked || (rank(asked) > 0 && rank(held) >= rank(asked))
}

fn relation_of(tuple: &Value) -> (String, String, String) {
  let field = |name: &str| tuple[name].as_str().unwrap_or_default().to_owned();
  (field("subject"), field("relation"), field("object"))
}

impl World {
  /// Whether `subject` holds `relation` on `object`.
  pub fn holds(&self, subject: &str, relation: &str, object: &str) -> bool {
    self
      .relations
      .iter()
      .any(|(s, held, o)| s == subject && o == object && grants(held, relation))
  }

  /// The relation written, as the account service writes one.
  pub fn relate(&mut self, subject: &str, relation: &str, object: &str) {
    self.relations.insert((subject.to_owned(), relation.to_owned(), object.to_owned()));
  }
}

async fn accounts_relations(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "accounts", &method, &uri, &body);
  let mut world = w.lock().unwrap();
  if world.accounts_down {
    return (
      StatusCode::SERVICE_UNAVAILABLE,
      axum::Json(json!({"code": "unavailable", "error": "down"})),
    )
      .into_response();
  }
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  if uri.path() == "/relations/subjects" {
    let subjects: Vec<&String> = world
      .relations
      .iter()
      .filter(|(_, held, object)| asked["object"] == object.as_str() && grants(held, "viewer"))
      .map(|(subject, _, _)| subject)
      .collect();
    return axum::Json(json!({ "subjects": subjects })).into_response();
  }
  if method == Method::PUT
    && let Some(account) = asked["subject"].as_str().and_then(|subject| subject.strip_prefix("user:"))
    && account.parse().is_ok_and(|account| world.gone.contains(&account))
  {
    return (StatusCode::NOT_FOUND, axum::Json(json!({"code": "no-such-user", "error": "no user"})))
      .into_response();
  }
  if uri.path() == "/relations/checks" {
    let allowed: Vec<bool> = asked["checks"]
      .as_array()
      .map(|all| {
        all
          .iter()
          .map(|tuple| {
            let (subject, relation, object) = relation_of(tuple);
            world.holds(&subject, &relation, &object)
          })
          .collect()
      })
      .unwrap_or_default();
    return axum::Json(json!({ "allowed": allowed })).into_response();
  }
  let tuple = relation_of(&asked);
  if method == Method::PUT {
    world.relations.insert(tuple);
  } else {
    world.relations.remove(&tuple);
  }
  axum::Json(json!({})).into_response()
}

/// One owner record as the stand-in holds it: what a follower reads, and each account's access.
#[derive(Debug, Clone, Default)]
pub struct Owned {
  pub room: Option<String>,
  pub archived: bool,
  pub deleted: bool,
  pub revision: i64,
  pub people: BTreeMap<i64, &'static str>,
}

impl Owned {
  fn body(&self, owner: &str) -> Value {
    json!({
      "owner": owner, "name": "", "room": self.room, "archived": self.archived,
      "deleted": self.deleted, "revision": self.revision,
    })
  }
}

/// `GET /owners?after=` as the account service answers it, holding an answer with nothing in it a moment.
async fn accounts_followed(
  State(w): State<Shared>,
  Query(query): Query<BTreeMap<String, i64>>,
) -> Response {
  let after = query.get("after").copied().unwrap_or(0);
  let owners: Vec<Value> = {
    let world = w.lock().unwrap();
    let mut changed: Vec<(&String, &Owned)> =
      world.owners.iter().filter(|(_, record)| record.revision > after).collect();
    changed.sort_by_key(|(_, record)| record.revision);
    changed.iter().map(|(owner, record)| record.body(owner)).collect()
  };
  if owners.is_empty() {
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
  }
  axum::Json(json!({ "owners": owners })).into_response()
}

/// `GET /attachments` as the account service answers it: a service for each slot the world fills.
async fn accounts_attachments(State(w): State<Shared>) -> Response {
  let world = w.lock().unwrap();
  if world.accounts_down {
    return StatusCode::SERVICE_UNAVAILABLE.into_response();
  }
  let attachments: Vec<Value> = world
    .fillers
    .iter()
    .map(|(slot, address)| {
      json!({
        "service": slot.replace('/', "-"), "address": address, "name": {}, "icon": "",
        "fills": [{ "slot": slot }],
      })
    })
    .collect();
  axum::Json(json!({ "attachments": attachments })).into_response()
}

/// `GET /owners/{label}?account=` as the account service answers it.
async fn accounts_owner(
  State(w): State<Shared>,
  Path(label): Path<String>,
  Query(query): Query<BTreeMap<String, i64>>,
) -> Response {
  let world = w.lock().unwrap();
  if world.accounts_down {
    return StatusCode::SERVICE_UNAVAILABLE.into_response();
  }
  let Some(record) = world.owners.get(&label) else {
    return StatusCode::NOT_FOUND.into_response();
  };
  let mut body = record.body(&label);
  body["access"] = json!(query.get("account").and_then(|account| record.people.get(account)));
  axum::Json(body).into_response()
}

/// `GET /users/{user}/unit` as the account service answers it.
async fn accounts_home(State(w): State<Shared>, Path(user): Path<i64>) -> Response {
  let world = w.lock().unwrap();
  if world.accounts_down {
    return StatusCode::SERVICE_UNAVAILABLE.into_response();
  }
  match world.homes.get(&user).filter(|_| !world.gone.contains(&user)) {
    Some(unit) => axum::Json(json!({ "unit": { "id": unit } })).into_response(),
    None => (StatusCode::NOT_FOUND, axum::Json(json!({"code": "no-such-user"}))).into_response(),
  }
}

async fn accounts_unit(State(w): State<Shared>, Path(unit): Path<i64>) -> Response {
  match w.lock().unwrap().units.get(&unit) {
    Some(unit) => axum::Json(unit.clone()).into_response(),
    None => StatusCode::NOT_FOUND.into_response(),
  }
}

/// Whether a line on `line` covers `object`: the same object, or every object of its kind.
fn covers(line: &str, object: &str) -> bool {
  line == object || object.rsplit_once(':').is_some_and(|(kind, _)| line == format!("{kind}:*"))
}

impl World {
  /// Whether `subject` holds `relation` on `object` by the unit's designed lines or a relation written.
  fn designed_holds(&self, subject: &str, relation: &str, object: &str) -> bool {
    let designed = research_server::declared::lines().expect("relations.toml reads");
    let lined = designed.iter().any(|line| {
      line.subject == subject && grants(&line.relation, relation) && covers(&line.object, object)
    });
    lined
      || self
        .relations
        .iter()
        .any(|(s, held, o)| s == subject && grants(held, relation) && covers(o, object))
  }
}

/// `POST /callers/check` as the account service answers it: a key alone on the unit's own line, a key `for` a
/// person on the unit acting for them and the person holding it, never on the unit's line.
async fn accounts_callers(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "accounts", &method, &uri, &body);
  let world = w.lock().unwrap();
  if world.accounts_down {
    return (
      StatusCode::SERVICE_UNAVAILABLE,
      axum::Json(json!({"code": "unavailable", "error": "down"})),
    )
      .into_response();
  }
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let word = |name: &str| asked[name].as_str().unwrap_or_default().to_owned();
  let (key, relation, object) = (word("key"), word("relation"), word("object"));
  let Some(caller) = world.keys.get(&key) else {
    return axum::Json(json!({"caller": null, "holds": false})).into_response();
  };
  let holds = match asked["for"].as_str() {
    Some(person) => {
      let acted = person.replacen("user:", "research/user:", 1);
      world.designed_holds(caller, "act_for", &acted)
        && (world.designed_holds("user:*", &relation, &object)
          || world.designed_holds(person, &relation, &object))
    }
    None => world.designed_holds(caller, &relation, &object),
  };
  axum::Json(json!({"caller": caller.trim_start_matches("service:"), "holds": holds})).into_response()
}

/// A stand-in for the account service's relation store.
pub fn accounts(world: Shared) -> Router {
  Router::new()
    .route("/attachments", get(accounts_attachments))
    .route("/callers/check", post(accounts_callers))
    .route("/owners", get(accounts_followed))
    .route("/owners/{label}", get(accounts_owner))
    .route("/relations", axum::routing::put(accounts_relations).delete(accounts_relations))
    .route("/relations/checks", post(accounts_relations))
    .route("/relations/subjects", post(accounts_relations))
    .route("/users/{user}/unit", get(accounts_home))
    .route("/units/{unit}", get(accounts_unit))
    .with_state(world)
}
