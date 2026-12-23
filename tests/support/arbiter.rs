//! The stand-in arbiter's master: its demands and the cards it grants them.

use super::*;

/// A demand as the stand-in master answers a reading of it now: as it stands, or naming a claimant that took
/// its card while the world says so.
fn demand_now(world: &World, demand: &Value) -> Value {
  let mut demand = demand.clone();
  if world.cards_taken {
    demand["state"] = json!("waiting");
    demand["taken"] = json!("trainer");
    demand["reason"] = json!({"code": "held", "text": "A claim holds the card."});
  }
  demand
}

async fn arbiter_demands(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "arbiter", &method, &uri, &body);
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let mut world = w.lock().unwrap();
  world.next_demand += 1;
  let id = world.next_demand;
  let busy = world.cards_busy;
  let mut demand = json!({
    "id": id,
    "serviceName": asked["serviceName"],
    "count": asked["count"],
    "cards": [],
    "state": if busy { "waiting" } else { "granted" },
    "waitedMs": 0,
    "within": asked["within"],
    "workKey": asked["workKey"],
    "ref": asked["ref"],
  });
  if busy {
    demand["reason"] = json!({"code": "in-use", "text": "Every card is in use."});
  } else {
    demand["cards"] = json!([{"nodeName": "n3"}]);
  }
  world.demands.insert(id, demand.clone());
  let status = if busy { StatusCode::ACCEPTED } else { StatusCode::CREATED };
  (status, axum::Json(demand)).into_response()
}

async fn arbiter_demand(
  State(w): State<Shared>,
  Path(id): Path<i64>,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  keep(&w, "arbiter", &method, &uri, &body);
  let mut world = w.lock().unwrap();
  let held = if method == Method::DELETE {
    world.demands.remove(&id)
  } else {
    world.demands.get(&id).cloned()
  };
  match held {
    None => (
      StatusCode::NOT_FOUND,
      axum::Json(json!({"code": "not-found", "error": "no such demand"})),
    )
      .into_response(),
    Some(_) if method == Method::DELETE => StatusCode::NO_CONTENT.into_response(),
    Some(demand) => axum::Json(demand_now(&world, &demand)).into_response(),
  }
}

impl World {
  /// Every waiting demand granted a card.
  pub fn grant_cards(&mut self) {
    self.cards_busy = false;
    for demand in self.demands.values_mut() {
      demand["state"] = json!("granted");
      demand["cards"] = json!([{"nodeName": "n3"}]);
      if let Some(fields) = demand.as_object_mut() {
        fields.remove("reason");
      }
    }
  }
}

/// A stand-in for the arbiter's master: its demands, granted at once unless the world keeps every card busy.
pub fn arbiter(world: Shared) -> Router {
  Router::new()
    .route("/demands", post(arbiter_demands))
    .route("/demands/{id}", get(arbiter_demand).delete(arbiter_demand))
    .with_state(world)
}
