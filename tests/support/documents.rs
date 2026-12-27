//! The stand-in documents service: the documents it keeps, their attachments and their shares.

use super::*;

// A call of the archive kept with the owner its headers named, answered with the archive's refusal of a call
// naming no owner (403) or both (400), none where it names one.
fn keep_owned(
  world: &Shared,
  headers: &HeaderMap,
  method: &Method,
  uri: &Uri,
  body: &Bytes,
) -> Option<Response> {
  let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
  let named = Named {
    key: header("Owner-Key"),
    unit: header("Owner-Unit"),
  };
  let refusal = match (&named.key, &named.unit) {
    (None, None) => Some((StatusCode::FORBIDDEN, "forbidden", "the call names no owner")),
    (Some(_), Some(_)) => Some((StatusCode::BAD_REQUEST, "bad-request", "the call names two owners")),
    _ => None,
  };
  keep_named(world, "documents", named, method, uri, body);
  refusal.map(|(status, code, error)| {
    (status, axum::Json(json!({"code": code, "error": error}))).into_response()
  })
}

async fn documents_list(
  State(w): State<Shared>,
  Query(q): Query<BTreeMap<String, String>>,
  headers: HeaderMap,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  if let Some(refused) = keep_owned(&w, &headers, &method, &uri, &body) {
    return refused;
  }
  while method == Method::POST && w.lock().unwrap().filing_holding {
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
  }
  let mut world = w.lock().unwrap();
  if method == Method::POST {
    let mut document: Value = serde_json::from_slice(&body).unwrap_or_default();
    // A run's document takes the id its run's filing names; any other the next.
    let filed = document["labels"]["research"]
      .as_str()
      .and_then(|r| r.parse::<i64>().ok())
      .and_then(|run| world.filed.get(&run))
      .map(|doc| doc.id);
    let id = match filed {
      Some(id) => id,
      None => {
        world.next_document += 1;
        world.next_document
      }
    };
    document["id"] = json!(id);
    if let Some(html) = document["html"].as_str() {
      world.kept_pages.insert(id, html.to_owned());
    }
    world.kept_labels.insert(id, document["labels"].clone());
    world.posted.push(document.clone());
    return (StatusCode::CREATED, axum::Json(document)).into_response();
  }
  let mut items = Vec::new();
  if let Some(phrase) = q.get("q")
    && world.archived.iter().any(|a| a.eq_ignore_ascii_case(phrase))
  {
    items.push(json!({"id": 1, "title": phrase, "description": null}));
  }
  axum::Json(json!({"items": items, "more": false})).into_response()
}

async fn documents_content(
  State(w): State<Shared>,
  Path(id): Path<i64>,
  headers: HeaderMap,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  if let Some(refused) = keep_owned(&w, &headers, &method, &uri, &body) {
    return refused;
  }
  let world = w.lock().unwrap();
  if let Some(html) = world.kept_pages.get(&id) {
    return ([(axum::http::header::CONTENT_TYPE, "text/html")], html.clone()).into_response();
  }
  if let Some(doc) = world.filed.values().find(|d| d.id == id) {
    return doc.content.clone().into_response();
  }
  match world.posted.iter().rev().find(|d| d["id"] == id) {
    Some(doc) => doc["body"].as_str().unwrap_or_default().to_string().into_response(),
    None => {
      (StatusCode::NOT_FOUND, axum::Json(json!({"code": "not-found", "error": "none"}))).into_response()
    }
  }
}

async fn documents_document(
  State(w): State<Shared>,
  Path(id): Path<i64>,
  headers: HeaderMap,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  if let Some(refused) = keep_owned(&w, &headers, &method, &uri, &body) {
    return refused;
  }
  let mut world = w.lock().unwrap();
  if world.gone_documents.contains(&id) {
    return (StatusCode::NOT_FOUND, axum::Json(json!({"code": "not-found", "error": "not found"})))
      .into_response();
  }
  if method == Method::GET {
    let labels = world.kept_labels.get(&id).cloned().unwrap_or_else(|| json!({}));
    return axum::Json(json!({"id": id, "labels": labels})).into_response();
  }
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  if let Some(html) = asked["html"].as_str() {
    world.kept_pages.insert(id, html.to_owned());
  }
  world.kept_labels.insert(id, asked["labels"].clone());
  axum::Json(json!({"ok": true})).into_response()
}

async fn documents_attach(
  State(w): State<Shared>,
  Path(id): Path<i64>,
  headers: HeaderMap,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  use base64::Engine;
  if let Some(refused) = keep_owned(&w, &headers, &method, &uri, &body) {
    return refused;
  }
  let mut world = w.lock().unwrap();
  if method == Method::GET {
    let items: Vec<Value> = world
      .attachments
      .iter()
      .filter(|kept| kept.document == id)
      .map(|kept| json!({"id": kept.id, "documentId": kept.document, "name": kept.name, "mediaType": kept.media_type, "role": kept.role}))
      .collect();
    return axum::Json(json!({"items": items, "more": false})).into_response();
  }
  let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
  let name = asked["name"].as_str().unwrap_or_default().to_string();
  if world.attachments.iter().any(|kept| kept.document == id && kept.name == name) {
    return (
      StatusCode::BAD_REQUEST,
      axum::Json(json!({"code": "bad-request", "error": "a name kept"})),
    )
      .into_response();
  }
  let bytes = base64::engine::general_purpose::STANDARD
    .decode(asked["content"].as_str().unwrap_or_default())
    .unwrap_or_default();
  let next = world.attachments.len() as i64 + 1;
  world.attachments.push(Attached {
    document: id,
    id: next,
    name: name.clone(),
    media_type: asked["mediaType"].as_str().unwrap_or_default().to_string(),
    role: asked["role"].as_str().map(str::to_string),
    bytes,
  });
  (StatusCode::CREATED, axum::Json(json!({"id": next, "documentId": id, "name": name}))).into_response()
}

async fn documents_attachment(
  State(w): State<Shared>,
  Path((id, attachment)): Path<(i64, i64)>,
  headers: HeaderMap,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  if let Some(refused) = keep_owned(&w, &headers, &method, &uri, &body) {
    return refused;
  }
  let world = w.lock().unwrap();
  match world.attachments.iter().find(|kept| kept.document == id && kept.id == attachment) {
    Some(kept) => {
      ([(axum::http::header::CONTENT_TYPE, kept.media_type.clone())], kept.bytes.clone()).into_response()
    }
    None => {
      (StatusCode::NOT_FOUND, axum::Json(json!({"code": "not-found", "error": "none"}))).into_response()
    }
  }
}

async fn documents_shares(
  State(w): State<Shared>,
  headers: HeaderMap,
  method: Method,
  uri: Uri,
  body: Bytes,
) -> Response {
  if let Some(refused) = keep_owned(&w, &headers, &method, &uri, &body) {
    return refused;
  }
  let mut world = w.lock().unwrap();
  if method == Method::GET {
    let asked = uri
      .query()
      .unwrap_or_default()
      .trim_start_matches("documentId=")
      .parse::<i64>()
      .unwrap_or(0);
    let items: Vec<Value> = world
      .shares
      .iter()
      .filter(|(document, _)| *document == asked)
      .map(|(_, url)| json!({"token": "abcdefgh", "url": url}))
      .collect();
    return axum::Json(json!({"items": items, "more": false})).into_response();
  }
  world.shares_made += 1;
  let document = serde_json::from_slice::<Value>(&body).unwrap_or_default()["documentId"]
    .as_i64()
    .unwrap_or(0);
  let url = format!("https://share.example/d{document}");
  world.shares.push((document, url.clone()));
  (StatusCode::CREATED, axum::Json(json!({"token": "abcdefgh", "url": url}))).into_response()
}

pub fn documents(world: Shared) -> Router {
  Router::new()
    .route("/documents", get(documents_list).post(documents_list))
    .route("/documents/{id}", get(documents_document).patch(documents_document))
    .route("/documents/{id}/attachments", get(documents_attach).post(documents_attach))
    .route("/documents/{id}/attachments/{attachment}", get(documents_attachment))
    .route("/documents/{id}/content", get(documents_content))
    .route("/shares", get(documents_shares).post(documents_shares))
    .with_state(world)
}
