// SPDX-License-Identifier: MIT
//! The working context for controllers (mitcad#4989): the live resource
//! `mitcad://ui-context` listed, read before and after the application gives
//! it, a subscribed client notified once per change and never of the same
//! context again, an unsubscribed one never, a design closed with no other
//! open read as no design, and the headless server without it. The desktop's
//! side (the tab, the sketch editing, the design a connection uses, an
//! unauthenticated connection) is the UI test tools/ui-mcp-context.py's on
//! Linux, Windows and macOS, Floating and Docked.

use serde_json::{Value, json};

use crate::{
    DeferredBackend, LiveSession, PROTOCOL_VERSION, PreparedMessage, Session, UI_CONTEXT_URI,
};

fn request(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn initialize() -> Value {
    request(
        1,
        "initialize",
        json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "keypad", "version": "1"}
        }),
    )
}

fn initialized() -> Value {
    json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
}

fn response(prepared: PreparedMessage) -> Value {
    match prepared {
        PreparedMessage::Response(Some(response)) => response,
        PreparedMessage::Response(None) => panic!("expected a response, got none"),
        PreparedMessage::Tool { name, .. } => {
            panic!("expected a protocol response, not the tool {name}")
        }
    }
}

fn ready_live() -> LiveSession {
    let mut session = LiveSession::new();
    assert!(
        response(session.prepare(initialize()).unwrap())
            .get("result")
            .is_some()
    );
    assert!(matches!(
        session.prepare(initialized()).unwrap(),
        PreparedMessage::Response(None)
    ));
    session
}

fn read(session: &mut LiveSession, id: i64) -> Value {
    let answer = response(
        session
            .prepare(request(
                id,
                "resources/read",
                json!({"uri": UI_CONTEXT_URI}),
            ))
            .unwrap(),
    );
    let contents = &answer["result"]["contents"][0];
    assert_eq!(contents["uri"], UI_CONTEXT_URI);
    assert_eq!(contents["mimeType"], "application/json");
    serde_json::from_str(contents["text"].as_str().unwrap()).unwrap()
}

fn subscription(session: &mut LiveSession, id: i64, method: &str) {
    let answer = response(
        session
            .prepare(request(id, method, json!({"uri": UI_CONTEXT_URI})))
            .unwrap(),
    );
    assert_eq!(answer, json!({"jsonrpc": "2.0", "id": id, "result": {}}));
}

fn updated() -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "notifications/resources/updated",
        "params": {"uri": UI_CONTEXT_URI}
    })
}

/// The context of a design as the application gives it.
fn context(document: &str, tab: &str, sketch: Option<&str>) -> Value {
    json!({
        "document": document,
        "workspace": "DESIGN",
        "tab": tab,
        "sketch_editing": sketch.is_some(),
        "sketch_kind": sketch
    })
}

fn no_design() -> Value {
    json!({
        "document": null,
        "workspace": null,
        "tab": null,
        "sketch_editing": false,
        "sketch_kind": null
    })
}

#[test]
fn the_working_context_is_listed_as_a_subscribable_read_only_resource() {
    let mut session = ready_live();
    let list = response(
        session
            .prepare(request(2, "resources/list", json!({})))
            .unwrap(),
    );
    let row = list["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["uri"] == UI_CONTEXT_URI)
        .expect("resources/list lists the working context")
        .clone();
    assert_eq!(row["mimeType"], "application/json");
    let description = row["description"].as_str().unwrap();
    for named in [
        "document",
        "workspace",
        "tab",
        "SKETCH",
        "ASSEMBLY",
        // The Simulate workspace and its study types' tabs (mitcad#5712).
        "SIMULATE",
        "SIMULATE_STATIC",
        "sketch_editing",
        "sketch_kind",
        "Read-only",
    ] {
        assert!(description.contains(named), "{named}: {description}");
    }
    // Before the application gives one: no design, and no error.
    assert_eq!(read(&mut session, 3), no_design());
}

#[test]
fn a_subscribed_client_hears_of_each_change_once_and_an_unsubscribed_one_never() {
    let mut session = ready_live();
    // Not subscribed: a change sends nothing, but a read gives it.
    let solid = context("live-1", "SOLID", None);
    assert!(session.set_ui_context(solid.clone()).is_none());
    assert_eq!(read(&mut session, 2), solid);
    subscription(&mut session, 3, "resources/subscribe");
    // The same context again (a ui_state, a model change, the tab shown
    // clicked again): nothing.
    assert!(session.set_ui_context(solid.clone()).is_none());
    // A sketch opened: its tab, the sketch editing.
    let sketch = context("live-1", "SKETCH", Some("2d"));
    assert_eq!(session.set_ui_context(sketch.clone()), Some(updated()));
    assert!(session.set_ui_context(sketch.clone()).is_none());
    assert_eq!(read(&mut session, 4), sketch);
    // Another tab shown while the sketch stays open: still the sketch's.
    let elsewhere = context("live-1", "SOLID", Some("2d"));
    assert_eq!(session.set_ui_context(elsewhere), Some(updated()));
    // A 3D sketch.
    let spatial = context("live-1", "SKETCH", Some("3d"));
    assert_eq!(session.set_ui_context(spatial.clone()), Some(updated()));
    assert_eq!(read(&mut session, 5)["sketch_kind"], "3d");
    // Finished: the tab it started from again, the Assembly tab next.
    assert_eq!(session.set_ui_context(solid.clone()), Some(updated()));
    let assembly = context("live-1", "ASSEMBLY", None);
    assert_eq!(session.set_ui_context(assembly.clone()), Some(updated()));
    assert_eq!(read(&mut session, 6), assembly);
    // Unsubscribed: quiet again, the reads still current.
    subscription(&mut session, 7, "resources/unsubscribe");
    assert!(session.set_ui_context(solid.clone()).is_none());
    assert_eq!(read(&mut session, 8), solid);
}

#[test]
fn another_design_or_none_changes_the_context_and_notifies() {
    let mut session = ready_live();
    subscription(&mut session, 2, "resources/subscribe");
    let first = context("live-1", "ASSEMBLY", None);
    assert_eq!(session.set_ui_context(first.clone()), Some(updated()));
    // The connection goes on in another design on the same tab: its handle
    // alone tells them apart, and that is a change.
    let second = context("live-2", "ASSEMBLY", None);
    assert_eq!(session.set_ui_context(second.clone()), Some(updated()));
    assert_eq!(read(&mut session, 3), second);
    // Its design closed and no other open: no design.
    assert_eq!(session.set_ui_context(no_design()), Some(updated()));
    assert_eq!(read(&mut session, 4), no_design());
    assert!(session.set_ui_context(no_design()).is_none());
    // A design open again.
    assert_eq!(session.set_ui_context(first.clone()), Some(updated()));
    assert_eq!(read(&mut session, 5), first);
}

#[test]
fn a_reconnected_client_reads_the_current_context_without_subscribing_again() {
    // A new connection (the bridge reconnected) is a new session: the
    // application gives it the context before its first message, and its
    // subscription comes back only when the client (or the bridge) sends it.
    let mut session = ready_live();
    let current = context("live-1", "SKETCH", Some("2d"));
    assert!(session.set_ui_context(current.clone()).is_none());
    assert_eq!(read(&mut session, 2), current);
    subscription(&mut session, 3, "resources/subscribe");
    assert_eq!(
        session.set_ui_context(context("live-1", "SOLID", None)),
        Some(updated())
    );
}

#[test]
fn the_headless_server_has_no_working_context() {
    let mut session = Session::new(DeferredBackend);
    assert!(
        session
            .handle(initialize())
            .unwrap()
            .get("result")
            .is_some()
    );
    assert!(session.handle(initialized()).is_none());
    let list = session
        .handle(request(2, "resources/list", json!({})))
        .unwrap();
    assert!(
        list["result"]["resources"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["uri"] != UI_CONTEXT_URI)
    );
    let read = session
        .handle(request(3, "resources/read", json!({"uri": UI_CONTEXT_URI})))
        .unwrap();
    assert_eq!(read["error"]["code"], -32002);
    let subscribe = session
        .handle(request(
            4,
            "resources/subscribe",
            json!({"uri": UI_CONTEXT_URI}),
        ))
        .unwrap();
    assert_eq!(subscribe["error"]["code"], -32601);
}
