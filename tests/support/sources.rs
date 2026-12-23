//! The stand-in sources a pull reads, each serving its fixture at the path its kind asks.

use super::*;

/// A stand-in for the sources: each fixture served at the path its kind asks.
pub fn sources(world: Shared) -> Router {
  async fn answer(
    State((w, body, kind)): State<(Shared, String, &'static str)>,
    method: Method,
    uri: Uri,
  ) -> Response {
    keep(&w, "source", &method, &uri, &Bytes::new());
    ([(axum::http::header::CONTENT_TYPE, kind)], body).into_response()
  }
  Router::new()
    .route(
      "/api/models",
      get(answer).with_state((world.clone(), fixture("huggingface.json"), "application/json")),
    )
    .route(
      "/api/query",
      get(answer).with_state((world.clone(), fixture("arxiv.xml"), "application/atom+xml")),
    )
    .route(
      "/repos/example-org/example-engine/releases",
      get(answer).with_state((world.clone(), fixture("releases.json"), "application/json")),
    )
    .route("/feed.xml", get(answer).with_state((world, fixture("feed.xml"), "application/rss+xml")))
}
