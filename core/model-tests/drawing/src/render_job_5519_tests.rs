// SPDX-License-Identifier: MIT
//! `model_render` as a model job (mitcad#5519): the live server draws its
//! picture on the model's worker thread with the job's monitor attached to
//! the document. With a monitor that is not cancelled the picture and its
//! camera are those drawn without one, and the job's progress counts the
//! placements; a cancelled job stops the shaded picture and the line art
//! before any body is meshed or projected, failing as cancelled; a cancel
//! of the memory guard fails with its reason. The window's side (the
//! progress, its Cancel and the client's cancel) is the UI test
//! `tools/ui-mcp-long-render-test.sh`.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::preview::RenderArgs;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ModelError, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A 20 x 20 x 20 block on a rectangle on XY at `x`, its sketch `sketch`.
fn add_block(doc: &mut Document<MockKernel>, sketch: &str, x: f64) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
}

/// Two blocks side by side.
fn blocks() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    add_block(&mut doc, "F1", 0.0);
    add_block(&mut doc, "F3", 40.0);
    doc
}

fn args(arguments: Value) -> RenderArgs {
    RenderArgs::from_json(&arguments).unwrap_or_else(|e| panic!("{arguments}: {e}"))
}

fn calls(doc: &Document<MockKernel>, name: &str) -> usize {
    doc.kernel().calls.borrow().get(name).copied().unwrap_or(0)
}

fn monitor(doc: &mut Document<MockKernel>) -> Arc<RecomputeMonitor> {
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(monitor.clone()));
    monitor
}

#[test]
fn a_picture_in_a_job_is_the_picture_without_one() {
    let arguments = json!({"view": "iso", "size": [160, 120]});
    let mut doc = blocks();
    let alone = doc
        .render_preview(&args(arguments.clone()), Some(200_000))
        .unwrap();
    let job = monitor(&mut doc);
    let in_job = doc
        .render_preview(&args(arguments.clone()), Some(200_000))
        .unwrap();
    // The same picture, camera and fields.
    assert_eq!(in_job.full, alone.full);
    assert_eq!(in_job.camera, alone.camera);
    assert_eq!(in_job.bodies, alone.bodies);
    assert_eq!(in_job.warnings, alone.warnings);
    assert_eq!(in_job.bodies.len(), 2);
    // The job's progress went through the placements, naming the body.
    let progress = job.progress();
    assert_eq!(progress.total, 2, "{progress:?}");
    assert_eq!(progress.position, 1, "{progress:?}");
    assert!(!progress.feature.is_empty(), "{progress:?}");
    assert!(!progress.cancelled);
    // The line art too.
    let svg = json!({"view": "top", "size": [200, 100], "format": "svg"});
    let lines_in_job = doc.render_lines(&args(svg.clone())).unwrap();
    doc.set_monitor(None);
    let lines_alone = doc.render_lines(&args(svg)).unwrap();
    assert_eq!(lines_in_job.svg, lines_alone.svg);
    assert_eq!(lines_in_job.camera, lines_alone.camera);
}

#[test]
fn a_cancelled_job_stops_the_picture_before_any_body() {
    let mut doc = blocks();
    let job = monitor(&mut doc);
    job.cancel();
    let meshed = calls(&doc, "face_meshes");
    let error = doc
        .render_preview(&args(json!({"view": "iso", "size": [160, 120]})), None)
        .unwrap_err();
    assert!(matches!(error, ModelError::Cancelled), "{error}");
    assert_eq!(error.to_string(), "the computation was canceled");
    assert_eq!(calls(&doc, "face_meshes"), meshed, "no body was meshed");
    // The line art stops before its projection.
    let projected = calls(&doc, "project_view");
    let error = doc
        .render_lines(&args(
            json!({"view": "top", "size": [200, 100], "format": "svg"}),
        ))
        .unwrap_err();
    assert!(matches!(error, ModelError::Cancelled), "{error}");
    assert_eq!(
        calls(&doc, "project_view"),
        projected,
        "nothing was projected"
    );
    // Without the job the document draws again.
    doc.set_monitor(None);
    assert!(
        doc.render_preview(&args(json!({"view": "iso", "size": [160, 120]})), None)
            .is_ok()
    );
}

#[test]
fn the_memory_guard_stops_the_picture_with_its_reason() {
    let mut doc = blocks();
    let job = monitor(&mut doc);
    job.cancel_because("the computation was stopped: memory is running out");
    let error = doc
        .render_preview(&args(json!({"view": "iso", "size": [160, 120]})), None)
        .unwrap_err();
    assert!(matches!(error, ModelError::Invalid(_)), "{error}");
    assert!(
        error.to_string().contains("memory is running out"),
        "{error}"
    );
}
