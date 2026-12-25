//! The research settings, read, changed and refused, and the retired key an ask is refused for.

use super::*;

#[tokio::test]
async fn the_research_settings_are_read_changed_and_refused_where_they_do_not_stand() {
  let (ground, base, client) = served().await;
  let read = client.research_settings().await.unwrap();
  assert_eq!(
    (read.source.as_str(), read.branch_role.as_str(), read.strategy.as_str()),
    ("default", "voyager", "direct-then-browser")
  );
  let keys: Vec<&str> = read.keys.iter().map(|k| k.key.as_str()).collect();
  assert_eq!(keys, ["search", "references"]);
  assert_eq!(read.keys[0].branches, 3);
  assert_eq!(
    (read.verify_provider.as_str(), read.verify_model.as_str()),
    ("claude-code", "claude-sonnet-5-5")
  );
  assert_eq!(read.engines.unwrap()[0].name, "example-engine");
  let issued = &ground.asked_path("tool-host", "POST", "/tool-sessions")[0].body;
  assert_eq!(issued["namespaces"], json!([]));
  assert_eq!(issued["slots"], json!(["common/search-engines"]));
  assert!(issued.get("ttlMs").is_none(), "the record stands until its call ends: {issued}");
  assert!(issued["variables"]["BMO_DATA_DIR"].as_str().is_some());
  assert_eq!(ground.asked_path("tool-host", "DELETE", "/tool-sessions/tool-session-1").len(), 1);

  let changed = client
    .set_research_settings(&ResearchSettingsChange {
      branch_role: Some("scout".into()),
      host_interval_ms: Some(Some(250)),
      verify_provider: Some(String::new()),
      verify_model: Some("tester-model".into()),
      keys: Some(vec![ResearchKeySettings {
        key: "search".into(),
        branches: 2,
        pages: None,
        branch_pages: Some(5),
      }]),
      ..ResearchSettingsChange::default()
    })
    .await
    .unwrap();
  assert_eq!(
    (changed.source.as_str(), changed.branch_role.as_str(), changed.host_interval_ms),
    ("set", "scout", Some(250))
  );
  let search = changed.keys.iter().find(|k| k.key == "search").unwrap();
  assert_eq!((search.branches, search.pages, search.branch_pages), (2, Some(20), Some(5)));
  let again = client.research_settings().await.unwrap();
  assert_eq!(again.keys, changed.keys);
  assert_eq!((again.verify_provider.as_str(), again.verify_model.as_str()), ("", "tester-model"));

  let (_, said) =
    raw(&base, reqwest::Method::PUT, "/research-settings", json!({"hostIntervalMs": null})).await;
  assert!(said["hostIntervalMs"].is_null(), "null returns to the web tools' default");
  for body in [
    json!({"branchRole": "nobody"}),
    json!({"strategy": "guess"}),
    json!({"engineIntervalMs": -1}),
    json!({"keys": [{"key": "search:deep", "branches": 1}]}),
    json!({"keys": [{"key": "browse", "branches": 1}]}),
  ] {
    let (status, said) = raw(&base, reqwest::Method::PUT, "/research-settings", body.clone()).await;
    assert_eq!(
      (status, said["code"].as_str()),
      (StatusCode::BAD_REQUEST, Some("bad-request")),
      "{body}"
    );
  }
}

#[tokio::test]
async fn the_settings_answer_why_the_engines_are_unread_where_nothing_reads_them() {
  let (ground, _, client) = served().await;
  ground.world.lock().unwrap().unfilled_tools.push("common/search-engines".into());

  let read = client.research_settings().await.unwrap();
  assert!(read.engines.is_none());
  assert_eq!(read.engines_unread.as_deref(), Some("nothing reads the search engines' state"));
}

#[tokio::test]
async fn settings_kept_before_the_checking_road_read_with_its_default() {
  let (ground, _, client) = served().await;
  let kept = json!({"branchRole": "scout", "strategy": "direct-only", "hostIntervalMs": null,
    "engineIntervalMs": null, "keys": {"search": {"branches": 5, "pages": 20, "branch_pages": 6}}});
  ground.app.store.keep_research_settings(&kept.to_string()).unwrap();

  let read = client.research_settings().await.unwrap();
  assert_eq!(
    (read.source.as_str(), read.branch_role.as_str(), read.keys[0].branches),
    ("set", "scout", 5)
  );
  assert_eq!(
    (read.verify_provider.as_str(), read.verify_model.as_str()),
    ("claude-code", "claude-sonnet-5-5")
  );
}

#[tokio::test]
async fn the_retired_browse_key_is_refused_and_answers_what_the_keys_are() {
  let (_ground, base, _client) = served().await;
  let (status, said) = raw(
    &base,
    reqwest::Method::POST,
    "/research-runs",
    json!({"key": "browse", "query": "Open the page."}),
  )
  .await;
  assert_eq!(
    (status, said["code"].as_str()),
    (StatusCode::BAD_REQUEST, Some("bad-request")),
    "{said}"
  );
  assert!(said["error"].as_str().unwrap().contains("search"), "{}", said["error"]);
  assert!(!said["error"].as_str().unwrap().contains("browse:"), "{}", said["error"]);
}
