// SPDX-License-Identifier: MIT
//! The chat panel's own logic (mitcad#947), without Qt and without IO: the
//! agents' stream protocols turned into one vocabulary of panel events,
//! the agents' command lines and input messages, which tool calls of the
//! chat's own bridge connection ask the user first, whether a message's
//! undo steps merge into one, the format of the conversation history and
//! which tool calls the panel shows as one group row.
//!
//! The application (`app/agent/`) runs the agent processes, shows the
//! panel, keeps the files and asks the window; it calls [`request`] with a
//! JSON object naming the operation (`op`) and reads its JSON answer, and
//! feeds each line an agent writes to a [`Stream`].
//!
//! The panel events, whichever agent wrote them (`kind`):
//!
//! | kind | fields | meaning |
//! |---|---|---|
//! | `init` | `session`, `model`, `bridge` (`connected`, `pending`, `failed`, `missing`), `bridge_error` | the agent started |
//! | `text` | `text` | a piece of the streamed answer |
//! | `tool_start` | `id`, `name` | a tool call begins (its input follows) |
//! | `tool` | `id`, `name`, `server`, `input` | a tool call with its input |
//! | `tool_result` | `id`, `error`, `text` | a tool call's result (`text` cut to 2000 characters) |
//! | `turn_end` | `error`, `subtype`, `text`, `session` | the turn ended |
//! | `account_error` | `account` (`code`, `reason`), `text` | account access failed; kept until a fresh check passes |
//! | `status` | `subtype`, `text` | another message of the agent (a retry, a compaction) |
//! | `output` | `text` | a line that is no message of the protocol (logged, not shown) |
//! | `bridge` | `bridge`, `bridge_error` | MitCad's tools connected or failed after `init` (Codex) |
//! | `models` | `models` (`id`, `name`, `default`; Codex's `efforts`, `default_effort`) | the models the agent offers (Codex) |
//! | `efforts` | `efforts` (`id`, `name`), `current` | the effort levels a custom ACP agent offers and the one it reports (mitcad#3311) |
//! | `write` | `line` | a line for the agent's stdin (Codex's answers and requests; not shown) |
//! | `end` | `text` | the conversation cannot go on: the process is ended (Codex; not shown) |
//!
//! Codex's `init` adds `resume_failed`: the thread to resume was gone and a
//! new one started, and `effort` when the thread reports its reasoning
//! effort. A `turn_end` of Codex or a custom ACP agent adds
//! `effort_refused: true` when the agent refused the effort level the
//! message carried (mitcad#3311, [`effort`]).
//!
//! The API agents (phase 2, [`api`]: the Anthropic API, Ollama, LM Studio,
//! a custom OpenAI-compatible endpoint) run their tool loop in MitCad: their
//! stream adds `mcp` (`line`: for MitCad's own listener, on the chat's
//! connection), `http` (`id`, `method`, `url`, `headers`, `auth`, `body`: a
//! request to the model's service), `http_abort` (`id`) and `transcript`
//! (`session`, `content`: the conversation to keep for resuming); its
//! `init` adds `resume_failed` too, and a `turn_end` whose model cannot call
//! tools has the subtype `no_tools`. Its `turn_end` adds `unsent`: the
//! message was refused before any answer and is not in the conversation
//! (the panel gives a message with attached pictures back, mitcad#3312).
//!
//! A custom command that speaks the Agent Client Protocol (mitcad#1198,
//! [`acp`]) is driven as Codex is (`start`, `message`, `interrupt`; `write`,
//! `end`, `models`); its `init` adds `resume_failed` and `images` (whether
//! it takes pictures, mitcad#3312), and its turns end with
//! the protocol's stop reasons as subtypes (`end_turn`, `cancelled`,
//! `max_tokens`, `max_turn_requests`, `refusal`).
//!
//! The earlier conversation for a replacement session (mitcad#2927): the
//! op `history_handoff` (`content`: the design's history file, `budget`:
//! characters, default [`history::HANDOFF_CHARS`]) gives the newest entries
//! of its current conversation that fit, as one text marked as history.
//! Codex's and the custom command's `start` take it as `handoff` and put it
//! before the first prompt only when the session could not be resumed
//! (their `init` then says `handoff: true`); Claude Code's message takes it
//! as `handoff` (`claude_message`), given by the application when it
//! retries the message on a new session.
//!
//! A conversation restored from the design file (mitcad#3289) goes to the
//! agent's new session with the next message the user sends: every
//! agent's `message` (`claude_message`, and Codex's, the custom command's
//! and the API agents' `message`) takes it as `handoff`, the first text
//! before the message.

mod account;
mod acp;
mod api;
mod claude;
mod codex;
mod groups;
mod history;
mod pictures;
mod policy;
mod undo;
// mitcad#3206: the history of a design moved or copied outside MitCad.
mod history_match;
// mitcad#3311: the reasoning effort chosen beside the model.
mod effort;
// mitcad#3550: WebP, SVG and PDF references converted into pictures.
mod references;

#[cfg(test)]
mod acp_tests;
#[cfg(test)]
mod api_tests;
#[cfg(test)]
mod codex_tests;
#[cfg(test)]
mod history_match_tests;
#[cfg(test)]
mod tests;
// mitcad#3289: the conversation saved with a design.
#[cfg(test)]
mod history_snapshot_tests;

pub use acp::{ACP_PROTOCOL_VERSION, AcpStream};
pub use api::ApiStream;
pub use claude::{CLAUDE_MINIMUM_VERSION, ClaudeStream};
pub use codex::{CODEX_MINIMUM_VERSION, CodexStream};

use serde_json::{Value, json};

/// The longest text a panel event or a history entry keeps of one field.
pub const MAX_TEXT_CHARS: usize = 64 * 1024;
/// The longest tool result text a panel event keeps.
pub const MAX_RESULT_CHARS: usize = 2000;

/// A stream of one agent's output lines, turned into panel events.
pub enum Stream {
    Claude(ClaudeStream),
    Codex(Box<CodexStream>),
    Api(Box<ApiStream>),
    Acp(Box<AcpStream>),
}

impl Stream {
    /// The stream of the agent named `agent` (`claude`, `codex`, `acp`; the
    /// API agents').
    pub fn new(agent: &str) -> Result<Stream, String> {
        match agent {
            "claude" => Ok(Stream::Claude(ClaudeStream::default())),
            "codex" => Ok(Stream::Codex(Box::default())),
            "acp" => Ok(Stream::Acp(Box::default())),
            other => match ApiStream::new(other) {
                Some(stream) => Ok(Stream::Api(Box::new(stream))),
                None => Err(format!("unknown chat agent “{}”", crate::echoed(other))),
            },
        }
    }

    /// The panel events of one output line (without its newline): none, one
    /// or several. An API agent's lines are its MCP connection's: its account
    /// failures come from the model's service ([`api`]).
    pub fn feed(&mut self, line: &str) -> Vec<Value> {
        let events = match self {
            Stream::Claude(stream) => stream.feed(line),
            Stream::Codex(stream) => stream.feed(line),
            Stream::Acp(stream) => stream.feed(line),
            Stream::Api(stream) => return stream.feed(line),
        };
        account::events(line, events)
    }

    /// A control of a stream that holds a protocol's state (Codex and a
    /// custom ACP agent: `start`,
    /// `message`, `interrupt`; an API agent: those and `http_line`,
    /// `http_end`): its panel events, `write` among them. Claude
    /// Code's stream has none (its command line and messages are
    /// [`request`]s).
    pub fn control(&mut self, request: &Value) -> Result<Vec<Value>, String> {
        match self {
            Stream::Claude(_) => Err("Claude Code's stream takes no controls".to_owned()),
            Stream::Codex(stream) => stream.control(request),
            Stream::Api(stream) => stream.control(request),
            Stream::Acp(stream) => stream.control(request),
        }
    }
}

/// A model's name as an agent's option or parameter: letters, digits and
/// `. - _ : [ ] /`, not starting with a dash.
pub(crate) fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 100
        && !model.starts_with('-')
        && model.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']' | '/')
        })
}

/// The pictures of a message request (`images`: `media_type`, `data`):
/// PNG or JPEG, base64, each with its real media type (read from its data)
/// and within the limits of a message's pictures (mitcad#3312,
/// [`pictures`](mod@pictures)).
pub(crate) fn pictures(request: &Value) -> Result<Vec<(&'static str, &str)>, String> {
    let images = request
        .get("images")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let checked = pictures::check(images).map_err(|problem| problem.message())?;
    Ok(checked
        .iter()
        .zip(images)
        .map(|(picture, image)| (picture.media_type, text_field(image, "data")))
        .collect())
}

/// The chat's live instructions and modeling-guide index, from the same
/// compiled sources as the MCP server. Every built-in agent gets this text
/// before its first user message, without another tool or resource read.
pub(crate) fn guidance() -> String {
    format!(
        "{}\n\n{}",
        crate::instructions(crate::Profile::Live),
        crate::guide::index()
    )
}

/// One operation of the chat's logic: `{"op": ..., ...}` in, its answer out.
///
/// - `claude_arguments`: `session`, `resume`, `bridge`, `instance`, `chat`,
///   `guidance_file`, `model`, `effort` (optional) → `arguments` (the command line after
///   the program), `guidance` (the text to write to `guidance_file`)
/// - `claude_message`: `text`, `context` (optional), `images` (`media_type`,
///   `data`) → `line` (one stdin line with its newline)
/// - `claude_version`: `output` (of `claude --version`) → `version`, `ok`,
///   `minimum`
/// - `claude_auth`: `exit_code`, `output` (of `claude auth status`) →
///   `signed_in`, `method`, `account`, `organization`, `subscription`
///   (each null when not told)
/// - `account_error`: `text`, `details` (optional structured error) → `code`, `reason` or null
/// - `claude_models` → `models` (`id`, `name`): Claude Code's model
///   aliases for its `--model`
/// - `codex_arguments` → `arguments` (`app-server`; the rest goes through
///   the stream's `start` control)
/// - `codex_version`: `output` (of `codex --version`) → `version`, `ok`,
///   `minimum`
/// - `codex_auth`: `exit_code`, `output` (of `codex login status`) →
///   `signed_in`, `method`
/// - `approval`: `tool`, `arguments`, `mode`, `always`, `turn_depth`,
///   `undo_depth` → `verdict` (`run`, `ask`), `kind`, `path`
/// - `undo_merge`: `start_depth`, `end_depth`, `user_edited`, `sketch`,
///   `panel`, `message` → `merge`, `depth`, `label`, `reason`
/// - `history_entry`: `entry` → `line`
/// - `history_read`: `content`, `limit` → `entries`, `sessions`, `skipped`
/// - `api_presets` → `agents` (`id`, `name`, `url`, `key`, `page`): the API
///   agents and their preset addresses
/// - `api_endpoint`: `url` → `url` (checked: https, or http to this
///   computer only), `local`; an error for another address
/// - `api_models_request`: `agent`, `url` → `url`, `headers`, `auth`
/// - `api_models`: `agent`, `status`, `body`, `error` → `ok`, `models`
///   (`id`, `name`), `account`, `text`
/// - `api_default_models`: `agent` → `models` offered before the service
///   listed its own
/// - `acp_command`: `command`, `arguments` (one line) → `program`,
///   `arguments` (its words): the custom agent's command line (mitcad#1198)
/// - `acp_handshake` → `line`: the setup check's `initialize` request
/// - `acp_handshake_answer`: `output` (what the command wrote) → `state`
///   (`waiting`, `ok`, `failed`), `agent` (its name and version), `images`
///   (whether it takes pictures, mitcad#3312), `reason`
/// - `tool_groups`: `entries` (the panel's: `role`; a call's `name`,
///   `summary`, `state` or `error`), `index` (optional) → `groups` (`first`,
///   `last`, `count`, `failed`, `running`, `state`, `latest`, `head`) and
///   `group`, the one holding `index` (the panel's group rows, mitcad#983)
/// - `units_context`: `length` (the design's length unit, as the document
///   query gives it) → `context`: what a message tells the agent about it,
///   empty in millimetres (mitcad#1452)
/// - `history_preview`: `content` (a history file) → `entries`, `count`,
///   `messages` (`role`, `text`), `first`, `last`: what Attach Conversation
///   lists of it (mitcad#3206)
/// - `history_match`: `candidates` (`key`, `state`, `time`) → `action`
///   (`move`, `copy`, `ask`, `none`), `key`, `keys`: which stored history a
///   design without one at its path continues (mitcad#3206)
/// - `history_snapshot`: `content` (a history file), `saved` (the time) →
///   the design file's `conversation`: every entry of the current
///   conversation, no session (Save Conversation to Model, mitcad#3289)
/// - `history_snapshot_state`: `content`, `snapshot` → `state` (`none`,
///   `same`, `differs`, `invalid` with `error`), `count`: how the saved
///   conversation stands to the history kept here
/// - `history_restore`: `snapshot`, `notice` (an entry) → `content` (the
///   history lines that restore it, ended by the notice as `restored`),
///   `entries`
/// - `design_conversation` (the conversation saved in a design file's
///   text) is answered by the bridge (`core/ffi/src/chat.rs`), which reads
///   design files with the model; this crate does not depend on it
/// - `history_handoff` takes `restored`: the preface of a conversation
///   restored from the design file (mitcad#3289)
/// - `pictures_check`: `images` (`media_type` optional, `data`) → `ok`,
///   `pictures` (`media_type` read from the data, `width`, `height`,
///   `bytes`), `bytes`, `limits`; or `ok: false` with `problem`
///   (`not_picture`, `unreadable`, `too_large`, `too_wide`, `too_many`,
///   `total_too_large`), `index`, `limit` and the values passed: a message's
///   pictures against its limits (mitcad#3312); `limits` also lists those
///   of the WebP, SVG and PDF references the panel converts into pictures
///   (`reference_bytes`, `reference_pixels`, `reference_dpi`,
///   `reference_side`, `reference_min_side`; mitcad#3550)
/// - `reference_pages`: `text` (the pages typed for a PDF file, such as
///   `1, 3-5`), `count` (its pages), `free` (pictures the message still
///   has room for) → `ok`, `pages` (from 1, in the order typed, each once);
///   or `ok: false` with `problem` (`no_pages`, `syntax` with `part`,
///   `out_of_range` with `page` and `count`, `too_many` with `pages` and
///   `free`) (mitcad#3550)
/// - `claude_efforts` → `efforts` (`id`, `name`), `typed`: Claude Code's
///   levels for its `--effort` (another one can be typed; mitcad#3311)
/// - `effort_refused`: `text` (an agent's error after a message that
///   carried an effort level) → `refused`: whether it is about the level
pub fn request(request: &Value) -> Result<Value, String> {
    let op = request
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| "a chat request needs its op".to_owned())?;
    match op {
        "claude_arguments" => claude::arguments(request),
        "claude_message" => claude::message(request),
        "claude_version" => Ok(claude::version(text_field(request, "output"))),
        "claude_auth" => Ok(claude::auth(
            request
                .get("exit_code")
                .and_then(Value::as_i64)
                .unwrap_or(-1),
            text_field(request, "output"),
        )),
        "claude_models" => Ok(claude::models()),
        "account_error" => Ok(account::classify(
            request.get("details").unwrap_or(&Value::Null),
            text_field(request, "text"),
        )
        .unwrap_or(Value::Null)),
        "codex_arguments" => Ok(codex::arguments()),
        "codex_version" => Ok(codex::version(text_field(request, "output"))),
        "codex_auth" => Ok(codex::auth(
            request
                .get("exit_code")
                .and_then(Value::as_i64)
                .unwrap_or(-1),
            text_field(request, "output"),
        )),
        "approval" => Ok(policy::decide(request)),
        "undo_merge" => Ok(undo::decide(request)),
        "history_entry" => history::entry_line(request.get("entry").unwrap_or(&Value::Null)),
        "history_read" => Ok(history::read(
            text_field(request, "content"),
            request
                .get("limit")
                .and_then(Value::as_u64)
                .map_or(history::DEFAULT_LIMIT, |limit| limit as usize),
        )),
        "history_sessions" => Ok(history::sessions(text_field(request, "content"))),
        "history_earlier" => Ok(history::earlier(text_field(request, "content"))),
        "history_select" => history::select(
            text_field(request, "content"),
            text_field(request, "id"),
            text_field(request, "migration"),
        ),
        "history_handoff" => Ok(history::handoff(
            text_field(request, "content"),
            request
                .get("budget")
                .and_then(Value::as_u64)
                .map_or(history::HANDOFF_CHARS, |budget| budget as usize),
            request
                .get("restored")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        )),
        "tool_groups" => Ok(groups::groups(request)),
        "api_presets" => Ok(api::presets()),
        "api_endpoint" => {
            let url = api::endpoint(text_field(request, "url"))?;
            Ok(json!({"local": api::local(&url), "url": url}))
        }
        "api_models_request" => api::models_request(request),
        "api_models" => Ok(api::models(request)),
        "api_default_models" => Ok(api::offered(text_field(request, "agent"))),
        "acp_command" => acp::command(request),
        "acp_handshake" => Ok(acp::handshake()),
        "acp_handshake_answer" => Ok(acp::handshake_answer(text_field(request, "output"))),
        "units_context" => Ok(json!({"context": units_context(text_field(request, "length"))})),
        "history_preview" => Ok(history::preview(text_field(request, "content"))),
        "history_match" => Ok(history_match::decide(request)),
        // The conversation saved with a design (mitcad#3289).
        "history_snapshot" => {
            history::snapshot(text_field(request, "content"), text_field(request, "saved"))
        }
        "history_snapshot_state" => Ok(history::snapshot_state(
            text_field(request, "content"),
            request.get("snapshot").unwrap_or(&Value::Null),
        )),
        "history_restore" => history::restore(
            request.get("snapshot").unwrap_or(&Value::Null),
            request.get("notice").unwrap_or(&Value::Null),
        ),
        "pictures_check" => Ok(pictures::check_request(request)),
        "claude_efforts" => Ok(effort::claude_levels()),
        "effort_refused" => Ok(effort::refused(request)),
        "reference_pages" => Ok(references::pages_request(request)),
        other => Err(format!("unknown chat op “{}”", crate::echoed(other))),
    }
}

fn steering_event(id: &str, state: &str, text: &str) -> Value {
    json!({"kind": "steering", "id": id, "state": state, "text": text})
}

/// What a chat message tells the agent about the design's length unit
/// `length` (mitcad#1452): in a design that is not in millimetres, a length
/// the user writes without a unit is in the design's unit, while the JSON
/// numbers of MitCad's commands are millimetres in every design. An agent
/// that took the user's `0.875` (inches) as a JSON number made a part
/// 25.4 times too small. Empty in millimetres, which the instructions
/// already say.
fn units_context(length: &str) -> String {
    let unit = length.trim();
    if unit.is_empty() || unit == "mm" {
        return String::new();
    }
    let size = match unit {
        "um" => Some("0.001"),
        "cm" => Some("10"),
        "m" => Some("1000"),
        "in" => Some("25.4"),
        "ft" => Some("304.8"),
        "mil" => Some("0.0254"),
        "yd" => Some("914.4"),
        _ => None,
    };
    let convert = size.map_or_else(String::new, |mm| format!(" (1 {unit} = {mm} mm)"));
    format!(
        "The design's length unit is {unit}: a length the user gives without a unit is in {unit}. \
         JSON numbers in MitCad's commands are millimetres in every design, so convert such a \
         length to millimetres{convert}, or give a value as text, which is read in the design's \
         unit (\"0.875\" or \"0.875 {unit}\"); coordinates of positions (corner, center, at, \
         start, end) are numbers in millimetres only."
    )
}

/// [`request`] on JSON text, answered in JSON text; an error is an answer
/// with `error`.
pub fn request_text(text: &str) -> String {
    let answer = serde_json::from_str::<Value>(text)
        .map_err(|error| format!("invalid chat request: {error}"))
        .and_then(|value| request(&value));
    match answer {
        Ok(value) => value.to_string(),
        Err(error) => json!({"error": error}).to_string(),
    }
}

fn text_field<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// At most `limit` characters of `text`, cut at a character's boundary.
pub(crate) fn cut(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => text[..end].to_owned(),
        None => text.to_owned(),
    }
}
