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

pub fn receiver(world: Shared) -> Router {
  Router::new()
    .route("/accounts/{account}/private-room", get(receiver_private_room))
    .route("/instructions", post(receiver_instruction))
    .with_state(world)
}
