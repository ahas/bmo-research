//! The research settings the runner is held to.

use super::*;

/// The settings every run is held to: as last set through the route, the settings file's otherwise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
  pub branch_role: String,
  pub strategy: String,
  pub host_interval_ms: Option<i64>,
  pub engine_interval_ms: Option<i64>,
  // None only on a row kept before the field was: `held` fills it with the defaults'.
  #[serde(default)]
  pub verify_provider: Option<String>,
  #[serde(default)]
  pub verify_model: Option<String>,
  pub keys: BTreeMap<String, KeyDefaults>,
}

impl Held {
  /// A key's branches and budget, or the key the settings name nothing for.
  pub fn key(&self, key: &str) -> Result<KeyDefaults, String> {
    self
      .keys
      .get(key)
      .copied()
      .ok_or_else(|| format!("the research settings name nothing for the key {key}"))
  }
}

/// The settings file's defaults.
pub fn defaults(app: &App) -> Held {
  let declared = &app.settings.research_settings;
  // A settings file naming `keys` answers only the keys it names, so a key it leaves out keeps the
  // settings' own default rather than falling out of the settings the boundary answers.
  let standard = crate::config::ResearchDefaults::default().keys;
  Held {
    branch_role: declared.branch_role.clone(),
    strategy: declared.strategy.clone(),
    host_interval_ms: declared.host_interval_ms,
    engine_interval_ms: declared.engine_interval_ms,
    verify_provider: Some(declared.verify_provider.clone()),
    verify_model: Some(declared.verify_model.clone()),
    keys: KEYS
      .iter()
      .filter_map(|key| {
        declared
          .keys
          .get(*key)
          .or_else(|| standard.get(*key))
          .map(|kept| ((*key).to_string(), *kept))
      })
      .collect(),
  }
}

/// The settings as they stand, and whether they were set through the route: those kept where they read, a key or a field they
/// leave out, or a budget a kept key names none of, taking the defaults'.
pub fn held(app: &App) -> Result<(Held, bool), String> {
  let fallback = defaults(app);
  let Some(text) = app.store.kept_research_settings()? else {
    return Ok((fallback, false));
  };
  let kept = serde_json::from_str::<Held>(&text)
    .map_err(|e| format!("research_settings holds {text:?}, which does not read as the settings: {e}"))?;
  let mut keys = fallback.keys;
  for (key, own) in kept.keys {
    if let Some(declared) = keys.get(&key).copied() {
      keys.insert(
        key,
        KeyDefaults {
          pages: own.pages.or(declared.pages),
          branch_pages: own.branch_pages.or(declared.branch_pages),
          ..own
        },
      );
    }
  }
  Ok((
    Held {
      keys,
      verify_provider: kept.verify_provider.or(fallback.verify_provider),
      verify_model: kept.verify_model.or(fallback.verify_model),
      ..kept
    },
    true,
  ))
}

/// The settings with a change laid over them, or why it cannot stand: a strategy outside the three, a gap
/// below nothing, a key that is no research key, branches below nothing, a budget of no page, or a role
/// agency's store does not hold.
pub fn changed(mut held: Held, change: &ResearchSettingsChange, roles: &[String]) -> Result<Held, String> {
  if let Some(strategy) = &change.strategy {
    if !STRATEGIES.contains(&strategy.as_str()) {
      return Err(format!("{strategy} is no fetch strategy: {}", STRATEGIES.join(", ")));
    }
    held.strategy.clone_from(strategy);
  }
  if let Some(role) = &change.branch_role {
    if !roles.contains(role) {
      return Err(format!("{role} is no role agency holds: {}", roles.join(", ")));
    }
    held.branch_role.clone_from(role);
  }
  for (gap, given) in [
    (&mut held.host_interval_ms, change.host_interval_ms),
    (&mut held.engine_interval_ms, change.engine_interval_ms),
  ] {
    if let Some(given) = given {
      if given.is_some_and(|ms| ms < 0) {
        return Err("a gap is a number of milliseconds, never below nothing".into());
      }
      *gap = given;
    }
  }
  for (kept, given) in [
    (&mut held.verify_provider, &change.verify_provider),
    (&mut held.verify_model, &change.verify_model),
  ] {
    if let Some(given) = given {
      *kept = Some(given.trim().to_owned());
    }
  }
  for key in change.keys.iter().flatten() {
    let Some(kept) = held.keys.get_mut(&key.key) else {
      return Err(format!("{} is no research key: {}", key.key, KEYS.join(", ")));
    };
    if key.branches < 0 {
      return Err(format!("{}: branches are never below nothing", key.key));
    }
    if key.pages.is_some_and(|pages| pages < 1) || key.branch_pages.is_some_and(|pages| pages < 1) {
      return Err(format!("{}: a budget reads one page at least", key.key));
    }
    *kept = KeyDefaults {
      branches: key.branches,
      pages: key.pages.or(kept.pages),
      branch_pages: key.branch_pages.or(kept.branch_pages),
    };
  }
  Ok(held)
}

/// The search engines' state, as the web tools answer it through the tool host, or why it could not be read.
pub async fn engines(app: &App) -> Result<Vec<SearchEngineState>, String> {
  let read = ToolHost::new(&app.settings)
    .system_call("explorer", "search_engines", json!({}))
    .await?;
  let listed = read["engines"].as_array().ok_or("the web tools named no engines")?;
  let text = |engine: &Value, name: &str| engine[name].as_str().map(str::to_owned);
  let named = |engine: &Value, name: &str| {
    text(engine, name).ok_or_else(|| format!("the web tools named an engine with no {name}: {engine}"))
  };
  listed
    .iter()
    .map(|engine| {
      Ok(SearchEngineState {
        name: named(engine, "name")?,
        category: text(engine, "category"),
        state: named(engine, "state")?,
        reason: text(engine, "reason"),
        observed_at: engine["observed_at"].as_i64(),
        suspended_until: engine["suspended_until"].as_i64(),
      })
    })
    .collect()
}

/// The settings as the routes answer them, with the engines' state.
pub async fn view(app: &App, held: &Held, set: bool) -> ResearchSettings {
  let (engines, engines_unread) = match engines(app).await {
    Ok(engines) => (Some(engines), None),
    Err(why) => (None, Some(why)),
  };
  ResearchSettings {
    branch_role: held.branch_role.clone(),
    strategy: held.strategy.clone(),
    host_interval_ms: held.host_interval_ms,
    engine_interval_ms: held.engine_interval_ms,
    verify_provider: held.verify_provider.clone().unwrap_or_default(),
    verify_model: held.verify_model.clone().unwrap_or_default(),
    keys: KEYS
      .iter()
      .filter_map(|key| {
        held.keys.get(*key).map(|kept| ResearchKeySettings {
          key: key.to_string(),
          branches: kept.branches,
          pages: kept.pages,
          branch_pages: kept.branch_pages,
        })
      })
      .collect(),
    source: if set { "set" } else { "default" }.into(),
    engines,
    engines_unread,
    branch_roles: Vec::new(),
  }
}
