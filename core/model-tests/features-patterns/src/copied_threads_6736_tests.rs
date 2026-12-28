// SPDX-License-Identifier: MIT
//! The `threads` query on copies that patterns built with other values or in
//! another size (mitcad#6736), with the mock kernel: a tapped hole's copy
//! has the thread values its step or its row of a table built it with, as
//! its callout writes them; a Thread feature that a Table Pattern copies,
//! as a feature or with its body, is on each copy whose row has it; a
//! tapering thread on a scaled copy lies along the copy's own cone.
//!
//! The real kernel's: `tools/cli/copied-threads-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{Axis, ConeFace, Cylinder};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";

fn command(doc: &mut Document<MockKernel>, command: &Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Document<MockKernel>, query: &Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

/// The 60 × 40 × 20 block with Hole1 (F3) through it at (8, 20), with
/// `extra`'s fields, and the parameters `run` (10 mm), `skip` (0) and `dia`
/// (10 mm).
fn holed(extra: &Value) -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    doc.kernel().measures.set(true);
    for (name, value) in [("run", "10 mm"), ("skip", "0 mm"), ("dia", "10 mm")] {
        command(
            &mut doc,
            &json!({"cmd": "add_parameter", "name": name, "expression": value, "unit": "mm"}),
        );
    }
    let mut hole = json!({"type": "hole", "diameter": 8.376, "extent": {"type": "through_all"},
        "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[8, 20, 20]]}});
    for (key, value) in extra.as_object().unwrap() {
        hole[key] = value.clone();
    }
    add(&mut doc, &hole);
    doc
}

/// The hole tapped M10, the thread `run` long from `skip` below its start.
fn tapped() -> Document<MockKernel> {
    holed(&json!({"thread": {"designation": "M10", "class": "6H",
                             "length": "run", "offset": "skip"}}))
}

/// Rectangular Pattern1 of `objects`: a second one `distance` along X, with
/// the fields of `direction`.
fn along(objects: &Value, distance: f64, direction: &Value) -> Value {
    let mut run = json!({"axis": "x", "quantity": 2, "distance": distance});
    for (key, value) in direction.as_object().unwrap() {
        run[key] = value.clone();
    }
    json!({"type": "rectangular_pattern", "objects": objects, "direction1": run,
           "distance_type": "spacing"})
}

fn features(uids: &[&str]) -> Value {
    json!({"type": "features", "features": uids})
}

fn bodies() -> Value {
    json!({"type": "bodies", "bodies": ["F2.b0"]})
}

/// Sets the table Rows of `columns` (name and unit).
fn table(doc: &mut Document<MockKernel>, columns: &[(&str, &str)], rows: &Value) {
    let columns: Vec<Value> = columns
        .iter()
        .map(|(name, unit)| json!({"name": name, "unit": unit}))
        .collect();
    command(
        doc,
        &json!({"cmd": "set_table", "name": "Rows", "table": {"columns": columns, "rows": rows}}),
    );
}

fn table_pattern(objects: &Value, variables: &Value) -> Value {
    json!({"type": "table_pattern", "objects": objects, "table": "Rows",
           "placement": {"x": "X"}, "variables": variables})
}

/// The cosmetic threads the query lists.
fn threads(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, &json!({"query": "threads", "cosmetic": true}))
        .as_array()
        .unwrap()
        .clone()
}

fn faces(doc: &Document<MockKernel>) -> Vec<String> {
    let mut faces: Vec<String> = threads(doc)
        .iter()
        .map(|t| t["face"].as_str().unwrap().to_owned())
        .collect();
    faces.sort();
    faces
}

fn thread_on(doc: &Document<MockKernel>, face: &str) -> Value {
    let threads = threads(doc);
    threads
        .iter()
        .find(|t| t["face"] == face)
        .unwrap_or_else(|| panic!("no thread on {face}: {threads:?}"))
        .clone()
}

fn point(thread: &Value, key: &str) -> [f64; 3] {
    std::array::from_fn(|i| thread[key][i].as_f64().unwrap())
}

/// Checks that the thread on `face` starts `offset` from its hole's start
/// and is `long`, and that the callout there writes its depth.
fn assert_run(doc: &mut Document<MockKernel>, face: &str, offset: f64, long: f64) {
    let thread = thread_on(doc, face);
    let (a, b) = (point(&thread, "start"), point(&thread, "end"));
    let length = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
    assert!((length - long).abs() < 1e-9, "{long}: {thread}");
    let depth = thread["depth"].as_f64().unwrap();
    assert!((depth - offset - long).abs() < 1e-9, "{offset}: {thread}");
    assert_eq!(thread["designation"], "M10x1.5", "{thread}");

    let added = command(
        doc,
        &json!({"cmd": "add_annotation", "kind": "hole_callout",
                "a": {"body": "F2.b0", "face": face}}),
    );
    let annotations = query(doc, &json!({"query": "annotations"}));
    let callout = annotations
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == added["name"])
        .unwrap();
    let line = callout["label"]["lines"][0].as_str().unwrap();
    assert!(line.ends_with(&format!("↧ {depth}")), "{depth}: {line}");
}

#[test]
fn a_rows_copy_has_the_rows_thread_length_and_offset() {
    let mut doc = tapped();
    table(
        &mut doc,
        &[("X", "mm"), ("L", "mm"), ("O", "mm")],
        &json!([[12, 6, 0], [24, 8, 3], [36, 10, 0]]),
    );
    let sizes = json!({"L": "run", "O": "skip"});
    add(&mut doc, &table_pattern(&features(&["F3"]), &sizes));
    assert_run(&mut doc, WALL, 0.0, 10.0);
    for (k, offset, long) in [(1, 0.0, 6.0), (2, 3.0, 8.0), (3, 0.0, 10.0)] {
        assert_run(&mut doc, &format!("F4:inst{k}({WALL})"), offset, long);
    }
}

#[test]
fn a_stepped_copy_has_its_steps_thread_length() {
    let mut doc = tapped();
    let steps = json!({"quantity": 3, "param_steps": [{"parameter": "run", "step": 2}]});
    add(&mut doc, &along(&features(&["F3"]), 12.0, &steps));
    for (face, long) in [
        (WALL.to_owned(), 10.0),
        (format!("F4:inst1({WALL})"), 12.0),
        (format!("F4:inst2({WALL})"), 14.0),
    ] {
        assert_run(&mut doc, &face, 0.0, long);
    }
}

#[test]
fn a_rows_copy_has_the_rows_custom_thread() {
    let mut doc = holed(&json!({"thread": {"standard": "custom", "class": "6H",
        "custom": {"major": "dia", "pitch": 1}}}));
    table(
        &mut doc,
        &[("X", "mm"), ("D", "mm")],
        &json!([[20, 8], [40, 10]]),
    );
    let sizes = json!({"D": "dia"});
    add(&mut doc, &table_pattern(&features(&["F3"]), &sizes));
    for (face, major) in [
        (WALL.to_owned(), 10.0),
        (format!("F4:inst1({WALL})"), 8.0),
        (format!("F4:inst2({WALL})"), 10.0),
    ] {
        let thread = thread_on(&doc, &face);
        assert_eq!(thread["major_diameter"], major, "{thread}");
        assert_eq!(thread["pitch"], 1.0, "{thread}");
    }
}

#[test]
fn a_table_patterns_copies_carry_the_thread_features_their_rows_have() {
    let mut doc = holed(&json!({}));
    command(
        &mut doc,
        &json!({"cmd": "add_parameter", "name": "Threaded", "expression": "1", "unit": "",
                "type": "boolean"}),
    );
    let thread = add(
        &mut doc,
        &json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
                "thread": {"designation": "M10", "class": "6H"}}),
    );
    table(
        &mut doc,
        &[("X", "mm"), ("T", "")],
        &json!([[12, 1], [24, 0], [36, 1]]),
    );
    // On every row's copy.
    let both = features(&["F3", "F4"]);
    let pattern = add(&mut doc, &table_pattern(&both, &json!({})));
    let copy = |k: u32| format!("F5:inst{k}({WALL})");
    assert_eq!(
        faces(&doc),
        [WALL.to_owned(), copy(1), copy(2), copy(3)],
        "a row's copy each"
    );

    // Not on the second's, whose row leaves the thread out.
    doc.bind_suppressed(thread, "not(Threaded)").unwrap();
    let threaded = table_pattern(&both, &json!({"T": "Threaded"}));
    doc.edit_feature(pattern, &def(threaded)).unwrap();
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    assert_eq!(faces(&doc), [WALL.to_owned(), copy(1), copy(3)]);

    // On the copies of the body, those of its copies too.
    let of_body = table_pattern(&bodies(), &json!({}));
    add(&mut doc, &of_body);
    let mut wanted = vec![WALL.to_owned(), copy(1), copy(3)];
    for k in 1..=3 {
        for face in [WALL.to_owned(), copy(1), copy(3)] {
            wanted.push(format!("F6:inst{k}({face})"));
        }
    }
    wanted.sort();
    assert_eq!(faces(&doc), wanted);
}

#[test]
fn a_hole_patterned_without_its_thread_has_none_on_a_rows_copy() {
    let mut doc = holed(&json!({}));
    add(
        &mut doc,
        &json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
                "thread": {"designation": "M10", "class": "6H"}}),
    );
    table(&mut doc, &[("X", "mm")], &json!([[12]]));
    add(&mut doc, &table_pattern(&features(&["F3"]), &json!({})));
    assert_eq!(faces(&doc), [WALL]);
}

/// The hole 22 across with an Rc 3/4 Thread1 (F4) from the low end of its
/// wall, `length` long (None: Full Length, whose cone takes all of the
/// wall). The wall is given: about (8, 20) from z 0 to 20.
fn rc(length: Option<f64>) -> Document<MockKernel> {
    let mut doc = holed(&json!({"diameter": 22}));
    doc.kernel().taper_takes_whole_face.set(true);
    wall(&doc, WALL, [8.0, 20.0, 0.0], 11.0, 20.0);
    let mut thread = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
        "thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
        "taper": true, "location": "low_end"});
    if let Some(length) = length {
        thread["length"] = json!(length);
    }
    add(&mut doc, &thread);
    doc
}

/// The cylinder `face` is, from `origin` up.
fn wall(doc: &Document<MockKernel>, face: &str, origin: [f64; 3], radius: f64, length: f64) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin,
                direction: [0.0, 0.0, 1.0],
            },
            radius,
            length,
            internal: true,
        },
    );
}

/// The cone `face`, its radius growing along `up` (±z) from `apex`.
fn cone(doc: &Document<MockKernel>, face: &str, apex: [f64; 3], up: f64) {
    doc.kernel().face_cones.borrow_mut().insert(
        face.to_owned(),
        ConeFace {
            apex,
            axis: [0.0, 0.0, up],
            half_angle: (1.0_f64 / 32.0).atan(),
            internal: true,
        },
    );
}

/// Checks a copy's Rc 1/4 (26.441 mm at 50 %) about `x` from z `from` to
/// `to`, starting at its end or not.
fn assert_rc(doc: &Document<MockKernel>, face: &str, x: f64, span: (f64, f64), from_end: bool) {
    let thread = thread_on(doc, face);
    assert_eq!(thread["designation"], "Rc 1/4", "{thread}");
    assert_eq!(thread["taper_from_end"], from_end, "{thread}");
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9);
    assert!(
        near(point(&thread, "start"), [x, 20.0, span.0])
            && near(point(&thread, "end"), [x, 20.0, span.1]),
        "{span:?}: {thread}"
    );
    assert!(
        (thread["radius"].as_f64().unwrap() - 5.5).abs() < 1e-9,
        "{thread}"
    );
}

/// The copy of the hole that Pattern1 (F5) builds again at 50 %, 20 along:
/// given 11 across and 10 deep, from z 10 to 20.
fn half_size(doc: &mut Document<MockKernel>) -> String {
    let copy = format!("F5:inst1({WALL})");
    wall(doc, &copy, [28.0, 20.0, 10.0], 5.5, 10.0);
    let half = json!({"size_step": 50});
    add(doc, &along(&features(&["F3", "F4"]), 20.0, &half));
    copy
}

#[test]
fn a_partial_taper_thread_on_a_copy_built_again_lies_on_its_own_cone() {
    let mut doc = rc(Some(8.0));
    let copy = half_size(&mut doc);
    // Its cone took the wall from z 10 to 18.
    wall(&doc, &copy, [28.0, 20.0, 18.0], 5.5, 2.0);
    assert_rc(&doc, &copy, 28.0, (10.0, 18.0), false);

    // Its body joined to another (mitcad#7421): narrowing up from z 10.
    let other = add(
        &mut doc,
        &json!({"type": "box", "plane": "xy", "corner": [60, 0], "length": 20, "width": 40,
                "height": 20, "operation": "new_body"}),
    );
    add(
        &mut doc,
        &json!({"type": "combine", "target": format!("{other}.b0"), "tools": ["F2.b0"],
                "operation": "join"}),
    );
    let cut = format!("F5:thread_taper({copy})");
    cone(&doc, &cut, [28.0, 20.0, 220.0], -1.0);
    assert_rc(&doc, &copy, 28.0, (10.0, 18.0), false);
}

#[test]
fn a_whole_taper_thread_on_a_copy_built_again_lies_on_its_own_cone() {
    let mut doc = rc(None);
    let copy = half_size(&mut doc);
    // The cone tells where it starts: here at its wide upper end.
    let cut = format!("F5:thread_taper({copy})#1");
    cone(&doc, &cut, [28.0, 20.0, -400.0], 1.0);
    assert_rc(&doc, &copy, 28.0, (10.0, 20.0), true);

    // The body copied after it: that copy's span, not the original's.
    add(&mut doc, &along(&bodies(), 100.0, &json!({})));
    let moved = format!("F6:inst1({cut})");
    cone(&doc, &moved, [128.0, 20.0, -400.0], 1.0);
    assert_rc(
        &doc,
        &format!("F6:inst1({copy})"),
        128.0,
        (10.0, 20.0),
        true,
    );
}

#[test]
fn a_whole_taper_thread_in_a_scaled_body_lies_on_its_scaled_cone() {
    let mut doc = rc(None);
    let half = json!({"size_step": 50});
    add(&mut doc, &along(&bodies(), 100.0, &half));
    // The thread from z 0 to 20, 421 below its cone's apex; on the copy
    // about z 10 at 50 %, from z 5 to 15.
    let cut = format!("F4:thread_taper({WALL})#1");
    cone(&doc, &cut, [8.0, 20.0, 421.0], -1.0);
    cone(
        &doc,
        &format!("F5:inst1({cut})"),
        [108.0, 20.0, 215.5],
        -1.0,
    );
    assert_rc(
        &doc,
        &format!("F5:inst1({WALL})"),
        108.0,
        (5.0, 15.0),
        false,
    );
    let own = thread_on(&doc, WALL);
    assert_eq!(own["designation"], "Rc 3/4", "{own}");
    assert_eq!(own["end"], json!([8.0, 20.0, 20.0]), "{own}");
}
