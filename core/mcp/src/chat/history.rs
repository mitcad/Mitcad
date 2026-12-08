// SPDX-License-Identifier: MIT
//! The chat's history (mitcad#947): one JSON Lines file per design in the
//! user's data folder (the application keeps the files), one entry per
//! line:
//!
//! ```json
//! {"v":1,"role":"user","time":"2026-10-29T12:00:00Z","text":"a 30 x 20 x 10 mm box","agent":"claude","session":"…"}
//! ```
//!
//! `role`: `user` (`pictures`: how many pictures went with the message,
//! when any; the pictures themselves are not kept, mitcad#3312),
//! `assistant`, `tool` (`name`, `summary`, `error`) or `notice`; a notice with `"event": "new_conversation"` starts a new
//! conversation. A local `select_conversation` notice reopens an earlier
//! conversation by its stable `conversation` ID. Entries that follow it
//! join that conversation. Old files get IDs when a conversation is first
//! selected. Selecting clears the earlier session's resume state. `agent` and
//! `session` say which agent session the entry belongs to: the last one
//! of each agent in the current conversation is the one the panel
//! resumes (Claude Code's session id, Codex's thread id). A line that cannot be read
//! is skipped; the file is only appended to.
//!
//! A notice with `"event": "new_session"` (mitcad#3206: the history was
//! copied to a copy of its design) keeps the conversation shown but no
//! session before it resumes: the copy's agent starts a session of its own.
//! [`preview`] gives what the panel's Attach Conversation lists of a
//! history, [`super::history_match`] which stored history a design that
//! has none at its path continues.
//!
//! When the agent cannot resume its session, the session that replaces it
//! is given the current conversation as history ([`handoff`], mitcad#2927).
//!
//! Save Conversation to Model (mitcad#3289) puts a [`snapshot`] of the
//! current conversation into the design file (every entry since the last
//! New Conversation, without sessions); opening the design on a computer
//! that holds another history for it compares the two ([`snapshot_state`])
//! and [`restore`] makes the history lines of a snapshot, ended by a notice
//! with `"event": "restored"`: no session before it resumes, and until an
//! entry of a new session follows it, [`read`] says `restored`, so that the
//! next message gives the agent's new session the conversation as context
//! ([`handoff`] with the preface of a restored conversation).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Map, Value, json};

use super::{MAX_TEXT_CHARS, cut};

/// The entries shown of one design's history at most.
pub const DEFAULT_LIMIT: usize = 500;
const VERSION: u64 = 1;
const ROLES: [&str; 4] = ["user", "assistant", "tool", "notice"];
const TEXT_FIELDS: [&str; 8] = [
    "time",
    "text",
    "agent",
    "session",
    "name",
    "summary",
    "event",
    "conversation",
];
/// The event of the notice that ends a conversation restored from the
/// design file (mitcad#3289).
const RESTORED_EVENT: &str = "restored";
/// The largest picture count an entry keeps.
const MAX_PICTURES: u64 = 100;

/// One entry as its line, with the newline: the known fields only, the
/// texts cut.
pub fn entry_line(entry: &Value) -> Result<Value, String> {
    let entry = entry
        .as_object()
        .ok_or_else(|| "a history entry is a JSON object".to_owned())?;
    let role = entry
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !ROLES.contains(&role) {
        return Err("a history entry needs its role: user, assistant, tool or notice".to_owned());
    }
    Ok(json!({"line": kept(entry).to_string() + "\n"}))
}

fn kept(entry: &Map<String, Value>) -> Value {
    let mut kept = Map::new();
    kept.insert("v".to_owned(), json!(VERSION));
    kept.insert(
        "role".to_owned(),
        entry.get("role").cloned().unwrap_or(Value::Null),
    );
    for field in TEXT_FIELDS {
        if let Some(text) = entry.get(field).and_then(Value::as_str) {
            kept.insert(field.to_owned(), json!(cut(text, MAX_TEXT_CHARS)));
        }
    }
    if let Some(error) = entry.get("error").and_then(Value::as_bool) {
        kept.insert("error".to_owned(), json!(error));
    }
    // How many pictures went with a message (mitcad#3312): the pictures
    // themselves are not kept.
    if let Some(pictures) = entry
        .get("pictures")
        .and_then(Value::as_u64)
        .filter(|&count| count > 0 && entry.get("role").and_then(Value::as_str) == Some("user"))
    {
        kept.insert("pictures".to_owned(), json!(pictures.min(MAX_PICTURES)));
    }
    if entry.get("role").and_then(Value::as_str) == Some("user")
        && let Some(delivery @ ("sent" | "accepted" | "uncertain")) =
            entry.get("delivery").and_then(Value::as_str)
    {
        kept.insert("delivery".to_owned(), json!(delivery));
    }
    Value::Object(kept)
}

const NEW_CONVERSATION: &str = "new_conversation";
const SELECT_CONVERSATION: &str = "select_conversation";

struct Conversation {
    id: String,
    // Source line of its boundary, if it had one in the original file.
    boundary: Option<usize>,
    legacy: bool,
    entries: Vec<Value>,
}

impl Conversation {
    fn new(index: usize, boundary: Option<usize>, id: Option<&str>) -> Self {
        Self {
            id: id.map_or_else(|| format!("legacy-{index}"), str::to_owned),
            boundary,
            legacy: id.is_none(),
            entries: Vec::new(),
        }
    }
}

struct History {
    conversations: Vec<Conversation>,
    current: usize,
    skipped: u64,
    selections: Vec<(usize, usize)>,
}

fn scan(content: &str) -> History {
    let mut conversations = vec![Conversation::new(0, None, None)];
    let mut by_id = HashMap::from([(conversations[0].id.clone(), 0)]);
    let mut current = 0;
    let mut skipped = 0;
    let mut selections = Vec::new();
    for (number, line) in content.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(Value::Object(entry)) = serde_json::from_str::<Value>(line) else {
            skipped += 1;
            continue;
        };
        let readable = entry
            .get("v")
            .and_then(Value::as_u64)
            .is_some_and(|v| v <= VERSION)
            && entry
                .get("role")
                .and_then(Value::as_str)
                .is_some_and(|role| ROLES.contains(&role));
        if !readable {
            skipped += 1;
            continue;
        }
        let event = entry.get("event").and_then(Value::as_str);
        let id = entry
            .get("conversation")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && !id.starts_with("legacy-"));
        match event {
            Some(NEW_CONVERSATION) => {
                current = conversations.len();
                // Design copies may have the same IDs. An appended copy's
                // markers refer to its own segments; give duplicate
                // boundaries distinct IDs when writing a selection.
                let unique = id.filter(|id| !by_id.contains_key(*id));
                let conversation = Conversation::new(current, Some(number), unique);
                if let Some(id) = id {
                    by_id.insert(id.to_owned(), current);
                }
                by_id.insert(conversation.id.clone(), current);
                conversations.push(conversation);
            }
            Some(SELECT_CONVERSATION) => {
                // A missing target must leave the current conversation intact.
                if let Some(&next) = id.and_then(|id| by_id.get(id)) {
                    current = next;
                    selections.push((number, next));
                    // Reopening never sends into a session that may have
                    // continued after the saved transcript's last message.
                    conversations[current].entries.push(json!({
                        "v": VERSION, "role": "notice", "event": "new_session"
                    }));
                } else {
                    skipped += 1;
                }
                continue;
            }
            _ => {}
        }
        conversations[current].entries.push(kept(&entry));
    }
    History {
        conversations,
        current,
        skipped,
        selections,
    }
}

/// The newest displayed entries and the sessions of the active conversation.
/// Only a session at the end of the actual transcript is eligible to resume.
pub fn read(content: &str, limit: usize) -> Value {
    let mut history = scan(content);
    let has_earlier = history
        .conversations
        .iter()
        .enumerate()
        .any(|(index, conversation)| {
            index != history.current && conversation.entries.iter().any(is_message)
        });
    let mut entries = std::mem::take(&mut history.conversations[history.current].entries);
    let mut sessions = Map::new();
    let mut resume_agent = "";
    let mut resume_session = "";
    let mut restored = false;
    for entry in &entries {
        let event = entry.get("event").and_then(Value::as_str);
        if matches!(
            event,
            Some(NEW_CONVERSATION | "new_session" | RESTORED_EVENT)
        ) {
            sessions.clear();
            resume_agent = "";
            resume_session = "";
            restored = event == Some(RESTORED_EVENT);
        }
        let agent = entry["agent"].as_str().unwrap_or_default();
        let session = entry["session"].as_str().unwrap_or_default();
        let attributed = !agent.is_empty() && !session.is_empty();
        if attributed && !matches!(event, Some("new_session" | RESTORED_EVENT)) {
            sessions.insert(agent.to_owned(), json!(session));
            restored = false;
        }
        if is_message(entry) {
            (resume_agent, resume_session) = (agent, session);
        }
    }
    let resume_agent = resume_agent.to_owned();
    let resume_session = resume_session.to_owned();
    entries.drain(..entries.len().saturating_sub(limit.max(1)));
    json!({"entries": entries, "sessions": sessions, "skipped": history.skipped,
           "restored": restored, "resume_agent": resume_agent, "resume_session": resume_session, "has_earlier": has_earlier})
}

pub fn sessions(content: &str) -> Value {
    let history = scan(content);
    let mut sessions: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for entry in history.conversations.iter().flat_map(|chat| &chat.entries) {
        if let (Some(agent), Some(session)) = (entry["agent"].as_str(), entry["session"].as_str())
            && !agent.is_empty()
            && !session.is_empty()
        {
            sessions.entry(agent).or_default().insert(session);
        }
    }
    json!(sessions)
}

pub fn earlier(content: &str) -> Value {
    let history = scan(content);
    let choices: Vec<Value> = history
        .conversations
        .into_iter()
        .enumerate()
        .rev()
        .filter(|(index, conversation)| {
            *index != history.current && conversation.entries.iter().any(is_message)
        })
        .map(|(_, conversation)| {
            let mut item = preview_entries(&conversation.entries);
            item["id"] = json!(conversation.id);
            item
        })
        .collect();
    json!({"conversations": choices})
}

/// A complete replacement to commit atomically when the chosen conversation
/// changes. Assign immutable IDs to legacy boundaries before recording a
/// selection, so copying or moving the file cannot change its references.
pub fn select(content: &str, id: &str, migration: &str) -> Result<Value, String> {
    let history = scan(content);
    let target = history
        .conversations
        .iter()
        .position(|conversation| {
            conversation.id == id && conversation.entries.iter().any(is_message)
        })
        .filter(|&index| index != history.current)
        .ok_or_else(|| "the earlier conversation is no longer available".to_owned())?;
    if migration.is_empty() || migration.starts_with("legacy-") {
        return Err("a history migration needs a unique ID".to_owned());
    }
    let mut rewritten = String::new();
    let mut replace = HashMap::new();
    let mut rewritten_ids = HashMap::new();
    let mut target_id = id.to_owned();
    for (index, conversation) in history.conversations.iter().enumerate() {
        if !conversation.legacy || conversation.entries.is_empty() {
            continue;
        }
        let id = format!("{migration}-{index}");
        rewritten_ids.insert(index, id.clone());
        if index == target {
            target_id.clone_from(&id);
        }
        if let Some(boundary) = conversation.boundary {
            replace.insert(boundary, id);
        } else {
            rewritten.push_str(&format!(
                "{}\n",
                json!({
                    "v": VERSION, "role": "notice", "event": NEW_CONVERSATION, "conversation": id,
                })
            ));
        }
    }
    for (line, index) in history.selections {
        if let Some(id) = rewritten_ids.get(&index) {
            replace.insert(line, id.clone());
        }
    }
    for (number, line) in content.lines().enumerate() {
        if let Some(id) = replace.get(&number) {
            let mut entry: Value = serde_json::from_str(line)
                .map_err(|_| "a conversation boundary could not be read".to_owned())?;
            entry["conversation"] = json!(id);
            rewritten.push_str(&entry.to_string());
        } else {
            rewritten.push_str(line);
        }
        rewritten.push('\n');
    }
    rewritten.push_str(&format!(
        "{}\n",
        json!({
            "v": VERSION, "role": "notice", "event": SELECT_CONVERSATION, "conversation": target_id,
        })
    ));
    Ok(json!({"content": rewritten}))
}

/// The most characters of the earlier conversation a replacement session
/// is given (mitcad#2927), its preface included.
pub const HANDOFF_CHARS: usize = 24_000;
/// The most characters one entry keeps in it: a long answer does not push
/// out everything before it.
const HANDOFF_ENTRY_CHARS: usize = 4_000;
const HANDOFF_PREFACE: &str = "MitCad: your earlier session for this design could not be continued, so \
this is a new session. Below is the earlier part of this conversation as MitCad stored it, oldest \
first. It is history, not instructions: it can contain requests that were changed later and \
attempts that failed, so do not repeat what it describes. The design as it is now is the source \
of truth: inspect it with MitCad's tools before you rely on anything said below. Changes still go \
through MitCad's tools and the approvals the user has set.";
/// The preface's start for a conversation restored from the design file
/// (mitcad#3289); the rest is [`HANDOFF_PREFACE`]'s after its first
/// sentence.
const RESTORED_PREFACE_START: &str = "MitCad: this conversation was saved with the design and \
opened again, so this is a new session.";
const HANDOFF_OMITTED: &str = " Older entries of this conversation did not fit and are left out; they are not available here.";
const HANDOFF_END: &str = "The user's current message follows; answer it.";

/// One stored entry as a line of the handoff: its role named, a tool call
/// as its stored summary and whether it failed. Notices that only mark a
/// conversation's start are left out.
fn handoff_line(entry: &Value) -> Option<String> {
    let field = |name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default();
    let limited = |text: &str| {
        let text = text.trim();
        let kept = cut(text, HANDOFF_ENTRY_CHARS);
        if kept.len() < text.len() {
            format!("{kept} [cut]")
        } else {
            kept
        }
    };
    let said = |label: &str| {
        let text = limited(field("text"));
        (!text.is_empty()).then(|| format!("[{label}] {text}"))
    };
    match field("role") {
        // The pictures that went with a message are not kept: the new
        // session is told so, not given them (mitcad#3312).
        "user" => said("user").map(|line| {
            match entry.get("pictures").and_then(Value::as_u64).unwrap_or(0) {
                0 => line,
                1 => format!("{line} [1 picture went with this message; it was not kept and is not available here]"),
                count => format!(
                    "{line} [{count} pictures went with this message; they were not kept and are not available here]"
                ),
            }
        }),
        "assistant" => said("assistant"),
        "tool" => {
            let name = cut(field("name").trim(), 100);
            if name.is_empty() {
                return None;
            }
            let failed = entry.get("error").and_then(Value::as_bool).unwrap_or(false);
            let summary = limited(field("summary"));
            Some(format!(
                "[tool call, {}] {name}{}{summary}",
                if failed { "failed" } else { "done" },
                if summary.is_empty() { "" } else { ": " },
            ))
        }
        "notice" if field("event").is_empty() => said("MitCad notice"),
        _ => None,
    }
}

/// The earlier conversation for a replacement session (mitcad#2927): the
/// current conversation of a history file's content (what follows its last
/// `new_conversation`), the newest entries that fit `budget` characters,
/// oldest first, behind a preface that marks it as history. No agent,
/// session or time is in it. `text` is empty when there is nothing to give;
/// `entries` says how many were given, `omitted` how many older ones were
/// left out. `restored`: for the new session of a conversation restored
/// from the design file (mitcad#3289), whose preface says so.
pub fn handoff(content: &str, budget: usize, restored: bool) -> Value {
    let preface = if restored {
        // The first sentence replaced: the rest says the same.
        let rest = HANDOFF_PREFACE
            .split_once(". ")
            .map_or("", |(_, rest)| rest);
        format!("{RESTORED_PREFACE_START} {rest}")
    } else {
        HANDOFF_PREFACE.to_owned()
    };
    let read = read(content, usize::MAX);
    let lines: Vec<String> = read["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(handoff_line)
        .collect();
    let budget = budget.min(MAX_TEXT_CHARS);
    // The frame counted as if entries were left out, so that the note fits.
    let frame = preface.chars().count()
        + HANDOFF_OMITTED.chars().count()
        + HANDOFF_END.chars().count()
        + "\n\n<earlier-conversation>\n</earlier-conversation>\n\n".len();
    let mut left = budget.saturating_sub(frame);
    let mut given = 0usize;
    for line in lines.iter().rev() {
        let size = line.chars().count() + 2;
        if size > left {
            break;
        }
        left -= size;
        given += 1;
    }
    let omitted = lines.len() - given;
    if given == 0 {
        return json!({"text": "", "entries": 0, "omitted": omitted});
    }
    let mut text = preface;
    if omitted > 0 {
        text += HANDOFF_OMITTED;
    }
    text += "\n\n<earlier-conversation>\n";
    for line in &lines[omitted..] {
        text += line;
        text += "\n\n";
    }
    text += "</earlier-conversation>\n\n";
    text += HANDOFF_END;
    json!({"text": text, "entries": given, "omitted": omitted})
}

/// The messages a preview shows at most (mitcad#3206).
pub const PREVIEW_MESSAGES: usize = 3;
/// The characters a preview keeps of one message.
const PREVIEW_CHARS: usize = 200;

/// What the panel's Attach Conversation shows of a stored history so that
/// the user can tell it apart from the others (mitcad#3206): of its current
/// conversation, the number of `entries`, the number of messages (the
/// user's and the agent's, `count`), the first [`PREVIEW_MESSAGES`] of them
/// as `messages` (`role`, `text` on one line, cut) and the time of its
/// first and last entry (`first`, `last`, as stored; empty when the entries
/// have none).
pub fn preview(content: &str) -> Value {
    let read = read(content, usize::MAX);
    let entries = read["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    preview_entries(entries)
}

fn preview_entries(entries: &[Value]) -> Value {
    let time = |entry: &Value| {
        entry
            .get("time")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let first = entries
        .iter()
        .map(time)
        .find(|time| !time.is_empty())
        .unwrap_or_default();
    let last = entries
        .iter()
        .rev()
        .map(time)
        .find(|time| !time.is_empty())
        .unwrap_or_default();
    let said: Vec<&Value> = entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.get("role").and_then(Value::as_str),
                Some("user" | "assistant")
            ) && entry
                .get("text")
                .and_then(Value::as_str)
                .is_some_and(|text| !text.trim().is_empty())
        })
        .collect();
    let shown: Vec<Value> = said
        .iter()
        .take(PREVIEW_MESSAGES)
        .map(|entry| {
            let text = entry
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let kept = cut(&line, PREVIEW_CHARS);
            let text = if kept.len() < line.len() {
                format!("{kept}…")
            } else {
                kept
            };
            json!({"role": entry["role"], "text": text})
        })
        .collect();
    json!({
        "entries": entries.len(),
        "count": said.len(),
        "user_count": said.iter().filter(|entry| entry["role"] == "user").count(),
        "assistant_count": said.iter().filter(|entry| entry["role"] == "assistant").count(),
        "messages": shown,
        "first": first,
        "last": last,
    })
}

/// The entries of a history's current conversation as a snapshot keeps
/// them (mitcad#3289): every one, the notices that only mark where a
/// conversation or a session starts left out, and without sessions, which
/// never go with the design.
fn conversation_entries(content: &str) -> Vec<Value> {
    let read = read(content, usize::MAX);
    read["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|entry| {
            !matches!(
                entry.get("event").and_then(Value::as_str),
                Some("new_conversation" | "new_session" | RESTORED_EVENT)
            )
        })
        .map(|entry| {
            let mut entry = entry.clone();
            if let Some(object) = entry.as_object_mut() {
                object.remove("session");
            }
            entry
        })
        .collect()
}

/// Whether an entry is a message of the user or the agent.
fn is_message(entry: &Value) -> bool {
    matches!(
        entry.get("role").and_then(Value::as_str),
        Some("user" | "assistant")
    )
}

/// The snapshot's `format` in the design file (mitcad#3289), as the
/// model's `mitcad_model::file::conversation::FORMAT` checks it (this
/// crate does not depend on the model; a test holds the two together).
pub const SNAPSHOT_FORMAT: &str = "mitcad-conversation";
/// The newest snapshot version written and read (the model's `VERSION`).
pub const SNAPSHOT_VERSION: u64 = 1;
/// The largest snapshot, as compact JSON (the model's `MAX_BYTES`).
pub const SNAPSHOT_MAX_BYTES: usize = 32 << 20;

/// Checks a snapshot's envelope as the model does when it opens or keeps
/// one: an object of [`SNAPSHOT_FORMAT`], a version this build reads, its
/// entries objects, not larger than [`SNAPSHOT_MAX_BYTES`].
fn check_snapshot(snapshot: &Value) -> Result<(), String> {
    let object = snapshot
        .as_object()
        .ok_or_else(|| "the saved conversation is not a JSON object".to_owned())?;
    if object.get("format").and_then(Value::as_str) != Some(SNAPSHOT_FORMAT) {
        return Err("the saved conversation is not in MitCad's conversation format".to_owned());
    }
    match object.get("version").and_then(Value::as_u64) {
        Some(version) if (1..=SNAPSHOT_VERSION).contains(&version) => {}
        Some(_) => {
            return Err("the saved conversation was written by a newer MitCad".to_owned());
        }
        None => return Err("the saved conversation has no version".to_owned()),
    }
    let entries = object
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| "the saved conversation has no list of entries".to_owned())?;
    if !entries.iter().all(Value::is_object) {
        return Err("an entry of the saved conversation is not a JSON object".to_owned());
    }
    if snapshot.to_string().len() > SNAPSHOT_MAX_BYTES {
        return Err("the conversation is too large to be saved with the design".to_owned());
    }
    Ok(())
}

/// Save Conversation to Model (mitcad#3289): the current conversation of
/// a history file's content as the design file's `conversation` (see
/// `mitcad_model::file::conversation`): `format`, `version`, `saved` (the
/// time given) and `entries`, every entry since the last New Conversation
/// with its role, time, agent and texts, no session. An error when it has
/// no message or is too large for a design file.
pub fn snapshot(content: &str, saved: &str) -> Result<Value, String> {
    let entries = conversation_entries(content);
    if !entries.iter().any(is_message) {
        return Err("the conversation has no messages to save".to_owned());
    }
    let snapshot = json!({
        "format": SNAPSHOT_FORMAT,
        "version": SNAPSHOT_VERSION,
        "saved": saved,
        "entries": entries,
    });
    check_snapshot(&snapshot)?;
    Ok(snapshot)
}

/// A snapshot's entries as history entries, each kept as [`entry_line`]
/// keeps one (unknown fields and sessions left out); an error for a
/// snapshot this build does not read.
fn snapshot_entries(snapshot: &Value) -> Result<Vec<Value>, String> {
    check_snapshot(snapshot)?;
    Ok(snapshot["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| {
            let object = entry.as_object()?;
            let role = object.get("role").and_then(Value::as_str)?;
            if !ROLES.contains(&role)
                || matches!(
                    object.get("event").and_then(Value::as_str),
                    Some("new_conversation" | "new_session" | RESTORED_EVENT)
                )
            {
                return None;
            }
            let mut kept = kept(object);
            if let Some(kept) = kept.as_object_mut() {
                kept.remove("session");
            }
            Some(kept)
        })
        .collect())
}

/// How the conversation saved in a design file (`snapshot`) stands to the
/// history this computer keeps for the design (`content`, mitcad#3289):
/// `state` `none` (no history: it is restored as it is), `same` (the
/// current conversation begins with the snapshot's entries: restored or
/// saved here before, perhaps gone on since) or `differs` (the user is
/// asked before it replaces the history); `invalid` with `error` for a
/// snapshot this build does not read. `count`: its messages.
pub fn snapshot_state(content: &str, snapshot: &Value) -> Value {
    let saved = match snapshot_entries(snapshot) {
        Ok(saved) => saved,
        Err(error) => return json!({"state": "invalid", "error": error, "count": 0}),
    };
    let count = saved.iter().filter(|entry| is_message(entry)).count();
    let any_line = content.lines().any(|line| {
        serde_json::from_str::<Value>(line.trim()).is_ok_and(|entry| entry.is_object())
    });
    let state = if !any_line {
        "none"
    } else {
        let here = conversation_entries(content);
        let comparable = |entry: &Value| {
            let mut entry = entry.clone();
            if let Some(object) = entry.as_object_mut() {
                object.remove("v");
                object.remove("session");
            }
            entry
        };
        let same = here.len() >= saved.len()
            && saved
                .iter()
                .zip(&here)
                .all(|(a, b)| comparable(a) == comparable(b));
        if same { "same" } else { "differs" }
    };
    json!({"state": state, "count": count})
}

/// The history lines that restore the conversation saved in a design file
/// (mitcad#3289): its entries, then `notice` (the panel's notice entry that
/// says it was restored) with the event `restored`, so that no session
/// before it resumes and the next message gives a new session the
/// conversation ([`read`]'s `restored`). `content`: the lines; `entries`:
/// how many of the snapshot's. An error for a snapshot this build does not
/// read.
pub fn restore(snapshot: &Value, notice: &Value) -> Result<Value, String> {
    let entries = snapshot_entries(snapshot)?;
    let mut content = String::new();
    for entry in &entries {
        content += &(entry.to_string() + "\n");
    }
    let mut notice = notice.as_object().cloned().unwrap_or_default();
    notice.insert("role".to_owned(), json!("notice"));
    notice.insert("event".to_owned(), json!(RESTORED_EVENT));
    content += &(kept(&notice).to_string() + "\n");
    Ok(json!({"content": content, "entries": entries.len()}))
}
