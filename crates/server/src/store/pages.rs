//! A filed page's state.

use super::*;

impl Store {
  /// A filed document's page opened (`docs/store.md`, `pages`): finished for `item_id`, or for the run told to
  /// its room that filed it where none is named; holding `languages` and no narration, lacking `pending`, and
  /// asked at `retry_at` where the daemon does not finish it first. A page opened again starts over, its tries
  /// kept.
  pub fn open_page(
    &self,
    document_id: i64,
    item_id: Option<i64>,
    languages: &[String],
    pending: &[String],
    retry_at: Option<i64>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into pages (document_id, item_id, languages, narrations, pending, pending_retry_at)
           values (?1, ?2, ?3, '[]', ?4, ?5)
         on conflict (document_id) do update set item_id = excluded.item_id, languages = excluded.languages,
           narrations = '[]', pending = excluded.pending, pending_retry_at = excluded.pending_retry_at",
        params![document_id, item_id, words_json(languages), words_json(pending), retry_at],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// What a document's page is about to be asked for — its Korean side, a narration, or both — counted, and
  /// its next try set at `retry_at`, so what the daemon never finished is asked again. Answers how it stands.
  pub fn claim_page(
    &self,
    document_id: i64,
    retry_at: i64,
    korean: bool,
    narration: bool,
  ) -> Result<PageState, String> {
    self
      .lock()
      .execute(
        "update pages set translation_tries = translation_tries + ?2, narration_tries = narration_tries + ?3,
           pending_retry_at = ?4 where document_id = ?1",
        params![document_id, korean as i64, narration as i64, retry_at],
      )
      .map_err(|e| e.to_string())?;
    self.page_state(document_id)
  }

  /// How a document's page stands: the languages and narrations it holds, what it was last found lacking, the
  /// tries asked of each, and when what it lacks is asked again; nothing held for a document with no page.
  pub fn page_state(&self, document_id: i64) -> Result<PageState, String> {
    self
      .lock()
      .query_row(
        "select languages, narrations, translation_tries, narration_tries, pending_retry_at, pending from pages
         where document_id = ?1",
        params![document_id],
        |r| {
          Ok(PageState {
            languages: stored_list(r, 0, "pages.languages")?,
            narrations: stored_list(r, 1, "pages.narrations")?,
            pending: stored_list(r, 5, "pages.pending")?,
            translation_tries: r.get(2)?,
            narration_tries: r.get(3)?,
            retry_at: r.get(4)?,
          })
        },
      )
      .optional()
      .map(Option::unwrap_or_default)
      .map_err(|e| e.to_string())
  }

  /// A page's Korean side had: kept, and its document's page holding both languages.
  pub fn keep_rendering(&self, document_id: i64, rendering: &Rendering) -> Result<(), String> {
    let conn = self.lock();
    conn
      .execute(
        "insert or replace into renderings (document_id, title, description, body, created_at)
         values (?1, ?2, ?3, ?4, ?5)",
        params![document_id, rendering.title, rendering.description, rendering.body, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    conn
      .execute(
        "update pages set languages = ?2 where document_id = ?1",
        params![document_id, words_json(&["ko".to_string(), "en".to_string()])],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A page's Korean side set aside (`docs/api.md`, 「The page」): its document's page holding `languages` `en`
  /// alone, `pending` naming `korean` among what it lacks, and its retry wait due at `retry_at`, so the Korean
  /// side is asked again as any pending part.
  pub fn set_aside_korean(&self, document_id: i64, retry_at: i64) -> Result<(), String> {
    let mut pending = self.page_state(document_id)?.pending;
    if !pending.iter().any(|lacks| lacks == "korean") {
      pending.insert(0, "korean".to_string());
    }
    self
      .lock()
      .execute(
        "update pages set languages = ?2, pending = ?3, pending_retry_at = ?4 where document_id = ?1",
        params![document_id, words_json(&["en".to_string()]), words_json(&pending), retry_at],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A page's Korean side as it was kept, or none where it has none.
  pub fn rendering(&self, document_id: i64) -> Result<Option<Rendering>, String> {
    self
      .lock()
      .query_row(
        "select title, description, body from renderings where document_id = ?1",
        params![document_id],
        |r| {
          Ok(Rendering {
            title: r.get(0)?,
            description: r.get(1)?,
            body: r.get(2)?,
          })
        },
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A part of a page's Korean side as it was had, by its English text, or none where it was not.
  pub fn translated_part(&self, document_id: i64, english: &str) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row(
        "select korean from translated_parts where document_id = ?1 and english = ?2",
        params![document_id, english],
        |r| r.get(0),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A part of a page's Korean side had, kept by its English text.
  pub fn keep_translated_part(&self, document_id: i64, english: &str, korean: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or replace into translated_parts (document_id, english, korean) values (?1, ?2, ?3)",
        params![document_id, english, korean],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A text a page holds beside its run's result (`docs/store.md`, `page_texts`), or none.
  pub fn page_text(&self, document_id: i64, name: &str) -> Result<Option<String>, String> {
    self
      .lock()
      .query_row(
        "select text from page_texts where document_id = ?1 and name = ?2",
        params![document_id, name],
        |r| r.get(0),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A text a page holds, kept in place of the one it held.
  pub fn keep_page_text(&self, document_id: i64, name: &str, text: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or replace into page_texts (document_id, name, text) values (?1, ?2, ?3)",
        params![document_id, name, text],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A text a page held, dropped.
  pub fn drop_page_text(&self, document_id: i64, name: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "delete from page_texts where document_id = ?1 and name = ?2",
        params![document_id, name],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// A page's one check, or none where it was not had.
  pub fn check(&self, document_id: i64) -> Result<Option<PageCheck>, String> {
    self
      .lock()
      .query_row(
        "select answer, applied, remade from page_checks where document_id = ?1",
        params![document_id],
        |r| {
          Ok(PageCheck {
            answer: r.get(0)?,
            applied: stored_list(r, 1, "page_checks.applied")?,
            remade: stored_list(r, 2, "page_checks.remade")?,
          })
        },
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// A page's check kept as it answered, none of its fixes applied; a check kept before stands.
  pub fn keep_check(&self, document_id: i64, answer: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or ignore into page_checks (document_id, answer, checked_at) values (?1, ?2, ?3)",
        params![document_id, answer, now_ms()],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The fixes of a page's check applied or left out so far, and the narrations it had made again.
  pub fn keep_check_applied(
    &self,
    document_id: i64,
    applied: &[usize],
    remade: &[String],
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update page_checks set applied = ?2, remade = ?3 where document_id = ?1",
        params![document_id, serde_json::to_string(applied).unwrap_or_default(), words_json(remade)],
      )
      .map_err(|e| e.to_string())?;
    Ok(())
  }

  /// The narrations a document's page plays.
  pub fn keep_narrations(&self, document_id: i64, narrations: &[String]) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update pages set narrations = ?2 where document_id = ?1",
        params![document_id, words_json(narrations)],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// The synthesis kept for a page's narration in `language` and how many characters it was asked to speak,
  /// or none where none is on its way.
  pub fn synthesis(&self, document_id: i64, language: &str) -> Result<Option<(i64, i64)>, String> {
    self
      .lock()
      .query_row(
        "select synthesis_id, characters from syntheses where document_id = ?1 and language = ?2",
        params![document_id, language],
        |r| Ok((r.get(0)?, r.get(1)?)),
      )
      .optional()
      .map_err(|e| e.to_string())
  }

  /// The synthesis just asked for a page's narration in `language`, of a text of `characters`, kept until
  /// its sound is attached.
  pub fn keep_synthesis(
    &self,
    document_id: i64,
    language: &str,
    synthesis_id: i64,
    characters: i64,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert or replace into syntheses (document_id, language, synthesis_id, characters, asked_at)
         values (?1, ?2, ?3, ?4, ?5)",
        params![document_id, language, synthesis_id, characters, now_ms()],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A page's narration in `language` no longer on its way: its sound attached, or its synthesis ended
  /// without one.
  pub fn forget_synthesis(&self, document_id: i64, language: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "delete from syntheses where document_id = ?1 and language = ?2",
        params![document_id, language],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// How often a page's narration in `language` was asked anew, after a synthesis that ended without its sound
  /// or a check that rewrote it; none where it never was.
  pub fn narration_renewed(&self, document_id: i64, language: &str) -> Result<i64, String> {
    self
      .lock()
      .query_row(
        "select renewed from narration_asks where document_id = ?1 and language = ?2",
        params![document_id, language],
        |r| r.get(0),
      )
      .optional()
      .map(Option::unwrap_or_default)
      .map_err(|e| e.to_string())
  }

  /// A page's narration in `language` asked anew: its count bumped, so its next synthesis is a new one.
  pub fn renew_narration(&self, document_id: i64, language: &str) -> Result<(), String> {
    self
      .lock()
      .execute(
        "insert into narration_asks (document_id, language, renewed) values (?1, ?2, 1)
           on conflict (document_id, language) do update set renewed = renewed + 1",
        params![document_id, language],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A page whose document the archive no longer holds closed as failed (`docs/runner.md`, 「The page」): lacking
  /// nothing and never asked again, every item its document was filed for keeping `error`, and one still
  /// `finishing` waiting again until `retry_at`. Answers the items that wait again.
  pub fn close_gone_page(&self, document_id: i64, error: &str, retry_at: i64) -> Result<Vec<i64>, String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_ms();
    tx.execute(
      "insert into pages (document_id, gone_at) values (?1, ?2)
       on conflict (document_id) do update set gone_at = excluded.gone_at, pending = '[]',
         pending_retry_at = null",
      params![document_id, now],
    )
    .map_err(|e| e.to_string())?;
    let waiting: Vec<i64> = {
      let mut stmt = tx
        .prepare("select id from queue where document_id = ?1 and state = 'finishing' order by id")
        .map_err(|e| e.to_string())?;
      stmt
        .query_map(params![document_id], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
    };
    tx.execute(
      "update queue set state = case when state = 'finishing' then 'waiting' else state end,
         retry_at = case when state = 'finishing' then ?3 else retry_at end,
         error = ?2, error_at = ?4, changed_at = ?4
       where document_id = ?1",
      params![document_id, error, retry_at, now],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(waiting)
  }

  /// What a document's page still lacks, and when it is asked again, or none where it lacks nothing.
  pub fn pend_page(
    &self,
    document_id: i64,
    pending: &[String],
    retry_at: Option<i64>,
  ) -> Result<(), String> {
    self
      .lock()
      .execute(
        "update pages set pending = ?2, pending_retry_at = ?3 where document_id = ?1",
        params![document_id, words_json(pending), retry_at],
      )
      .map(|_| ())
      .map_err(|e| e.to_string())
  }

  /// A whole page's report about to be told: every item its document was filed for that stands
  /// `finishing` is `reported`, or `fit` where its document asks the owner's word. Answers whether `item_id`
  /// was among them, so a report is told once and a dismissed item's not at all.
  pub fn finished(&self, item_id: i64, document_id: i64) -> Result<bool, String> {
    let mut conn = self.lock();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let finishing: bool = tx
      .query_row(
        "select exists (select 1 from queue where id = ?1 and state = 'finishing')",
        params![item_id],
        |r| r.get(0),
      )
      .map_err(|e| e.to_string())?;
    tx.execute(
      "update queue set state = case when fit then 'fit' else 'reported' end, changed_at = ?2
       where document_id = ?1 and state = 'finishing'",
      params![document_id, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(finishing)
  }

  /// The items whose document's page has a pending part due and is finished for them, while they stand
  /// finishing, reported, fit or taken.
  pub fn pages_due(&self, now: i64) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where state in ('finishing', 'reported', 'fit', 'taken')
           and exists (select 1 from pages where pages.document_id = queue.document_id
             and pages.item_id = queue.id and pages.gone_at is null
             and pages.pending_retry_at is not null and pages.pending_retry_at <= ?1)
           order by (select pages.pending_retry_at from pages where pages.document_id = queue.document_id), id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![now], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// The runs told to their room whose document's page has a pending part due (`docs/runner.md`, 「The
  /// narration's sound」), whatever their outcome.
  pub fn run_pages_due(&self, now: i64) -> Result<Vec<ResearchRunRow>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {RESEARCH_RUN_COLUMNS} from research_runs where tells = 1 and state = 'closed'
           and exists (select 1 from pages where pages.document_id = research_runs.document_id
             and pages.item_id is null and pages.gone_at is null
             and pages.pending_retry_at is not null and pages.pending_retry_at <= ?1)
           order by id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map(params![now], read_research_run)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }

  /// Every item holding a page, for the item its document's run was asked for, in the order of the documents.
  pub fn filed_pages(&self) -> Result<Vec<Item>, String> {
    let conn = self.lock();
    let mut stmt = conn
      .prepare(&format!(
        "select {ITEM_COLUMNS} from queue where document_id is not null and run_id is not null
           and exists (select 1 from runs where runs.run_id = queue.run_id and runs.item_id = queue.id)
           and not exists (select 1 from pages where pages.document_id = queue.document_id
             and pages.gone_at is not null)
           order by document_id, id"
      ))
      .map_err(|e| e.to_string())?;
    stmt
      .query_map([], read_item)
      .map_err(|e| e.to_string())?
      .collect::<Result<Vec<_>, _>>()
      .map_err(|e| e.to_string())
  }
}
