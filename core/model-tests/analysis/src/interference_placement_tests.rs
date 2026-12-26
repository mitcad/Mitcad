// SPDX-License-Identifier: MIT
//! Interference where the design places the bodies (mitcad#2685) on the
//! mock kernel (`MockKernel::box_interferences`: the overlap of the bodies'
//! boxes, moved boxes boxed again): three cubes in sibling components whose
//! overlapping pair changes when two occurrences are moved, with the
//! overlap the application draws; nested rotated and translated
//! occurrences; two placements of the design's only body overlapping each
//! other; plain uids, picked placements, whole-design checks and kept
//! checks (the old form and the picked one, saved and read back) following
//! the current placements; and a design of root bodies answering as
//! before, with the minimum volume and a cancel.

use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Cancelled, Document, RecomputeMonitor};
use mitcad_model_api::{AnalysisApi, DocumentApi};

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn new_design() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().box_interferences.set(true);
    doc
}

/// A cube of side `size` with its corner at (`x`, `y`, 0) of the active
/// component, a new body; its uid.
fn cube(doc: &mut Document<MockKernel>, x: f64, y: f64, size: f64) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, y],
               "length": size, "width": size, "height": size, "operation": "new_body"}}),
    );
    format!("{}.b0", added["uid"].as_str().unwrap())
}

/// A new component placed in the active one by `transform`, activated;
/// its occurrence's uid.
fn component(doc: &mut Document<MockKernel>, name: &str, transform: Value) -> String {
    let made = command(
        doc,
        json!({"cmd": "create_component", "name": name, "transform": transform}),
    );
    made["occurrence"].as_str().unwrap().to_owned()
}

fn activate_root(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

fn interference(doc: &Document<MockKernel>, bodies: Value) -> Value {
    query(doc, json!({"query": "interference", "bodies": bodies}))
}

fn whole(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "interference"}))
}

/// The answer's pairs as (a, b, volume, occurrences: "" each when the
/// answer gives none).
fn pairs(answer: &Value) -> Vec<(String, String, f64, [String; 2])> {
    answer["pairs"]
        .as_array()
        .unwrap_or_else(|| panic!("no pairs: {answer}"))
        .iter()
        .map(|pair| {
            let path = |i: usize| pair["occurrences"][i].as_str().unwrap_or("").to_owned();
            (
                pair["a"].as_str().unwrap().to_owned(),
                pair["b"].as_str().unwrap().to_owned(),
                pair["volume"].as_f64().unwrap(),
                [path(0), path(1)],
            )
        })
        .collect()
}

/// No pairs, for [`assert_pairs`].
const NONE: &[(&str, &str, f64, [&str; 2])] = &[];

fn assert_pairs<S: AsRef<str>>(answer: &Value, expected: &[(S, S, f64, [S; 2])]) {
    let found = pairs(answer);
    assert_eq!(found.len(), expected.len(), "{answer}");
    for ((a, b, volume, paths), (ea, eb, ev, epaths)) in found.iter().zip(expected) {
        assert_eq!(
            (a.as_str(), b.as_str()),
            (ea.as_ref(), eb.as_ref()),
            "{answer}"
        );
        assert_eq!(
            [paths[0].as_str(), paths[1].as_str()],
            [epaths[0].as_ref(), epaths[1].as_ref()],
            "{answer}"
        );
        assert!(
            (volume - ev).abs() < 1e-6,
            "{volume} instead of {ev}: {answer}"
        );
    }
}

/// The overlap the application draws for a pair, as its box in the
/// design's coordinates; none without an overlap.
fn overlap_box(doc: &Document<MockKernel>, a: Value, b: Value) -> Option<([f64; 3], [f64; 3])> {
    let request = json!({"shape": "interference", "a": a, "b": b});
    doc.analysis_shape(&request.to_string())
        .unwrap_or_else(|e| panic!("{request}: {e}"))
        .map(|shape| {
            let bounds = shape.bounds.expect("a box");
            (bounds.min, bounds.max)
        })
}

fn assert_box(found: Option<([f64; 3], [f64; 3])>, min: [f64; 3], max: [f64; 3]) {
    let (found_min, found_max) = found.expect("an overlap");
    for k in 0..3 {
        assert!(
            (found_min[k] - min[k]).abs() < 1e-6,
            "{found_min:?} instead of {min:?}"
        );
        assert!(
            (found_max[k] - max[k]).abs() < 1e-6,
            "{found_max:?} instead of {max:?}"
        );
    }
}

fn placed(body: &str, occurrence: &str) -> Value {
    json!({"body": body, "occurrence": occurrence})
}

/// Three sibling components A, B and C, each with a 20 mm cube made at x
/// 0, 10 and 100 of its own coordinates, all placed where they are made:
/// A and B overlap by 4000 mm³. Their bodies and occurrences.
fn three_cubes() -> (Document<MockKernel>, [String; 3], [String; 3]) {
    let mut doc = new_design();
    let mut bodies = Vec::new();
    let mut occurrences = Vec::new();
    for (name, x) in [("A", 0.0), ("B", 10.0), ("C", 100.0)] {
        activate_root(&mut doc);
        occurrences.push(component(&mut doc, name, json!({"translation": [0, 0, 0]})));
        bodies.push(cube(&mut doc, x, 0.0, 20.0));
    }
    activate_root(&mut doc);
    let bodies: [String; 3] = bodies.try_into().unwrap();
    let occurrences: [String; 3] = occurrences.try_into().unwrap();
    (doc, bodies, occurrences)
}

#[test]
fn moving_occurrences_changes_which_bodies_overlap() {
    let (mut doc, [a, b, c], [oa, ob, oc]) = three_cubes();
    let before = whole(&doc);
    assert_eq!(before["bodies"], 3);
    assert_pairs(&before, &[(&a, &b, 4000.0, [&oa, &ob])]);

    // B moved 50 mm along X, C 90 mm back, their geometry as it was: B
    // spans x 60 to 80 in the design, 40 mm from A, C x 10 to 30 on A.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": ob, "transform": {"translation": [50, 0, 0]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": oc, "transform": {"translation": [-90, 0, 0]}}),
    );
    let after = whole(&doc);
    assert_eq!(after["bodies"], 3);
    assert_pairs(&after, &[(&a, &c, 4000.0, [&oa, &oc])]);
    // The occurrences' names tell the sides apart.
    let names = &after["pairs"][0]["occurrence_names"];
    assert!(names[0].as_str().unwrap().contains('A'), "{after}");
    assert!(names[1].as_str().unwrap().contains('C'), "{after}");
    // The text names each side with its occurrence.
    let text = doc
        .analysis(&json!({"query": "interference"}).to_string(), false)
        .unwrap();
    assert!(text.contains("Interferences: 1"), "{text}");
    assert!(text.contains("4000.000 mm3"), "{text}");
    assert!(text.contains(names[1].as_str().unwrap()), "{text}");

    // Plain uids take each body where it is placed.
    assert_eq!(interference(&doc, json!([&a, &b, &c])), after);
    // Picked placements: A against B is clear, A against C overlaps.
    let clear = interference(&doc, json!([placed(&a, &oa), placed(&b, &ob)]));
    assert_eq!(clear["bodies"], 2);
    assert_pairs(&clear, NONE);
    assert_pairs(
        &interference(&doc, json!([placed(&a, &oa), placed(&c, &oc)])),
        &[(&a, &c, 4000.0, [&oa, &oc])],
    );
    // A pick and a plain uid mixed.
    assert_pairs(
        &interference(&doc, json!([&a, placed(&c, &oc)])),
        &[(&a, &c, 4000.0, [&oa, &oc])],
    );

    // The overlap drawn is where A and C meet in the design.
    assert_box(
        overlap_box(&doc, placed(&a, &oa), placed(&c, &oc)),
        [10.0, 0.0, 0.0],
        [20.0, 20.0, 20.0],
    );
    assert_box(
        overlap_box(&doc, json!(&a), json!(&c)),
        [10.0, 0.0, 0.0],
        [20.0, 20.0, 20.0],
    );
    assert_eq!(overlap_box(&doc, placed(&a, &oa), placed(&b, &ob)), None);

    // An occurrence that does not place the body is refused.
    let wrong = query_error(
        &doc,
        json!({"query": "interference", "bodies": [placed(&a, &ob), &c]}),
    );
    assert!(wrong.contains("does not place"), "{wrong}");
}

#[test]
fn kept_checks_follow_the_current_placements() {
    let (mut doc, [a, b, c], [oa, ob, oc]) = three_cubes();
    // A check kept before placements counted: plain uids.
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference", "bodies": [&a, &b, &c]}}),
    );
    // A check of picked placements.
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference",
               "bodies": [placed(&a, &oa), placed(&c, &oc)]}}),
    );
    // A check of every body.
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference"}}),
    );
    let run = |doc: &Document<MockKernel>, name: &str| {
        query(doc, json!({"query": "interference", "name": name}))
    };
    assert_pairs(&run(&doc, "Interference1"), &[(&a, &b, 4000.0, [&oa, &ob])]);
    assert_pairs(&run(&doc, "Interference2"), NONE);
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": ob, "transform": {"translation": [50, 0, 0]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": oc, "transform": {"translation": [-90, 0, 0]}}),
    );
    let expected = [(a.as_str(), c.as_str(), 4000.0, [oa.as_str(), oc.as_str()])];
    for name in ["Interference1", "Interference2", "Interference3"] {
        assert_pairs(&run(&doc, name), &expected);
    }

    // Saved: a plain body as its uid, a picked one with its occurrence.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["analyses"][0]["bodies"], json!([&a, &b, &c]));
    assert_eq!(
        file["analyses"][1]["bodies"],
        json!([placed(&a, &oa), placed(&c, &oc)])
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.kernel().box_interferences.set(true);
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(
        query(&loaded, json!({"query": "analyses"}))[1]["bodies"],
        json!([placed(&a, &oa), placed(&c, &oc)])
    );
    for name in ["Interference1", "Interference2", "Interference3"] {
        assert_pairs(&run(&loaded, name), &expected);
    }

    // A placement listed twice, also once by its uid, is refused.
    let twice = refused(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference",
               "bodies": [&a, placed(&a, &oa)]}}),
    );
    assert!(twice.contains("lists a body more than once"), "{twice}");

    // C's occurrence deleted: the picked placement is gone, said in words.
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": oc}),
    );
    let listed = query(&doc, json!({"query": "analyses"}));
    let error = listed[1]["error"].as_str().unwrap_or_default().to_owned();
    assert!(
        error.contains("one of its bodies is not in the design at the timeline marker"),
        "{listed}"
    );
    assert!(!error.contains(&oc) && !error.contains(&c), "{error}");
}

#[test]
fn nested_rotations_and_translations_place_the_body() {
    let mut doc = new_design();
    // A root cube at x 45 to 55, y 5 to 15.
    let root = cube(&mut doc, 45.0, 5.0, 10.0);
    // Outer at (100, 0, 0) turned 90 degrees about Z, Inner at (0, 50, 0)
    // in it: Inner's 10 mm cube at its origin spans x 40 to 50, y 0 to 10
    // and z 0 to 10 in the design, where it is made far from the root
    // cube.
    let outer = component(
        &mut doc,
        "Outer",
        json!({"translation": [100, 0, 0], "rotation": {"axis": [0, 0, 1], "angle": FRAC_PI_2}}),
    );
    let inner = component(&mut doc, "Inner", json!({"translation": [0, 50, 0]}));
    let body = cube(&mut doc, 0.0, 0.0, 10.0);
    activate_root(&mut doc);
    let path = format!("{outer}/{inner}");
    let answer = whole(&doc);
    assert_eq!(answer["bodies"], 2);
    assert_pairs(
        &answer,
        &[(root.as_str(), body.as_str(), 250.0, ["", path.as_str()])],
    );
    assert_pairs(
        &interference(&doc, json!([&root, placed(&body, &path)])),
        &[(root.as_str(), body.as_str(), 250.0, ["", path.as_str()])],
    );
    assert_box(
        overlap_box(&doc, json!(&root), placed(&body, &path)),
        [45.0, 5.0, 0.0],
        [50.0, 10.0, 10.0],
    );
}

#[test]
fn two_placements_of_the_only_body_overlap_each_other() {
    let mut doc = new_design();
    let first = component(&mut doc, "Pin", json!({"translation": [0, 0, 0]}));
    let body = cube(&mut doc, 0.0, 0.0, 10.0);
    activate_root(&mut doc);
    let copied = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first, "transform": {"translation": [5, 0, 0]}}),
    );
    let second = copied["occurrence"].as_str().unwrap().to_owned();
    let expected = [(
        body.as_str(),
        body.as_str(),
        500.0,
        [first.as_str(), second.as_str()],
    )];
    let answer = whole(&doc);
    assert_eq!(answer["bodies"], 2);
    assert_pairs(&answer, &expected);
    let names = &answer["pairs"][0]["occurrence_names"];
    assert_ne!(names[0], names[1], "{answer}");
    // Its uid takes both placements; both picked, the same.
    assert_eq!(interference(&doc, json!([&body])), answer);
    assert_eq!(
        interference(&doc, json!([placed(&body, &first), placed(&body, &second)])),
        answer
    );
    // One placement alone, or given twice: nothing to overlap.
    let alone = interference(&doc, json!([placed(&body, &first), placed(&body, &first)]));
    assert_eq!(alone["bodies"], 1);
    assert_pairs(&alone, NONE);
    // The overlap drawn needs each placement; the uid alone is ambiguous.
    assert_box(
        overlap_box(&doc, placed(&body, &first), placed(&body, &second)),
        [5.0, 0.0, 0.0],
        [10.0, 10.0, 10.0],
    );
    let request = json!({"shape": "interference", "a": &body, "b": placed(&body, &second)});
    let ambiguous = doc.analysis_shape(&request.to_string()).err().unwrap();
    assert!(
        ambiguous.to_string().contains("placed 2 times"),
        "{ambiguous}"
    );

    // Kept with both placements: not a body listed twice; saved and read
    // back with its occurrences.
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference",
               "bodies": [placed(&body, &first), placed(&body, &second)]}}),
    );
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.kernel().box_interferences.set(true);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_pairs(
        &query(
            &loaded,
            json!({"query": "interference", "name": "Interference1"}),
        ),
        &expected,
    );
}

#[test]
fn root_bodies_answer_as_before_with_the_minimum_volume_and_a_cancel() {
    let mut doc = new_design();
    let first = cube(&mut doc, 0.0, 0.0, 10.0);
    let second = cube(&mut doc, 5.0, 0.0, 10.0);
    cube(&mut doc, 40.0, 0.0, 10.0);
    let answer = whole(&doc);
    let names = answer["pairs"][0]["names"].clone();
    assert_eq!(
        answer,
        json!({"bodies": 3, "pairs": [{"a": &first, "b": &second, "volume": 500.0, "names": &names,
               "kind": "solid", "excused_volume": 0.0, "remaining_volume": 500.0}]})
    );
    // Without the threads' recognition the answer it always was
    // (mitcad#6575).
    assert_eq!(
        query(&doc, json!({"query": "interference", "threads": false})),
        json!({"bodies": 3, "pairs": [{"a": &first, "b": &second, "volume": 500.0, "names": &names}]})
    );
    assert!(answer["pairs"][0].get("occurrences").is_none(), "{answer}");
    let over = query(&doc, json!({"query": "interference", "min_volume": 600}));
    assert_pairs(&over, NONE);
    let under = query(&doc, json!({"query": "interference", "min_volume": 400}));
    assert_pairs(
        &under,
        &[(first.as_str(), second.as_str(), 500.0, ["", ""])],
    );

    // Bodies of a placed component too: a cancelled job's query answers
    // that it was cancelled, and the next one runs.
    component(&mut doc, "Moved", json!({"translation": [3, 0, 0]}));
    cube(&mut doc, 0.0, 0.0, 10.0);
    activate_root(&mut doc);
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(monitor.clone()));
    monitor.cancel();
    let cancelled = query_error(&doc, json!({"query": "interference"}));
    assert!(cancelled.contains(Cancelled::MESSAGE), "{cancelled}");
    doc.set_monitor(None);
    assert_eq!(whole(&doc)["bodies"], 4);
}
