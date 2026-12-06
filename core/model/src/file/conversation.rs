// SPDX-License-Identifier: MIT
//! The conversation saved with a single-file design (mitcad#3289): the
//! chat panel's Save Conversation to Model writes a snapshot of the
//! design's current conversation into its file as the top-level field
//! `conversation`, so that the design opens with it on another computer.
//!
//! ```json
//! "conversation": {
//!   "format": "mitcad-conversation", "version": 1,
//!   "saved": "2026-12-04T12:00:00Z",
//!   "entries": [ {"v": 1, "role": "user", "time": "…", "agent": "claude", "text": "…"} ]
//! }
//! ```
//!
//! The model keeps the snapshot beside the definition, like the statistics
//! and the preview: undo leaves it, a design comparison does not see it,
//! and only a single-file design's text carries it. A design in a project
//! never does: its saves write the project's form, and the version
//! history and MitCad Cloud take a design file's text without it
//! ([`without_conversation`]) or refuse to send one that still has it
//! ([`has_conversation`]). Before a project's file that holds one is
//! written without it (a folder of single-file designs made a project, a
//! design recorded or saved in place), the conversation is kept in a
//! single-file copy outside the project ([`keep_outside_project`],
//! mitcad#3472). The entries are the chat logic's
//! (`core/mcp/src/chat/history.rs`); here only the envelope is checked.
//!
//! The text helpers work on the file's text without reading the design:
//! they find the top-level member by a scan of the JSON object, so the rest
//! of the file stays byte for byte as it was written.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The design file's top-level field.
pub const FIELD: &str = "conversation";
/// The snapshot's `format`.
pub const FORMAT: &str = "mitcad-conversation";
/// The newest snapshot version this build reads and writes.
pub const VERSION: u64 = 1;
/// The largest snapshot kept with a design, as compact JSON.
pub const MAX_BYTES: usize = 32 << 20;

/// Checks a snapshot's envelope: an object of [`FORMAT`], a version this
/// build reads, its `entries` a list of objects, and not larger than
/// [`MAX_BYTES`]. The error says what is wrong in words.
pub fn check(snapshot: &Value) -> Result<(), String> {
    let object = snapshot
        .as_object()
        .ok_or_else(|| "the saved conversation is not a JSON object".to_owned())?;
    if object.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("the saved conversation is not in MitCad's conversation format".to_owned());
    }
    match object.get("version").and_then(Value::as_u64) {
        Some(version) if (1..=VERSION).contains(&version) => {}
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
    if snapshot.to_string().len() > MAX_BYTES {
        return Err("the conversation is too large to be saved with the design".to_owned());
    }
    Ok(())
}

/// The spans of a JSON object's top-level members in `text`.
struct Member {
    /// Where its key starts.
    start: usize,
    /// Where its value starts and ends.
    value_start: usize,
    end: usize,
    key: String,
}

/// The top-level members of the JSON object `text` (a byte order mark and
/// white space around it allowed); None when `text` is no JSON object.
fn members(text: &str) -> Option<Vec<Member>> {
    let bytes = text.as_bytes();
    let mut at = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let skip_space = |at: &mut usize| {
        while *at < bytes.len() && matches!(bytes[*at], b' ' | b'\t' | b'\n' | b'\r') {
            *at += 1;
        }
    };
    skip_space(&mut at);
    if bytes.get(at) != Some(&b'{') {
        return None;
    }
    at += 1;
    let mut found = Vec::new();
    skip_space(&mut at);
    if bytes.get(at) == Some(&b'}') {
        at += 1;
        skip_space(&mut at);
        return (at == bytes.len()).then_some(found);
    }
    loop {
        skip_space(&mut at);
        let start = at;
        let key_end = string_end(bytes, at)?;
        let key: String = serde_json::from_str(&text[start..key_end]).ok()?;
        at = key_end;
        skip_space(&mut at);
        if bytes.get(at) != Some(&b':') {
            return None;
        }
        at += 1;
        skip_space(&mut at);
        let end = value_end(bytes, at)?;
        found.push(Member {
            start,
            value_start: at,
            end,
            key,
        });
        at = end;
        skip_space(&mut at);
        match bytes.get(at) {
            Some(b',') => at += 1,
            Some(b'}') => {
                at += 1;
                skip_space(&mut at);
                return (at == bytes.len()).then_some(found);
            }
            _ => return None,
        }
    }
}

/// The end (one past the closing quote) of the JSON string at `at`.
fn string_end(bytes: &[u8], at: usize) -> Option<usize> {
    if bytes.get(at) != Some(&b'"') {
        return None;
    }
    let mut index = at + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Some(index + 1),
            _ => index += 1,
        }
    }
    None
}

/// The end of the JSON value at `at`; its content is checked by parsing
/// it.
fn value_end(bytes: &[u8], at: usize) -> Option<usize> {
    let end = match bytes.get(at)? {
        b'"' => string_end(bytes, at)?,
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut index = at;
            loop {
                match bytes.get(index)? {
                    b'"' => {
                        index = string_end(bytes, index)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            break index + 1;
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
        }
        _ => {
            let mut index = at;
            while index < bytes.len()
                && !matches!(
                    bytes[index],
                    b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r'
                )
            {
                index += 1;
            }
            index
        }
    };
    let text = std::str::from_utf8(&bytes[at..end]).ok()?;
    serde_json::from_str::<serde::de::IgnoredAny>(text).ok()?;
    Some(end)
}

/// Whether the design file text `text` carries a saved conversation: a
/// top-level `conversation` member. Text that is no JSON object, but has
/// the field's name in quotes, counts as carrying one, since it cannot be
/// taken out safely.
pub fn has_conversation(text: &str) -> bool {
    let quoted = format!("\"{FIELD}\"");
    if !text.contains(&quoted) && !text.contains("\\u") {
        return false;
    }
    match members(text) {
        Some(members) => members.iter().any(|member| member.key == FIELD),
        None => text.contains(&quoted),
    }
}

/// The design file text `text` without its saved conversation: None when
/// it has none (or is no JSON object, see [`has_conversation`]). Only the
/// member and the comma that joined it go; the rest stays as it was, so
/// that a file MitCad wrote becomes what it writes without a
/// conversation.
pub fn without_conversation(text: &str) -> Option<String> {
    let mut out: Option<String> = None;
    // One member at a time (a file could repeat it), scanned again after
    // each.
    loop {
        let current = out.as_deref().unwrap_or(text);
        let members = members(current)?;
        let Some(index) = members.iter().position(|member| member.key == FIELD) else {
            return out;
        };
        let (from, to) = if index > 0 {
            // From the end of the member before it: its comma goes too.
            (members[index - 1].end, members[index].end)
        } else if let Some(next) = members.get(1) {
            // The first one: up to the next member's key.
            (members[index].start, next.start)
        } else {
            (members[index].start, members[index].end)
        };
        let mut next = current.to_owned();
        next.replace_range(from..to, "");
        out = Some(next);
    }
}

/// The saved conversation of the design file text `text`, unchecked; None
/// when it has none or the text is no JSON object.
pub fn conversation_of(text: &str) -> Option<Value> {
    if !text.contains(&format!("\"{FIELD}\"")) && !text.contains("\\u") {
        return None;
    }
    let members = members(text)?;
    // A repeated member: the last one, as JSON readers take it.
    let member = members.iter().rev().find(|member| member.key == FIELD)?;
    serde_json::from_str(&text[member.value_start..member.end]).ok()
}

/// The name of the copy that keeps a design's conversation outside its
/// project (mitcad#3472), the `n`th one tried: `<name> with
/// conversation.mitcad`, then `<name> with conversation 2.mitcad` and on.
fn kept_name(stem: &str, n: usize) -> String {
    // A file name, in pieces so that no model message is made of it.
    let number = if n <= 1 {
        String::new()
    } else {
        format!(" {n}")
    };
    [stem, " with", " conversation", &number, ".mitcad"].concat()
}

/// The folder a copy outside the project of `root` goes to: the folder
/// that holds the project, or the one that holds the project around that
/// one, so that the copy is in no project. None at the top of the file
/// system.
fn outside(root: &Path) -> Option<PathBuf> {
    let mut root = root.to_path_buf();
    loop {
        let folder = root.parent()?.to_path_buf();
        match super::Project::find(&folder.join(FIELD)) {
            Some(around) => root = around.root().to_path_buf(),
            None => return Some(folder),
        }
    }
}

/// Keeps the conversation saved in the design file at `path`, whose text
/// is `text`, in a single-file copy of the design outside the project the
/// file is in (mitcad#3472), before the project's file is written without
/// it: a folder of single-file designs made a project, or a design file
/// that holds one recorded or saved in a project. The copy is what Save
/// Conversation to Model writes for a design in a project: the design as a
/// single file, its B-rep data read from the project's store and its
/// relative links rebased, with the conversation. It goes into the folder
/// that holds the project, as `<name> with conversation.mitcad` (numbered
/// when that name is taken by another file). Returns where it went; None
/// when the text holds no conversation or the file is in no project (its
/// file keeps the conversation then). A copy of the same design with the
/// same conversation there already is where it went (nothing written).
/// The error, when no copy could be written, says why in words: then the
/// project's file is not to be written without the conversation.
pub fn keep_outside_project(path: &Path, text: &str) -> Result<Option<PathBuf>, String> {
    let Some(snapshot) = conversation_of(text) else {
        return Ok(None);
    };
    let Some(project) = super::Project::find(path) else {
        return Ok(None);
    };
    let folder = outside(project.root())
        .ok_or_else(|| "there is no folder outside the project to keep it in".to_owned())?;
    let super::Loaded {
        mut state,
        mut warnings,
        statistics,
        preview,
        unknown_fields,
        unreadable_cam,
        ..
    } = super::load_parts(text).map_err(|e| e.to_string())?;
    super::refuse_not_read(&unknown_fields, unreadable_cam.as_deref())
        .map_err(|e| e.to_string())?;
    if super::has_references(&state) {
        warnings.clear();
        super::resolve(&mut state, &project.store(), &mut warnings);
        if super::has_references(&state) {
            return Err(format!(
                "the B-rep data it refers to cannot be read{}",
                if warnings.is_empty() {
                    String::new()
                } else {
                    format!(": {}", warnings.join("; "))
                }
            ));
        }
    }
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    if let Some(from) = absolute.parent() {
        crate::document::DocState::link_rebaser(from, &folder)(&mut state);
    }
    let json = super::v2::save_with_conversation(
        &state,
        &statistics.unwrap_or_default(),
        preview.as_ref(),
        Some(&snapshot),
    );
    let stem = absolute
        .file_stem()
        .map_or_else(|| "Design".to_owned(), |s| s.to_string_lossy().into_owned());
    for n in 1.. {
        let candidate = folder.join(kept_name(&stem, n));
        match std::fs::read(&candidate) {
            Ok(existing) if existing == json.as_bytes() => return Ok(Some(candidate)),
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) if candidate.exists() => continue,
            Err(e) => return Err(format!("{}: {e}", candidate.display())),
        }
        super::write_atomically(&candidate, json.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", candidate.display()))?;
        return Ok(Some(candidate));
    }
    unreachable!("an unused name is found")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot() -> Value {
        json!({"format": FORMAT, "version": 1, "saved": "2026-12-04T12:00:00Z",
               "entries": [{"v": 1, "role": "user", "text": "a box, \"30\" mm: {wide}"}]})
    }

    #[test]
    fn checks_the_envelope() {
        assert!(check(&snapshot()).is_ok());
        assert!(check(&json!([])).is_err());
        assert!(check(&json!({"format": "other", "version": 1, "entries": []})).is_err());
        assert!(
            check(&json!({"format": FORMAT, "version": 2, "entries": []}))
                .unwrap_err()
                .contains("newer")
        );
        assert!(check(&json!({"format": FORMAT, "version": 1})).is_err());
        assert!(check(&json!({"format": FORMAT, "version": 1, "entries": [1]})).is_err());
    }

    #[test]
    fn takes_out_only_the_member() {
        let plain =
            "{\n  \"format\": \"mitcad\",\n  \"version\": 2,\n  \"preview\": {\"a\": [1, 2]}\n}\n";
        let with = format!(
            "{{\n  \"format\": \"mitcad\",\n  \"version\": 2,\n  \"preview\": {{\"a\": [1, 2]}},\n  \"conversation\": {:#}\n}}\n",
            snapshot()
        );
        assert!(has_conversation(&with));
        assert!(!has_conversation(plain));
        assert_eq!(without_conversation(&with).as_deref(), Some(plain));
        assert_eq!(without_conversation(plain), None);
        assert_eq!(conversation_of(&with), Some(snapshot()));
        assert_eq!(conversation_of(plain), None);
    }

    #[test]
    fn takes_out_a_first_or_repeated_or_escaped_member() {
        let first = "{\"conversation\": {\"x\": \"}\"}, \"format\": \"mitcad\"}";
        assert_eq!(
            without_conversation(first).as_deref(),
            Some("{\"format\": \"mitcad\"}")
        );
        let twice = "{\"conversation\": 1, \"conversation\": 2, \"format\": \"mitcad\"}";
        assert_eq!(
            without_conversation(twice).as_deref(),
            Some("{\"format\": \"mitcad\"}")
        );
        let escaped = "{\"format\": \"mitcad\", \"\\u0063onversation\": {}}";
        assert!(has_conversation(escaped));
        assert_eq!(
            without_conversation(escaped).as_deref(),
            Some("{\"format\": \"mitcad\"}")
        );
        let only = "{\"conversation\": []}";
        assert_eq!(without_conversation(only).as_deref(), Some("{}"));
    }

    #[test]
    fn a_word_in_a_value_is_no_conversation() {
        let text = "{\"format\": \"mitcad\", \"note\": \"\\\"conversation\\\": no\", \"x\": {\"conversation\": 1}}";
        assert!(!has_conversation(text));
        assert_eq!(without_conversation(text), None);
        assert_eq!(conversation_of(text), None);
    }

    #[test]
    fn broken_text_with_the_name_counts_as_carrying_one() {
        assert!(has_conversation("{\"conversation\": {"));
        assert!(!has_conversation("{\"format\": "));
        assert_eq!(without_conversation("{\"conversation\": {"), None);
    }
}
