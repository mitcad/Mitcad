// SPDX-License-Identifier: MIT
//! The finer ISO metric pitches of ISO 261's clause 5.4 (mitcad#7006), with
//! the mock kernel: the `thread_sizes` query that fills the Thread, Hole
//! and Turn Threading panels lists them, each size's first designation as
//! before; an M10x0.5 thread on a Ø10 rod and an M10x0.5 tapped hole have
//! the basic profile's diameters and keep them through save and reopen; the
//! sizes past the clause's limits are neither listed nor taken. The whole
//! set and its rule: `core/model-leaves/src/features/thread_table.rs`'s tests.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A rod of `diameter` 9 long (Sketch1 F1, Extrude1 F2).
fn rod(diameter: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": diameter}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 9}, "operation": "new_body"}}),
    );
    doc
}

/// Thread1 (F3): a cosmetic thread on the rod's round face.
fn thread_def(designation: &str) -> Value {
    json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
           "thread": {"designation": designation, "class": "6g"}})
}

/// Hole1 (F3): a tapped hole through the rod along its axis.
fn tapped_hole_def(designation: &str, drill: f64) -> Value {
    json!({"type": "hole",
           "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
           "diameter": drill, "flip": true,
           "extent": {"type": "distance", "depth": 9},
           "thread": {"designation": designation, "class": "6H"}})
}

/// Asserts that F3 is built and its one thread is `designation` with these
/// diameters.
fn assert_listed(doc: &Document<MockKernel>, designation: &str, major: f64, pitch: f64) {
    assert_eq!(
        doc.status(FeatureUid(3)),
        Some(&FeatureStatus::Ok),
        "{designation}"
    );
    let threads = query(doc, json!({"query": "threads"}));
    assert_eq!(threads.as_array().map(Vec::len), Some(1), "{threads}");
    let thread = &threads[0];
    assert_eq!(thread["standard"], "iso_metric", "{thread}");
    assert_eq!(thread["designation"], designation, "{thread}");
    assert_eq!(thread["major_diameter"], json!(major), "{thread}");
    assert_eq!(thread["pitch"], json!(pitch), "{thread}");
    let minor = thread["minor_diameter"].as_f64().unwrap();
    assert!(
        (minor - (major - 1.082532 * pitch)).abs() < 2e-6,
        "{thread}"
    );
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

#[test]
fn the_panels_size_table_lists_the_finer_pitches_last() {
    let doc = Document::new(MockKernel::default());
    let table = query(
        &doc,
        json!({"query": "thread_sizes", "standard": "iso_metric"}),
    );
    let sizes = table["standards"][0]["sizes"].as_array().unwrap();
    let count: usize = sizes
        .iter()
        .map(|s| s["designations"].as_array().unwrap().len())
        .sum();
    assert_eq!(count, 328);
    for (name, wanted) in [
        ("10", "M10x1.5 M10x1.25 M10x1 M10x0.75 M10x0.5"),
        ("12", "M12x1.75 M12x1.5 M12x1.25 M12x1 M12x0.75 M12x0.5"),
        ("24", "M24x3 M24x2 M24x1.5 M24x1 M24x0.75"),
        ("35", "M35x1.5"),
        ("38", "M38x1.5 M38x1"),
        ("50", "M50x3 M50x2 M50x1.5 M50x1 M50x0.75"),
        ("160", "M160x6 M160x4 M160x3 M160x2"),
        ("220", "M220x6 M220x4 M220x3"),
    ] {
        let size = sizes.iter().find(|s| s["size"] == name).unwrap();
        let wanted: Vec<&str> = wanted.split(' ').collect();
        assert_eq!(size["designations"], json!(wanted), "{size}");
    }
}

#[test]
fn an_m10x0_5_thread_and_tapped_hole_have_the_basic_profile() {
    let near = |value: f64, wanted: f64| (value - wanted).abs() < 1e-6;
    let mut threaded = rod(10.0);
    command(
        &mut threaded,
        json!({"cmd": "add_feature", "def": thread_def("M10x0.5")}),
    );
    let mut tapped = rod(20.0);
    command(
        &mut tapped,
        json!({"cmd": "add_feature", "def": tapped_hole_def("M10x0.5", 9.458734)}),
    );
    for doc in [&threaded, &tapped, &reopened(&threaded), &reopened(&tapped)] {
        assert_listed(doc, "M10x0.5", 10.0, 0.5);
        let threads = query(doc, json!({"query": "threads"}));
        let minor = threads[0]["minor_diameter"].as_f64().unwrap();
        assert!(near(minor, 9.458734), "{threads}");
    }
}

#[test]
fn the_reported_sizes_are_taken_and_those_past_the_limits_refused() {
    for (designation, major, pitch) in [
        ("M12x0.5", 12.0, 0.5),
        ("M12x0.75", 12.0, 0.75),
        ("M38x1", 38.0, 1.0),
        ("M50x1", 50.0, 1.0),
        ("M160x2", 160.0, 2.0),
    ] {
        let mut doc = rod(major);
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": thread_def(designation)}),
        );
        assert_listed(&doc, designation, major, pitch);
        let mut doc = rod(2.0 * major);
        command(
            &mut doc,
            json!({"cmd": "add_feature",
                   "def": tapped_hole_def(designation, major - 1.082532 * pitch)}),
        );
        assert_listed(&doc, designation, major, pitch);
    }
    for (designation, major) in [
        ("M24x0.5", 24.0),
        ("M35x0.75", 35.0),
        ("M160x1.5", 160.0),
        ("M220x2", 220.0),
    ] {
        let mut doc = rod(major);
        let refused =
            doc.command(&json!({"cmd": "add_feature", "def": thread_def(designation)}).to_string());
        assert!(
            refused.is_err() || doc.status(FeatureUid(3)) != Some(&FeatureStatus::Ok),
            "{designation}"
        );
    }
}
