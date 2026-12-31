//! What one account owns here, and its passing on as the account is deleted (`docs/api.md`, 「Removing an account」).

use rusqlite::params;

use super::Store;

/// An item or a research run an account owns, with the category it stands in where it stands in one.
#[derive(Debug, Clone)]
pub struct Placed {
  pub id: i64,
  pub category: Option<String>,
  /// The room a research run was asked from.
  pub room: Option<i64>,
}

/// Everything one account owns.
#[derive(Debug, Default)]
pub struct Held {
  pub categories: Vec<String>,
  pub items: Vec<Placed>,
  pub runs: Vec<Placed>,
  pub stack: Vec<i64>,
}

/// What of an account's things goes to another account; all else it owns is left naming no owner.
#[derive(Debug, Default)]
pub struct Passed {
  pub to: Option<i64>,
  pub categories: Vec<String>,
  pub items: Vec<i64>,
  pub runs: Vec<i64>,
  pub stack: Vec<i64>,
}

const RUN_CATEGORY: &str = "coalesce(
  (select category from queue where queue.run_id = research_runs.id limit 1),
  (select category from runs where runs.run_id = research_runs.id limit 1))";

impl Store {
  pub fn held_by(&self, account: i64) -> Result<Held, String> {
    let conn = self.lock();
    let placed = |sql: &str| {
      let mut statement = conn.prepare(sql)?;
      let rows = statement.query_map(params![account], |row| {
        Ok(Placed {
          id: row.get(0)?,
          category: row.get(1)?,
          room: row.get(2)?,
        })
      })?;
      rows.collect::<rusqlite::Result<Vec<_>>>()
    };
    let read = || -> rusqlite::Result<Held> {
      let mut statement =
        conn.prepare("select name from categories where owner_account = ?1 order by name")?;
      let categories =
        statement.query_map(params![account], |row| row.get(0))?.collect::<Result<_, _>>()?;
      let mut statement = conn.prepare("select id from stack where owner_account = ?1 order by id")?;
      let stack = statement.query_map(params![account], |row| row.get(0))?.collect::<Result<_, _>>()?;
      Ok(Held {
        categories,
        items: placed("select id, category, null from queue where owner_account = ?1 order by id")?,
        runs: placed(&format!(
          "select id, {RUN_CATEGORY}, room_id from research_runs where owner_account = ?1 order by id"
        ))?,
        stack,
      })
    };
    read().map_err(|e| e.to_string())
  }

  /// Passes `from`'s things on as `passed` says, each row's owner relation left to be written, and takes the room
  /// `from` was told in out of the categories it owned.
  pub fn pass_owned(&self, from: i64, passed: &Passed) -> Result<(), String> {
    let mut conn = self.lock();
    let listed = |ids: &[i64]| serde_json::to_string(ids).map_err(|e| e.to_string());
    let tables = [
      (
        "categories",
        "name",
        serde_json::to_string(&passed.categories).map_err(|e| e.to_string())?,
      ),
      ("queue", "id", listed(&passed.items)?),
      ("research_runs", "id", listed(&passed.runs)?),
      ("stack", "id", listed(&passed.stack)?),
    ];
    let mut write = || -> rusqlite::Result<()> {
      let tx = conn.transaction()?;
      tx.execute(
        "delete from recipients where origin = 'owner'
         and category in (select name from categories where owner_account = ?1)",
        params![from],
      )?;
      for (table, key, moved) in &tables {
        tx.execute(
          &format!(
            "update {table} set related = 0,
             owner_account = case when {key} in (select value from json_each(?3)) then ?2 end
             where owner_account = ?1"
          ),
          params![from, passed.to, moved],
        )?;
      }
      tx.commit()
    };
    write().map_err(|e| e.to_string())
  }
}
