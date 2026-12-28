// SPDX-License-Identifier: MIT
//! Accepted overlaps from an agent (mitcad#7242): an agent takes an overlap
//! out of the interference check's pairs only by `accept_overlap`, and says
//! why. The model lets a person leave the note empty; over MCP a command
//! without one is refused, and so is taking the note away later.

use serde_json::{Value, json};

/// The refusal of an overlap accepted without a note.
pub(crate) const NOTE_NEEDED: &str = "accept_overlap needs a note that says why the overlap is meant (for example \"H7/p6 press fit\"); accept only an overlap that is meant, and mend the others";

/// The refusal of an edit that takes the note away.
pub(crate) const NOTE_STAYS: &str =
    "edit_accepted_overlap cannot leave the note empty: it says why the overlap is meant";

fn blank(note: Option<&Value>) -> bool {
    note.and_then(Value::as_str)
        .is_none_or(|note| note.trim().is_empty())
}

/// Refuses a `model_command`'s `command` (an object or an array) that
/// accepts an overlap without a note: the tool's error result, nothing of
/// the call having run.
pub(crate) fn apply_policy(arguments: &Value) -> Result<(), Value> {
    let (entries, array): (Vec<&Value>, bool) = match arguments.get("command") {
        Some(Value::Array(entries)) => (entries.iter().collect(), true),
        Some(command) => (vec![command], false),
        None => return Ok(()),
    };
    for (i, entry) in entries.into_iter().enumerate() {
        let note = entry.get("note");
        let refused = match entry.get("cmd").and_then(Value::as_str) {
            Some("accept_overlap") if blank(note) => NOTE_NEEDED,
            Some("edit_accepted_overlap") if note.is_some_and(|n| !n.is_null()) && blank(note) => {
                NOTE_STAYS
            }
            _ => continue,
        };
        return Err(if array {
            json!({
                "applied": false,
                "error": format!("commands[{i}]: {refused}; nothing of the array ran"),
                "entry": i,
                "undone": 0,
            })
        } else {
            json!({"applied": false, "error": refused})
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(command: Value) -> Option<String> {
        apply_policy(&json!({"command": command}))
            .err()
            .map(|refusal| {
                assert_eq!(refusal["applied"], false);
                refusal["error"].as_str().unwrap().to_owned()
            })
    }

    #[test]
    fn an_agent_accepts_an_overlap_only_with_a_note() {
        let accept = |note: Value| json!({"cmd": "accept_overlap", "pairs": [{"a": "F2.b0", "b": "F4.b0"}], "note": note});
        assert_eq!(refused(accept(json!("H7/p6 press fit"))), None);
        for note in [json!(""), json!("  "), json!(null), json!(3)] {
            assert_eq!(refused(accept(note)).as_deref(), Some(NOTE_NEEDED));
        }
        let without = json!({"cmd": "accept_overlap", "pairs": []});
        assert_eq!(refused(without.clone()).as_deref(), Some(NOTE_NEEDED));
        // In an array nothing runs.
        let error = refused(json!([{"cmd": "undo"}, without])).unwrap();
        assert!(error.starts_with("commands[1]: accept_overlap needs a note"));
        assert!(error.ends_with("nothing of the array ran"));
    }

    #[test]
    fn an_agent_does_not_take_a_note_away() {
        let edit = |fields: Value| {
            let mut command = json!({"cmd": "edit_accepted_overlap", "id": 1});
            for (key, value) in fields.as_object().unwrap() {
                command[key] = value.clone();
            }
            refused(command)
        };
        assert_eq!(edit(json!({"depth_limit": 0.05})), None);
        assert_eq!(edit(json!({"note": "Shrink fit"})), None);
        assert_eq!(edit(json!({"note": " "})).as_deref(), Some(NOTE_STAYS));
        assert_eq!(
            refused(json!({"cmd": "remove_accepted_overlap", "ids": [1]})),
            None
        );
        assert_eq!(refused(json!("undo")), None);
    }
}
