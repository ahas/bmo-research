//! The candidates seen, the queue, the tries and the reports.

use super::*;

impl Store {
  // The candidates seen.

  pub fn is_seen(&self, key: &str) -> Result<bool, String> {
    self
      .lock()
      .query_row("select 1 from seen where key = ?1", params![key], |_| Ok(()))
      .optional()
      .map(|r| r.is_some())
      .map_err(|e| e.to_string())
  }

  /// Keeps a candidate as seen, `unqueued` or `archived`; a key already seen is left as it stands. Answers
  /// whether a row was made.
  pub fn keep_seen(
    &self,
    candidate: &Candidate,
    category: &str,
    source_id: Option<i64>,
    archived: bool,
  ) -> Result<bool, String> {
    let made = self
      .lock()
      .execute(
        "insert or ignore into seen (key, category, name, maker, address, kind, published_at, source_id, state,
           found_at) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
          candidate.key(),
          category,
          candidate.name,
          candidate.maker,
          candidate.address,
          candidate.kind.as_str(),
          candidate.published_at,
          source_id,
          if archived { "archived" } else { "unqueued" },
          now_ms()
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(made > 0)
  }

  /// The state a seen row stands in, where one stands for the key.
  pub fn seen_state(&self, key: &str) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row("select state from seen where key = ?1", params![key], |r| r.get(0))
      .optional()
      .map_err(|e| e.to_string())
  }

  /// Every unqueued seen row of a category queued, oldest found first, the queue holding no cap, judged against
  /// the platform's age floor: an advisory whose fixed builds predate the oldest recorded component is marked
  /// `stale` and never queued. Answers the items made and the names skipped. A floor that does not stand, or an
  /// advisory with no date, skips nothing.
  pub fn fill_with(
    &self,
    category: &Category,
    floor: Option<&crate::stack::AgeFloor>,
  ) -> Result<(Vec<i64>, Vec<String>), String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let made = take_unqueued(&tx, category, floor).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(made)
  }

  // The queue.

  /// An ask queued at once, above every item the scan took in, naming no words and no parent; refused where an
  /// item of its key still waits or runs.
  pub fn ask(
    &self,
    category: &str,
    key: &str,
    name: &str,
    address: &str,
    shape: Shape,
  ) -> Result<Item, Refusal> {
    self.ask_from(category, key, name, address, shape, &Asked::default())
  }

  /// The earlier research a follow-up follows from, read as it stands now: a named item's document, title (its
  /// name where it has none) and live link; a named document's from the item that filed it, else from the
  /// research run that filed it, else its number alone. An item that does not stand, or has filed no document
  /// yet, is refused. Answers with it the item or research run it was read from, whose reach the caller is
  /// asked for before a follow-up carries it.
  pub fn parent(
    &self,
    item: Option<i64>,
    document: Option<i64>,
  ) -> Result<(Parent, Option<Object>), Refusal> {
    let of_item = |item: Item| Parent {
      item_id: Some(item.id),
      document_id: item.document_id,
      title: item.title.clone().filter(|t| !t.trim().is_empty()).or(Some(item.name.clone())),
      share_url: item.share_url.clone(),
    };
    if let Some(id) = item {
      let item = self.item(id)?;
      if item.document_id.is_none() {
        return Err(Refusal::Conflict(format!("item {id} has filed no document yet")));
      }
      return Ok((of_item(item), Some(Object::Item(id))));
    }
    let Some(document) = document else {
      return Ok((Parent::default(), None));
    };
    let filer: Option<i64> = self
      .lock()
      .query_row(
        "select id from queue where document_id = ?1 order by id desc limit 1",
        params![document],
        |r| r.get(0),
      )
      .optional()?;
    if let Some(id) = filer {
      return Ok((of_item(self.item(id)?), Some(Object::Item(id))));
    }
    type RunRow = (i64, Option<String>, Option<String>);
    let run: Option<RunRow> = self
      .lock()
      .query_row(
        "select id, title, link from research_runs where document_id = ?1 order by id desc limit 1",
        params![document],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
      )
      .optional()?;
    let (filer, title, share_url) = match run {
      Some((id, title, link)) => (Some(Object::Run(id)), title, link),
      None => (None, None, None),
    };
    let parent = Parent {
      item_id: None,
      document_id: Some(document),
      title: title.filter(|t| !t.trim().is_empty()),
      share_url,
    };
    Ok((parent, filer))
  }

  /// An ask queued at once, above every item the scan took in, with the words it was made with and, for a
  /// follow-up, the earlier research it follows from; refused where an item of its key still waits or runs.
  /// An ask naming no owner is its category's owner's, as an item the scan took in is.
  pub fn ask_from(
    &self,
    category: &str,
    key: &str,
    name: &str,
    address: &str,
    shape: Shape,
    asked: &Asked,
  ) -> Result<Item, Refusal> {
    let now = now_ms();
    let parent = asked.parent.clone().unwrap_or_default();
    let origin = if asked.parent.is_some() { OriginKind::FollowUp } else { OriginKind::Asked };
    let mut conn = self.lock();
    let tx = conn.transaction()?;
    let (owner_account, owner_unit) = match asked.owner {
      Some(owner) => owner_columns(Some(owner)),
      None => tx
        .query_row(
          "select owner_account, owner_unit from categories where name = ?1",
          params![category],
          |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((None, None)),
    };
    let standing: Option<i64> = tx
      .query_row(
        "select id from queue where key = ?1 and state in ('waiting', 'running', 'stuck') limit 1",
        params![key],
        |r| r.get(0),
      )
      .optional()?;
    if let Some(id) = standing {
      return Err(Refusal::Conflict(format!("item {id} already stands for {key}")));
    }
    tx.execute(
      "insert into queue (category, key, name, address, kind, shape, asked, priority, state, found_at,
         created_at, changed_at, origin, because, parent_item_id, parent_document_id, parent_title,
         parent_share_url, owner_account, owner_unit)
       values (?1, ?2, ?3, ?4, 'asked', ?5, 1, 1, 'waiting', ?6, ?6, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
      params![
        category,
        key,
        name,
        address,
        shape.as_str(),
        now,
        origin.as_str(),
        asked.because,
        parent.item_id,
        parent.document_id,
        parent.title,
        parent.share_url,
        owner_account,
        owner_unit
      ],
    )?;
    let id = tx.last_insert_rowid();
    tx.execute(
      "insert into seen (key, category, name, address, kind, state, item_id, found_at)
       values (?1, ?2, ?3, ?4, 'asked', 'queued', ?5, ?6)
       on conflict (key) do update set state = 'queued', item_id = ?5",
      params![key, category, name, address, id, now],
    )?;
    tx.commit()?;
    drop(conn);
    self.item(id)
  }

  pub fn item(&self, id: i64) -> Result<Item, Refusal> {
    self
      .lock()
      .query_row(&format!("select {ITEM_COLUMNS} from queue where id = ?1"), params![id], read_item)
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no item {id}")))
  }

  /// The items in the queue's order: the running ones, then the waiting and stuck ones, each group by
  /// priority, then the rest newest first; narrowed to a category and to `states` where named, continued past
  /// `after`.
  pub fn queue(
    &self,
    category: Option<&str>,
    states: &[ItemState],
    after: Option<i64>,
    limit: i64,
  ) -> Result<Page<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where ?1 is null or category = ?1 order by
           case state when 'running' then 0 when 'waiting' then 1 when 'stuck' then 1 else 2 end,
           case when state in ('running', 'waiting', 'stuck') then -priority else 0 end,
           case when state in ('running', 'waiting', 'stuck') then found_at else -id end,
           id"
      ))
      .map_err(|e| e.to_string())?;
    let all = stmt
      .query_map(params![category], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    let named: Vec<Item> = all
      .into_iter()
      .filter(|item| states.is_empty() || states.contains(&item.state))
      .collect();
    let start = match after {
      Some(after) => named.iter().position(|item| item.id == after).map(|at| at + 1).unwrap_or(named.len()),
      None => 0,
    };
    Ok(page(named.into_iter().skip(start).collect(), limit))
  }

  /// A category's waiting and stuck items whose retry is due, in its order, at most `limit`; a limit below 0
  /// holds every one.
  pub fn waiting(&self, category: &str, now: i64, limit: i64) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where category = ?1 and state in ('waiting', 'stuck')
           and (retry_at is null or retry_at <= ?2)
         order by priority desc, found_at, id limit ?3"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![category, now, limit], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A category's reports: the items that filed a document and were reported, the whole history an
  /// investigation's brief picks the nearest of (`docs/api.md`, 「The questions」), newest first.
  pub fn reported(&self, category: &str) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where category = ?1 and document_id is not null
           and state in ('reported', 'fit', 'taken')
         order by id desc"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![category], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// When a category's latest try was asked, or none.
  pub fn last_try_at(&self, category: &str) -> Result<Option<i64>, String> {
    self
      .lock()
      .query_row("select max(started_at) from runs where category = ?1", params![category], |r| r.get(0))
      .map_err(|e| e.to_string())
  }

  /// When the latest of a category's tries that filed its document was asked, or none.
  pub fn last_filed_at(&self, category: &str) -> Result<Option<i64>, String> {
    self
      .lock()
      .query_row(
        "select max(started_at) from runs where category = ?1 and state = 'closed'",
        params![category],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())
  }

  /// Whether a category holds a waiting or stuck item whose retry is still to come.
  pub fn retry_ahead(&self, category: &str, now: i64) -> Result<bool, String> {
    self
      .lock()
      .query_row(
        "select exists (select 1 from queue where category = ?1 and state in ('waiting', 'stuck')
           and retry_at is not null and retry_at > ?2)",
        params![category, now],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())
  }

  /// How many of a category's waiting and stuck items have their retry due.
  pub fn due_count(&self, category: &str, now: i64) -> Result<i64, String> {
    self
      .lock()
      .query_row(
        "select count(*) from queue where category = ?1 and state in ('waiting', 'stuck')
           and (retry_at is null or retry_at <= ?2)",
        params![category, now],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())
  }

  /// How many tries are running: each one a place took, its run standing open.
  pub fn running_count(&self) -> Result<i64, String> {
    self
      .lock()
      .query_row("select count(*) from runs where state = 'running'", [], |r| r.get(0))
      .map_err(|e| e.to_string())
  }

  /// Waiting or stuck items taken for one try: each running with its tries counted, and a run row opened
  /// carrying them all. Answers the run's id and the try's number, or none where the first item no longer
  /// waits.
  pub fn start_try(&self, category: &str, items: &[i64]) -> Result<Option<(i64, i64)>, String> {
    let Some(&lead) = items.first() else {
      return Ok(None);
    };
    let now = now_ms();
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut taken = Vec::new();
    for id in items {
      let n = tx
        .execute(
          "update queue set state = 'running', tries = tries + 1, retry_at = null, run_id = null, error = null,
             error_at = null, changed_at = ?2 where id = ?1 and state in ('waiting', 'stuck')",
          params![id, now],
        )
        .map_err(|e| e.to_string())?;
      if n > 0 {
        taken.push(*id);
      }
    }
    if !taken.contains(&lead) {
      return Ok(None);
    }
    let tries: i64 = tx
      .query_row("select tries from queue where id = ?1", params![lead], |r| r.get(0))
      .map_err(|e| e.to_string())?;
    tx.execute(
      "insert into runs (category, item_id, item_ids, try, state, started_at) values (?1, ?2, ?3, ?4, 'running', ?5)",
      params![category, lead, ids_json(&taken), tries, now],
    )
    .map_err(|e| e.to_string())?;
    let run = tx.last_insert_rowid();
    tx.commit().map_err(|e| e.to_string())?;
    Ok(Some((run, tries)))
  }

  /// The ledger run a try's ask was answered with, kept on the try and on its items.
  pub fn keep_run_id(&self, run: i64, run_id: i64) -> Result<(), String> {
    let items = self.run(run).map_err(|e| e.to_string())?.item_ids;
    let conn = self.lock();
    conn
      .execute("update runs set run_id = ?2 where id = ?1", params![run, run_id])
      .map_err(|e| e.to_string())?;
    for id in items {
      conn
        .execute(
          "update queue set run_id = ?2, changed_at = ?3 where id = ?1",
          params![id, run_id, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
  }

  /// The research run the last try before `try_id` that asked one asked for the same lead item, or none.
  pub fn earlier_research_run(&self, item_id: i64, try_id: i64) -> Result<Option<i64>, String> {
    self
      .lock()
      .query_row(
        "select run_id from runs where item_id = ?1 and id < ?2 and run_id is not null order by id desc limit 1",
        params![item_id, try_id],
        |r| r.get(0),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A try's end in its run row.
  pub fn end_run(
    &self,
    run: i64,
    state: &str,
    outcome: Option<&str>,
    error: Option<&str>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update runs set state = ?2, outcome = ?3, error = ?4, ended_at = ?5 where id = ?1",
        params![run, state, outcome, error, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A failed try: its items still running wait again until `retry_at`, `stuck` where its tries passed the
  /// retries. Answers the items it moved, so a dismissed one is left as it stands.
  pub fn fail_try(&self, run: i64, error: &str, retry_at: i64, stuck: bool) -> Result<Vec<i64>, String> {
    let items = self.run(run).map_err(|e| e.to_string())?.item_ids;
    let conn = self.lock();
    let mut moved = Vec::new();
    for id in items {
      let n = conn
        .execute(
          "update queue set state = ?2, retry_at = ?3, error = ?4, error_at = ?5, changed_at = ?5
           where id = ?1 and state = 'running'",
          params![id, if stuck { "stuck" } else { "waiting" }, retry_at, error, now_ms()],
        )
        .map_err(|e| e.to_string())?;
      if n > 0 {
        moved.push(id);
      }
    }
    Ok(moved)
  }

  /// A try that filed its document: the item `finishing` until its document's page is whole. Answers whether
  /// it was still running.
  pub fn file(&self, item_id: i64, filed: &Filed) -> Result<bool, String> {
    let n = self
      .lock()
      .execute(
        "update queue set state = 'finishing', document_id = ?2, title = ?3, description = ?4, share_url = ?5,
           fit = ?6, touches = ?7, plan = ?8, error = null, error_at = null, changed_at = ?9
         where id = ?1 and state = 'running'",
        params![
          item_id,
          filed.document_id,
          filed.title,
          filed.description,
          filed.share_url,
          filed.fit,
          filed.touches,
          filed.plan,
          now_ms()
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(n > 0)
  }

  /// The tries left running, for a daemon taking them up again.
  pub fn open_runs(&self) -> Result<Vec<Run>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!("select {RUN_COLUMNS} from runs where state = 'running' order by id"))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_run)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A try that is not counted — an interrupted one, or one a stopped daemon never asked: ended in the state
  /// given, and its items put back as they stood, to be asked at once with the try taken off their count:
  /// `stuck` where their tries still pass `retries`, `waiting` otherwise.
  pub fn requeue(
    &self,
    run: i64,
    state: &str,
    outcome: Option<&str>,
    error: &str,
    retries: i64,
  ) -> Result<(), String> {
    let items = self.run(run).map_err(|e| e.to_string())?.item_ids;
    self.end_run(run, state, outcome, Some(error))?;
    let conn = self.lock();
    for id in items {
      conn
        .execute(
          "update queue set state = case when max(tries - 1, 0) > ?4 then 'stuck' else 'waiting' end,
             tries = max(tries - 1, 0), retry_at = null, error = ?3, error_at = ?2, changed_at = ?2
           where id = ?1 and state = 'running'",
          params![id, now_ms(), error, retries],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
  }

  /// A stuck item asked again once its cause is fixed: waiting, its tries counted from none, with no retry
  /// wait and no repair item.
  pub fn ask_again(&self, id: i64) -> Result<Item, Refusal> {
    let item = self.item(id)?;
    if item.state != ItemState::Stuck {
      return Err(Refusal::Conflict(format!("item {id} is {}, not stuck", item.state.as_str())));
    }
    self.lock().execute(
      "update queue set state = 'waiting', tries = 0, retry_at = null, repair_item_id = null, changed_at = ?2
       where id = ?1 and state = 'stuck'",
      params![id, now_ms()],
    )?;
    self.item(id)
  }

  /// The stuck items holding no repair yet, in the order they became stuck.
  pub fn unrepaired(&self) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where state = 'stuck' and repair_item_id is null
         order by changed_at, id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The repair filed for stuck items kept on each that is still stuck.
  pub fn keep_repair(&self, items: &[i64], job_item_id: i64) -> Result<(), String> {
    let conn = self.lock();
    for id in items {
      conn
        .execute(
          "update queue set repair_item_id = ?2, changed_at = ?3 where id = ?1 and state = 'stuck'",
          params![id, job_item_id, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
  }

  /// An advisory's run judged it older than the platform's age floor before researching it: the item stands
  /// `skipped`, its one line the floor it was judged against, with no document and no notice
  /// (`docs/api.md`, 「queue」). An item a try no longer runs is left as it stands.
  pub fn skip(&self, id: i64, why: &str) -> Result<(), String> {
    let now = now_ms();
    self
      .lock()
      .execute(
        "update queue set state = 'skipped', retry_at = null, error = ?2, error_at = ?3, changed_at = ?3
         where id = ?1 and state = 'running'",
        params![id, why, now],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  pub fn dismiss(&self, id: i64) -> Result<Item, Refusal> {
    let item = self.item(id)?;
    if matches!(item.state, ItemState::Taken | ItemState::Dismissed) {
      return Err(Refusal::Conflict(format!("item {id} is {} and is not dismissed", item.state.as_str())));
    }
    self.lock().execute(
      "update queue set state = 'dismissed', changed_at = ?2 where id = ?1",
      params![id, now_ms()],
    )?;
    self.item(id)
  }

  /// The job item the chat agent filed kept, and the item taken, where it stands reported or fit.
  pub fn take(&self, id: i64, job_item_id: i64) -> Result<Item, Refusal> {
    let item = self.item(id)?;
    if !matches!(item.state, ItemState::Reported | ItemState::Fit) {
      return Err(Refusal::Conflict(format!("item {id} is {}, not reported", item.state.as_str())));
    }
    self.lock().execute(
      "update queue set state = 'taken', job_item_id = ?2, changed_at = ?3 where id = ?1",
      params![id, job_item_id, now_ms()],
    )?;
    self.item(id)
  }

  /// A waiting or stuck item given a priority one above the highest any item holds, a stuck one's retry wait
  /// cleared with it.
  pub fn front(&self, id: i64) -> Result<Item, Refusal> {
    let item = self.item(id)?;
    if !matches!(item.state, ItemState::Waiting | ItemState::Stuck) {
      return Err(Refusal::Conflict(format!("item {id} is {}, not waiting", item.state.as_str())));
    }
    self.lock().execute(
      "update queue set priority = (select coalesce(max(priority), 0) + 1 from queue), changed_at = ?2,
         retry_at = case when state = 'stuck' then null else retry_at end
       where id = ?1",
      params![id, now_ms()],
    )?;
    self.item(id)
  }

  // The tries.

  pub fn runs(
    &self,
    item_id: Option<i64>,
    category: Option<&str>,
    before: Option<i64>,
    limit: i64,
  ) -> Result<Page<Run>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {RUN_COLUMNS} from runs where id < ?1
           and (?2 is null or exists (select 1 from json_each(runs.item_ids) where value = ?2))
           and (?3 is null or category = ?3)
         order by id desc limit ?4"
      ))
      .map_err(|e| e.to_string())?;
    let rows = stmt
      .query_map(params![before.unwrap_or(i64::MAX), item_id, category, limit + 1], read_run)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())?;
    Ok(page(rows, limit))
  }

  pub fn run(&self, id: i64) -> Result<Run, Refusal> {
    self
      .lock()
      .query_row(&format!("select {RUN_COLUMNS} from runs where id = ?1"), params![id], read_run)
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no run {id}")))
  }

  // The reports.

  pub fn keep_report(
    &self,
    item_id: i64,
    recipient: &str,
    kind: &str,
    instruction_id: Option<i64>,
    error: Option<&str>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into reports (item_id, recipient, kind, instruction_id, state, error, at)
         values (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
          item_id,
          recipient,
          kind,
          instruction_id,
          if error.is_none() { "sent" } else { "refused" },
          error,
          now_ms()
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The reports kept for an item: the recipient, the kind and the state of each, in order.
  pub fn reports(&self, item_id: i64) -> Result<Vec<(String, String, String)>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select recipient, kind, state from reports where item_id = ?1 order by id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![item_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }
}

/// Up to `free` of a category's unqueued seen rows made waiting items, oldest found first; an advisory older
/// than the age floor is marked `stale` instead and its name answered.
fn take_unqueued(
  tx: &Transaction<'_>,
  category: &Category,
  floor: Option<&crate::stack::AgeFloor>,
) -> rusqlite::Result<(Vec<i64>, Vec<String>)> {
  type Row = (String, String, Option<String>, Option<String>, String, Option<i64>, i64, Option<i64>);
  let rows: Vec<Row> = {
    let mut stmt = tx.prepare(
      "select key, name, maker, address, kind, source_id, found_at, published_at from seen
       where category = ?1 and state = 'unqueued' order by found_at, rowid",
    )?;
    stmt
      .query_map(params![category.name], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
      })?
      .collect::<Result<Vec<_>, _>>()?
  };
  let (owner_account, owner_unit): (Option<i64>, Option<i64>) = tx.query_row(
    "select owner_account, owner_unit from categories where name = ?1",
    params![category.name],
    |r| Ok((r.get(0)?, r.get(1)?)),
  )?;
  let now = now_ms();
  let mut made = Vec::new();
  let mut skipped = Vec::new();
  for (key, name, maker, address, kind, source_id, found_at, published_at) in rows {
    if category.shape == CategoryShape::Advisory && crate::stack::stale(published_at, floor) {
      tx.execute("update seen set state = 'stale' where key = ?1", params![key])?;
      skipped.push(name);
      continue;
    }
    let shape = item_shape(category.shape, ItemKind::parse(&kind));
    tx.execute(
      "insert into queue (category, key, name, maker, address, kind, shape, source_id, asked, priority, state,
         found_at, created_at, changed_at, owner_account, owner_unit)
       values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, 0, 'waiting', ?9, ?10, ?10, ?11, ?12)",
      params![
        category.name,
        key,
        name,
        maker,
        address,
        kind,
        shape.as_str(),
        source_id,
        found_at,
        now,
        owner_account,
        owner_unit
      ],
    )?;
    let id = tx.last_insert_rowid();
    tx.execute("update seen set state = 'queued', item_id = ?2 where key = ?1", params![key, id])?;
    made.push(id);
  }
  Ok((made, skipped))
}
