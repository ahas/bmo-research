//! The stand-in receiver: the private room it names and the instructions it is sent.

use super::*;

async fn receiver_private_room(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "receiver", &method, &uri, &body);
  let room = w.lock().unwrap().private_room;
  axum::Json(json!({"room": room})).into_response()
}

async fn receiver_instruction(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "receiver", &method, &uri, &body);
  while w.lock().unwrap().receiver_holding {
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let refused = w.lock().unwrap().receiver_refusing.clone();
  if let Some(kind) = refused
    && asked["kind"].as_str().is_some_and(|had| had.starts_with(&kind))
  {
    return (StatusCode::BAD_REQUEST, axum::Json(json!({"code": "refused", "error": "no"})))
      .into_response();
  }
  let n = w.lock().unwrap().asked.len() as i64;
  (StatusCode::CREATED, axum::Json(json!({"id": n}))).into_response()
}

/// A room of several, as the receiver answers one that is nobody's private room.
async fn receiver_room(State(w): State<Shared>, Path(room): Path<i64>) -> Response {
  match w.lock().unwrap().rooms.get(&room) {
    Some(_) => {
      axum::Json(json!({ "id": room, "privateOf": null, "sealed": false, "personAndSupervisor": false }))
        .into_response()
    }
    None => StatusCode::NOT_FOUND.into_response(),
  }
}

async fn receiver_room_accounts(State(w): State<Shared>, Path(room): Path<i64>) -> Response {
  let held = w.lock().unwrap().rooms.get(&room).cloned().unwrap_or_default();
  let accounts: Vec<Value> = held.iter().map(|account| json!({ "account": account })).collect();
  axum::Json(json!({ "accounts": accounts })).into_response()
}

async fn receiver_room_members(State(w): State<Shared>, Path(room): Path<i64>) -> Response {
  match w.lock().unwrap().chats.get(&room) {
    Some(people) => axum::Json(json!({ "members": vec![json!({}); *people] })).into_response(),
    None => (StatusCode::CONFLICT, axum::Json(json!({"code": "record-only-room"}))).into_response(),
  }
}

pub fn receiver(world: Shared) -> Router {
  Router::new()
    .route("/accounts/{account}/private-room", get(receiver_private_room))
    .route("/rooms/{room}", get(receiver_room))
    .route("/rooms/{room}/accounts", get(receiver_room_accounts))
    .route("/rooms/{room}/members", get(receiver_room_members))
    .route("/instructions", post(receiver_instruction))
    .with_state(world)
}
