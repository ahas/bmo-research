//! What the unit's own design allows, declared to the account service (`relations.toml`, `docs/api.md`,
//! 「Who calls」): the unit calls under its own key once it starts, and the whole list replaces what it declared
//! before.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bmo_chain::{Chain, Designed, identity_key, read_designed};

use crate::App;
use crate::attach;
use crate::config::Settings;

/// The namespace the unit's objects and its key stand under.
pub const NAMESPACE: &str = "research";

/// The unit's relations, as the file at the repository's root states them.
pub const RELATIONS: &str = include_str!("../../../relations.toml");

/// How long the account service has to answer one declaration.
const WAIT: Duration = Duration::from_secs(30);
/// How long a declaration the account service did not take waits before it is made again.
pub const PAUSE: Duration = Duration::from_secs(5);

/// The lines of the unit's own `relations.toml`.
pub fn lines() -> Result<Vec<Designed>, String> {
  read_designed(RELATIONS)
}

/// The unit's own key, where the data root holds one.
pub fn own_key(settings: &Settings) -> Result<String, String> {
  identity_key(&settings.data_root, NAMESPACE)
}

/// The relations declared as soon as the account service answers, asked again after `pause` while it does not. An
/// account service named nowhere, a missing key or a refusal is the error.
pub async fn declare(app: &App, pause: Duration) -> Result<(), String> {
  let web = app.peers.accounts()?;
  let key = own_key(&app.settings)?;
  let token = web.token.unwrap_or_default();
  let chain = Chain::new(&web.address, &token, NAMESPACE, WAIT).with_road(bmo_app_transport::apply);

  chain.declare_when_answered(&key, &lines()?, pause).await.map_err(|why| why.to_string())
}

// The attachment of a service listening at `listening`, under the same account service the declaration goes to.
async fn attach_to(app: &App, listening: SocketAddr, pause: Duration) -> Result<(), String> {
  let web = app.peers.accounts()?;
  let token = web.token.unwrap_or_default();

  attach::announce(&web.address, &token, &own_key(&app.settings)?, listening, pause).await
}

/// The declaration made beside the serving, and the attachment stated after it: a failure is said once in the
/// journal and the unit serves all the same.
pub async fn keep_declared(app: Arc<App>, listening: SocketAddr, pause: Duration) {
  if let Err(why) = declare(&app, pause).await {
    eprintln!("bmo-research: the relations were not declared: {why}");
  }
  if let Err(why) = attach_to(&app, listening, pause).await {
    eprintln!("bmo-research: the attachment was not stated: {why}");
  }
}
