//! The owner records the account service holds (bmo-app-sdk's `docs/attach.md`): read for the person calling
//! on an owner's presets, and followed so that each owner's room is paired with its presets and a deleted owner
//! keeps nothing here (`docs/api.md`, 「Owner records」).

use std::sync::Arc;

use bmo_app_attach::{Account, Follower, OwnerChange, OwnerRead, Pace};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::App;
use crate::declared::own_key;
use crate::store::Refusal;

/// The account service under this unit's key.
fn account(app: &App) -> Result<Account, String> {
  let web = app.peers.accounts()?;
  let key = own_key(&app.settings)?;
  Ok(Account::new(&web.address, &web.token.unwrap_or_default(), &key))
}

/// The record of the owner `label` with what `person` may do with it; none where it was never stated or has
/// been deleted.
pub async fn read(app: &App, label: &str, person: i64) -> Result<Option<OwnerRead>, String> {
  // The client writes the label into the path as it is handed.
  let segment = utf8_percent_encode(label, NON_ALPHANUMERIC).to_string();
  let record = account(app)?.owner(&segment, person).await.map_err(|why| why.to_string())?;
  Ok(record.filter(|record| !record.deleted))
}

/// The follower of the owner records over this unit's store.
struct Kept(Arc<App>);

impl Follower for Kept {
  async fn after(&self) -> Result<i64, String> {
    self.0.store.followed_owners()
  }

  async fn apply(&self, record: &OwnerChange) -> Result<(), String> {
    let applied = if record.deleted {
      self.0.store.remove_owner(&record.owner)
    } else {
      // A room that is no chat id of this unit's receiver is none of its researches'.
      let rooms: Vec<i64> = record.room.iter().filter_map(|room| room.parse().ok()).collect();
      self.0.store.change_owned(&record.owner, None, Some(&rooms))
    };
    applied.map_err(|refusal| match refusal {
      Refusal::NotFound(why) | Refusal::Conflict(why) | Refusal::Failed(why) => why,
    })
  }

  async fn keep(&self, revision: i64) -> Result<(), String> {
    self.0.store.keep_followed_owners(revision)
  }
}

/// Follows the owner records for as long as the daemon runs. An account service named nowhere or a missing key
/// is said once, and nothing is asked.
pub async fn follow(app: Arc<App>, pace: Pace) {
  match account(&app) {
    Ok(account) => account.follow(&Kept(app), pace).await,
    Err(why) => eprintln!("bmo-research: the owner records are not followed: {why}"),
  }
}
