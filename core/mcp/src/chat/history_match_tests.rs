// SPDX-License-Identifier: MIT
//! A design's history when the design was moved, renamed or copied outside
//! MitCad (mitcad#3206): which stored history it continues
//! (`history_match`), a copied history's new session (`new_session`) and
//! what Attach Conversation shows of a history (`history_preview`).

use serde_json::{Value, json};

use super::request;

fn decide(candidates: Value) -> Value {
    request(&json!({"op": "history_match", "candidates": candidates})).unwrap()
}

fn line(entry: Value) -> String {
    request(&json!({"op": "history_entry", "entry": entry})).unwrap()["line"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_design_moved_away_takes_its_history() {
    let made = decide(json!([{"key": "a1", "state": "gone", "time": "2026-12-01T10:00:00Z"}]));
    assert_eq!(made["action"], "move");
    assert_eq!(made["key"], "a1");
    // Another history with the same digest whose design is still in its
    // place (the design was copied before it moved): the moved one goes.
    let made = decide(json!([
        {"key": "a1", "state": "same", "time": "2026-12-02T10:00:00Z"},
        {"key": "b2", "state": "gone", "time": "2026-12-01T10:00:00Z"},
    ]));
    assert_eq!(made["action"], "move");
    assert_eq!(made["key"], "b2");
    // The same file under another spelling: the same design.
    let made = decide(json!([
        {"key": "a1", "state": "same", "time": "2026-12-02T10:00:00Z"},
        {"key": "c3", "state": "alias", "time": "2026-12-01T10:00:00Z"},
    ]));
    assert_eq!(made["action"], "move");
    assert_eq!(made["key"], "c3");
}

#[test]
fn a_copy_gets_a_copy_of_the_history() {
    let made = decide(json!([{"key": "a1", "state": "same", "time": "2026-12-01T10:00:00Z"}]));
    assert_eq!(made["action"], "copy");
    assert_eq!(made["key"], "a1");
}

#[test]
fn an_unreachable_or_ambiguous_place_asks() {
    // The former place cannot be checked (a drive not connected): a
    // missing drive is not a missing file.
    let made =
        decide(json!([{"key": "a1", "state": "unreachable", "time": "2026-12-01T10:00:00Z"}]));
    assert_eq!(made["action"], "ask");
    assert_eq!(made["keys"], json!(["a1"]));
    // One gone, one that cannot be checked: either could be the design's.
    let made = decide(json!([
        {"key": "a1", "state": "gone", "time": "2026-12-01T10:00:00Z"},
        {"key": "b2", "state": "unreachable", "time": "2026-12-02T10:00:00Z"},
    ]));
    assert_eq!(made["action"], "ask");
    assert_eq!(made["keys"], json!(["b2", "a1"]));
    // Two moved away, or two copies in their places: more than one fits.
    let made = decide(json!([
        {"key": "a1", "state": "gone", "time": "2026-12-01T10:00:00Z"},
        {"key": "b2", "state": "gone", "time": "2026-12-03T10:00:00Z"},
    ]));
    assert_eq!(made["action"], "ask");
    assert_eq!(made["keys"], json!(["b2", "a1"]));
    let made = decide(json!([
        {"key": "a1", "state": "same", "time": "2026-12-01T10:00:00Z"},
        {"key": "b2", "state": "same", "time": "2026-12-01T10:00:00Z"},
    ]));
    assert_eq!(made["action"], "ask");
    assert_eq!(made["keys"], json!(["a1", "b2"]));
    // Another file in the former place: moved, or changed elsewhere.
    let made = decide(json!([{"key": "a1", "state": "changed", "time": "2026-12-01T10:00:00Z"}]));
    assert_eq!(made["action"], "ask");
    // A state this build does not know counts as one it cannot check.
    let made = decide(json!([{"key": "a1", "state": "later", "time": ""}]));
    assert_eq!(made["action"], "ask");
}

#[test]
fn no_candidate_changes_nothing() {
    for candidates in [
        json!([]),
        json!([{"key": "", "state": "gone"}]),
        Value::Null,
    ] {
        let made = decide(candidates);
        assert_eq!(made["action"], "none");
        assert_eq!(made["keys"], json!([]));
    }
}

#[test]
fn a_copied_history_keeps_its_conversation_but_not_its_sessions() {
    let mut content = String::new();
    content += &line(
        json!({"role": "user", "text": "a box", "agent": "claude", "session": "s1",
                            "time": "2026-12-01T10:00:00Z"}),
    );
    content +=
        &line(json!({"role": "assistant", "text": "Done.", "agent": "claude", "session": "s1"}));
    content += &line(
        json!({"role": "notice", "event": "new_session", "text": "Copied.",
                            "agent": "claude", "session": "s1"}),
    );
    let read = request(&json!({"op": "history_read", "content": content})).unwrap();
    assert_eq!(read["entries"].as_array().unwrap().len(), 3);
    assert_eq!(read["sessions"], json!({}));
    // The copy's own session resumes from then on.
    content += &line(json!({"role": "user", "text": "taller", "agent": "claude", "session": "s2"}));
    let read = request(&json!({"op": "history_read", "content": content})).unwrap();
    assert_eq!(read["entries"].as_array().unwrap().len(), 4);
    assert_eq!(read["sessions"]["claude"], "s2");
    // The marker is no message for the replacement session's handoff.
    let made = request(&json!({"op": "history_handoff", "content": content})).unwrap();
    assert!(!made["text"].as_str().unwrap().contains("Copied."));
}

#[test]
fn a_preview_shows_the_current_conversation_s_first_messages_and_times() {
    let mut content = String::new();
    content +=
        &line(json!({"role": "user", "text": "an old request", "time": "2026-11-01T09:00:00Z"}));
    content += &line(
        json!({"role": "notice", "event": "new_conversation", "text": "New conversation",
                            "time": "2026-11-20T09:00:00Z"}),
    );
    content += &line(
        json!({"role": "user", "text": "a 30 x 20\nx 10 mm box", "time": "2026-11-20T09:01:00Z"}),
    );
    content += &line(json!({"role": "tool", "name": "model_command", "summary": "add_feature"}));
    content += &line(
        json!({"role": "assistant", "text": "Added the box.", "time": "2026-11-20T09:02:00Z"}),
    );
    content += &line(json!({"role": "user", "text": "  ", "time": "2026-11-20T09:03:00Z"}));
    content +=
        &line(json!({"role": "user", "text": "round its edges", "time": "2026-11-20T09:04:00Z"}));
    content +=
        &line(json!({"role": "user", "text": "x".repeat(300), "time": "2026-11-21T08:00:00Z"}));
    let preview = request(&json!({"op": "history_preview", "content": content})).unwrap();
    assert_eq!(preview["first"], "2026-11-20T09:00:00Z");
    assert_eq!(preview["last"], "2026-11-21T08:00:00Z");
    assert_eq!(preview["entries"], 7);
    assert_eq!(preview["count"], 4);
    let messages = preview["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(
        messages[0],
        json!({"role": "user", "text": "a 30 x 20 x 10 mm box"})
    );
    assert_eq!(
        messages[1],
        json!({"role": "assistant", "text": "Added the box."})
    );
    assert_eq!(messages[2]["text"], "round its edges");
    // A long message is cut, and says so.
    let long = request(&json!({"op": "history_preview", "content": line(json!({"role": "user", "text": "y".repeat(300)}))}))
        .unwrap();
    let text = long["messages"][0]["text"].as_str().unwrap();
    assert_eq!(text.chars().count(), 201);
    assert!(text.ends_with('…'));
    assert_eq!(long["first"], "");
    // Nothing readable: nothing to show.
    let empty = request(&json!({"op": "history_preview", "content": "{not json\n"})).unwrap();
    assert_eq!(empty["entries"], 0);
    assert_eq!(empty["messages"], json!([]));
}
