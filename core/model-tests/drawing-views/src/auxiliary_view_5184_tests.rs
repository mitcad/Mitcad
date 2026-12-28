// SPDX-License-Identifier: MIT
//! Auxiliary views (mitcad#5184) on the mock kernel: a block whose 30°
//! chamfer face the front view sees edge on. The auxiliary view taken
//! square to the chamfer's edge there looks square at the face and shows
//! its true width and length; one taken from it square to the edge of a
//! face oblique to every standard view (square to the chamfer) shows that
//! face's true shape. An edge seen as a point and a curved edge are
//! refused; the view slides along its projection line when dragged and
//! follows its parent's turn; its letter comes from the drawing's one
//! sequence; it is saved, opened again and exported as shown.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::def::{Drawing, ViewKind};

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn vector(value: &Value) -> [f64; 3] {
    std::array::from_fn(|k| value[k].as_f64().unwrap())
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn plus(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + k * b[i])
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let n = dot(a, a).sqrt();
    a.map(|v| v / n)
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

fn edge(name: &str) -> Value {
    json!({"body": "F2.b0", "edge": name})
}

fn line(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Line { start, end }
}

/// The 30° chamfer face: from its top edge at x 30, z 20 down to x 40;
/// along y 0..30.
const A: [f64; 3] = [30.0, 0.0, 20.0];
/// Down the chamfer, and the chamfer's outward normal (up and right).
fn down() -> [f64; 3] {
    let t = 30f64.to_radians();
    [t.cos(), 0.0, -t.sin()]
}
fn chamfer_normal() -> [f64; 3] {
    let t = 30f64.to_radians();
    [t.sin(), 0.0, t.cos()]
}
/// The chamfer's slant length: 10 mm run at 30°.
fn slant() -> f64 {
    10.0 / 30f64.to_radians().cos()
}
fn b() -> [f64; 3] {
    plus(A, down(), slant())
}
/// A face square to the chamfer, turned in it: its normal has no zero
/// component (oblique to every standard view); its edge in the chamfer
/// runs from `P0` 8 mm along `oblique_edge`, and it goes 5 mm into the
/// block along the chamfer's normal.
fn oblique_normal() -> [f64; 3] {
    unit(plus(down(), [0.0, 1.0, 0.0], 1.0))
}
fn oblique_edge() -> [f64; 3] {
    unit(cross(oblique_normal(), chamfer_normal()))
}
fn p0() -> [f64; 3] {
    plus(plus(A, down(), slant() / 2.0), [0.0, 1.0, 0.0], 15.0)
}

/// The block 40 x 30 x 20 with the chamfer's edges as some of its edges:
/// 0 the chamfer's front edge (seen as a line in the front view), 1 its
/// top edge along y (seen as a point there), 2 a circle on the front face
/// (seen end on there), 3 the oblique face's edge in the chamfer; a
/// drawing with its front view at 1:1 (the block's x 0..40 and z 0..20 on
/// the sheet's 80..120 and 110..130). The edges' names.
fn chamfered() -> (Document<MockKernel>, Vec<String>) {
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
    assert!(names.len() >= 4, "{names:?}");
    let p1 = plus(p0(), oblique_edge(), 8.0);
    let curves = [
        line(A, b()),
        line(A, [30.0, 30.0, 20.0]),
        CurveGeometry::Circle {
            center: [10.0, 0.0, 10.0],
            normal: [0.0, -1.0, 0.0],
            radius: 4.0,
            start: [14.0, 0.0, 10.0],
            end: [14.0, 0.0, 10.0],
        },
        line(p0(), p1),
    ];
    {
        let mut edge_curves = doc.kernel().edge_curves.borrow_mut();
        for (name, curve) in names.iter().zip(curves) {
            edge_curves.insert(name.clone(), curve);
        }
    }
    // Drawn as the views see them.
    *doc.kernel().drawn_curves.borrow_mut() = vec![vec![A, b()], vec![p0(), p1]];
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    (doc, names)
}

/// The auxiliary view of the chamfer: taken square to its edge on the
/// front view, placed up and to the right of it; its id.
fn auxiliary(doc: &mut Document<MockKernel>, names: &[String]) -> u64 {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1,
               "edge": edge(&names[0]), "at": [150, 190]}),
    )["view"]
        .as_u64()
        .unwrap()
}

/// A view's axes as the model keeps them: towards the eye, x and y.
fn axes(doc: &Document<MockKernel>, id: u64) -> [[f64; 3]; 3] {
    let d: &Drawing = doc.find_drawing("D1").unwrap();
    let (e, x) = d.sheets[0].axes(id as u32).unwrap();
    [e, x, cross(e, x)]
}

/// A model point as a view with these axes sees it (view mm).
fn seen(axes: [[f64; 3]; 3], p: [f64; 3]) -> [f64; 2] {
    [dot(p, axes[1]), dot(p, axes[2])]
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Whether an auxiliary view stands on its projection line: its parent's
/// origin and its own (both views' anchor) on one line along `aligned`.
fn on_its_line(doc: &Document<MockKernel>, id: u64, parent: u64) -> bool {
    let v = view(doc, id);
    let d = point(&v["aligned"]);
    let across = [-d[1], d[0]];
    let (a, p) = (point(&v["place"]), point(&view(doc, parent)["place"]));
    near((a[0] - p[0]) * across[0] + (a[1] - p[1]) * across[1], 0.0)
}

#[test]
fn an_auxiliary_view_shows_the_chamfer_face_in_its_true_shape_and_size() {
    let (mut doc, names) = chamfered();
    let id = auxiliary(&mut doc, &names);
    let v = view(&doc, id);
    assert_eq!(v["type"], "auxiliary", "{v}");
    assert_eq!(v["parent"], 1);
    assert_eq!(v["letter"], "A");
    assert_eq!(v["label"], "VIEW A");
    // Looking square at the chamfer from where it is placed (third angle:
    // from up and to the right).
    let eye = vector(&v["toward_eye"]);
    assert!(near(dot(eye, chamfer_normal()), 1.0), "{eye:?}");
    // Its parent's scale, kept in line with it along its projection line.
    assert!(near(v["scale"].as_f64().unwrap(), 1.0), "{v}");
    assert!(on_its_line(&doc, id, 1), "{v}");
    let d = point(&v["aligned"]);
    let t = 30f64.to_radians();
    assert!(near(d[0], t.sin()) && near(d[1], t.cos()), "{d:?}");
    // The face's corners as the view sees them: its true length down the
    // slope and its true width along the block, square to each other.
    let ax = axes(&doc, id);
    let c = plus(b(), [0.0, 1.0, 0.0], 30.0);
    let dd = plus(A, [0.0, 1.0, 0.0], 30.0);
    let [sa, sb, sc, sd] = [A, b(), c, dd].map(|p| seen(ax, p));
    assert!(near(distance(sa, sb), slant()), "{sa:?} {sb:?}");
    assert!(near(distance(sa, sd), 30.0), "{sa:?} {sd:?}");
    assert!(near(distance(sb, sc), 30.0) && near(distance(sc, sd), slant()));
    let (ab, ad) = (
        [sb[0] - sa[0], sb[1] - sa[1]],
        [sd[0] - sa[0], sd[1] - sa[1]],
    );
    assert!(near(ab[0] * ad[0] + ab[1] * ad[1], 0.0), "{ab:?} {ad:?}");
    // A dimension on the view measures the slope's true length.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": id, "type": "linear",
               "along": "aligned",
               "picks": [{"body": "F2.b0", "edge": names[0], "point": "start"},
                         {"body": "F2.b0", "edge": names[0], "point": "end"}]}),
    );
    let annotations = sheet(&doc)["annotations"].clone();
    let dimension = annotations
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == added["annotation"])
        .cloned()
        .unwrap();
    assert_eq!(dimension["broken"], false, "{dimension}");
    assert!(
        (dimension["value"].as_f64().unwrap() - slant()).abs() < 1e-6,
        "{dimension}"
    );
    // Its viewing arrow with its letter on the front view.
    let arrows: Vec<Value> = sheet(&doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "view-arrow")
        .cloned()
        .collect();
    assert_eq!(arrows.len(), 1, "{arrows:?}");
    let v = view(&doc, id);
    assert_eq!(v["cut_line"]["kind"], "view_arrow", "{v}");
    assert_eq!(v["letter_boxes"].as_array().map(Vec::len), Some(1), "{v}");
    // The arrow points along the direction of sight: its way out is the
    // chamfer's normal as the front view sees it.
    let out = point(&v["cut_line"]["outward"][0]);
    assert!(near(out[0], t.sin()) && near(out[1], t.cos()), "{out:?}");
}

#[test]
fn an_auxiliary_view_of_an_auxiliary_view_shows_an_oblique_face_in_its_true_shape() {
    let (mut doc, names) = chamfered();
    // The face is oblique to every standard view.
    let n = oblique_normal();
    assert!(n.iter().all(|c| c.abs() > 0.1), "{n:?}");
    let primary = auxiliary(&mut doc, &names);
    // The primary view looks along the face: its edge in the chamfer is a
    // line there, at its true length.
    let pa = axes(&doc, primary);
    assert!(near(dot(pa[0], n), 0.0));
    let p1 = plus(p0(), oblique_edge(), 8.0);
    assert!(near(distance(seen(pa, p0()), seen(pa, p1)), 8.0));
    let secondary = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary",
               "parent": primary, "edge": edge(&names[3]), "at": [250, 230]}),
    )["view"]
        .as_u64()
        .unwrap();
    let v = view(&doc, secondary);
    assert_eq!(v["letter"], "B", "{v}");
    assert_eq!(v["parent"], primary);
    // It looks square at the oblique face: its corners at their true
    // distances, square to each other.
    let sa = axes(&doc, secondary);
    assert!(near(dot(sa[0], n).abs(), 1.0), "{:?}", sa[0]);
    let into = chamfer_normal().map(|c| -c);
    let p2 = plus(p1, into, 5.0);
    let p3 = plus(p0(), into, 5.0);
    let [q0, q1, q2, q3] = [p0(), p1, p2, p3].map(|p| seen(sa, p));
    assert!(near(distance(q0, q1), 8.0) && near(distance(q1, q2), 5.0));
    assert!(near(distance(q2, q3), 8.0) && near(distance(q3, q0), 5.0));
    assert!(near(distance(q0, q2), (64f64 + 25.0).sqrt()));
    assert!(on_its_line(&doc, secondary, primary));
}

#[test]
fn an_edge_seen_as_a_point_or_a_curve_is_refused() {
    let (mut doc, names) = chamfered();
    for name in [&names[1], &names[2]] {
        let error = refused(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1,
                   "edge": edge(name), "at": [150, 190]}),
        );
        assert!(error.contains("straight edge"), "{error}");
    }
    // A point of the edge is no edge; nor is a click where none is.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1,
               "edge": {"body": "F2.b0", "edge": names[0], "point": "start"}}),
    );
    assert!(error.contains("straight edge"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1}),
    );
    assert!(error.contains("straight edge"), "{error}");
    // Another view takes no edge.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "edge": edge(&names[0])}),
    );
    assert!(error.contains("only an auxiliary view"), "{error}");
    // Nothing was added.
    assert_eq!(sheet(&doc)["views"].as_array().map(Vec::len), Some(1));
}

#[test]
fn a_dragged_auxiliary_view_slides_along_its_projection_line() {
    let (mut doc, names) = chamfered();
    let id = auxiliary(&mut doc, &names);
    let before = point(&view(&doc, id)["place"]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "move": [10, 0]}),
    );
    let after = point(&view(&doc, id)["place"]);
    assert!(on_its_line(&doc, id, 1));
    // Moved by the drag's share along the line.
    let t = 30f64.to_radians();
    let d = [t.sin(), t.cos()];
    let along = 10.0 * d[0];
    assert!(
        near(after[0] - before[0], along * d[0]),
        "{before:?} {after:?}"
    );
    assert!(
        near(after[1] - before[1], along * d[1]),
        "{before:?} {after:?}"
    );
    // Moving its parent takes it along.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [-20, 5]}),
    );
    assert!(on_its_line(&doc, id, 1));
    let moved = point(&view(&doc, id)["place"]);
    assert!(near(moved[0] - after[0], -20.0) && near(moved[1] - after[1], 5.0));
    // Its parent turned: its line turns with it, and it stays on it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    assert!(on_its_line(&doc, id, 1));
    let d2 = point(&view(&doc, id)["aligned"]);
    assert!(near(d2[0], -d[1]) && near(d2[1], d[0]), "{d2:?}");
    // Still square to the chamfer.
    let eye = axes(&doc, id)[0];
    assert!(near(dot(eye, chamfer_normal()), 1.0), "{eye:?}");
    // Turned on its own, it leaves its line.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "rotation": 15}),
    );
    assert!(view(&doc, id)["aligned"].is_null());
}

#[test]
fn an_auxiliary_view_takes_its_letter_from_the_drawings_one_sequence() {
    let (mut doc, names) = chamfered();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[95, 105], [95, 135]], "at": [300, 120]}),
    );
    let id = auxiliary(&mut doc, &names);
    assert_eq!(view(&doc, id)["letter"], "B");
    assert_eq!(view(&doc, id)["label"], "VIEW B");
    let detail = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [110, 125], "radius": 5, "at": [300, 40]}),
    )["view"]
        .as_u64()
        .unwrap();
    assert_eq!(view(&doc, detail)["letter"], "C");
    // Its letter edited, and its arrow's letter dragged and put back.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "letter": "K"}),
    );
    assert_eq!(view(&doc, id)["label"], "VIEW K");
    let box0 = view(&doc, id)["letter_boxes"][0].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": 0, "by": [3, -2]}}),
    );
    let moved = view(&doc, id)["letter_boxes"][0].clone();
    assert!(near(point(&moved[0])[0] - point(&box0[0])[0], 3.0));
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": 1, "by": [3, -2]}}),
    );
    assert!(error.contains("one letter"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "letter_reset": 0}),
    );
    assert_eq!(view(&doc, id)["letter_boxes"][0], box0);
    // Its arrow moved out along its line of sight, its letter with it.
    let tip = point(&view(&doc, id)["cut_line"]["ends"][0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "arrow_move": {"end": 0, "by": 4}}),
    );
    let v = view(&doc, id);
    let out = point(&v["cut_line"]["outward"][0]);
    let moved = point(&v["cut_line"]["ends"][0]);
    assert!(near(moved[0] - tip[0], 4.0 * out[0]) && near(moved[1] - tip[1], 4.0 * out[1]));
}

#[test]
fn a_saved_auxiliary_view_opens_and_exports_as_it_was() {
    let (mut doc, names) = chamfered();
    let id = auxiliary(&mut doc, &names);
    let before = view(&doc, id);
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kind = &file["drawings"][0]["sheets"][0]["views"][1]["kind"];
    assert_eq!(kind["type"], "auxiliary", "{kind}");
    assert_eq!(kind["letter"], "A", "{kind}");
    let d: &Drawing = doc.find_drawing("D1").unwrap();
    assert!(matches!(
        d.sheets[0].view(id as u32).unwrap().kind,
        ViewKind::Auxiliary { parent: 1, .. }
    ));
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.kernel().lists_geometry.set(true);
    command(&mut loaded, json!({"cmd": "recompute"}));
    let after = view(&loaded, id);
    for key in ["place", "toward_eye", "letter", "label", "aligned", "scale"] {
        assert_eq!(after[key], before[key], "{key}");
    }
    // PDF, SVG and DXF: its label written under it.
    let dir = mitcad_model::testing::unique_temp_dir("auxiliary-view");
    for ext in ["pdf", "svg", "dxf"] {
        let path = dir.join(format!("auxiliary.{ext}"));
        command(
            &mut doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.is_empty(), "{ext}");
        if ext != "pdf" {
            let text = String::from_utf8_lossy(&bytes);
            assert!(text.contains("VIEW A"), "{ext}");
        }
    }
}

#[test]
fn a_flat_pattern_view_takes_no_auxiliary_view_and_an_auxiliary_view_takes_the_others() {
    let (mut doc, names) = chamfered();
    let id = auxiliary(&mut doc, &names);
    // Projected, section and detail views of it, and a local section in it.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": id}),
    );
    let place = point(&view(&doc, id)["place"]);
    let section = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": id,
               "line": [[place[0], place[1] - 40.0], [place[0], place[1] + 40.0]],
               "at": [300, 220]}),
    )["view"]
        .as_u64()
        .unwrap();
    let cut = view(&doc, section);
    assert_eq!(cut["parent"], id, "{cut}");
    assert!(cut.get("error").is_none(), "{cut}");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": id,
               "center": place, "radius": 4, "at": [380, 40]}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "add_local_section": {"boundary": [[place[0] - 2.0, place[1] - 2.0],
                                                   [place[0] + 2.0, place[1] - 2.0],
                                                   [place[0] + 2.0, place[1] + 2.0],
                                                   [place[0] - 2.0, place[1] + 2.0]],
                                     "depth": 2}}),
    );
    assert_eq!(
        view(&doc, id)["local_sections"].as_array().map(Vec::len),
        Some(1)
    );
    // The parent made a Flat Pattern's view: the auxiliary view itself is
    // refused, not only what is made from it.
    let d: &Drawing = doc.find_drawing("D1").unwrap();
    let mut changed = d.clone();
    changed.sheets[0].views[0].subject = Some(mitcad_model_drawing::def::Subject::FlatPattern {
        body: "F2.b0".parse().unwrap(),
        occurrence: None,
        bend_notes: false,
        flipped: false,
    });
    let error = changed.check().unwrap_err();
    assert!(
        error.contains(&format!(
            "view {id}: a Flat Pattern view has no projected, auxiliary or section views"
        )),
        "{error}"
    );
}
