// SPDX-License-Identifier: MIT
//! Codex's app-server protocol in the chat (mitcad#947): the start with
//! MitCad's bridge as the only MCP server, the thread and its resume, the
//! turns of the messages, the streamed answer, tool calls and turn ends,
//! Stop (turn/interrupt), and the approvals Codex asks for answered so that
//! the live server's gate stays the one that decides. The messages are those
//! of the JSON Schema of `codex app-server generate-json-schema` (codex-cli
//! 0.157.1).

use serde_json::{Value, json};

use super::{CODEX_MINIMUM_VERSION, CodexStream, Stream, request};

const BRIDGE: &str = "/opt/mitcad/mitcad-cli";

fn start(stream: &mut CodexStream, extra: Value) -> Vec<Value> {
    let mut control = json!({"op": "start", "bridge": BRIDGE, "instance": "4f1d2c",
                             "chat": "a1b2c3", "cwd": "/home/u/.local/share/MitCad/chat-agent"});
    for (key, value) in extra.as_object().unwrap() {
        control[key] = value.clone();
    }
    stream.control(&control).unwrap()
}

fn feed(stream: &mut CodexStream, message: Value) -> Vec<Value> {
    stream.feed(&message.to_string())
}

/// The JSON-RPC messages of the `write` events, in order.
fn written(events: &[Value]) -> Vec<Value> {
    events
        .iter()
        .filter(|event| event["kind"] == "write")
        .map(|event| {
            let line = event["line"].as_str().unwrap();
            assert!(line.ends_with('\n'));
            assert_eq!(line.matches('\n').count(), 1);
            serde_json::from_str(line.trim_end()).unwrap()
        })
        .collect()
}

fn shown(events: &[Value]) -> Vec<Value> {
    events
        .iter()
        .filter(|event| event["kind"] != "write")
        .cloned()
        .collect()
}

/// `initialize`'s result as the app server gives it.
fn initialized() -> Value {
    json!({"id": 0, "result": {"codexHome": "/home/u/.codex", "platformFamily": "unix",
                               "platformOs": "linux", "userAgent": "codex/test"}})
}

/// A stream started, initialized and with its thread `thr_1`.
fn ready() -> CodexStream {
    let mut stream = CodexStream::default();
    start(&mut stream, json!({}));
    feed(&mut stream, initialized());
    feed(
        &mut stream,
        json!({"id": 1, "result": {"thread": {"id": "thr_1"}, "model": "gpt-test"}}),
    );
    stream
}

#[test]
fn the_start_gives_codex_the_bridge_only_and_its_own_tools_off() {
    let mut stream = CodexStream::default();
    let first = written(&start(&mut stream, json!({"model": "gpt-test"})));
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["method"], "initialize");
    assert_eq!(first[0]["id"], 0);
    assert_eq!(first[0]["params"]["clientInfo"]["name"], "mitcad");
    assert!(first[0].get("jsonrpc").is_none());

    let events = feed(&mut stream, initialized());
    let sent = written(&events);
    // A notification without params: the schema's `initialized` has none.
    assert_eq!(sent[0], json!({"method": "initialized"}));
    assert_eq!(sent[1]["method"], "thread/start");
    let params = &sent[1]["params"];
    assert_eq!(params["approvalPolicy"], "never");
    assert_eq!(params["model"], "gpt-test");
    assert_eq!(params["cwd"], "/home/u/.local/share/MitCad/chat-agent");
    let config = &params["config"];
    // The whole table: the user's other MCP servers stay out.
    let servers = config["mcp_servers"].as_object().unwrap();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers["mitcad"]["command"], BRIDGE);
    assert_eq!(
        servers["mitcad"]["args"],
        json!([
            "mcp",
            "--connect",
            "--instance",
            "4f1d2c",
            "--chat-session",
            "a1b2c3"
        ])
    );
    assert!(servers["mitcad"]["tool_timeout_sec"].as_u64().unwrap() >= 600);
    assert_eq!(config["approval_policy"], "never");
    assert_eq!(config["sandbox_mode"], "read-only");
    assert_eq!(sent[2]["method"], "model/list");

    let init = feed(
        &mut stream,
        json!({"id": 1, "result": {"thread": {"id": "thr_1"}, "model": "gpt-test"}}),
    );
    assert_eq!(
        init,
        vec![
            json!({"kind": "init", "session": "thr_1", "model": "gpt-test",
                         "bridge": "pending", "bridge_error": null, "resume_failed": false,
                         "handoff": false})
        ]
    );
    let models = feed(
        &mut stream,
        json!({"id": 2, "result": {"data": [
            {"id": "m1", "model": "gpt-test", "displayName": "GPT test", "isDefault": true,
             "hidden": false, "description": "", "defaultReasoningEffort": "medium",
             "supportedReasoningEfforts": []},
            {"id": "m2", "model": "gpt-hidden", "displayName": "Hidden", "hidden": true,
             "isDefault": false},
            {"id": "m3", "model": "--bad", "displayName": "Bad", "hidden": false,
             "isDefault": false}], "nextCursor": null}}),
    );
    assert_eq!(
        models,
        vec![json!({"kind": "models", "models": [
            {"id": "gpt-test", "name": "GPT test", "default": true, "efforts": [],
             "default_effort": "medium"}]})]
    );
}

#[test]
fn the_thread_config_uses_only_keys_the_current_codex_knows() {
    let mut stream = CodexStream::default();
    start(&mut stream, json!({}));
    let sent = written(&feed(&mut stream, initialized()));
    let config = &sent[1]["params"]["config"];
    // Shell (also its unified form), the freeform patch tool and pictures:
    // features of the current Codex.
    for feature in [
        "features.shell_tool",
        "features.unified_exec",
        "features.apply_patch_freeform",
        "features.view_image",
        "features.web_search_request",
    ] {
        assert_eq!(config[feature], false, "{feature}");
    }
    // Web search is a mode ("disabled", "cached", "indexed", "live").
    assert_eq!(config["web_search"], "disabled");
    // Gone (`include_apply_patch_tool`), moved to features
    // (`tools.view_image`), or a table now (`tools.web_search`).
    for stale in [
        "include_apply_patch_tool",
        "tools.view_image",
        "tools.web_search",
    ] {
        assert!(config.get(stale).is_none(), "{stale}");
    }
    assert_eq!(config["developer_instructions"], super::guidance());
    let server = &config["mcp_servers"]["mitcad"];
    assert_eq!(server["startup_timeout_sec"], 60);
    assert_eq!(server["tool_timeout_sec"], 900);
}

#[test]
fn the_start_checks_what_goes_on_the_bridge_command() {
    let mut stream = CodexStream::default();
    for (field, value) in [
        ("instance", "-x"),
        ("chat", ""),
        ("bridge", ""),
        ("model", "--dangerously"),
    ] {
        let mut control =
            json!({"op": "start", "bridge": BRIDGE, "instance": "4f1d2c", "chat": "a1b2c3"});
        control[field] = json!(value);
        assert!(stream.control(&control).is_err(), "{field} {value}");
    }
    let resume = json!({"op": "start", "bridge": BRIDGE, "instance": "4f1d2c", "chat": "a1b2c3",
                        "resume": true, "session": "--last"});
    assert!(stream.control(&resume).is_err());
    assert!(stream.control(&json!({"op": "nothing"})).is_err());
    // Claude Code's stream has no controls.
    let mut claude = Stream::new("claude").unwrap();
    assert!(claude.control(&json!({"op": "start"})).is_err());
    assert!(Stream::new("codex").is_ok());
}

#[test]
fn a_message_before_the_thread_waits_and_goes_as_a_turn() {
    let mut stream = CodexStream::default();
    start(&mut stream, json!({"model": "gpt-test"}));
    let png = super::pictures::test_png(4, 3, 0);
    let early = stream
        .control(&json!({"op": "message", "text": " a 30 x 20 x 10 mm box ",
                         "context": "Selected: face F2",
                         "images": [{"media_type": "image/png", "data": png}]}))
        .unwrap();
    assert!(early.is_empty());
    feed(&mut stream, initialized());
    let events = feed(
        &mut stream,
        json!({"id": 1, "result": {"thread": {"id": "thr_1"}}}),
    );
    assert_eq!(events[0]["kind"], "init");
    assert_eq!(events[0]["model"], "gpt-test");
    let turn = written(&events);
    assert_eq!(turn.len(), 1);
    assert_eq!(turn[0]["method"], "turn/start");
    assert_eq!(turn[0]["params"]["threadId"], "thr_1");
    assert_eq!(turn[0]["params"]["model"], "gpt-test");
    assert_eq!(
        turn[0]["params"]["input"],
        json!([
            {"type": "text", "text": "a 30 x 20 x 10 mm box"},
            {"type": "text", "text": "Selected: face F2"},
            {"type": "image", "url": format!("data:image/png;base64,{png}")}
        ])
    );
    assert!(
        stream
            .control(&json!({"op": "message", "text": "  "}))
            .is_err()
    );
    assert!(
        stream
            .control(&json!({"op": "message", "text": "x",
                             "images": [{"media_type": "image/gif", "data": "AA=="}]}))
            .is_err()
    );
}

#[test]
fn a_turn_streams_its_answer_tools_and_end() {
    let mut stream = ready();
    let sent = written(
        &stream
            .control(&json!({"op": "message", "text": "a box"}))
            .unwrap(),
    );
    let turn_request = sent[0]["id"].clone();
    assert!(
        feed(
            &mut stream,
            json!({"id": turn_request, "result": {"turn": {"id": "turn_1", "status": "inProgress"}}})
        )
        .is_empty()
    );
    assert!(
        feed(
            &mut stream,
            json!({"method": "turn/started", "params": {"threadId": "thr_1", "turn": {"id": "turn_1"}}})
        )
        .is_empty()
    );
    let delta = feed(
        &mut stream,
        json!({"method": "item/agentMessage/delta",
               "params": {"threadId": "thr_1", "turnId": "turn_1", "itemId": "msg_1", "delta": "Adding "}}),
    );
    assert_eq!(delta, vec![json!({"kind": "text", "text": "Adding "})]);
    // The whole message after its deltas gives no text again.
    assert!(
        feed(
            &mut stream,
            json!({"method": "item/completed",
                   "params": {"item": {"type": "agentMessage", "id": "msg_1", "text": "Adding a box."}}})
        )
        .is_empty()
    );
    let tool = feed(
        &mut stream,
        json!({"method": "item/started", "params": {"item": {"type": "mcpToolCall", "id": "call_1",
            "server": "mitcad", "tool": "model_command", "status": "inProgress",
            "arguments": {"document": "d", "command": {"cmd": "add_feature"}}}}}),
    );
    assert_eq!(
        tool,
        vec![
            json!({"kind": "tool", "id": "call_1", "name": "model_command", "server": "mitcad",
                    "input": {"document": "d", "command": {"cmd": "add_feature"}}})
        ]
    );
    let done = feed(
        &mut stream,
        json!({"method": "item/completed", "params": {"item": {"type": "mcpToolCall", "id": "call_1",
            "server": "mitcad", "tool": "model_command", "status": "completed",
            "arguments": {"document": "d"},
            "result": {"content": [{"type": "text", "text": "{\"ok\":true}"}, {"type": "image", "data": "AA=="}]}}}}),
    );
    assert_eq!(
        done,
        vec![
            json!({"kind": "tool_result", "id": "call_1", "error": false,
                    "text": "{\"ok\":true}\n[image]"})
        ]
    );
    // A call that completes without having started: its row, then its result.
    let refused = feed(
        &mut stream,
        json!({"method": "item/completed", "params": {"item": {"type": "mcpToolCall", "id": "call_2",
            "server": "mitcad", "tool": "document_save", "status": "failed",
            "arguments": "{\"path\": \"/x.mitcad\"}",
            "error": {"message": "The user did not allow this (document_save)."}}}}),
    );
    assert_eq!(refused[0]["kind"], "tool");
    assert_eq!(refused[0]["input"]["path"], "/x.mitcad");
    assert_eq!(refused[1]["error"], true);
    assert_eq!(
        refused[1]["text"],
        "The user did not allow this (document_save)."
    );
    let whole = feed(
        &mut stream,
        json!({"method": "item/completed",
               "params": {"item": {"type": "agentMessage", "id": "msg_2", "text": "Done."}}}),
    );
    assert_eq!(whole, vec![json!({"kind": "text", "text": "Done."})]);
    let end = feed(
        &mut stream,
        json!({"method": "turn/completed",
               "params": {"threadId": "thr_1", "turn": {"id": "turn_1", "status": "completed"}}}),
    );
    assert_eq!(
        end,
        vec![
            json!({"kind": "turn_end", "error": false, "subtype": "completed",
                    "text": "", "session": "thr_1"})
        ]
    );

    // A failed turn names its error; an error notification first.
    let sent = written(
        &stream
            .control(&json!({"op": "message", "text": "again"}))
            .unwrap(),
    );
    assert_eq!(sent[0]["method"], "turn/start");
    let retry = feed(
        &mut stream,
        json!({"method": "error", "params": {"error": {"message": "reconnecting"}, "willRetry": true}}),
    );
    assert_eq!(retry[0]["subtype"], "retry");
    feed(
        &mut stream,
        json!({"method": "error", "params": {"error": {"message": "usage limit reached"}, "willRetry": false}}),
    );
    let failed = feed(
        &mut stream,
        json!({"method": "turn/completed", "params": {"turn": {"id": "turn_2", "status": "failed"}}}),
    );
    assert_eq!(failed[0]["error"], true);
    assert_eq!(failed[0]["subtype"], "failed");
    assert_eq!(failed[0]["text"], "usage limit reached");

    // A refused turn/start ends the message.
    let sent = written(
        &stream
            .control(&json!({"op": "message", "text": "third"}))
            .unwrap(),
    );
    let refused = feed(
        &mut stream,
        json!({"id": sent[0]["id"], "error": {"code": -32600, "message": "thread busy"}}),
    );
    assert_eq!(refused[0]["kind"], "turn_end");
    assert_eq!(refused[0]["text"], "thread busy");
    // Other lines: output, or nothing.
    assert_eq!(stream.feed("not json")[0]["kind"], "output");
    assert!(stream.feed("").is_empty());
    assert!(
        feed(
            &mut stream,
            json!({"method": "thread/tokenUsage/updated", "params": {}})
        )
        .is_empty()
    );
}

#[test]
fn stop_interrupts_the_running_turn() {
    let mut stream = ready();
    let sent = written(
        &stream
            .control(&json!({"op": "message", "text": "wait"}))
            .unwrap(),
    );
    // Before the turn's id is known the interrupt waits for it.
    assert!(
        stream
            .control(&json!({"op": "interrupt"}))
            .unwrap()
            .is_empty()
    );
    let interrupt = written(&feed(
        &mut stream,
        json!({"id": sent[0]["id"], "result": {"turn": {"id": "turn_9"}}}),
    ));
    assert_eq!(interrupt[0]["method"], "turn/interrupt");
    assert_eq!(
        interrupt[0]["params"],
        json!({"threadId": "thr_1", "turnId": "turn_9"})
    );
    assert!(feed(&mut stream, json!({"id": interrupt[0]["id"], "result": {}})).is_empty());
    let end = feed(
        &mut stream,
        json!({"method": "turn/completed", "params": {"turn": {"id": "turn_9", "status": "interrupted"}}}),
    );
    assert_eq!(end[0]["subtype"], "interrupted");
    assert_eq!(end[0]["error"], true);

    // With the turn known: at once.
    let sent = written(
        &stream
            .control(&json!({"op": "message", "text": "wait"}))
            .unwrap(),
    );
    feed(
        &mut stream,
        json!({"method": "turn/started", "params": {"turn": {"id": "turn_10"}}}),
    );
    feed(
        &mut stream,
        json!({"id": sent[0]["id"], "result": {"turn": {"id": "turn_10"}}}),
    );
    let now = written(&stream.control(&json!({"op": "interrupt"})).unwrap());
    assert_eq!(now[0]["params"]["turnId"], "turn_10");

    // A message still waiting for the thread ends here.
    let mut early = CodexStream::default();
    start(&mut early, json!({}));
    early
        .control(&json!({"op": "message", "text": "x"}))
        .unwrap();
    let ended = early.control(&json!({"op": "interrupt"})).unwrap();
    assert_eq!(ended[0]["kind"], "turn_end");
    assert_eq!(ended[0]["subtype"], "interrupted");
}

#[test]
fn a_thread_is_resumed_or_a_new_one_starts() {
    let mut stream = CodexStream::default();
    start(
        &mut stream,
        json!({"resume": true, "session": "019a0b1c-thread"}),
    );
    let sent = written(&feed(&mut stream, initialized()));
    assert_eq!(sent[1]["method"], "thread/resume");
    assert_eq!(sent[1]["params"]["threadId"], "019a0b1c-thread");
    assert_eq!(
        sent[1]["params"]["config"]["developer_instructions"],
        super::guidance()
    );
    assert_eq!(
        sent[1]["params"]["config"]["mcp_servers"]["mitcad"]["command"],
        BRIDGE
    );
    let resumed = feed(
        &mut stream,
        json!({"id": sent[1]["id"], "result": {"thread": {"id": "019a0b1c-thread"}, "model": "gpt-test"}}),
    );
    assert_eq!(resumed[0]["session"], "019a0b1c-thread");
    assert_eq!(resumed[0]["resume_failed"], false);

    // The thread is gone: a new one, and init says so.
    let mut gone = CodexStream::default();
    start(&mut gone, json!({"resume": true, "session": "thr_old"}));
    let sent = written(&feed(&mut gone, initialized()));
    let events = feed(
        &mut gone,
        json!({"id": sent[1]["id"], "error": {"code": -32600, "message": "no rollout found for thread id thr_old"}}),
    );
    assert_eq!(shown(&events)[0]["subtype"], "resume_failed");
    let again = written(&events);
    assert_eq!(again[0]["method"], "thread/start");
    assert!(again[0]["params"].get("threadId").is_none());
    let init = feed(
        &mut gone,
        json!({"id": again[0]["id"], "result": {"thread": {"id": "thr_new"}}}),
    );
    assert_eq!(init[0]["session"], "thr_new");
    assert_eq!(init[0]["resume_failed"], true);

    // A conversation that cannot start ends the process.
    let mut refused = CodexStream::default();
    start(&mut refused, json!({}));
    feed(&mut refused, initialized());
    let end = feed(
        &mut refused,
        json!({"id": 1, "error": {"code": -32600, "message": "not logged in"}}),
    );
    assert_eq!(end[0]["kind"], "end");
    assert!(end[0]["text"].as_str().unwrap().contains("not logged in"));
}

#[test]
fn approvals_codex_asks_for_are_answered_so_that_the_live_server_decides() {
    let mut stream = ready();
    let answer = |stream: &mut CodexStream, message: Value| {
        let events = feed(stream, message);
        (written(&events)[0].clone(), shown(&events)[0].clone())
    };
    // Its own shell and file changes: declined.
    let (shell, said) = answer(
        &mut stream,
        json!({"id": 40, "method": "item/commandExecution/requestApproval",
               "params": {"threadId": "thr_1", "turnId": "t", "itemId": "i", "command": "rm -rf ~"}}),
    );
    assert_eq!(shell, json!({"id": 40, "result": {"decision": "decline"}}));
    assert_eq!(said["subtype"], "declined");
    let (patch, _) = answer(
        &mut stream,
        json!({"id": "41", "method": "item/fileChange/requestApproval", "params": {"itemId": "i"}}),
    );
    assert_eq!(
        patch,
        json!({"id": "41", "result": {"decision": "decline"}})
    );
    // The v1 approvals: `denied` is an object with the rejection now.
    for (id, method) in [(42, "execCommandApproval"), (47, "applyPatchApproval")] {
        let (old, said) = answer(
            &mut stream,
            json!({"id": id, "method": method, "params": {"conversationId": "thr_1"}}),
        );
        assert_eq!(old["id"], id);
        let rejection = &old["result"]["decision"]["denied"]["rejection"];
        assert!(rejection.as_str().is_some_and(|text| !text.is_empty()));
        assert_eq!(said["subtype"], "declined");
    }
    let (permissions, _) = answer(
        &mut stream,
        json!({"id": 48, "method": "item/permissions/requestApproval",
               "params": {"threadId": "thr_1", "turnId": "t", "itemId": "i",
                          "permissions": {}, "cwd": "/", "startedAtMs": 0}}),
    );
    assert_eq!(
        permissions,
        json!({"id": 48, "result": {"permissions": {}}})
    );
    // A confirmation of MitCad's own tool: accepted, the gate decides.
    let (ours, said) = answer(
        &mut stream,
        json!({"id": 43, "method": "mcpServer/elicitation/request",
               "params": {"threadId": "thr_1", "serverName": "mitcad", "mode": "form",
                          "message": "Allow model_command?", "requestedSchema": {}}}),
    );
    assert_eq!(ours["result"]["action"], "accept");
    assert_eq!(said["subtype"], "allowed");
    // Another server's, or a page to open: declined.
    let (other, _) = answer(
        &mut stream,
        json!({"id": 44, "method": "mcpServer/elicitation/request",
               "params": {"serverName": "elsewhere", "mode": "form", "message": "?"}}),
    );
    assert_eq!(
        other,
        json!({"id": 44, "result": {"action": "decline", "content": null}})
    );
    let (page, _) = answer(
        &mut stream,
        json!({"id": 45, "method": "mcpServer/elicitation/request",
               "params": {"serverName": "mitcad", "mode": "url", "url": "https://example.org"}}),
    );
    assert_eq!(page["result"]["action"], "decline");
    // Anything else: not handled, as JSON-RPC says.
    let (unknown, said) = answer(
        &mut stream,
        json!({"id": 46, "method": "account/chatgptAuthTokens/refresh", "params": {}}),
    );
    assert_eq!(unknown["error"]["code"], -32601);
    assert_eq!(said["subtype"], "unhandled");
}

#[test]
fn bridge_status_after_init() {
    let mut stream = ready();
    let failed = feed(
        &mut stream,
        json!({"method": "mcpServer/startupStatus/updated",
               "params": {"name": "mitcad", "status": "failed", "error": "No running MitCad instance"}}),
    );
    assert_eq!(
        failed,
        vec![json!({"kind": "bridge", "bridge": "failed",
                    "bridge_error": "No running MitCad instance"})]
    );
    let ready = feed(
        &mut stream,
        json!({"method": "mcpServer/startupStatus/updated", "params": {"name": "mitcad", "status": "ready"}}),
    );
    assert_eq!(ready[0]["bridge"], "connected");
    assert!(
        feed(
            &mut stream,
            json!({"method": "mcpServer/startupStatus/updated",
                   "params": {"name": "mitcad", "status": "starting", "threadId": "thr_1"}})
        )
        .is_empty()
    );
    let cancelled = feed(
        &mut stream,
        json!({"method": "mcpServer/startupStatus/updated",
               "params": {"name": "mitcad", "status": "cancelled", "error": null}}),
    );
    assert_eq!(
        cancelled,
        vec![json!({"kind": "bridge", "bridge": "failed", "bridge_error": null})]
    );
    // Another server: said with its name and state, for the log and the
    // panel (mitcad#5208).
    let other = feed(
        &mut stream,
        json!({"method": "mcpServer/startupStatus/updated", "params": {"name": "other", "status": "ready"}}),
    );
    assert_eq!(
        other,
        vec![
            json!({"kind": "status", "subtype": "other_mcp_server", "text": "other ready",
                    "server": "other", "state": "ready"})
        ]
    );
}

#[test]
fn a_bridge_refused_by_a_full_listener_is_said_as_such() {
    // mitcad#5208: the bridge answers Codex's initialize with MitCad's
    // words when all of the listener's client slots are taken; the panel
    // names that cause.
    let mut stream = ready();
    let full = feed(
        &mut stream,
        json!({"method": "mcpServer/startupStatus/updated",
               "params": {"name": "mitcad", "status": "failed",
                          "error": "MCP client for `mitcad` failed to start: handshaking with MCP server failed: \
                                    Mcp error: -32001: MitCad has too many assistants connected (8 at most): \
                                    close some of them, or disconnect them in the assistant indicator's menu, \
                                    then try again"}}),
    );
    assert_eq!(full.len(), 1);
    assert_eq!(full[0]["bridge"], "failed");
    assert_eq!(full[0]["bridge_full"], true);
    assert!(
        full[0]["bridge_error"]
            .as_str()
            .unwrap()
            .contains("too many assistants")
    );
    // Another failure is not taken for it.
    let closed = feed(
        &mut stream,
        json!({"method": "mcpServer/startupStatus/updated",
               "params": {"name": "mitcad", "status": "failed",
                          "error": "handshaking with MCP server failed: connection closed: initialize response"}}),
    );
    assert_eq!(closed[0]["bridge"], "failed");
    assert!(closed[0].get("bridge_full").is_none());
}

#[test]
fn the_users_own_mcp_servers_are_turned_off_in_the_thread() {
    // mitcad#5208: Codex merges the thread's mcp_servers with config.toml's;
    // each server of the user's is given whole with enabled = false, so
    // that it does not start whether Codex merges or replaces its table.
    let user_config = r#"
model = "gpt-test"

[mcp_servers.desktop_bridge]
command = "/opt/mitcad/mitcad-cli"
args = ["mcp", "--connect"]
startup_timeout_sec = 20

[mcp_servers.desktop_bridge.env]
LEVEL = "debug"

[mcp_servers.node_tools]
command = "node"
args = ["server.js"]
enabled = true
tool_timeout_sec = 12.5

[mcp_servers.mitcad]
command = "/somewhere/else/mitcad-cli"
args = ["mcp", "--connect"]
"#;
    let mut stream = CodexStream::default();
    start(&mut stream, json!({"codex_config": user_config}));
    let sent = written(&feed(&mut stream, initialized()));
    let servers = sent[1]["params"]["config"]["mcp_servers"]
        .as_object()
        .unwrap();
    assert_eq!(servers.len(), 3, "{servers:?}");
    assert_eq!(
        servers["desktop_bridge"],
        json!({"command": "/opt/mitcad/mitcad-cli", "args": ["mcp", "--connect"],
               "startup_timeout_sec": 20, "env": {"LEVEL": "debug"}, "enabled": false})
    );
    assert_eq!(
        servers["node_tools"],
        json!({"command": "node", "args": ["server.js"], "enabled": false,
               "tool_timeout_sec": 12.5})
    );
    // MitCad's own name is the chat's bridge, as before.
    assert_eq!(servers["mitcad"]["command"], BRIDGE);
    assert!(servers["mitcad"].get("enabled").is_none());
    assert_eq!(
        servers["mitcad"]["args"],
        json!([
            "mcp",
            "--connect",
            "--instance",
            "4f1d2c",
            "--chat-session",
            "a1b2c3"
        ])
    );

    // A server written as an inline table is one too.
    let mut inline = CodexStream::default();
    start(
        &mut inline,
        json!({"codex_config": "mcp_servers = { web = { url = \"http://127.0.0.1:9/mcp\" } }\n"}),
    );
    let sent = written(&feed(&mut inline, initialized()));
    assert_eq!(
        sent[1]["params"]["config"]["mcp_servers"]["web"],
        json!({"url": "http://127.0.0.1:9/mcp", "enabled": false})
    );

    // No configuration, one without servers, or one Codex could not read
    // either: the bridge alone.
    for text in [
        "",
        "model = \"gpt-test\"\n",
        "[mcp_servers.broken\ncommand = 1",
    ] {
        let mut stream = CodexStream::default();
        start(&mut stream, json!({"codex_config": text}));
        let sent = written(&feed(&mut stream, initialized()));
        let servers = sent[1]["params"]["config"]["mcp_servers"]
            .as_object()
            .unwrap();
        assert_eq!(servers.len(), 1, "{text}");
        assert_eq!(servers["mitcad"]["command"], BRIDGE);
    }

    // The resumed thread gets the same.
    let mut resumed = CodexStream::default();
    start(
        &mut resumed,
        json!({"codex_config": user_config, "resume": true, "session": "019a0b1c-thread"}),
    );
    let sent = written(&feed(&mut resumed, initialized()));
    assert_eq!(sent[1]["method"], "thread/resume");
    assert_eq!(
        sent[1]["params"]["config"]["mcp_servers"]["node_tools"]["enabled"],
        false
    );
}

#[test]
fn a_config_warning_is_said_for_the_log() {
    let mut stream = ready();
    let warning = feed(
        &mut stream,
        json!({"method": "configWarning",
               "params": {"summary": "Codex is ignoring 1 unrecognized configuration setting",
                          "details": "tools.view_image", "path": null}}),
    );
    assert_eq!(
        warning,
        vec![json!({"kind": "status", "subtype": "config_warning",
                    "text": "Codex is ignoring 1 unrecognized configuration setting: tools.view_image"})]
    );
}

#[test]
fn codex_version_sign_in_and_models() {
    let new = request(&json!({"op": "codex_version", "output": "codex-cli 0.91.2\n"})).unwrap();
    assert_eq!(new["version"], "0.91.2");
    assert_eq!(new["ok"], true);
    let pre =
        request(&json!({"op": "codex_version", "output": "codex-cli 0.95.0-alpha.3"})).unwrap();
    assert_eq!(pre["version"], "0.95.0");
    let old = request(&json!({"op": "codex_version", "output": "codex-cli 0.39.0"})).unwrap();
    assert_eq!(old["ok"], false);
    assert_eq!(old["minimum"], CODEX_MINIMUM_VERSION);
    let none = request(&json!({"op": "codex_version", "output": "not found"})).unwrap();
    assert_eq!(none["version"], Value::Null);

    let signed = request(
        &json!({"op": "codex_auth", "exit_code": 0, "output": "Logged in using ChatGPT\n"}),
    )
    .unwrap();
    assert_eq!(signed, json!({"signed_in": true, "method": "ChatGPT"}));
    let key = request(
        &json!({"op": "codex_auth", "exit_code": 0, "output": "Logged in using an API key - sk-***"}),
    )
    .unwrap();
    assert_eq!(key["method"], "API key");
    let out =
        request(&json!({"op": "codex_auth", "exit_code": 1, "output": "Not logged in"})).unwrap();
    assert_eq!(out["signed_in"], false);

    assert_eq!(
        request(&json!({"op": "codex_arguments"})).unwrap()["arguments"],
        json!(["app-server"])
    );
    let claude = request(&json!({"op": "claude_models"})).unwrap();
    assert!(
        claude["models"]
            .as_array()
            .unwrap()
            .iter()
            .any(|model| model["id"] == "sonnet")
    );
}

#[test]
fn a_new_conversation_resumes_only_its_own_sessions() {
    let line = |entry: Value| {
        request(&json!({"op": "history_entry", "entry": entry})).unwrap()["line"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mut content = String::new();
    content += &line(json!({"role": "user", "text": "first", "agent": "claude", "session": "s1"}));
    // Codex chosen in the panel: a new conversation.
    content += &line(
        json!({"role": "notice", "event": "new_conversation", "agent": "codex",
                            "session": "provisional"}),
    );
    content +=
        &line(json!({"role": "user", "text": "second", "agent": "codex", "session": "thr_1"}));
    let read = request(&json!({"op": "history_read", "content": content})).unwrap();
    assert_eq!(read["sessions"], json!({"codex": "thr_1"}));
}

#[test]
fn codex_passes_the_bridges_calls_to_mitcad_in_a_new_and_a_resumed_thread() {
    // mitcad#2757: without the bridge's `approve` mode Codex asks itself
    // before a call of a tool marked destructive (`model_command`) and,
    // under approval policy `never`, declines it before MitCad sees it.
    // With it every call reaches MitCad's listener, which applies the
    // chat's approvals; Codex's own approvals and sandbox stay as they are.
    for (extra, method) in [
        (json!({}), "thread/start"),
        (
            json!({"resume": true, "session": "019a0b1c-thread"}),
            "thread/resume",
        ),
    ] {
        let mut stream = CodexStream::default();
        start(&mut stream, extra);
        let sent = written(&feed(&mut stream, initialized()));
        assert_eq!(sent[1]["method"], method);
        let params = &sent[1]["params"];
        let config = &params["config"];
        let server = &config["mcp_servers"]["mitcad"];
        assert_eq!(server["default_tools_approval_mode"], "approve", "{method}");
        // No per-tool modes: the server's mode covers every tool.
        assert!(server.get("tools").is_none(), "{method}");
        assert_eq!(params["approvalPolicy"], "never", "{method}");
        assert_eq!(config["approval_policy"], "never", "{method}");
        assert_eq!(config["sandbox_mode"], "read-only", "{method}");
        assert_eq!(config["features.shell_tool"], false, "{method}");
        // The approval mode is the bridge's alone: no other server.
        assert_eq!(config["mcp_servers"].as_object().unwrap().len(), 1);
    }
}

#[test]
fn a_new_thread_after_a_failed_resume_gets_the_earlier_conversation_once() {
    // mitcad#2927: the thread is gone; the waiting message's first turn
    // carries the earlier conversation before the message, its context and
    // its picture, each once; the next turn does not.
    let handoff = "MitCad: your earlier session … [user] a box … The user's current message follows; answer it.";
    let mut gone = CodexStream::default();
    start(
        &mut gone,
        json!({"resume": true, "session": "thr_old", "handoff": handoff}),
    );
    let sent = written(&feed(&mut gone, initialized()));
    assert_eq!(sent[1]["method"], "thread/resume");
    let png = super::pictures::test_png(4, 3, 0);
    let waiting = gone
        .control(
            &json!({"op": "message", "text": "make it 40 mm", "context": "Selected: face F2",
                         "images": [{"media_type": "image/png", "data": png}]}),
        )
        .unwrap();
    assert!(waiting.is_empty());
    let refused = feed(
        &mut gone,
        json!({"id": sent[1]["id"], "error": {"code": -32600, "message": "no rollout found for thread id thr_old"}}),
    );
    let again = written(&refused);
    assert_eq!(again[0]["method"], "thread/start");
    let events = feed(
        &mut gone,
        json!({"id": again[0]["id"], "result": {"thread": {"id": "thr_new"}}}),
    );
    assert_eq!(events[0]["kind"], "init");
    assert_eq!(events[0]["resume_failed"], true);
    assert_eq!(events[0]["handoff"], true);
    let turn = written(&events);
    assert_eq!(turn.len(), 1);
    assert_eq!(turn[0]["method"], "turn/start");
    assert_eq!(turn[0]["params"]["threadId"], "thr_new");
    assert_eq!(
        turn[0]["params"]["input"],
        json!([
            {"type": "text", "text": handoff},
            {"type": "text", "text": "make it 40 mm"},
            {"type": "text", "text": "Selected: face F2"},
            {"type": "image", "url": format!("data:image/png;base64,{png}")}
        ])
    );
    feed(
        &mut gone,
        json!({"method": "turn/completed", "params": {"threadId": "thr_new",
               "turn": {"id": "turn_1", "status": "completed"}}}),
    );
    let next = written(
        &gone
            .control(&json!({"op": "message", "text": "and a hole"}))
            .unwrap(),
    );
    assert_eq!(
        next[0]["params"]["input"],
        json!([{"type": "text", "text": "and a hole"}])
    );

    // Resumed: the thread has the conversation; nothing is added.
    let mut resumed = CodexStream::default();
    start(
        &mut resumed,
        json!({"resume": true, "session": "thr_old", "handoff": handoff}),
    );
    let sent = written(&feed(&mut resumed, initialized()));
    resumed
        .control(&json!({"op": "message", "text": "make it 40 mm"}))
        .unwrap();
    let events = feed(
        &mut resumed,
        json!({"id": sent[1]["id"], "result": {"thread": {"id": "thr_old"}}}),
    );
    assert_eq!(events[0]["resume_failed"], false);
    assert_eq!(events[0]["handoff"], false);
    assert_eq!(
        written(&events)[0]["params"]["input"],
        json!([{"type": "text", "text": "make it 40 mm"}])
    );

    // A failed resume without an earlier conversation: the message alone.
    let mut empty = CodexStream::default();
    start(&mut empty, json!({"resume": true, "session": "thr_old"}));
    let sent = written(&feed(&mut empty, initialized()));
    empty
        .control(&json!({"op": "message", "text": "make it 40 mm"}))
        .unwrap();
    let again = written(&feed(
        &mut empty,
        json!({"id": sent[1]["id"], "error": {"code": -32600, "message": "gone"}}),
    ));
    let events = feed(
        &mut empty,
        json!({"id": again[0]["id"], "result": {"thread": {"id": "thr_new"}}}),
    );
    assert_eq!(events[0]["handoff"], false);
    assert_eq!(
        written(&events)[0]["params"]["input"],
        json!([{"type": "text", "text": "make it 40 mm"}])
    );
}

#[test]
fn a_message_gives_a_restored_conversation_before_its_text() {
    // mitcad#3289: the conversation restored from the design file goes to
    // the new thread with the message, first; the next message alone.
    let mut stream = ready();
    let handoff = "MitCad: this conversation was saved with the design … [user] a box …";
    let turn = written(
        &stream
            .control(&json!({"op": "message", "text": "make it 40 mm", "handoff": handoff}))
            .unwrap(),
    );
    assert_eq!(
        turn[0]["params"]["input"],
        json!([
            {"type": "text", "text": handoff},
            {"type": "text", "text": "make it 40 mm"}
        ])
    );
}

/// `model/list`'s answer (request 2) with effort levels (mitcad#3311).
fn list_models(stream: &mut CodexStream) -> Vec<Value> {
    feed(
        stream,
        json!({"id": 2, "result": {"data": [
            {"id": "m1", "model": "gpt-test", "displayName": "GPT test", "isDefault": true,
             "hidden": false, "defaultReasoningEffort": "medium",
             "supportedReasoningEfforts": [
                {"reasoningEffort": "low", "description": "Fast"},
                {"reasoningEffort": "medium", "description": "Balanced"},
                {"reasoningEffort": "high", "description": "Deep"},
                {"reasoningEffort": "xhigh", "description": "Deeper"},
                {"reasoningEffort": "--bad", "description": ""},
                {"reasoningEffort": "high", "description": "again"}]},
            {"id": "m2", "model": "gpt-mini", "displayName": "GPT mini", "isDefault": false,
             "hidden": false, "defaultReasoningEffort": "low",
             "supportedReasoningEfforts": ["minimal", "low"]}], "nextCursor": null}}),
    )
}

/// A message given: its `turn/start` request.
fn turn(stream: &mut CodexStream, control: Value) -> Value {
    let events = stream.control(&control).unwrap();
    let sent = written(&events);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["method"], "turn/start");
    sent[0].clone()
}

fn complete(stream: &mut CodexStream) -> Vec<Value> {
    feed(
        stream,
        json!({"method": "turn/completed", "params": {"turn": {"id": "turn_x", "status": "completed"}}}),
    )
}

#[test]
fn codex_models_carry_their_effort_levels_unchanged() {
    let mut stream = ready();
    let models = list_models(&mut stream);
    assert_eq!(models[0]["kind"], "models");
    let listed = models[0]["models"].as_array().unwrap();
    assert_eq!(listed[0]["id"], "gpt-test");
    assert_eq!(
        listed[0]["efforts"],
        json!(["low", "medium", "high", "xhigh"])
    );
    assert_eq!(listed[0]["default_effort"], "medium");
    assert_eq!(listed[1]["efforts"], json!(["minimal", "low"]));
    assert_eq!(listed[1]["default_effort"], "low");
}

#[test]
fn the_chosen_effort_goes_with_the_turn_and_default_restores_the_threads_own() {
    let mut stream = ready();
    list_models(&mut stream);
    // Default without an earlier override: no `effort`, Codex's own.
    let plain = turn(&mut stream, json!({"op": "message", "text": "a box"}));
    assert!(plain["params"].get("effort").is_none());
    complete(&mut stream);
    // A chosen level, passed on unchanged.
    let high = turn(
        &mut stream,
        json!({"op": "message", "text": "a loft", "effort": "high"}),
    );
    assert_eq!(high["params"]["effort"], "high");
    assert_eq!(high["params"]["threadId"], "thr_1");
    complete(&mut stream);
    // Default after it: the thread's own level explicitly (the new thread
    // reported none, so the model's default), as an omitted `effort` would
    // keep `high`.
    let back = turn(&mut stream, json!({"op": "message", "text": "a hole"}));
    assert_eq!(back["params"]["effort"], "medium");
    complete(&mut stream);
    // Restored once: Default is Codex's own again.
    let after = turn(&mut stream, json!({"op": "message", "text": "a fillet"}));
    assert!(after["params"].get("effort").is_none());
    complete(&mut stream);
    assert!(
        stream
            .control(&json!({"op": "message", "text": "x", "effort": "--high"}))
            .is_err()
    );
    assert!(
        stream
            .control(&json!({"op": "message", "text": "x", "effort": "a b"}))
            .is_err()
    );
}

#[test]
fn default_restores_the_level_a_new_thread_reported() {
    let mut stream = CodexStream::default();
    start(&mut stream, json!({"model": "gpt-mini"}));
    feed(&mut stream, initialized());
    let init = feed(
        &mut stream,
        json!({"id": 1, "result": {"thread": {"id": "thr_1"}, "model": "gpt-mini",
                                   "reasoningEffort": "high"}}),
    );
    // Reported, so shown dimmed as reported.
    assert_eq!(init[0]["effort"], "high");
    list_models(&mut stream);
    let low = turn(
        &mut stream,
        json!({"op": "message", "text": "a box", "effort": "minimal"}),
    );
    assert_eq!(low["params"]["effort"], "minimal");
    assert_eq!(low["params"]["model"], "gpt-mini");
    complete(&mut stream);
    // The user's own level (the configuration's), not the model's default.
    let back = turn(&mut stream, json!({"op": "message", "text": "a hole"}));
    assert_eq!(back["params"]["effort"], "high");
}

#[test]
fn a_resumed_thread_restores_the_models_default_when_asked() {
    // The application says an earlier override may hold (a level was
    // chosen before Default): the resumed thread's reported level may be
    // that override, so the model's default is restored.
    let mut stream = CodexStream::default();
    start(&mut stream, json!({"resume": true, "session": "thr_old"}));
    feed(&mut stream, initialized());
    let init = feed(
        &mut stream,
        json!({"id": 1, "result": {"thread": {"id": "thr_old"}, "model": "gpt-test",
                                   "reasoningEffort": "xhigh"}}),
    );
    assert_eq!(init[0]["effort"], "xhigh");
    // Before model/list answered, the level to restore is not known.
    let early = stream
        .control(&json!({"op": "message", "text": "a box", "restore_effort": true}))
        .unwrap();
    assert_eq!(shown(&early)[0]["subtype"], "effort_default_unknown");
    assert!(written(&early)[0]["params"].get("effort").is_none());
    complete(&mut stream);
    list_models(&mut stream);
    let back = turn(
        &mut stream,
        json!({"op": "message", "text": "a hole", "restore_effort": true}),
    );
    assert_eq!(back["params"]["effort"], "medium");
}

#[test]
fn a_refused_effort_level_ends_the_turn_as_a_refusal_in_the_same_thread() {
    let mut stream = ready();
    list_models(&mut stream);
    let refused = turn(
        &mut stream,
        json!({"op": "message", "text": "a box", "effort": "xhigh"}),
    );
    let end = feed(
        &mut stream,
        json!({"id": refused["id"], "error": {"code": -32600,
               "message": "Unsupported value: 'reasoning.effort' does not support 'xhigh' with this model."}}),
    );
    assert_eq!(end[0]["kind"], "turn_end");
    assert_eq!(end[0]["error"], true);
    assert_eq!(end[0]["effort_refused"], true);
    assert_eq!(end[0]["session"], "thr_1");

    // A turn that failed on its level.
    turn(
        &mut stream,
        json!({"op": "message", "text": "a box", "effort": "high"}),
    );
    let failed = feed(
        &mut stream,
        json!({"method": "turn/completed", "params": {"turn": {"id": "turn_2", "status": "failed",
               "error": {"message": "This model does not support the reasoning effort high."}}}}),
    );
    assert_eq!(failed[0]["effort_refused"], true);
    // Default restores (a level of its own), then a turn without one.
    turn(&mut stream, json!({"op": "message", "text": "a box"}));
    complete(&mut stream);
    let plain = turn(&mut stream, json!({"op": "message", "text": "a box"}));
    assert!(plain["params"].get("effort").is_none());
    // A failure of a turn without a level is never taken for a refusal.
    let other = feed(
        &mut stream,
        json!({"method": "turn/completed", "params": {"turn": {"id": "turn_4", "status": "failed",
               "error": {"message": "reasoning took too long"}}}}),
    );
    assert_eq!(other[0]["error"], true);
    assert!(other[0].get("effort_refused").is_none());
}

#[test]
fn steering_waits_for_the_turn_id_and_distinguishes_fallback_from_uncertainty() {
    let mut stream = ready();
    stream
        .control(&json!({"op":"message", "text":"First"}))
        .unwrap();
    let correction =
        json!({"op":"steer", "id":"a", "text":"Actually, this.", "context":"Selection"});
    assert!(stream.control(&correction).unwrap().is_empty());
    let started = feed(
        &mut stream,
        json!({"method":"turn/started","params":{
        "threadId":"thr_1", "turn":{"id":"turn_1"}}}),
    );
    let steer = written(&started);
    assert_eq!(steer.len(), 1);
    assert_eq!(steer[0]["method"], "turn/steer");
    assert_eq!(steer[0]["params"]["threadId"], "thr_1");
    assert_eq!(steer[0]["params"]["expectedTurnId"], "turn_1");
    assert_eq!(steer[0]["params"]["input"][1]["text"], "Selection");
    let accepted = feed(
        &mut stream,
        json!({"id":steer[0]["id"],"result":{"turnId":"turn_1"}}),
    );
    assert_eq!(shown(&accepted)[0]["state"], "accepted");

    for (error, expected) in [
        (json!({"code":-32602, "message":"no active turn"}), "next"),
        (
            json!({"code":-32603, "message":"connection lost"}),
            "uncertain",
        ),
    ] {
        let written_steer = written(&stream.control(&correction).unwrap());
        let reply = feed(
            &mut stream,
            json!({"id":written_steer[0]["id"],"error":error}),
        );
        assert_eq!(shown(&reply)[0]["state"], expected);
        assert!(written(&reply).is_empty());
    }
}
