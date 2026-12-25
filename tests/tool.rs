//! The research tool (`docs/api.md`, 「The tools」): its manifest held to the executable's entries, a call
//! handed the way the tool host hands it answered against a served daemon, a change reaching only what the
//! record's owner holds a relation on, a research sent out, and a skill read whole where the record hands it
//! or the chat asks it, with the asker's own rule after it where they keep one.

use crate::support;
use crate::support::until;

use std::path::PathBuf;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn manifest() -> toml::Table {
  let text =
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/research/tool.toml"))
      .expect("the manifest reads");
  text.parse().expect("the manifest is TOML")
}

#[test]
fn the_manifest_names_exactly_the_executable_s_entries_with_their_schemas() {
  let manifest = manifest();
  assert_eq!(manifest["tool"]["name"].as_str(), Some("researcher"));
  assert_eq!(manifest["tool"]["protocol"].as_integer(), Some(1));
  let entries = manifest["entry"].as_array().unwrap();
  let names: Vec<&str> = entries.iter().map(|e| e["name"].as_str().unwrap()).collect();
  assert_eq!(names, research_tool::ENTRIES);
  let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/research");
  for entry in entries {
    assert_eq!(entry["namespace"].as_str(), Some(research_tool::NAMESPACE));
    let input = entry["input"].as_str().unwrap();
    let schema: Value =
      serde_json::from_str(&std::fs::read_to_string(folder.join(input)).unwrap()).unwrap();
    assert_eq!(schema["type"], "object", "{input}");
    let capabilities: Vec<&str> =
      entry["capabilities"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
    let expected = match entry["name"].as_str().unwrap() {
      "rulebook" => "web.rulebooks",
      _ => "research.ask",
    };
    assert_eq!(capabilities, [expected]);
  }
}

#[test]
fn the_categories_entry_declares_every_field_a_category_is_added_with() {
  let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/research");
  let schema: Value =
    serde_json::from_str(&std::fs::read_to_string(folder.join("categories.json")).unwrap()).unwrap();

  // The entry takes no argument it does not declare, so a field the executable reads and the declaration
  // leaves out could never be handed.
  assert_eq!(schema["additionalProperties"], false);

  for field in [
    "action",
    "name",
    "shape",
    "purpose",
    "provider",
    "model",
    "cadenceMinutes",
    "gatherMinutes",
    "instruction",
    "calendar",
  ] {
    assert!(schema["properties"].get(field).is_some(), "{field}");
  }

  let shapes: Vec<&str> = schema["properties"]["shape"]["enum"]
    .as_array()
    .unwrap()
    .iter()
    .map(|one| one.as_str().unwrap())
    .collect();

  assert_eq!(shapes, ["manual-or-investigation", "advisory", "brief", "topic"]);
  assert_eq!(schema["properties"]["calendar"]["required"], json!(["realm", "calendarId"]));
}

/// A served daemon, its settings and token written under a data root the way the deployment writes them.
async fn daemon() -> (support::Ground, PathBuf) {
  let ground = support::ground(|_| {}).await;
  ground.world.lock().unwrap().supervisor_roads.insert("a-chat-agent".into(), Vec::new());
  let base = support::serve(research_server::routes::router(ground.app.clone())).await;
  let root = ground.root.clone();
  std::fs::create_dir_all(root.join("research")).unwrap();
  let listen = base.trim_start_matches("http://");
  std::fs::write(root.join("research/settings.toml"), format!("listen = \"{listen}\"\n")).unwrap();
  std::fs::write(root.join("env/research.token"), "test-token\n").unwrap();
  (ground, root)
}

fn handed(root: &std::path::Path, entry: &str, arguments: Value, capabilities: &[&str]) -> Value {
  json!({
    "protocol": 1,
    "kind": "call",
    "entry": entry,
    "arguments": arguments,
    "session": {
      "holderName": "a-chat-agent",
      "ownerAccount": support::ACCOUNT,
      "namespaces": ["research"],
      "capabilities": capabilities,
      "variables": { "BMO_DATA_DIR": root.to_string_lossy() },
      "labels": {},
    },
    "callback": null,
  })
}

fn text(answer: &Value) -> &str {
  answer["content"][0]["text"].as_str().unwrap_or_default()
}

#[tokio::test]
async fn an_ask_and_the_queue_answer_a_session_holding_the_ask_capability() {
  let (_ground, root) = daemon().await;
  let asking = ["research.ask"];
  let asked = research_tool::answer(handed(
    &root,
    "research/ask",
    json!({"name": "Thing-7B", "address": "https://example.org/thing"}),
    &asking,
  ))
  .await;
  assert_eq!(asked["isError"], false, "{asked}");
  assert!(text(&asked).contains("Thing-7B"));
  let queue =
    research_tool::answer(handed(&root, "research/queue", json!({"state": "waiting"}), &asking)).await;
  assert!(text(&queue).contains("Thing-7B") && text(&queue).contains("[it]"), "{queue}");
  let sources = research_tool::answer(handed(&root, "research/sources", json!({}), &asking)).await;
  assert_eq!(text(&sources), "No source is registered.");
  let rooms =
    research_tool::answer(handed(&root, "research/rooms", json!({"category": "it"}), &asking)).await;
  assert_eq!(rooms["isError"], false);
}

#[tokio::test]
async fn a_change_reaches_only_what_the_record_s_owner_holds_a_relation_on() {
  let (ground, root) = daemon().await;
  let asking = ["research.ask"];
  let changes = [
    (
      "research/sources",
      json!({"action": "add", "category": "it", "kind": "rss", "address": "https://example.org/f"}),
    ),
    ("research/categories", json!({"action": "remove", "name": "economy"})),
    ("research/recipients", json!({"action": "add", "category": "it", "agent": "worker-a"})),
  ];
  for (owner, refusal) in [(json!(12), "404 not-found"), (Value::Null, "404 not-found")] {
    for (entry, arguments) in changes.clone() {
      let mut call = handed(&root, entry, arguments, &asking);
      call["session"]["ownerAccount"] = owner.clone();
      let answer = research_tool::answer(call).await;
      assert_eq!(answer["isError"], true, "{entry}");
      assert!(text(&answer).contains(refusal), "{entry}: {answer}");
    }
  }
  assert!(ground.app.store.sources(None, None, 10).unwrap().items.is_empty());
  assert!(ground.app.store.category("economy").is_ok(), "nobody else's call took it away");

  // A viewer of a category reads it and changes nothing in it.
  ground.world.lock().unwrap().relate("user:12", "viewer", "research/category:it");
  let mut viewing = handed(
    &root,
    "research/sources",
    json!({"action": "add", "category": "it", "kind": "rss", "address": "https://example.org/f"}),
    &asking,
  );
  viewing["session"]["ownerAccount"] = json!(12);
  let answer = research_tool::answer(viewing).await;
  assert!(text(&answer).contains("403 forbidden"), "{answer}");

  let added = research_tool::answer(handed(
    &root,
    "research/sources",
    json!({"action": "add", "category": "security", "kind": "rss", "address": "https://example.org/f", "require": ["libexample"]}),
    &asking,
  ))
  .await;
  assert_eq!(added["isError"], false, "{added}");
  let source = &ground.app.store.sources(Some("security"), None, 10).unwrap().items[0];
  assert_eq!(source.filter.require, ["libexample"]);
  let agent = research_tool::answer(handed(
    &root,
    "research/recipients",
    json!({"action": "add", "category": "security", "agent": "worker-a"}),
    &asking,
  ))
  .await;
  assert_eq!(agent["isError"], false, "{agent}");
  let removed = research_tool::answer(handed(
    &root,
    "research/recipients",
    json!({"action": "remove", "category": "security", "agent": "worker-a"}),
    &asking,
  ))
  .await;
  assert_eq!(removed["isError"], false, "{removed}");
  let stopped =
    research_tool::answer(handed(&root, "research/stop", json!({"category": "economy"}), &asking)).await;
  assert!(text(&stopped).contains("economy: stopped"), "{stopped}");
}

#[tokio::test]
async fn a_preset_is_shown_in_the_fields_a_put_takes_and_named_by_a_category() {
  let (ground, root) = daemon().await;
  let asking = ["research.ask"];
  let call = async |entry: &str, arguments: Value| {
    let answer = research_tool::answer(handed(&root, entry, arguments, &asking)).await;
    (answer["isError"] == true, text(&answer).to_owned())
  };
  let (_, shown) = call("research/presets", json!({"action": "show", "name": "default"})).await;
  let mut preset: Value = serde_json::from_str(&shown).unwrap();
  preset["action"] = json!("put");
  preset["name"] = json!("gpu");
  preset.as_object_mut().unwrap().remove("purpose");
  let (refused, said) = call("research/presets", preset).await;
  assert!(!refused, "{said}");
  assert_eq!(said, "Preset gpu stands, with 7 nodes.");
  let stored = |name: &str| ground.app.store.preset(name).unwrap().map;
  assert_eq!(stored("gpu"), stored("default"));
  let (_, listed) = call("research/presets", json!({})).await;
  assert!(listed.contains("gpu (maker-claims, "), "{listed}");

  let (refused, said) =
    call("research/categories", json!({"action": "change", "name": "it", "preset": "gpu"})).await;
  assert!(!refused, "{said}");
  let (_, categories) = call("research/categories", json!({})).await;
  assert!(categories.contains("[preset gpu]"), "{categories}");
  let (refused, said) = call("research/presets", json!({"action": "remove", "name": "gpu"})).await;
  assert!(refused && said.contains("409 conflict"), "{said}");
  call("research/categories", json!({"action": "change", "name": "it", "preset": ""})).await;
  let (refused, said) = call("research/presets", json!({"action": "remove", "name": "gpu"})).await;
  assert!(!refused, "{said}");
}

#[tokio::test]
async fn a_research_run_names_the_preset_the_call_names() {
  let (_ground, root) = daemon().await;
  let arguments = json!({"query": "What is it?", "language": "en", "preset": "nothing"});
  let answer = research_tool::answer(handed(&root, "research/run", arguments, &["research.ask"])).await;
  assert!(text(&answer).contains("no preset nothing"), "{answer}");
}

#[tokio::test]
async fn a_request_that_is_no_call_or_names_no_entry_is_refused() {
  let (_ground, root) = daemon().await;
  let mut other = handed(&root, "research/ask", json!({}), &[]);
  other["kind"] = json!("claim");
  assert_eq!(research_tool::answer(other).await["isError"], true);
  let unknown =
    research_tool::answer(handed(&root, "research/approve", json!({}), &["research.ask"])).await;
  assert!(text(&unknown).contains("no entry"));
  let missing =
    research_tool::answer(handed(&root, "research/ask", json!({"name": "x"}), &["research.ask"])).await;
  assert!(text(&missing).contains("address"));
  let listed = research_tool::answer(json!({"protocol": 1, "kind": "resources_list"})).await;
  assert_eq!(listed, json!({"resources": []}));
}

#[tokio::test]
async fn a_research_is_sent_out_through_the_runner() {
  let (ground, root) = daemon().await;
  let mut call = handed(
    &root,
    "research/run",
    json!({"query": "What does Thing-7B cost?", "language": "en", "roomId": 5, "askedBy": "someone"}),
    &["research.ask"],
  );
  call["session"]["ownerAccount"] = json!(12);
  let answer = research_tool::answer(call).await;
  assert_eq!(answer["isError"], false, "{answer}");
  assert_eq!(
    ground.app.store.research_run(1).unwrap().key,
    "search",
    "the entry asks the runner with the search key"
  );
  assert_eq!(
    ground.app.store.research_run(1).unwrap().owner,
    Some(bmo_research_client::Owner::Account(12)),
    "the run is asked for the record's account"
  );
  assert_eq!(
    ground.app.store.research_run(1).unwrap().asked_by.as_deref(),
    Some("a-chat-agent"),
    "the supervisor is the record's holder, never what the call's arguments name"
  );
  assert_eq!(
    ground.app.store.research_run(1).unwrap().language.as_deref(),
    Some("en"),
    "the tool passes the language the document comes in"
  );
  assert!(text(&answer).starts_with("Research run 1 on search is "), "{answer}");
  assert!(text(&answer).contains("registered · slot-model"), "{answer}");
  until("the run's first session", || !ground.world.lock().unwrap().session_seats.is_empty()).await;
  let started: Vec<Value> =
    ground.asked_path("agency", "POST", "/sessions").into_iter().map(|a| a.body).collect();
  assert_eq!(
    (started[0]["role"].as_str(), started[0]["agent"].as_str()),
    (Some("voyager"), Some("seat-01")),
    "the run goes out as its role's first seat"
  );
  assert_eq!(started[0]["askedBy"], "a-chat-agent");
  let refused =
    research_tool::answer(handed(&root, "research/run", json!({"roomId": 5}), &["research.ask"])).await;
  assert_eq!(refused["isError"], true);
  assert!(text(&refused).contains("the call names no query"), "{refused}");
}

fn rulebook_call(labels: Value, name: &str) -> Value {
  json!({
    "protocol": 1,
    "kind": "call",
    "entry": "research/rulebook",
    "arguments": {"name": name},
    "session": {
      "holderName": "search",
      "capabilities": ["web.rulebooks"],
      "variables": {"BMO_DATA_DIR": support::scratch().to_string_lossy()},
      "labels": labels,
    },
  })
}

#[tokio::test]
async fn a_rulebook_the_record_does_not_hand_is_refused_with_the_names_it_does() {
  let labels = json!({"research": {"rulebooks": ["bmo-research-products", "bmo-research-deep-dives"]}});
  let refused = research_tool::answer(rulebook_call(labels, "bmo-research-routine")).await;
  assert_eq!(refused["isError"], true);
  assert!(text(&refused).contains("bmo-research-products, bmo-research-deep-dives"), "{refused}");
  let none = research_tool::answer(rulebook_call(json!({}), "bmo-research-routine")).await;
  assert_eq!(none["isError"], true);
  assert!(text(&none).contains("handed no rulebook"), "{none}");
}

/// A deploy tree with two skills placed under `prompts/skills/`, and a data root whose people's rules give
/// one person a restaurant rule of their own; answered as the tree's `bin/` and the data root.
fn placed() -> (PathBuf, PathBuf) {
  let tree = support::scratch().join("placed");
  for name in ["bmo-research-restaurants", "bmo-research-products"] {
    std::fs::create_dir_all(tree.join("prompts/skills").join(name)).unwrap();
    std::fs::write(
      tree.join("prompts/skills").join(name).join("SKILL.md"),
      format!("---\nname: {name}\ndescription: \"When it is read.\"\nbundle: worker\n---\n\n# {name}\n\nThe default rule.\n"),
    )
    .unwrap();
  }
  let inside = tree.join("bin");
  std::fs::create_dir_all(&inside).unwrap();
  let root = support::scratch().join("data");
  std::fs::create_dir_all(root.join("research")).unwrap();
  std::fs::write(
    root.join(research_tool::PEOPLE),
    "[[person]]\nnames = [\"Sam\"]\naccounts = [41]\n[person.rules]\nbmo-research-restaurants = \"\"\"\n## Sam's rule\n\nFive checks.\n\"\"\"\n",
  )
  .unwrap();
  (inside, root)
}

#[test]
fn a_rulebook_the_record_hands_is_its_skill_whole_with_the_asker_s_own_rule_after_it() {
  let (inside, root) = placed();
  assert_eq!(
    research_tool::skills_folder(&inside),
    Some(inside.parent().unwrap().join("prompts/skills"))
  );
  let handed = |owner: Value| json!({"research": {"rulebooks": ["bmo-research-restaurants", "bmo-research-products"], "owner": owner, "account": support::ACCOUNT}});
  let read = |labels: Value, name: &str| {
    research_tool::rulebook(&inside, &root, &labels, &json!({"name": name})).unwrap()
  };
  assert_eq!(
    read(json!({"research": {"rulebooks": ["bmo-research-products"]}}), "bmo-research-products"),
    "SKILL bmo-research-products:\n# bmo-research-products\n\nThe default rule.\n",
    "the front matter is left out, and a skill the asker keeps no rule for is the skill alone"
  );
  let own = "SKILL bmo-research-restaurants:\n# bmo-research-restaurants\n\nThe default rule.\n\n\
             THE ASKER'S OWN RULE:\n## Sam's rule\n\nFive checks.\n";
  assert_eq!(
    read(handed(Value::Null), "bmo-research-restaurants"),
    own,
    "an ask naming nobody is the person whose account owns the run"
  );
  assert_eq!(
    read(handed(json!(" sam ")), "bmo-research-restaurants"),
    own,
    "a name is matched as said"
  );
  assert_eq!(
    read(handed(json!("Lee")), "bmo-research-restaurants"),
    "SKILL bmo-research-restaurants:\n# bmo-research-restaurants\n\nThe default rule.\n",
    "a person keeping no rule of their own is held to the default rule"
  );

  std::fs::write(root.join(research_tool::PEOPLE), "[[person]]\nname = 1\n").unwrap();
  let refused = research_tool::rulebook(
    &inside,
    &root,
    &handed(json!("Sam")),
    &json!({"name": "bmo-research-restaurants"}),
  )
  .unwrap_err();
  assert!(refused.starts_with("the asker's own rule was not read"), "{refused}");
}

#[test]
fn a_research_skill_is_read_whole_for_the_asker_the_chat_names_and_any_other_name_refused() {
  let (inside, root) = placed();
  let read =
    |arguments: Value, account: Option<i64>| research_tool::skill(&inside, &root, &arguments, account);
  let own = read(json!({"name": "bmo-research-restaurants", "asker": "Sam"}), None).unwrap();
  assert!(own.ends_with("THE ASKER'S OWN RULE:\n## Sam's rule\n\nFive checks.\n"), "{own}");
  let other =
    read(json!({"name": "bmo-research-restaurants", "asker": "Lee"}), Some(support::ACCOUNT)).unwrap();
  assert!(
    !other.contains("THE ASKER'S OWN RULE"),
    "a named asker is held to their own name: {other}"
  );
  let unnamed = read(json!({"name": "bmo-research-restaurants"}), Some(support::ACCOUNT)).unwrap();
  assert!(
    unnamed.contains("THE ASKER'S OWN RULE"),
    "an unnamed asker is the session's account: {unnamed}"
  );
  let nobody = read(json!({"name": "bmo-research-restaurants"}), Some(12)).unwrap();
  assert!(!nobody.contains("THE ASKER'S OWN RULE"), "{nobody}");
  let refused = read(json!({"name": "bmo-research-anything"}), None).unwrap_err();
  assert!(refused.contains("bmo-research-products, bmo-research-restaurants"), "{refused}");
}

#[test]
fn a_record_held_in_a_role_names_no_asking_supervisor() {
  let supervisor = json!({"holderName": "sup-a", "labels": {}});
  let seat = json!({"holderName": "seat-01", "labels": {"role": "worker"}});
  assert_eq!(research_tool::asking_supervisor(&supervisor).as_deref(), Some("sup-a"));
  assert_eq!(research_tool::asking_supervisor(&seat), None);
}

#[tokio::test]
async fn stop_with_a_run_stops_that_one_run_and_refuses_one_that_ended() {
  let (ground, root) = daemon().await;
  let asking = ["research.ask"];
  let run = ground
    .app
    .store
    .open_research_run(&research_server::store::NewResearchRun {
      owner: Some(support::account()),
      key: "search",
      line: "search",
      query: "Q",
      language: None,
      asker: None,
      asked_by: None,
      options: None,
      room_id: Some(5),
      provider: "",
      model: "",
      branches_allowed: 0,
      tells: true,
      preset: None,
      nodes: None,
    })
    .unwrap();
  research_server::relations::own(
    &ground.app,
    Some(support::account()),
    &research_server::relations::Object::Run(run),
  )
  .await;
  let stopped = research_tool::answer(handed(&root, "research/stop", json!({"run": run}), &asking)).await;
  assert_eq!(stopped["isError"], false, "{stopped}");
  assert!(
    text(&stopped).contains("closed") && text(&stopped).contains("stopped by its owner"),
    "{stopped}"
  );
  let again = research_tool::answer(handed(&root, "research/stop", json!({"run": run}), &asking)).await;
  assert!(again["isError"] == true && text(&again).contains("run-ended"), "{again}");
}

#[tokio::test]
async fn a_call_naming_an_owner_works_on_its_presets_as_the_asking_account() {
  let (ground, root) = daemon().await;
  support::keep_key(&root);
  std::fs::write(root.join("env/identity/agency.token"), "key-agency\n").unwrap();
  {
    let mut world = ground.world.lock().unwrap();
    world.keys.insert("key-agency".into(), "service:agency".into());
    for (label, access) in [("group:1", "edit"), ("group:2", "read")] {
      let record = support::Owned {
        room: Some("70".into()),
        revision: 1,
        people: [(support::ACCOUNT, access)].into(),
        ..support::Owned::default()
      };
      world.owners.insert(label.into(), record);
    }
  }
  let call = async |entry: &str, arguments: Value| {
    research_tool::answer(handed(&root, entry, arguments, &["research.ask"])).await
  };
  let put = |owner: &str| {
    let node = json!({"key": "power", "ko": "name", "en": "Name", "holds": "Held."});
    json!({"action": "put", "owner": owner, "name": "gpu", "nodes": [node]})
  };

  let kept = call("research/presets", put("group:1")).await;
  assert_eq!(kept["isError"], false, "{kept}");
  assert!(
    ground
      .app
      .store
      .owned_presets("group:1")
      .unwrap()
      .iter()
      .any(|preset| preset.name == "gpu")
  );
  let listed = call("research/presets", json!({"owner": "group:1"})).await;
  assert!(text(&listed).contains("gpu (power)") && text(&listed).contains("[shared]"), "{listed}");
  // What the account only reads stays as it is, though the tool holds the daemon's token too.
  let refused = call("research/presets", put("group:2")).await;
  assert!(text(&refused).starts_with("403 forbidden"), "{refused}");
  let asked = json!({"owner": "group:2", "query": "Which card?", "language": "en"});
  let refused = call("research/run", asked).await;
  assert!(text(&refused).starts_with("403 forbidden"), "{refused}");
  assert!(ground.app.store.owned_presets("group:2").unwrap().is_empty());

  let asked = json!({"owner": "group:1", "preset": "gpu", "query": "Which card?", "language": "en"});
  let sent = call("research/run", asked).await;
  assert_eq!(sent["isError"], false, "{sent}");
  let run = ground.app.store.research_run(1).unwrap();
  assert_eq!((run.preset.as_deref(), run.room_id), (Some("gpu"), Some(70)));
}

#[test]
fn the_search_tool_names_the_entry_the_executable_answers_and_no_run_line() {
  let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/search");
  let manifest: toml::Table = std::fs::read_to_string(folder.join("tool.toml")).unwrap().parse().unwrap();
  let entries = manifest["entry"].as_array().unwrap();
  assert_eq!(entries.len(), 1);
  let full =
    format!("{}/{}", entries[0]["namespace"].as_str().unwrap(), entries[0]["name"].as_str().unwrap());
  assert_eq!(full, research_tool::search::ENTRY);
  assert_eq!(entries[0]["capabilities"].as_array().unwrap(), &[toml::Value::from("room.tools")]);
  // A line takes every namespace of its tool, so this tool states none.
  assert!(manifest.get("line").is_none());
}

fn searched(arguments: Value, variables: Value, callback: Option<&std::path::Path>) -> Value {
  json!({
    "protocol": 1,
    "kind": "call",
    "entry": "bmo/search",
    "arguments": arguments,
    "session": { "holderName": "a-chat-agent", "variables": variables, "labels": {} },
    "callback": callback,
  })
}

#[tokio::test]
async fn a_search_asks_research_run_on_the_call_back_socket_and_answers_as_it_was_answered() {
  let folder = support::scratch();
  let socket = folder.join("callback.sock");
  let listener = tokio::net::UnixListener::bind(&socket).unwrap();
  let refusal =
    json!({"content": [{"type": "text", "text": "this session holds no research/run"}], "isError": true});
  let answering = refusal.clone();
  let host = tokio::spawn(async move {
    let (stream, _) = listener.accept().await.unwrap();
    let (reading, mut writing) = stream.into_split();
    let mut asked = String::new();
    BufReader::new(reading).read_line(&mut asked).await.unwrap();
    writing.write_all(format!("{answering}\n").as_bytes()).await.unwrap();
    serde_json::from_str::<Value>(&asked).unwrap()
  });

  let answer = research_tool::answer(searched(
    json!({"query": "Which GPUs support FP8 inference?", "shape": "a table"}),
    json!({"BMO_RUN_CHAT": "5"}),
    Some(&socket),
  ))
  .await;

  assert_eq!(answer, refusal);
  assert_eq!(
    host.await.unwrap(),
    json!({
      "kind": "call",
      "entry": "research/run",
      "arguments": {
        "query": "Which GPUs support FP8 inference?",
        "language": "en",
        "roomId": 5,
        "asker": "a-chat-agent",
        "options": "shape: a table",
      },
    })
  );
}

#[tokio::test]
async fn a_search_naming_no_room_is_refused_before_anything_is_asked() {
  let answer = research_tool::answer(searched(
    json!({"query": "Which GPUs support FP8 inference?"}),
    json!({"BMO_RUN_CHAT": "0"}),
    None,
  ))
  .await;

  assert_eq!(answer["isError"], true);
  assert_eq!(
    text(&answer),
    "this call names no room for the result: give chat, the room's id, or make it in a turn that answers one"
  );
}
