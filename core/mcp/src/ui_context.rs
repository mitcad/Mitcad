// SPDX-License-Identifier: MIT
//! The desktop's working context over live MCP (mitcad#4989, docs/mcp.md
//! "Working context for controllers"): the resource `mitcad://ui-context`
//! is the toolbar tab shown and whether a sketch is being edited, in the
//! design the connection uses, so that a controller (a macro keypad, a
//! programmable button deck) can switch its command set when the user
//! enters a sketch, goes back to modeling or works on an assembly, without
//! polling `ui_state`. It is read-only and carries no design content: the
//! design's opaque handle, its workspace, the tab and the sketch editing.

use serde_json::{Value, json};

/// The live resource of the working context.
pub const UI_CONTEXT_URI: &str = "mitcad://ui-context";

/// `resources/list`'s row of the working context.
pub(crate) fn resource() -> Value {
    json!({
        "uri": UI_CONTEXT_URI,
        "name": "Working context",
        "description": "The working context of the design this connection uses, for controllers whose buttons follow it: document (the design's handle as document_list gives it, null when no design is open), workspace (DESIGN, SIMULATE, MAKE, DRAWING or RENDER), tab (the toolbar tab shown by its layout name: SOLID, SURFACE, MESH, SHEET PARTS, ASSEMBLY, BUILD, MANAGE, SKETCH while a sketch is edited, SIMULATE_STATIC and the other study types' tabs, MAKE_PRINT, DRAWING, ...), sketch_editing (whether a 2D or 3D sketch is open for editing, also while a command panel is open in it) and sketch_kind (2d, 3d or null). Read-only; no design content. Subscribe to hear of each change: no notification when nothing in it changed.",
        "mimeType": "application/json"
    })
}

/// The context without a design: before the application gave one, and
/// once the design the connection used is closed with no other one open.
pub(crate) fn idle() -> Value {
    json!({
        "document": null,
        "workspace": null,
        "tab": null,
        "sketch_editing": false,
        "sketch_kind": null
    })
}

/// `resources/read`'s result for the working context.
pub(crate) fn contents(state: &Value) -> Value {
    json!({"contents": [{
        "uri": UI_CONTEXT_URI,
        "mimeType": "application/json",
        "text": state.to_string()
    }]})
}
