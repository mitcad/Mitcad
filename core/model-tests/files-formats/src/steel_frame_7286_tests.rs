// SPDX-License-Identifier: MIT
//! A steel frame in the design file (mitcad#7286), with the mock kernel: a
//! frame with a base plate, a bolted end plate, a coped end and its welds is
//! saved, opened and computed anew, and gives the same plates, copes, lists
//! and welds; what it is saved as again is the same text. A frame without
//! any of them, as the design files of before have it, is written without a
//! word of them and opens as it was.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::steel::*;
use mitcad_model_tests_support::test_library::*;

/// The design written, opened with a kernel of the same settings and
/// computed.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    measure_boxes(&kernel);
    kernel
        .lose
        .borrow_mut()
        .extend(doc.kernel().lose.borrow().iter().cloned());
    let mut opened = Document::from_json(&doc.to_json(), kernel).unwrap();
    opened.set_link_resolver(Some(TestLibrary::new()));
    opened.recompute();
    all_ok(&opened);
    opened
}

/// What the frame's queries tell.
fn told(doc: &Document<MockKernel>) -> Vec<Value> {
    [
        "build_frame_plates",
        "build_end_meets",
        "build_cut_list",
        "build_parts",
        "welds",
    ]
    .into_iter()
    .map(|name| query(doc, json!({"query": name})))
    .collect()
}

/// A column along Y with two rails from its side at x = 20 and one from its
/// middle the other way, and a post beside them.
const LINES: [([f64; 2], [f64; 2]); 5] = [
    ([0.0, -500.0], [0.0, 500.0]),
    ([20.0, 200.0], [620.0, 200.0]),
    ([0.0, -200.0], [-600.0, -200.0]),
    ([2000.0, 0.0], [2000.0, 800.0]),
    ([20.0, 400.0], [620.0, 400.0]),
];

#[test]
fn plates_copes_and_welds_are_the_same_after_saving_and_opening() {
    let mut doc = steel();
    let (_, m) = flat_frame(&mut doc, &LINES);
    run(
        &mut doc,
        "build_frame_plate",
        json!({"kind": "base", "at": [{"component": m[3], "end": "a"}], "thickness": "10 mm",
               "overhang": [40], "corner": "chamfer", "corner_size": 8, "holes": 4,
               "bolt": "M12", "edge_distance": 20}),
    )
    .unwrap();
    run(
        &mut doc,
        "build_frame_plate",
        json!({"kind": "end", "at": [{"component": m[1], "end": "a"}], "thickness": 8,
               "width": 120, "depth": 120, "holes": 4, "bolt": "M5", "edge_distance": 15}),
    )
    .unwrap();
    lose_ends(&doc, &m[2]);
    run(
        &mut doc,
        "build_edit",
        json!({"component": m[2], "joint": {"end": "a", "condition": "cope"}}),
    )
    .unwrap();
    let welds = run(
        &mut doc,
        "build_weld_frame",
        json!({"members": [m[0], m[4]], "bead": "cosmetic", "size": 2}),
    )
    .unwrap();
    assert_eq!(welds["count"], 2, "{welds}");
    let before = told(&doc);
    assert_eq!(before[0]["plates"].as_array().unwrap().len(), 2);
    let opened = reopened(&doc);
    for (before, after) in before.iter().zip(told(&opened)) {
        assert_eq!(*before, after);
    }
    // And once more: the same text.
    assert_eq!(opened.to_json(), doc.to_json());
    // A plate changed in the opened design keeps its place.
    let mut opened = opened;
    let plate = before[0]["plates"][0]["component"].clone();
    let changed = run(
        &mut opened,
        "build_frame_plate",
        json!({"kind": "base", "at": [{"component": plate}], "thickness": 12, "overhang": [40]}),
    )
    .unwrap();
    assert_eq!(changed["plates"][0]["component"], plate, "{changed}");
    assert_eq!(changed["plates"][0]["new"], false, "{changed}");
}

#[test]
fn a_frame_without_them_is_written_and_opened_as_before() {
    let mut doc = steel();
    let (_, m) = flat_frame(&mut doc, &LINES);
    let text = doc.to_json();
    for word in ["frame_plate", "plate_cut", "\"cope\"", "\"plate\""] {
        assert!(!text.contains(word), "{word}");
    }
    let opened = reopened(&doc);
    assert_eq!(opened.to_json(), text);
    let parts = query(&opened, json!({"query": "build_parts"}));
    let first = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == m[0])
        .unwrap();
    for word in ["frame_plate", "frame_plates", "copes"] {
        assert!(first.get(word).is_none(), "{first}");
    }
    let list = query(&opened, json!({"query": "build_cut_list"}));
    for row in list["rows"].as_array().unwrap() {
        assert!(
            row.get("coped").is_none() && row.get("level").is_none(),
            "{row}"
        );
    }
}
