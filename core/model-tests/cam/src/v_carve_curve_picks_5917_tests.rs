// SPDX-License-Identifier: MIT
//! A V-Carve's picked sketch curves (mitcad#5917), as a Pocket's and a
//! Contour's (mitcad#5835): an outline crossing itself, an open chain and
//! overlapping outlines whose nesting is in doubt are left out in words,
//! with the sketch repair that mends them, while the valid areas are
//! carved; a letter's counter is a hole in it; overlapping strokes that
//! are clear are carved each within its own outline; with nothing valid
//! left the V-Carve fails with the reason. On the mock kernel: a 40 x 30
//! block 10 high, the curves in a sketch on its plane (F3), carved from
//! Top 0 with a 90-degree engraver with a sharp tip.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

const CROSSES_ITSELF: &str = "An outline of the picked sketch curves crosses itself";
const OPEN: &str = "An open chain of the picked sketch curves is left out";
const AMBIGUOUS: &str =
    "Overlapping outlines of the picked sketch curves have outlines nested with them";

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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// The block, the sketch F3 with lines along these corner lists (each
/// closed when its last corner is its first), a router with a 6 mm
/// 90-degree engraver with a sharp tip (1) and a setup whose stock's top
/// is the block's: the lines' ids, list by list.
fn design(polylines: &[&[[f64; 2]]]) -> (Document<MockKernel>, Vec<Vec<String>>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
        ]),
    );
    let mut ids = Vec::new();
    for corners in polylines {
        let mut list = Vec::new();
        for w in corners.windows(2) {
            let made = command(
                &mut doc,
                json!({"cmd": "sketch.add_line", "sketch": "F3", "start": w[0], "end": w[1]}),
            );
            let line = made["entities"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .find(|e| e.starts_with('c'))
                .unwrap_or_else(|| panic!("no line in {made}"))
                .to_owned();
            list.push(line);
        }
        ids.push(list);
    }
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [
                {"number": 1, "name": "90 degree engraver", "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 0},
                 "diameter": 6, "flute_length": 6, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    (doc, ids)
}

/// A V-Carve of the curves from Z 0, generated: its entry in
/// `cam_generate`'s answer, and the ends of its cutting moves below the
/// top.
fn carved(doc: &mut Document<MockKernel>, curves: &[String]) -> (Value, Vec<[f64; 3]>) {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "v_carve"}, "tool": 1,
            "inputs": [{"kind": "curves", "sketch": "F3", "curves": curves}],
            "depths": {"top": 0}}}),
    );
    let answer = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = answer["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = paths["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    let cuts = path["toolpath"]["moves"]
        .as_array()
        .map(|moves| {
            moves
                .iter()
                .filter(|m| m["kind"] != json!("rapid"))
                .map(|m| {
                    let to = &m["to"];
                    [number(&to[0]), number(&to[1]), number(&to[2])]
                })
                .filter(|p| p[2] < -1e-9)
                .collect()
        })
        .unwrap_or_default();
    (op, cuts)
}

fn notes(op: &Value) -> Vec<String> {
    op["notes"]
        .as_array()
        .map(|n| {
            n.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn deepest(cuts: &[[f64; 3]]) -> f64 {
    cuts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min)
}

/// Whether the point at depth `-p[2]` has the cone within the rectangle
/// `lo`..`hi` (its radius at the top is the depth, within 0.011 mm).
fn within(p: [f64; 3], lo: [f64; 2], hi: [f64; 2]) -> bool {
    let d = -p[2] - 0.011;
    p[0] >= lo[0] + d && p[0] <= hi[0] - d && p[1] >= lo[1] + d && p[1] <= hi[1] - d
}

/// Whether the cone at the point stays out of the rectangle `lo`..`hi`:
/// the point at least its depth from it (within 0.011 mm).
fn clear_of(p: [f64; 3], lo: [f64; 2], hi: [f64; 2]) -> bool {
    let dx = (lo[0] - p[0]).max(p[0] - hi[0]).max(0.0);
    let dy = (lo[1] - p[1]).max(p[1] - hi[1]).max(0.0);
    dx.hypot(dy) >= -p[2] - 0.011
}

/// A closed rectangle's corners.
fn rectangle(lo: [f64; 2], hi: [f64; 2]) -> Vec<[f64; 2]> {
    vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]], lo]
}

/// A 20 x 2 mm stroke.
const STROKE: ([f64; 2], [f64; 2]) = ([2.0, 2.0], [22.0, 4.0]);
/// A 10 mm square letter with a 6 mm counter: a 2 mm ring.
const RING: ([f64; 2], [f64; 2]) = ([26.0, 2.0], [36.0, 12.0]);
const COUNTER: ([f64; 2], [f64; 2]) = ([28.0, 4.0], [34.0, 10.0]);
const BOW_TIE: &[[f64; 2]] = &[[2.0, 8.0], [8.0, 14.0], [8.0, 8.0], [2.0, 14.0], [2.0, 8.0]];
const OPEN_LINE: &[[f64; 2]] = &[[2.0, 20.0], [12.0, 20.0]];
/// Two squares overlapping, and a small one inside both: a hole of which?
const OVERLAP_A: ([f64; 2], [f64; 2]) = ([14.0, 16.0], [22.0, 24.0]);
const OVERLAP_B: ([f64; 2], [f64; 2]) = ([18.0, 20.0], [26.0, 28.0]);
const IN_BOTH: ([f64; 2], [f64; 2]) = ([19.0, 21.0], [21.0, 23.0]);

#[test]
fn mixed_valid_and_invalid_outlines_carve_the_valid_ones_with_notes_in_words() {
    let stroke = rectangle(STROKE.0, STROKE.1);
    let ring = rectangle(RING.0, RING.1);
    let counter = rectangle(COUNTER.0, COUNTER.1);
    let a = rectangle(OVERLAP_A.0, OVERLAP_A.1);
    let b = rectangle(OVERLAP_B.0, OVERLAP_B.1);
    let in_both = rectangle(IN_BOTH.0, IN_BOTH.1);
    let (mut doc, ids) = design(&[
        &stroke, &ring, &counter, BOW_TIE, OPEN_LINE, &a, &b, &in_both,
    ]);
    let (op, cuts) = carved(&mut doc, &ids.concat());
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let said = notes(&op);
    assert!(
        said.iter()
            .any(|n| n.starts_with(CROSSES_ITSELF) && n.contains("Merge Regions")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|n| n.starts_with(OPEN) && n.contains("Join Open Ends")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|n| n.starts_with(AMBIGUOUS) && n.contains("Merge Regions")),
        "{said:?}"
    );
    // Each reason once.
    for prefix in [CROSSES_ITSELF, OPEN, AMBIGUOUS] {
        assert_eq!(
            said.iter().filter(|n| n.starts_with(prefix)).count(),
            1,
            "{said:?}"
        );
    }
    // The stroke and the ring are carved, the cone within their walls:
    // none of it in the counter, the bow tie, along the open line or in
    // the overlapping squares.
    let in_stroke = |p: &[f64; 3]| within(*p, STROKE.0, STROKE.1);
    let in_ring = |p: &[f64; 3]| within(*p, RING.0, RING.1) && clear_of(*p, COUNTER.0, COUNTER.1);
    let stroke_cuts: Vec<[f64; 3]> = cuts.iter().copied().filter(in_stroke).collect();
    assert!(cuts.iter().any(in_ring), "{cuts:?}");
    for p in &cuts {
        assert!(in_stroke(p) || in_ring(p), "{p:?}");
    }
    // The 2 mm stroke 1 mm deep; the 2 mm ring at most as deep as the
    // circle inscribed in its corners, between the outer walls and the
    // counter's corner (2 (2 - sqrt 2), about 1.17 mm).
    assert!(
        (deepest(&stroke_cuts) + 1.0).abs() < 1e-6,
        "{}",
        deepest(&stroke_cuts)
    );
    assert!(deepest(&cuts) > -1.18, "{}", deepest(&cuts));
}

#[test]
fn nothing_valid_left_fails_with_the_reason() {
    let (mut doc, ids) = design(&[BOW_TIE]);
    let (op, _) = carved(&mut doc, &ids[0]);
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert!(
        op["error"].as_str().unwrap().starts_with(CROSSES_ITSELF),
        "{op}"
    );
    let (mut doc, ids) = design(&[OPEN_LINE]);
    let (op, _) = carved(&mut doc, &ids[0]);
    assert_eq!(op["state"], json!("failed"), "{op}");
    let error = op["error"].as_str().unwrap();
    assert!(
        error.starts_with(OPEN) && error.contains("Join Open Ends"),
        "{op}"
    );
    let a = rectangle(OVERLAP_A.0, OVERLAP_A.1);
    let b = rectangle(OVERLAP_B.0, OVERLAP_B.1);
    let in_both = rectangle(IN_BOTH.0, IN_BOTH.1);
    let (mut doc, ids) = design(&[&a, &b, &in_both]);
    let (op, _) = carved(&mut doc, &ids.concat());
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert!(op["error"].as_str().unwrap().starts_with(AMBIGUOUS), "{op}");
}

#[test]
fn overlapping_strokes_are_carved_each_within_its_own_outline() {
    // A plus of two 2 mm strokes, as a font's overlapping strokes: no
    // note, both carved.
    let across = ([5.0, 10.0], [25.0, 12.0]);
    let up = ([14.0, 5.0], [16.0, 25.0]);
    let (mut doc, ids) = design(&[&rectangle(across.0, across.1), &rectangle(up.0, up.1)]);
    let (op, cuts) = carved(&mut doc, &ids.concat());
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    assert!(notes(&op).is_empty(), "{op}");
    assert!((deepest(&cuts) + 1.0).abs() < 1e-6, "{}", deepest(&cuts));
    // Cuts out along each stroke, beyond the other one.
    assert!(cuts.iter().any(|p| p[0] < 12.0), "{cuts:?}");
    assert!(cuts.iter().any(|p| p[1] > 14.0), "{cuts:?}");
    for p in &cuts {
        assert!(
            within(*p, across.0, across.1) || within(*p, up.0, up.1),
            "{p:?}"
        );
    }
}
