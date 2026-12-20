// SPDX-License-Identifier: MIT
//! Edit Spline of 2D drafting (mitcad#5220) through the JSON commands: a
//! spline drawn through fit points on the command line, then changed by
//! `drafting_edit_spline` (fit points added and moved, a kink, the end
//! tangents and the fit tolerance, closed, the fit data purged and made
//! again, control points added and weighted, the order raised, reversed,
//! joined and converted to a polyline), each change one undo step named
//! by it; refusals in words; the command line's Edit Spline as one undo
//! step; the changed splines written as DXF and read back the same.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// Types each text in turn on D1's command line; the last response.
fn typed(doc: &mut Document<MockKernel>, texts: &[&str]) -> Value {
    let mut last = Value::Null;
    for text in texts {
        last = command(
            doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1",
                   "input": {"input": "text", "text": text}}),
        );
        assert!(last.get("message").is_none(), "“{text}” refused: {last}");
    }
    last
}

fn enter(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    )
}

/// The model space's entities in draw order.
fn entities(doc: &Document<MockKernel>, drawing: &Value) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone()
}

fn entity(doc: &Document<MockKernel>, handle: &str) -> Value {
    entities(doc, &json!("D1"))
        .into_iter()
        .find(|e| e["handle"] == handle)
        .unwrap_or_else(|| panic!("no entity {handle}"))
}

fn points(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
                .collect()
        })
        .unwrap_or_default()
}

/// A design with a spline through four fit points in D1's model space;
/// its handle.
fn design() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    typed(&mut doc, &["spl", "0,0", "10,8", "20,-4", "30,5"]);
    enter(&mut doc);
    let spline = entities(&doc, &json!("D1"))
        .into_iter()
        .find(|e| e["type"] == "SPLINE")
        .expect("the spline");
    let handle = spline["handle"].as_str().unwrap().to_owned();
    (doc, handle)
}

fn edit(doc: &mut Document<MockKernel>, spline: &str, fields: Value) -> Value {
    let mut c = json!({"cmd": "drafting_edit_spline", "drawing": "D1", "spline": spline});
    for (k, v) in fields.as_object().unwrap() {
        c[k] = v.clone();
    }
    command(doc, c)
}

#[test]
fn each_edit_is_one_undo_step_named_by_it() {
    let (mut doc, h) = design();
    let r = edit(
        &mut doc,
        &h,
        json!({"edit": "add_fit", "index": 1, "at": [15, 6]}),
    );
    assert_eq!(r["type"], "SPLINE", "{r}");
    assert_eq!(r["handle"], h.as_str());
    assert_eq!(undo_label(&doc), "Edit Spline: Add fit point");
    let s = entity(&doc, &h);
    assert_eq!(
        points(&s["fit"]),
        [
            [0.0, 0.0],
            [10.0, 8.0],
            [15.0, 6.0],
            [20.0, -4.0],
            [30.0, 5.0]
        ]
    );
    assert_eq!(points(&s["control"]).len(), 7, "fitted again: {s}");

    edit(
        &mut doc,
        &h,
        json!({"edit": "move_fit", "index": 4, "at": [32, 2]}),
    );
    assert_eq!(points(&entity(&doc, &h)["fit"])[4], [32.0, 2.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(points(&entity(&doc, &h)["fit"])[4], [30.0, 5.0]);

    edit(&mut doc, &h, json!({"edit": "kink", "at": [10, 8]}));
    assert_eq!(entity(&doc, &h)["kinks"], json!([1]));
    edit(
        &mut doc,
        &h,
        json!({"edit": "tangents", "start_tangent": [0, 3]}),
    );
    let s = entity(&doc, &h);
    assert_eq!(s["start_tangent"], json!([0.0, 1.0]), "{s}");
    assert!(s.get("end_tangent").is_none(), "{s}");
    edit(&mut doc, &h, json!({"edit": "tolerance", "value": 0.25}));
    assert_eq!(entity(&doc, &h)["fit_tolerance"], json!(0.25));
    edit(&mut doc, &h, json!({"edit": "close"}));
    assert_eq!(entity(&doc, &h)["closed"], json!(true));
    assert_eq!(undo_label(&doc), "Edit Spline: Close");
    edit(&mut doc, &h, json!({"edit": "purge_fit"}));
    let s = entity(&doc, &h);
    assert!(s.get("fit").is_none(), "{s}");
    edit(&mut doc, &h, json!({"edit": "to_fit"}));
    assert!(!points(&entity(&doc, &h)["fit"]).is_empty());
}

#[test]
fn control_point_edits_reverse_join_and_polyline() {
    let (mut doc, h) = design();
    let count = points(&entity(&doc, &h)["control"]).len();
    edit(&mut doc, &h, json!({"edit": "add_control", "at": [15, 3]}));
    let s = entity(&doc, &h);
    assert_eq!(points(&s["control"]).len(), count + 1);
    assert!(s.get("fit").is_none(), "the fit data goes: {s}");
    edit(
        &mut doc,
        &h,
        json!({"edit": "weight", "index": 2, "value": 2}),
    );
    assert_eq!(entity(&doc, &h)["weights"][2], json!(2.0));
    edit(&mut doc, &h, json!({"edit": "elevate_order", "value": 5}));
    assert_eq!(entity(&doc, &h)["degree"], json!(4));
    edit(
        &mut doc,
        &h,
        json!({"edit": "move_control", "index": 1, "at": [3, 9]}),
    );
    assert_eq!(points(&entity(&doc, &h)["control"])[1], [3.0, 9.0]);
    edit(&mut doc, &h, json!({"edit": "delete_control", "index": 1}));
    edit(&mut doc, &h, json!({"edit": "reverse"}));
    let c = points(&entity(&doc, &h)["control"]);
    assert_eq!(c[0], [30.0, 5.0]);

    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1",
               "entities": [{"type": "LINE", "start": [0, 0], "end": [-10, 0]}]}),
    );
    let line = entities(&doc, &json!("D1"))
        .into_iter()
        .find(|e| e["type"] == "LINE")
        .unwrap()["handle"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = edit(&mut doc, &h, json!({"edit": "join", "objects": [line]}));
    assert_eq!(r["joined"], json!([line]), "{r}");
    assert!(
        entities(&doc, &json!("D1"))
            .iter()
            .all(|e| e["type"] != "LINE")
    );
    assert_eq!(undo_label(&doc), "Edit Spline: Join");

    let r = edit(&mut doc, &h, json!({"edit": "to_polyline", "value": 3}));
    assert_eq!(r["type"], "LWPOLYLINE", "{r}");
    assert_eq!(entity(&doc, &h)["type"], "LWPOLYLINE");
}

#[test]
fn a_refusal_says_in_words_what_is_wrong() {
    let (mut doc, h) = design();
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_spline", "drawing": "D1", "spline": h,
               "edit": "move_fit", "index": 9, "at": [0, 0]}),
    );
    assert!(e.contains("The spline has no such fit point."), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_spline", "drawing": "D1", "spline": h,
               "edit": "move_fit", "at": [0, 0]}),
    );
    assert!(e.contains("needs the point's index"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_spline", "drawing": "D1", "spline": h,
               "edit": "open"}),
    );
    assert!(e.contains("The spline is open already."), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_spline", "drawing": "D1", "spline": h,
               "edit": "bend"}),
    );
    assert!(e.contains("There is no spline edit bend"), "{e}");
}

#[test]
fn the_command_line_s_edit_spline_is_one_undo_step() {
    let (mut doc, h) = design();
    let r = typed(&mut doc, &["spe"]);
    assert_eq!(r["command"], "splinedit", "{r}");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "selection", "handles": [h]}}),
    );
    typed(&mut doc, &["f", "m", "n", "10,12", "exit", "c", "exit"]);
    let r = typed(&mut doc, &["exit"]);
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(
        r["undo"], "Edit Spline in the model space of Drawing1",
        "{r}"
    );
    let s = entity(&doc, &h);
    assert_eq!(points(&s["fit"])[1], [10.0, 12.0]);
    assert_eq!(s["closed"], json!(true));
    command(&mut doc, json!({"cmd": "undo"}));
    let s = entity(&doc, &h);
    assert_eq!(points(&s["fit"])[1], [10.0, 8.0]);
    assert!(s.get("closed").is_none(), "{s}");
}

#[test]
fn changed_splines_are_written_as_dxf_and_read_back_the_same() {
    let (mut doc, h) = design();
    edit(&mut doc, &h, json!({"edit": "kink", "at": [20, -4]}));
    edit(
        &mut doc,
        &h,
        json!({"edit": "tangents", "start_tangent": [1, 1], "end_tangent": [0, -1]}),
    );
    edit(&mut doc, &h, json!({"edit": "tolerance", "value": 0.125}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "SPLINE", "degree": 2, "knots": [0, 0, 0, 0.5, 1, 1, 1],
             "control": [[0, 20], [5, 30], [10, 20], [15, 30]],
             "weights": [1, 2, 1, 1]}]}),
    );
    let before: Vec<Value> = entities(&doc, &json!("D1"))
        .into_iter()
        .filter(|e| e["type"] == "SPLINE")
        .collect();
    assert_eq!(before.len(), 2);
    let dir = unique_temp_dir("drafting-spline-5220");
    let path = dir.join("splines.dxf");
    let fields = [
        "degree",
        "knots",
        "control",
        "weights",
        "fit",
        "closed",
        "periodic",
        "fit_tolerance",
        "kinks",
    ];
    for version in ["r2000", "r2010", "r2018"] {
        command(
            &mut doc,
            json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                   "path": path.to_str().unwrap(), "version": version}),
        );
        let r = command(
            &mut doc,
            json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(),
                   "name": format!("Again {version}")}),
        );
        let after: Vec<Value> = entities(&doc, &r["drawing"])
            .into_iter()
            .filter(|e| e["type"] == "SPLINE")
            .collect();
        assert_eq!(after.len(), 2, "{version}");
        for (a, b) in after.iter().zip(&before) {
            for field in fields {
                assert_eq!(a.get(field), b.get(field), "{version} {field}");
            }
            for field in ["start_tangent", "end_tangent"] {
                if b.get(field).is_none() {
                    assert!(a.get(field).is_none(), "{version} {field}");
                    continue;
                }
                let (pa, pb) = (points(&json!([a[field]])), points(&json!([b[field]])));
                assert!(
                    (pa[0][0] - pb[0][0]).abs() < 1e-12 && (pa[0][1] - pb[0][1]).abs() < 1e-12,
                    "{version} {field}: {a} {b}"
                );
            }
        }
    }
}
