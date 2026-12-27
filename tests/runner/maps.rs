//! The map of a run's ask: its preset chosen, its refusals, its language, and the node passes and missing nodes
//! of a mapped run (`docs/runner.md`, 「The node passes」 and 「The fill」).

use super::*;

fn keys(of: &[&str]) -> Vec<String> {
  of.iter().map(|key| (*key).to_owned()).collect()
}

/// The keys of the nodes a run is held to, as its row keeps them, and the preset they came from.
fn held_nodes(ground: &support::Ground, run: i64) -> (Option<String>, Vec<String>) {
  let row = ground.app.store.research_run(run).unwrap();
  let keys = row
    .nodes
    .map(|map| map.nodes.into_iter().map(|node| node.key).collect())
    .unwrap_or_default();
  (row.preset, keys)
}

#[tokio::test]
async fn a_run_carries_the_map_of_its_ask_and_the_one_round_list_of_its_key() {
  let (ground, _base, client) = served().await;
  let seeded: Vec<String> = seed_preset("product").map.nodes.iter().map(|node| node.key.clone()).collect();
  let usual: Vec<String> = seeded.iter().filter(|key| *key != "measurement").cloned().collect();
  let (usual, all): (&[String], &[String]) = (&usual, &seeded);
  let none: &[&str] = &[];
  let rounds = &words::runner().rounds["search"].rounds;
  let cases = [
    ("search", None, none, Some(usual)),
    ("search", Some("product"), none, Some(usual)),
    ("search", Some("product"), &["measurement"], Some(all)),
  ];
  for (key, preset, include, nodes) in cases {
    let asked = client
      .ask_research(&ResearchRunAsk {
        key: key.into(),
        preset: preset.map(str::to_owned),
        include: include.iter().map(|key| (*key).to_owned()).collect(),
        ..basic_ask()
      })
      .await
      .unwrap();
    let asked_id = asked.run_id;
    let run = closed(&ground, asked_id).await;
    let (held, keys) = held_nodes(&ground, asked_id);
    assert_eq!(held.as_deref(), nodes.map(|_| "product"), "{key} {preset:?}");
    assert_eq!(keys, nodes.unwrap_or_default(), "{key} {preset:?} {include:?}");
    let turn = &ground.turns_named(&format!("research-{asked_id}"))[0];
    let prompt = turn["prompt"].as_str().unwrap();
    for node in &seeded {
      assert_eq!(prompt.contains(&format!("- {node} :: ")), keys.contains(node), "{key}: {node}");
    }
    let asked: Vec<String> = run
      .turns
      .iter()
      .filter(|name| rounds.iter().any(|r| name.ends_with(&format!("-{r}"))))
      .cloned()
      .collect();
    let expected: Vec<String> = rounds.iter().map(|r| format!("research-{}-{r}", asked_id)).collect();
    assert_eq!(asked, expected, "one key carries one round list: {:?}", run.turns);
  }
}

/// The passes a mapped run takes are bounded by the map it carries: `per_node` of `[nodes]` for each node of
/// it, however many nodes its passes keep adding (`docs/runner.md`, 「The node passes」).
#[tokio::test]
async fn the_passes_a_run_takes_follow_the_size_of_its_map() {
  let (ground, _base, client) = served().await;
  let node = |key: &str| PresetNode {
    key: key.into(),
    ko: key.into(),
    en: key.into(),
    holds: "what it holds".into(),
    optional: false,
    x: None,
    y: None,
  };
  ground
    .app
    .store
    .put_preset(
      "pair",
      &PresetPut {
        purpose: "a question after one value".into(),
        map: PresetMap {
          nodes: vec![node("answer"), node("basis")],
          links: vec![],
        },
      },
    )
    .unwrap();
  let per_node = words::runner().nodes.per_node;
  for (preset, nodes) in [(None, 6), (Some("pair"), 2)] {
    let asked = client
      .ask_research(&ResearchRunAsk {
        key: "search".into(),
        preset: preset.map(str::to_owned),
        ..basic_ask()
      })
      .await
      .unwrap();
    let run = asked.run_id;
    // Every pass writes a result with one node of its own beside the map's, so the passes run to their bound.
    let added: Vec<String> = (1..=per_node * nodes * 2).map(|n| format!("extra-{n}")).collect();
    let added: Vec<&str> = added.iter().map(String::as_str).collect();
    ground.world.lock().unwrap().node = added
      .iter()
      .map(|extra| mapped_result(&USUAL, &[*extra]))
      .collect::<std::collections::VecDeque<String>>();
    let closed = closed(&ground, run).await;
    let passes = closed.turns.iter().filter(|name| name.contains("-node-")).count();
    assert_eq!(passes, per_node * nodes, "{preset:?}: {:?}", closed.turns);
  }
}

#[tokio::test]
async fn a_room_s_run_naming_no_preset_picks_one_in_its_choice_turn() {
  for chosen in ["troubleshoot", "survey"] {
    let (ground, _base, client) = served().await;
    ground.world.lock().unwrap().preset = Some(chosen.into());
    let asked = client
      .ask_research(&ResearchRunAsk {
        key: "search".into(),
        query: "Why does the lamp flicker?".into(),
        room_id: Some(5),
        ..ResearchRunAsk::default()
      })
      .await
      .unwrap();
    let run = closed(&ground, asked.run_id).await;
    assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
    let (held, keys) = held_nodes(&ground, asked.run_id);
    let expected: Vec<String> = seed_preset(chosen).map.nodes.iter().map(|node| node.key.clone()).collect();
    assert_eq!(held.as_deref(), Some(chosen));
    assert_eq!(keys, expected);
    let choice = ground.turns_named("research-1-preset");
    assert_eq!(choice.len(), 1);
    let choice_prompt = choice[0]["prompt"].as_str().unwrap();
    for name in ["default", "product", "simple", "survey", "troubleshoot"] {
      let preset = seed_preset(name);
      assert!(choice_prompt.contains(&format!("- {name} :: {}", preset.purpose)), "{choice_prompt}");
    }
    let task = ground.turns_named("research-1");
    assert_eq!(task.len(), 1);
    let prompt = task[0]["prompt"].as_str().unwrap();
    for key in &expected {
      assert!(prompt.contains(&format!("- {key} :: ")), "{key}: {prompt}");
    }
    assert_eq!(run.turns.first().map(String::as_str), Some("research-1-preset"));
  }
}

#[tokio::test]
async fn a_run_is_mapped_by_its_owner_s_preset_named_by_the_ask_or_chosen_as_its_default() {
  let (ground, base, client) = served().await;
  // The operator's commands name no one; a person's research with an owner's presets is judged on its record.
  let unit = ResearchClient::new(&base).with_token("test-token");
  for (label, room) in [("group:1", "5"), ("group:2", "6")] {
    let record = support::Owned {
      room: Some(room.into()),
      archived: false,
      deleted: false,
      revision: 1,
      people: [(support::ACCOUNT, "edit")].into_iter().collect(),
    };
    ground.world.lock().unwrap().owners.insert(label.to_owned(), record);
  }
  let map = seed_preset("simple").map.clone();
  let own = PresetPut {
    purpose: "An owner's.".into(),
    map,
  };
  unit.put_owned_preset("group:1", "ours", &own).await.unwrap();
  unit
    .change_owned_presets(
      "group:1",
      &OwnedPresetsChange {
        default: Some(Some("ours".into())),
        rooms: Some(vec![5]),
      },
    )
    .await
    .unwrap();
  let room = |id: i64, preset: Option<&str>| ResearchRunAsk {
    room_id: Some(id),
    preset: preset.map(str::to_owned),
    ..basic_ask()
  };

  // A paired room's run naming none takes the default with no choice turn; one naming it takes it too.
  for preset in [None, Some("ours")] {
    let asked = client.ask_research(&room(5, preset)).await.unwrap();
    closed(&ground, asked.run_id).await;
    assert_eq!(held_nodes(&ground, asked.run_id).0.as_deref(), Some("ours"));
    assert!(ground.turns_named(&format!("research-{}-preset", asked.run_id)).is_empty());
  }
  // The label of the route stands in for the room's.
  let asked = client.ask_owned_research("group:1", &room(8, None)).await.unwrap();
  closed(&ground, asked.run_id).await;
  assert_eq!(held_nodes(&ground, asked.run_id).0.as_deref(), Some("ours"));
  // A room paired with no owner, and another owner's label, reach no preset of this one.
  for refused in [
    client.ask_research(&room(8, Some("ours"))).await,
    client.ask_owned_research("group:2", &room(5, Some("ours"))).await,
  ] {
    let refused = refused.unwrap_err();
    assert!(
      refused.starts_with("400 bad-request") && refused.contains("no preset ours"),
      "{refused}"
    );
  }
}

#[tokio::test]
async fn a_choice_turn_naming_no_preset_takes_the_default_one() {
  for answer in ["", "I think the first one"] {
    let (ground, _base, client) = served().await;
    ground.world.lock().unwrap().preset = Some(answer.into());
    let asked = client.ask_research(&basic_ask()).await.unwrap();
    let run = closed(&ground, asked.run_id).await;
    assert_eq!(run.outcome.as_deref(), Some("answered"), "{answer:?}: {:?}", run.error);
    let (held, keys) = held_nodes(&ground, asked.run_id);
    let expected: Vec<String> = seed_preset("default")
      .map
      .nodes
      .iter()
      .filter(|node| !node.optional)
      .map(|node| node.key.clone())
      .collect();
    assert_eq!(held.as_deref(), Some("default"), "{answer:?}");
    assert_eq!(keys, expected, "{answer:?}");
    let log = ground.app.store.research_log(asked.run_id).unwrap();
    assert!(
      log.iter().any(|line| line.kind == "preset" && line.text.contains("default")),
      "{answer:?}: {log:?}"
    );
  }
}

#[tokio::test]
async fn a_run_whose_map_is_already_set_asks_no_choice_turn() {
  let (ground, _base, client) = served().await;
  let named = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      preset: Some("product".into()),
      ..basic_ask()
    })
    .await
    .unwrap();
  closed(&ground, named.run_id).await;
  assert!(ground.turns_named(&format!("research-{}-preset", named.run_id)).is_empty());

  let page = launch(
    ground.app.clone(),
    basic_ask(),
    Filing::Page(PageAsk {
      category: "manual".into(),
      ..PageAsk::default()
    }),
    None,
    None,
  )
  .await
  .ok()
  .unwrap();
  closed(&ground, page.run_id).await;
  assert!(ground.turns_named(&format!("research-{}-preset", page.run_id)).is_empty());

  let references = client
    .ask_research(&ResearchRunAsk {
      key: "references".into(),
      query: "A dossier".into(),
      options: Some(json!({
        "subjectKey": "s-1",
        "kind": "character",
        "language": "en",
        "candidateLimit": 4,
        "requireLicence": false
      })),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, references.run_id).await;
  assert!(ground.turns_named(&format!("research-{}-preset", references.run_id)).is_empty());
}

#[tokio::test]
async fn an_ask_its_map_cannot_stand_on_is_refused_before_a_run_is_opened() {
  let (ground, base, _client) = served().await;
  for (body, why) in [
    (json!({"key": "references", "query": "Q", "preset": "product"}), "carries no map"),
    (json!({"key": "references", "query": "Q", "include": ["measurement"]}), "carries no map"),
    (json!({"key": "search", "query": "Q", "preset": "nowhere"}), "no preset nowhere"),
    (json!({"key": "search", "query": "Q", "include": ["purpose"]}), "includes no node"),
    (json!({"key": "search", "query": "Q", "include": ["nothing"]}), "includes no node"),
    (
      json!({"key": "search", "query": "Q", "preset": "product", "include": ["purpose"]}),
      "no optional node",
    ),
    (
      json!({"key": "search", "query": "Q", "preset": "product", "include": ["nothing"]}),
      "no optional node",
    ),
  ] {
    let (status, said) = raw(&base, reqwest::Method::POST, "/research-runs", body.clone()).await;
    assert_eq!(
      (status, said["code"].as_str()),
      (StatusCode::BAD_REQUEST, Some("bad-request")),
      "{body}"
    );
    assert!(said["error"].as_str().unwrap().contains(why), "{body}: {said}");
  }
  assert!(ground.app.store.research_run(1).is_err(), "no run was opened");
}

#[tokio::test]
async fn a_run_s_language_is_ko_or_en() {
  let (ground, base, _client) = served().await;
  let (status, said) = raw(
    &base,
    reqwest::Method::POST,
    "/research-runs",
    json!({"key": "search", "query": "Q", "language": "fr"}),
  )
  .await;
  assert_eq!((status, said["code"].as_str()), (StatusCode::BAD_REQUEST, Some("bad-request")));
  assert!(said["error"].as_str().unwrap().contains("ko or en"), "{said}");
  assert!(ground.app.store.research_run(1).is_err(), "no run was opened");
}

#[test]
fn a_run_s_language_gives_a_room_s_document_its_narration_and_language() {
  let result = "TITLE: Thing\nLISTEN:\nIt is fast.\n\nVERDICT:\nIt is fast.\n";
  let drawn = draw(result, words::search_document("en"));
  let query = "Which is fastest?";
  let pending = research_server::document::room_pending("ko");
  assert_eq!(pending, ["narration-ko"]);
  let labels = research_server::document::room_labels(&drawn, 7, "search", query, "ko", &pending);
  assert_eq!(labels["languages"], "ko");
  assert_eq!(labels["pending"], "narration-ko");
  assert_eq!(labels["query"], query);
}

#[test]
fn a_mapped_request_names_each_node_and_link_in_the_language_of_the_question() {
  let map = &seed_preset("product").map;
  let kept = research_server::config::ResearchDefaults::default().keys["search"];
  let (claims, figures) = (&map.nodes[0], &map.nodes[1]);
  let korean = format!("{} Thing-7B?", claims.ko);
  for (query, from, to) in [
    ("Which is fastest?", &figures.en, &claims.en),
    (korean.as_str(), &figures.ko, &claims.ko),
  ] {
    let ask = ResearchRunAsk {
      query: query.into(),
      ..basic_ask()
    };
    let asked = research_server::runner::request(&ask, "The question.", kept, Some(map));
    assert!(asked.contains(&format!("- maker-claims :: {to} :: {}", claims.holds)), "{asked}");
    assert!(asked.contains(&format!("- {from} -> {to} :: {}", map.links[0].label)), "{asked}");

    let plain = research_server::runner::request(&ask, "The question.", kept, None);
    assert!(asked.starts_with(plain.split("Asked at").next().unwrap()), "{plain}");
    assert!(!plain.contains(&claims.holds) && !plain.contains('{'), "{plain}");
  }
}

#[test]
fn the_passes_take_what_was_left_then_the_run_s_nodes_then_the_added_ones_each_once_up_to_the_most() {
  let required = keys(&["a", "b", "c"]);
  let added = keys(&["b", "x", "y", "x"]);
  let order =
    |left: &[&str], dug: &[&str], most| node_order(&keys(left), &required, &added, &keys(dug), most);
  assert_eq!(order(&[], &[], 14), keys(&["a", "b", "c", "x", "y"]));
  assert_eq!(order(&[], &["a", "x"], 14), keys(&["b", "c", "y"]));
  assert_eq!(order(&[], &["a", "x"], 3), keys(&["b"]));
  assert_eq!(order(&["z", "x"], &["a", "x"], 4), keys(&["z", "b"]));
  assert!(order(&["z"], &[], 0).is_empty());
}

#[tokio::test]
async fn a_deep_run_digs_into_each_node_and_is_asked_to_fill_the_ones_left_out() {
  let (ground, _base, client) = served().await;
  let first = mapped_result(&["maker-claims"], &[]);
  let whole = mapped_result(&USUAL, &["Price"]);
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, first.clone());
    world.node = std::iter::repeat_n(whole.clone(), 7).collect();
    world.fill = std::collections::VecDeque::from(vec![whole.clone()]);
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      ..basic_ask()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;
  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);

  let row = ground.app.store.research_run(asked.run_id).unwrap();
  let kept: Vec<&str> = row.answered.iter().map(String::as_str).take(8).collect();
  assert_eq!(
    kept,
    [
      "node:maker-claims",
      "added:Price",
      "node:maker-figures",
      "node:verification",
      "node:community",
      "node:capabilities",
      "node:purpose",
      "node:Price",
    ],
    "the run's nodes, then the added one, up to seven, before the rounds"
  );

  let asked_of = |n: usize| {
    ground.turns_named(&format!("research-1-node-{n}"))[0]["prompt"]
      .as_str()
      .unwrap()
      .to_owned()
  };
  let claims = &seed_preset("product").map.nodes[0];
  assert!(asked_of(1).contains(&format!("maker-claims ({:?}). It holds: {}", claims.en, claims.holds)));
  assert!(
    asked_of(7).contains("\"Price\". It holds: what its section says so far."),
    "{}",
    asked_of(7)
  );
  assert!(asked_of(2).contains("SECTION: Price"), "each pass is handed what the one before wrote");
  assert!(ground.turns_named("research-1-node-8").is_empty());

  let digging: Vec<Value> = sessions(&ground)
    .into_iter()
    .filter(|s| s["labels"]["research"]["pages"] == json!(words::runner().nodes.pages))
    .collect();
  assert_eq!(digging.len(), 1, "the passes share one session: {digging:?}");

  let fill = ground.turns_named("research-1-fill-1")[0]["prompt"].as_str().unwrap().to_owned();
  assert!(
    fill.contains("no section stands for the node maker-figures (\"Maker's figures\")"),
    "{fill}"
  );
  assert!(fill.contains(&words::runner().fill.node), "{fill}");
  assert!(!fill.contains(&words::runner().fill.product), "{fill}");
  assert!(!fill.contains("for the node maker-claims"), "{fill}");
  assert!(ground.turns_named("research-1-rewrite-1").is_empty(), "the fill left no node missing");
}

#[tokio::test]
async fn a_node_still_missing_is_sent_back_and_holds_nothing_back_once_the_sends_are_spent() {
  let (ground, _base, client) = served().await;
  let short = mapped_result(&USUAL[..5], &[]);
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, short.clone());
    world.rewrite = Some(short.clone());
  }
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      preset: Some("product".into()),
      ..basic_ask()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;

  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  assert_eq!(
    ground.turns_named("research-1-node-1").len(),
    1,
    "the map's nodes are dug into all the same"
  );
  let sends = words::runner().review.sends;
  let rewrite = ground.turns_named("research-1-rewrite-1")[0]["prompt"].as_str().unwrap().to_owned();
  assert!(
    rewrite.contains("The node purpose (\"What it is for\") of the map stands in no section."),
    "{rewrite}"
  );
  assert_eq!(ground.turns_named(&format!("research-1-rewrite-{sends}")).len(), 1);
  assert!(ground.turns_named("research-1-settle").is_empty());
  let log = ground.app.store.research_log(1).unwrap();
  assert!(
    log.iter().any(|line| line.kind == "review"
      && line.text.contains("holds the document back no further: purpose (\"What it is for\").")),
    "{log:?}"
  );

  let words = words::search_document("en");
  let map = &seed_preset("product").map;
  let purpose = &map.nodes[6];
  let body = ground.run_documents()[0]["body"].as_str().unwrap().to_owned();
  let marked = format!("{} ({})", purpose.en, words.not_established);
  let held = format!("- {}: {}", purpose.en, purpose.holds);
  assert!(!body.contains(&format!("## {marked}")), "{body}");
  assert!(!body.contains(&format!("## {}", purpose.en)), "{body}");
  assert!(!body.contains("sent back"), "{body}");
  assert!(body.contains(&held), "{held}: {body}");
  assert!(
    body.find(&held).unwrap() > body.find(&format!("## {}", words.unconfirmed)).unwrap(),
    "{body}"
  );
  let written = ground.app.store.research_run(1).unwrap().written.unwrap();
  let read = mindmap::read(&written);
  let node = read.nodes.iter().find(|node| node.key == "purpose").unwrap();
  assert_eq!((node.name.as_str(), node.marked), (marked.as_str(), true));
  assert!(mindmap::lacking(&written, map).iter().all(|node| node.key == "measurement"));
}

#[tokio::test]
async fn a_korean_document_keeps_a_node_nothing_was_established_on_in_its_language() {
  let (ground, _base, client) = served().await;
  let short = mapped_result(&USUAL[..5], &[]);
  {
    let mut world = ground.world.lock().unwrap();
    world.raw.insert(1, short.clone());
    world.rewrite = Some(short);
  }
  let map = &seed_preset("product").map;
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: format!("{} Thing-7B?", map.nodes[0].ko),
      preset: Some("product".into()),
      ..basic_ask()
    })
    .await
    .unwrap();
  closed(&ground, asked.run_id).await;

  let words = words::search_document("ko");
  let body = ground.run_documents()[0]["body"].as_str().unwrap().to_owned();
  let held = format!("- {}: {}", map.nodes[6].ko, support::translated(&map.nodes[6].holds).trim());
  assert!(body.contains(&held), "{held}: {body}");
  assert!(!body.contains(&format!("## {}", map.nodes[6].ko)), "{body}");
  assert!(body.contains(&format!("## {}", words.unconfirmed)), "{body}");
}

#[tokio::test]
async fn study_material_is_neither_dug_into_nor_held_to_nodes() {
  let (ground, _base, client) = served().await;
  let lesson = "ANSWERED: yes :: the run\nTITLE: Lesson\nTOPIC: A lesson\nKIND: learning\n\nVERDICT:\nRead on.\n\
                \n# Part\nIMAGE: https://example.org/part.jpg :: the part\nIt says so [1].\n\n# Unconfirmed\nNothing.\n\
                SOURCE [1]: https://example.org/1 :: the answer\n";
  ground.world.lock().unwrap().raw.insert(1, lesson.to_owned());
  let asked = client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      ..basic_ask()
    })
    .await
    .unwrap();
  let run = closed(&ground, asked.run_id).await;

  assert_eq!(run.outcome.as_deref(), Some("answered"), "{:?}", run.error);
  for turn in ["research-1-node-1", "research-1-fill-1", "research-1-rewrite-1"] {
    assert!(ground.turns_named(turn).is_empty(), "{turn}");
  }
}

#[tokio::test]
async fn a_continuing_run_digs_the_nodes_the_runs_before_it_left_and_the_added_ones_first() {
  let (ground, _base, _client) = served().await;
  let store = &ground.app.store;
  let mut map = seed_preset("product").map.clone();
  map.nodes.retain(|node| !node.optional);
  let written = mapped_result(&USUAL, &["Price"]);
  let earlier = |answered: &[&str], written: &str| {
    let run = store
      .open_research_run(&NewResearchRun {
        key: "search",
        line: "search",
        query: "What is it?",
        language: None,
        asker: None,
        asked_by: None,
        options: None,
        room_id: None,
        provider: "",
        model: "",
        branches_allowed: 0,
        tells: false,
        owner: None,
        preset: Some("product"),
        nodes: Some(&map),
      })
      .unwrap();
    store.keep_research_written(run, written).unwrap();
    for name in answered {
      store.keep_round_answered(run, name).unwrap();
    }
    store.close_research_run(run, "failed", None, None).unwrap();
    run
  };
  let dug_out: Vec<String> = USUAL.iter().chain(&["Other"]).map(|key| format!("node:{key}")).collect();
  let mut spent: Vec<&str> = dug_out.iter().map(String::as_str).collect();
  spent.push("added:Price");
  let cases: [(&[&str], &[&str]); 5] = [
    (
      &["node:maker-claims", "node:maker-figures"],
      &["verification", "community", "capabilities", "purpose"],
    ),
    (
      &["node:maker-claims", "added:Price", "added:Gone", "node:maker-figures"],
      &["Price", "verification", "community", "capabilities", "purpose"],
    ),
    (&["node:maker-claims", "what"], &[]),
    (&["node:maker-claims", "added:Price", "what"], &["Price"]),
    (&spent, &["Price"]),
  ];
  for (answered, passes) in cases {
    let from = earlier(answered, &written);
    ground.world.lock().unwrap().raw.insert(from + 1, written.clone());
    let run = continue_from(&ground, from).await;

    let prompts: Vec<String> = (1..=7)
      .flat_map(|n| ground.turns_named(&format!("research-{run}-node-{n}")))
      .map(|turn| turn["prompt"].as_str().unwrap().to_owned())
      .collect();
    assert_eq!(prompts.len(), passes.len(), "{answered:?}");
    for (prompt, node) in prompts.iter().zip(passes) {
      let named = match map.nodes.iter().find(|held| held.key == *node) {
        Some(held) => format!("{node} ({:?})", held.en),
        None => format!("{node:?}"),
      };
      let asked = format!("Dig into one node of the map now: {named}.");
      assert!(prompt.contains(&asked), "{answered:?}: {prompt}");
    }
  }

  let mark = format!(" ({})", words::search_document("en").not_established);
  let stubbed = mapped_result(&USUAL[..5], &[]).replace(
    "UNCONFIRMED:",
    &format!("SECTION: What it is for{mark}\nNODE: purpose\nNothing.\n\nUNCONFIRMED:"),
  );
  let from = earlier(&["what", "sources", "facts", "coverage", "establish", "final"], &stubbed);
  ground.world.lock().unwrap().raw.insert(from + 1, written.clone());
  let run = continue_from(&ground, from).await;
  let fill = ground.turns_named(&format!("research-{run}-fill-1"));
  let asked = fill[0]["prompt"].as_str().unwrap();
  assert!(asked.contains("no section stands for the node purpose"), "{asked}");
  assert!(!asked.contains(&mark), "{asked}");
}

/// A deep dive's run of the question continuing from run `from`, once it has closed.
async fn continue_from(ground: &support::Ground, from: i64) -> i64 {
  let ask = ResearchRunAsk {
    key: "search".into(),
    query: "What is it?".into(),
    ..ResearchRunAsk::default()
  };
  let page = PageAsk {
    category: "manual".into(),
    continues: Some(from),
    ..PageAsk::default()
  };
  let asked = launch(ground.app.clone(), ask, Filing::Page(page), None, None).await.ok().unwrap();
  closed(ground, asked.run_id).await;
  asked.run_id
}
