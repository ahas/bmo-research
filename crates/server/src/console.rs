//! The console face the daemon serves (`docs/api.md`, 「The console face」), through bmo-chat's `bmo-console-face`:
//! the manifest of the bundle that holds the research screen and the owner's preset panel, over the bundle build's folder, answered
//! to the daemon's token or the key of the console the account service answers for.

use std::sync::Arc;

use async_trait::async_trait;
use bmo_console_face::{BundleFolder, Call, Console, ConsoleCredential, ConsoleFace, ConsoleFaceError};
use serde_json::{Value, json};

use crate::App;
use crate::callers::CONSOLE;
use crate::config::Settings;
use crate::relations::EDITOR;

/// The manifest fields this unit decides, as bmo-ui's console plugin contract names them.
const DECLARATION: &str = include_str!("console.json");

/// The console calling under a key of its own: the unit whose key holds `editor` on the console's standing.
struct KeyedConsole(Arc<App>);

#[async_trait]
impl Console for KeyedConsole {
  async fn admits(&self, key: &str, _call: &Call<'_>) -> bool {
    self.0.peers.caller_holds(key, EDITOR, CONSOLE, None).await.unwrap_or(false)
  }
}

/// The face over the bundle the settings' folder holds, or why it cannot be served.
pub fn face(app: &Arc<App>) -> Result<ConsoleFace, ConsoleFaceError> {
  let bundle = BundleFolder::new(&app.settings.console_folder, "bundle.js", "words.json")
    .with_stylesheet("bundle.css");
  let credential = ConsoleCredential::new(&app.token).with_console(Arc::new(KeyedConsole(app.clone())));
  ConsoleFace::new(DECLARATION, &bundle, credential)
}

/// How a console reaches the daemon, as a deployment's console probe asks for it. The credential is the daemon's
/// token, so there is no token of its own that the face refuses.
pub fn reach(settings: &Settings) -> Result<Value, String> {
  Ok(json!({
    "address": format!("http://{}", settings.listen),
    "consoleToken": settings.read_token()?,
  }))
}
