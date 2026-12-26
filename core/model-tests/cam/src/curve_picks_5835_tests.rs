// SPDX-License-Identifier: MIT
//! A Pocket's and a Contour's picked sketch curves that do not make valid
//! areas (mitcad#5835): an outline crossing itself, outlines crossing each
//! other (with a counter nested in one of them) and an open chain are
//! named in words, with the sketch repair that mends them, and left out
//! while the valid outlines are cut; with nothing valid left the operation
//! fails with the reason. On the mock kernel's 40 x 30 x 10 box, the
//! curves in a sketch on XY.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const CROSSES_ITSELF: &str = "An outline of the picked sketch curves crosses itself";
const CROSS_EACH_OTHER: &str = "Outlines of the picked sketch curves cross each other";
const OPEN: &str = "An open chain of sketch curves is left out";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The box, a router with a 2 mm end mill, a setup round the box and the
/// sketch F2 with lines along these corner lists (each closed when its
/// last corner is its first): the lines' ids, list by list.
fn design(polylines: &[&[[f64; 2]]]) -> (Document<MockKernel>, Vec<Vec<String>>) {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "sketch.create"},
        ]),
    );
    let mut ids = Vec::new();
    for corners in polylines {
        let mut list = Vec::new();
        for w in corners.windows(2) {
            let made = command(
                &mut doc,
                json!({"cmd": "sketch.add_line", "sketch": "F2", "start": w[0], "end": w[1]}),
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
                {"number": 1, "name": "2 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 2,
                 "flute_length": 8, "length": 20,
                 "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    (doc, ids)
}

/// The operation generated: its entry in `cam_generate`'s answer.
fn generated(doc: &mut Document<MockKernel>, kind: Value, curves: &[String]) -> Value {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": kind, "tool": 1,
            "inputs": [{"kind": "curves", "sketch": "F2", "curves": curves}],
            "depths": {"bottom": -2}}}),
    );
    let answer = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    answer["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone()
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

const SQUARE: &[[f64; 2]] = &[
    [5.0, 5.0],
    [15.0, 5.0],
    [15.0, 15.0],
    [5.0, 15.0],
    [5.0, 5.0],
];
const BOW_TIE: &[[f64; 2]] = &[
    [20.0, 5.0],
    [30.0, 15.0],
    [30.0, 5.0],
    [20.0, 15.0],
    [20.0, 5.0],
];
const OPEN_LINE: &[[f64; 2]] = &[[5.0, 22.0], [15.0, 22.0]];

#[test]
fn a_pocket_cuts_the_valid_outline_and_names_the_others() {
    let (mut doc, ids) = design(&[SQUARE, BOW_TIE, OPEN_LINE]);
    let all: Vec<String> = ids.concat();
    let op = generated(&mut doc, json!({"type": "pocket"}), &all);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let said = notes(&op);
    assert!(
        said.iter().any(|n| n.starts_with(CROSSES_ITSELF)),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|n| n.starts_with(OPEN) && n.contains("Join Open Ends")),
        "{said:?}"
    );
    assert!(said.iter().any(|n| n.contains("Merge Regions")), "{said:?}");
    // Only the square is cut: the 2 mm mill's centre 1 mm inside it.
    let paths: Value = serde_json::from_str(
        &doc.query(&json!({"query": "cam_toolpaths", "setup": 1}).to_string())
            .unwrap(),
    )
    .unwrap();
    let ends: Vec<[f64; 3]> = paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| [0usize, 1, 2].map(|k| m["to"][k].as_f64().unwrap()))
        .filter(|p| p[2] < -1e-6)
        .collect();
    assert!(!ends.is_empty());
    for p in &ends {
        assert!(
            p[..2]
                .iter()
                .all(|x| (6.0 - 1e-6..=14.0 + 1e-6).contains(x)),
            "a cut outside the square at {p:?}"
        );
    }
}

#[test]
fn nothing_valid_left_fails_with_the_reason() {
    // The bow tie alone.
    let (mut doc, ids) = design(&[BOW_TIE]);
    let op = generated(&mut doc, json!({"type": "pocket"}), &ids[0]);
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert!(
        op["error"].as_str().unwrap().starts_with(CROSSES_ITSELF),
        "{op}"
    );
    // Two squares crossing each other, a counter inside the first: all
    // three left out together.
    let (mut doc, ids) = design(&[
        SQUARE,
        &[
            [10.0, 10.0],
            [20.0, 10.0],
            [20.0, 20.0],
            [10.0, 20.0],
            [10.0, 10.0],
        ],
        &[[6.0, 6.0], [8.0, 6.0], [8.0, 8.0], [6.0, 8.0], [6.0, 6.0]],
    ]);
    let all: Vec<String> = ids.concat();
    let op = generated(&mut doc, json!({"type": "pocket"}), &all);
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert!(
        op["error"].as_str().unwrap().starts_with(CROSS_EACH_OTHER),
        "{op}"
    );
    // A Contour outside them as well.
    let op = generated(
        &mut doc,
        json!({"type": "contour", "side": "outside"}),
        &all,
    );
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert!(
        op["error"].as_str().unwrap().starts_with(CROSS_EACH_OTHER),
        "{op}"
    );
}

#[test]
fn valid_outlines_are_cut_as_before_and_an_open_chain_alone_still_asks_for_stock_contours() {
    let (mut doc, ids) = design(&[SQUARE]);
    let op = generated(&mut doc, json!({"type": "pocket"}), &ids[0]);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    assert!(notes(&op).is_empty(), "{op}");
    let (mut doc, ids) = design(&[OPEN_LINE]);
    let op = generated(&mut doc, json!({"type": "pocket"}), &ids[0]);
    assert_eq!(op["state"], json!("failed"), "{op}");
    assert!(
        op["error"]
            .as_str()
            .unwrap()
            .contains("tick Stock Contours"),
        "{op}"
    );
}
