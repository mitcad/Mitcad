// SPDX-License-Identifier: MIT
//! Mesh exports of large designs (mitcad#5116): the memory guard of model
//! commands stops an export between bodies, before the process runs out
//! of memory, with its reason and no file written; an STL file is written
//! from each body's mesh at its placements as it goes, and is the file of
//! every placed copy.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::exchange::*;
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

#[test]
fn an_stl_file_written_as_it_goes_holds_every_placed_copy() {
    let mut b = block();
    // Body1 in a component placed three times above the XY plane: moved
    // and turned, and two copies moved up.
    b.doc.components_from_bodies(&[b.body]).unwrap();
    command(
        &mut b.doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": "O1", "transform":
               {"translation": [100, 0, 30], "rotation": {"axis": [0, 0, 1], "angle": 0.5}}}),
    )
    .unwrap();
    for z in [50, 120] {
        command(
            &mut b.doc,
            json!({"cmd": "copy_occurrence", "occurrence": "O1",
                   "transform": {"translation": [0, 0, z]}}),
        )
        .unwrap();
    }
    let dir = mitcad_model::testing::unique_temp_dir("export-5116-stl");
    let file = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    // The 3MF file's mesh at its placements: what the STL file must hold,
    // copy after copy.
    let three = file("copies.3mf");
    command(
        &mut b.doc,
        json!({"cmd": "export", "path": three, "bodies": ["Body1"]}),
    )
    .unwrap();
    let model = mitcad_3mf::read(&std::fs::read(&three).unwrap()).unwrap();
    let part = &model.parts[0];
    assert_eq!(part.placements.len(), 3);
    let expected: Vec<[[f64; 3]; 3]> = part
        .placements
        .iter()
        .flat_map(|placement| {
            part.mesh.triangles.iter().map(move |t| {
                t.map(|i| {
                    let v = part.mesh.vertices[i as usize];
                    std::array::from_fn(|r| {
                        (0..3).map(|c| placement.linear[r][c] * v[c]).sum::<f64>()
                            + placement.translation[r]
                    })
                })
            })
        })
        .collect();
    assert_eq!(expected.len(), 36);
    for ascii in [false, true] {
        let stl = file(if ascii {
            "copies-text.stl"
        } else {
            "copies.stl"
        });
        command(
            &mut b.doc,
            json!({"cmd": "export", "path": stl, "bodies": ["Body1"], "ascii": ascii}),
        )
        .unwrap();
        let written = read_stl(&std::fs::read(&stl).unwrap());
        assert_eq!(written.len(), expected.len(), "ascii {ascii}");
        for (k, (got, want)) in written.iter().zip(&expected).enumerate() {
            for (g, w) in got.iter().zip(want) {
                assert!(
                    (0..3).all(|i| (g[i] - w[i]).abs() < 1e-4),
                    "ascii {ascii}, triangle {k}: {got:?}, expected {want:?}"
                );
            }
        }
    }
    // On the bed: the copies together dropped onto it from z 30, as they
    // stand (not turned), none below.
    let bed = file("copies-bed.stl");
    command(
        &mut b.doc,
        json!({"cmd": "export", "path": bed, "bodies": ["Body1"], "on_bed": true, "drop": true,
               "auto_orient": false}),
    )
    .unwrap();
    let lowest = read_stl(&std::fs::read(&bed).unwrap())
        .iter()
        .flatten()
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min);
    assert!(lowest.abs() < 1e-4, "{lowest}");
}
