//! The repair of a stuck item.

use super::*;

/// How many of the latest research run's log lines a repair carries.
const REPAIR_LOG_LINES: usize = 20;

/// A repair filed in the job service for the stuck items of each research run that hold none, and for each
/// stuck item with no run, the job item's number kept on each (`docs/api.md`, 「The repair」). The category's
/// recipients are told the outcome here, once the filing is known: 「handed off to the helper」 when the repair
/// reached the queue, and 「the repair failed」 when it did not. The telling is made once per stuck stretch —
/// a repair that is filed leaves the unrepaired set, so it is not told again; a filing that fails is told
/// once for each group and then kept quiet while it keeps failing (`Repairs`). A stopped category's stuck items are
/// left as they stand: no repair is filed for them and its recipients are told nothing, since no try asks
/// them again until the category runs again.
pub async fn repair(app: &App) {
  let mut groups: Vec<Vec<Item>> = Vec::new();
  let Some(unrepaired) = crate::unread("the unrepaired items were not read", app.store.unrepaired()) else {
    return;
  };
  app.repairs.keep_only(&unrepaired.iter().map(|item| item.id).collect());
  for item in unrepaired {
    if stopped(app, &item.category_name) != Some(false) {
      continue;
    }
    match groups.iter_mut().find(|group| item.run_id.is_some() && group[0].run_id == item.run_id) {
      Some(group) => group.push(item),
      None => groups.push(vec![item]),
    }
  }
  for group in groups {
    let lead = group[0].clone();
    let filed = match repair_item(app, &group) {
      Ok(item) => app.peers.file_item(&item).await,
      Err(why) => Err(why),
    };
    match filed {
      Ok(job_item) => {
        app.repairs.filed(lead.id);
        let ids: Vec<i64> = group.iter().map(|item| item.id).collect();
        eprintln!(
          "bmo-research: item {} is stuck; repair {job_item} was filed for the repair worker",
          ids[0]
        );
        let _ = app.store.keep_repair(&ids, job_item);
        tell_stuck(app, &lead, &words::report().stuck, "stuck").await;
      }
      Err(why) => {
        if app.repairs.failed(lead.id, why) {
          tell_stuck(app, &lead, &words::report().stuck_failed, "stuck_failed").await;
        }
      }
    }
  }
}

/// Tell the stuck item's category's recipients the notice, with the item's name and tries set in.
async fn tell_stuck(app: &App, lead: &Item, notice_words: &str, kind: &str) {
  let Some(category) = crate::unread(
    &format!(
      "item {}'s category {} was not read, so its stuck notice is not told",
      lead.id, lead.category_name
    ),
    app.store.category(&lead.category_name),
  ) else {
    return;
  };
  let notice = fill(notice_words, &[("name", &lead.name), ("tries", &lead.tries.to_string())]);
  notify(app, &category, lead, &notice, kind).await;
}

/// The job item a stuck group's repair is filed as: the words of `prompts/repair.toml` with the evidence set
/// in, for the settings' queue, worker and labels.
fn repair_item(app: &App, group: &[Item]) -> Result<Value, String> {
  let words = words::repair();
  let lead = &group[0];
  let mut labels = serde_json::Map::new();
  for label in &app.settings.job.labels {
    match label.split_once('=') {
      Some((key, value)) if !key.trim().is_empty() && !value.trim().is_empty() => {
        labels.insert(key.trim().to_owned(), json!(value.trim()));
      }
      _ => return Err(format!("the job label {label} is no key=value")),
    }
  }
  labels.insert("research-item".into(), json!(lead.id.to_string()));
  let items: Vec<String> = group
    .iter()
    .map(|item| {
      fill(
        &words.item,
        &[
          ("id", &item.id.to_string()),
          ("name", &item.name),
          ("address", item.address.as_deref().unwrap_or("none")),
          ("category", &item.category_name),
          ("shape", item.shape.as_str()),
          ("tries", &item.tries.to_string()),
          ("error", item.error.as_deref().unwrap_or("none")),
        ],
      )
    })
    .collect();
  let tries = app
    .store
    .runs(Some(lead.id), None, None, 10)
    .map(|page| page.items)
    .map_err(|why| format!("item {}'s tries were not read: {why:?}", lead.id))?;
  let runs: Vec<String> = tries
    .iter()
    .map(|attempt| {
      let run = attempt.run_id.map_or("none".to_string(), |id| id.to_string());
      let state = match attempt.outcome.as_deref() {
        Some(outcome) => format!("{} ({outcome})", attempt.state),
        None => attempt.state.clone(),
      };
      fill(
        &words.attempt,
        &[
          ("try", &attempt.attempt.to_string()),
          ("run", &run),
          ("state", &state),
          ("error", attempt.error.as_deref().unwrap_or("none")),
        ],
      )
    })
    .collect();
  let latest = lead.run_id.or_else(|| tries.iter().find_map(|attempt| attempt.run_id));
  let lines = match latest {
    Some(run) => app
      .store
      .research_log(run)
      .map_err(|why| format!("run {run}'s log was not read: {why:?}"))?,
    None => Vec::new(),
  };
  let log: Vec<String> = lines
    .iter()
    .skip(lines.len().saturating_sub(REPAIR_LOG_LINES))
    .map(|line| fill(&words.line, &[("kind", &line.kind), ("text", &line.text)]))
    .collect();
  let log = if log.is_empty() { words.no_log.clone() } else { log.join("\n") };
  let id = lead.id.to_string();
  let run = latest.map_or("none".to_string(), |run| run.to_string());
  let address = format!("http://{}", app.settings.listen);
  let goal = fill(
    &words.goal,
    &[
      ("items", &items.join("\n")),
      ("tries", &lead.tries.to_string()),
      ("runs", &runs.join("\n")),
      ("run", &run),
      ("log", &log),
      ("id", &id),
      ("address", &address),
    ],
  );
  Ok(json!({
    "title": fill(&words.title, &[("id", &id), ("name", &lead.name)]),
    "goal": goal,
    "queueName": app.settings.job.queue,
    "assigneeName": app.settings.job.assignee,
    "labels": labels,
  }))
}
