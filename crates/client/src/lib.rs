//! The research unit's types and client, as `docs/api.md` states them.
//!
//! The daemon keeps a queue of things to research by category: the categories and their recipients, the
//! sources it reads, the items it queued, the tries it asked of the runner, the stack an advisory is judged
//! on and the facts the briefs kept; and the runner's research runs, their branches and their settings.

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A failure, in the wire format's one error shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Failure {
  pub code: String,
  pub error: String,
}

/// The header naming the account a call acts for, its number in decimal.
pub const OWNER_KEY: &str = "Owner-Key";

/// The header naming the organisation unit a call acts for, its number in decimal.
pub const OWNER_UNIT: &str = "Owner-Unit";

/// Whom work is asked for (`docs/api.md`, 「The wire format」): an account or an organisation unit, each by
/// its number. A call naming neither owns nothing: it reaches nothing and makes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Owner {
  Account(i64),
  Unit(i64),
}

impl Owner {
  /// The header the owner is named in and its value.
  pub fn header(&self) -> (&'static str, String) {
    match self {
      Owner::Account(account) => (OWNER_KEY, account.to_string()),
      Owner::Unit(unit) => (OWNER_UNIT, unit.to_string()),
    }
  }

  /// The owner an account and a unit, as written, name: none where neither is written, an empty one counted
  /// as unwritten; refused where both are, or where one is no positive whole number.
  pub fn named(account: Option<&str>, unit: Option<&str>) -> Result<Option<Owner>, String> {
    match (written(account), written(unit)) {
      (None, None) => Ok(None),
      (Some(_), Some(_)) => Err(format!("{OWNER_KEY} and {OWNER_UNIT} are both named; a call names one")),
      (Some(account), None) => number(OWNER_KEY, account).map(|n| Some(Owner::Account(n))),
      (None, Some(unit)) => number(OWNER_UNIT, unit).map(|n| Some(Owner::Unit(n))),
    }
  }
}

fn written(value: Option<&str>) -> Option<&str> {
  value.map(str::trim).filter(|value| !value.is_empty())
}

fn number(name: &str, value: &str) -> Result<i64, String> {
  value
    .parse::<i64>()
    .ok()
    .filter(|n| *n > 0)
    .ok_or_else(|| format!("{name} {value} is no positive whole number"))
}

/// The daemon's readiness and version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Health {
  pub ready: bool,
  pub reason: Option<String>,
  pub version: String,
}

/// How many of the daemon's records name a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoomHeld {
  pub rows: i64,
}

/// What an account or a unit keeps here, by kind, as its removal would take it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemovalCounts {
  pub counts: std::collections::BTreeMap<String, i64>,
}

/// What a removal passed on or left naming no owner, by kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Removal {
  pub removed: std::collections::BTreeMap<String, i64>,
}

/// A list, one page of it: the items and whether more stand past the last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Page<T> {
  pub items: Vec<T>,
  pub more: bool,
}

/// Whether the loop runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Running {
  Running,
  Stopped,
}

impl Running {
  pub fn as_str(self) -> &'static str {
    match self {
      Running::Running => "running",
      Running::Stopped => "stopped",
    }
  }

  pub fn parse(word: &str) -> Option<Running> {
    match word {
      "running" => Some(Running::Running),
      "stopped" => Some(Running::Stopped),
      _ => None,
    }
  }
}

/// One category's state and its part of the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryState {
  pub category_name: String,
  pub state: Running,
  /// its items in the queue for a place
  pub waiting_count: i64,
  /// its items carried by a try whose run holds a place
  pub running_count: i64,
  /// its items whose page is finished before they are told
  pub finishing_count: i64,
  /// its items stuck past their retries, still asked on every retry wait
  pub stuck_count: i64,
}

/// Why a place asked is not let in now: it waits for the card master to grant its engine's card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum HoldReason {
  WaitingCard,
}

impl HoldReason {
  pub fn as_str(self) -> &'static str {
    match self {
      HoldReason::WaitingCard => "waiting-card",
    }
  }
}

/// A place asked that waits for its engine now (`docs/api.md`, 「The engine」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hold {
  pub reason: HoldReason,
  /// the request key of the place that waits
  pub place: String,
  /// the running categories on the place's road, whose tries it may take
  pub category_names: Vec<String>,
  /// the registration the place's road goes out on
  pub registration: String,
  /// the card service whose card it waits for
  pub service_name: String,
  /// the card demand it waits on; null until the master has answered the ask
  pub demand_id: Option<i64>,
  /// the master's reason the card waits (`starting`, `in-use`, `held` or `start-failed`); null where it gave
  /// none
  pub cause: Option<String>,
  /// the master's sentence for that reason
  pub cause_text: Option<String>,
  /// epoch milliseconds; when the demand was asked
  pub since: i64,
  /// whether the owner's room was told the engine has not come
  pub reported: bool,
}

impl Hold {
  /// The hold in one English line: which place waits for which service's card, for which categories, and why
  /// where the master said.
  pub fn line(&self) -> String {
    let why = match (&self.cause_text, &self.cause) {
      (Some(text), _) if !text.trim().is_empty() => format!(": {}", text.trim()),
      (_, Some(cause)) => format!(" ({cause})"),
      _ => String::new(),
    };
    let told = if self.reported { "; the owner's room was told it has not come" } else { "" };
    format!(
      "a place for {} waits for a {} card for {}{why}{told}",
      self.category_names.join(", "),
      self.service_name,
      self.registration
    )
  }
}

/// The daemon's state: stopped where every category is stopped, each category's, and the places that wait
/// for their engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DaemonState {
  pub state: Running,
  /// epoch milliseconds; the latest change of any category's state, null where none was changed
  pub changed_at: Option<i64>,
  pub categories: Vec<CategoryState>,
  pub holds: Vec<Hold>,
}

/// A change of the daemon's state, for every category or for the one named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StateChange {
  pub state: Running,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub category_name: Option<String>,
}

/// What a run of a category's items is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CategoryShape {
  ManualOrInvestigation,
  Advisory,
  Brief,
  Topic,
}

impl CategoryShape {
  pub fn as_str(self) -> &'static str {
    match self {
      CategoryShape::ManualOrInvestigation => "manual-or-investigation",
      CategoryShape::Advisory => "advisory",
      CategoryShape::Brief => "brief",
      CategoryShape::Topic => "topic",
    }
  }

  pub fn parse(word: &str) -> Option<CategoryShape> {
    [
      CategoryShape::ManualOrInvestigation,
      CategoryShape::Advisory,
      CategoryShape::Brief,
      CategoryShape::Topic,
    ]
    .into_iter()
    .find(|shape| shape.as_str() == word)
  }

  /// Whether a category of this shape is gathered into one run on its own period, rather than run an item
  /// at a time.
  pub fn gathers(self) -> bool {
    matches!(self, CategoryShape::Brief | CategoryShape::Topic)
  }
}

/// The calendar a topic's dated findings are written to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CalendarTarget {
  /// `mine` or `organization`
  pub realm: String,
  pub calendar_id: String,
}

/// A category (`docs/design.md`, 「Categories」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Category {
  pub name: String,
  pub purpose: String,
  pub shape: CategoryShape,
  pub cadence_minutes: i64,
  /// for a `brief` or a `topic` category, how often it is gathered into one run
  pub gather_minutes: Option<i64>,
  /// its road; null where it names none
  pub provider: Option<String>,
  pub model: Option<String>,
  /// a `topic` category's own question; null for another shape
  pub instruction: Option<String>,
  /// the calendar a `topic` category's dated findings are written to; null where it writes none
  pub calendar: Option<CalendarTarget>,
  /// the node preset its deep dives are mapped by; null where it names none
  pub preset: Option<String>,
  pub state: Running,
  pub state_at: Option<i64>,
  pub created_at: i64,
}

/// A category asked to be registered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewCategory {
  pub name: String,
  pub purpose: String,
  pub shape: CategoryShape,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cadence_minutes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub gather_minutes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub instruction: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub calendar: Option<CalendarTarget>,
  /// the node preset its deep dives are mapped by
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub preset: Option<String>,
}

/// A change of a category; a field left out keeps what it holds, an empty road names none, an
/// empty preset names none, and a calendar given as null stops a topic writing to one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub purpose: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cadence_minutes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub gather_minutes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub instruction: Option<String>,
  /// left out keeps the calendar, null takes it away
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "named_or_null")]
  #[schemars(with = "Option<CalendarTarget>")]
  pub calendar: Option<Option<CalendarTarget>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub preset: Option<String>,
}

// A field a change may name as null: left out is none, null is `Some(None)`.
fn named_or_null<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
  D: serde::Deserializer<'de>,
  T: Deserialize<'de>,
{
  Option::<T>::deserialize(deserializer).map(Some)
}

/// Whether a recipient is a room or an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RecipientKind {
  Room,
  Agent,
}

impl RecipientKind {
  pub fn as_str(self) -> &'static str {
    match self {
      RecipientKind::Room => "room",
      RecipientKind::Agent => "agent",
    }
  }
}

/// Who hears a category's notices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Recipient {
  pub id: i64,
  pub category_name: String,
  pub kind: RecipientKind,
  pub room_id: Option<i64>,
  pub agent_name: Option<String>,
  /// `owner` or `added`
  pub origin: String,
  pub added_at: i64,
}

/// A recipient asked to be added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewRecipient {
  pub kind: RecipientKind,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
}

/// A row of the stack inventory, its owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StackRow {
  pub id: i64,
  pub component: String,
  pub version: Option<String>,
  pub place: Option<String>,
  pub repository: Option<String>,
  pub worker: Option<String>,
  pub added_at: i64,
}

/// A stack row asked to be added.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewStackRow {
  pub component: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub version: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub place: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub worker: Option<String>,
}

/// A figure a brief kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
  pub id: i64,
  pub name: String,
  pub value: String,
  pub unit: Option<String>,
  pub as_of: Option<String>,
  pub source_address: Option<String>,
  /// the research run whose brief held it
  pub run_id: Option<i64>,
  pub document_id: Option<i64>,
  pub created_at: i64,
}

/// The words an item must carry and the words that rule it out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Filter {
  #[serde(default)]
  pub require: Vec<String>,
  #[serde(default)]
  pub exclude: Vec<String>,
}

/// A registered source (`docs/sources.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Source {
  pub id: i64,
  pub category_name: String,
  pub kind: String,
  pub address: String,
  pub query: Option<String>,
  /// a `page` source's link pattern, null for another kind
  pub pattern: Option<String>,
  /// how a `page` source's listing is read, `direct` or `browser`; null for another kind
  pub strategy: Option<String>,
  pub filter: Filter,
  pub every_minutes: Option<i64>,
  pub limit: i64,
  /// readings failed since the last that did not
  pub failure_count: i64,
  /// the last reading's failure sentence, null when it succeeded
  pub last_error: Option<String>,
  /// epoch milliseconds of the last reading, failed or not
  pub read_at: Option<i64>,
  pub created_at: i64,
  pub changed_at: i64,
  /// readings made, failed or not
  pub scan_count: i64,
  /// candidates the last reading that succeeded turned up past the filter
  pub last_yield: Option<i64>,
  /// of those, the ones kept as new, each waiting for a slot in the queue
  pub last_taken: Option<i64>,
}

/// A source asked to be registered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewSource {
  pub category_name: String,
  pub kind: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
  /// which links of a `page` source's listing are posts: a path prefix, else a regular expression
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub pattern: Option<String>,
  /// how a `page` source's listing is read: `direct` or `browser`
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub strategy: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub filter: Option<Filter>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub every_minutes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// A change of a source; a field left out keeps what it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
  /// which links of a `page` source's listing are posts: a path prefix, else a regular expression
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub pattern: Option<String>,
  /// how a `page` source's listing is read: `direct` or `browser`
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub strategy: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub filter: Option<Filter>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub every_minutes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// The shape an item's research run is asked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
  Manual,
  Investigation,
  Advisory,
  Brief,
  Topic,
}

impl Shape {
  pub fn as_str(self) -> &'static str {
    match self {
      Shape::Manual => "manual",
      Shape::Investigation => "investigation",
      Shape::Advisory => "advisory",
      Shape::Brief => "brief",
      Shape::Topic => "topic",
    }
  }

  pub fn parse(word: &str) -> Option<Shape> {
    [Shape::Manual, Shape::Investigation, Shape::Advisory, Shape::Brief, Shape::Topic]
      .into_iter()
      .find(|shape| shape.as_str() == word)
  }
}

/// An item's place in its life (`docs/api.md`, 「queue」): `skipped` stands for an advisory the run judged
/// outside its owner's age floor before researching it, with no document and no notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ItemState {
  Waiting,
  Running,
  Finishing,
  Reported,
  Fit,
  Stuck,
  Taken,
  Dismissed,
  Skipped,
}

impl ItemState {
  pub const ALL: [ItemState; 9] = [
    ItemState::Waiting,
    ItemState::Running,
    ItemState::Finishing,
    ItemState::Reported,
    ItemState::Fit,
    ItemState::Stuck,
    ItemState::Taken,
    ItemState::Dismissed,
    ItemState::Skipped,
  ];

  pub fn as_str(self) -> &'static str {
    match self {
      ItemState::Waiting => "waiting",
      ItemState::Running => "running",
      ItemState::Finishing => "finishing",
      ItemState::Reported => "reported",
      ItemState::Fit => "fit",
      ItemState::Stuck => "stuck",
      ItemState::Taken => "taken",
      ItemState::Dismissed => "dismissed",
      ItemState::Skipped => "skipped",
    }
  }

  pub fn parse(word: &str) -> Option<ItemState> {
    ItemState::ALL.into_iter().find(|state| state.as_str() == word)
  }
}

/// What an item came from (`docs/api.md`, 「queue」): a source's scan, the owner's ask, or an ask made from an
/// earlier research.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OriginKind {
  Source,
  Asked,
  FollowUp,
}

impl OriginKind {
  pub fn as_str(self) -> &'static str {
    match self {
      OriginKind::Source => "source",
      OriginKind::Asked => "asked",
      OriginKind::FollowUp => "follow-up",
    }
  }

  pub fn parse(word: &str) -> Option<OriginKind> {
    [OriginKind::Source, OriginKind::Asked, OriginKind::FollowUp]
      .into_iter()
      .find(|kind| kind.as_str() == word)
  }
}

/// Where an item came from; the fields its kind does not use are null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
  pub kind: OriginKind,
  /// for `source`: the source that found it, by its kind and what it reads; null where it no longer stands
  pub source: Option<String>,
  /// the words the ask was made with: the owner's for `asked`, why it was asked for `follow-up`
  pub because: Option<String>,
  /// for `follow-up`: the item it follows from
  pub item_id: Option<i64>,
  /// for `follow-up`: the document it follows from
  pub document_id: Option<i64>,
  /// for `follow-up`: that document's title, as it stood when the ask was made
  pub title: Option<String>,
  /// for `follow-up`: that document's live link, as it stood when the ask was made
  pub share_url: Option<String>,
}

/// One thing in the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Item {
  pub id: i64,
  pub category_name: String,
  pub key: String,
  pub name: String,
  pub maker: Option<String>,
  pub address: Option<String>,
  /// `model`, `paper`, `release`, `entry`, or `asked` for an ask
  pub kind: String,
  pub shape: Shape,
  pub source_id: Option<i64>,
  pub asked: bool,
  pub origin: Origin,
  pub priority: i64,
  pub state: ItemState,
  pub tries: i64,
  pub retry_at: Option<i64>,
  /// the research run of the latest try
  pub run_id: Option<i64>,
  pub document_id: Option<i64>,
  /// the head the run gave its document, in English
  pub title: Option<String>,
  pub description: Option<String>,
  /// the document's live link
  pub share_url: Option<String>,
  /// the languages the document's page holds, Korean first; empty before a document is filed
  pub languages: Vec<String>,
  /// the languages whose narration the document's page plays, Korean first
  pub narrations: Vec<String>,
  /// what the document's page still lacks before its report is told: `korean`, `narration-ko`,
  /// `narration-en`; empty where it lacks nothing
  pub pending: Vec<String>,
  /// when what the page lacks is asked again, or none where nothing is pending
  pub pending_retry_at: Option<i64>,

  pub fit: bool,
  /// the repositories and hosts an advisory touches
  pub touches: Option<String>,
  /// the heading of the document's plan section
  pub plan: Option<String>,
  /// the job item the chat agent filed for it
  pub job_item_id: Option<i64>,
  /// the job item filed for the repair worker while it is stuck, to fix the cause
  pub repair_item_id: Option<i64>,
  /// why its latest try failed or was interrupted: that try's outcome, not how the item stands now
  pub error: Option<String>,
  /// when the try `error` names ended
  pub error_at: Option<i64>,
  pub found_at: i64,
  pub created_at: i64,
  pub changed_at: i64,
}

/// A thing the owner asks for by its name and its maker's address, and, for a follow-up, the earlier research
/// it follows from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
  pub name: String,
  pub address: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub category_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub shape: Option<Shape>,
  /// the words the ask is made with: why it is asked
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub because: Option<String>,
  /// for a follow-up: the item it follows from
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_item_id: Option<i64>,
  /// for a follow-up: the document it follows from
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_document_id: Option<i64>,
}

/// A change of an item: dismiss it, mark it taken, or ask a stuck one again by `state`, or move it to the front.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<ItemState>,
  /// with `taken`: the job item the chat agent filed
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_item_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub front: Option<bool>,
}

/// The daemon's record of one try of an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Run {
  pub id: i64,
  pub category_name: String,
  pub item_id: i64,
  pub item_ids: Vec<i64>,
  #[serde(rename = "try")]
  pub attempt: i64,
  pub run_id: Option<i64>,
  /// `running`, `closed`, `refused`, `cut` or `failed`
  pub state: String,
  pub outcome: Option<String>,
  pub error: Option<String>,
  pub started_at: i64,
  pub ended_at: Option<i64>,
}

/// A research asked of the runner (`docs/api.md`, 「research runs」).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchRunAsk {
  /// `search`, or `references` for the drawing service's dossier
  pub key: String,
  pub query: String,
  /// the language a room's research is written and narrated in: `ko` or `en`, the question's script where
  /// none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asker: Option<String>,
  /// the search's options as text, or a `references` run's as an object (or the same JSON as a string)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub options: Option<serde_json::Value>,
  /// the room the result is told to; the owner's private room where none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room_id: Option<i64>,
  /// the provider the run goes out on, named only with its model; where a model alone is named, the one an
  /// agent of its role holds that model under; its role's first seat's where neither is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  /// the model the run goes out on; its role's first seat's where none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// the supervisor whose turn asked the research, which the `research/run` tool reads off the calling session's
  /// record and never off what the model wrote; none for a research no supervisor asked
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asked_by: Option<String>,
  /// the node preset the run's mind map is made from
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub preset: Option<String>,
  /// the keys of the preset's optional nodes this run takes
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub include: Vec<String>,
}

/// Where a research run stands: `waiting` while no road of its role can carry it, or its card is not granted
/// yet, `running` once a session of it has started, and `closed` once it came to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ResearchRunState {
  Waiting,
  Running,
  Closed,
}

impl ResearchRunState {
  pub fn as_str(self) -> &'static str {
    match self {
      ResearchRunState::Waiting => "waiting",
      ResearchRunState::Running => "running",
      ResearchRunState::Closed => "closed",
    }
  }

  pub fn parse(word: &str) -> Option<ResearchRunState> {
    [ResearchRunState::Waiting, ResearchRunState::Running, ResearchRunState::Closed]
      .into_iter()
      .find(|state| state.as_str() == word)
  }
}

/// A research run as it was asked: its id, its key, its state and the road of the first seat it was read
/// for, which it goes out on unless no road of its role can carry it then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchRun {
  pub run_id: i64,
  pub key: String,
  pub state: ResearchRunState,
  pub provider: String,
  pub model: String,
}

/// One research run as the runner's ledger holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchRunView {
  pub run_id: i64,
  pub key: String,
  pub query: String,
  pub asker: Option<String>,
  /// the supervisor whose turn asked it; null for a research no supervisor asked
  #[serde(default)]
  pub asked_by: Option<String>,
  pub room_id: Option<i64>,
  pub provider: String,
  pub model: String,
  pub state: ResearchRunState,
  /// `answered`, `failed` or `cut`; null while the run is open
  pub outcome: Option<String>,
  /// epoch milliseconds
  pub started_at: i64,
  /// epoch milliseconds
  pub finished_at: Option<i64>,
  pub document_id: Option<i64>,
  /// the filed document's share link
  pub link: Option<String>,
  pub error: Option<String>,
  /// how many branches it opened
  pub branches: i64,
  /// the names of the agency turns it went out under
  pub turns: Vec<String>,
  /// the languages whose narration its document plays
  #[serde(default)]
  pub narrations: Vec<String>,
  /// what its document still lacks, its room told once it lacks nothing
  #[serde(default)]
  pub pending: Vec<String>,
}

/// One line of a research run's log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchLogLine {
  pub id: i64,
  pub run_id: i64,
  /// epoch milliseconds
  pub at: i64,
  /// `asked`, `admitted`, `resumed`, `answer`, `round`, `branch`, `whole`, `narration`, `filed`, `told` or `ended`
  pub kind: String,
  pub text: String,
}

/// A research run's log, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResearchLog {
  pub items: Vec<ResearchLogLine>,
}

/// A branch asked of a research run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BranchAsk {
  /// the research run's id
  pub run: i64,
  pub angle: String,
}

/// How a branch ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BranchState {
  Completed,
  Failed,
}

/// A branch at its end: its index in its run, how it ended, what it wrote and why it failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BranchEnd {
  /// counted from 1 per run
  pub index: i64,
  pub state: BranchState,
  pub notes: String,
  pub reason: Option<String>,
}

/// One research key's settings: its branches and its budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchKeySettings {
  pub key: String,
  pub branches: i64,
  /// the most pages the first answer fetches; none for no ceiling. Left out of a change, it keeps what the
  /// key holds.
  #[serde(default)]
  pub pages: Option<i64>,
  /// the most pages each branch fetches; none for no ceiling. Left out of a change, it keeps what the key
  /// holds.
  #[serde(default)]
  pub branch_pages: Option<i64>,
}

/// One search engine's state, as the web tools answer it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchEngineState {
  pub name: String,
  #[serde(default)]
  pub category: Option<String>,
  pub state: String,
  #[serde(default)]
  pub reason: Option<String>,
  #[serde(default)]
  pub observed_at: Option<i64>,
  #[serde(default)]
  pub suspended_until: Option<i64>,
}

/// What every research run is held to, and the search engines' state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchSettings {
  /// the role a branch's session is started as
  pub branch_role: String,
  /// `direct-then-browser`, `browser-first` or `direct-only`
  pub strategy: String,
  /// null where the web tools' default stands
  pub host_interval_ms: Option<i64>,
  /// null where the web tools' default stands
  pub engine_interval_ms: Option<i64>,
  pub keys: Vec<ResearchKeySettings>,
  /// `default` where the settings file's stand, `set` once changed
  pub source: String,
  /// null where they could not be read
  pub engines: Option<Vec<SearchEngineState>>,
  /// why the engines' state could not be read, where it could not
  pub engines_unread: Option<String>,
  /// the roles a branch may be started as, by name; none where the agency did not answer
  #[serde(default)]
  pub branch_roles: Vec<String>,
}

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
  given: D,
) -> Result<Option<Option<T>>, D::Error> {
  Option::<T>::deserialize(given).map(Some)
}

/// A change to the research settings: a field left out keeps what it holds, and a gap given as null returns
/// to the web tools' default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchSettingsChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub branch_role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub strategy: Option<String>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub host_interval_ms: Option<Option<i64>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub engine_interval_ms: Option<Option<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub keys: Option<Vec<ResearchKeySettings>>,
}

/// A node every mind map of its preset holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PresetNode {
  /// lower-case letters, digits and -, once in its map
  pub key: String,
  /// its Korean name
  pub ko: String,
  /// its English name
  pub en: String,
  /// what the node holds, a line
  pub holds: String,
  /// true for a node a run takes only where its ask includes it
  #[serde(default)]
  pub optional: bool,
  /// where the editor drew it; null where it was never placed
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub x: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub y: Option<f64>,
}

/// A link from one of a preset's nodes to another, by their keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PresetLink {
  pub from: String,
  pub to: String,
  /// what the link says of the two; empty where it says nothing
  #[serde(default)]
  pub label: String,
}

/// The nodes and links of a preset, the nodes in the order a run digs into them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PresetMap {
  pub nodes: Vec<PresetNode>,
  #[serde(default)]
  pub links: Vec<PresetLink>,
}

/// A named set of nodes a research's mind map starts from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
  pub name: String,
  /// what the preset is for, a line; may be empty
  pub purpose: String,
  pub map: PresetMap,
  pub updated_at: i64,
}

/// A preset asked to stand under its name, made or replaced whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PresetPut {
  #[serde(default)]
  pub purpose: String,
  pub map: PresetMap,
}

/// The preset an owner's researches are mapped by where they name none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPresetDefault {
  pub name: String,
  /// whether it is a shared preset rather than one of the owner's own
  pub shared: bool,
}

/// What one owner's researches can be mapped by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPresets {
  /// the owner's own choice; null where the owner made none
  pub default: Option<OwnedPresetDefault>,
  /// the owner's own
  pub presets: Vec<Preset>,
  /// the shared ones no preset of the owner's shares a name with
  pub shared: Vec<Preset>,
}

/// One preset as an owner reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPreset {
  /// whether it is a shared preset rather than one of the owner's own
  pub shared: bool,
  #[serde(flatten)]
  pub preset: Preset,
}

/// A change of what is kept for an owner; a field left out keeps what it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnedPresetsChange {
  /// the owner's own preset or a shared one; null takes the choice back
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "named_or_null")]
  #[schemars(with = "Option<String>")]
  pub default: Option<Option<String>>,
  /// every room of the owner's, whose researches are mapped by the owner's presets
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rooms: Option<Vec<i64>>,
}

/// A research run's mind map as its result holds it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchRunMap {
  /// what the run is about, the middle of the map
  pub subject: String,
  pub nodes: Vec<RunMapNode>,
  pub links: Vec<PresetLink>,
}

/// One node of a research run's mind map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunMapNode {
  /// the preset node's key, else the section's name
  pub key: String,
  pub name: String,
  /// the key of the node it hangs under; none under the subject
  pub parent: Option<String>,
  /// whether the run was asked with it
  pub required: bool,
  /// whether the result holds its section
  pub stands: bool,
}

/// The unit's client, calling the routes `docs/api.md` states.
#[derive(Debug, Clone)]
pub struct ResearchClient {
  base: String,
  http: reqwest::Client,
  token: Option<String>,
  /// A bearer tried first, the token once more where it is refused.
  first: Option<String>,
  owner: Option<Owner>,
}

impl ResearchClient {
  pub fn new(base: impl Into<String>) -> ResearchClient {
    let base = base.into().trim_end_matches('/').to_string();
    // The road is the base's: the daemon's socket where one answers beside the port of its address
    // on this machine, the address itself everywhere else.
    ResearchClient {
      http: bmo_app_transport::apply(reqwest::Client::builder(), &base)
        .build()
        .expect("a client with no TLS always builds"),
      base,
      token: None,
      first: None,
      owner: None,
    }
  }

  pub fn with_token(mut self, token: impl Into<String>) -> ResearchClient {
    self.token = Some(token.into());
    self
  }

  /// The client calling under `key` first, a unit's own, and under its token once more where the daemon refuses
  /// the key.
  pub fn with_first_bearer(mut self, key: impl Into<String>) -> ResearchClient {
    self.first = Some(key.into());
    self
  }

  /// The client asking for `owner`'s work, named in its header on every call; one naming none reaches
  /// nothing.
  pub fn for_owner(mut self, owner: Option<Owner>) -> ResearchClient {
    self.owner = owner;
    self
  }

  fn req(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
    let mut r = self.http.request(method, format!("{}{}", self.base, path));
    if let Some((name, value)) = self.owner.map(|owner| owner.header()) {
      r = r.header(name, value);
    }
    r
  }

  pub async fn health(&self) -> Result<Health, String> {
    self.call(self.req(reqwest::Method::GET, "/health")).await
  }

  pub async fn state(&self) -> Result<DaemonState, String> {
    self.call(self.req(reqwest::Method::GET, "/state")).await
  }

  pub async fn set_state(&self, change: &StateChange) -> Result<DaemonState, String> {
    self.call(self.req(reqwest::Method::PATCH, "/state").json(change)).await
  }

  pub async fn categories(&self) -> Result<Page<Category>, String> {
    self.call(self.req(reqwest::Method::GET, "/categories")).await
  }

  pub async fn category(&self, name: &str) -> Result<Category, String> {
    self.call(self.req(reqwest::Method::GET, &format!("/categories/{name}"))).await
  }

  pub async fn add_category(&self, category: &NewCategory) -> Result<Category, String> {
    self.call(self.req(reqwest::Method::POST, "/categories").json(category)).await
  }

  pub async fn change_category(&self, name: &str, change: &CategoryChange) -> Result<Category, String> {
    self
      .call(self.req(reqwest::Method::PATCH, &format!("/categories/{name}")).json(change))
      .await
  }

  pub async fn remove_category(&self, name: &str) -> Result<(), String> {
    self.empty(self.req(reqwest::Method::DELETE, &format!("/categories/{name}"))).await
  }

  pub async fn recipients(&self, category: &str) -> Result<Page<Recipient>, String> {
    self
      .call(self.req(reqwest::Method::GET, &format!("/categories/{category}/recipients")))
      .await
  }

  pub async fn add_recipient(&self, category: &str, recipient: &NewRecipient) -> Result<Recipient, String> {
    self
      .call(
        self
          .req(reqwest::Method::POST, &format!("/categories/{category}/recipients"))
          .json(recipient),
      )
      .await
  }

  pub async fn remove_recipient(&self, category: &str, id: i64) -> Result<(), String> {
    self
      .empty(self.req(reqwest::Method::DELETE, &format!("/categories/{category}/recipients/{id}")))
      .await
  }

  pub async fn sources(
    &self,
    category: Option<&str>,
    after: Option<i64>,
    limit: i64,
  ) -> Result<Page<Source>, String> {
    let mut query = vec![("limit", limit.to_string())];
    if let Some(category) = category {
      query.push(("categoryName", category.to_string()));
    }
    if let Some(after) = after {
      query.push(("after", after.to_string()));
    }
    self.call(self.req(reqwest::Method::GET, "/sources").query(&query)).await
  }

  pub async fn source(&self, id: i64) -> Result<Source, String> {
    self.call(self.req(reqwest::Method::GET, &format!("/sources/{id}"))).await
  }

  pub async fn add_source(&self, source: &NewSource) -> Result<Source, String> {
    self.call(self.req(reqwest::Method::POST, "/sources").json(source)).await
  }

  pub async fn change_source(&self, id: i64, change: &SourceChange) -> Result<Source, String> {
    self
      .call(self.req(reqwest::Method::PATCH, &format!("/sources/{id}")).json(change))
      .await
  }

  pub async fn remove_source(&self, id: i64) -> Result<(), String> {
    self.empty(self.req(reqwest::Method::DELETE, &format!("/sources/{id}"))).await
  }

  /// The queue in its order, narrowed to the category and the states named where any are.
  pub async fn queue(
    &self,
    category: Option<&str>,
    states: &[ItemState],
    after: Option<i64>,
    limit: i64,
  ) -> Result<Page<Item>, String> {
    let mut query = vec![("limit", limit.to_string())];
    if let Some(category) = category {
      query.push(("categoryName", category.to_string()));
    }
    if !states.is_empty() {
      let named: Vec<&str> = states.iter().map(|s| s.as_str()).collect();
      query.push(("state", named.join(",")));
    }
    if let Some(after) = after {
      query.push(("after", after.to_string()));
    }
    self.call(self.req(reqwest::Method::GET, "/queue").query(&query)).await
  }

  pub async fn ask(&self, ask: &Ask) -> Result<Item, String> {
    self.call(self.req(reqwest::Method::POST, "/queue").json(ask)).await
  }

  pub async fn item(&self, id: i64) -> Result<Item, String> {
    self.call(self.req(reqwest::Method::GET, &format!("/queue/{id}"))).await
  }

  pub async fn change_item(&self, id: i64, change: &ItemChange) -> Result<Item, String> {
    self.call(self.req(reqwest::Method::PATCH, &format!("/queue/{id}")).json(change)).await
  }

  pub async fn runs(
    &self,
    item_id: Option<i64>,
    category: Option<&str>,
    before: Option<i64>,
    limit: i64,
  ) -> Result<Page<Run>, String> {
    let mut query = vec![("limit", limit.to_string())];
    if let Some(item_id) = item_id {
      query.push(("itemId", item_id.to_string()));
    }
    if let Some(category) = category {
      query.push(("categoryName", category.to_string()));
    }
    if let Some(before) = before {
      query.push(("before", before.to_string()));
    }
    self.call(self.req(reqwest::Method::GET, "/runs").query(&query)).await
  }

  pub async fn run(&self, id: i64) -> Result<Run, String> {
    self.call(self.req(reqwest::Method::GET, &format!("/runs/{id}"))).await
  }

  pub async fn stack(&self) -> Result<Page<StackRow>, String> {
    self.call(self.req(reqwest::Method::GET, "/stack")).await
  }

  pub async fn add_stack_row(&self, row: &NewStackRow) -> Result<StackRow, String> {
    self.call(self.req(reqwest::Method::POST, "/stack").json(row)).await
  }

  pub async fn remove_stack_row(&self, id: i64) -> Result<(), String> {
    self.empty(self.req(reqwest::Method::DELETE, &format!("/stack/{id}"))).await
  }

  pub async fn facts(
    &self,
    name: Option<&str>,
    before: Option<i64>,
    limit: i64,
  ) -> Result<Page<Fact>, String> {
    let mut query = vec![("limit", limit.to_string())];
    if let Some(name) = name {
      query.push(("name", name.to_string()));
    }
    if let Some(before) = before {
      query.push(("before", before.to_string()));
    }
    self.call(self.req(reqwest::Method::GET, "/facts").query(&query)).await
  }

  pub async fn ask_research(&self, ask: &ResearchRunAsk) -> Result<ResearchRun, String> {
    self.call(self.req(reqwest::Method::POST, "/research-runs").json(ask)).await
  }

  pub async fn research_run(&self, id: i64) -> Result<ResearchRunView, String> {
    self.call(self.req(reqwest::Method::GET, &format!("/research-runs/{id}"))).await
  }

  pub async fn stop_research_run(&self, id: i64) -> Result<ResearchRunView, String> {
    self.call(self.req(reqwest::Method::POST, &format!("/research-runs/{id}/stop"))).await
  }

  pub async fn research_map(&self, id: i64) -> Result<ResearchRunMap, String> {
    self.call(self.req(reqwest::Method::GET, &format!("/research-runs/{id}/map"))).await
  }

  pub async fn research_log(&self, id: i64) -> Result<ResearchLog, String> {
    self
      .call(self.req(reqwest::Method::GET, &format!("/research-runs/{id}/log-lines")))
      .await
  }

  pub async fn branch(&self, ask: &BranchAsk) -> Result<BranchEnd, String> {
    self.call(self.req(reqwest::Method::POST, "/branches").json(ask)).await
  }

  pub async fn research_settings(&self) -> Result<ResearchSettings, String> {
    self.call(self.req(reqwest::Method::GET, "/research-settings")).await
  }

  pub async fn set_research_settings(
    &self,
    change: &ResearchSettingsChange,
  ) -> Result<ResearchSettings, String> {
    self.call(self.req(reqwest::Method::PUT, "/research-settings").json(change)).await
  }

  pub async fn presets(&self) -> Result<Page<Preset>, String> {
    self.call(self.req(reqwest::Method::GET, "/presets")).await
  }

  pub async fn preset(&self, name: &str) -> Result<Preset, String> {
    self.call(self.req(reqwest::Method::GET, &format!("/presets/{name}"))).await
  }

  pub async fn put_preset(&self, name: &str, preset: &PresetPut) -> Result<Preset, String> {
    self
      .call(self.req(reqwest::Method::PUT, &format!("/presets/{name}")).json(preset))
      .await
  }

  pub async fn remove_preset(&self, name: &str) -> Result<(), String> {
    self.empty(self.req(reqwest::Method::DELETE, &format!("/presets/{name}"))).await
  }

  pub async fn owned_presets(&self, owner: &str) -> Result<OwnedPresets, String> {
    self.call(self.req(reqwest::Method::GET, &owned_path(owner, None))).await
  }

  pub async fn change_owned_presets(
    &self,
    owner: &str,
    change: &OwnedPresetsChange,
  ) -> Result<OwnedPresets, String> {
    self.call(self.req(reqwest::Method::PATCH, &owned_path(owner, None)).json(change)).await
  }

  pub async fn remove_owned_presets(&self, owner: &str) -> Result<(), String> {
    self.empty(self.req(reqwest::Method::DELETE, &owned_path(owner, None))).await
  }

  pub async fn owned_preset(&self, owner: &str, name: &str) -> Result<OwnedPreset, String> {
    self.call(self.req(reqwest::Method::GET, &owned_path(owner, Some(name)))).await
  }

  pub async fn put_owned_preset(
    &self,
    owner: &str,
    name: &str,
    preset: &PresetPut,
  ) -> Result<OwnedPreset, String> {
    self
      .call(self.req(reqwest::Method::PUT, &owned_path(owner, Some(name))).json(preset))
      .await
  }

  pub async fn remove_owned_preset(&self, owner: &str, name: &str) -> Result<(), String> {
    self.empty(self.req(reqwest::Method::DELETE, &owned_path(owner, Some(name)))).await
  }

  /// A research asked with `owner`'s presets, for the account or unit the client is made for.
  pub async fn ask_owned_research(&self, owner: &str, ask: &ResearchRunAsk) -> Result<ResearchRun, String> {
    let path = format!("{}/research-runs", owned_path(owner, None));
    self.call(self.req(reqwest::Method::POST, &path).json(ask)).await
  }

  // The request under the first bearer where there is one, and under the token where there is none or it is
  // refused.
  async fn sent(&self, r: reqwest::RequestBuilder) -> Result<reqwest::Response, String> {
    if let Some(first) = &self.first
      && let Some(again) = r.try_clone()
    {
      let answer = again.bearer_auth(first).send().await.map_err(|e| e.to_string())?;
      if !matches!(answer.status().as_u16(), 401 | 403) {
        return Ok(answer);
      }
    }
    let r = match &self.token {
      Some(token) => r.bearer_auth(token),
      None => r,
    };
    r.send().await.map_err(|e| e.to_string())
  }

  async fn empty(&self, r: reqwest::RequestBuilder) -> Result<(), String> {
    let resp = self.sent(r).await?;
    let status = resp.status();
    if status.is_success() {
      return Ok(());
    }
    let body = resp.text().await.unwrap_or_default();
    Err(refusal(status.as_u16(), &body))
  }

  async fn call<T: serde::de::DeserializeOwned>(&self, r: reqwest::RequestBuilder) -> Result<T, String> {
    let resp = self.sent(r).await?;
    let status = resp.status();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
      return Err(refusal(status.as_u16(), &body));
    }
    serde_json::from_str(&body).map_err(|e| format!("the answer did not read: {e}: {body}"))
  }
}

/// The path of what is kept for an owner, or of one preset there, each word one segment of it.
fn owned_path(owner: &str, name: Option<&str>) -> String {
  let segment = |word: &str| utf8_percent_encode(word, NON_ALPHANUMERIC).to_string();
  let name = name.map(|name| format!("/{}", segment(name))).unwrap_or_default();
  format!("/owned-presets/{}{name}", segment(owner))
}

/// A failure's sentence: its status, its code and its error where the body reads as the error shape.
fn refusal(status: u16, body: &str) -> String {
  let why = serde_json::from_str::<Failure>(body)
    .map(|f| format!("{}: {}", f.code, f.error))
    .unwrap_or_else(|_| body.to_string());
  format!("{status} {why}")
}
