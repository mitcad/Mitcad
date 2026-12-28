// SPDX-License-Identifier: MIT
//! Hide Edge and Show Edge… in a drawing's view (mitcad#6952, GitHub
//! mitcad/Mitcad) on the mock kernel: an edge left out of one view and still
//! drawn in the other, left out after the model has changed, listed by the
//! view and brought back with its line as it was, by undo steps of their own
//! names. A hole's edge where it leaves through a round, a closed curve that
//! a view along the round's axis sees run out over an arc and back: picked
//! and dimensioned as that arc, and hidden like any edge; seen askew, on no
//! circle, picked along the curve the view draws.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The round's face.
const ROUND: &str = "F2:side(c1[c4,c2])";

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

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The undo step a Ctrl+Z would take back.
fn undo_name(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// The edge a click at a model point's place in a view picks (`by`: the
/// point from the view's place, sheet mm).
fn edge_at(doc: &Document<MockKernel>, id: u64, by: [f64; 2]) -> Value {
    let place = view(doc, id)["place"].clone();
    let at = [
        place[0].as_f64().unwrap() + by[0],
        place[1].as_f64().unwrap() + by[1],
    ];
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": id, "at": at, "want": "edge"}),
    )
}

fn edit_line(doc: &mut Document<MockKernel>, id: u64, fields: Value) -> Value {
    let mut c = json!({"cmd": "edit_drawing_line", "drawing": "D1", "view": id});
    for (k, v) in fields.as_object().unwrap() {
        c[k] = v.clone();
    }
    command(doc, c)
}

fn extrude(distance: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

fn line(z: f64) -> CurveGeometry {
    CurveGeometry::Line {
        start: [0.0, 0.0, z],
        end: [40.0, 0.0, z],
    }
}

/// The edge of a hole of diameter 9 square to the round of radius 10 about
/// the axis along y through (30, 0, 10), halfway along the round: closed.
fn notch() -> Vec<[f64; 3]> {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    (0..=60)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i % 60) / 60.0;
            let across = 4.5 * a.cos();
            let along = (100.0 - across * across).sqrt();
            [
                30.0 + (along + across) * s,
                15.0 + 4.5 * a.sin(),
                10.0 + (along - across) * s,
            ]
        })
        .collect()
}

/// A 40 x 30 x 20 block (F2.b0) at the origin and a drawing on A3 with two
/// front views at 1:1 (the model's (x, z) from each view's place). The
/// names of three of the block's edges: its top front edge, a line; its
/// tangent line at half its height, drawn with Tangent Edges alone; and the
/// closed edge [`notch`] on the round face [`ROUND`].
fn drawn() -> (Document<MockKernel>, [String; 3]) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": extrude(20.0)},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    doc.kernel().box_tangent_lines.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let of_round = |n: &&String| n.contains(ROUND) && n.contains(":start(");
    let closed = names.iter().find(of_round).cloned().expect("the notch");
    let mut others = names.iter().filter(|n| **n != closed).cloned();
    let (top, tangent) = (others.next().unwrap(), others.next().unwrap());
    let points = notch();
    {
        let kernel = doc.kernel();
        let mut curves = kernel.edge_curves.borrow_mut();
        curves.insert(top.clone(), line(20.0));
        curves.insert(tangent.clone(), line(10.0));
        curves.insert(
            closed.clone(),
            CurveGeometry::Other {
                kind: "bspline".to_owned(),
                start: points[0],
                end: points[0],
            },
        );
        kernel.surfaces.borrow_mut().insert(
            ROUND.to_owned(),
            SurfaceGeometry::Cylinder {
                origin: [30.0, 0.0, 10.0],
                axis: [0.0, 1.0, 0.0],
                radius: 10.0,
            },
        );
        kernel
            .sampled_edges
            .borrow_mut()
            .insert(closed.clone(), points.clone());
        kernel.body_curves.borrow_mut().push(points);
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for x in [80, 200] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "direction": "front", "at": [x, 120], "scale": "1:1"}),
        );
    }
    (doc, [top, tangent, closed])
}

/// The notch's middle in a front view, from the view's place.
fn on_notch() -> [f64; 2] {
    let s = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
    [30.0 + s, 10.0 + s]
}

#[test]
fn an_edge_hidden_in_one_view_stays_hidden_as_the_model_changes_and_comes_back() {
    let (mut doc, [top, _, _]) = drawn();
    assert_eq!(edge_at(&doc, 1, [20.0, 20.0])["pick"]["edge"], top.as_str());
    assert!(view(&doc, 1).get("hidden_edges").is_none());

    // Hidden in view 1 alone, by an undo step of its name.
    let name = json!({"body": "F2.b0", "edge": top});
    let hidden = edit_line(
        &mut doc,
        1,
        json!({"body": "F2.b0", "edge": top, "shown": false}),
    );
    assert_eq!(hidden["line"]["plain"], true, "{hidden}");
    assert_eq!(undo_name(&doc), "Hide edge in view 1 of Drawing1");
    assert!(edge_at(&doc, 1, [20.0, 20.0])["pick"].is_null());
    assert_eq!(edge_at(&doc, 2, [20.0, 20.0])["pick"]["edge"], top.as_str());
    let listed = view(&doc, 1)["hidden_edges"].clone();
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    assert_eq!(listed[0]["edge"], top.as_str(), "{listed}");
    assert_eq!(listed[0]["kind"], "line", "{listed}");
    assert_eq!(listed[0]["size"], "40", "{listed}");
    assert!(
        listed[0]["name"].as_str().is_some_and(|n| !n.is_empty()),
        "{listed}"
    );
    assert!(view(&doc, 2).get("hidden_edges").is_none());

    // The block 25 high: the edge, higher now, is still left out of view 1
    // alone, and nothing is warned of.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": extrude(25.0)}),
    );
    doc.kernel()
        .edge_curves
        .borrow_mut()
        .insert(top.clone(), line(25.0));
    command(&mut doc, json!({"cmd": "recompute"}));
    assert!(edge_at(&doc, 1, [20.0, 25.0])["pick"].is_null());
    // Update from Model.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "subject": {"type": "design"}}),
    );
    assert!(edge_at(&doc, 1, [20.0, 25.0])["pick"].is_null());
    assert_eq!(edge_at(&doc, 2, [20.0, 25.0])["pick"]["edge"], top.as_str());
    assert!(view(&doc, 1).get("warnings").is_none_or(Value::is_null));

    // Shown again: no choice is left, and Undo hides it again.
    let mut show = name;
    show["shown"] = json!(true);
    let shown = edit_line(&mut doc, 1, show);
    assert!(shown["line"].is_null(), "{shown}");
    assert_eq!(undo_name(&doc), "Show edge in view 1 of Drawing1");
    assert_eq!(edge_at(&doc, 1, [20.0, 25.0])["pick"]["edge"], top.as_str());
    let entry = view(&doc, 1);
    assert!(entry.get("hidden_edges").is_none(), "{entry}");
    assert_eq!(entry["lines_hidden"], 0, "{entry}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(edge_at(&doc, 1, [20.0, 25.0])["pick"].is_null());
}

#[test]
fn a_hidden_edge_shown_again_is_drawn_as_the_view_draws_it() {
    let (mut doc, [top, tangent, _]) = drawn();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"tangent_edges": true}}),
    );
    // The tangent edge is narrow; hidden with another edge and shown with
    // Show All Lines, which keeps their choices, it is narrow again.
    let before = edge_at(&doc, 1, [12.0, 10.0]);
    assert_eq!(before["pick"]["edge"], tangent.as_str(), "{before}");
    let pen = before["items"][0]["pen"].clone();
    assert!(pen.is_string() && pen != "thick", "{before}");
    let edges = json!([{"body": "F2.b0", "edge": tangent}, {"body": "F2.b0", "edge": top}]);
    edit_line(&mut doc, 1, json!({"edges": edges, "shown": false}));
    assert_eq!(undo_name(&doc), "Hide edges in view 1 of Drawing1");
    assert_eq!(view(&doc, 1)["lines_hidden"], 2);
    assert!(edge_at(&doc, 1, [12.0, 10.0])["pick"].is_null());
    command(
        &mut doc,
        json!({"cmd": "show_drawing_lines", "drawing": "D1", "view": 1}),
    );
    let after = edge_at(&doc, 1, [12.0, 10.0]);
    assert_eq!(after["pick"]["edge"], tangent.as_str(), "{after}");
    assert_eq!(after["items"][0]["pen"], pen, "{after}");
    // A width of its own is kept while the edge is hidden and shown.
    edit_line(
        &mut doc,
        1,
        json!({"body": "F2.b0", "edge": top, "width": "extra_thick"}),
    );
    assert_eq!(undo_name(&doc), "Edit line in view 1 of Drawing1");
    for shown in [false, true] {
        let answer = edit_line(
            &mut doc,
            1,
            json!({"body": "F2.b0", "edge": top, "shown": shown}),
        );
        assert_eq!(answer["line"]["width"], "extra_thick", "{answer}");
    }
    let wide = edge_at(&doc, 1, [20.0, 20.0]);
    assert_eq!(wide["items"][0]["pen"], "extra_thick", "{wide}");
}

#[test]
fn a_hidden_edge_is_taken_by_no_click_and_named_by_a_held_press() {
    let (mut doc, [top, _, _]) = drawn();
    // Without Hidden Edges and Tangent Edges, and with both: then every
    // line of the model is drawn but those left out one by one.
    for all in [false, true] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
                   "style": {"hidden_lines": all, "tangent_edges": all}}),
        );
        let edge = json!({"body": "F2.b0", "edge": top, "shown": false});
        edit_line(&mut doc, 1, edge);
        let place = view(&doc, 1)["place"].clone();
        let at = [
            place[0].as_f64().unwrap() + 20.0,
            place[1].as_f64().unwrap() + 20.0,
        ];
        // The Dimension tool's click takes it no more than an edge's.
        for want in ["edge", "any"] {
            let click = query(
                &doc,
                json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at,
                       "want": want}),
            );
            assert_ne!(click["pick"]["edge"], top.as_str(), "{all} {want}: {click}");
        }
        let held = query(
            &doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at,
                   "want": "edge", "choices": true}),
        );
        let listed = held["choices"]
            .as_array()
            .and_then(|list| list.iter().find(|c| c["pick"]["edge"] == top.as_str()))
            .cloned()
            .unwrap_or_else(|| panic!("{all}: not listed: {held}"));
        assert_eq!(listed["undrawn"], "left_out", "{all}: {listed}");
        command(&mut doc, json!({"cmd": "undo"}));
        let back = edge_at(&doc, 1, [20.0, 20.0]);
        assert_eq!(back["pick"]["edge"], top.as_str(), "{all}: {back}");
        assert!(back.get("undrawn").is_none(), "{all}: {back}");
    }
}

#[test]
fn a_closed_edge_seen_as_an_arc_is_picked_dimensioned_and_hidden_as_that_arc() {
    let (mut doc, [_, _, closed]) = drawn();
    let picked = edge_at(&doc, 1, on_notch());
    assert_eq!(picked["pick"]["edge"], closed.as_str(), "{picked}");
    assert_eq!(picked["seen"], "circle", "{picked}");
    // The arc it covers: about 53.5 degrees of the round's 10 mm.
    let arc = &picked["items"][0]["arc"];
    let number = |key: &str| arc[key].as_f64().unwrap_or(f64::NAN);
    assert!((number("radius") - 10.0).abs() < 1e-6, "{picked}");
    let covered = number("end") - number("start");
    assert!((covered - 2.0 * 0.45_f64.asin()).abs() < 5e-3, "{picked}");
    // Its radius, as another round edge's.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "radius",
               "picks": [{"body": "F2.b0", "edge": closed}], "at": [160, 160]}),
    );
    let entry = sheet(&doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == added["annotation"])
        .cloned()
        .expect("the radius");
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["label"], "R10", "{entry}");

    // Hidden by a click on it, in view 1 alone; the list names no size for
    // a curve that is no circle in the model.
    let place = view(&doc, 1)["place"].clone();
    let by = on_notch();
    let at = [
        place[0].as_f64().unwrap() + by[0],
        place[1].as_f64().unwrap() + by[1],
    ];
    edit_line(&mut doc, 1, json!({"at": at, "shown": false}));
    assert_ne!(
        edge_at(&doc, 1, on_notch())["pick"]["edge"],
        closed.as_str()
    );
    assert_eq!(
        edge_at(&doc, 2, on_notch())["pick"]["edge"],
        closed.as_str()
    );
    let listed = view(&doc, 1)["hidden_edges"].clone();
    assert_eq!(listed[0]["kind"], "curve", "{listed}");
    assert!(listed[0]["size"].is_null(), "{listed}");
}

#[test]
fn a_closed_edge_on_no_circle_in_the_view_is_picked_along_its_curve() {
    let (mut doc, [_, _, closed]) = drawn();
    // From above the notch is the outline of its hole askew: no circle. A
    // point of it a quarter of the way round, from the view's place.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [80, 220], "scale": "1:1"}),
    );
    let p = notch()[15];
    let picked = edge_at(&doc, 3, [p[0], p[1]]);
    assert_eq!(picked["pick"]["edge"], closed.as_str(), "{picked}");
    assert_eq!(picked["seen"], "curve", "{picked}");
    assert_eq!(picked["items"][0]["closed"], true, "{picked}");
    assert_eq!(picked["items"][0]["pen"], "thick", "{picked}");
    // Hidden, it is gone from there; front view 1 still draws it.
    edit_line(
        &mut doc,
        3,
        json!({"body": "F2.b0", "edge": closed, "shown": false}),
    );
    let gone = edge_at(&doc, 3, [p[0], p[1]]);
    assert_ne!(gone["pick"]["edge"], closed.as_str(), "{gone}");
    assert_eq!(
        edge_at(&doc, 1, on_notch())["pick"]["edge"],
        closed.as_str()
    );
}
