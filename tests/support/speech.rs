//! The stand-in speaking service: its voices and the syntheses it is asked and read.

use super::*;

// Two pages: a voice not served now, then the one served, as the speaking service lists them past a cursor.
async fn speech_voices(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "speech", &method, &uri, &body);
  let past = uri.query().is_some_and(|query| query.contains("after=voice-old"));
  let page = match past {
    false => {
      json!({"items": [{"name": "voice-old", "language": "ko", "emotions": [], "served": false}], "more": true})
    }
    true => {
      json!({"items": [{"name": "voice-a", "language": "ko", "emotions": [], "served": true}], "more": false})
    }
  };
  axum::Json(page).into_response()
}

async fn speech_synthesize(State(w): State<Shared>, method: Method, uri: Uri, body: Bytes) -> Response {
  keep(&w, "speech", &method, &uri, &body);
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let mut world = w.lock().unwrap();
  if world.speech_refusing {
    let refused =
      json!({"code": "unconverted-run", "error": "The spoken words still hold the run Thing-7B."});
    return (StatusCode::UNPROCESSABLE_ENTITY, axum::Json(refused)).into_response();
  }
  let refused = world
    .speech_refused_names
    .iter()
    .find(|(name, ..)| asked["voiceName"] == *name)
    .cloned();
  if let Some((_, status, code)) = refused {
    let said = json!({"code": code, "error": "the voice is not served"});
    return (StatusCode::from_u16(status).unwrap(), axum::Json(said)).into_response();
  }
  // A repeat under the key of a synthesis that has not failed is answered with it, as the speaking service does.
  let key = asked["key"].as_str().map(str::to_string);
  let held = world.syntheses.iter().position(|(had, _)| key.is_some() && *had == key);
  if let Some(at) = held.filter(|at| !synthesis_failed(&world, at + 1)) {
    let (id, text) = (at + 1, world.syntheses[at].1.clone());
    return axum::Json(
      json!({"id": id, "voiceName": asked["voiceName"], "text": text, "state": "waiting"}),
    )
    .into_response();
  }
  world.syntheses.push((key, asked["text"].as_str().unwrap_or_default().to_string()));
  let n = world.syntheses.len();
  (
    StatusCode::CREATED,
    axum::Json(
      json!({"id": n, "voiceName": asked["voiceName"], "text": asked["text"], "state": "waiting"}),
    ),
  )
    .into_response()
}

// The text the synthesis of this id was asked to speak.
fn synthesis_text(world: &World, id: usize) -> Option<String> {
  world.syntheses.get(id.checked_sub(1)?).map(|(_, text)| text.clone())
}

// Whether the synthesis of this id reads as failed or gone now.
fn synthesis_failed(world: &World, id: usize) -> bool {
  let text = synthesis_text(world, id);
  let refused = world.speech_failing_on.is_some() && world.speech_failing_on == text;
  world.speech_failed.contains(&id) || world.speech_gone.contains(&id) || world.speech_failing || refused
}

async fn speech_synthesis(
  State(w): State<Shared>,
  Path(id): Path<usize>,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  keep(&w, "speech", &method, &uri, &body);
  let world = w.lock().unwrap();
  if world.speech_down {
    let down =
      json!({"code": "failed", "error": "the voice's database: Too many open files (os error 24)"});
    return (StatusCode::SERVICE_UNAVAILABLE, axum::Json(down)).into_response();
  }
  if world.speech_gone.contains(&id) {
    let gone = json!({"code": "not-found", "error": format!("there is no synthesis {id}")});
    return (StatusCode::NOT_FOUND, axum::Json(gone)).into_response();
  }
  let text = synthesis_text(&world, id);
  if world.speech_failed.contains(&id) {
    return axum::Json(json!({"id": id, "text": text, "state": "failed", "waitingOn": null}))
      .into_response();
  }
  if world.speech_holding {
    let on = "every card voice may have is in use: n2 by voice";
    return axum::Json(json!({"id": id, "text": text, "state": "waiting", "waitingOn": on}))
      .into_response();
  }
  let path = uri.path();
  let readings = world
    .asked
    .iter()
    .filter(|a| a.unit == "speech" && a.method == "GET" && a.path == path)
    .count();
  if let Some(on) = world.speech_waiting_on.get(readings - 1) {
    return axum::Json(json!({"id": id, "text": text, "state": "waiting", "waitingOn": on}))
      .into_response();
  }
  let refused = world.speech_failing_on.is_some() && world.speech_failing_on == text;
  let state = if world.speech_failing || refused { "failed" } else { "done" };
  axum::Json(json!({"id": id, "text": text, "state": state, "waitingOn": null})).into_response()
}

async fn speech_sound(
  State(w): State<Shared>,
  Path(id): Path<usize>,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  keep(&w, "speech", &method, &uri, &body);
  let world = w.lock().unwrap();
  let text = synthesis_text(&world, id).unwrap_or_default();
  ([(axum::http::header::CONTENT_TYPE, "audio/ogg")], spoken(&text)).into_response()
}

/// A stand-in for the speaking service: its voices, and a synthesis spoken once it has waited as long as the world
/// says, or failed while the world says so.
pub fn speech(world: Shared) -> Router {
  Router::new()
    .route("/voices", get(speech_voices))
    .route("/syntheses", post(speech_synthesize))
    .route("/syntheses/{id}", get(speech_synthesis))
    .route("/syntheses/{id}/sound", get(speech_sound))
    .with_state(world)
}
