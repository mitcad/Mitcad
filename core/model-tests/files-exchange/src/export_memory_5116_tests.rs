// SPDX-License-Identifier: MIT
//! Mesh exports of large designs (mitcad#5116): the memory guard of model
//! commands stops an export between bodies, before the process runs out of
//! memory, with its reason and no file written.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::test_support::block;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

/// What the memory guard says when it stops a command.
const LOW: &str =
    "the operation ran out of memory at 5.9 GiB of 6.0 GiB (memory the system has left)";

#[test]
fn a_cancelled_monitor_stops_mesh_exports_with_its_reason() {
    let mut b = block();
    let dir = mitcad_model::testing::unique_temp_dir("export-5116-stopped");
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel_because(LOW);
    b.doc.set_monitor(Some(Arc::clone(&monitor)));
    for (format, extra) in [
        ("stl", json!({})),
        ("stl", json!({"ascii": true})),
        ("stl", json!({"on_bed": true})),
        ("3mf", json!({})),
        ("3mf", json!({"on_bed": true, "center": true, "drop": true})),
        ("3mf", json!({"dialect": "bambu_studio", "center": true})),
        // Written by the kernel, stopped before it is handed the bodies.
        ("obj", json!({})),
        ("step", json!({})),
    ] {
        let path = dir.join(format!("stopped.{format}"));
        let mut export = json!({"cmd": "export", "path": path, "format": format,
                                "visible": true, "refinement": "medium"});
        for (key, value) in extra.as_object().unwrap() {
            export[key] = value.clone();
        }
        let error = command(&mut b.doc, export.clone()).unwrap_err();
        assert!(error.contains(LOW), "{export}: {error}");
        // (The mock kernel writes an OBJ file into its record.)
        assert!(!path.exists(), "{export}: a file was written");
        assert!(b.doc.kernel().written.borrow().is_empty(), "{export}");
    }
    // A monitor not cancelled lets them through.
    b.doc.set_monitor(Some(Arc::new(RecomputeMonitor::new())));
    for format in ["stl", "3mf", "obj"] {
        let path = dir.join(format!("written.{format}"));
        command(
            &mut b.doc,
            json!({"cmd": "export", "path": path, "format": format, "visible": true}),
        )
        .unwrap();
        if format == "obj" {
            assert_eq!(b.doc.kernel().written.borrow().len(), 1);
        } else {
            assert!(path.exists(), "{format}");
        }
    }
    b.doc.set_monitor(None);
}
