//! `bmo/search`, the chat agent's way of sending a research out: the question is asked of the `research/run`
//! entry the session holds, on the call's own socket back into the tool host, so the host judges that call as
//! the session's own.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::result;

/// The full name of the entry, which stands in the chat agent's namespace and not in this tool's own.
pub const ENTRY: &str = "bmo/search";

/// The variable of a run naming its agent.
const AGENT_VARIABLE: &str = "BMO_RUN_AGENT";
/// The variable of a run naming the room it answers.
const CHAT_VARIABLE: &str = "BMO_RUN_CHAT";

/// A research sent out.
#[derive(Debug, Default, Deserialize)]
pub struct SearchArgs {
  #[serde(default)]
  pub query: Option<String>,
  #[serde(default)]
  pub import: Option<String>,
  #[serde(default)]
  pub demand: Option<String>,
  #[serde(default)]
  pub period: Option<String>,
  #[serde(default)]
  pub region: Option<String>,
  #[serde(default)]
  pub shape: Option<String>,
  #[serde(default)]
  pub language: Option<String>,
  #[serde(default)]
  pub exclude: Option<String>,
  #[serde(default)]
  pub chat: Option<i64>,
}

/// The question a search asks: its words, or the page an import brings in.
pub fn question_of(args: &SearchArgs) -> Result<String, String> {
  match (args.query.as_deref().map(str::trim), args.import.as_deref().map(str::trim)) {
    (Some(query), _) if !query.is_empty() => Ok(query.to_owned()),
    (_, Some(import)) if !import.is_empty() => Ok(format!("Bring the page at {import} in whole.")),
    _ => Err("nothing was asked: give query, the question, or import, the address to bring in".to_owned()),
  }
}

/// The options a search hands the research, from the shape, span, region and sources it names.
pub fn options_of(args: &SearchArgs) -> Option<String> {
  let parts: Vec<String> = [
    ("shape", args.shape.as_deref()),
    ("period", args.period.as_deref()),
    ("region", args.region.as_deref()),
    ("exclude", args.exclude.as_deref()),
    ("demand", args.demand.as_deref()),
  ]
  .into_iter()
  .filter_map(|(name, value)| {
    value
      .map(str::trim)
      .filter(|value| !value.is_empty())
      .map(|value| format!("{name}: {value}"))
  })
  .collect();

  if parts.is_empty() { None } else { Some(parts.join("; ")) }
}

/// The language a search's document and narration come in: the one it names, else the question's script.
pub fn language_of(args: &SearchArgs, query: &str) -> &'static str {
  match args.language.as_deref().map(str::trim) {
    Some("ko") => "ko",
    Some("en") => "en",
    _ if has_hangul(query) => "ko",
    _ => "en",
  }
}

fn has_hangul(text: &str) -> bool {
  text.chars().any(|c| matches!(u32::from(c), 0xAC00..=0xD7A3 | 0x1100..=0x11FF))
}

/// The `research/run` call a search makes: the question, its language, the room, and the asker and options where it
/// names them.
pub fn ask_of(args: &SearchArgs, query: String, room: i64, asker: Option<String>) -> Value {
  let language = language_of(args, &query);
  let mut ask = json!({ "query": query, "language": language, "roomId": room });
  if let Some(asker) = asker {
    ask["asker"] = json!(asker);
  }
  if let Some(options) = options_of(args) {
    ask["options"] = json!(options);
  }
  ask
}

/// A variable of the run the call is made in: the one of the run the record's place names in its `run.json`,
/// unless that run is a person's line, else the record's.
fn run_variable(session: &Value, name: &str) -> Option<String> {
  let placed = session["labels"]["place"].as_str().and_then(|place| {
    let run: Value =
      serde_json::from_str(&std::fs::read_to_string(Path::new(place).join("run.json")).ok()?).ok()?;
    if run["person"].as_bool() == Some(true) {
      return None;
    }
    run["env"][name].as_str().filter(|value| !value.trim().is_empty()).map(str::to_owned)
  });

  placed
    .or_else(|| session["variables"][name].as_str().map(str::to_owned))
    .filter(|value| !value.trim().is_empty())
}

/// The agent the call acts for: the run's, else the record's holder.
pub fn turn_agent(session: &Value) -> Option<String> {
  run_variable(session, AGENT_VARIABLE)
    .or_else(|| session["holderName"].as_str().filter(|holder| !holder.is_empty()).map(str::to_owned))
}

/// The room the run answers, where it answers one; a run of no room names `0`.
pub fn turn_room(session: &Value) -> Option<i64> {
  run_variable(session, CHAT_VARIABLE)
    .and_then(|room| room.trim().parse().ok())
    .filter(|room| *room != 0)
}

/// The entry called with what the tool host handed: the answer of the research it sent out, as the host gave it.
pub async fn answer(handed: &Value) -> Value {
  let arguments = handed.get("arguments").cloned().unwrap_or_else(|| json!({}));
  let args: SearchArgs = match serde_json::from_value(arguments) {
    Ok(args) => args,
    Err(why) => return result(format!("search: {why}"), true),
  };
  let query = match question_of(&args) {
    Ok(query) => query,
    Err(why) => return result(why, true),
  };
  let session = &handed["session"];
  let Some(room) = args.chat.or_else(|| turn_room(session)) else {
    return result(
      "this call names no room for the result: give chat, the room's id, or make it in a turn that answers one",
      true,
    );
  };
  let Some(socket) = handed["callback"].as_str() else {
    return result("this call was handed no call-back socket, so the research cannot be asked", true);
  };

  match call_back(Path::new(socket), "research/run", ask_of(&args, query, room, turn_agent(session))).await
  {
    Ok(answered) => answered,
    Err(why) => result(why, true),
  }
}

// One entry called on the call-back socket: one JSON object asked on one line and one answered on one line (the
// tool host's docs/api.md, "The call-back socket").
async fn call_back(socket: &Path, entry: &str, arguments: Value) -> Result<Value, String> {
  let at = socket.display();
  let stream = UnixStream::connect(socket)
    .await
    .map_err(|why| format!("{at} could not be reached: {why}"))?;
  let (reading, mut writing) = stream.into_split();
  let mut line = json!({ "kind": "call", "entry": entry, "arguments": arguments }).to_string();

  line.push('\n');
  writing
    .write_all(line.as_bytes())
    .await
    .map_err(|why| format!("{at} could not be asked: {why}"))?;

  let mut answer = String::new();
  BufReader::new(reading)
    .read_line(&mut answer)
    .await
    .map_err(|why| format!("{at} could not be read: {why}"))?;

  if answer.trim().is_empty() {
    return Err(format!("{at} answered nothing"));
  }

  serde_json::from_str(&answer).map_err(|why| format!("the answer of {at} does not read: {why}"))
}
