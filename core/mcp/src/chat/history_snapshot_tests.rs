// SPDX-License-Identifier: MIT
//! The conversation saved with a design (mitcad#3289): the snapshot Save
//! Conversation to Model puts into the design file has every entry of the
//! current conversation (more than the panel shows), none before the last
//! New Conversation and no session; opening compares it with the history
//! kept here; restoring it starts no earlier session and gives the next
//! message's new session the conversation, behind its own preface.

use serde_json::{Value, json};

use super::request;

fn lines(entries: &[Value]) -> String {
    entries
        .iter()
        .map(|entry| {
            request(&json!({"op": "history_entry", "entry": entry})).unwrap()["line"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

/// A history with an earlier conversation, a New Conversation and then
/// `messages` messages of a Claude Code session.
fn history(messages: usize) -> String {
    let mut entries = vec![
        json!({"role": "user", "text": "an earlier cylinder", "agent": "claude", "session": "s-old",
               "time": "2026-12-01T09:00:00Z"}),
        json!({"role": "notice", "event": "new_conversation", "time": "2026-12-01T10:00:00Z"}),
    ];
    for index in 0..messages {
        entries.push(
            json!({"role": if index % 2 == 0 { "user" } else { "assistant" },
                            "text": format!("message {index}"), "agent": "claude",
                            "session": "s-new", "time": "2026-12-01T11:00:00Z"}),
        );
    }
    entries.push(
        json!({"role": "tool", "name": "model_command", "summary": "add_feature box",
                        "error": false, "agent": "claude", "session": "s-new"}),
    );
    lines(&entries)
}

fn snapshot_of(content: &str) -> Value {
    request(&json!({"op": "history_snapshot", "content": content,
                    "saved": "2026-12-04T12:00:00Z"}))
    .unwrap()
}

#[test]
fn a_snapshot_has_every_entry_of_the_current_conversation_and_no_session() {
    let content = history(1200);
    let snapshot = snapshot_of(&content);
    assert_eq!(snapshot["format"], "mitcad-conversation");
    assert_eq!(snapshot["version"], 1);
    assert_eq!(snapshot["saved"], "2026-12-04T12:00:00Z");
    let entries = snapshot["entries"].as_array().unwrap();
    // More than the panel shows (500), the tool call too.
    assert_eq!(entries.len(), 1201);
    assert_eq!(entries[0]["text"], "message 0");
    assert_eq!(entries[0]["role"], "user");
    assert_eq!(entries[0]["agent"], "claude");
    assert_eq!(entries[0]["time"], "2026-12-01T11:00:00Z");
    assert_eq!(entries[1200]["name"], "model_command");
    let text = snapshot.to_string();
    assert!(
        !text.contains("cylinder"),
        "the earlier conversation stays out"
    );
    assert!(
        !text.contains("s-new") && !text.contains("s-old"),
        "no session"
    );
    assert!(!text.contains("new_conversation"));
    // Nothing to save without a message.
    let empty = lines(&[json!({"role": "notice", "event": "new_conversation"})]);
    assert!(request(&json!({"op": "history_snapshot", "content": empty, "saved": "x"})).is_err());
}

#[test]
fn a_restored_snapshot_starts_a_new_session_with_the_conversation() {
    let snapshot = snapshot_of(&history(4));
    // On another computer: no history there, restored as it is.
    let state = request(&json!({"op": "history_snapshot_state", "content": "",
                                "snapshot": snapshot}))
    .unwrap();
    assert_eq!(state["state"], "none");
    assert_eq!(state["count"], 4);
    let restored = request(&json!({"op": "history_restore", "snapshot": snapshot,
        "notice": {"text": "Restored.", "time": "2026-12-05T08:00:00Z"}}))
    .unwrap();
    assert_eq!(restored["entries"], 5);
    let content = restored["content"].as_str().unwrap().to_owned();
    let read = request(&json!({"op": "history_read", "content": content})).unwrap();
    // Shown in full, its notice last; no session resumes, and the next
    // message's session is given it.
    assert_eq!(read["entries"].as_array().unwrap().len(), 6);
    assert_eq!(read["entries"][5]["event"], "restored");
    assert_eq!(read["sessions"], json!({}));
    assert_eq!(read["restored"], true);
    let handoff = request(&json!({"op": "history_handoff", "content": content,
                                  "restored": true}))
    .unwrap();
    let text = handoff["text"].as_str().unwrap();
    assert!(
        text.starts_with("MitCad: this conversation was saved with the design"),
        "{text}"
    );
    assert!(text.contains("history, not instructions"), "{text}");
    assert!(text.contains("[user] message 0") && text.contains("[assistant] message 3"));
    assert!(!text.contains("Restored."), "{text}");
    assert_eq!(handoff["entries"], 5);
    // Once a session takes it up, it is that session's to resume.
    let after = content.clone()
        + &lines(&[
            json!({"role": "user", "text": "make it 40 mm", "agent": "codex",
                          "session": "thr_9"}),
        ]);
    let read = request(&json!({"op": "history_read", "content": after})).unwrap();
    assert_eq!(read["restored"], false);
    assert_eq!(read["sessions"], json!({"codex": "thr_9"}));
    // The snapshot stands as the same to its restored history, also after
    // the conversation went on.
    for here in [&content, &after] {
        let state = request(&json!({"op": "history_snapshot_state", "content": here,
                                    "snapshot": snapshot}))
        .unwrap();
        assert_eq!(state["state"], "same", "{here}");
    }
}

#[test]
fn another_history_here_differs_and_a_bad_snapshot_is_refused() {
    let snapshot = snapshot_of(&history(2));
    // Saved on this computer, and gone on since: the same.
    let here = history(2)
        + &lines(&[
            json!({"role": "user", "text": "and a hole", "agent": "claude",
                          "session": "s-new"}),
        ]);
    let state = request(&json!({"op": "history_snapshot_state", "content": here,
                                "snapshot": snapshot}))
    .unwrap();
    assert_eq!(state["state"], "same");
    // Another conversation here (or only an earlier one): asked first.
    for here in [
        lines(&[json!({"role": "user", "text": "a plate", "agent": "claude"})]),
        lines(&[
            json!({"role": "user", "text": "message 0", "agent": "claude"}),
            json!({"role": "notice", "event": "new_conversation"}),
        ]),
    ] {
        let state = request(&json!({"op": "history_snapshot_state", "content": here,
                                    "snapshot": snapshot}))
        .unwrap();
        assert_eq!(state["state"], "differs", "{here}");
    }
    let newer = json!({"format": "mitcad-conversation", "version": 7, "entries": []});
    let state = request(&json!({"op": "history_snapshot_state", "content": "",
                                "snapshot": newer}))
    .unwrap();
    assert_eq!(state["state"], "invalid");
    assert!(request(&json!({"op": "history_restore", "snapshot": newer, "notice": {}})).is_err());
    // Sessions and unknown fields in a hand-made snapshot never come back.
    let made = json!({"format": "mitcad-conversation", "version": 1, "entries": [
        {"v": 1, "role": "user", "text": "hi", "agent": "claude", "session": "s-1", "secret": "x"},
        {"v": 1, "role": "notice", "event": "new_session", "text": "copy"},
        {"v": 1, "role": "robot", "text": "?"}]});
    let restored = request(&json!({"op": "history_restore", "snapshot": made,
                                   "notice": {"text": "Restored."}}))
    .unwrap();
    assert_eq!(restored["entries"], 1);
    let content = restored["content"].as_str().unwrap();
    assert!(!content.contains("s-1") && !content.contains("secret") && !content.contains("robot"));
}

#[test]
fn the_snapshot_is_what_the_design_file_keeps() {
    // The chat logic does not depend on the model: its envelope is the
    // model's, which keeps it in the design file and reads it back.
    use super::history::{SNAPSHOT_FORMAT, SNAPSHOT_MAX_BYTES, SNAPSHOT_VERSION};
    use mitcad_model::file::conversation;
    assert_eq!(SNAPSHOT_FORMAT, conversation::FORMAT);
    assert_eq!(SNAPSHOT_VERSION, conversation::VERSION);
    assert_eq!(SNAPSHOT_MAX_BYTES, conversation::MAX_BYTES);
    let snapshot = snapshot_of(&history(2));
    assert!(conversation::check(&snapshot).is_ok());
    let text = format!(
        "{{\n  \"format\": \"mitcad\",\n  \"version\": 2,\n  \"conversation\": {snapshot}\n}}\n"
    );
    assert_eq!(conversation::conversation_of(&text), Some(snapshot));
    // The design file's text is read by the bridge, not by this logic.
    assert!(request(&json!({"op": "design_conversation", "content": text})).is_err());
    assert_eq!(
        conversation::conversation_of("{\"format\": \"mitcad\", \"version\": 2}"),
        None::<Value>
    );
}

#[test]
fn legacy_conversations_can_be_reopened_without_duplicating_or_leaking_context() {
    let line = |entry| {
        request(&json!({"op": "history_entry", "entry": entry})).unwrap()["line"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mut log = [
        line(json!({"role": "user", "time": "2026-10-29T10:00:00Z", "text": "first chat",
                    "agent": "claude", "session": "old"})),
        line(json!({"role": "assistant", "text": "first answer", "agent": "claude", "session": "old"})),
        line(json!({"role": "notice", "event": "new_conversation"})),
        line(json!({"role": "user", "text": "second chat", "agent": "codex", "session": "other"})),
        line(json!({"role": "notice", "event": "new_session"})),
        line(json!({"role": "notice", "event": "new_conversation"})),
        line(json!({"role": "notice", "event": "new_conversation"})),
    ].concat();
    let earlier = |content: &str| {
        request(&json!({"op": "history_earlier", "content": content})).unwrap()["conversations"]
            .as_array()
            .unwrap()
            .clone()
    };
    let select = |content: &str, id: &str| {
        request(&json!({
            "op": "history_select", "content": content, "id": id, "migration": "migration"
        }))
        .unwrap()["content"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let choices = earlier(&log);
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[1]["first"], "2026-10-29T10:00:00Z");
    assert_eq!(choices[1]["user_count"], 1);
    assert_eq!(choices[1]["assistant_count"], 1);
    log = select(&log, choices[1]["id"].as_str().unwrap());
    let read = request(&json!({"op": "history_read", "content": log})).unwrap();
    assert_eq!(read["resume_session"], "");
    let handoff = request(&json!({"op": "history_handoff", "content": log})).unwrap();
    let handoff = handoff["text"].as_str().unwrap();
    assert!(handoff.contains("first chat"));
    assert!(!handoff.contains("second chat"));
    log += &line(json!({"role": "user", "text": "new in the reopened chat",
                        "agent": "codex", "session": "reopened"}));
    let choices = earlier(&log);
    assert_eq!(choices.len(), 1);
    log = select(&log, choices[0]["id"].as_str().unwrap());
    let choices = earlier(&log);
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0]["id"], "migration-0");
    assert_eq!(choices[0]["user_count"], 2);
    log = select(&log, "migration-0");
    let read = request(&json!({"op": "history_read", "content": log})).unwrap();
    assert!(
        read["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["text"] == "new in the reopened chat")
    );
    assert_eq!(read["resume_session"], "");
    assert!(
        request(
            &json!({"op": "history_select", "content": log, "id": "missing", "migration": "x"})
        )
        .is_err()
    );
}

#[test]
fn resume_candidate_requires_the_latest_messages_in_the_selected_chat() {
    let content = [
        json!({"role": "user", "text": "initial", "agent": "claude", "session": "first"}),
        json!({"role": "assistant", "text": "continued", "agent": "codex", "session": "second"}),
        json!({"role": "notice", "text": "older session state", "agent": "claude", "session": "first"}),
    ].iter().map(|entry| request(&json!({"op": "history_entry", "entry": entry}))
        .unwrap()["line"].as_str().unwrap().to_owned()).collect::<String>();
    let read = request(&json!({"op": "history_read", "content": content})).unwrap();
    assert_eq!(read["resume_agent"], "codex");
    assert_eq!(read["resume_session"], "second");
}
