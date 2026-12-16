// SPDX-License-Identifier: MIT
//! Reorient Design on a 3D sketch with a Mirror and a rectangular pattern
//! (mitcad#5038, the follow-up of mitcad#4707), with the mock kernel: the
//! sketch turns with the design (its points keep their places in the
//! sketch and turn in the design), the patterns' references to the
//! design's axes and planes are rewritten to the turned ones, so the
//! copies stay with their originals; one undo step restores it all.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch3d", "uid": uid}).to_string())
            .unwrap_or_else(|e| panic!("{uid}: {e}")),
    )
    .unwrap()
}

fn xyz(value: &Value) -> [f64; 3] {
    let a = value
        .as_array()
        .unwrap_or_else(|| panic!("{value} is not a point"));
    [0, 1, 2].map(|k| a[k].as_f64().unwrap())
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= TOL)
}

/// Each point's local place (`at`) and place in the design (`position`).
fn points(sketch: &Value) -> BTreeMap<String, ([f64; 3], [f64; 3])> {
    sketch["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_owned(),
                (xyz(&p["at"]), xyz(&p["position"])),
            )
        })
        .collect()
}

/// The point copies of instance `index` of pattern `n`: original to copy.
fn copied_points(sketch: &Value, n: usize, index: [u32; 3]) -> Vec<(String, String)> {
    sketch["patterns"][n]["copies"]
        .as_array()
        .unwrap_or_else(|| panic!("{sketch}"))
        .iter()
        .find(|c| c["index"] == json!(index))
        .unwrap_or_else(|| panic!("no copy {index:?}: {sketch}"))["entities"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(from, _)| from.starts_with('p'))
        .map(|(from, to)| (from.clone(), to.as_str().unwrap().to_owned()))
        .collect()
}

/// A line and an arc at different heights in a 3D sketch on XY, in a
/// rectangular pattern along the design's X axis and the sketch's own Z
/// axis and a mirror across the design's YZ plane; the design turned 90
/// degrees about Z. Every point keeps its place in the sketch and turns in
/// the design; the X axis is the Y axis now; each copy is still its
/// original moved 15 mm along the sketch's X (where the design's X was) or
/// mirrored across the sketch's YZ plane.
#[test]
fn reorient_design_keeps_a_3d_sketchs_copies_with_their_originals() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let line = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_line", "sketch": "F1", "start": [10, 2, 0], "end": [20, 4, 6]}),
    );
    let line = line["made"][0].as_str().unwrap().to_owned();
    let arc = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_arc", "sketch": "F1", "mode": "center", "start": [30, 0, 4],
               "end": [26, 4, 4], "center": [26, 0, 4], "normal": [0, 0, 1]}),
    );
    let arc = arc["made"][0].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "sketch3d.rectangular_pattern", "sketch": "F1", "entities": [line, arc],
               "directions": [
                   {"along": {"reference": "x"}, "count": 2, "distance": "15 mm"},
                   {"along": {"frame": "z"}, "count": 2, "distance": "5 mm"}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch3d.mirror", "sketch": "F1", "entities": [line],
               "plane": {"reference": "yz"}}),
    );
    let before = sketch(&doc, "F1");
    let old = points(&before);
    let moved = |p: [f64; 3]| [p[0] + 15.0, p[1], p[2]];
    for (from, to) in copied_points(&before, 0, [1, 0, 0]) {
        assert!(near(old[&to].0, moved(old[&from].0)), "{before}");
    }
    let reply = command(
        &mut doc,
        json!({"cmd": "reorient_design", "axis": "z", "degrees": 90}),
    );
    assert_eq!(reply["turn"], "90 degrees about Z", "{reply}");
    let after = sketch(&doc, "F1");
    assert_eq!(after["failure"], Value::Null, "{after}");
    // The design's X axis is its Y axis now; the sketch's own Z stays.
    assert_eq!(
        after["patterns"][0]["directions"][0]["along"],
        json!({"reference": "y"}),
        "{after}"
    );
    assert_eq!(
        after["patterns"][0]["directions"][1]["along"],
        json!({"frame": "z"})
    );
    assert_ne!(
        after["patterns"][1]["plane"],
        json!({"reference": "yz"}),
        "the mirror plane turned: {after}"
    );
    // Every point, the copies' too, where it was in the sketch, and turned
    // in the design.
    let new = points(&after);
    assert_eq!(new.len(), old.len());
    for (id, (at, position)) in &old {
        let (now_at, now_position) = new[id];
        assert!(near(now_at, *at), "{id}: {now_at:?}, was {at:?}");
        let turned = [-position[1], position[0], position[2]];
        assert!(
            near(now_position, turned),
            "{id}: {now_position:?}, wanted {turned:?}"
        );
    }
    for (from, to) in copied_points(&after, 0, [1, 0, 0]) {
        assert!(near(new[&to].0, moved(new[&from].0)), "{after}");
    }
    for (from, to) in copied_points(&after, 1, [1, 0, 0]) {
        let at = new[&from].0;
        assert!(near(new[&to].0, [-at[0], at[1], at[2]]), "{after}");
    }
    // One undo step.
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = sketch(&doc, "F1");
    assert_eq!(undone["patterns"], before["patterns"]);
    for (id, (_, position)) in points(&undone) {
        assert!(near(position, old[&id].1), "{id}");
    }
}
