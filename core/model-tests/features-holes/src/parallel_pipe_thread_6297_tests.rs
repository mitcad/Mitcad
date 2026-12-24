// SPDX-License-Identifier: MIT
//! ISO 7-1's parallel internal pipe thread Rp (mitcad#6297), with the mock
//! kernel: an Rp 1/2 tapped hole, cosmetic and modelled, has the standard's
//! diameters (major 20.955, minor 18.631, 14 threads an inch) and parallel
//! walls; the `thread_sizes` query offers Rp 1/16 to Rp 6 for holes only,
//! and on a shaft an Rp is refused with words that name R. The modelled
//! hole's volume is in tools/cli/tests/parallel_pipe_thread.json.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The rod's round face: circle c1 extruded by Extrude1 (F2).
const SIDE: &str = "F2:side(c1)";
/// The wall of Hole1 (F3) in the rod.
const BORE: &str = "F3:hole0.wall";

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

/// A rod of `diameter` 20 long (Sketch1 F1, Extrude1 F2).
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
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    doc
}

/// Adds a hole along the rod's axis, 20 deep, tapped with `thread`.
fn tap(doc: &mut Document<MockKernel>, thread: Value) -> FeatureStatus {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "hole",
               "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
               "diameter": 5, "flip": true,
               "extent": {"type": "distance", "depth": 20}, "thread": thread}}),
    );
    doc.status(FeatureUid(3)).cloned().expect("recomputed")
}

/// What the mock kernel was last asked for whose text starts with `kind`.
fn last_spec(doc: &Document<MockKernel>, kind: &str) -> Option<String> {
    let specs = doc.kernel().specs.borrow();
    specs.iter().rev().find(|s| s.starts_with(kind)).cloned()
}

#[test]
fn an_rp_hole_has_the_standards_diameters_and_parallel_walls() {
    for modeled in [false, true] {
        let mut doc = rod(40.0);
        let state = tap(
            &mut doc,
            json!({"standard": "iso_parallel", "designation": "Rp 1/2", "class": "Standard",
                   "modeled": modeled}),
        );
        assert_eq!(state, FeatureStatus::Ok, "modeled {modeled}");

        // The bore is the minor diameter, whatever the hole's own.
        let hole = last_spec(&doc, "hole ").expect("a hole");
        assert!(hole.contains("diameter 18.631528 "), "{hole}");
        // Modelled, the thread is cut on the 55-degree profile, without a
        // taper; cosmetic, nothing is cut.
        let cut = last_spec(&doc, "thread ");
        if modeled {
            let cut = cut.expect("a thread cut");
            assert!(cut.starts_with(&format!("thread {BORE} pitch ")), "{cut}");
            assert!(cut.contains("diameters 20.9550/18.6315/19.7933 "), "{cut}");
            assert!(cut.contains(" flanks 27.5000 deg"), "{cut}");
            assert!(!cut.contains("taper"), "{cut}");
        } else {
            assert_eq!(cut, None);
        }

        let threads = query(&doc, json!({"query": "threads"}));
        assert_eq!(threads.as_array().map(Vec::len), Some(1), "{threads}");
        let thread = &threads[0];
        for (key, wanted) in [
            ("face", json!(BORE)),
            ("standard", json!("iso_parallel")),
            ("designation", json!("Rp 1/2")),
            ("internal", json!(true)),
            ("modeled", json!(modeled)),
        ] {
            assert_eq!(thread[key], wanted, "{key}: {thread}");
        }
        for (key, wanted) in [
            ("major_diameter", 20.955),
            ("minor_diameter", 18.631),
            ("pitch", 25.4 / 14.0),
        ] {
            let value = thread[key].as_f64().unwrap();
            assert!((value - wanted).abs() < 1e-3, "{key}: {thread}");
        }
        assert!(thread.get("taper").is_none(), "{thread}");

        // Kept by the design file.
        let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        let saved = query(&opened, json!({"query": "feature", "uid": "F3"}))["def"].clone();
        assert_eq!(saved["thread"]["standard"], "iso_parallel", "{saved}");
        assert_eq!(saved["thread"]["designation"], "Rp 1/2", "{saved}");
    }
}

#[test]
fn an_rp_thread_is_offered_and_made_inside_only() {
    // The panels' table: Rp 1/16 to Rp 6, for holes.
    let mut doc = rod(20.955);
    let table = query(
        &doc,
        json!({"query": "thread_sizes", "standard": "iso_parallel"}),
    );
    let listed = &table["standards"][0];
    assert_eq!(listed["title"], "ISO Parallel Pipe Threads (Rp)");
    assert_eq!(listed["internal_only"], true, "{listed}");
    let sizes = listed["sizes"].as_array().unwrap();
    assert_eq!(sizes.len(), 15);
    assert_eq!(sizes[0]["designations"], json!(["Rp 1/16"]));
    assert_eq!(sizes[14]["designations"], json!(["Rp 6"]));
    assert!(sizes.iter().all(|s| s.get("tap_drill").is_none()));

    // On a shaft it is refused, the outside thread named.
    let thread = |standard: &str, designation: &str| {
        def(
            json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SIDE}],
                    "thread": {"standard": standard, "designation": designation,
                               "class": "Standard"}}),
        )
    };
    let uid = doc
        .add_feature(&thread("iso_parallel", "Rp 1/2"), None)
        .unwrap()
        .uid;
    assert_eq!(
        doc.status(uid).cloned(),
        Some(FeatureStatus::failed(
            "Rp 1/2 is an internal thread; use R 1/2 for a shaft"
        ))
    );
    // And that thread is one of the table.
    doc.edit_feature(uid, &thread("iso_taper", "R 1/2"))
        .unwrap();
    assert_eq!(doc.status(uid).cloned(), Some(FeatureStatus::Ok));

    // It does not taper: that is Rc.
    let mut taper = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SIDE}],
                           "thread": {"standard": "iso_parallel", "designation": "Rp 1/2"}});
    taper["taper"] = json!(true);
    let error = doc.edit_feature(uid, &def(taper)).unwrap_err().to_string();
    assert!(error.contains("only a taper pipe thread"), "{error}");
}
