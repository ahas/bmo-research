//! The stand-in job service's items and the stand-in calendar's events.

use super::*;

async fn job_items(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "job", &method, &uri, &body);
  let mut item: Value = serde_json::from_slice(&body).unwrap_or_default();
  // The real service requires `title`, `goal` and `queueName`, and refuses a raise naming `brief` with
  // 400 `bad-request`, its `next` saying to name those words as `goal`.
  let blank = |field: &str| item[field].as_str().map(str::trim).unwrap_or("").is_empty();
  if item.get("brief").is_some() || blank("title") || blank("goal") || blank("queueName") {
    return (
      StatusCode::BAD_REQUEST,
      axum::Json(json!({"error": "bad-request", "next": "name those words as goal"})),
    )
      .into_response();
  }
  let mut world = w.lock().unwrap();
  let named = item["labels"]["research-item"].as_str().unwrap_or_default().to_string();
  if world.job_failing || world.job_refused.contains(&named) {
    world.job_refusals += 1;
    let error = if world.job_reasons_differ {
      format!("the job service is not taking items (refusal {})", world.job_refusals)
    } else {
      "the job service is not taking items".to_string()
    };
    return (StatusCode::SERVICE_UNAVAILABLE, axum::Json(json!({ "error": error }))).into_response();
  }
  world.next_job_item += 1;
  item["id"] = json!(world.next_job_item);
  item["state"] = json!("open");
  world.job_items.push(item.clone());
  (StatusCode::CREATED, axum::Json(item)).into_response()
}

/// A stand-in for the job service: the items raised in it.
pub fn job(world: Shared) -> Router {
  Router::new().route("/items", post(job_items)).with_state(world)
}

async fn calendar_events(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "calendar", &method, &uri, &body);
  let event: Value = serde_json::from_slice(&body).unwrap_or_default();
  // A row the test marks refused is refused as the calendar refuses an event it does not take.
  if event["title"].as_str().is_some_and(|title| title.contains("refused")) {
    return (
      StatusCode::UNPROCESSABLE_ENTITY,
      axum::Json(json!({"code": "unknown-calendar", "error": "refused"})),
    )
      .into_response();
  }
  (StatusCode::CREATED, axum::Json(event)).into_response()
}

/// A stand-in for the calendar unit: the events written to a realm.
pub fn calendar(world: Shared) -> Router {
  Router::new().route("/{realm}/events", post(calendar_events)).with_state(world)
}
