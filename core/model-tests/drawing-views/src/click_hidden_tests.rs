// SPDX-License-Identifier: MIT
//! Hidden and tangent lines and a plain click of a drawing's annotation
//! tools (mitcad#3499, a follow-up of mitcad#3175, GitHub
//! mitcad/Mitcad#1098) on the mock kernel: a click or a hover takes an
//! edge that lies on a hidden line, or on a line between faces that meet
//! tangentially, and its end points, only where the view draws them (its
//! hidden lines and tangent edges shown); otherwise nothing of them, and a
//! press held still lists them, named as hidden or tangent. A dimension
//! made from the list keeps its reference as picked.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The hidden line's ends on the block's bottom, and the tangent line's
/// on its top (model x, y; the top view's x and y).
const HIDDEN: [[f64; 2]; 2] = [[5.0, 10.0], [35.0, 10.0]];
const TANGENT: [[f64; 2]; 2] = [[5.0, 22.0], [35.0, 22.0]];
/// A hidden tangent line's ends on the block's bottom ([`block_with`],
/// mitcad#3571), between the other two.
const HIDDEN_TANGENT: [[f64; 2]; 2] = [[5.0, 16.0], [35.0, 16.0]];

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn line(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Line { start, end }
}

/// A 40 x 30 x 20 block (F2.b0) seen in the top view (view 2: the model's
/// x and y at 1:1) of a drawing whose front view is view 1. Its edge 0 a
/// line along x on its bottom (y 10, z 0), which the block hides from
/// above: the kernel gives it as a hidden line when asked for hidden
/// edges; its edge 1 a line along x on its top (y 22, z 20) between faces
/// that meet tangentially: given as a tangent line when asked for tangent
/// edges; its edge 2 the top's front edge (y 0), on the block's box. The
/// view shows neither line at first (the mock's view draws the block's
/// box besides them).
fn block() -> (Document<MockKernel>, Vec<String>) {
    block_with(false)
}

/// The [`block`], with `hidden_tangent` also its edge 3 a line along x on
/// its bottom (y 16, z 0) between faces that meet tangentially, which the
/// block hides from above (mitcad#3571): the kernel gives it as a hidden
/// tangent line only when asked for both hidden and tangent edges.
fn block_with(hidden_tangent: bool) -> (Document<MockKernel>, Vec<String>) {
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
    let at = |p: [f64; 2], z: f64| [p[0], p[1], z];
    let hidden = [at(HIDDEN[0], 0.0), at(HIDDEN[1], 0.0)];
    let tangent = [at(TANGENT[0], 20.0), at(TANGENT[1], 20.0)];
    {
        let mut edge_curves = doc.kernel().edge_curves.borrow_mut();
        edge_curves.insert(names[0].clone(), line(hidden[0], hidden[1]));
        edge_curves.insert(names[1].clone(), line(tangent[0], tangent[1]));
        edge_curves.insert(names[2].clone(), line([0.0, 0.0, 20.0], [40.0, 0.0, 20.0]));
    }
    doc.kernel()
        .hidden_curves
        .borrow_mut()
        .push(hidden.to_vec());
    doc.kernel()
        .tangent_curves
        .borrow_mut()
        .push(tangent.to_vec());
    if hidden_tangent {
        assert!(names.len() >= 4, "{names:?}");
        let both = [at(HIDDEN_TANGENT[0], 0.0), at(HIDDEN_TANGENT[1], 0.0)];
        doc.kernel()
            .edge_curves
            .borrow_mut()
            .insert(names[3].clone(), line(both[0], both[1]));
        doc.kernel()
            .hidden_tangent_curves
            .borrow_mut()
            .push(both.to_vec());
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    (doc, names)
}

/// The top view's hidden lines and tangent edges shown or not.
fn show(doc: &mut Document<MockKernel>, hidden: bool, tangent: bool) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2,
               "style": {"hidden_lines": hidden, "tangent_edges": tangent}}),
    );
}

/// Where a point of the block (the top view's) is on the sheet.
fn on_top(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 2)
        .cloned()
        .expect("the top view");
    let place = point(&view["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// What a click of the Dimension tool's Auto at a point of the top view
/// takes; with `choices`, what a press held still there lists.
fn pick(doc: &Document<MockKernel>, at: [f64; 2], choices: bool) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 2,
                           "at": on_top(doc, at)});
    if choices {
        asked["choices"] = json!(true);
    }
    query(doc, asked)
}

/// The held press's choice of an edge (its end `point` when given), with
/// its words' flag.
fn listed(held: &Value, edge: &str, point: Option<&str>) -> Value {
    held["choices"]
        .as_array()
        .unwrap_or_else(|| panic!("no choices: {held}"))
        .iter()
        .find(|c| {
            c["pick"]["edge"] == edge
                && match point {
                    Some(p) => c["pick"]["point"] == p,
                    None => c["pick"].get("point").is_none() && c["pick"].get("extreme").is_none(),
                }
        })
        .cloned()
        .unwrap_or_else(|| panic!("{edge} {point:?} not listed: {held}"))
}

/// The places a click on each line tries: along it and its ends.
fn along(ends: [[f64; 2]; 2]) -> [[f64; 2]; 3] {
    let [a, b] = ends;
    [[(a[0] + b[0]) / 2.0, a[1] + 0.2], a, b]
}

#[test]
fn a_click_takes_no_hidden_or_tangent_line_the_view_does_not_draw() {
    let (doc, names) = block();
    // Neither shown: every click on either line or at its ends takes
    // nothing of it.
    for (ends, edge) in [(HIDDEN, &names[0]), (TANGENT, &names[1])] {
        for at in along(ends) {
            let answer = pick(&doc, at, false);
            assert_ne!(answer["pick"]["edge"], edge.as_str(), "{at:?}: {answer}");
        }
    }
    // The held press lists each line and its end, named as what it is.
    let mid = along(HIDDEN)[0];
    let held = pick(&doc, mid, true);
    assert_ne!(held["pick"]["edge"], names[0].as_str(), "{held}");
    let hidden = listed(&held, &names[0], None);
    assert_eq!(hidden["undrawn"], "hidden", "{hidden}");
    assert_eq!(hidden["seen"], "line", "{hidden}");
    let held = pick(&doc, HIDDEN[0], true);
    let end = listed(&held, &names[0], Some("start"));
    assert_eq!(end["undrawn"], "hidden", "{end}");
    let held = pick(&doc, along(TANGENT)[0], true);
    assert_ne!(held["pick"]["edge"], names[1].as_str(), "{held}");
    let tangent = listed(&held, &names[1], None);
    assert_eq!(tangent["undrawn"], "tangent", "{tangent}");
}

#[test]
fn a_click_takes_hidden_and_tangent_lines_where_the_view_draws_them() {
    let (mut doc, names) = block();
    // Hidden lines shown, tangent edges not: the hidden line and its ends
    // are taken, the tangent line still not.
    show(&mut doc, true, false);
    let taken = pick(&doc, along(HIDDEN)[0], false);
    assert_eq!(taken["pick"]["edge"], names[0].as_str(), "{taken}");
    assert!(taken["pick"].get("point").is_none(), "{taken}");
    assert_eq!(taken["seen"], "line", "{taken}");
    assert!(taken.get("undrawn").is_none(), "{taken}");
    let start = pick(&doc, HIDDEN[0], false);
    assert_eq!(start["pick"]["edge"], names[0].as_str(), "{start}");
    assert_eq!(start["pick"]["point"], "start", "{start}");
    let answer = pick(&doc, along(TANGENT)[0], false);
    assert_ne!(answer["pick"]["edge"], names[1].as_str(), "{answer}");
    let held = pick(&doc, along(TANGENT)[0], true);
    assert_eq!(
        listed(&held, &names[1], None)["undrawn"],
        "tangent",
        "{held}"
    );
    // Both shown: both taken; the held press lists them too, the click's
    // own pick first, not named as undrawn.
    show(&mut doc, true, true);
    for (ends, edge) in [(HIDDEN, &names[0]), (TANGENT, &names[1])] {
        let taken = pick(&doc, along(ends)[0], false);
        assert_eq!(taken["pick"]["edge"], edge.as_str(), "{taken}");
        assert!(taken["pick"].get("point").is_none(), "{taken}");
        let end = pick(&doc, ends[1], false);
        assert_eq!(end["pick"]["edge"], edge.as_str(), "{end}");
        assert_eq!(end["pick"]["point"], "end", "{end}");
        let held = pick(&doc, along(ends)[0], true);
        assert_eq!(held["choices"][0]["pick"], taken["pick"], "{held}");
        assert!(listed(&held, edge, None).get("undrawn").is_none(), "{held}");
    }
    // Tangent edges shown, hidden lines not: the tangent line taken, the
    // hidden one not.
    show(&mut doc, false, true);
    let taken = pick(&doc, along(TANGENT)[0], false);
    assert_eq!(taken["pick"]["edge"], names[1].as_str(), "{taken}");
    let answer = pick(&doc, along(HIDDEN)[0], false);
    assert_ne!(answer["pick"]["edge"], names[0].as_str(), "{answer}");
}

#[test]
fn a_dimension_to_a_hidden_line_from_the_held_press_keeps_it() {
    let (mut doc, names) = block();
    // The block's front edge (y 0) to the hidden line chosen from the
    // list: 10 apart; still measured with hidden lines shown later.
    let front = pick(&doc, [20.0, 0.0], false);
    assert_eq!(front["pick"]["edge"], names[2].as_str(), "{front}");
    let held = pick(&doc, along(HIDDEN)[0], true);
    let hidden = listed(&held, &names[0], None);
    let at = on_top(&doc, [50.0, 5.0]);
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "dimension",
               "picks": [front["pick"], hidden["pick"]], "at": at}),
    );
    let entry = annotation(&doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), 10.0), "{entry}");
    assert_eq!(entry["picks"][1]["edge"], names[0].as_str(), "{entry}");
    show(&mut doc, true, true);
    let entry = annotation(&doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), 10.0), "{entry}");
    assert_eq!(entry["picks"][1]["edge"], names[0].as_str(), "{entry}");
}

#[test]
fn a_hidden_tangent_line_is_named_by_the_setting_that_is_off() {
    // A line between faces that meet tangentially which the block hides
    // (mitcad#3571): the view draws it only with both its hidden lines and
    // its tangent edges shown. With either off, no click on it or at its
    // end takes it, and the held press names it by what shows it: tangent
    // while tangent edges are off (also with hidden lines on), hidden
    // while only hidden lines are off.
    let (mut doc, names) = block_with(true);
    let edge = &names[3];
    for (hidden, tangent, word) in [
        (false, false, "tangent"),
        (true, false, "tangent"),
        (false, true, "hidden"),
    ] {
        show(&mut doc, hidden, tangent);
        for at in along(HIDDEN_TANGENT) {
            let answer = pick(&doc, at, false);
            assert_ne!(
                answer["pick"]["edge"],
                edge.as_str(),
                "hidden {hidden}, tangent {tangent}, {at:?}: {answer}"
            );
        }
        let held = pick(&doc, along(HIDDEN_TANGENT)[0], true);
        let whole = listed(&held, edge, None);
        assert_eq!(
            whole["undrawn"], word,
            "hidden {hidden}, tangent {tangent}: {held}"
        );
        assert_eq!(whole["seen"], "line", "{whole}");
        let held = pick(&doc, HIDDEN_TANGENT[0], true);
        let start = listed(&held, edge, Some("start"));
        assert_eq!(
            start["undrawn"], word,
            "hidden {hidden}, tangent {tangent}: {held}"
        );
    }
    // Both shown: the view draws it, a click takes it and its end, not
    // named as undrawn.
    show(&mut doc, true, true);
    let taken = pick(&doc, along(HIDDEN_TANGENT)[0], false);
    assert_eq!(taken["pick"]["edge"], edge.as_str(), "{taken}");
    assert!(taken["pick"].get("point").is_none(), "{taken}");
    assert!(taken.get("undrawn").is_none(), "{taken}");
    let end = pick(&doc, HIDDEN_TANGENT[1], false);
    assert_eq!(end["pick"]["edge"], edge.as_str(), "{end}");
    assert_eq!(end["pick"]["point"], "end", "{end}");
}

/// A round face's axis seen from above (y 15, from x 5 to 35) and its
/// radius ([`rounded_block`]).
const ROUND_Y: f64 = 15.0;
const ROUND_X: [f64; 2] = [5.0, 35.0];
const ROUND_RADIUS: f64 = 5.0;

/// The 40 x 30 x 20 block (F2.b0) of [`block`], its top face standing for
/// a round face (mitcad#3615): a cylinder of radius 5 along x round
/// (y 15, z 10), bounded by its circles at x 5 and 35, which the block
/// hides from above: the kernel gives its outline at y 10 on the bottom as
/// a hidden line when asked for hidden edges. Its edge `over` a line along
/// x on the top (y 15, z 20) over the face's axis seen from above, between
/// faces that meet tangentially: given as a tangent line when asked for
/// tangent edges. Its other edges far away. The top view (view 2) shows
/// neither line at first.
fn rounded_block() -> (Document<MockKernel>, String, String) {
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
    let face = format!("F2:end({R})");
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let (own, others): (Vec<String>, Vec<String>) =
        names.iter().cloned().partition(|n| n.contains(&face));
    assert!(own.len() >= 2 && !others.is_empty(), "{names:?}");
    let over = others[0].clone();
    let over_line = [[ROUND_X[0], ROUND_Y, 20.0], [ROUND_X[1], ROUND_Y, 20.0]];
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (k, x) in ROUND_X.into_iter().enumerate() {
            let rim = [x, ROUND_Y, 10.0 + ROUND_RADIUS];
            curves.insert(
                own[k].clone(),
                CurveGeometry::Circle {
                    center: [x, ROUND_Y, 10.0],
                    normal: [1.0, 0.0, 0.0],
                    radius: ROUND_RADIUS,
                    start: rim,
                    end: rim,
                },
            );
        }
        curves.insert(over.clone(), line(over_line[0], over_line[1]));
        for (k, name) in own[2..].iter().chain(&others[1..]).enumerate() {
            let x = 300.0 + 5.0 * k as f64;
            curves.insert(
                name.clone(),
                line([x, 300.0, 300.0], [x + 1.0, 300.0, 300.0]),
            );
        }
    }
    doc.kernel().surfaces.borrow_mut().insert(
        face.clone(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, ROUND_Y, 10.0],
            axis: [1.0, 0.0, 0.0],
            radius: ROUND_RADIUS,
        },
    );
    let outline_y = ROUND_Y - ROUND_RADIUS;
    doc.kernel().hidden_curves.borrow_mut().push(vec![
        [ROUND_X[0], outline_y, 0.0],
        [ROUND_X[1], outline_y, 0.0],
    ]);
    doc.kernel()
        .tangent_curves
        .borrow_mut()
        .push(over_line.to_vec());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    (doc, face, over)
}

/// The held press's choice of a round face picked whole.
fn listed_face(held: &Value, face: &str) -> Value {
    held["choices"]
        .as_array()
        .unwrap_or_else(|| panic!("no choices: {held}"))
        .iter()
        .find(|c| {
            c["pick"]["face"] == face
                && c["pick"].get("edge").is_none()
                && c["pick"].get("point").is_none()
                && c["pick"].get("extreme").is_none()
        })
        .cloned()
        .unwrap_or_else(|| panic!("{face} not listed: {held}"))
}

#[test]
fn a_round_face_the_view_hides_is_no_plain_click_and_a_drawn_line_on_its_axis_is() {
    // A round face seen from the side whose outline lies on a hidden line
    // a view without hidden lines leaves out (mitcad#3615: a pocket's
    // rounding under its hidden tangent edge): a plain click on its axis
    // does not take it; a held press lists it, named hidden. Neither line
    // shown: nothing taken there.
    let (mut doc, face, over) = rounded_block();
    let on_axis = [20.0, ROUND_Y];
    show(&mut doc, false, false);
    let answer = pick(&doc, on_axis, false);
    assert!(answer["pick"].is_null(), "{answer}");
    // Tangent edges shown: the line over the axis is drawn and taken.
    show(&mut doc, false, true);
    let answer = pick(&doc, on_axis, false);
    assert_eq!(answer["seen"], "line", "{answer}");
    assert_eq!(answer["pick"]["edge"], over.as_str(), "{answer}");
    for tangent in [false, true] {
        show(&mut doc, false, tangent);
        let held = pick(&doc, on_axis, true);
        let round = listed_face(&held, &face);
        assert_eq!(round["seen"], "axis", "{round}");
        assert_eq!(round["undrawn"], "hidden", "tangent {tangent}: {held}");
    }
    // Hidden lines shown: its outline drawn, the click takes it by its
    // axis (the line over it is a tangent line the view leaves out).
    show(&mut doc, true, false);
    let taken = pick(&doc, on_axis, false);
    assert_eq!(taken["seen"], "axis", "{taken}");
    assert_eq!(taken["pick"]["face"], face.as_str(), "{taken}");
    assert!(taken.get("undrawn").is_none(), "{taken}");
    // Both shown: the line over the axis is drawn, and the click takes
    // that edge, not the round face; the held press still lists the face.
    show(&mut doc, true, true);
    let taken = pick(&doc, on_axis, false);
    assert_eq!(taken["seen"], "line", "{taken}");
    assert_eq!(taken["pick"]["edge"], over.as_str(), "{taken}");
    let held = pick(&doc, on_axis, true);
    let round = listed_face(&held, &face);
    assert!(round.get("undrawn").is_none(), "{held}");
    // A Radius still takes the round face there.
    let radius = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 2,
               "at": on_top(&doc, on_axis), "type": "radius"}),
    );
    assert_eq!(radius["pick"]["face"], face.as_str(), "{radius}");
}
