//! Who reaches what this unit keeps, as the account service's relation store answers it (`docs/design.md`,
//! 「Who reaches what」): every category, item, research run and stack row is a relation object its owner
//! owns, written as it is made, and every route asks the store whether the caller holds the relation the
//! act needs. The unit keeps no permission rule of its own: a call naming no owner owns nothing and reaches
//! nothing, and an unanswered check allows nothing.

use bmo_research_client::Owner;
use serde_json::{Value, json};

use crate::App;
use crate::peers::Unwritten;

/// Owning a thing: written for whoever it was made for.
pub const OWNER: &str = "owner";
/// Changing a thing and what stands under it; owning is also editing.
pub const EDITOR: &str = "editor";
/// Reading a thing and what stands under it; owning and editing are also viewing.
pub const VIEWER: &str = "viewer";

/// The things this unit keeps as relation objects. A source and a recipient are reached through their
/// category, a try through its item, a fact and a research run's log through their run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Object {
  Category(String),
  Item(i64),
  Run(i64),
  Stack(i64),
  /// The settings every research run is held to.
  Settings,
}

impl Object {
  /// The object's full name in the relation store, `research/<kind>:<id>`.
  pub fn name(&self) -> String {
    match self {
      Object::Category(name) => format!("research/category:{name}"),
      Object::Item(id) => format!("research/item:{id}"),
      Object::Run(id) => format!("research/run:{id}"),
      Object::Stack(id) => format!("research/stack:{id}"),
      Object::Settings => "research/settings:research".to_owned(),
    }
  }
}

/// An owner as a relation subject: `user:<account>` or `unit:<unit>`.
pub fn subject(owner: Owner) -> String {
  match owner {
    Owner::Account(account) => format!("user:{account}"),
    Owner::Unit(unit) => format!("unit:{unit}"),
  }
}

fn tuple(owner: Owner, relation: &str, object: &Object) -> Value {
  json!({ "subject": subject(owner), "relation": relation, "object": object.name() })
}

/// The owner work is done for, or the sentence saying it names none: work no account or unit owns files and
/// asks nothing.
pub fn owning(owner: Option<Owner>) -> Result<Owner, String> {
  owner.ok_or_else(|| "the work names no owner, and work no account or unit owns files nothing".to_owned())
}

/// Whether the caller holds each relation on its object, in the order asked. A caller naming no owner holds
/// nothing, and no store is asked.
pub async fn holds_each(
  app: &App,
  caller: Option<Owner>,
  asked: &[(&str, Object)],
) -> Result<Vec<bool>, String> {
  let Some(caller) = caller else {
    return Ok(vec![false; asked.len()]);
  };
  if asked.is_empty() {
    return Ok(Vec::new());
  }
  let asked: Vec<Value> = asked.iter().map(|(relation, object)| tuple(caller, relation, object)).collect();
  app
    .peers
    .relation_checks(&asked)
    .await
    .map_err(|why| format!("the account service did not answer whether the caller may reach it: {why}"))
}

/// Whether the caller holds `relation` on each object, in the order asked.
pub async fn holds(
  app: &App,
  caller: Option<Owner>,
  relation: &str,
  objects: &[Object],
) -> Result<Vec<bool>, String> {
  let asked: Vec<(&str, Object)> = objects.iter().map(|object| (relation, object.clone())).collect();
  holds_each(app, caller, &asked).await
}

/// The owner's relation on a thing written.
pub async fn give(app: &App, owner: Owner, object: &Object) -> Result<(), Unwritten> {
  app.peers.write_relation(&tuple(owner, OWNER, object)).await
}

/// The owner's relation on a thing taken away with it.
pub async fn take_back(app: &App, owner: Owner, object: &Object) -> Result<(), String> {
  app.peers.remove_relation(&tuple(owner, OWNER, object)).await
}

/// How one owner relation owed ended.
enum Owed {
  Written,
  /// The account service holds no such owner: said, and marked so it is not asked again.
  Ownerless,
  Untaken,
}

async fn settle_owed(app: &App, owner: Owner, object: &Object) -> Owed {
  let ended = match give(app, owner, object).await {
    Ok(()) => Owed::Written,
    Err(why) => {
      eprintln!("bmo-research: the owner of {} was not written: {why}", object.name());
      match why {
        Unwritten::NoSubject(_) => Owed::Ownerless,
        Unwritten::Untaken(_) => return Owed::Untaken,
      }
    }
  };
  match app.store.mark_related(object) {
    Ok(()) => ended,
    Err(why) => {
      eprintln!("bmo-research: the store: {why}");
      Owed::Untaken
    }
  }
}

/// The owner's relation on a thing just made, written and marked; a failure is said in the log and, where the
/// account service did not take it, left for `write_owed`'s next pass. Work naming no owner writes nothing.
pub async fn own(app: &App, owner: Option<Owner>, object: &Object) {
  if let Some(owner) = owner {
    settle_owed(app, owner, object).await;
  }
}

/// The owner relation of everything the store keeps with an owner and no relation written yet, written and
/// marked. One whose owner the account service does not hold is passed over for good; one it did not take ends
/// the pass and is left for the next. Answers how many were written.
pub async fn write_owed(app: &App) -> usize {
  let owed = match app.store.owed_relations() {
    Ok(owed) => owed,
    Err(why) => {
      eprintln!("bmo-research: the store: {why}");
      return 0;
    }
  };
  let mut written = 0;
  for (object, owner) in owed {
    match settle_owed(app, owner, &object).await {
      Owed::Written => written += 1,
      Owed::Ownerless => {}
      Owed::Untaken => return written,
    }
  }
  written
}

/// What the store keeps that names no owner, said in the log: nobody reaches it, the scan reads no category
/// of it and the pull takes no item of it, until `bmo-research own` names its owner.
pub fn say_ownerless(app: &App) {
  match app.store.ownerless() {
    Ok(ownerless) if !ownerless.is_empty() => eprintln!(
      "bmo-research: these name no owner, so nobody reaches them and no work is done for them until \
       `bmo-research own` names one: {}",
      ownerless.join(", ")
    ),
    Ok(_) => {}
    Err(why) => eprintln!("bmo-research: the store: {why}"),
  }
}
