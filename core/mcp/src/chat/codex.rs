// SPDX-License-Identifier: MIT
//! Codex through its own app server (mitcad#947): `codex app-server`, one
//! long-lived process per conversation speaking JSON-RPC over stdio (one
//! JSON object per line, without the `"jsonrpc"` member), as the Codex
//! project documents it: `initialize` and `initialized`, `thread/start` or
//! `thread/resume`, `turn/start` per message, `turn/interrupt` for Stop, and
//! the notifications of a turn until `turn/completed`.
//!
//! The message types follow the JSON Schema that `codex app-server
//! generate-json-schema` writes (checked against codex-cli 0.157.1, its
//! stable API without `--experimental`); the configuration keys follow the
//! keys that version knows. Everything of the protocol is in this one file,
//! so that a change of it touches this file and its tests only.
//!
//! MitCad's tools are the conversation's MCP server through the thread's
//! configuration overrides (`config` of `thread/start` and `thread/resume`):
//! `mcp_servers` given as the window's bridge, and each MCP server of the
//! user's `config.toml` (its text given with `start` as `codex_config`)
//! turned off with `enabled = false` (mitcad#5208: Codex merges the
//! thread's table with the user's, as a reported run of Codex 0.177.4
//! showed, so naming the bridge alone started every server of the user's
//! beside it; a server started all the same is said with its name, and the
//! panel names those once per conversation), the
//! built-in shell, picture and web search tools off and a read-only sandbox
//! (which also keeps `apply_patch` from writing: no key of the current Codex
//! removes that tool). Nothing is written into the user's `config.toml`.
//! Codex itself asks nothing (`approvalPolicy` `never`): MitCad's approvals
//! are enforced by the live server for the chat's bridge connection, as for
//! Claude Code. The bridge's `default_tools_approval_mode` is `approve`
//! (mitcad#2757), so that Codex passes every call of MitCad's tools on
//! instead of declining a destructive one it would have to ask for under
//! `never`; older versions ignore the key (an unknown key of a server's
//! table is not an error). A request Codex still sends is answered here: a
//! confirmation of a call of MitCad's own server is accepted (the live
//! server decides), every other approval is declined.
//!
//! The stream is driven from both sides: [`CodexStream::control`] (start, a
//! message, an interrupt) and [`CodexStream::feed`] (a line Codex wrote)
//! return panel events, among them two the application acts on itself:
//! `write` (a line for Codex's stdin) and `end` (the conversation cannot go
//! on: the process is ended, `text` says why). `models` lists the models
//! Codex offers (`model/list`).
//!
//! A thread that cannot be resumed (`thread/resume` refused) is replaced by
//! a new one (`resume_failed`); the earlier conversation the application
//! gave with `start` (`handoff`, mitcad#2927) then goes as the first input
//! of its first turn, before the waiting message, once.
//!
//! The reasoning effort chosen in the panel (mitcad#3311) goes with each
//! message's `turn/start` as `effort`, a level `model/list` names in the
//! model's `supportedReasoningEfforts`, unchanged. A turn's `effort` holds
//! for the thread's later turns, so Default after an override sends the
//! thread's own level explicitly: the one a new thread reported
//! (`reasoningEffort`, from the user's configuration), else the model's
//! `defaultReasoningEffort`. A failed turn that carried a level and whose
//! error is about it ends with `effort_refused`.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::effort::{refusal, valid_effort};
use super::{MAX_RESULT_CHARS, MAX_TEXT_CHARS, cut, pictures, text_field, valid_model};

/// The most effort levels kept of one model.
const MAX_EFFORTS: usize = 16;

/// The oldest Codex the chat starts: the app server's thread and turn
/// requests (`thread/start` with its `config` overrides, `thread/resume`,
/// `turn/start` with pictures, `turn/interrupt`) and `codex login status`.
/// The messages were checked against 0.157.1's schema only; that 0.80.0
/// already has all of them is not checked.
pub const CODEX_MINIMUM_VERSION: &str = "0.80.0";

/// The live MCP server's name in Codex's configuration.
const SERVER: &str = "mitcad";
/// How long Codex waits for one of MitCad's tools: a call that asks the
/// user first waits for the card's answer.
const TOOL_TIMEOUT_SECONDS: u64 = 900;
const STARTUP_TIMEOUT_SECONDS: u64 = 60;
/// How Codex treats the calls of MitCad's bridge (mitcad#2757): `approve`
/// passes every call on to MitCad without asking. Without it Codex asks
/// itself for a tool marked destructive (`model_command`, the saves), and
/// under `approval_policy` `never` it declines that call before MitCad
/// sees it. MitCad's listener applies the chat's approvals to the calls it
/// receives.
const BRIDGE_APPROVAL_MODE: &str = "approve";
/// Why a command or a file change of Codex's own was declined.
const REFUSAL: &str = "MitCad's chat does not run commands or change files.";
/// The most of the user's own MCP servers turned off in the chat's thread
/// (mitcad#5208), and the most of their `config.toml` read for them.
const MAX_OTHER_SERVERS: usize = 64;
const MAX_USER_CONFIG_BYTES: usize = 1024 * 1024;
/// The words of MitCad's bridge when MitCad's listener takes no more
/// assistants (mitcad#5208, `kTooManyAssistants` of
/// tools/cli/mcp-connect.cpp), in the error Codex reports for the bridge.
const TOO_MANY_ASSISTANTS: &str = "assistants are working in mitcad";

/// What a request of ours was, to read its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Initialize,
    ThreadStart,
    ThreadResume,
    Turn,
    Steer { id: String, turn: String },
    Interrupt,
    Models,
}

#[derive(Default)]
pub struct CodexStream {
    next: u64,
    asked: HashMap<u64, Asked>,
    // The thread's settings, kept from `start` for `thread/start` (also
    // after a failed resume).
    config: Value,
    cwd: String,
    model: String,
    resume: Option<String>,
    resume_failed: bool,
    // The earlier conversation (mitcad#2927): before the first turn of a
    // new thread that replaces one that could not be resumed, then gone.
    handoff: String,
    thread: Option<String>,
    // Messages given before the thread was there, as turn/start params.
    waiting: Vec<Waiting>,
    // The reasoning effort (mitcad#3311). The thread's own, as a new
    // thread reports it (the user's configuration): what Default restores.
    // Each model's default level as `model/list` names it, and the default
    // model's id, for a resumed thread, whose reported level may be an
    // earlier override. Whether a turn of this process set a level that
    // later turns would keep; whether the running turn carried one.
    thread_effort: String,
    fresh_thread: bool,
    thread_model: String,
    model_efforts: HashMap<String, String>,
    default_model: String,
    overridden: bool,
    effort_in_turn: bool,
    // The running turn: its id once known, whether one was asked for.
    turn: Option<String>,
    turn_asked: bool,
    waiting_steer: Option<(String, Vec<Value>)>,
    interrupt: bool,
    last_error: String,
    // Agent messages whose deltas streamed, tool items already shown.
    streamed: Vec<String>,
    tools: Vec<String>,
}

/// A message waiting for its turn: its `turn/start` params, and the effort
/// level chosen for it (empty: Default) and whether Default is to restore
/// the thread's own level explicitly (an earlier override may still hold).
struct Waiting {
    params: Value,
    effort: String,
    restore: bool,
}

fn plain_id(value: &str, limit: usize) -> bool {
    !value.is_empty()
        && value.len() <= limit
        && !value.starts_with('-')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// `codex app-server`: the MitCad bridge is given per thread, not on the
/// command line.
pub fn arguments() -> Value {
    json!({"arguments": ["app-server"]})
}

/// The version in `codex --version`'s output ("codex-cli 0.80.0") and
/// whether it is at least the minimum; a pre-release ("0.81.0-alpha.2")
/// counts as its version.
pub fn version(output: &str) -> Value {
    let found = output
        .split(|c: char| c.is_whitespace() || c == '(' || c == ')')
        .map(|word| word.trim_start_matches('v'))
        .find_map(|word| parse_version(word.split(['-', '+']).next().unwrap_or_default()));
    match found {
        Some(parts) => json!({
            "version": format!("{}.{}.{}", parts[0], parts[1], parts[2]),
            "ok": parts >= parse_version(CODEX_MINIMUM_VERSION).unwrap_or_default(),
            "minimum": CODEX_MINIMUM_VERSION,
        }),
        None => json!({"version": null, "ok": false, "minimum": CODEX_MINIMUM_VERSION}),
    }
}

fn parse_version(word: &str) -> Option<[u64; 3]> {
    let mut parts = word.split('.');
    let mut numbers = [0u64; 3];
    for number in &mut numbers {
        *number = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

/// Signed in by `codex login status`: exit status 0, unless it says it is
/// not logged in. Only the method is read besides ("ChatGPT", "API key").
pub fn auth(exit_code: i64, output: &str) -> Value {
    let lower = output.to_lowercase();
    let not = lower.contains("not logged in") || lower.contains("not signed in");
    let method = if lower.contains("chatgpt") {
        Some("ChatGPT")
    } else if lower.contains("api key") {
        Some("API key")
    } else {
        None
    };
    json!({"signed_in": exit_code == 0 && !not, "method": method})
}

/// A TOML value of the user's configuration as JSON, for the thread's
/// overrides (a date and time as its text).
fn toml_value_json(value: &toml_edit::Value) -> Value {
    match value {
        toml_edit::Value::String(text) => Value::String(text.value().clone()),
        toml_edit::Value::Integer(number) => json!(*number.value()),
        toml_edit::Value::Float(number) => json!(*number.value()),
        toml_edit::Value::Boolean(flag) => Value::Bool(*flag.value()),
        toml_edit::Value::Datetime(moment) => Value::String(moment.value().to_string()),
        toml_edit::Value::Array(items) => Value::Array(items.iter().map(toml_value_json).collect()),
        toml_edit::Value::InlineTable(table) => toml_table_json(table),
    }
}

fn toml_item_json(item: &toml_edit::Item) -> Option<Value> {
    match item {
        toml_edit::Item::None => None,
        toml_edit::Item::Value(value) => Some(toml_value_json(value)),
        toml_edit::Item::Table(table) => Some(toml_table_json(table)),
        toml_edit::Item::ArrayOfTables(tables) => Some(Value::Array(
            tables.iter().map(|table| toml_table_json(table)).collect(),
        )),
    }
}

fn toml_table_json(table: &dyn toml_edit::TableLike) -> Value {
    Value::Object(
        table
            .iter()
            .filter_map(|(key, item)| toml_item_json(item).map(|value| (key.to_owned(), value)))
            .collect(),
    )
}

/// The MCP servers of the user's own Codex configuration (`mcp_servers` of
/// their `config.toml`, mitcad#5208), each turned off for the chat's
/// thread: its table as it is, with `enabled = false`, which Codex reads as
/// "do not start this server". Codex merges the thread's `mcp_servers`
/// with the user's table (Codex 0.177.4 started every server of
/// `config.toml` beside the bridge), so naming the bridge alone did not
/// keep them out; the whole table is given so that the entry is complete
/// whether Codex merges a server's own table or replaces it. A
/// configuration that cannot be read gives none (Codex would not start with
/// it either); MitCad's own name is the bridge's.
fn disabled_servers(user_config: &str) -> Map<String, Value> {
    if user_config.len() > MAX_USER_CONFIG_BYTES {
        return Map::new();
    }
    let Ok(document) = user_config.parse::<toml_edit::DocumentMut>() else {
        return Map::new();
    };
    let Some(servers) = document
        .get("mcp_servers")
        .and_then(toml_edit::Item::as_table_like)
    else {
        return Map::new();
    };
    servers
        .iter()
        .filter(|(name, _)| *name != SERVER && !name.is_empty())
        .filter_map(|(name, item)| match toml_item_json(item) {
            Some(Value::Object(mut table)) => {
                table.insert("enabled".to_owned(), Value::Bool(false));
                Some((name.to_owned(), Value::Object(table)))
            }
            _ => None,
        })
        .take(MAX_OTHER_SERVERS)
        .collect()
}

/// The thread's configuration overrides: MitCad's bridge as the only MCP
/// server that starts (the user's own turned off, [`disabled_servers`]),
/// Codex's own tools off, nothing written to the sandbox. Only keys
/// the current Codex knows: the picture tool is `features.view_image` (not
/// `tools.view_image`), web search the `web_search` mode (`tools.web_search`
/// is a table of search settings now), and `include_apply_patch_tool` is
/// gone. `features.web_search_request` is the web search switch of older
/// versions, which the current one still reads as a deprecated feature.
fn thread_config(bridge: &str, instance: &str, chat: &str, user_config: &str) -> Value {
    let mut servers = disabled_servers(user_config);
    servers.insert(
        SERVER.to_owned(),
        json!({
            "command": bridge,
            "args": ["mcp", "--connect", "--instance", instance, "--chat-session", chat],
            "startup_timeout_sec": STARTUP_TIMEOUT_SECONDS,
            "tool_timeout_sec": TOOL_TIMEOUT_SECONDS,
            "default_tools_approval_mode": BRIDGE_APPROVAL_MODE,
        }),
    );
    json!({
        "mcp_servers": Value::Object(servers),
        "developer_instructions": super::guidance(),
        "approval_policy": "never",
        "sandbox_mode": "read-only",
        "features.shell_tool": false,
        "features.unified_exec": false,
        "features.apply_patch_freeform": false,
        "features.view_image": false,
        "features.web_search_request": false,
        "web_search": "disabled",
    })
}

fn write(message: Value) -> Value {
    json!({"kind": "write", "line": message.to_string() + "\n"})
}

fn string_of(value: &Value, name: &str, limit: usize) -> String {
    cut(
        value.get(name).and_then(Value::as_str).unwrap_or_default(),
        limit,
    )
}

/// The text of an MCP result's content blocks (a picture as `[image]`),
/// else its structured content.
fn result_text(result: &Value) -> String {
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|block| match block.get("type").and_then(Value::as_str) {
            Some("text") => block
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            Some("image") => "[image]".to_owned(),
            _ => String::new(),
        })
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if !text.is_empty() {
        return text;
    }
    match result.get("structuredContent") {
        Some(Value::Null) | None => String::new(),
        Some(structured) => structured.to_string(),
    }
}

/// A model's effort levels as `model/list` gives them
/// (`supportedReasoningEfforts`: objects with `reasoningEffort`, or plain
/// names), unchanged and in their order.
fn model_efforts(model: &Value) -> Vec<String> {
    let mut efforts: Vec<String> = Vec::new();
    for entry in model
        .get("supportedReasoningEfforts")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let effort = match entry {
            Value::String(name) => name.as_str(),
            Value::Object(_) => entry
                .get("reasoningEffort")
                .or_else(|| entry.get("effort"))
                .and_then(Value::as_str)
                .unwrap_or_default(),
            _ => "",
        };
        if valid_effort(effort) && !efforts.iter().any(|known| known == effort) {
            efforts.push(effort.to_owned());
        }
        if efforts.len() >= MAX_EFFORTS {
            break;
        }
    }
    efforts
}

/// An error's message: `{message}` or a plain string.
fn error_message(error: &Value) -> String {
    match error {
        Value::String(text) => cut(text, MAX_TEXT_CHARS),
        Value::Object(_) => string_of(error, "message", MAX_TEXT_CHARS),
        _ => String::new(),
    }
}

impl CodexStream {
    fn request(&mut self, asked: Asked, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.asked.insert(id, asked);
        write(json!({"method": method, "id": id, "params": params}))
    }

    /// A control of the application: `start` (`session` to resume or
    /// empty, `resume`, `bridge`, `instance`, `chat`, `model`, `cwd`,
    /// `handoff`: the earlier conversation for a new thread should the
    /// resume fail), `message` (`text`, `context`, `images`, `effort`: the
    /// level chosen in the panel, empty for Default, and `restore_effort`:
    /// Default is to restore the thread's own level, mitcad#3311) or
    /// `interrupt`.
    pub fn control(&mut self, request: &Value) -> Result<Vec<Value>, String> {
        match text_field(request, "op") {
            "start" => self.start(request),
            "message" => self.message(request),
            "steer" => self.steer(request),
            "interrupt" => {
                let mut events = self.unsent_steer("paused");
                events.extend(self.interrupt());
                Ok(events)
            }
            other => Err(format!("unknown Codex control “{}”", crate::echoed(other))),
        }
    }

    fn start(&mut self, request: &Value) -> Result<Vec<Value>, String> {
        let bridge = text_field(request, "bridge");
        if bridge.is_empty() || bridge.contains('\0') {
            return Err("the chat needs the installed mitcad-cli bridge".to_owned());
        }
        let instance = text_field(request, "instance");
        let chat = text_field(request, "chat");
        if !plain_id(instance, 64) || !plain_id(chat, 64) {
            return Err("the chat needs the listener's instance id and its own marker".to_owned());
        }
        let model = text_field(request, "model");
        if !model.is_empty() && !valid_model(model) {
            return Err("the model's name has characters a model name has not".to_owned());
        }
        let resume = request
            .get("resume")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let session = text_field(request, "session");
        if resume && !plain_id(session, 128) {
            return Err("the Codex thread to resume needs its id".to_owned());
        }
        let cwd = text_field(request, "cwd");
        if cwd.contains('\0') {
            return Err("the chat's working folder is not a path".to_owned());
        }
        *self = CodexStream {
            config: thread_config(bridge, instance, chat, text_field(request, "codex_config")),
            cwd: cwd.to_owned(),
            model: model.to_owned(),
            resume: resume.then(|| session.to_owned()),
            handoff: if resume {
                cut(text_field(request, "handoff").trim(), MAX_TEXT_CHARS)
            } else {
                String::new()
            },
            ..CodexStream::default()
        };
        let initialize = self.request(
            Asked::Initialize,
            "initialize",
            json!({"clientInfo": {"name": "mitcad", "title": "MitCad",
                                  "version": mitcad_appinfo::version()}}),
        );
        Ok(vec![initialize])
    }

    fn thread_params(&self) -> Value {
        let mut params = Map::new();
        params.insert("approvalPolicy".to_owned(), json!("never"));
        params.insert("config".to_owned(), self.config.clone());
        if !self.cwd.is_empty() {
            params.insert("cwd".to_owned(), json!(self.cwd));
        }
        if !self.model.is_empty() {
            params.insert("model".to_owned(), json!(self.model));
        }
        Value::Object(params)
    }

    fn start_thread(&mut self) -> Value {
        let params = self.thread_params();
        self.request(Asked::ThreadStart, "thread/start", params)
    }

    fn input(request: &Value) -> Result<Vec<Value>, String> {
        let text = text_field(request, "text").trim();
        if text.is_empty() {
            return Err("a message needs its text".to_owned());
        }
        let mut input = Vec::new();
        // A restored conversation for the new thread (mitcad#3289), before
        // the message.
        let handoff = text_field(request, "handoff").trim();
        if !handoff.is_empty() {
            input.push(json!({"type": "text", "text": cut(handoff, MAX_TEXT_CHARS)}));
        }
        input.push(json!({"type": "text", "text": cut(text, MAX_TEXT_CHARS)}));
        let context = text_field(request, "context").trim();
        if !context.is_empty() {
            input.push(json!({"type": "text", "text": cut(context, MAX_TEXT_CHARS)}));
        }
        for (media, data) in pictures(request)? {
            input.push(json!({"type": "image", "url": format!("data:{media};base64,{data}")}));
        }
        Ok(input)
    }

    fn message(&mut self, request: &Value) -> Result<Vec<Value>, String> {
        let input = Self::input(request)?;
        // The effort level chosen in the panel (mitcad#3311), passed on
        // unchanged; empty: Default.
        let effort = text_field(request, "effort");
        if !effort.is_empty() && !valid_effort(effort) {
            return Err(
                "the effort level's name has characters an effort level has not".to_owned(),
            );
        }
        let restore = request
            .get("restore_effort")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut params = Map::new();
        params.insert("input".to_owned(), Value::Array(input));
        if !self.model.is_empty() {
            params.insert("model".to_owned(), json!(self.model));
        }
        self.waiting.push(Waiting {
            params: Value::Object(params),
            effort: effort.to_owned(),
            restore,
        });
        Ok(self.next_turn())
    }

    fn steer(&mut self, request: &Value) -> Result<Vec<Value>, String> {
        let id = text_field(request, "id").to_owned();
        if id.is_empty() || self.waiting_steer.is_some() {
            return Err("a correction is already waiting for the active turn".to_owned());
        }
        let input = Self::input(request)?;
        if let (Some(thread), Some(turn)) = (self.thread.clone(), self.turn.clone()) {
            return Ok(vec![self.steer_turn(id, input, thread, turn)]);
        }
        if self.turn_asked || !self.waiting.is_empty() {
            self.waiting_steer = Some((id, input));
            return Ok(Vec::new());
        }
        Ok(vec![super::steering_event(&id, "next", "")])
    }

    fn steer_turn(&mut self, id: String, input: Vec<Value>, thread: String, turn: String) -> Value {
        let mut write = self.request(
            Asked::Steer {
                id: id.clone(),
                turn: turn.clone(),
            },
            "turn/steer",
            json!({"threadId": thread, "expectedTurnId": turn, "input": input}),
        );
        write["steeringId"] = json!(id);
        write
    }

    fn unsent_steer(&mut self, state: &str) -> Vec<Value> {
        self.waiting_steer
            .take()
            .map(|(id, _)| vec![super::steering_event(&id, state, "")])
            .unwrap_or_default()
    }

    /// The level Default restores (mitcad#3311): the one a new thread of
    /// this process reported (from the user's configuration), else the
    /// model's default as `model/list` names it. Empty: not known yet.
    fn inherited_effort(&self) -> String {
        if self.fresh_thread && !self.thread_effort.is_empty() {
            return self.thread_effort.clone();
        }
        [&self.model, &self.thread_model, &self.default_model]
            .into_iter()
            .filter(|model| !model.is_empty())
            .find_map(|model| self.model_efforts.get(model.as_str()))
            .cloned()
            .unwrap_or_default()
    }

    /// The turn's `effort` (mitcad#3311): the chosen level; at Default
    /// nothing, unless an earlier turn's override may still hold (one of
    /// this process, or one the application says may hold in a resumed
    /// thread): then the inherited level explicitly, because a turn without
    /// `effort` keeps the thread's last one.
    fn turn_effort(&mut self, effort: &str, restore: bool) -> (Option<String>, Vec<Value>) {
        if !effort.is_empty() {
            self.overridden = true;
            return (Some(effort.to_owned()), Vec::new());
        }
        if !restore && !self.overridden {
            return (None, Vec::new());
        }
        let inherited = self.inherited_effort();
        if inherited.is_empty() {
            return (
                None,
                vec![
                    json!({"kind": "status", "subtype": "effort_default_unknown",
                            "text": "the thread's own effort level is not known; the earlier one may still hold"}),
                ],
            );
        }
        self.overridden = false;
        (Some(inherited), Vec::new())
    }

    /// The next waiting message as a turn, once the thread is there and no
    /// turn runs. The first one of a thread that replaces one that could
    /// not be resumed carries the earlier conversation before the message.
    fn next_turn(&mut self) -> Vec<Value> {
        let Some(thread) = self.thread.clone() else {
            return Vec::new();
        };
        if self.turn_asked || self.turn.is_some() || self.waiting.is_empty() {
            return Vec::new();
        }
        let Waiting {
            mut params,
            effort,
            restore,
        } = self.waiting.remove(0);
        let (effort, mut events) = self.turn_effort(&effort, restore);
        self.effort_in_turn = effort.is_some();
        let handoff = std::mem::take(&mut self.handoff);
        if let Some(object) = params.as_object_mut() {
            object.insert("threadId".to_owned(), json!(thread));
            if let Some(effort) = effort {
                object.insert("effort".to_owned(), json!(effort));
            }
            if self.resume_failed
                && !handoff.is_empty()
                && let Some(Value::Array(input)) = object.get_mut("input")
            {
                input.insert(0, json!({"type": "text", "text": handoff}));
            }
        }
        self.turn_asked = true;
        self.last_error.clear();
        events.push(self.request(Asked::Turn, "turn/start", params));
        events
    }

    fn interrupt(&mut self) -> Vec<Value> {
        if let (Some(thread), Some(turn)) = (self.thread.clone(), self.turn.clone()) {
            return vec![self.request(
                Asked::Interrupt,
                "turn/interrupt",
                json!({"threadId": thread, "turnId": turn}),
            )];
        }
        if self.turn_asked {
            // Its id comes with turn/start's answer or turn/started.
            self.interrupt = true;
            return Vec::new();
        }
        if !self.waiting.is_empty() {
            // Not given to Codex yet: it ends here.
            self.waiting.clear();
            return vec![self.turn_end("interrupted", true, String::new())];
        }
        Vec::new()
    }

    fn turn_end(&self, status: &str, error: bool, text: String) -> Value {
        json!({
            "kind": "turn_end",
            "error": error,
            "subtype": status,
            "text": text,
            "session": self.thread.clone().unwrap_or_default(),
        })
    }

    /// A failed turn that carried an effort level and whose error is about
    /// it (mitcad#3311): the panel offers to go on at Default, keeping the
    /// conversation.
    fn mark_effort_refusal(&mut self, end: &mut Value, text: &str) {
        if std::mem::take(&mut self.effort_in_turn) && refusal(text) {
            end["effort_refused"] = json!(true);
        }
    }

    /// The turn's id is known: an interrupt asked meanwhile goes now.
    fn turn_known(&mut self, turn_id: &str) -> Vec<Value> {
        if turn_id.is_empty() || self.turn.is_some() {
            return Vec::new();
        }
        self.turn = Some(turn_id.to_owned());
        if std::mem::take(&mut self.interrupt) {
            return self.interrupt();
        }
        if let Some((id, input)) = self.waiting_steer.take()
            && let Some(thread) = self.thread.clone()
        {
            return vec![self.steer_turn(id, input, thread, turn_id.to_owned())];
        }
        Vec::new()
    }

    /// The panel events of one line Codex wrote (without its newline).
    pub fn feed(&mut self, line: &str) -> Vec<Value> {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            return Vec::new();
        }
        let Ok(Value::Object(message)) = serde_json::from_str::<Value>(line) else {
            return vec![json!({"kind": "output", "text": cut(line, 500)})];
        };
        let method = message.get("method").and_then(Value::as_str);
        let id = message.get("id").filter(|id| !id.is_null());
        let params = message.get("params").unwrap_or(&Value::Null);
        match (method, id) {
            (Some(method), Some(id)) => self.server_request(method, id, params),
            (Some(method), None) => self.notification(method, params),
            (None, Some(id)) => self.answer(id, &message),
            (None, None) => vec![json!({"kind": "output", "text": cut(line, 500)})],
        }
    }

    fn answer(&mut self, id: &Value, message: &Map<String, Value>) -> Vec<Value> {
        let Some(asked) = id.as_u64().and_then(|id| self.asked.remove(&id)) else {
            return Vec::new();
        };
        let result = message.get("result").unwrap_or(&Value::Null);
        let failure = message.get("error").filter(|error| !error.is_null());
        if let Asked::Steer { id, turn } = asked {
            let error = failure.map(error_message).unwrap_or_default();
            let state = match failure {
                None if result["turnId"] == turn => "accepted",
                Some(value) if value["code"] == -32601 => "next",
                Some(_) if error.to_ascii_lowercase().starts_with("no active turn") => "next",
                Some(_) => "uncertain",
                None => "uncertain",
            };
            return vec![super::steering_event(&id, state, &error)];
        }
        if let Some(error) = failure {
            return self.refused(asked, &error_message(error));
        }
        match asked {
            Asked::Initialize => {
                // A notification without params (the schema has none).
                let mut events = vec![write(json!({"method": "initialized"}))];
                events.push(match self.resume.clone() {
                    Some(thread) => {
                        let mut params = self.thread_params();
                        if let Some(object) = params.as_object_mut() {
                            object.insert("threadId".to_owned(), json!(thread));
                        }
                        self.request(Asked::ThreadResume, "thread/resume", params)
                    }
                    None => self.start_thread(),
                });
                events.push(self.request(Asked::Models, "model/list", json!({})));
                events
            }
            Asked::ThreadStart | Asked::ThreadResume => {
                let thread = result.get("thread").unwrap_or(&Value::Null);
                let id = string_of(thread, "id", 200);
                if id.is_empty() {
                    return vec![json!({"kind": "end",
                                       "text": "Codex started no conversation (no thread id)."})];
                }
                self.thread = Some(id.clone());
                let model = [result.get("model"), thread.get("model")]
                    .into_iter()
                    .flatten()
                    .find_map(Value::as_str)
                    .map(|model| cut(model, 100))
                    .unwrap_or_else(|| self.model.clone());
                // The thread's reasoning effort as Codex reports it
                // (mitcad#3311): shown dimmed as reported; a new thread's is
                // the user's own, which Default restores.
                let effort = [result.get("reasoningEffort"), thread.get("reasoningEffort")]
                    .into_iter()
                    .flatten()
                    .find_map(Value::as_str)
                    .filter(|effort| valid_effort(effort))
                    .unwrap_or_default()
                    .to_owned();
                self.fresh_thread = asked == Asked::ThreadStart;
                self.thread_effort = effort.clone();
                self.thread_model = model.clone();
                let mut init = json!({
                    "kind": "init",
                    "session": id,
                    "model": model,
                    "bridge": "pending",
                    "bridge_error": null,
                    "resume_failed": self.resume_failed,
                    "handoff": self.resume_failed && !self.handoff.is_empty(),
                });
                if !effort.is_empty() {
                    init["effort"] = json!(effort);
                }
                let mut events = vec![init];
                events.extend(self.next_turn());
                events
            }
            Asked::Turn => {
                let turn = string_of(result.get("turn").unwrap_or(&Value::Null), "id", 200);
                self.turn_known(&turn)
            }
            Asked::Steer { .. } | Asked::Interrupt => Vec::new(),
            Asked::Models => self.models(result),
        }
    }

    /// `model/list`'s models for the panel: id, name, whether it is the
    /// default, and its effort levels (`supportedReasoningEfforts`, passed
    /// on unchanged, mitcad#3311) with its default level, which is kept for
    /// Default's restore.
    fn models(&mut self, result: &Value) -> Vec<Value> {
        let mut models = Vec::new();
        for model in result
            .get("data")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            if model
                .get("hidden")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                continue;
            }
            let Some(id) = [model.get("model"), model.get("id")]
                .into_iter()
                .flatten()
                .find_map(Value::as_str)
            else {
                continue;
            };
            if !valid_model(id) || models.len() >= 50 {
                continue;
            }
            let name = model
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(id);
            let default = model
                .get("isDefault")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let efforts = model_efforts(model);
            let default_effort = model
                .get("defaultReasoningEffort")
                .and_then(Value::as_str)
                .filter(|effort| valid_effort(effort))
                .unwrap_or_default();
            if !default_effort.is_empty() {
                self.model_efforts
                    .insert(id.to_owned(), default_effort.to_owned());
            }
            if default {
                self.default_model = id.to_owned();
            }
            models.push(json!({"id": id, "name": cut(name, 100), "default": default,
                               "efforts": efforts, "default_effort": default_effort}));
        }
        vec![json!({"kind": "models", "models": models})]
    }

    fn refused(&mut self, asked: Asked, message: &str) -> Vec<Value> {
        match asked {
            Asked::Initialize => vec![json!({"kind": "end",
                "text": format!("Codex refused to start: {message}")})],
            Asked::ThreadResume => {
                // The thread is gone: a new one, and the panel says so.
                self.resume = None;
                self.resume_failed = true;
                vec![
                    json!({"kind": "status", "subtype": "resume_failed", "text": cut(message, 500)}),
                    self.start_thread(),
                ]
            }
            Asked::ThreadStart => vec![json!({"kind": "end",
                "text": format!("Codex did not start a conversation: {message}")})],
            Asked::Turn => {
                self.turn_asked = false;
                self.interrupt = false;
                let mut end = self.turn_end("error", true, cut(message, MAX_TEXT_CHARS));
                self.mark_effort_refusal(&mut end, message);
                let mut events = self.unsent_steer("paused");
                events.push(end);
                events.extend(self.next_turn());
                events
            }
            Asked::Steer { .. } => Vec::new(),
            Asked::Interrupt | Asked::Models => {
                let subtype = if asked == Asked::Models {
                    "models_failed"
                } else {
                    "interrupt_failed"
                };
                vec![json!({"kind": "status", "subtype": subtype, "text": cut(message, 500)})]
            }
        }
    }

    fn notification(&mut self, method: &str, params: &Value) -> Vec<Value> {
        match method {
            "turn/started" => {
                let turn = string_of(params.get("turn").unwrap_or(&Value::Null), "id", 200);
                self.turn_known(&turn)
            }
            "item/agentMessage/delta" => {
                let delta = params
                    .get("delta")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if delta.is_empty() {
                    return Vec::new();
                }
                let item = string_of(params, "itemId", 200);
                if !item.is_empty() && !self.streamed.contains(&item) {
                    self.streamed.push(item);
                    if self.streamed.len() > 16 {
                        self.streamed.remove(0);
                    }
                }
                vec![json!({"kind": "text", "text": cut(delta, MAX_TEXT_CHARS)})]
            }
            "item/started" => self.item_started(params.get("item").unwrap_or(&Value::Null)),
            "item/completed" => self.item_completed(params.get("item").unwrap_or(&Value::Null)),
            "turn/completed" => {
                let turn = params.get("turn").unwrap_or(&Value::Null);
                let status = string_of(turn, "status", 40);
                let mut text = turn.get("error").map(error_message).unwrap_or_default();
                if text.is_empty() && status == "failed" {
                    text = self.last_error.clone();
                }
                self.turn = None;
                self.turn_asked = false;
                self.interrupt = false;
                self.streamed.clear();
                self.tools.clear();
                let status = if status.is_empty() {
                    "completed".to_owned()
                } else {
                    status
                };
                let failed = status == "failed";
                let mut end = self.turn_end(&status, status != "completed", text.clone());
                if failed {
                    self.mark_effort_refusal(&mut end, &text);
                }
                let mut events = self.unsent_steer(if failed { "paused" } else { "next" });
                events.push(end);
                events.extend(self.next_turn());
                events
            }
            "error" => {
                let text = params.get("error").map(error_message).unwrap_or_default();
                let retry = params
                    .get("willRetry")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !retry {
                    self.last_error = text.clone();
                }
                let subtype = if retry { "retry" } else { "error" };
                vec![json!({"kind": "status", "subtype": subtype, "text": cut(&text, 500)})]
            }
            "mcpServer/startupStatus/updated" => self.bridge_status(params),
            // A setting Codex ignores or finds wrong, for the log.
            "configWarning" => {
                let mut text = string_of(params, "summary", 500);
                let details = string_of(params, "details", 500);
                if !details.is_empty() {
                    text = format!("{text}: {details}");
                }
                vec![json!({"kind": "status", "subtype": "config_warning",
                            "text": cut(&text, 500)})]
            }
            _ => Vec::new(),
        }
    }

    /// An MCP server's start (`mcpServer/startupStatus/updated`: `name`,
    /// `status` `starting`, `ready`, `failed` or `cancelled`, `error`):
    /// MitCad's bridge connected or failed; `bridge_full` when it failed
    /// because MitCad took no more assistants (mitcad#5208). Another
    /// server's start (one the user's configuration did not name, or a
    /// Codex that does not know `enabled`) is said with its name and state,
    /// for the log and for the panel, which names the servers that run
    /// beside MitCad's tools once per conversation.
    fn bridge_status(&self, params: &Value) -> Vec<Value> {
        let name = string_of(params, "name", 100);
        let status = string_of(params, "status", 40);
        if name != SERVER {
            return vec![json!({"kind": "status", "subtype": "other_mcp_server",
                               "text": format!("{name} {status}"),
                               "server": name, "state": status})];
        }
        let bridge = match status.as_str() {
            "ready" => "connected",
            "starting" => return Vec::new(),
            _ => "failed",
        };
        let error = params
            .get("error")
            .map(error_message)
            .filter(|text| !text.is_empty());
        let full = error
            .as_deref()
            .is_some_and(|text| text.to_lowercase().contains(TOO_MANY_ASSISTANTS));
        let mut event = json!({"kind": "bridge", "bridge": bridge,
                               "bridge_error": error.map(|text| cut(&text, 500))});
        if full {
            event["bridge_full"] = Value::Bool(true);
        }
        vec![event]
    }

    fn item_started(&mut self, item: &Value) -> Vec<Value> {
        let id = string_of(item, "id", 200);
        let field = |name: &str| item.get(name).cloned().unwrap_or(Value::Null);
        let (name, server, input) =
            match item.get("type").and_then(Value::as_str).unwrap_or_default() {
                "mcpToolCall" => {
                    let input = match item.get("arguments") {
                        Some(Value::String(text)) => {
                            serde_json::from_str(text).unwrap_or(Value::Null)
                        }
                        Some(value) => value.clone(),
                        None => Value::Null,
                    };
                    (
                        string_of(item, "tool", 100),
                        string_of(item, "server", 100),
                        input,
                    )
                }
                "commandExecution" => (
                    "shell".to_owned(),
                    String::new(),
                    json!({"command": field("command")}),
                ),
                "fileChange" => {
                    let changes = item
                        .get("changes")
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len);
                    (
                        "file_change".to_owned(),
                        String::new(),
                        json!({"changes": changes}),
                    )
                }
                "webSearch" => (
                    "web_search".to_owned(),
                    String::new(),
                    json!({"query": field("query")}),
                ),
                _ => return Vec::new(),
            };
        if id.is_empty() || self.tools.contains(&id) {
            return Vec::new();
        }
        self.tools.push(id.clone());
        vec![json!({"kind": "tool", "id": id, "name": name, "server": server, "input": input})]
    }

    fn item_completed(&mut self, item: &Value) -> Vec<Value> {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or_default();
        let id = string_of(item, "id", 200);
        if kind == "agentMessage" {
            let text = item.get("text").and_then(Value::as_str).unwrap_or_default();
            if text.is_empty() || self.streamed.contains(&id) {
                return Vec::new();
            }
            return vec![json!({"kind": "text", "text": cut(text, MAX_TEXT_CHARS)})];
        }
        if !matches!(
            kind,
            "mcpToolCall" | "commandExecution" | "fileChange" | "webSearch"
        ) {
            return Vec::new();
        }
        let mut events = self.item_started(item);
        let status = string_of(item, "status", 40);
        let error = item.get("error").filter(|error| !error.is_null());
        let result = item.get("result").filter(|result| !result.is_null());
        let failed = matches!(status.as_str(), "failed" | "declined")
            || error.is_some()
            || result
                .and_then(|result| result.get("isError"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let text = match (error, result) {
            (Some(error), _) => error_message(error),
            (None, Some(result)) => result_text(result),
            (None, None) => string_of(item, "aggregatedOutput", MAX_RESULT_CHARS),
        };
        events.push(json!({
            "kind": "tool_result",
            "id": id,
            "error": failed,
            "text": cut(&text, MAX_RESULT_CHARS),
        }));
        events
    }

    /// A request of Codex to the application: approvals and questions.
    /// MitCad's own tools are allowed here (the live server asks the user
    /// for the chat's connection); the agent's own commands, file changes
    /// and permissions are declined; anything else is not handled.
    fn server_request(&mut self, method: &str, id: &Value, params: &Value) -> Vec<Value> {
        let (result, verdict) = match method {
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                (json!({"decision": "decline"}), "declined")
            }
            // The protocol's first approvals (its v1 API): a refusal is
            // `{"denied": {"rejection"}}`, the turn goes on.
            "execCommandApproval" | "applyPatchApproval" => (
                json!({"decision": {"denied": {"rejection": REFUSAL}}}),
                "declined",
            ),
            "item/permissions/requestApproval" => (json!({"permissions": {}}), "declined"),
            "mcpServer/elicitation/request" => {
                let server = params.get("serverName").and_then(Value::as_str);
                let url = params.get("mode").and_then(Value::as_str) == Some("url");
                if server == Some(SERVER) && !url {
                    (json!({"action": "accept", "content": {}}), "allowed")
                } else {
                    (json!({"action": "decline", "content": null}), "declined")
                }
            }
            "item/tool/requestUserInput" => (json!({"answers": {}}), "declined"),
            _ => {
                let answer = write(json!({"id": id, "error": {
                    "code": -32601,
                    "message": format!("MitCad's chat does not handle {}", crate::echoed(method)),
                }}));
                return vec![
                    answer,
                    json!({"kind": "status", "subtype": "unhandled", "text": cut(method, 200)}),
                ];
            }
        };
        vec![
            write(json!({"id": id, "result": result})),
            json!({"kind": "status", "subtype": verdict, "text": cut(method, 200)}),
        ]
    }
}
