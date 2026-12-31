//! What the service tells the account service it offers (bmo-app-sdk's `docs/attach.md`), stated as it serves.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use bmo_app_attach::{Account, Fill, Offer, Section, SectionDefault};
use serde_json::Value;

/// The attachment, whole.
pub fn offer() -> Offer {
  Offer {
    name: BTreeMap::from([("en".to_owned(), "Research".to_owned())]),
    icon: "i-material-symbols-account-tree-outline".to_owned(),
    links: Vec::new(),
    fills: vec![
      Fill {
        slot: "common/research".to_owned(),
        settings: Default::default(),
      },
      Fill {
        slot: "common/branches".to_owned(),
        settings: Default::default(),
      },
      Fill {
        slot: "receiver/room-holder".to_owned(),
        settings: Default::default(),
      },
    ],
    // The console asks this section of whoever opens the screen; the owner settings' panel is opened by the
    // thing it stands in.
    section: Some(Section {
      id: "research".to_owned(),
      default: SectionDefault::None,
      writes: true,
      open: vec!["/owned-presets".to_owned()],
    }),
    removal: Some("/accounts".to_owned()),
    words: removal_words(),
  }
}

/// The console bundle's words for what a removal takes, under the keys the console reads an attachment's by.
fn removal_words() -> BTreeMap<String, BTreeMap<String, String>> {
  let packs = [
    ("en", include_str!("../../../client/i18n/en.json")),
    ("ko", include_str!("../../../client/i18n/ko.json")),
    ("ja", include_str!("../../../client/i18n/ja.json")),
    ("zh-CN", include_str!("../../../client/i18n/zh-CN.json")),
  ];
  let mut words: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
  for (language, pack) in packs {
    let pack: Value =
      serde_json::from_str(pack).expect("the bundle's words are JSON, as the build read them");
    let stated = &pack["research-presets"]["removal"];
    let kinds = stated["kind"].as_object().into_iter().flatten();
    let said = kinds
      .map(|(kind, word)| (format!("removal.kind.{kind}"), word))
      .chain([("removal.unit".to_owned(), &stated["unit"])]);
    for (key, word) in said {
      if let Some(word) = word.as_str() {
        words.entry(key).or_default().insert(language.to_owned(), word.to_owned());
      }
    }
  }
  words
}

/// States the attachment of a service listening at `listening`, asking again after `pause` while the account
/// service does not answer.
pub async fn announce(
  address: &str,
  token: &str,
  key: &str,
  listening: SocketAddr,
  pause: Duration,
) -> Result<(), String> {
  Account::new(address, token, key)
    .announce_listening(listening, &offer(), pause)
    .await
    .map_err(|why| why.to_string())
}
