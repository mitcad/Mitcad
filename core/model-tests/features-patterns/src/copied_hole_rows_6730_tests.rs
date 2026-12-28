// SPDX-License-Identifier: MIT
//! Copies of a hole that were still read with the hole's own sizes
//! (mitcad#6730), with the mock kernel: a hole callout on a Table Pattern's
//! copy writes the sizes its row set, and the `threads` query lists a thread
//! along part of the wall at the scaled length and offset on a copy scaled
//! whole (its body patterned with a Size per Step, a `scale` about the
//! centre of mass), at the hole's on a copy built again.
//!
//! The real kernel's copies and the counts:
//! `tools/cli/drawing-table-row-callout-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::thread_table::{ThreadStandard, lookup};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{Axis, Cylinder};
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

#[track_caller]
fn add(doc: &mut Document<MockKernel>, value: &Value) {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
}

/// The 60 × 40 × 20 block with Hole1 (F3) into its top at (8, 20): `wide`
/// (6 mm) across, `deep` (10 mm) deep, with `extra`'s fields; and the
/// parameters `bore` (`wide` and 5 mm) and `other`, which the hole does not
/// use.
fn holed(extra: &Value) -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    doc.kernel().measures.set(true);
    for (name, value) in [
        ("wide", "6 mm"),
        ("deep", "10 mm"),
        ("bore", "wide + 5 mm"),
        ("other", "1 mm"),
    ] {
        command(
            &mut doc,
            &json!({"cmd": "add_parameter", "name": name, "expression": value, "unit": "mm"}),
        );
    }
    let mut hole = json!({"type": "hole",
        "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[8, 20, 20]]},
        "diameter": "wide", "extent": {"type": "distance", "depth": "deep"}});
    for (key, value) in extra.as_object().unwrap() {
        hole[key] = value.clone();
    }
    add(&mut doc, &hole);
    doc
}

/// The table Holes of the rows (X, D, H, O), and a Table Pattern of
/// `feature` over them that sets `variables`.
fn rows(doc: &mut Document<MockKernel>, feature: &str, rows: &Value, variables: &Value) {
    let column = |name: &str| json!({"name": name, "unit": "mm"});
    command(
        doc,
        &json!({"cmd": "set_table", "name": "Holes", "table": {
            "columns": [column("X"), column("D"), column("H"), column("O")], "rows": rows}}),
    );
    add(
        doc,
        &json!({"type": "table_pattern",
                "objects": {"type": "features", "features": [feature]},
                "table": "Holes", "placement": {"x": "X"}, "variables": variables}),
    );
}

/// The lines of a hole callout on `face` of `body`.
fn lines(doc: &mut Document<MockKernel>, body: &str, face: &str) -> Value {
    let added = command(
        doc,
        &json!({"cmd": "add_annotation", "kind": "hole_callout",
                "a": {"body": body, "face": face}}),
    );
    query(doc, &json!({"query": "annotations"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == added["name"])
        .unwrap_or_else(|| panic!("no annotation {added}"))["label"]["lines"]
        .clone()
}

fn copy(k: u32) -> String {
    format!("F4:inst{k}({WALL})")
}

/// How the copy that `copies` name (outermost first) was built: `wide` and
/// `deep` where it has values of its own, its factor, and what it was
/// scaled by afterwards.
fn built(doc: &Document<MockKernel>, copies: &[(u64, &str)]) -> (Option<[f64; 2]>, f64, f64) {
    let copies: Vec<(FeatureUid, String)> = copies
        .iter()
        .map(|(uid, role)| (FeatureUid(*uid), (*role).to_owned()))
        .collect();
    let copy = doc.copied_hole(FeatureUid(3), &copies);
    let own = copy.values().map(|v| {
        ["wide", "deep"].map(|name| v.value(doc.parameters().find(name).unwrap()).unwrap())
    });
    let (across, along) = copy.stretch(|| Some([0.0, 0.0, 1.0])).unwrap();
    assert!((across - along).abs() < 1e-9, "{across} {along}");
    (own, copy.factor(), across)
}

fn assert_built(got: (Option<[f64; 2]>, f64, f64), own: Option<[f64; 2]>, factor: f64, whole: f64) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let same = match (got.0, own) {
        (Some(a), Some(b)) => near(a[0], b[0]) && near(a[1], b[1]),
        (None, None) => true,
        _ => false,
    };
    assert!(
        same && near(got.1, factor) && near(got.2, whole),
        "{got:?}, expected {own:?}, {factor}, {whole}"
    );
}

/// The thread listed on `face`.
fn thread_on(doc: &Document<MockKernel>, face: &str) -> Value {
    let threads = query(doc, &json!({"query": "threads", "cosmetic": true}));
    threads
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["face"] == face)
        .unwrap_or_else(|| panic!("no thread on {face}: {threads}"))
        .clone()
}

fn point(thread: &Value, key: &str) -> [f64; 3] {
    std::array::from_fn(|i| thread[key][i].as_f64().unwrap())
}

/// How long the listed thread is, from its `start` to its `end`.
fn length(thread: &Value) -> f64 {
    let (a, b) = (point(thread, "start"), point(thread, "end"));
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

/// Checks a listed thread's size, its length and its depth (a tapped
/// hole's: from the hole's start).
fn assert_thread(thread: &Value, size: &str, long: f64, depth: Option<f64>) {
    assert_eq!(thread["designation"], size, "{thread}");
    assert!((length(thread) - long).abs() < 1e-9, "{long}: {thread}");
    match depth {
        Some(depth) => assert!(
            (thread["depth"].as_f64().unwrap() - depth).abs() < 1e-9,
            "{depth}: {thread}"
        ),
        None => assert!(thread["depth"].is_null(), "{thread}"),
    }
}

/// Pattern1 (F4): Body1 twice along X, 100 apart, the copy at `size` %.
fn body_pattern(size: f64) -> Value {
    json!({"type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
           "direction1": {"axis": "x", "quantity": 2, "distance": 100, "size_step": size},
           "distance_type": "spacing"})
}

/// The hole tapped M10 through the block, the thread 10 mm long from
/// `offset` below its start.
fn tapped(offset: f64) -> Value {
    json!({"extent": {"type": "through_all"},
           "thread": {"designation": "M10", "class": "6H", "length": 10, "offset": offset}})
}

#[test]
fn a_rows_copy_writes_the_rows_sizes() {
    let mut doc = holed(&json!({}));
    rows(
        &mut doc,
        "F3",
        &json!([[12, 6, 10, 1], [24, 8, 12, 1], [36, 6, 5, 1]]),
        &json!({"D": "wide", "H": "deep"}),
    );
    assert_eq!(lines(&mut doc, "F2.b0", WALL), json!(["Ø6 ↧ 10"]));
    assert_eq!(lines(&mut doc, "F2.b0", &copy(1)), json!(["Ø6 ↧ 10"]));
    assert_eq!(lines(&mut doc, "F2.b0", &copy(2)), json!(["Ø8 ↧ 12"]));
    assert_eq!(lines(&mut doc, "F2.b0", &copy(3)), json!(["Ø6 ↧ 5"]));

    // The table edited: its copies' callouts follow.
    let mut table = doc.table("Holes").unwrap().clone();
    table.rows[1][2] = mitcad_model::tables::TableCell::Number(14.0);
    doc.set_table(table).unwrap();
    assert_eq!(lines(&mut doc, "F2.b0", &copy(2)), json!(["Ø8 ↧ 14"]));

    // A counterbore's, whose parameter follows the one the row sets.
    let mut doc = holed(&json!({"kind": {"type": "counterbore", "diameter": "bore",
        "depth": 4}}));
    rows(
        &mut doc,
        "F3",
        &json!([[12, 8, 12, 1]]),
        &json!({"D": "wide", "H": "deep"}),
    );
    assert_eq!(
        lines(&mut doc, "F2.b0", &copy(1)),
        json!(["Ø8 ↧ 12", "⌴ Ø13 ↧ 4"])
    );
}

#[test]
fn rows_that_leave_the_hole_as_it_is_write_what_the_hole_writes() {
    // Without variables; setting a parameter the hole does not use; at the
    // hole's own values.
    for variables in [
        json!({}),
        json!({"O": "other"}),
        json!({"D": "wide", "H": "deep"}),
    ] {
        let mut doc = holed(&json!({}));
        rows(&mut doc, "F3", &json!([[12, 6, 10, 3]]), &variables);
        let alike = doc
            .copied_hole(FeatureUid(3), &[(FeatureUid(4), "inst1".to_owned())])
            .is_alike();
        assert!(alike, "{variables}");
        assert_eq!(lines(&mut doc, "F2.b0", &copy(1)), json!(["Ø6 ↧ 10"]));
    }
}

#[test]
fn a_rows_copies_of_a_patterns_copies_have_both() {
    let sizes = json!({"D": "wide", "H": "deep"});
    let along = |extra: &Value| {
        let mut direction = json!({"axis": "x", "quantity": 2, "distance": 12});
        for (key, value) in extra.as_object().unwrap() {
            direction[key] = value.clone();
        }
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": ["F3"]},
               "direction1": direction, "distance_type": "spacing", "compute": "adjust"})
    };
    let both = [(5, "inst1"), (4, "inst1")];

    // The inner pattern's step on the row's value.
    let mut doc = holed(&json!({}));
    let steps = json!({"param_steps": [{"parameter": "deep", "step": 2}]});
    add(&mut doc, &along(&steps));
    rows(&mut doc, "F4", &json!([[24, 8, 6, 1]]), &sizes);
    assert_built(built(&doc, &[(5, "inst1")]), Some([8.0, 6.0]), 1.0, 1.0);
    assert_built(built(&doc, &both), Some([8.0, 8.0]), 1.0, 1.0);
    let face = format!("F5:inst1(F4:inst1({WALL}))");
    assert_eq!(lines(&mut doc, "F2.b0", &face), json!(["Ø8 ↧ 8"]));

    // A Size per Step's copy cannot be built again with the row's values:
    // the finished hole is moved, scaled. Without values it is built again
    // in its size.
    for (variables, factor, whole) in [(sizes, 1.0, 0.9), (json!({}), 0.9, 1.0)] {
        let mut doc = holed(&json!({}));
        add(&mut doc, &along(&json!({"size_step": 90})));
        rows(&mut doc, "F4", &json!([[24, 8, 6, 1]]), &variables);
        assert_built(built(&doc, &both), None, factor, whole);
    }
}

#[test]
fn a_body_scaled_whole_scales_its_threads_length_and_offset() {
    // 10 mm of M10 in a body at 50 %: 5 mm of M5, in the query and the
    // callout.
    let mut doc = holed(&tapped(0.0));
    add(&mut doc, &body_pattern(50.0));
    assert_thread(&thread_on(&doc, WALL), "M10x1.5", 10.0, Some(10.0));
    assert_thread(&thread_on(&doc, &copy(1)), "M5x0.8", 5.0, Some(5.0));
    assert_eq!(
        lines(&mut doc, "F4.b0", &copy(1))[0],
        json!("M5x0.8 - 6H ↧ 5")
    );

    let mut doc = holed(&tapped(2.0));
    add(&mut doc, &body_pattern(50.0));
    assert_thread(&thread_on(&doc, WALL), "M10x1.5", 10.0, Some(12.0));
    assert_thread(&thread_on(&doc, &copy(1)), "M5x0.8", 5.0, Some(6.0));

    // Of the hole's size: its thread.
    let mut doc = holed(&tapped(2.0));
    add(&mut doc, &body_pattern(100.0));
    assert_thread(&thread_on(&doc, &copy(1)), "M10x1.5", 10.0, Some(12.0));
}

#[test]
fn a_copy_built_again_keeps_its_threads_length() {
    let mut pattern = body_pattern(50.0);
    pattern["objects"] = json!({"type": "features", "features": ["F3"]});
    pattern["direction1"]["distance"] = json!(20);
    let mut doc = holed(&tapped(2.0));
    add(&mut doc, &pattern);
    assert_thread(&thread_on(&doc, &copy(1)), "M5x0.8", 10.0, Some(12.0));

    // A `scale` not about where the hole meets its face moves the finished
    // hole, scaled: here about a point, since the mock kernel's hole tool
    // has no bounds and so no centre of mass, the `scale`'s own.
    pattern["direction1"]
        .as_object_mut()
        .unwrap()
        .remove("size_step");
    pattern["scale"] = json!(0.5);
    pattern["scale_center"] = json!({"type": "origin"});
    let mut doc = holed(&tapped(2.0));
    add(&mut doc, &pattern);
    assert_thread(&thread_on(&doc, &copy(1)), "M5x0.8", 5.0, Some(6.0));
}

#[test]
fn a_thread_features_thread_is_scaled_with_its_body() {
    let bore = lookup(ThreadStandard::IsoMetric, "M10").unwrap().minor;
    let mut doc = holed(&json!({"diameter": bore, "extent": {"type": "through_all"}}));
    add(
        &mut doc,
        &json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
                "thread": {"designation": "M10", "class": "6H"},
                "length": 10, "offset": 2, "location": "low_end"}),
    );
    add(&mut doc, &body_pattern(50.0));
    let face = format!("F5:inst1({WALL})");
    let (own, copied) = (thread_on(&doc, WALL), thread_on(&doc, &face));
    assert_thread(&own, "M10x1.5", 10.0, None);
    assert_thread(&copied, "M5x0.8", 5.0, None);
    // From 2 mm above the block's bottom; 1 mm above the copy's.
    let bottom = |body: &str| {
        let body: BodyUid = body.parse().unwrap();
        doc.body_shape(body).unwrap().bounds.unwrap().min[2]
    };
    let from = |thread: &Value| point(thread, "start")[2].min(point(thread, "end")[2]);
    assert!((from(&own) - bottom("F2.b0") - 2.0).abs() < 1e-9, "{own}");
    assert!(
        (from(&copied) - bottom("F5.b0") - 1.0).abs() < 1e-9,
        "{copied}"
    );
}

#[test]
fn a_scaled_copy_of_a_taper_thread_spans_its_scaled_cone() {
    // Rc 3/4 15 long from its low end in a hole 22 across through the
    // block's 20 mm: the cone takes the wall from z 0 to 15, what is left
    // lies above it. On the body's copy at 50 % so scaled, from z 5.
    let mut doc = holed(&json!({"diameter": 22, "extent": {"type": "through_all"}}));
    add(
        &mut doc,
        &json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
                "thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
                "taper": true, "length": 15, "location": "low_end"}),
    );
    add(&mut doc, &body_pattern(50.0));
    let face = format!("F5:inst1({WALL})");
    // The mock leaves the faces whole: what the cone left of each.
    let body: BodyUid = "F2.b0".parse().unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    doc.kernel()
        .face_spans
        .borrow_mut()
        .insert((history, WALL.to_owned()), (15.0, 20.0));
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.clone(),
        Cylinder {
            axis: Axis {
                origin: [130.0, 20.0, 12.5],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 5.5,
            length: 2.5,
            internal: true,
        },
    );
    assert_thread(&thread_on(&doc, WALL), "Rc 3/4", 15.0, None);
    let thread = thread_on(&doc, &face);
    // 26.441 mm at 50 %: Rc 1/4 (13.157 mm).
    assert_thread(&thread, "Rc 1/4", 7.5, None);
    let (start, end) = (point(&thread, "start"), point(&thread, "end"));
    assert!(
        (start[2] - 5.0).abs() < 1e-9 && (end[2] - 12.5).abs() < 1e-9,
        "{thread}"
    );
}
