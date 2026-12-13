//! The daemon's own token: minted as `sk-bmo-` and its random part, so the platform's secret shapes find it
//! by its prefix, while a bare token written before stays the one the daemon reads and lets in.

use crate::support;

use regex::Regex;
use research_server::App;
use research_server::config::Settings;
use research_server::daemon::{TOKEN_PREFIX, token};
use research_server::store::Store;

fn settings() -> Settings {
  let mut settings = Settings::read("").unwrap();
  settings.data_root = support::scratch();
  settings
}

#[test]
fn a_fresh_token_carries_the_prefix_and_is_found_by_the_sk_key_shape() {
  let settings = settings();
  let minted = token(&settings).unwrap();
  assert_eq!(TOKEN_PREFIX, "sk-bmo-");
  let random = minted.strip_prefix(TOKEN_PREFIX).expect("the token begins with the prefix");
  assert_eq!(random.len(), 64);
  assert!(random.chars().all(|c| c.is_ascii_hexdigit()), "{random}");
  // The secret-shapes crate's sk-key shape, as its pattern reads; another repository's crate is no
  // dependency here, so the shape is matched by its pattern.
  let shape = Regex::new(r"(?-u:\b)sk-[A-Za-z0-9_-]{20,}").unwrap();
  let found: Vec<&str> = shape.find_iter(&minted).map(|m| m.as_str()).collect();
  assert_eq!(found, [minted.as_str()]);
  assert_eq!(std::fs::read_to_string(settings.token_path()).unwrap(), minted);
}

#[tokio::test]
async fn a_bare_token_written_before_is_kept_and_let_in() {
  let settings = settings();
  let bare = "0123456789abcdef".repeat(4);
  std::fs::write(settings.token_path(), format!("{bare}\n")).unwrap();
  let read = token(&settings).unwrap();
  assert_eq!(read, bare);
  let store = Store::open(&settings.store_dir()).unwrap();
  let app = App::new(settings, store, read).unwrap();
  let base = support::serve(research_server::routes::router(app)).await;
  let health = format!("{base}/health");
  let let_in = reqwest::Client::new().get(&health).bearer_auth(&bare).send().await.unwrap();
  assert!(let_in.status().is_success(), "{}", let_in.status());
  let refused = reqwest::Client::new()
    .get(&health)
    .bearer_auth(format!("{TOKEN_PREFIX}{bare}"))
    .send()
    .await
    .unwrap();
  // Another bearer is asked of the account service as a unit's key, and none is named here.
  assert_eq!(refused.status(), reqwest::StatusCode::BAD_GATEWAY);
}
