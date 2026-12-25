//! The tool host's control socket (`docs/api.md`, 「Calls this unit makes」): HTTP/1.1 over a Unix socket, a
//! record issued under this unit's own key or else the issuer token the host keeps, both read afresh at every
//! call. The runner reads the web namespace's
//! listing from it, the research settings the web tools' search engines' state, and the scan a `page`
//! source's listing and a document its pictures, each through whatever fills its slot.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};

use crate::config::Settings;

/// The slot a page is read through.
const WEB_READ: &str = "common/web-read";

/// The slot a picture is fetched through.
const RASTER: &str = "web/raster";

/// The most characters of a page one slice holds, the reading's own ceiling.
const SLICE_CHARS: usize = 100_000;

/// The most slices of one page read; a page longer than these is read as far as they go.
const SLICES: usize = 16;

/// The holder a system call's record names.
const HOLDER: &str = "bmo-research";

/// Whether the host's refusal of this unit's key has been said.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// The tool host as the settings name it: its socket and the file its issuer token stands in.
pub struct ToolHost<'a> {
  settings: &'a Settings,
}

impl<'a> ToolHost<'a> {
  pub fn new(settings: &'a Settings) -> ToolHost<'a> {
    ToolHost { settings }
  }

  fn issuer(&self) -> Result<String, String> {
    let path = self.settings.tool_host_token_path();
    std::fs::read_to_string(&path)
      .map(|t| t.trim().to_string())
      .map_err(|e| format!("the tool host's issuer token, {}: {e}", path.display()))
  }

  /// A record issued for one call or one reading, under this unit's key or else the issuer's token, held by the
  /// guard that takes it back.
  async fn issue(&self, issuer: &str, record: &Value, what: &'static str) -> Result<Issued, String> {
    let issued = self.issuing(hyper::Method::POST, "/tool-sessions", issuer, Some(record)).await?;
    let token = issued["token"]
      .as_str()
      .ok_or("the tool host answered the session with no token")?
      .to_string();
    Ok(Issued {
      socket: self.settings.tool_host_socket(),
      key: self.key(),
      issuer: issuer.to_string(),
      token,
      what,
      taken_back: false,
    })
  }

  fn key(&self) -> Option<String> {
    crate::declared::own_key(self.settings).ok()
  }

  /// The same for a request of the issuer's: under this unit's own key first.
  async fn issuing(
    &self,
    method: hyper::Method,
    path: &str,
    issuer: &str,
    body: Option<&Value>,
  ) -> Result<Value, String> {
    let socket = self.settings.tool_host_socket();
    let answer = ask_issuing(&socket, self.key().as_deref(), issuer, method.clone(), path, body).await?;
    succeeded(&method, path, answer)
  }

  /// A namespace's listing: the `listing` line of every tool under it, in the order each names.
  pub async fn listing(&self, namespace: &str) -> Result<String, String> {
    let issuer = self.issuer()?;
    let mut listed: Vec<(i64, String)> = Vec::new();
    let mut after: Option<String> = None;
    loop {
      let mut path = format!("/namespaces/{namespace}/tools?limit=200");
      if let Some(name) = &after {
        let named: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
        path.push_str(&format!("&after={named}"));
      }
      let page = self.issuing(hyper::Method::GET, &path, &issuer, None).await?;
      let items = page["items"].as_array().cloned().unwrap_or_default();
      let mut last = None;
      for tool in &items {
        last = tool["name"].as_str().map(str::to_string);
        if let (Some(line), order) = (tool["listing"]["line"].as_str(), tool["listing"]["order"].as_i64()) {
          listed.push((order.unwrap_or(i64::MAX), line.to_string()));
        }
      }
      match (page["more"].as_bool().unwrap_or(false), last) {
        (true, Some(name)) => after = Some(name),
        _ => break,
      }
    }
    if listed.is_empty() {
      return Err(format!("the tool host lists no {namespace} tool with a listing line"));
    }
    listed.sort_by_key(|(order, _)| *order);
    Ok(listed.into_iter().map(|(_, line)| line).collect::<Vec<_>>().join("\n"))
  }

  /// One call of a system's entry under a record of its own naming the namespace alone and the data root,
  /// standing until the call ends and taken back then: the call's structured content.
  pub async fn system_call(&self, namespace: &str, name: &str, input: Value) -> Result<Value, String> {
    let record = self.record(&[namespace], &[], &[], json!({ "line": "system" }));
    let call = json!({ "namespace": namespace, "name": name, "input": input });
    let result = self
      .one_call(&record, &call, "a system call")
      .await?
      .ok_or_else(|| format!("nothing answers {namespace}/{name}"))?;
    result
      .get("structuredContent")
      .filter(|v| !v.is_null())
      .cloned()
      .ok_or_else(|| format!("{namespace}/{name} answered no structured content"))
  }

  // A record naming namespaces or slots, and the data root.
  fn record(&self, namespaces: &[&str], slots: &[&str], capabilities: &[&str], labels: Value) -> Value {
    json!({
      "holderName": HOLDER,
      "namespaces": namespaces,
      "slots": slots,
      "capabilities": capabilities,
      "grants": [],
      "variables": BTreeMap::from([("BMO_DATA_DIR", self.settings.data_root.to_string_lossy())]),
      "labels": labels,
    })
  }

  // One call under a record of its own, taken back once the call ends; a result saying it failed is the
  // failure.
  async fn one_call(
    &self,
    record: &Value,
    call: &Value,
    what: &'static str,
  ) -> Result<Option<Value>, String> {
    let issuer = self.issuer()?;
    let issued = self.issue(&issuer, record, what).await?;
    let answered = self.answered(&issued.token, call).await;
    issued.take_back().await;
    let result = answered?;
    if let Some(result) = &result
      && result["isError"].as_bool() == Some(true)
    {
      return Err(said(result, " "));
    }
    Ok(result)
  }

  /// A call's result under a record's token; none where nothing fills the slot it names.
  async fn answered(&self, token: &str, call: &Value) -> Result<Option<Value>, String> {
    let (method, path) = (hyper::Method::POST, "/tool-calls");
    let socket = self.settings.tool_host_socket();
    let answer = ask_at(&socket, method.clone(), path, token, Some(call)).await?;
    if answer.1["code"] == "unfilled" {
      return Ok(None);
    }
    let mut answer = succeeded(&method, path, answer)?;
    Ok(Some(answer.get_mut("result").map(Value::take).unwrap_or_default()))
  }

  /// A picture read through whatever fills the raster slot, its requests paced under `pacing`, under a record
  /// of its own taken back once the reading ends: its bytes and its media type.
  pub async fn fetch_raster(&self, address: &str, pacing: &str) -> Result<(Vec<u8>, String), String> {
    let record = self.record(&[], &[RASTER], &[], json!({ "line": "system" }));
    let call = json!({ "slot": RASTER, "input": { "address": address, "pacing": pacing } });
    let result = self
      .one_call(&record, &call, "a picture reading")
      .await?
      .ok_or("nothing fetches pictures")?;
    let block = result["content"]
      .as_array()
      .and_then(|blocks| blocks.iter().find(|block| block["type"] == "image"))
      .ok_or("the reading answered no picture")?;
    let data = block["data"].as_str().ok_or("the reading answered a picture with no data")?;
    let media_type = block["mimeType"]
      .as_str()
      .ok_or("the reading answered a picture with no type")?
      .to_owned();
    let bytes = base64::engine::general_purpose::STANDARD
      .decode(data)
      .map_err(|e| format!("the reading answered a picture that did not read: {e}"))?;
    Ok((bytes, media_type))
  }

  /// A page's markup read through whatever fills the web read slot under a record of its own, held to the
  /// strategy the label names, slice by slice to its end, the record standing until the reading ends and taken
  /// back then: the address the reading ended at, and the markup; none where nothing reads pages.
  pub async fn read_page(&self, address: &str, strategy: &str) -> Result<Option<(String, String)>, String> {
    let issuer = self.issuer()?;
    let labels = json!({ "line": "system", "research": { "strategy": strategy } });
    let record = self.record(&[], &[WEB_READ], &["web.read"], labels);
    let issued = self.issue(&issuer, &record, "a page reading").await?;
    let read = self.slices(address, &issued.token).await;
    issued.take_back().await;
    read
  }

  async fn slices(&self, address: &str, token: &str) -> Result<Option<(String, String)>, String> {
    let mut markup = String::new();
    let mut at = address.to_string();
    let mut offset = 0;
    for _ in 0..SLICES {
      let input = json!({ "url": address, "raw": true, "max_chars": SLICE_CHARS, "offset": offset });
      let call = json!({ "slot": WEB_READ, "input": input });
      let Some(result) = self.answered(token, &call).await? else {
        return Ok(None);
      };
      let text = said(&result, "\n");
      if result["isError"].as_bool() == Some(true) {
        return Err(text);
      }
      let slice = Slice::read(&text)?;
      if let Some(status) = slice.status.filter(|s| !(200..300).contains(s)) {
        return Err(format!("{} answered {status}", slice.url));
      }
      at = slice.url;
      markup.push_str(&slice.content);
      match slice.next {
        Some(next) if next > offset => offset = next,
        _ => break,
      }
    }
    Ok(Some((at, markup)))
  }
}

/// A success's body; any other answer is the failure's sentence.
fn succeeded(method: &hyper::Method, path: &str, (status, value): (u16, Value)) -> Result<Value, String> {
  if !(200..300).contains(&status) {
    let why = value["error"].as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
    return Err(format!("the tool host answered {method} {path} with {status}: {why}"));
  }
  Ok(value)
}

/// A request of the issuer's: under `key` first and, where the host refuses it (401 or 403), once more under
/// the issuer token.
async fn ask_issuing(
  socket: &Path,
  key: Option<&str>,
  issuer: &str,
  method: hyper::Method,
  path: &str,
  body: Option<&Value>,
) -> Result<(u16, Value), String> {
  if let Some(key) = key {
    let answer = ask_at(socket, method.clone(), path, key, body).await?;
    if !matches!(answer.0, 401 | 403) {
      return Ok(answer);
    }
    if !REFUSED.swap(true, Ordering::Relaxed) {
      eprintln!(
        "bmo-research: the tool host refused a call under this unit's key; asked under the issuer token"
      );
    }
  }
  ask_at(socket, method, path, issuer, body).await
}

/// One request of the control socket at `socket` under `token`, waited on until the host answers or the
/// socket closes: the status and the body read as JSON, null where it answers none.
async fn ask_at(
  socket: &Path,
  method: hyper::Method,
  path: &str,
  token: &str,
  body: Option<&Value>,
) -> Result<(u16, Value), String> {
  let what = format!("the tool host {method} {path}");
  let stream = tokio::net::UnixStream::connect(&socket)
    .await
    .map_err(|e| format!("{what}: {}: {e}", socket.display()))?;
  let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
    .await
    .map_err(|e| format!("{what}: {e}"))?;
  tokio::spawn(async move {
    let _ = connection.await;
  });
  let bytes = body.map(|b| Bytes::from(b.to_string())).unwrap_or_default();
  let request = hyper::Request::builder()
    .method(method.clone())
    .uri(path)
    .header(hyper::header::HOST, "localhost")
    .header(hyper::header::AUTHORIZATION, format!("Bearer {token}"))
    .header(hyper::header::CONTENT_TYPE, "application/json")
    .header(hyper::header::ACCEPT, "application/json")
    .body(Full::new(bytes))
    .map_err(|e| format!("{what}: {e}"))?;
  let answer = sender.send_request(request).await.map_err(|e| format!("{what}: {e}"))?;
  let status = answer.status().as_u16();
  let read = answer.into_body().collect().await.map_err(|e| format!("{what}: {e}"))?.to_bytes();
  let value = if read.iter().all(u8::is_ascii_whitespace) {
    Value::Null
  } else {
    serde_json::from_slice(&read).map_err(|e| format!("{what}: the answer did not read: {e}"))?
  };
  Ok((status, value))
}

/// A record the tool host issued, standing until the call or the reading it was made for ends: taken back
/// then, and taken back on a task of its own where whatever held it was dropped before its end.
struct Issued {
  socket: PathBuf,
  key: Option<String>,
  issuer: String,
  token: String,
  what: &'static str,
  taken_back: bool,
}

impl Issued {
  /// The record taken back, its call or its reading ended.
  async fn take_back(mut self) {
    self.taken_back = true;
    revoke(&self.socket, self.key.as_deref(), &self.issuer, &self.token, self.what).await;
  }
}

impl Drop for Issued {
  fn drop(&mut self) {
    if self.taken_back {
      return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
      return;
    };
    let (socket, key, what) = (self.socket.clone(), self.key.clone(), self.what);
    let (issuer, token) = (self.issuer.clone(), self.token.clone());
    runtime.spawn(async move { revoke(&socket, key.as_deref(), &issuer, &token, what).await });
  }
}

async fn revoke(socket: &Path, key: Option<&str>, issuer: &str, token: &str, what: &str) {
  let path = format!("/tool-sessions/{token}");
  match ask_issuing(socket, key, issuer, hyper::Method::DELETE, &path, None).await {
    Ok((status, _)) if (200..300).contains(&status) => {}
    Ok((status, value)) => {
      eprintln!(
        "bmo-research: {what}'s session was not taken back: the tool host answered {status}: {value}"
      )
    }
    Err(why) => eprintln!("bmo-research: {what}'s session was not taken back: {why}"),
  }
}

/// The text blocks of a tool result, joined.
fn said(result: &Value, between: &str) -> String {
  let blocks: Vec<&str> = result["content"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|block| block["text"].as_str())
    .collect();
  blocks.join(between)
}

/// One slice of a page as the web read answers it: its head's lines, `URL`, `HTTP-STATUS` and `CHARS` with
/// the offset to read on from where more stands, and the content between its marks.
struct Slice {
  url: String,
  status: Option<u16>,
  next: Option<usize>,
  content: String,
}

impl Slice {
  fn read(text: &str) -> Result<Slice, String> {
    let first = text.lines().next().unwrap_or_default();
    let Some((head, rest)) = text.split_once("\nCONTENT (") else {
      return Err(format!("the web read answered no page: {first}"));
    };
    let content = rest.split_once('\n').map(|(_, content)| content).unwrap_or_default();
    let content = content
      .strip_suffix("END OF CONTENT")
      .map(|content| content.strip_suffix('\n').unwrap_or(content))
      .unwrap_or(content);
    let field = |name: &str| {
      head
        .lines()
        .find_map(|line| line.strip_prefix(name).and_then(|rest| rest.strip_prefix(": ")))
    };
    let url = field("URL")
      .ok_or_else(|| format!("the web read answered no page: {first}"))?
      .trim()
      .to_string();
    let next = field("CHARS")
      .and_then(|chars| chars.split_once("(more: offset "))
      .and_then(|(_, more)| more.trim_end_matches(')').trim().parse().ok());
    Ok(Slice {
      url,
      status: field("HTTP-STATUS").and_then(|status| status.trim().parse().ok()),
      next,
      content: content.to_string(),
    })
  }
}
