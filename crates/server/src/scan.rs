//! The scan (`docs/sources.md`): every source due read, each candidate judged once against the seen rows and
//! the archive, and each category's free slots filled from what waits unqueued.

use bmo_research_client::{Category, Owner, Running, Source};

use crate::App;
use crate::stack::AgeFloor;
use crate::store::{Yield, now_ms};

/// One pass: the sources due of every running category an owner owns read, then its slots filled. A
/// category naming no owner is nobody's work, and is left alone.
pub async fn scan(app: &App) -> Result<(), String> {
  let now = now_ms();
  // The floor is read afresh every pass, once for each owner, so a deployment or a registration that moved
  // it moves what the queue takes next.
  let mut floors: Vec<(Owner, Option<AgeFloor>)> = Vec::new();
  for category in app.store.owned_categories()? {
    if category.state == Running::Stopped {
      continue;
    }
    let Some(owner) = app.store.category_owner(&category.name).map_err(|why| format!("{why:?}"))? else {
      continue;
    };
    for source in app.store.category_sources(&category.name)? {
      let every = source.every_minutes.unwrap_or(category.cadence_minutes).max(1);
      if source.read_at.is_some_and(|read| now - read < every * 60_000) {
        continue;
      }
      read_source(app, &category, owner, &source).await;
    }
    let floor = match floors.iter().find(|(had, _)| *had == owner) {
      Some((_, floor)) => floor.clone(),
      None => match crate::stack::inventory(app, Some(owner)).await {
        Ok(inventory) => {
          let floor = crate::stack::age_floor(&inventory);
          floors.push((owner, floor.clone()));
          floor
        }
        Err(why) => {
          // An unknown inventory is no floor: the slots wait for the next pass rather than fill unjudged.
          eprintln!("bmo-research: category {}'s slots wait: {why}", category.name);
          continue;
        }
      },
    };
    let (_, skipped) = app.store.fill_with(&category, floor.as_ref())?;
    if let Some(floor) = floor.as_ref() {
      for name in skipped {
        eprintln!("bmo-research: skipped {name}: older than the age floor, {}", floor.line());
      }
    }
  }
  Ok(())
}

/// One source read: a failure said once in the log and counted, each new candidate kept as seen, and what the
/// reading left written on the source. The archive is asked as the category's owner, whose work the scan does.
pub async fn read_source(app: &App, category: &Category, owner: Owner, source: &Source) {
  let candidates = match crate::sources::fetch(app, source).await {
    Ok(Some(c)) => c,
    // Nothing reads pages: the source is read again at its next turn, and no failure is counted.
    Ok(None) => {
      let _ = app.store.source_read(
        source.id,
        Ok(Yield {
          candidates: 0,
          taken: 0,
        }),
      );
      return;
    }
    Err(why) => {
      if source.failure_count == 0 {
        eprintln!("bmo-research: source {} ({}) failed: {why}", source.id, source.kind);
      }
      let _ = app.store.source_read(source.id, Err(&why));
      return;
    }
  };
  let mut found = Yield {
    candidates: candidates.len() as i64,
    taken: 0,
  };
  let mut archive_said = false;
  for candidate in candidates {
    match app.store.is_seen(&candidate.key()) {
      Ok(false) => {}
      Ok(true) => continue,
      Err(why) => {
        eprintln!("bmo-research: the store: {why}");
        return;
      }
    }
    let held = app.peers.archive_holds(owner, &candidate.name).await;
    match held {
      Ok(held) => match app.store.keep_seen(&candidate, &category.name, Some(source.id), held) {
        Ok(made) => found.taken += i64::from(made && !held),
        Err(why) => eprintln!("bmo-research: the store: {why}"),
      },
      Err(why) => {
        // Left unseen, so the next reading judges it again.
        if !archive_said {
          eprintln!("bmo-research: the archive could not be asked: {why}");
          archive_said = true;
        }
      }
    }
  }
  let _ = app.store.source_read(source.id, Ok(found));
}
