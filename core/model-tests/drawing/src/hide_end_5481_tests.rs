// SPDX-License-Identifier: MIT
//! A dimension's end hidden, and a radius seen from the side on the half
//! of its circle it is placed on (mitcad#5481, GitHub #1748), through the
//! commands: `edit_drawing_annotation`'s `hide_end` hides a linear's or a
//! diameter's first or second end, one undo step, kept through saving and
//! opening, `null` shows both again; the `drawing` query names the ends as
//! the sheet shows them (`end_names`); what has no end to hide is refused
//! one in words. A radius of a circle seen edge on lands on the half its
//! placing click is on, a drag across the axis takes it to the other, and
//! the file keeps it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn undo_depth(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap()
}

/// The first sheet as the `drawing` query draws it.
fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn point(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

/// A kernel storing the same geometry as `doc`'s, to open its saved
/// design on (a fresh mock kernel knows no edge's curve).
fn same_geometry(doc: &Document<MockKernel>) -> MockKernel {
    let kernel = MockKernel::default();
    kernel.lists_geometry.set(true);
    *kernel.edge_curves.borrow_mut() = doc.kernel().edge_curves.borrow().clone();
    *kernel.drawn_curves.borrow_mut() = doc.kernel().drawn_curves.borrow().clone();
    kernel
}

/// The radius's (annotation 4) farther tip from `middle`: its offset along
/// the sheet's x and its height.
#[track_caller]
fn rim(doc: &Document<MockKernel>, middle: f64) -> (f64, f64) {
    let drawn = tips(doc, 4);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    let far = drawn
        .iter()
        .copied()
        .max_by(|a, b| (a[0] - middle).abs().total_cmp(&(b[0] - middle).abs()))
        .unwrap();
    (far[0] - middle, far[1])
}

/// Annotation `id`'s arrows' tips on the sheet.
#[track_caller]
fn tips(doc: &Document<MockKernel>, id: u64) -> Vec<[f64; 2]> {
    let groups = sheet(doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}"))
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}: {}", annotation(doc, id)));
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["fill"].as_array().cloned())
        .filter(|points| points.len() == 3)
        .map(|points| point(&points[0]))
        .collect()
}

/// A block 40 x 30 x 20 (F2.b0) with a hole's circle of 13 mm diameter on
/// its top at (20, 15); a drawing with its front view at 1:2 (view 1),
/// which sees the circle edge on, and the top view above it (view 2); a
/// linear dimension between the front's sides (1), a diameter (2) and a
/// center mark (3) on the circle in the top view, a radius of the circle
/// in the front view (4). Returns the circle's edge too.
fn plate() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() >= 3, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (name, x) in [(&names[0], 0.0), (&names[1], 40.0)] {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 0.0, 0.0],
                    end: [x, 0.0, 20.0],
                },
            );
        }
        curves.insert(
            names[2].clone(),
            CurveGeometry::Circle {
                center: [20.0, 15.0, 20.0],
                normal: [0.0, 0.0, 1.0],
                radius: 6.5,
                start: [26.5, 15.0, 20.0],
                end: [26.5, 15.0, 20.0],
            },
        );
    }
    doc.kernel().drawn_curves.borrow_mut().push(
        (0..=32)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 32.0;
                [20.0 + 6.5 * a.cos(), 15.0 + 6.5 * a.sin(), 20.0]
            })
            .collect(),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:2"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    let pick = |edge: &str| json!({"body": "F2.b0", "edge": edge});
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": [pick(&names[0]), pick(&names[1])], "at": [100, 100]}),
    );
    for kind in ["diameter", "center_mark"] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": kind,
                   "picks": [pick(&names[2])]}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "radius",
               "picks": [pick(&names[2])]}),
    );
    for id in 1..=4 {
        let a = annotation(&doc, id);
        assert_eq!(a["broken"], false, "{a}");
        assert!(a.get("hide_end").is_none(), "both ends by default: {a}");
        assert!(a.get("other_half").is_none(), "{a}");
    }
    let circle = names[2].clone();
    (doc, circle)
}

#[test]
fn a_linear_and_a_diameter_hide_an_end_kept_through_saving() {
    let (mut doc, _) = plate();
    // The ends as the sheet shows them: a horizontal line's left and
    // right, a diameter's across the circle the first and the second.
    let names = annotation(&doc, 1)["end_names"].clone();
    assert!(
        names == json!(["left", "right"]) || names == json!(["right", "left"]),
        "{names}"
    );
    assert_eq!(annotation(&doc, 2)["end_names"], json!(["first", "second"]));
    assert!(annotation(&doc, 3).get("end_names").is_none());
    assert_eq!(tips(&doc, 1).len(), 2);
    assert_eq!(tips(&doc, 2).len(), 2);

    // One end hidden on each: one undo step each, one arrow left.
    let depth = undo_depth(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "hide_end": "first"}),
    );
    assert_eq!(undo_depth(&doc), depth + 1);
    assert_eq!(undo_label(&doc), "Edit dimension 1 of Drawing1");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 2,
               "hide_end": "second"}),
    );
    assert_eq!(undo_depth(&doc), depth + 2);
    assert_eq!(annotation(&doc, 1)["hide_end"], "first");
    assert_eq!(annotation(&doc, 2)["hide_end"], "second");
    assert_eq!(tips(&doc, 1).len(), 1);
    assert_eq!(tips(&doc, 2).len(), 1);
    // Its value the whole measure still.
    assert_eq!(annotation(&doc, 1)["value"], 40.0);
    assert_eq!(annotation(&doc, 2)["value"], 13.0);

    // Saved and opened again: kept.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let views = &file["drawings"][0]["sheets"][0]["views"];
    assert_eq!(views[0]["annotations"][0]["hide_end"], "first", "{views}");
    assert_eq!(views[1]["annotations"][0]["hide_end"], "second", "{views}");
    assert!(
        views[1]["annotations"][1].get("hide_end").is_none(),
        "{views}"
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(annotation(&loaded, 1)["hide_end"], "first");
    assert_eq!(annotation(&loaded, 2)["hide_end"], "second");

    // Both shown again: nothing stored.
    for id in [1, 2] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "hide_end": null}),
        );
        assert!(annotation(&doc, id).get("hide_end").is_none(), "{id}");
        assert_eq!(tips(&doc, id).len(), 2, "{id}");
    }
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, 2)["hide_end"], "second");
}

#[test]
fn what_has_no_end_to_hide_is_refused_one() {
    let (mut doc, circle) = plate();
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3,
               "hide_end": "first"}),
    );
    assert!(error.contains("hides one of its ends"), "{error}");
    // A radius of a circle seen end on has one end only.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "radius",
               "picks": [{"body": "F2.b0", "edge": circle}], "hide_end": "second"}),
    );
    assert!(error.contains("hides one of its ends"), "{error}");
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "at": [20, 30],
               "text": "Break sharp edges"}),
    );
    refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
               "annotation": note["annotation"], "hide_end": "first"}),
    );
    // An unknown end.
    refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "hide_end": "both"}),
    );
    // Nothing changed.
    for id in [1, 3] {
        assert!(annotation(&doc, id).get("hide_end").is_none(), "{id}");
    }
}

#[test]
fn a_radius_seen_edge_on_lands_on_the_half_it_is_placed_on() {
    let (mut doc, _) = plate();
    // Where the circle's centre lies on the sheet: half way between the
    // linear dimension's feet (the block's sides at 0 and 40).
    let sides = tips(&doc, 1);
    let middle = (sides[0][0] + sides[1][0]) / 2.0;
    // By itself, on one half (6.5 mm at 1:2 from the centre).
    let (first, level) = rim(&doc, middle);
    assert!((first.abs() - 3.25).abs() < 1e-6, "{first}");
    let way = first.signum();
    // Placed on the other side of the axis: on the other half, kept in the
    // file.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 4,
               "at": [middle - 5.0 * way, level]}),
    );
    let (placed, _) = rim(&doc, middle);
    assert!((placed + 3.25 * way).abs() < 1e-6, "{placed}");
    let stored = annotation(&doc, 4)["other_half"].clone();
    assert_eq!(stored, true, "{}", annotation(&doc, 4));
    // Saved and opened again on a kernel storing the same geometry.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, same_geometry(&doc)).unwrap();
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(annotation(&loaded, 4)["other_half"], true);
    let (reopened, _) = rim(&loaded, middle);
    assert!((reopened - placed).abs() < 1e-6, "{reopened}");
    // Its value dragged back across the axis: on the first half again.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 4,
               "move": [10.0 * way, 0.0]}),
    );
    let (dragged, _) = rim(&doc, middle);
    assert!((dragged - 3.25 * way).abs() < 1e-6, "{dragged}");
    assert!(annotation(&doc, 4).get("other_half").is_none());
    // Its ends named as the sheet shows them, the axis's first; it hides
    // the axis's end as a linear dimension hides one.
    let names = if way > 0.0 {
        json!(["left", "right"])
    } else {
        json!(["right", "left"])
    };
    assert_eq!(annotation(&doc, 4)["end_names"], names);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 4,
               "hide_end": "first"}),
    );
    assert_eq!(tips(&doc, 4).len(), 1);
}
