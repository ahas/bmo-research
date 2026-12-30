//! The runner's research runs, their presets and settings.

use super::*;

impl Store {
  /// How many rows name the room: the recipients of categories and the research runs, each counted on its own.
  pub fn room_held(&self, room: i64) -> Result<i64, String> {
    self
      .lock()
      .query_row(
        "select (select count(*) from recipients where cast(room_id as text) = ?1)
              + (select count(*) from research_runs where cast(room_id as text) = ?1)",
        params![room.to_string()],
        |row| row.get(0),
      )
      .map_err(|e| e.to_string())
  }

  // The runner's research runs.

  /// A research run opened, waiting for a road of its role to carry it, with the record its sessions carry:
  /// its id.
  pub fn open_research_run(&self, new: &NewResearchRun<'_>) -> Result<i64, String> {
    let (owner_account, owner_unit) = owner_columns(new.owner);
    let nodes = new.nodes.map(serde_json::to_string).transpose().map_err(|e| e.to_string())?;
    let conn = self.lock();
    conn
      .execute(
        "insert into research_runs (key, line, query, asker, options, room_id, provider, model, state,
           started_at, branches_allowed, record, tells, owner_account, owner_unit, asked_by, preset, nodes,
           language)
         values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'waiting', ?9, ?10, '{}', ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
          new.key,
          new.line,
          new.query,
          new.asker,
          new.options,
          new.room_id,
          new.provider,
          new.model,
          now_ms(),
          new.branches_allowed,
          new.tells,
          owner_account,
          owner_unit,
          new.asked_by,
          new.preset,
          nodes,
          new.language
        ],
      )
      .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
  }

  /// The run's road and the record its sessions carry, once a seat of it carried the run.
  pub fn keep_research_road(
    &self,
    id: i64,
    provider: &str,
    model: &str,
    record: &serde_json::Value,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update research_runs set provider = ?2, model = ?3, record = ?4 where id = ?1",
        params![id, provider, model, record.to_string()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The account or the unit an item was asked for; none where it names neither.
  pub fn item_owner(&self, id: i64) -> Result<Option<Owner>, String> {
    let columns = self
      .lock()
      .query_row("select owner_account, owner_unit from queue where id = ?1", params![id], |r| {
        Ok((r.get(0)?, r.get(1)?))
      })
      .optional()
      .map_err(|e| e.to_string())?;
    let (account, unit) = columns.ok_or_else(|| format!("no item {id}"))?;
    Ok(owner_of(account, unit))
  }

  pub fn research_run(&self, id: i64) -> Result<ResearchRunRow, Refusal> {
    self
      .lock()
      .query_row(
        &format!("select {RESEARCH_RUN_COLUMNS} from research_runs where id = ?1"),
        params![id],
        read_research_run,
      )
      .optional()?
      .ok_or_else(|| Refusal::NotFound(format!("no research run {id}")))
  }

  /// Whether a try of the daemon's holds the research run: a run the daemon asked for, which its next pull
  /// takes again once it is cut.
  pub fn research_run_tried(&self, run: i64) -> Result<bool, String> {
    self
      .lock()
      .query_row("select exists (select 1 from runs where run_id = ?1)", params![run], |r| r.get(0))
      .map_err(|e| e.to_string())
  }

  /// Every research run not yet closed.
  pub fn open_research_runs(&self) -> Result<Vec<ResearchRunRow>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {RESEARCH_RUN_COLUMNS} from research_runs where state != 'closed' order by id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_research_run)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A waiting run let in: running from now.
  pub fn research_running(&self, id: i64) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update research_runs set state = 'running' where id = ?1 and state = 'waiting'",
        params![id],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A turn the run went out under, by its name, and the answer it wrote last where it wrote one.
  pub fn keep_research_turn(&self, id: i64, name: &str, written: Option<&str>) -> Result<(), String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    keep_turn(&tx, id, name, written)?;
    tx.commit().map_err(|e| e.to_string())
  }

  /// A turn kept as sent into `session` under `key`, written before the send leaves; one sent again under
  /// its name takes the new session and key and has ended no more. A closed run keeps none.
  pub fn keep_turn_sent(&self, run_id: i64, name: &str, session: &str, key: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into research_turns (run_id, name, session, key)
         select ?1, ?2, ?3, ?4 where exists (select 1 from research_runs where id = ?1 and state != 'closed')
         on conflict (run_id, name) do update set session = excluded.session, key = excluded.key,
           answer = null, failure = null, lost = 0",
        params![run_id, name, session, key],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A turn's end kept in the journal, its name among the turns the run went out under and `written` as what
  /// the run wrote last where it wrote its result.
  pub fn finish_turn(
    &self,
    id: i64,
    name: &str,
    end: &TurnEnd,
    written: Option<&str>,
  ) -> Result<(), String> {
    let (answer, failure, lost) = match end {
      TurnEnd::Answered(answer) => (Some(answer), None, false),
      TurnEnd::Failed { why, lost } => (None, Some(why), *lost),
    };
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
      "update research_turns set answer = ?3, failure = ?4, lost = ?5 where run_id = ?1 and name = ?2",
      params![id, name, answer, failure, lost],
    )
    .map_err(|e| e.to_string())?;
    keep_turn(&tx, id, name, written)?;
    tx.commit().map_err(|e| e.to_string())
  }

  /// The journal of a run's turns, in the order they were first written.
  pub fn research_turns(&self, run_id: i64) -> Result<Vec<TurnRow>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select name, angle, branch_index, session, key, demand, answer, failure, lost from research_turns
         where run_id = ?1 order by rowid",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![run_id], read_turn)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// What a run was launched with, kept until it closes.
  pub fn keep_launched(&self, id: i64, launched: &serde_json::Value) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update research_runs set launched = ?2 where id = ?1",
        params![id, launched.to_string()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  pub fn launched(&self, id: i64) -> Result<Option<serde_json::Value>, String> {
    kept_json(&self.lock(), id, "launched")
  }

  /// The seat a run's sessions are started on.
  pub fn keep_seat(&self, id: i64, seat: &serde_json::Value) -> Result<(), String> {
    self
      .lock()
      .execute("update research_runs set seat = ?2 where id = ?1", params![id, seat.to_string()])
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  pub fn seat(&self, id: i64) -> Result<Option<serde_json::Value>, String> {
    kept_json(&self.lock(), id, "seat")
  }

  /// A run kept as continuing from the result of `from`.
  pub fn keep_continues(&self, id: i64, from: i64) -> Result<(), String> {
    self
      .lock()
      .execute("update research_runs set continues = ?2 where id = ?1", params![id, from])
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The map a run was held to once its choice turn settled it: the preset it chose and the nodes and links
  /// that map holds (`docs/runner.md`, 「The mind map」).
  pub fn keep_run_map(&self, id: i64, preset: &str, nodes: &PresetMap) -> Result<(), String> {
    let nodes = serde_json::to_string(nodes).map_err(|e| e.to_string())?;
    self
      .lock()
      .execute(
        "update research_runs set preset = ?2, nodes = ?3 where id = ?1",
        params![id, preset, nodes],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A round or a node pass the run asked counted as answered, once however often it is kept.
  pub fn keep_round_answered(&self, id: i64, round: &str) -> Result<(), String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut answered = listed(&tx, id, "answered", "rounds")?;
    if answered.iter().any(|held| held == round) {
      return Ok(());
    }
    answered.push(round.to_string());
    tx.execute("update research_runs set answered = ?2 where id = ?1", params![id, as_list(&answered)])
      .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
  }

  /// What a run wrote, set as its result stands now.
  pub fn keep_research_written(&self, id: i64, written: &str) -> Result<(), String> {
    self
      .lock()
      .execute("update research_runs set written = ?2 where id = ?1", params![id, written])
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// One more ask of a run's page's check counted: the count it now stands at, which names the check's
  /// session and its turn.
  pub fn count_check_ask(&self, id: i64) -> Result<i64, String> {
    self
      .lock()
      .query_row(
        "update research_runs set check_asks = check_asks + 1 where id = ?1 returning check_asks",
        params![id],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())
  }

  /// The branch a run holds over `angle`, or else one counted against its allowance and written; none where
  /// the allowance is spent.
  pub fn take_branch(&self, id: i64, angle: &str) -> Result<Option<TurnRow>, String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let held = |tx: &rusqlite::Transaction| {
      tx.query_row(
        "select name, angle, branch_index, session, key, demand, answer, failure, lost from research_turns
         where run_id = ?1 and angle = ?2",
        params![id, angle],
        read_turn,
      )
      .optional()
      .map_err(|e| e.to_string())
    };
    if let Some(row) = held(&tx)? {
      return Ok(Some(row));
    }
    let counted = tx
      .execute(
        "update research_runs set branches = branches + 1 where id = ?1 and branches < branches_allowed",
        params![id],
      )
      .map_err(|e| e.to_string())?;
    if counted == 0 {
      return Ok(None);
    }
    tx.execute(
      "insert into research_turns (run_id, name, angle, branch_index)
       select id, 'research-' || id || '-branch-' || branches, ?2, branches from research_runs where id = ?1",
      params![id, angle],
    )
    .map_err(|e| e.to_string())?;
    let row = held(&tx)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(row)
  }

  /// The card demand a branch stands on.
  pub fn keep_branch_demand(&self, run_id: i64, name: &str, demand: i64) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update research_turns set demand = ?3 where run_id = ?1 and name = ?2",
        params![run_id, name, demand],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The end a branch was answered with: its notes, or why it has none.
  pub fn finish_branch(&self, run_id: i64, name: &str, end: &TurnEnd) -> Result<(), String> {
    let (answer, failure) = match end {
      TurnEnd::Answered(notes) => (Some(notes), None),
      TurnEnd::Failed { why, .. } => (None, Some(why)),
    };
    self
      .lock()
      .execute(
        "update research_turns set answer = ?3, failure = ?4 where run_id = ?1 and name = ?2",
        params![run_id, name, answer, failure],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A branch that never ended dropped from the journal; its count against the allowance stays.
  pub fn drop_branch(&self, run_id: i64, name: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "delete from research_turns where run_id = ?1 and name = ?2 and answer is null and failure is null",
        params![run_id, name],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A run closed with its outcome, why it failed, and the document it filed, what a restart would have taken
  /// it up from dropped with it; false where it was closed already.
  pub fn close_research_run(
    &self,
    id: i64,
    outcome: &str,
    error: Option<&str>,
    document: Option<&RunDocument>,
  ) -> Result<bool, String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let changed = tx
      .execute(
        "update research_runs set state = 'closed', outcome = ?2, error = ?3, finished_at = ?4,
           document_id = ?5, title = ?6, description = ?7, link = ?8, launched = null
         where id = ?1 and state != 'closed'",
        params![
          id,
          outcome,
          error,
          now_ms(),
          document.map(|d| d.id),
          document.map(|d| d.title.as_str()),
          document.and_then(|d| d.description.as_deref()),
          document.map(|d| d.link.as_str())
        ],
      )
      .map_err(|e| e.to_string())?;
    if changed > 0 {
      tx.execute("delete from research_turns where run_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(changed > 0)
  }

  /// A line of a run's log.
  pub fn log_research(&self, run_id: i64, kind: &str, text: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into research_log (run_id, at, kind, text) values (?1, ?2, ?3, ?4)",
        params![run_id, now_ms(), kind, text],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A line of a run's log written unless the log holds it already under `kind`. Answers whether it was.
  pub fn log_research_once(&self, run_id: i64, kind: &str, text: &str) -> Result<bool, String> {
    self
      .lock()
      .execute(
        "insert into research_log (run_id, at, kind, text) select ?1, ?2, ?3, ?4
           where not exists (select 1 from research_log where run_id = ?1 and kind = ?3 and text = ?4)",
        params![run_id, now_ms(), kind, text],
      )
      .map(|written| written > 0)
      .map_err(|e| e.to_string())
  }

  pub fn research_log(&self, run_id: i64) -> Result<Vec<ResearchLogLine>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select id, run_id, at, kind, text from research_log where run_id = ?1 order by id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![run_id], |r| {
        Ok(ResearchLogLine {
          id: r.get(0)?,
          run_id: r.get(1)?,
          at: r.get(2)?,
          kind: r.get(3)?,
          text: r.get(4)?,
        })
      })
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A session the run holds of agency, kept until it is ended.
  pub fn hold(&self, run_id: i64, kind: &str, value: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into research_holds (run_id, kind, value) values (?1, ?2, ?3)",
        params![run_id, kind, value],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A hold given back.
  pub fn let_go(&self, run_id: i64, kind: &str, value: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "delete from research_holds where run_id = ?1 and kind = ?2 and value = ?3",
        params![run_id, kind, value],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// What closed runs still hold, each run, kind and value: a page check's session left at a restart.
  pub fn closed_holds(&self) -> Result<Vec<(i64, String, String)>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select h.run_id, h.kind, h.value from research_holds h
           join research_runs r on r.id = h.run_id
         where r.state = 'closed' and h.kind = 'session' order by h.id",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// What the notices to agents still hold, each item, kind and value, in the order it was taken: a notice's
  /// slot and session left at a restart.
  pub fn notice_holds(&self) -> Result<Vec<(i64, String, String)>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select run_id, kind, value from research_holds
         where kind in ('notice-slot', 'notice-session') order by id",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// What a run still holds, each kind and value, in the order it was taken.
  pub fn holds(&self, run_id: i64) -> Result<Vec<(String, String)>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select kind, value from research_holds where run_id = ?1 and kind = 'session' order by id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![run_id], |r| Ok((r.get(0)?, r.get(1)?)))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A demand asked of the card master, kept until it is given back: for a run, or for a branch of the
  /// run `run_id` names within the demand `within` names.
  pub fn keep_demand(
    &self,
    id: i64,
    run_id: Option<i64>,
    within: Option<i64>,
    service: &str,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or replace into demands (id, run_id, within, service, asked_at)
         values (?1, ?2, ?3, ?4, ?5)",
        params![id, run_id, within, service, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The demand a research run stands on itself, none of its branches', or none.
  pub fn run_demand(&self, run_id: i64) -> Result<Option<i64>, String> {
    self
      .lock()
      .query_row(
        "select id from demands where run_id = ?1 and within is null order by id desc",
        params![run_id],
        |r| r.get(0),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// The demand a research run stands on itself with the service it asks a card of, or none.
  pub fn run_demand_held(&self, run_id: i64) -> Result<Option<(i64, String)>, String> {
    self
      .lock()
      .query_row(
        "select id, service from demands where run_id = ?1 and within is null order by id desc",
        params![run_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// The demands a start gives back: one whose run is not open, and a branch's no turn still in flight on a
  /// session names, in the order they were asked.
  pub fn demands_unclaimed(&self) -> Result<Vec<i64>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select d.id from demands d
           left join research_runs rr on rr.id = d.run_id
         where rr.id is null or rr.state = 'closed'
           or (d.within is not null and not exists
             (select 1 from research_turns t
             where t.demand = d.id and t.session is not null and t.answer is null and t.failure is null))
         order by d.asked_at, d.id",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| r.get(0))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// Every demand held, in the order they were asked.
  pub fn demands(&self) -> Result<Vec<i64>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select id from demands order by asked_at, id")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| r.get(0))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The demands left behind: one whose run has closed, or whose run no longer stands.
  pub fn demands_left(&self) -> Result<Vec<i64>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(
        "select d.id from demands d
           left join research_runs rr on rr.id = d.run_id
         where d.run_id is not null and (rr.id is null or rr.state = 'closed')
         order by d.asked_at, d.id",
      )
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], |r| r.get(0))
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// A demand given back.
  pub fn drop_demand(&self, id: i64) -> Result<(), String> {
    self
      .lock()
      .execute("delete from demands where id = ?1", params![id])
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  pub fn presets(&self) -> Result<Vec<Preset>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select name, purpose, map, updated_at from presets order by name")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_preset)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  pub fn preset(&self, name: &str) -> Result<Preset, Refusal> {
    shared_preset(&self.lock(), name)?.ok_or_else(|| no_preset(name))
  }

  /// The preset under `name` made, or replaced whole.
  pub fn put_preset(&self, name: &str, preset: &PresetPut) -> Result<Preset, Refusal> {
    let map = serde_json::to_string(&preset.map).map_err(|e| Refusal::Failed(e.to_string()))?;
    self.lock().execute(
      "insert into presets (name, purpose, map, updated_at) values (?1, ?2, ?3, ?4)
       on conflict (name) do update set purpose = excluded.purpose, map = excluded.map,
         updated_at = excluded.updated_at",
      params![name, preset.purpose, map, now_ms()],
    )?;
    self.preset(name)
  }

  /// A preset taken away; refused for the default one and for one a category names. An owner's default
  /// naming it goes with it.
  pub fn remove_preset(&self, name: &str) -> Result<(), Refusal> {
    if name == DEFAULT_PRESET {
      return Err(Refusal::Conflict(format!("the {DEFAULT_PRESET} preset is never removed")));
    }
    let conn = self.lock();
    let named: Option<String> = conn
      .query_row("select name from categories where preset = ?1 order by name", params![name], |r| {
        r.get(0)
      })
      .optional()?;
    if let Some(category) = named {
      return Err(Refusal::Conflict(format!("category {category} names the preset {name}")));
    }
    let unit = conn.unchecked_transaction()?;
    if unit.execute("delete from presets where name = ?1", params![name])? == 0 {
      return Err(no_preset(name));
    }
    unit.execute("delete from owned_preset_defaults where name = ?1 and owned = 0", params![name])?;
    unit.commit()?;
    Ok(())
  }

  /// The presets of `owner`'s own, by name.
  pub fn owned_presets(&self, owner: &str) -> Result<Vec<Preset>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare("select name, purpose, map, updated_at from owned_presets where owner = ?1 order by name")
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![owner], read_preset)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The preset `name` stands for to `owner`, with whether it is a shared one: the owner's own first, then the
  /// shared one.
  pub fn preset_for(&self, owner: Option<&str>, name: &str) -> Result<(Preset, bool), Refusal> {
    let conn = self.lock();
    if let Some(owner) = owner
      && let Some(own) = owned_preset(&conn, owner, name)?
    {
      return Ok((own, false));
    }
    shared_preset(&conn, name)?.map(|preset| (preset, true)).ok_or_else(|| no_preset(name))
  }

  /// `owner`'s preset under `name` made, or replaced whole; none is made under a shared preset's name.
  pub fn put_owned_preset(&self, owner: &str, name: &str, preset: &PresetPut) -> Result<Preset, Refusal> {
    let map = serde_json::to_string(&preset.map).map_err(|e| Refusal::Failed(e.to_string()))?;
    let conn = self.lock();
    if owned_preset(&conn, owner, name)?.is_none() && shared_preset(&conn, name)?.is_some() {
      return Err(Refusal::Conflict(format!("a shared preset is named {name}")));
    }
    conn.execute(
      "insert into owned_presets (owner, name, purpose, map, updated_at) values (?1, ?2, ?3, ?4, ?5)
       on conflict (owner, name) do update set purpose = excluded.purpose, map = excluded.map,
         updated_at = excluded.updated_at",
      params![owner, name, preset.purpose, map, now_ms()],
    )?;
    owned_preset(&conn, owner, name)?.ok_or_else(|| no_preset(name))
  }

  /// A preset of `owner`'s own taken away; refused for the one the owner's default names.
  pub fn remove_owned_preset(&self, owner: &str, name: &str) -> Result<(), Refusal> {
    let conn = self.lock();
    if owned_preset(&conn, owner, name)?.is_none() {
      return Err(no_preset(name));
    }
    if default_of(&conn, owner)?.is_some_and(|(held, shared)| !shared && held == name) {
      return Err(Refusal::Conflict(format!("the preset {name} is the default one here")));
    }
    conn.execute("delete from owned_presets where owner = ?1 and name = ?2", params![owner, name])?;
    Ok(())
  }

  /// The preset `owner` chose as its default, with whether it is a shared one.
  pub fn owned_default(&self, owner: &str) -> Result<Option<(String, bool)>, String> {
    default_of(&self.lock(), owner).map_err(|e| e.to_string())
  }

  /// `owner`'s default, its rooms or both changed at once; a default naming no preset changes nothing. The
  /// rooms are the whole of the owner's, a room of another owner moving to this one.
  pub fn change_owned(
    &self,
    owner: &str,
    default: Option<Option<&str>>,
    rooms: Option<&[i64]>,
  ) -> Result<(), Refusal> {
    let conn = self.lock();
    let unit = conn.unchecked_transaction()?;
    if let Some(default) = default {
      unit.execute("delete from owned_preset_defaults where owner = ?1", params![owner])?;
      if let Some(name) = default {
        let owned = owned_preset(&unit, owner, name)?.is_some();
        if !owned && shared_preset(&unit, name)?.is_none() {
          return Err(no_preset(name));
        }
        unit.execute(
          "insert into owned_preset_defaults (owner, name, owned) values (?1, ?2, ?3)",
          params![owner, name, owned],
        )?;
      }
    }
    if let Some(rooms) = rooms {
      unit.execute("delete from owned_preset_rooms where owner = ?1", params![owner])?;
      for room in rooms {
        unit.execute(
          "insert or replace into owned_preset_rooms (room_id, owner) values (?1, ?2)",
          params![room, owner],
        )?;
      }
    }
    unit.commit()?;
    Ok(())
  }

  /// Everything kept for `owner` taken away: its presets, its default and its rooms.
  pub fn remove_owner(&self, owner: &str) -> Result<(), Refusal> {
    let conn = self.lock();
    let unit = conn.unchecked_transaction()?;
    for table in ["owned_presets", "owned_preset_defaults", "owned_preset_rooms"] {
      unit.execute(&format!("delete from {table} where owner = ?1"), params![owner])?;
    }
    unit.commit()?;
    Ok(())
  }

  /// The last owner record revision followed, zero before the first.
  pub fn followed_owners(&self) -> Result<i64, String> {
    self
      .lock()
      .query_row("select revision from followed_owners where id = 1", [], |r| r.get(0))
      .optional()
      .map(|revision| revision.unwrap_or(0))
      .map_err(|e| e.to_string())
  }

  pub fn keep_followed_owners(&self, revision: i64) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into followed_owners (id, revision) values (1, ?1)
         on conflict (id) do update set revision = excluded.revision",
        params![revision],
      )
      .map(drop)
      .map_err(|e| e.to_string())
  }

  /// The owner the room `room` is paired with.
  pub fn room_owner(&self, room: i64) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row("select owner from owned_preset_rooms where room_id = ?1", params![room], |r| r.get(0))
      .optional()
      .map_err(|e| e.to_string())
  }

  /// The research settings last set through the route, as kept; none where none were.
  pub fn kept_research_settings(&self) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row("select value from research_settings where id = 1", [], |r| r.get(0))
      .optional()
      .map_err(|e| e.to_string())
  }

  pub fn keep_research_settings(&self, value: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into research_settings (id, value) values (1, ?1)
         on conflict (id) do update set value = excluded.value",
        params![value],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }
}

fn no_preset(name: &str) -> Refusal {
  Refusal::NotFound(format!("no preset {name}"))
}

fn shared_preset(conn: &Connection, name: &str) -> rusqlite::Result<Option<Preset>> {
  conn
    .query_row(
      "select name, purpose, map, updated_at from presets where name = ?1",
      params![name],
      read_preset,
    )
    .optional()
}

fn owned_preset(conn: &Connection, owner: &str, name: &str) -> rusqlite::Result<Option<Preset>> {
  conn
    .query_row(
      "select name, purpose, map, updated_at from owned_presets where owner = ?1 and name = ?2",
      params![owner, name],
      read_preset,
    )
    .optional()
}

fn default_of(conn: &Connection, owner: &str) -> rusqlite::Result<Option<(String, bool)>> {
  conn
    .query_row("select name, owned from owned_preset_defaults where owner = ?1", params![owner], |r| {
      Ok((r.get(0)?, !r.get::<_, bool>(1)?))
    })
    .optional()
}

// A turn's name added to those the run went out under, and `written` set as what it wrote where one is given.
fn keep_turn(unit: &Transaction<'_>, id: i64, name: &str, written: Option<&str>) -> Result<(), String> {
  let mut turns = listed(unit, id, "turns", "names")?;
  turns.push(name.to_string());
  unit
    .execute(
      "update research_runs set turns = ?2, written = coalesce(?3, written) where id = ?1",
      params![id, as_list(&turns), written],
    )
    .map_err(|e| e.to_string())?;
  Ok(())
}

// The list of `what` a run's `column` holds.
fn listed(
  unit: &Transaction<'_>,
  id: i64,
  column: &'static str,
  what: &str,
) -> Result<Vec<String>, String> {
  let held: String = unit
    .query_row(&format!("select {column} from research_runs where id = ?1"), params![id], |r| r.get(0))
    .map_err(|e| e.to_string())?;
  serde_json::from_str(&held)
    .map_err(|e| format!("research_runs.{column} of run {id} holds no list of {what}: {e}"))
}

fn as_list(entries: &[String]) -> String {
  serde_json::to_string(entries).unwrap_or_default()
}

// The JSON a run's `column` keeps, or none.
fn kept_json(
  conn: &Connection,
  id: i64,
  column: &'static str,
) -> Result<Option<serde_json::Value>, String> {
  let held: Option<String> = conn
    .query_row(&format!("select {column} from research_runs where id = ?1"), params![id], |r| r.get(0))
    .map_err(|e| e.to_string())?;
  held
    .map(|held| {
      serde_json::from_str(&held)
        .map_err(|e| format!("research_runs.{column} of run {id} holds no JSON: {e}"))
    })
    .transpose()
}
