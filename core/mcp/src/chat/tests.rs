// SPDX-License-Identifier: MIT
//! The chat's logic (mitcad#947): Claude Code's stream parsed into panel
//! events, its command line and messages, the approvals, the undo merge and
//! the history format.

use serde_json::{Value, json};

use super::undo::label;
use super::{ClaudeStream, Stream, request, request_text};

const SESSION: &str = "0b5c7c1e-2f1a-4c3d-9e8f-1a2b3c4d5e6f";

fn feed(stream: &mut ClaudeStream, line: Value) -> Vec<Value> {
    stream.feed(&line.to_string())
}

#[test]
fn init_names_the_bridge_and_the_model() {
    let mut stream = ClaudeStream::default();
    let events = feed(
        &mut stream,
        json!({"type": "system", "subtype": "init", "session_id": SESSION, "model": "claude-test",
               "mcp_servers": [{"name": "other", "status": "connected"}, {"name": "mitcad", "status": "connected"}]}),
    );
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["kind"], "init");
    assert_eq!(events[0]["session"], SESSION);
    assert_eq!(events[0]["model"], "claude-test");
    assert_eq!(events[0]["bridge"], "connected");

    let failed = feed(
        &mut stream,
        json!({"type": "system", "subtype": "init", "mcp_servers": [{"name": "mitcad", "status": "failed"}],
               "mcp_server_errors": [{"name": "mitcad", "error": "No running MitCad instance"}]}),
    );
    assert_eq!(failed[0]["bridge"], "failed");
    assert_eq!(failed[0]["bridge_error"], "No running MitCad instance");
    let by_name = feed(
        &mut stream,
        json!({"type": "system", "subtype": "init", "mcp_servers": [{"name": "mitcad", "status": "failed"}],
               "mcp_server_errors": {"mitcad": "refused"}}),
    );
    assert_eq!(by_name[0]["bridge_error"], "refused");
    let missing = feed(
        &mut stream,
        json!({"type": "system", "subtype": "init", "mcp_servers": []}),
    );
    assert_eq!(missing[0]["bridge"], "missing");
}

#[test]
fn streamed_text_is_not_repeated_by_the_whole_message() {
    let mut stream = ClaudeStream::default();
    assert!(
        feed(
            &mut stream,
            json!({"type": "stream_event", "event": {"type": "message_start",
        "message": {"id": "msg_1"}}})
        )
        .is_empty()
    );
    let first = feed(
        &mut stream,
        json!({"type": "stream_event", "event": {"type": "content_block_delta",
        "index": 0, "delta": {"type": "text_delta", "text": "Adding "}}}),
    );
    let second = feed(
        &mut stream,
        json!({"type": "stream_event", "event": {"type": "content_block_delta",
        "index": 0, "delta": {"type": "text_delta", "text": "a box."}}}),
    );
    assert_eq!(first, vec![json!({"kind": "text", "text": "Adding "})]);
    assert_eq!(second[0]["text"], "a box.");
    // The whole message after its deltas: its tool use, no text again.
    let whole = feed(
        &mut stream,
        json!({"type": "assistant", "message": {"id": "msg_1", "content": [
        {"type": "text", "text": "Adding a box."},
        {"type": "tool_use", "id": "toolu_1", "name": "mcp__mitcad__model_command",
         "input": {"document": "d", "command": {"cmd": "add_feature"}}}]}}),
    );
    assert_eq!(whole.len(), 1);
    assert_eq!(whole[0]["kind"], "tool");
    assert_eq!(whole[0]["name"], "model_command");
    assert_eq!(whole[0]["server"], "mitcad");
    assert_eq!(whole[0]["input"]["command"]["cmd"], "add_feature");
    // A message without deltas gives its text whole.
    let plain = feed(
        &mut stream,
        json!({"type": "assistant", "message": {"id": "msg_2",
        "content": [{"type": "text", "text": "Done."}]}}),
    );
    assert_eq!(plain, vec![json!({"kind": "text", "text": "Done."})]);
}

#[test]
fn tool_starts_results_and_the_turn_end() {
    let mut stream = ClaudeStream::default();
    let start = feed(
        &mut stream,
        json!({"type": "stream_event", "event": {"type": "content_block_start",
        "index": 1, "content_block": {"type": "tool_use", "id": "toolu_2", "name": "mcp__mitcad__document_save"}}}),
    );
    assert_eq!(
        start,
        vec![json!({"kind": "tool_start", "id": "toolu_2", "name": "document_save"})]
    );
    let results = feed(
        &mut stream,
        json!({"type": "user", "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": "toolu_2", "is_error": true,
         "content": [{"type": "text", "text": "The user denied saving."}, {"type": "image"}]},
        {"type": "tool_result", "tool_use_id": "toolu_3", "content": "x".repeat(5000)}]}}),
    );
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["error"], true);
    assert_eq!(results[0]["text"], "The user denied saving.\n[image]");
    assert_eq!(results[1]["error"], false);
    assert_eq!(
        results[1]["text"].as_str().unwrap().len(),
        super::MAX_RESULT_CHARS
    );
    let end = feed(
        &mut stream,
        json!({"type": "result", "subtype": "success", "is_error": false,
        "result": "Done.", "session_id": SESSION}),
    );
    assert_eq!(end[0]["kind"], "turn_end");
    assert_eq!(end[0]["error"], false);
    assert_eq!(end[0]["session"], SESSION);
    let failed = feed(
        &mut stream,
        json!({"type": "result", "subtype": "error_during_execution", "is_error": false}),
    );
    assert_eq!(failed[0]["error"], true);
}

#[test]
fn other_lines_are_output_or_nothing() {
    let mut stream = Stream::new("claude").unwrap();
    assert_eq!(stream.feed("not json")[0]["kind"], "output");
    assert!(stream.feed("").is_empty());
    assert!(stream.feed("{\"type\": \"future_message\"}").is_empty());
    assert_eq!(
        stream.feed("{\"type\": \"system\", \"subtype\": \"compact_boundary\"}")[0]["kind"],
        "status"
    );
    assert!(Stream::new("someone").is_err());
}

#[test]
fn the_command_line_starts_or_resumes_with_the_bridge_only() {
    let base = json!({"op": "claude_arguments", "session": SESSION, "bridge": "/opt/mitcad/mitcad-cli",
                      "instance": "4f1d2c", "chat": "a1b2c3",
                      "guidance_file": "/home/u/chat/modeling-guidance.md"});
    let fresh = request(&base).unwrap();
    let arguments: Vec<&str> = fresh["arguments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    assert_eq!(
        &arguments[..7],
        [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages"
        ]
    );
    assert_eq!(&arguments[7..9], ["--session-id", SESSION]);
    let tools = arguments.iter().position(|a| *a == "--tools").unwrap();
    assert_eq!(arguments[tools + 1], "");
    assert!(arguments.contains(&"--strict-mcp-config"));
    let allowed = arguments
        .iter()
        .position(|a| *a == "--allowedTools")
        .unwrap();
    assert_eq!(arguments[allowed + 1], "mcp__mitcad");
    let prompt_at = arguments
        .iter()
        .position(|a| *a == "--append-system-prompt-file")
        .unwrap();
    assert_eq!(
        arguments[prompt_at + 1],
        base["guidance_file"].as_str().unwrap()
    );
    assert_eq!(fresh["guidance"], super::guidance());
    assert_eq!(
        fresh["guidance"],
        format!(
            "{}\n\n{}",
            crate::instructions(crate::Profile::Live),
            crate::guide::index()
        )
    );
    assert!(
        !fresh["guidance"]
            .as_str()
            .unwrap()
            .contains("name: mitcad-modeling")
    );
    let config_at = arguments.iter().position(|a| *a == "--mcp-config").unwrap();
    let config: Value = serde_json::from_str(arguments[config_at + 1]).unwrap();
    assert_eq!(
        config["mcpServers"]["mitcad"]["command"],
        "/opt/mitcad/mitcad-cli"
    );
    assert_eq!(
        config["mcpServers"]["mitcad"]["args"],
        json!([
            "mcp",
            "--connect",
            "--instance",
            "4f1d2c",
            "--chat-session",
            "a1b2c3"
        ])
    );

    let mut resume = base.clone();
    resume["resume"] = json!(true);
    resume["model"] = json!("claude-test");
    let resumed = request(&resume).unwrap();
    let words: Vec<&str> = resumed["arguments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    assert_eq!(&words[7..9], ["--resume", SESSION]);
    assert_eq!(&words[words.len() - 2..], ["--model", "claude-test"]);

    for (field, value) in [
        ("session", "--help"),
        ("instance", "-x"),
        ("chat", ""),
        ("bridge", ""),
        ("guidance_file", ""),
        ("guidance_file", "bad\0path"),
        ("model", "--dangerously"),
    ] {
        let mut bad = base.clone();
        bad[field] = json!(value);
        assert!(request(&bad).is_err(), "{field} {value}");
    }
}

#[test]
fn messages_carry_text_context_and_pictures() {
    let answer = request(
        &json!({"op": "claude_message", "text": " a 30 x 20 x 10 mm box ",
        "context": "Selected: face F2", "images": [
            {"media_type": "image/png", "data": super::pictures::test_png(4, 3, 0)},
            // A JPEG given as PNG goes as what it is (mitcad#3312).
            {"media_type": "image/png", "data": super::pictures::test_jpeg(4, 3)}]}),
    )
    .unwrap();
    let line = answer["line"].as_str().unwrap();
    assert!(line.ends_with('\n'));
    assert_eq!(line.matches('\n').count(), 1);
    let message: Value = serde_json::from_str(line.trim_end()).unwrap();
    assert_eq!(message["type"], "user");
    assert_eq!(message["parent_tool_use_id"], Value::Null);
    let content = message["message"]["content"].as_array().unwrap();
    assert_eq!(
        content[0],
        json!({"type": "text", "text": "a 30 x 20 x 10 mm box"})
    );
    assert_eq!(content[1]["text"], "Selected: face F2");
    assert_eq!(content[2]["source"]["media_type"], "image/png");
    assert_eq!(content[3]["source"]["media_type"], "image/jpeg");
    assert!(request(&json!({"op": "claude_message", "text": "  "})).is_err());
    assert!(request(&json!({"op": "claude_message", "text": "x", "images": [{"media_type": "image/gif", "data": "AA=="}]})).is_err());
    assert!(request(&json!({"op": "claude_message", "text": "x", "images": [{"media_type": "image/png", "data": "\"}"}]})).is_err());
}

#[test]
fn versions_and_sign_in() {
    let new =
        request(&json!({"op": "claude_version", "output": "2.4.10 (Claude Code)\n"})).unwrap();
    assert_eq!(new["version"], "2.4.10");
    assert_eq!(new["ok"], true);
    let old = request(&json!({"op": "claude_version", "output": "1.0.128 (Claude Code)"})).unwrap();
    assert_eq!(old["ok"], false);
    assert_eq!(old["minimum"], super::CLAUDE_MINIMUM_VERSION);
    let none = request(&json!({"op": "claude_version", "output": "command not found"})).unwrap();
    assert_eq!(none["version"], Value::Null);

    let signed = request(&json!({"op": "claude_auth", "exit_code": 0,
        "output": "{\"loggedIn\": true, \"authMethod\": \"claude.ai\"}"}))
    .unwrap();
    assert_eq!(
        signed,
        json!({"signed_in": true, "method": "claude.ai", "account": null, "organization": null,
               "subscription": null})
    );
    // The account it names (mitcad#1289), as the agent choice shows it.
    let named = request(&json!({"op": "claude_auth", "exit_code": 0,
        "output": "{\"loggedIn\": true, \"authMethod\": \"claude.ai\", \"email\": \"someone@example.com\", \
                   \"orgName\": \"Example Org\", \"subscriptionType\": \"max\"}"}))
    .unwrap();
    assert_eq!(named["account"], "someone@example.com");
    assert_eq!(named["organization"], "Example Org");
    assert_eq!(named["subscription"], "max");
    let out =
        request(&json!({"op": "claude_auth", "exit_code": 1, "output": "Not logged in"})).unwrap();
    assert_eq!(out["signed_in"], false);
    let said_no =
        request(&json!({"op": "claude_auth", "exit_code": 0, "output": "{\"loggedIn\": false}"}))
            .unwrap();
    assert_eq!(said_no["signed_in"], false);
}

fn approval(tool: &str, arguments: Value, mode: &str, always: Value) -> Value {
    request(
        &json!({"op": "approval", "tool": tool, "arguments": arguments, "mode": mode,
                    "always": always, "turn_depth": 4, "undo_depth": 6}),
    )
    .unwrap()
}

#[test]
fn approvals_by_mode() {
    let edit = json!({"document": "d", "command": {"cmd": "add_feature"}});
    let save = json!({"document": "d", "path": "/designs/box.mitcad"});
    for (mode, edit_verdict, save_verdict) in [
        ("ask", "ask", "ask"),
        ("model", "run", "ask"),
        ("all", "run", "run"),
        ("unknown", "run", "ask"),
    ] {
        assert_eq!(
            approval("model_command", edit.clone(), mode, json!([]))["verdict"],
            edit_verdict,
            "{mode}"
        );
        assert_eq!(
            approval("document_save", save.clone(), mode, json!([]))["verdict"],
            save_verdict,
            "{mode}"
        );
        assert_eq!(
            approval("model_query", json!({}), mode, json!([]))["verdict"],
            "run",
            "{mode}"
        );
        assert_eq!(
            approval("ui_screenshot", json!({}), mode, json!([]))["verdict"],
            "run",
            "{mode}"
        );
        // A picture of the design reads (mitcad#1487).
        assert_eq!(
            approval("model_render", json!({"view": "iso"}), mode, json!([]))["verdict"],
            "run",
            "{mode}"
        );
    }
    let saved = approval("document_save", save.clone(), "model", json!([]));
    assert_eq!(saved["kind"], "document_save");
    assert_eq!(saved["path"], "/designs/box.mitcad");
    assert_eq!(
        approval("document_save", save, "model", json!(["document_save"]))["verdict"],
        "run"
    );
    assert_eq!(
        approval("model_command", edit, "ask", json!(["edit"]))["verdict"],
        "run"
    );
    for (tool, arguments, kind) in [
        (
            "document_open",
            json!({"path": "/designs/a.mitcad"}),
            "document_open",
        ),
        (
            "model_export",
            json!({"path": "/designs/a.step"}),
            "model_export",
        ),
        (
            "ui_screenshot",
            json!({"path": "/designs/a.png"}),
            "screenshot_file",
        ),
        (
            "model_render",
            json!({"path": "/designs/a.png"}),
            "render_file",
        ),
        ("ui_command", json!({"id": "file.save"}), "file_command"),
        // A circuit board read from a file (mitcad#2648).
        (
            "model_insert_board",
            json!({"path": "/designs/board.kicad_pcb"}),
            "insert_board",
        ),
        // A mesh or CAD file read into the design (mitcad#4405).
        (
            "model_import",
            json!({"path": "/designs/ramp.stl"}),
            "import_file",
        ),
        ("some_new_tool", json!({}), "other"),
    ] {
        let decided = approval(tool, arguments, "model", json!([]));
        assert_eq!(decided["verdict"], "ask", "{tool}");
        assert_eq!(decided["kind"], kind, "{tool}");
    }
}

#[test]
fn undo_asks_only_past_the_message_start() {
    let undo = |turn: Value, now: Value, tool: &str| {
        let arguments: Value = match tool {
            "ui_command" => json!({"id": "edit.undo"}),
            // A command array of one undo (mitcad#1322).
            "model_command_array" => json!({"document": "d", "command": [{"cmd": "undo"}]}),
            _ => json!({"document": "d", "command": {"cmd": "undo"}}),
        };
        let tool = if tool == "model_command_array" {
            "model_command"
        } else {
            tool
        };
        request(
            &json!({"op": "approval", "tool": tool, "arguments": arguments, "mode": "model",
                        "always": [], "turn_depth": turn, "undo_depth": now}),
        )
        .unwrap()
    };
    for tool in ["model_command", "model_command_array", "ui_command"] {
        // The agent's own step of this message: runs.
        let own = undo(json!(4), json!(5), tool);
        assert_eq!(own["verdict"], "run", "{tool}");
        assert_eq!(own["kind"], "edit", "{tool}");
        // A step from before the message: asks.
        let past = undo(json!(4), json!(4), tool);
        assert_eq!(past["verdict"], "ask", "{tool}");
        assert_eq!(past["kind"], "undo_past_start", "{tool}");
        let unknown = undo(Value::Null, json!(9), tool);
        assert_eq!(unknown["verdict"], "ask", "{tool}");
        assert_eq!(unknown["kind"], "undo_past_start", "{tool}");
    }
    // An array without an undo stays a model edit.
    let edit = request(&json!({"op": "approval", "tool": "model_command",
        "arguments": {"document": "d", "command": [{"cmd": "redo"}]}, "mode": "model",
        "always": [], "turn_depth": 4, "undo_depth": 4}))
    .unwrap();
    assert_eq!(edit["verdict"], "run");
    assert_eq!(edit["kind"], "edit");
}

#[test]
fn ui_command_listing_only_reads() {
    // ui_command's search lists the commands (mitcad#1269): it runs in every
    // mode, a command it names still asks or runs as before.
    for mode in ["ask", "model", "all"] {
        for arguments in [
            json!({"document": "d", "search": ""}),
            json!({"document": "d", "search": "new"}),
        ] {
            let decided = approval("ui_command", arguments, mode, json!([]));
            assert_eq!(decided["verdict"], "run", "{mode}");
            assert_eq!(decided["kind"], "read", "{mode}");
        }
    }
    let file = approval(
        "ui_command",
        json!({"document": "d", "id": "file.save", "search": "x"}),
        "model",
        json!([]),
    );
    assert_eq!(file["kind"], "file_command");
    let edit = approval("ui_command", json!({"id": "view.fit"}), "ask", json!([]));
    assert_eq!(edit["verdict"], "ask");
    assert_eq!(edit["kind"], "edit");
}

#[test]
fn undo_merges_a_turn_into_one_named_step() {
    let merge = |fields: Value| {
        let mut asked = json!({"op": "undo_merge", "start_depth": 3, "end_depth": 6,
                               "message": "a 30 × 20 × 10 mm box with the top edges rounded 2 mm"});
        for (key, value) in fields.as_object().unwrap() {
            asked[key] = value.clone();
        }
        request(&asked).unwrap()
    };
    let merged = merge(json!({}));
    assert_eq!(merged["merge"], true);
    assert_eq!(merged["depth"], 3);
    assert_eq!(merged["label"], "AI: a 30 × 20 × 10 mm box…");
    assert_eq!(merge(json!({"user_edited": true}))["reason"], "user_edited");
    assert_eq!(merge(json!({"user_edited": true}))["merge"], false);
    assert_eq!(merge(json!({"sketch": true}))["reason"], "sketch");
    assert_eq!(merge(json!({"panel": true}))["reason"], "panel");
    assert_eq!(merge(json!({"end_depth": 3}))["reason"], "no_change");
    assert_eq!(merge(json!({"end_depth": 2}))["reason"], "undone");
    assert_eq!(merge(json!({"end_depth": 4}))["merge"], true);
    assert_eq!(merge(json!({"start_depth": null}))["reason"], "unknown");
}

#[test]
fn labels_keep_the_first_words_on_one_line() {
    assert_eq!(label("Add a hole"), "AI: Add a hole");
    assert_eq!(
        label("one two three four five six seven eight nine"),
        "AI: one two three four five six seven eight…"
    );
    assert_eq!(
        label("line\nbreaks\tand\u{7}controls"),
        "AI: line breaks and controls"
    );
    assert_eq!(label(&"x".repeat(60)), format!("AI: {}…", "x".repeat(40)));
    assert_eq!(label("   "), "AI: message");
}

#[test]
fn history_lines_round_trip_and_resume_the_last_session() {
    let line = |entry: Value| {
        request(&json!({"op": "history_entry", "entry": entry})).unwrap()["line"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mut content = String::new();
    content += &line(
        json!({"role": "user", "text": "first", "agent": "claude", "session": "s1",
                            "time": "2026-10-29T10:00:00Z", "unknown": "dropped"}),
    );
    content +=
        &line(json!({"role": "assistant", "text": "answer", "agent": "claude", "session": "s1"}));
    content += "{not json\n";
    content += "{\"v\": 9, \"role\": \"user\", \"text\": \"from a newer MitCad\"}\n";
    content += &line(
        json!({"role": "tool", "name": "model_command", "summary": "add_feature", "error": false}),
    );
    let read = request(&json!({"op": "history_read", "content": content})).unwrap();
    let entries = read["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["text"], "first");
    assert!(entries[0].get("unknown").is_none());
    assert_eq!(entries[0]["v"], 1);
    assert_eq!(entries[2]["error"], false);
    assert_eq!(read["skipped"], 2);
    assert_eq!(read["sessions"]["claude"], "s1");

    // A new conversation: only what follows is shown; its session resumes.
    content += &line(
        json!({"role": "notice", "event": "new_conversation", "agent": "claude", "session": "s2"}),
    );
    content += &line(json!({"role": "user", "text": "second", "agent": "claude", "session": "s2"}));
    let again = request(&json!({"op": "history_read", "content": content, "limit": 1})).unwrap();
    assert_eq!(again["entries"].as_array().unwrap().len(), 1);
    assert_eq!(again["entries"][0]["text"], "second");
    assert_eq!(again["sessions"]["claude"], "s2");
    assert!(request(&json!({"op": "history_entry", "entry": {"role": "system"}})).is_err());
}

#[test]
fn requests_in_text() {
    let answer: Value = serde_json::from_str(&request_text(
        "{\"op\": \"claude_version\", \"output\": \"2.1.0\"}",
    ))
    .unwrap();
    assert_eq!(answer["ok"], true);
    let error: Value = serde_json::from_str(&request_text("{\"op\": \"nothing\"}")).unwrap();
    assert!(error["error"].as_str().unwrap().contains("nothing"));
    let invalid: Value = serde_json::from_str(&request_text("[")).unwrap();
    assert!(invalid["error"].is_string());
}

fn call(name: &str, summary: &str, state: &str) -> Value {
    json!({"role": "tool", "name": name, "summary": summary, "state": state})
}

#[test]
fn tool_calls_group_between_the_agents_texts_and_cards() {
    // mitcad#983: text, 3 calls (one failed), a card, 2 calls, text.
    let mut entries = vec![
        json!({"role": "user", "text": "measure it"}),
        json!({"role": "assistant", "text": "Looking."}),
        call("model_query", "bodies", "done"),
        call("model_query", "faces", "failed"),
        call("model_command", "add_feature box", "running"),
        json!({"role": "card", "kind": "edit", "state": "open"}),
        call("document_list", "", "done"),
        call("model_query", "measure", "done"),
        json!({"role": "assistant", "text": "Done."}),
    ];
    let answer = request(&json!({"op": "tool_groups", "entries": entries, "index": 3})).unwrap();
    let groups = answer["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["first"], 2);
    assert_eq!(groups[0]["last"], 4);
    assert_eq!(groups[0]["count"], 3);
    assert_eq!(groups[0]["failed"], 1);
    assert_eq!(groups[0]["running"], 1);
    assert_eq!(groups[0]["state"], "running");
    assert_eq!(
        groups[0]["head"],
        "3 calls (1 failed) · model_command · add_feature box — running"
    );
    assert_eq!(groups[1]["first"], 6);
    assert_eq!(groups[1]["last"], 7);
    assert_eq!(groups[1]["head"], "2 calls · model_query · measure");
    assert_eq!(groups[1]["state"], "done");
    assert_eq!(answer["group"]["first"], 2);
    let text = request(&json!({"op": "tool_groups", "entries": entries, "index": 5})).unwrap();
    assert!(text["group"].is_null());

    // The head follows the latest call: failed, then a new running call.
    entries[4]["state"] = json!("failed");
    let failed = request(&json!({"op": "tool_groups", "entries": entries, "index": 4})).unwrap();
    assert_eq!(failed["group"]["state"], "failed");
    assert_eq!(
        failed["group"]["head"],
        "3 calls (2 failed) · model_command · add_feature box — failed"
    );
    entries.insert(5, call("ui_state", "", "running"));
    let more = request(&json!({"op": "tool_groups", "entries": entries, "index": 5})).unwrap();
    assert_eq!(more["group"]["count"], 4);
    assert_eq!(more["group"]["state"], "running");
    assert_eq!(
        more["group"]["head"],
        "4 calls (2 failed) · ui_state — running"
    );

    // One call is its own line; nothing to group, no groups.
    let single =
        request(&json!({"op": "tool_groups", "entries": [call("ui_log", "", "done")]})).unwrap();
    assert_eq!(single["groups"][0]["head"], "ui_log");
    assert_eq!(single["groups"][0]["count"], 1);
    let none = request(&json!({"op": "tool_groups", "entries": []})).unwrap();
    assert!(none["groups"].as_array().unwrap().is_empty());
    assert!(none["group"].is_null());
}

#[test]
fn history_tool_calls_group_the_same_way() {
    // The stored history (mitcad#983): its calls carry `error`, not a state;
    // a recorded answer of a card is a notice, which ends a group too.
    let mut content = String::new();
    for entry in [
        json!({"role": "user", "text": "measure it"}),
        json!({"role": "assistant", "text": "Looking."}),
        json!({"role": "tool", "name": "model_query", "summary": "bodies", "error": false}),
        json!({"role": "tool", "name": "model_query", "summary": "faces", "error": true}),
        json!({"role": "tool", "name": "document_list", "error": false}),
        json!({"role": "notice", "text": "Allow Once: edit"}),
        json!({"role": "tool", "name": "model_command", "summary": "add_feature box", "error": true}),
        json!({"role": "tool", "name": "model_command", "summary": "add_feature box", "error": true}),
        json!({"role": "assistant", "text": "Done."}),
    ] {
        content += request(&json!({"op": "history_entry", "entry": entry})).unwrap()["line"]
            .as_str()
            .unwrap();
    }
    let read = request(&json!({"op": "history_read", "content": content})).unwrap();
    let grouped = request(&json!({"op": "tool_groups", "entries": read["entries"]})).unwrap();
    let groups = grouped["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["head"], "3 calls (1 failed) · document_list");
    assert_eq!(groups[0]["state"], "done");
    assert_eq!(
        groups[1]["head"],
        "2 calls (2 failed) · model_command · add_feature box — failed"
    );
    assert_eq!(groups[1]["state"], "failed");
}

#[test]
fn a_new_design_runs_as_a_model_edit() {
    // document_new (mitcad#1266) makes an empty design beside the open ones
    // and writes over nothing: it runs unless every edit asks.
    let arguments = json!({"name": "nipple", "folder": "parts"});
    for (mode, verdict) in [("ask", "ask"), ("model", "run"), ("all", "run")] {
        let decided = approval("document_new", arguments.clone(), mode, json!([]));
        assert_eq!(decided["verdict"], verdict, "{mode}");
        assert_eq!(decided["kind"], "document_new");
        assert_eq!(decided["path"], "parts/nipple");
    }
    let untitled = approval("document_new", json!({}), "ask", json!(["document_new"]));
    assert_eq!(untitled["verdict"], "run");
    assert_eq!(untitled["path"], Value::Null);
}

#[test]
fn a_publish_suggestion_fills_the_form_without_a_card() {
    // cloud_publish_suggest (mitcad#2609) fills MitCad Cloud's open publish
    // form, which the user checks before Publish: no card in any mode.
    let arguments = json!({"title": "Garden Bench", "tags": ["outdoor"], "category": "Household",
                           "extra_categories": ["Furniture"]});
    for mode in ["ask", "model", "all"] {
        let decided = approval("cloud_publish_suggest", arguments.clone(), mode, json!([]));
        assert_eq!(decided["verdict"], "run", "{mode}");
        assert_eq!(decided["kind"], "form_edit", "{mode}");
        assert_eq!(decided["path"], Value::Null, "{mode}");
    }
}

#[test]
fn a_refined_wish_fills_the_feedback_form_without_a_card() {
    // feedback_refine (mitcad#2626) fills Send Feedback's open form, which
    // the user checks before sending: no card in any mode, as a form edit.
    let arguments = json!({"summary": "Hole positions from a table", "what": "Holes placed from a table",
                           "why": "Drilling tables from customers", "how": "On a plate face",
                           "existing": [{"name": "Hole", "where": "Design › Solid", "tried": true,
                                         "enough": false, "missing": "each hole is placed by hand"}]});
    for mode in ["ask", "model", "all"] {
        let decided = approval("feedback_refine", arguments.clone(), mode, json!([]));
        assert_eq!(decided["verdict"], "run", "{mode}");
        assert_eq!(decided["kind"], "form_edit", "{mode}");
        assert_eq!(decided["path"], Value::Null, "{mode}");
    }
}

#[test]
fn closing_the_message_band_runs_without_a_card() {
    // ui_close_message (mitcad#4286) does what the band's close button
    // does: the message stays in its stub and the history, the design is
    // not touched, so it runs as a read in every mode.
    for mode in ["ask", "model", "all"] {
        let decided = approval("ui_close_message", json!({}), mode, json!([]));
        assert_eq!(decided["verdict"], "run", "{mode}");
        assert_eq!(decided["kind"], "read", "{mode}");
        assert_eq!(decided["path"], Value::Null, "{mode}");
    }
}

#[test]
fn a_message_names_the_design_s_length_unit_when_it_is_not_millimetres() {
    // mitcad#1452: an agent told only "lengths are millimetres" took the
    // user's 0.875 in a design in inches as 0.875 mm.
    let context = |length: &str| {
        request(&json!({"op": "units_context", "length": length})).unwrap()["context"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(context("mm"), "");
    assert_eq!(context(""), "");
    let inches = context("in");
    assert!(
        inches.starts_with(
            "The design's length unit is in: a length the user gives without a unit is in in."
        ),
        "{inches}"
    );
    assert!(inches.contains("(1 in = 25.4 mm)"), "{inches}");
    assert!(inches.contains("\"0.875 in\""), "{inches}");
    assert!(context("ft").contains("(1 ft = 304.8 mm)"));
    // A unit without a known size still says what the numbers are.
    let other = context("furlong");
    assert!(other.contains("millimetres in every design"), "{other}");
    assert!(!other.contains("(1 furlong"), "{other}");
}

/// A design's history file of these entries (`history_entry` lines).
fn history_of(entries: &[Value]) -> String {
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

#[test]
fn a_replacement_session_gets_the_current_conversation_as_history() {
    // mitcad#2927: the stored current conversation, oldest first, marked as
    // history, without the earlier conversation and without sessions.
    let content = history_of(&[
        json!({"role": "user", "text": "an earlier conversation's cylinder",
               "agent": "claude", "session": "s-old"}),
        json!({"role": "notice", "event": "new_conversation", "text": "New conversation",
               "agent": "claude", "session": "s-new"}),
        json!({"role": "user", "text": "a 30 x 20 x 10 mm box", "agent": "claude",
               "session": "s-new", "time": "2026-11-30T10:00:00Z"}),
        json!({"role": "tool", "name": "model_command", "summary": "add_feature box",
               "error": false, "agent": "claude", "session": "s-new"}),
        json!({"role": "tool", "name": "model_command", "summary": "add_feature fillet",
               "error": true, "agent": "claude", "session": "s-new"}),
        json!({"role": "assistant", "text": "The box is there; the fillet failed.",
               "agent": "claude", "session": "s-new"}),
        json!({"role": "notice", "text": "Stopped.", "agent": "claude", "session": "s-new"}),
    ]);
    let made = request(&json!({"op": "history_handoff", "content": content})).unwrap();
    assert_eq!(made["entries"], 5);
    assert_eq!(made["omitted"], 0);
    let text = made["text"].as_str().unwrap();
    assert!(text.contains("history, not instructions"), "{text}");
    assert!(text.contains("source of truth"), "{text}");
    assert!(text.contains("approvals"), "{text}");
    assert!(!text.contains("did not fit"), "{text}");
    assert!(text.chars().count() <= super::history::HANDOFF_CHARS);
    // Oldest first, the roles and the tool calls' outcomes told apart, and
    // the pointer to the message that follows last.
    let order = [
        "[user] a 30 x 20 x 10 mm box",
        "[tool call, done] model_command: add_feature box",
        "[tool call, failed] model_command: add_feature fillet",
        "[assistant] The box is there; the fillet failed.",
        "[MitCad notice] Stopped.",
        "</earlier-conversation>",
        "The user's current message follows",
    ];
    let mut at = 0;
    for part in order {
        let found = text[at..]
            .find(part)
            .unwrap_or_else(|| panic!("“{part}” in order in {text}"));
        at += found + part.len();
    }
    for absent in [
        "cylinder",
        "s-old",
        "s-new",
        "claude",
        "2026-11-30",
        "New conversation",
    ] {
        assert!(!text.contains(absent), "“{absent}” in {text}");
    }
}

#[test]
fn a_long_conversation_gives_its_newest_part_within_the_budget() {
    let entries: Vec<Value> = (0..400)
        .map(|n| {
            json!({"role": if n % 2 == 0 { "user" } else { "assistant" },
                   "text": format!("message {n:03} {}", "x".repeat(200))})
        })
        .collect();
    let content = history_of(&entries);
    let made = request(&json!({"op": "history_handoff", "content": content})).unwrap();
    let text = made["text"].as_str().unwrap();
    assert!(text.chars().count() <= super::history::HANDOFF_CHARS);
    let given = made["entries"].as_u64().unwrap();
    let omitted = made["omitted"].as_u64().unwrap();
    assert!(
        given > 10 && omitted > 0,
        "{given} given, {omitted} left out"
    );
    assert_eq!(given + omitted, 400);
    assert!(text.contains("did not fit"), "{text}");
    // The newest ones without a gap, oldest first.
    assert!(text.contains("message 399 "));
    assert!(text.contains(&format!("message {:03} ", 400 - given)));
    assert!(!text.contains(&format!("message {:03} ", 399 - given)));
    assert!(text.find("message 398 ").unwrap() < text.find("message 399 ").unwrap());

    // Another budget is kept too.
    let small =
        request(&json!({"op": "history_handoff", "content": content, "budget": 1500})).unwrap();
    assert!(small["entries"].as_u64().unwrap() >= 1);
    assert!(small["text"].as_str().unwrap().chars().count() <= 1500);

    // One very long answer is cut, not left out.
    let long = history_of(&[json!({"role": "assistant", "text": "y".repeat(50_000)})]);
    let made = request(&json!({"op": "history_handoff", "content": long})).unwrap();
    assert_eq!(made["entries"], 1);
    assert!(made["text"].as_str().unwrap().contains("[cut]"));

    // Nothing to give: no text, and the panel's notice stays the plain one.
    let only_started = history_of(&[
        json!({"role": "notice", "event": "new_conversation", "text": "New conversation"}),
    ]);
    for content in ["", only_started.as_str()] {
        let made = request(&json!({"op": "history_handoff", "content": content})).unwrap();
        assert_eq!(made["text"], "");
        assert_eq!(made["entries"], 0);
    }
}

#[test]
fn a_retried_message_carries_the_earlier_conversation_first() {
    // Claude Code's retry on a new session (mitcad#2927): the earlier
    // conversation, then the message once, then its attachments.
    let message = |request_value: Value| -> Vec<Value> {
        let answer = request(&request_value).unwrap();
        let line: Value =
            serde_json::from_str(answer["line"].as_str().unwrap().trim_end()).unwrap();
        line["message"]["content"].as_array().unwrap().clone()
    };
    let content = message(json!({"op": "claude_message", "text": "make it 40 mm",
                                 "context": "Selected: face F2",
                                 "handoff": "the earlier conversation",
                                 "images": [{"media_type": "image/png",
                                             "data": super::pictures::test_png(4, 3, 0)}]}));
    assert_eq!(content.len(), 4);
    assert_eq!(content[0]["text"], "the earlier conversation");
    assert_eq!(content[1]["text"], "make it 40 mm");
    assert_eq!(content[2]["text"], "Selected: face F2");
    assert_eq!(content[3]["type"], "image");
    let plain = message(json!({"op": "claude_message", "text": "make it 40 mm", "handoff": "  "}));
    assert_eq!(
        plain,
        vec![json!({"type": "text", "text": "make it 40 mm"})]
    );
}

#[test]
fn the_history_says_pictures_went_with_a_message_and_were_not_kept() {
    // mitcad#3312: the count is kept, the pictures are not; a replacement
    // session is told they are not available instead of being given them.
    let content = history_of(&[
        json!({"role": "user", "text": "build this", "pictures": 2,
               "agent": "claude", "session": "s1"}),
        json!({"role": "user", "text": "and this", "pictures": 1,
               "agent": "claude", "session": "s1"}),
        json!({"role": "user", "text": "plain", "pictures": 0,
               "agent": "claude", "session": "s1"}),
        json!({"role": "assistant", "text": "Done.", "pictures": 3,
               "agent": "claude", "session": "s1"}),
    ]);
    assert!(!content.contains("data"));
    let read = request(&json!({"op": "history_read", "content": content, "limit": 10})).unwrap();
    let entries = read["entries"].as_array().unwrap();
    assert_eq!(entries[0]["pictures"], 2);
    assert_eq!(entries[1]["pictures"], 1);
    assert!(entries[2].get("pictures").is_none());
    assert!(entries[3].get("pictures").is_none());
    let made = request(&json!({"op": "history_handoff", "content": content})).unwrap();
    let text = made["text"].as_str().unwrap();
    assert!(text.contains(
        "[user] build this [2 pictures went with this message; they were not kept and are not available here]"
    ));
    assert!(text.contains(
        "[user] and this [1 picture went with this message; it was not kept and is not available here]"
    ));
    assert!(text.contains("[user] plain\n"));
    assert!(text.contains("[assistant] Done.\n"));
}

/// Claude Code's command line for `extra` over a fresh session's request.
fn claude_arguments(extra: Value) -> Result<Vec<String>, String> {
    let mut control = json!({"op": "claude_arguments", "session": SESSION,
                             "bridge": "/opt/mitcad/mitcad-cli", "instance": "4f1d2c",
                             "chat": "a1b2c3", "guidance_file": "/home/u/chat/modeling-guidance.md"});
    for (key, value) in extra.as_object().unwrap() {
        control[key] = value.clone();
    }
    request(&control).map(|answer| {
        answer["arguments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|word| word.as_str().unwrap().to_owned())
            .collect()
    })
}

#[test]
fn claude_code_gets_the_chosen_effort_on_its_command_line() {
    // mitcad#3311: `--effort <level>` when a level is chosen, nothing at
    // Default (Claude Code's own settings and environment decide).
    let default = claude_arguments(json!({})).unwrap();
    assert!(!default.iter().any(|word| word == "--effort"));
    let empty = claude_arguments(json!({"effort": ""})).unwrap();
    assert_eq!(empty, default);

    let high =
        claude_arguments(json!({"model": "opus", "effort": "high", "resume": true})).unwrap();
    let at = high.iter().position(|word| word == "--effort").unwrap();
    assert_eq!(high[at + 1], "high");
    assert_eq!(high.iter().filter(|word| *word == "--effort").count(), 1);
    // The same conversation goes on, with the model as before.
    let resume = high.iter().position(|word| word == "--resume").unwrap();
    assert_eq!(high[resume + 1], SESSION);
    let model = high.iter().position(|word| word == "--model").unwrap();
    assert_eq!(high[model + 1], "opus");

    // A typed level is passed on as typed; one that could be read as an
    // option or holds other characters is refused, as a typed model is.
    let typed = claude_arguments(json!({"effort": "ultra_2"})).unwrap();
    let at = typed.iter().position(|word| word == "--effort").unwrap();
    assert_eq!(typed[at + 1], "ultra_2");
    let long = "h".repeat(65);
    for bad in ["--max", "a b", "x;y", "high\n", long.as_str()] {
        let refused = claude_arguments(json!({"effort": bad}));
        assert!(refused.is_err(), "{bad:?}");
        assert!(refused.unwrap_err().contains("effort level"));
    }

    // The panel's choices: the fixed levels, and a typed one is taken.
    let levels = request(&json!({"op": "claude_efforts"})).unwrap();
    let ids: Vec<&str> = levels["efforts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|level| level["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["low", "medium", "high", "xhigh", "max"]);
    assert_eq!(levels["typed"], true);
}

#[test]
fn claude_codes_reported_effort_is_shown_only_when_it_reports_one() {
    let mut stream = ClaudeStream::default();
    let reported = feed(
        &mut stream,
        json!({"type": "system", "subtype": "init", "session_id": SESSION, "model": "claude-test",
               "effort": "high", "mcp_servers": [{"name": "mitcad", "status": "connected"}]}),
    );
    assert_eq!(reported[0]["effort"], "high");
    let silent = feed(
        &mut stream,
        json!({"type": "system", "subtype": "init", "session_id": SESSION, "model": "claude-test",
               "mcp_servers": [{"name": "mitcad", "status": "connected"}]}),
    );
    assert!(silent[0].get("effort").is_none());
}

#[test]
fn an_error_about_the_effort_level_is_a_refusal() {
    let refused = |text: &str| {
        request(&json!({"op": "effort_refused", "text": text})).unwrap()["refused"]
            .as_bool()
            .unwrap()
    };
    assert!(refused(
        "error: option '--effort <level>' argument 'ultra' is invalid. Allowed choices are low, \
         medium, high, xhigh, max."
    ));
    assert!(refused(
        "API Error: 400 Unsupported value: 'reasoning.effort' does not support 'xhigh' with this model."
    ));
    assert!(!refused("No conversation found with session ID"));
    assert!(!refused("   "));
    assert!(!refused(""));
}

#[test]
fn claude_correlates_corrections_and_keeps_the_cancelled_and_pending_receipts_separate() {
    let id = "32cd3266-7677-4bfc-b21d-93462f3aea62";
    let made =
        request(&json!({"op":"claude_message","text":"Correction","steering_id":id})).unwrap();
    let wire: Value = serde_json::from_str(made["line"].as_str().unwrap()).unwrap();
    assert_eq!(wire["uuid"], id);
    assert_eq!(wire["priority"], "next");
    let mut stream = ClaudeStream::default();
    let events = feed(
        &mut stream,
        json!({"type":"result","subtype":"success","user_message_uuids":[id]}),
    );
    assert_eq!(events[0]["id"], id);
    assert_eq!(events[0]["state"], "accepted");
    assert_eq!(events[1]["kind"], "turn_end");
    let receipt = feed(
        &mut stream,
        json!({"type":"control_response","response":{
        "request_id":"stop","subtype":"success","response":{"cancelled":[id],"still_queued":["different"]}}}),
    );
    assert_eq!(receipt[0]["id"], "stop");
    assert_eq!(receipt[0]["cancelled"], json!([id]));
    assert_eq!(receipt[0]["still_queued"], json!(["different"]));
}

/// model_import (mitcad#4405) asks as a file operation, as
/// model_insert_board does: its card names the path, or the name of the
/// file sent inline (never its bytes); Allow everything and Always allow
/// run it.
#[test]
fn model_import_is_guarded_and_names_its_file() {
    let by_path = json!({"path": "/designs/ramp.stl"});
    let inline = json!({"data": "c29saWQ=", "filename": "ramp.stl"});
    for (arguments, named) in [(by_path, "/designs/ramp.stl"), (inline, "ramp.stl")] {
        for mode in ["ask", "model"] {
            let decided = approval("model_import", arguments.clone(), mode, json!([]));
            assert_eq!(decided["verdict"], "ask", "{mode}");
            assert_eq!(decided["kind"], "import_file");
            assert_eq!(decided["path"], named);
        }
        let decided = approval("model_import", arguments.clone(), "all", json!([]));
        assert_eq!(decided["verdict"], "run");
        let decided = approval("model_import", arguments, "model", json!(["import_file"]));
        assert_eq!(decided["verdict"], "run");
    }
}
