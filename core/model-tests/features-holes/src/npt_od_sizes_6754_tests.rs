// SPDX-License-Identifier: MIT
//! NPT's sizes 14 OD to 24 OD (ASME B1.20.1, mitcad#6754), with the mock
//! kernel: the `thread_sizes` query that fills the Thread and Hole panels
//! lists them after `12-8 NPT`, and a shaft and a tapped hole of each take
//! the tapered thread, cosmetic and modeled, at the standard's diameters,
//! keep it in the design file and are listed by the `threads` query. The
//! geometry with the real kernel is tools/cli/npt-od-threads-test.py.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const INCH: f64 = 25.4;
const PITCH: f64 = INCH / 8.0;

/// The size, its outside diameter D and the pitch diameters E0 (where a
/// shaft's thread starts) and E0 + L1/16 (a hole's), inches.
const SIZES: [(&str, f64, f64, f64); 5] = [
    ("14", 14.0, 13.775, 13.775 + 1.562 / 16.0),
    ("16", 16.0, 15.7625, 15.7625 + 1.812 / 16.0),
    ("18", 18.0, 17.75, 17.75 + 2.0 / 16.0),
    ("20", 20.0, 19.7375, 19.7375 + 2.125 / 16.0),
    ("24", 24.0, 23.7125, 23.7125 + 2.375 / 16.0),
];

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A rod of `diameter` 30 long (Sketch1 F1, Extrude1 F2).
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
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    doc
}

/// Asserts that F3 cut a thread of `designation` on `face` that starts at
/// the pitch diameter `start` (inches) and tapers 1:16, and that the design
/// file keeps it.
fn assert_threaded(
    doc: &Document<MockKernel>,
    face: &str,
    designation: &str,
    start: f64,
    modeled: bool,
) {
    assert_eq!(
        doc.status(FeatureUid(3)).cloned(),
        Some(FeatureStatus::Ok),
        "{designation} on {face}, modeled {modeled}"
    );
    let spec = doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("thread "))
        .cloned()
        .expect("a thread cut");
    let (pitch, h) = (start * INCH, 0.8 * PITCH);
    let wanted = format!(
        "thread {face} pitch {PITCH} diameters {:.4}/{:.4}/{pitch:.4}",
        pitch + h,
        pitch - h
    );
    assert!(spec.starts_with(&wanted), "{spec}\nwanted {wanted}");
    assert!(spec.contains(" taper 0.0625 "), "{spec}");
    assert_eq!(spec.contains(" cosmetic"), !modeled, "{spec}");

    let threads = query(doc, json!({"query": "threads"}));
    assert_eq!(threads.as_array().map(Vec::len), Some(1), "{threads}");
    for (key, value) in [
        ("feature", json!("F3")),
        ("standard", json!("npt")),
        ("designation", json!(designation)),
        ("modeled", json!(modeled)),
        ("taper", json!(0.0625)),
    ] {
        assert_eq!(threads[0][key], value, "{key}: {threads}");
    }

    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let saved = query(&opened, json!({"query": "feature", "uid": "F3"}))["def"].clone();
    assert_eq!(saved["thread"]["designation"], designation, "{saved}");
}

#[test]
fn a_shaft_and_a_hole_take_npt_14_to_24_od() {
    for (size, outside, external, internal) in SIZES {
        let designation = format!("{size}-8 NPT");
        for modeled in [false, true] {
            let mut doc = rod(outside * INCH);
            command(
                &mut doc,
                json!({"cmd": "add_feature", "def": {"type": "thread",
                       "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
                       "thread": {"standard": "npt", "designation": designation},
                       "taper": true, "modeled": modeled}}),
            );
            assert_threaded(&doc, "F2:side(c1)", &designation, external, modeled);

            let mut doc = rod(outside * INCH + 50.0);
            command(
                &mut doc,
                json!({"cmd": "add_feature", "def": {"type": "hole",
                       "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
                       "diameter": (internal - 0.3) * INCH, "flip": true,
                       "extent": {"type": "distance", "depth": 30},
                       "thread": {"standard": "npt", "designation": designation,
                                  "taper": true, "modeled": modeled}}}),
            );
            assert_threaded(&doc, "F3:hole0.wall", &designation, internal, modeled);
        }
    }
}

#[test]
fn the_panels_size_table_lists_npt_14_to_24_od_last() {
    let doc = Document::new(MockKernel::default());
    let table = query(&doc, json!({"query": "thread_sizes", "standard": "npt"}));
    let sizes = table["standards"][0]["sizes"].as_array().unwrap().clone();
    assert_eq!(sizes.len(), 24);
    assert_eq!(sizes[18]["designations"], json!(["12-8 NPT"]));
    for (entry, (size, outside, _, internal)) in sizes[19..].iter().zip(SIZES) {
        assert_eq!(entry["size"], size);
        assert_eq!(entry["designations"], json!([format!("{size}-8 NPT")]));
        let near = |key: &str, wanted: f64| {
            let value = entry[key].as_f64().unwrap();
            assert!((value - wanted).abs() < 1e-6, "{key} {wanted}: {entry}");
        };
        near("major_diameter", outside * INCH);
        // The minor diameter L2 = (0.8 D + 6.8) P into the hole.
        let l2 = (0.8 * outside + 6.8) / 8.0;
        near("tap_drill", (internal - 0.1 - l2 / 16.0) * INCH);
    }
}
