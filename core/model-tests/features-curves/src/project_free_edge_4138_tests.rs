// SPDX-License-Identifier: MIT
//! Project and the Sketch tab's Blend Curve take open edges of surface
//! bodies (mitcad#4138, follow-up of mitcad#4096, GitHub
//! mitcad/Mitcad#1389) with the mock kernel: a one-face surface (an
//! Extrude of an open sketch line, 20 wide and 10 high on y = 0) has only
//! open edges, which have no names. Project keeps such an edge by its
//! opening and a point on it, and the projection follows the surface when
//! it gets higher, through a save and reopen; an edge that is gone leaves
//! the projection where it was. Blend Curve of a sketch joins a curve of
//! its own to the end of an open edge nearer the pick, and to a named
//! edge, in one undo step. Unchanged: Project of a named source and Blend
//! Curve between the sketch's own curves.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::features::sketch::SketchDef;
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::sketch::{EntityKind, ProjectionSource};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    doc.command(&value.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

/// The open edges of the surface `height` high over the line from (0, 0)
/// to (20, 0): the bottom and the top along +X, the sides along +Z.
fn set_rim(kernel: &MockKernel, height: f64) {
    kernel.free_edge_curves.borrow_mut().insert(
        0,
        vec![
            line([0.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
            line([0.0, 0.0, height], [20.0, 0.0, height]),
            line([0.0, 0.0, 0.0], [0.0, 0.0, height]),
            line([20.0, 0.0, 0.0], [20.0, 0.0, height]),
        ],
    );
}

/// Sketch1 (F1) with a line from (0, 0) to (20, 0), Surface1 (F2) its
/// surface Extrude 10 high.
fn surface() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    set_rim(doc.kernel(), 10.0);
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
    );
    let line = made["made"][0].as_str().expect("a line").to_owned();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
               "operation": "new_body", "curves": {"sketch": "F1", "curves": [line]},
               "extent": {"type": "distance", "distance": 10}}}),
    );
    assert_eq!(added["uid"], "F2");
    doc
}

/// Surface1 `height` high, its open edges as the mock kernel has them.
fn edit_height(doc: &mut Document<MockKernel>, height: f64) {
    let mut def = query(doc, json!({"query": "feature", "uid": "F2"}))["def"].clone();
    def["extent"] = json!({"type": "distance", "distance": height});
    command(doc, json!({"cmd": "edit_feature", "uid": "F2", "def": def}));
}

/// Surface1 `height` high, with its open edges.
fn raise(doc: &mut Document<MockKernel>, height: f64) {
    set_rim(doc.kernel(), height);
    edit_height(doc, height);
}

/// An open edge of Surface1: its opening (the one face's) and a point on
/// it, as the view names a picked one.
fn free_edge(doc: &Document<MockKernel>, at: [f64; 3]) -> Value {
    let shape = doc.body_shape("F2.b0".parse().unwrap()).expect("a body");
    assert_eq!(shape.faces.len(), 1, "a one-face surface");
    let face = shape.faces[0].to_string();
    json!({"body": "F2.b0", "free_edges": {"opening": {"faces": [face]}, "at": [at]}})
}

fn sketch_def(doc: &Document<MockKernel>, sketch: &str) -> SketchDef {
    match &doc.feature(uid(sketch)).unwrap().def {
        FeatureDef::Sketch(def) => def.clone(),
        other => panic!("{sketch} is no sketch: {other:?}"),
    }
}

/// The curves an answer lists (`c<n>`).
fn curves_of(names: &Value) -> Vec<EntityUid> {
    names
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n.as_str()?.strip_prefix('c')?.parse().ok())
        .map(EntityUid)
        .collect()
}

/// The ends of the line `curve` of `sketch` as it last solved.
fn ends(doc: &Document<MockKernel>, sketch: &str, curve: EntityUid) -> [[f64; 2]; 2] {
    match doc
        .sketch_output(uid(sketch))
        .unwrap()
        .solved
        .curves
        .get(&curve)
    {
        Some(Curve2::Line { a, b }) => [*a, *b],
        other => panic!("c{} is no line: {other:?}", curve.0),
    }
}

fn length(ends: [[f64; 2]; 2]) -> f64 {
    (ends[1][0] - ends[0][0]).hypot(ends[1][1] - ends[0][1])
}

/// Sketch2 (F3) on XZ, where Surface1 lies, and its right side edge
/// projected linked: a line on x = 20 as long as the surface is high.
fn projected_side(doc: &mut Document<MockKernel>) -> EntityUid {
    command(doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let answer = command(
        doc,
        json!({"cmd": "sketch.project", "sketch": "F3",
               "source": free_edge(doc, [20.0, 0.0, 5.0]), "linked": true}),
    );
    let curves = curves_of(&answer["entities"]);
    assert_eq!(curves.len(), 1, "{answer}");
    curves[0]
}

fn on_the_side(ends: [[f64; 2]; 2], height: f64) -> bool {
    ends.iter().all(|p| (p[0] - 20.0).abs() <= TOL) && (length(ends) - height).abs() <= TOL
}

#[test]
fn an_open_edge_is_projected_linked_and_follows_the_surface() {
    let mut doc = surface();
    let side = projected_side(&mut doc);
    assert!(on_the_side(ends(&doc, "F3", side), 10.0));
    // Kept as the free edge's opening and point, with its body.
    let def = sketch_def(&doc, "F3");
    assert_eq!(def.projections.len(), 1);
    let projection = &def.projections[0];
    assert_eq!(projection.body, Some("F2.b0".parse().unwrap()));
    let free = projection.source.free_edge().expect("a free edge source");
    assert_eq!(free.at, [20.0, 0.0, 5.0]);
    assert_eq!(free.opening.index, 0);
    // The surface 15 high: the projected side follows.
    raise(&mut doc, 15.0);
    assert_eq!(status(&doc, "F3"), FeatureStatus::Ok);
    assert!(on_the_side(ends(&doc, "F3", side), 15.0));
    // The design file keeps the source as written and reopens following.
    let saved = doc.to_json();
    assert!(saved.contains("\"free_edges\""), "{saved}");
    let kernel = MockKernel::default();
    set_rim(&kernel, 15.0);
    let mut loaded = Document::from_json(&saved, kernel).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert!(on_the_side(ends(&loaded, "F3", side), 15.0));
    let answer = query(&loaded, json!({"query": "sketch", "uid": "F3"}));
    assert_eq!(
        answer["projections"][0]["source"]["free_edges"]["at"],
        json!([[20.0, 0.0, 5.0]]),
        "{answer}"
    );
    raise(&mut loaded, 12.0);
    assert!(on_the_side(ends(&loaded, "F3", side), 12.0));
}

#[test]
fn an_open_edge_that_is_gone_leaves_the_projection_where_it_was() {
    let mut doc = surface();
    let side = projected_side(&mut doc);
    raise(&mut doc, 15.0);
    assert!(on_the_side(ends(&doc, "F3", side), 15.0));
    // The surface's open edges gone (the mock kernel gives none).
    doc.kernel().free_edge_curves.borrow_mut().clear();
    edit_height(&mut doc, 18.0);
    assert!(
        !matches!(status(&doc, "F3"), FeatureStatus::Failed(_)),
        "{:?}",
        status(&doc, "F3")
    );
    // Lost, the projection keeps the geometry of the sketch's stored
    // definition, where its last edit (the Project, 10 high) left it, as a
    // lost named source does (`Document::followed_sketch`): the follows
    // since are not edits of the sketch.
    let kept = ends(&doc, "F3", side);
    assert!(on_the_side(kept, 10.0), "{kept:?}");
}

#[test]
fn project_of_an_open_edge_is_refused_in_words_where_it_cannot_be_made() {
    let mut doc = surface();
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let edge = free_edge(&doc, [20.0, 0.0, 5.0]);
    // As a section (Intersect): not made.
    let said = refused(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": "F3", "source": edge, "section": true}),
    );
    assert!(said.contains("open edge"), "{said}");
    // Without its body.
    let mut bodiless = edge.clone();
    bodiless.as_object_mut().unwrap().remove("body");
    let said = refused(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": "F3", "source": bodiless}),
    );
    assert!(said.contains("body"), "{said}");
    // The command's body too, the same one: taken.
    let answer = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": "F3", "source": bodiless,
               "body": "F2.b0", "linked": true}),
    );
    assert_eq!(curves_of(&answer["entities"]).len(), 1, "{answer}");
    // No open edge where it was picked.
    doc.kernel().free_edge_curves.borrow_mut().clear();
    let gone = free_edge(&doc, [10.0, 0.0, 0.0]);
    let said = refused(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": "F3",
               "source": gone, "linked": true}),
    );
    assert!(said.contains("no open edge where it was picked"), "{said}");
}

/// Sketch2 (F3) on XY with a line of its own from (30, 10) to (40, 10).
fn sketch_with_line(doc: &mut Document<MockKernel>) -> EntityUid {
    command(doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [30, 10], "end": [40, 10]}),
    );
    curves_of(&made["made"])[0]
}

/// The first and last control points of the spline `curve` of `sketch`.
fn spline_ends(doc: &Document<MockKernel>, sketch: &str, curve: EntityUid) -> [[f64; 2]; 2] {
    let def = sketch_def(doc, sketch);
    let EntityKind::Spline { control, .. } = &def.entity(curve).expect("the spline").kind else {
        panic!("c{} is no spline", curve.0);
    };
    let solved = &doc.sketch_output(uid(sketch)).unwrap().solved;
    let at = |p: &EntityUid| solved.points[p];
    [at(&control[0]), at(control.last().unwrap())]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= TOL
}

#[test]
fn blend_curve_of_a_sketch_joins_its_curve_to_an_open_edge_in_one_undo_step() {
    let mut doc = surface();
    let own = sketch_with_line(&mut doc);
    let before = sketch_def(&doc, "F3");
    // Surface1's top edge picked near its end at x = 20: projected onto
    // XY, the line from (0, 0) to (20, 0), joined at (20, 0).
    let top = free_edge(&doc, [15.0, 0.0, 10.0]);
    let answer = command(
        &mut doc,
        json!({"cmd": "sketch.blend_curve", "sketch": "F3",
               "curve1": top, "at1": [15.0, 0.0, 10.0],
               "curve2": format!("c{}", own.0), "at2": [30.0, 10.0],
               "continuity": "tangent"}),
    );
    let spline = curves_of(&answer["made"]);
    assert_eq!(spline.len(), 1, "{answer}");
    let [start, end] = spline_ends(&doc, "F3", spline[0]);
    assert!(near(start, [20.0, 0.0]), "{start:?}");
    assert!(near(end, [30.0, 10.0]), "{end:?}");
    // The edge's projection is linked, by its opening and point.
    let def = sketch_def(&doc, "F3");
    assert_eq!(def.projections.len(), 1);
    assert!(matches!(
        def.projections[0].source,
        ProjectionSource::FreeEdge(_)
    ));
    // One undo step takes back the projection and the blend.
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Blend Curve in Sketch2"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(sketch_def(&doc, "F3"), before);
}

#[test]
fn blend_curve_of_a_sketch_takes_a_named_edge() {
    // Box1 (F1): x 0 to 20, y and z 0 to 10, its edges on its bounds.
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 20, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    // Sketch1 (F2) on XY with a line of its own from (30, 10) to (40, 10).
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F2", "start": [30, 10], "end": [40, 10]}),
    );
    let own = curves_of(&made["made"])[0];
    // The box's edge along X at y = 0, z = 0, picked near its end.
    let answer = command(
        &mut doc,
        json!({"cmd": "sketch.blend_curve", "sketch": "F2",
               "curve1": {"body": "F1.b0", "edge": "E{F1:bottom|F1:side0}"},
               "at1": [18.0, 0.0, 0.0],
               "curve2": format!("c{}", own.0), "at2": [30.0, 10.0]}),
    );
    let spline = curves_of(&answer["made"]);
    assert_eq!(spline.len(), 1, "{answer}");
    let [start, end] = spline_ends(&doc, "F2", spline[0]);
    assert!(near(start, [20.0, 0.0]), "{start:?}");
    assert!(near(end, [30.0, 10.0]), "{end:?}");
    let def = sketch_def(&doc, "F2");
    assert_eq!(def.projections.len(), 1);
    assert!(def.projections[0].source.topo().is_some());
}

#[test]
fn blend_curve_of_a_sketch_between_its_own_curves_is_as_before() {
    let mut doc = surface();
    let own = sketch_with_line(&mut doc);
    // Between the sketch's own curves, as before.
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [50, 0], "end": [60, 0]}),
    );
    let other = curves_of(&made["made"])[0];
    let answer = command(
        &mut doc,
        json!({"cmd": "sketch.blend_curve", "sketch": "F3",
               "curve1": format!("c{}", own.0), "at1": [40.0, 10.0],
               "curve2": format!("c{}", other.0), "at2": [50.0, 0.0]}),
    );
    let spline = curves_of(&answer["made"]);
    assert_eq!(spline.len(), 1, "{answer}");
    let [start, end] = spline_ends(&doc, "F3", spline[0]);
    assert!(near(start, [40.0, 10.0]) && near(end, [50.0, 0.0]));
    assert!(sketch_def(&doc, "F3").projections.is_empty());
    // A sketch curve's place is [x, y]; a model edge's [x, y, z].
    let top = free_edge(&doc, [15.0, 0.0, 10.0]);
    let said = refused(
        &mut doc,
        json!({"cmd": "sketch.blend_curve", "sketch": "F3",
               "curve1": top, "at1": [15.0, 0.0],
               "curve2": format!("c{}", own.0), "at2": [30.0, 10.0]}),
    );
    assert!(said.contains("[x, y, z]"), "{said}");
}
