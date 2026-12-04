// SPDX-License-Identifier: MIT
//! Which stored history a design continues when none is kept under its own
//! path (mitcad#3206): the design was moved or renamed outside MitCad, or
//! it is a copy of a design that has one. The application keeps, beside the
//! history files, each history's design path and the digest of the design
//! file as MitCad last opened or saved it; when a design opens with no
//! history at its path, the histories recorded with its file's digest are
//! the candidates, and the application looks at each one's recorded path:
//!
//! | `state` | the recorded path |
//! |---|---|
//! | `gone` | holds no file, and its folder (or the nearest folder above it that is there) can be read: the design left it |
//! | `alias` | is the opened file itself under another spelling (a link, letter case) |
//! | `same` | still holds a file with that digest: the opened design is a copy |
//! | `changed` | holds another file: the design was moved and something else put there, or the design was changed elsewhere |
//! | `unreachable` | cannot be checked: its drive, share or folder is not available, or it cannot be read |
//!
//! The decision (`action`):
//!
//! - `move`: one `alias`, else one `gone` and nothing `unreachable`: the
//!   history follows the design (`key`).
//! - `copy`: one `same`, and nothing `gone`, `unreachable` or `changed`: the
//!   copy gets a copy of that history (`key`) and a session of its own.
//! - `ask`: anything else with a candidate (an unreachable place, more than
//!   one that fits, a changed file): nothing moves until the user attaches
//!   one; `keys` are the candidates, the newest first.
//! - `none`: no candidate.
//!
//! A state not in the table counts as `unreachable`.

use serde_json::{Value, json};

struct Candidate<'a> {
    key: &'a str,
    state: &'a str,
    time: &'a str,
}

/// `candidates` (`key`, `state`, `time`: when the history was last
/// recorded, ISO 8601) → `action`, `key`, `keys` (see the module).
pub fn decide(request: &Value) -> Value {
    let candidates: Vec<Candidate> = request
        .get("candidates")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|candidate| {
            let key = candidate.get("key").and_then(Value::as_str)?;
            if key.is_empty() {
                return None;
            }
            let state = candidate
                .get("state")
                .and_then(Value::as_str)
                .filter(|state| matches!(*state, "gone" | "alias" | "same" | "changed"))
                .unwrap_or("unreachable");
            let time = candidate
                .get("time")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some(Candidate { key, state, time })
        })
        .collect();
    if candidates.is_empty() {
        return json!({"action": "none", "key": "", "keys": []});
    }
    let with = |state: &str| {
        candidates
            .iter()
            .filter(|c| c.state == state)
            .collect::<Vec<_>>()
    };
    let (alias, gone, same) = (with("alias"), with("gone"), with("same"));
    let (changed, unreachable) = (with("changed"), with("unreachable"));
    if alias.len() == 1 {
        return json!({"action": "move", "key": alias[0].key, "keys": [alias[0].key]});
    }
    if alias.is_empty() && unreachable.is_empty() && gone.len() == 1 {
        return json!({"action": "move", "key": gone[0].key, "keys": [gone[0].key]});
    }
    if alias.is_empty()
        && unreachable.is_empty()
        && gone.is_empty()
        && changed.is_empty()
        && same.len() == 1
    {
        return json!({"action": "copy", "key": same[0].key, "keys": [same[0].key]});
    }
    let mut ordered: Vec<&Candidate> = candidates.iter().collect();
    ordered.sort_by(|a, b| b.time.cmp(a.time).then_with(|| a.key.cmp(b.key)));
    let keys: Vec<&str> = ordered.iter().map(|c| c.key).collect();
    json!({"action": "ask", "key": "", "keys": keys})
}
