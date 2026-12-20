// SPDX-License-Identifier: MIT
//! A sketch's links to model geometry as linked projections (mitcad#5634;
//! cloud report #2132's turning mount), on the mock kernel.

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, EntityUid, FeatureDef};
use serde_json::{Value, json};

use super::*;

fn import(design: Value) -> (Document<MockKernel>, SolidcraftReport) {
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    // A box's sides are faces of their own, and `curves_of` a side gives
    // the rectangle of the box's bounds on it, as it is now.
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "l.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    (doc, report)
}

fn notes<'r>(report: &'r SolidcraftReport, name: &str) -> &'r [String] {
    &report
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no record of {name}: {:?}", report.features))
        .notes
}

/// Where the solved sketch `name` has point `id` (`p2`).
fn solved_at(doc: &Document<MockKernel>, name: &str, id: &str) -> [f64; 2] {
    let f = doc.features().find(|f| f.name == name).unwrap();
    let output = doc
        .sketch_output(f.uid)
        .unwrap_or_else(|| panic!("{name} does not evaluate: {:?}", doc.status(f.uid)));
    let n: u32 = id[1..].parse().unwrap();
    output.solved.points[&EntityUid(n)]
}

fn assert_at(doc: &Document<MockKernel>, name: &str, id: &str, want: [f64; 2]) {
    let got = solved_at(doc, name, id);
    if (got[0] - want[0]).abs() < 1e-6 && (got[1] - want[1]).abs() < 1e-6 {
        return;
    }
    // What the sketch keeps and solved, to tell why.
    let f = doc.features().find(|f| f.name == name).unwrap();
    let FeatureDef::Sketch(def) = &f.def else {
        panic!("{name} is not a sketch")
    };
    let solved = &doc.sketch_output(f.uid).unwrap().solved.points;
    panic!(
        "{name} {id}: {got:?}, not {want:?}\nentities: {:?}\nconstraints: {:?}\n\
         dimensions: {:?}\nprojections: {:?}\nsolved: {solved:?}\nstatus: {:?}",
        def.entities,
        def.constraints,
        def.dimensions,
        def.projections,
        doc.status(f.uid)
    );
}

fn projections(doc: &Document<MockKernel>, name: &str) -> Vec<mitcad_model::sketch::Projection> {
    let f = doc.features().find(|f| f.name == name).unwrap();
    let FeatureDef::Sketch(def) = &f.def else {
        panic!("{name} is not a sketch: {:?}", f.def)
    };
    def.projections.clone()
}

/// A sketch whose link projects a box's top face, saved where the face
/// was when the box was 20 mm long (`left` its left edge): the
/// rectangle's corners are the link's (p1 to p4, its lines c6 to c9), and
/// a circle's centre (p5) lies 5 mm left of its right edge and 5 mm above
/// its bottom one, by the design's parameters `params` (each 5 mm, see
/// [`distances`]).
fn linked_sketch(left: f64, link: Value, params: [&str; 2]) -> Value {
    let right = left + 20.0;
    json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [left, 0.0], "fixed": true, "link": "j1"},
            {"id": "p2", "pos": [right, 0.0], "fixed": true, "link": "j1"},
            {"id": "p3", "pos": [right, 10.0], "fixed": true, "link": "j1"},
            {"id": "p4", "pos": [left, 10.0], "fixed": true, "link": "j1"},
            {"id": "c1.center", "pos": [right - 5.0, 5.0]}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2, "link": "j1"},
            {"id": "l2", "type": "line", "a": 2, "b": 3, "link": "j1"},
            {"id": "l3", "type": "line", "a": 3, "b": 4, "link": "j1"},
            {"id": "l4", "type": "line", "a": 4, "b": 1, "link": "j1"},
            {"id": "c1", "type": "circle", "c": 5, "r": 2.0}],
        "constraints": [
            {"id": "k1", "type": "point_line_distance", "p": 5, "l": 1, "value": 5.0, "param": params[0]},
            {"id": "k2", "type": "point_line_distance", "p": 5, "l": 0, "value": 5.0, "param": params[1]}],
        "links": [link]})
}

/// The design's parameters: the box's length `len` (30 mm) and the sketch
/// dimensions' `names`, each a model parameter of `value`, as SolidCraft
/// saves a dimension's parameter.
fn distances(names: &[&str], value: &str) -> Value {
    let mut params = vec![json!({"name": "len", "expr": "30 mm", "unit": "mm"})];
    params.extend(
        names
            .iter()
            .map(|n| json!({"name": n, "expr": value, "unit": "mm", "model": true})),
    );
    json!(params)
}

/// A link to a face follows the face (mitcad#5634): the file saved its
/// curves where the face was before the box grew from 20 to 30 mm, and
/// they, and the circle held 5 mm from them, stand where the face is now;
/// an edit of the box's length after the import moves them again. A link
/// whose source the import does not find keeps its curves where the file
/// has them, with its note, as before.
#[test]
fn a_projected_face_that_a_later_edit_moves_is_followed() {
    let face = json!({"id": "j1", "kind": "project", "face_name": "F1:+z",
        "source": {"type": "face", "body": "Body1", "at": [10, 5, 10]}});
    let nowhere = json!({"id": "j1", "kind": "project",
        "source": {"type": "face", "body": "Body1", "at": [100, 100, 100]}});
    let design = json!({"format": "solidcraft/91", "name": "L", "units": "mm",
        "params": distances(&["d1", "d2", "d3", "d4"], "5 mm"),
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "len",
         "width": "10", "height": "10", "body_names": ["Body1"]},
        {"id": 2, "name": "Sketch1", "type": "sketch",
         "plane": {"type": "origin", "name": "XY"},
         "sketch": linked_sketch(0.0, face, ["d1", "d2"])},
        {"id": 3, "name": "Sketch2", "type": "sketch",
         "plane": {"type": "origin", "name": "XY"},
         "sketch": linked_sketch(0.0, nowhere, ["d3", "d4"])}]});
    let (mut doc, report) = import(design);

    // Sketch1: one linked projection of the top face, its four lines and
    // their corners, following it by geometry.
    let linked = projections(&doc, "Sketch1");
    assert_eq!(linked.len(), 1, "{linked:?}");
    assert!(linked[0].by_geometry && !linked[0].section, "{linked:?}");
    assert_eq!(linked[0].entities.len(), 8, "{linked:?}");
    assert!(
        !notes(&report, "Sketch1")
            .iter()
            .any(|n| n.contains("a link to geometry")),
        "{:?}",
        notes(&report, "Sketch1")
    );
    assert_at(&doc, "Sketch1", "p1", [0.0, 0.0]);
    assert_at(&doc, "Sketch1", "p2", [30.0, 0.0]);
    assert_at(&doc, "Sketch1", "p3", [30.0, 10.0]);
    assert_at(&doc, "Sketch1", "p5", [25.0, 5.0]);

    // Sketch2: no face at its link's point, so its curves stay where the
    // file has them, with the note.
    assert!(projections(&doc, "Sketch2").is_empty());
    assert!(
        notes(&report, "Sketch2").iter().any(|n| n.contains(
            "left out of the sketch: a link to geometry (its curves are fixed where they are)"
        )),
        "{:?}",
        notes(&report, "Sketch2")
    );
    assert_at(&doc, "Sketch2", "p2", [20.0, 0.0]);
    assert_at(&doc, "Sketch2", "p5", [15.0, 5.0]);

    // The box 40 mm long: Sketch1 follows its face again.
    doc.set_parameter("len", 40.0).unwrap();
    assert_at(&doc, "Sketch1", "p2", [40.0, 0.0]);
    assert_at(&doc, "Sketch1", "p3", [40.0, 10.0]);
    assert_at(&doc, "Sketch1", "p5", [35.0, 5.0]);
    assert_at(&doc, "Sketch2", "p2", [20.0, 0.0]);
}

/// A link whose saved curves no longer match its face (mitcad#5634, the
/// turning mount's board: the file saved them with a corner blend since
/// taken away): its curves come again from the face as it is now, and what
/// the sketch ties to them moves with them, as SolidCraft lays them anew.
/// Here the saved top face has a cut corner (p2 to p3) and is 20 long;
/// the face is a whole 30 long rectangle. A point of the sketch's own on
/// the bottom edge, 15 from its right end, stands 15 from the end of the
/// face's bottom edge now.
#[test]
fn a_link_whose_saved_curves_no_longer_match_its_face_is_projected_again() {
    let face = json!({"id": "j1", "kind": "project", "face_name": "F1:+z",
        "source": {"type": "face", "body": "Body1", "at": [10, 5, 10]}});
    let sketch = json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [0.0, 0.0], "fixed": true, "link": "j1"},
            {"id": "p2", "pos": [18.0, 0.0], "fixed": true, "link": "j1"},
            {"id": "p3", "pos": [20.0, 2.0], "fixed": true, "link": "j1"},
            {"id": "p4", "pos": [20.0, 10.0], "fixed": true, "link": "j1"},
            {"id": "p5", "pos": [0.0, 10.0], "fixed": true, "link": "j1"},
            {"id": "p6", "pos": [3.0, 0.0]}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2, "link": "j1"},
            {"id": "l2", "type": "line", "a": 2, "b": 3, "link": "j1"},
            {"id": "l3", "type": "line", "a": 3, "b": 4, "link": "j1"},
            {"id": "l4", "type": "line", "a": 4, "b": 5, "link": "j1"},
            {"id": "l5", "type": "line", "a": 5, "b": 1, "link": "j1"}],
        "constraints": [
            {"id": "k1", "type": "point_on_curve", "p": 6, "c": 0},
            {"id": "k2", "type": "distance", "p": 6, "q": 2, "value": 15.0, "param": "d1"}],
        "links": [face]});
    let design = json!({"format": "solidcraft/91", "name": "A", "units": "mm",
        "params": distances(&["d1"], "15 mm"),
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "len",
         "width": "10", "height": "10", "body_names": ["Body1"]},
        {"id": 2, "name": "Sketch1", "type": "sketch",
         "plane": {"type": "origin", "name": "XY"}, "sketch": sketch}]});
    let (doc, report) = import(design);
    let linked = projections(&doc, "Sketch1");
    assert_eq!(
        linked.len(),
        1,
        "{linked:?}; {:?}",
        notes(&report, "Sketch1")
    );
    assert!(
        !notes(&report, "Sketch1")
            .iter()
            .any(|n| n.contains("a link to geometry")),
        "{:?}",
        notes(&report, "Sketch1")
    );
    let f = doc.features().find(|f| f.name == "Sketch1").unwrap();
    let output = doc.sketch_output(f.uid).unwrap();
    assert!(
        output
            .follow
            .iter()
            .all(|r| !r.kept && r.unfollowed.is_empty()),
        "{:?}",
        output.follow
    );
    assert_at(&doc, "Sketch1", "p6", [15.0, 0.0]);
}

/// A link to a face of another component's body (the turning mount's
/// handle drawn against its board's face): the projection is linked
/// through the body's occurrence, and its point found where the sketch's
/// component sees the body.
#[test]
fn a_projected_face_of_another_component_is_followed_through_its_occurrence() {
    // Board (component 101) at z + 2, Handle (component 102) at x + 10;
    // the board's top at z 12 in the design is at z 12, x - 10 in the
    // Handle's coordinates.
    let face = json!({"id": "j1", "kind": "project", "face_name": "F1:+z",
        "source": {"type": "face", "body": "Board", "at": [0, 5, 12]}});
    let design = json!({"format": "solidcraft/91", "name": "C", "units": "mm",
        "params": distances(&["d1", "d2"], "5 mm"),
        "components": [{"id": 101, "name": "Board"}, {"id": 102, "name": "Handle"}],
        "occurrences": [
            {"id": 201, "component": 101, "name": "Board:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 2, 1]]},
            {"id": 202, "component": 102, "name": "Handle:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [10, 0, 0, 1]]}],
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "component": 101, "body_names": ["Board"],
         "corner": [0, 0, 0], "length": "len", "width": "10", "height": "10",
         "operation": "new_body"},
        {"id": 2, "name": "Sketch1", "type": "sketch", "component": 102,
         "plane": {"type": "origin", "name": "XY"}, "sketch": linked_sketch(-10.0, face, ["d1", "d2"])}]});
    let (doc, report) = import(design);
    let linked = projections(&doc, "Sketch1");
    assert_eq!(
        linked.len(),
        1,
        "{linked:?}; {:?}",
        notes(&report, "Sketch1")
    );
    assert!(linked[0].link.is_some(), "{linked:?}");
    assert_at(&doc, "Sketch1", "p1", [-10.0, 0.0]);
    assert_at(&doc, "Sketch1", "p2", [20.0, 0.0]);
    assert_at(&doc, "Sketch1", "p3", [20.0, 10.0]);
    assert_at(&doc, "Sketch1", "p5", [15.0, 5.0]);
}
