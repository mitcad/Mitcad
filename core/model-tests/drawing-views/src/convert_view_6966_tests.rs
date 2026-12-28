// SPDX-License-Identifier: MIT
//! A drawing's projected view made a base view and a base view made a
//! projected view (mitcad#6966, GitHub #1981) on the mock kernel:
//! `convert_drawing_view`.
//!
//! - To base: the sheet draws the same, the view's dimension, note and
//!   detail stay, what it took from its parent (scale, style, breaks) is its
//!   own, deleting its old parent leaves it, and undo makes it projected
//!   again.
//! - To projected, in both projection methods: the view moves onto its
//!   parent's line with the detail from it, keeps its dimension, and moves
//!   and goes with its parent; one drawn before its parent too.
//! - Refused, the sheet as it was: a view that looks another way or is
//!   turned otherwise, one of the view's own dependents, the view itself,
//!   other kinds and other subjects.
//! - An isometric view's Hidden Edges and the measuring of a view along no
//!   axis stay as they were.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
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

/// What a conversion answers of its own, without what every command's
/// answer has (`error`, `recomputed`).
fn converted(doc: &mut Document<MockKernel>, conversion: Value) -> Value {
    let mut answer = command(doc, conversion);
    let fields = answer.as_object_mut().unwrap();
    assert_eq!(fields.remove("error"), Some(Value::Null));
    assert_eq!(fields.remove("recomputed"), Some(json!(0)));
    answer
}

/// The refusal of a command that must leave the drawing as it was.
fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    let before = sheet(doc);
    let error = match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    };
    assert_eq!(sheet(doc), before, "{command} changed the sheet");
    error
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

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn listed(doc: &Document<MockKernel>, list: &str, id: u64) -> Value {
    sheet(doc)[list]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no {id} in {list}"))
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    listed(doc, "views", id)
}

/// A view without what follows from the sheet's scale, which is another
/// view's: whether its label says its own scale, and the scale it could
/// follow (mitcad#6965).
fn itself(doc: &Document<MockKernel>, id: u64) -> Value {
    let mut view = view(doc, id);
    let fields = view.as_object_mut().unwrap();
    for of_the_sheet in ["label", "label_at", "label_box", "sheet_scale_text"] {
        fields.remove(of_the_sheet);
    }
    view
}

fn place(doc: &Document<MockKernel>, id: u64) -> [f64; 2] {
    let place = view(doc, id)["place"].clone();
    [place[0].as_f64().unwrap(), place[1].as_f64().unwrap()]
}

fn width(doc: &Document<MockKernel>, id: u64) -> f64 {
    let area = view(doc, id)["box"].clone();
    area[1][0].as_f64().unwrap() - area[0][0].as_f64().unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn added(doc: &mut Document<MockKernel>, cmd: Value) -> u64 {
    let result = command(doc, cmd);
    result["annotation"]
        .as_u64()
        .or_else(|| result["view"].as_u64())
        .unwrap_or_else(|| panic!("{result}"))
}

fn base(doc: &mut Document<MockKernel>, direction: &str, at: [f64; 2]) -> u64 {
    added(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "direction": direction, "at": at, "scale": "1:1"}),
    )
}

fn projected(doc: &mut Document<MockKernel>, parent: u64, side: &str) -> u64 {
    added(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected",
               "parent": parent, "side": side}),
    )
}

fn to_base(view: u64) -> Value {
    json!({"cmd": "convert_drawing_view", "drawing": "D1", "view": view, "to": "base"})
}

fn to_projected(view: u64, parent: u64) -> Value {
    json!({"cmd": "convert_drawing_view", "drawing": "D1", "view": view, "to": "projected",
           "parent": parent})
}

/// A 40 x 30 x 20 block with a drawing without views, and the names of
/// three edges the kernel lists: the right side's front and back upright
/// ones, 30 apart, and a circle of radius 5 on the top.
fn block() -> (Document<MockKernel>, Vec<String>) {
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
        for (name, y) in [(&names[0], 0.0), (&names[1], 30.0)] {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [40.0, y, 0.0],
                    end: [40.0, y, 20.0],
                },
            );
        }
        curves.insert(
            names[2].clone(),
            CurveGeometry::Circle {
                center: [20.0, 15.0, 20.0],
                normal: [0.0, 0.0, 1.0],
                radius: 5.0,
                start: [25.0, 15.0, 20.0],
                end: [25.0, 15.0, 20.0],
            },
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    (doc, names)
}

fn pick(edge: &str) -> Value {
    json!({"body": "F2.b0", "edge": edge})
}

#[test]
fn a_projected_view_made_a_base_view_draws_the_same_and_outlives_its_parent() {
    let (mut doc, names) = block();
    let front = base(&mut doc, "front", [100.0, 100.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": front, "scale": "2:1",
               "style": {"hidden_lines": true}}),
    );
    let top = projected(&mut doc, front, "above");
    let at = place(&doc, top);
    let detail = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": top,
               "center": [at[0] + 40.0, at[1] + 30.0], "radius": 15, "at": [320, 200]}),
    );
    let diameter = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": top, "type": "diameter",
               "picks": [pick(&names[2])]}),
    );
    let note = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": top, "type": "note",
               "picks": [pick(&names[2])], "text": "BORE"}),
    );
    assert_eq!(listed(&doc, "annotations", diameter)["broken"], false);
    let before = sheet(&doc);

    let answer = converted(&mut doc, to_base(top));
    assert_eq!(
        answer,
        json!({"drawing": "D1", "view": top, "type": "base"})
    );
    assert_eq!(
        undo_label(&doc),
        format!("Convert view {top} of Drawing1 to a base view")
    );
    // Every line, text and mark of the sheet where it was.
    let after = sheet(&doc);
    assert_eq!(after["groups"], before["groups"]);
    assert_eq!(after["annotations"], before["annotations"]);
    let made = view(&doc, top);
    assert_eq!(made["type"], "base");
    assert_eq!(made["parent"], Value::Null);
    assert_eq!(made["direction"], "top", "{made}");
    assert_eq!(made["scale_text"], "2:1", "{made}");
    assert_eq!(made["own_scale"], true);
    assert_eq!(made["own_style"], true);
    assert_eq!(made["style"]["hidden_lines"], true);
    assert_eq!(view(&doc, detail)["parent"], top);

    // Its old parent changed and deleted leaves it as it is.
    let made = itself(&doc, top);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": front, "move": [15, 5],
               "scale": "1:1"}),
    );
    assert_eq!(itself(&doc, top), made);
    let gone = command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": front}),
    );
    assert_eq!(gone["deleted"], json!([front]));
    assert_eq!(itself(&doc, top), made);
    for id in [diameter, note] {
        assert_eq!(listed(&doc, "annotations", id)["broken"], false);
    }

    // Undone step by step: the projected view again.
    for _ in 0..3 {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(sheet(&doc), before);
    // Deleting a view still deletes the views from it.
    let gone = command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": front}),
    );
    assert_eq!(gone["deleted"], json!([front, top, detail]));
}

#[test]
fn a_base_view_made_a_projected_view_snaps_in_line_and_follows_its_parent() {
    for (projection, side) in [("third_angle", "right"), ("first_angle", "left")] {
        let (mut doc, names) = block();
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "projection": projection}),
        );
        let front = base(&mut doc, "front", [100.0, 120.0]);
        let right = base(&mut doc, "right", [220.0, 150.0]);
        let width = added(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": right,
                   "type": "linear", "picks": [pick(&names[0]), pick(&names[1])],
                   "tolerance": {"type": "symmetric", "value": 0.1}}),
        );
        let at = place(&doc, right);
        let detail = added(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": right,
                   "center": [at[0] + 15.0, at[1] + 10.0], "radius": 6, "at": [320, 200]}),
        );
        let label = listed(&doc, "annotations", width)["label"].clone();
        assert_eq!(label, "30 ±0.1");
        let before = sheet(&doc);
        let (from, circle) = (place(&doc, right), place(&doc, detail));

        let answer = converted(&mut doc, to_projected(right, front));
        assert_eq!(
            answer,
            json!({"drawing": "D1", "view": right, "type": "projected", "parent": front,
                   "side": side})
        );
        assert_eq!(
            undo_label(&doc),
            format!("Convert view {right} of Drawing1 to a projected view")
        );
        let made = view(&doc, right);
        assert_eq!(made["type"], "projected");
        assert_eq!(made["parent"], front);
        assert_eq!(made["side"], side);
        assert_eq!(made["aligned"], "y");
        assert_eq!(made["inherit_breaks"], false);
        // Its scale is its parent's: taken from it.
        assert_eq!(made["own_scale"], false);
        // On the front's level, where it stood across; the detail with it.
        let level = place(&doc, front)[1];
        let to = place(&doc, right);
        assert!(!near(from[1], level), "{from:?}");
        assert!(near(to[0], from[0]) && near(to[1], level), "{to:?}");
        let moved = place(&doc, detail);
        assert!(
            near(moved[0], circle[0]) && near(moved[1] - circle[1], to[1] - from[1]),
            "{moved:?}"
        );
        let kept = listed(&doc, "annotations", width);
        assert_eq!(kept["label"], label);
        assert_eq!(kept["broken"], false);

        // It moves with its parent, and goes with it.
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": front, "move": [10, 5]}),
        );
        let followed = place(&doc, right);
        assert!(
            near(followed[0], to[0] + 10.0) && near(followed[1], to[1] + 5.0),
            "{followed:?}"
        );
        for _ in 0..2 {
            command(&mut doc, json!({"cmd": "undo"}));
        }
        assert_eq!(sheet(&doc), before);
        command(&mut doc, to_projected(right, front));
        let gone = command(
            &mut doc,
            json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": front}),
        );
        assert_eq!(gone["deleted"], json!([front, right, detail]));
    }
}

#[test]
fn a_view_added_before_its_new_parent_keeps_its_own_scale_and_views() {
    let (mut doc, _) = block();
    let right = base(&mut doc, "right", [220.0, 150.0]);
    let back = projected(&mut doc, right, "right");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": right, "scale": "1:2"}),
    );
    let front = base(&mut doc, "front", [100.0, 120.0]);
    command(&mut doc, to_projected(right, front));
    let order: Vec<Value> = sheet(&doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].clone())
        .collect();
    assert_eq!(order, [json!(front), json!(right), json!(back)]);
    let made = view(&doc, right);
    assert_eq!(made["own_scale"], true);
    assert_eq!(made["scale_text"], "1:2");
    assert_eq!(view(&doc, back)["parent"], right);
    assert_eq!(view(&doc, back)["scale_text"], "1:2");
    // The design file reads it again.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(view(&opened, right)["parent"], front);
}

#[test]
fn a_view_that_would_look_another_way_is_refused_and_a_turned_one_taken() {
    let (mut doc, names) = block();
    let front = base(&mut doc, "front", [100.0, 120.0]);
    let right = base(&mut doc, "right", [220.0, 120.0]);
    let top = base(&mut doc, "top", [230.0, 220.0]);
    let again = base(&mut doc, "front", [330.0, 120.0]);
    // No side of a front view shows the front.
    let error = refused(&mut doc, to_projected(again, front));
    assert!(error.contains("looks another way"), "{error}");
    // Above the right view the top is seen turned a quarter.
    let error = refused(&mut doc, to_projected(top, right));
    assert!(error.contains("turned on the sheet"), "{error}");
    let diameter = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": top, "type": "diameter",
               "picks": [pick(&names[2])]}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": top, "rotation": -90}),
    );
    let before = width(&doc, top);
    let answer = command(&mut doc, to_projected(top, right));
    assert_eq!(answer["side"], "above");
    let made = view(&doc, top);
    assert_eq!(made["rotation"], 0.0);
    assert!(near(place(&doc, top)[0], place(&doc, right)[0]));
    assert!(near(width(&doc, top), before));
    assert_eq!(listed(&doc, "annotations", diameter)["broken"], false);
}

#[test]
fn a_dependent_the_view_itself_and_other_views_are_refused() {
    let (mut doc, _) = block();
    let front = base(&mut doc, "front", [100.0, 120.0]);
    let above = projected(&mut doc, front, "above");
    let corner = projected(&mut doc, above, "right");
    for dependent in [above, corner] {
        let error = refused(&mut doc, to_projected(front, dependent));
        assert!(error.contains("comes from the view"), "{error}");
    }
    let error = refused(&mut doc, to_projected(front, front));
    assert!(error.contains("not projected from itself"), "{error}");
    let error = refused(&mut doc, to_projected(above, front));
    assert!(error.contains("only a base view"), "{error}");
    let error = refused(&mut doc, to_base(front));
    assert!(error.contains("only a projected view"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "convert_drawing_view", "drawing": "D1", "view": front, "to": "projected"}),
    );
    assert!(error.contains("needs the view it comes from"), "{error}");
    // Another body beside the block: a view of it alone.
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [50, 0], "width": 20, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    let other = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "right",
               "at": [300, 120], "scale": "1:1",
               "subject": {"type": "bodies", "bodies": [{"body": "F4.b0"}]}}),
    );
    let error = refused(&mut doc, to_projected(other, front));
    assert!(error.contains("show different things"), "{error}");
    // A view of another sheet.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let elsewhere = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 1, "type": "base",
               "direction": "front", "scale": "1:1"}),
    );
    let error = refused(&mut doc, to_projected(front, elsewhere));
    assert!(error.contains("on its own sheet"), "{error}");
}

#[test]
fn the_breaks_a_view_inherited_are_its_own_once_it_is_a_base_view() {
    let (mut doc, _) = block();
    let front = base(&mut doc, "front", [100.0, 120.0]);
    let top = projected(&mut doc, front, "above");
    let long = width(&doc, top);
    let at = place(&doc, front);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": front,
               "add_break": {"direction": "horizontal", "from": [at[0] + 8.0, at[1] + 10.0],
                             "to": [at[0] + 30.0, at[1] + 10.0]}}),
    );
    let short = width(&doc, top);
    assert!(short < long - 5.0, "{short} of {long}");
    let before = sheet(&doc)["groups"].clone();
    command(&mut doc, to_base(top));
    assert_eq!(sheet(&doc)["groups"], before);
    let made = view(&doc, top);
    assert_eq!(made["inherit_breaks"], false);
    assert_eq!(made["breaks"].as_array().unwrap().len(), 1, "{made}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": front, "breaks": []}),
    );
    assert!(near(width(&doc, top), short));
}

#[test]
fn an_isometric_views_hidden_edges_and_its_views_styles_stay() {
    let (mut doc, _) = block();
    let front = base(&mut doc, "front", [100.0, 100.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": front,
               "style": {"hidden_lines": true}}),
    );
    // From a corner: isometric, its hidden edges off whatever its parent's.
    let corner = projected(&mut doc, front, "above_right");
    let from_corner = projected(&mut doc, corner, "right");
    let styles = |doc: &Document<MockKernel>| {
        // Left out of the style while they are off.
        [corner, from_corner].map(|id| view(doc, id)["style"]["hidden_lines"] == true)
    };
    let before = styles(&doc);
    assert_eq!(before, [false, true]);
    let spot = place(&doc, corner);
    command(&mut doc, to_base(corner));
    assert_eq!(view(&doc, corner)["direction"], "iso");
    assert_eq!(styles(&doc), before);
    // And back: from a corner it is on no line, so it stays where it is.
    let answer = command(&mut doc, to_projected(corner, front));
    assert_eq!(answer["side"], "above_right");
    assert_eq!(styles(&doc), before);
    assert_eq!(place(&doc, corner), spot);
}

#[test]
fn a_view_square_to_an_inclined_face_is_measured_as_before() {
    let (mut doc, _) = block();
    doc.kernel().box_holes.set(Some(6.6));
    let s = std::f64::consts::FRAC_1_SQRT_2;
    // The top face turned to face the eye of a view along (0, -1, 1).
    doc.kernel().surfaces.borrow_mut().insert(
        format!("F2:end({R})"),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 20.0],
            normal: [0.0, -s, s],
        },
    );
    let given = |doc: &mut Document<MockKernel>, eye: [f64; 3], at: [f64; 2]| {
        added(
            doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "direction": {"toward_eye": eye, "x_axis": [1, 0, 0]}, "at": at,
                   "scale": "1:1"}),
        )
    };
    let table = |view: u64| {
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view,
               "type": "hole_table", "at": [250, 280]})
    };
    // Above `below` the inclined face is seen square on.
    let below = given(&mut doc, [0.0, -s, -s], [100.0, 90.0]);
    let square = given(&mut doc, [0.0, -s, s], [150.0, 200.0]);
    let holes = added(&mut doc, table(square));
    let label = listed(&doc, "annotations", holes);
    assert_eq!(label["broken"], false, "{label}");
    let answer = command(&mut doc, to_projected(square, below));
    assert_eq!(answer["side"], "above");
    assert_eq!(listed(&doc, "annotations", holes)["broken"], false);

    // A projected view there takes no hole table, nor as a base view until
    // its direction is given again.
    let above = projected(&mut doc, below, "above");
    let error = refused(&mut doc, table(above));
    assert!(error.contains("from an angle"), "{error}");
    command(&mut doc, to_base(above));
    let error = refused(&mut doc, table(above));
    assert!(error.contains("from an angle"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": above,
               "direction": {"toward_eye": [0, -s, s], "x_axis": [1, 0, 0]}}),
    );
    let holes = added(&mut doc, table(above));
    assert_eq!(listed(&doc, "annotations", holes)["broken"], false);
}
