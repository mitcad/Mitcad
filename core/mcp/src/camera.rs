// SPDX-License-Identifier: MIT
//! Scene-aware navigation over live MCP (mitcad#3224, GitHub
//! mitcad/Mitcad#934; docs/mcp.md "Scene-aware navigation"): the resource
//! `mitcad://camera`, the view's camera as its last drawn frame showed it,
//! with a revision (one more per drawn frame that moved it) and what moved
//! it. The application gives it at most once per drawn frame, so that a
//! subscribed client hears of every change without a backlog.

use serde_json::{Value, json};

/// The live resource of the view's camera.
pub const CAMERA_URI: &str = "mitcad://camera";

/// `resources/list`'s row of the camera resource.
pub(crate) fn resource() -> Value {
    json!({
        "uri": CAMERA_URI,
        "name": "Camera",
        "description": "The 3D view's camera of the design this connection uses, as its last drawn frame showed it (as ui_camera's camera), with revision (one more for each drawn frame that moved it), cause (what moved it: mouse for the user's navigation, command for a view command, a fit or an animation, projection, resize, or mcp for a ui_camera call), own (true when this connection's call moved it), client (the connection's name with mcp), motion (whether a ui_camera stream of poses runs) and document. Subscribe to hear of each change: at most one notification per drawn frame.",
        "mimeType": "application/json"
    })
}

/// The state before the application gave one: no camera yet.
pub(crate) fn idle() -> Value {
    json!({"revision": 0, "camera": null})
}

/// `resources/read`'s result for the camera.
pub(crate) fn contents(state: &Value) -> Value {
    json!({"contents": [{
        "uri": CAMERA_URI,
        "mimeType": "application/json",
        "text": state.to_string()
    }]})
}
