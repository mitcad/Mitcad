// SPDX-License-Identifier: MIT
//! What the formats after 63 brought (mitcad#7141), on the mock kernel: the
//! kinds MitCad has no feature for, selections that name features,
//! relations, exploded views and parameters in namespaces.

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureDef, ParamId};
use serde_json::{Value, json};

use super::*;

/// A design of the pinned format with the parameter `w` (40 mm).
fn design(features: Value) -> Value {
    json!({"format": format!("solidcraft/{}", mitcad_solidcraft::format::PINNED),
        "name": "Later", "units": "mm",
        "params": [{"name": "w", "expr": "40 mm", "unit": "mm"}],
        "features": features})
}

fn import(design: Value) -> (Document<MockKernel>, SolidcraftReport) {
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().edge_paths.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "l.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    (doc, report)
}

fn record<'r>(report: &'r SolidcraftReport, name: &str) -> &'r FeatureReport {
    report
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no record of {name}"))
}

/// A kind the import makes no feature of keeps its place in the timeline with
/// a reason in words, the command that makes it where MitCad has one, and the
/// design opens without the warning of a newer one.
#[test]
fn kinds_without_a_counterpart_are_placeholders_with_a_reason() {
    let kinds = [
        "tab_slot",
        "shaft_spline",
        "dome",
        "mesh_reduce",
        "sheet_jog",
        "sheet_corner_join",
        "surface_fillet",
        "surface_chamfer",
        "surface_morph",
        "cable_body",
        "edit_face",
        "solid_sweep",
        "surface_from_net",
        "surface_inset",
        "surface_tspline",
        "frame_cope",
        "frame_end_plate",
        "frame_gusset",
        "frame_plate",
        "frame_trim",
        "frame_joint_plate",
    ];
    let features: Vec<Value> = kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| {
            // (The corner of two bends that no edge flange made.)
            json!({"id": i + 1, "name": format!("Step{i}"), "type": kind,
                "covering": "F1:bend.inner|F1:top", "covered": "F2:bend.inner|F2:top"})
        })
        .collect();
    let (doc, report) = import(design(json!(features)));
    assert!(report.newer.is_none());
    for (i, kind) in kinds.iter().enumerate() {
        let name = format!("Step{i}");
        let f = record(&report, &name);
        assert_eq!(f.outcome, Outcome::Unmapped, "{kind}: {:?}", f.notes);
        let why = f.notes.join(" ");
        assert!(
            why.contains(' ') && !why.contains('_') && !why.contains('`'),
            "{kind}: {why}"
        );
        assert!(doc.features().any(|f| f.name == name), "{kind}");
        // Those MitCad has a command for name it (mitcad#8029).
        let command = match *kind {
            "frame_cope" => "use Cope in Ends",
            "frame_end_plate" => "use Frame Plate with the type End Plate",
            "frame_gusset" => "use Frame Plate with the type Gusset",
            "frame_joint_plate" => "use Frame Plate with the type Splice Plate",
            "frame_plate" => "use Frame Plate",
            _ => continue,
        };
        assert!(
            why.contains(&format!("which the import does not make yet: {command}")),
            "{kind}: {why}"
        );
    }
}

/// A cut that names a feature instead of bodies works on the bodies that
/// feature made, and on no other it reaches.
#[test]
fn a_selection_of_a_feature_is_its_bodies() {
    let block = |id: u64, name: &str, z: u32| {
        json!({"id": id, "name": name, "type": "box", "body_names": [name],
            "corner": [0, 0, z], "length": "20", "width": "20", "height": "5",
            "operation": "new_body"})
    };
    let (doc, report) = import(design(json!([
        block(1, "Low", 0),
        block(2, "High", 5),
        {"id": 3, "name": "Slot", "type": "box", "corner": [5, 5, 0], "length": "5",
         "width": "5", "height": "10", "operation": "cut", "participant_features": [2]}])));
    let f = record(&report, "Slot");
    assert_eq!(f.outcome, Outcome::Parametric, "{:?}", f.notes);
    let high = doc.bodies().iter().find(|b| b.name == "High").unwrap().uid;
    let slot = doc.features().find(|f| f.name == "Slot").unwrap();
    let FeatureDef::Box(slot) = &slot.def else {
        panic!("not a box: {:?}", slot.def)
    };
    assert_eq!(slot.participants, vec![high]);
}

/// A cut of a part named as a whole (format 91) works on every body of the
/// part, and one of a part without bodies fails rather than cut others.
#[test]
fn a_part_named_as_a_whole_is_its_bodies() {
    let block = |id: u64, name: &str, z: u64| {
        json!({"id": id, "name": name, "type": "box", "component": 101, "body_names": [name],
            "corner": [0, 0, z], "length": "20", "width": "20", "height": "5",
            "operation": "new_body"})
    };
    let slot = |id: u64, name: &str, part: u64| {
        json!({"id": id, "name": name, "type": "box", "component": 101, "corner": [5, 5, 0],
            "length": "5", "width": "5", "height": "10", "operation": "cut",
            "participants": [format!("*component:{part}")]})
    };
    let mut v = design(json!([
        block(1, "Low", 0),
        block(2, "High", 5),
        slot(3, "Slot", 101),
        slot(4, "Nothing", 102)
    ]));
    v["components"] = json!([{"id": 101, "name": "Part"}, {"id": 102, "name": "Empty"}]);
    v["occurrences"] = json!([{"id": 201, "component": 101, "name": "Part:1"}]);
    let (doc, report) = import(v);
    let f = record(&report, "Slot");
    assert_eq!(f.outcome, Outcome::Parametric, "{:?}", f.notes);
    let slot = doc.features().find(|f| f.name == "Slot").unwrap();
    let FeatureDef::Box(slot) = &slot.def else {
        panic!("not a box: {:?}", slot.def)
    };
    assert_eq!(slot.participants.len(), 2);
    assert_eq!(record(&report, "Nothing").outcome, Outcome::Failed);
}

/// A relation is a constraint that follows its formula, an exploded view an
/// explode view with a step for each part it moves.
#[test]
fn relations_and_exploded_views_come_in() {
    let at = |z: f64| json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, z, 1]]);
    let mut v = design(json!([]));
    v["components"] = json!([{"id": 101, "name": "Base"}, {"id": 102, "name": "Arm"}]);
    v["occurrences"] = json!([
        {"id": 201, "component": 101, "name": "Base:1", "grounded": true, "transform": at(0.0)},
        {"id": 202, "component": 102, "name": "Arm:1", "transform": at(20.0)}]);
    v["assembly"] = json!({
        "joints": [{"id": 80, "name": "Above", "kind": "point_on_plane", "flip": false,
            "a": {"occurrence": 201,
                  "snap": {"type": "frame", "origin": [0, 0, 0], "z": [0, 0, 1], "x": [1, 0, 0]}},
            "b": {"occurrence": 202, "snap": {"type": "point", "point": [0, 0, 0]}},
            "angle": 0.0, "offset": 20.0, "exprs": {"offset": "w / 2"},
            "offset_xy": [0.0, 0.0], "limits": [], "values": [], "base_values": []}],
        "exploded": [{"id": 90, "name": "Apart",
            "moves": [[202, [0.0, 0.0, 5.0]], [202, [0.0, 0.0, 15.0]]]}]});
    let (mut doc, report) = import(v);
    let above = report.joints.iter().find(|j| j.name == "Above").unwrap();
    assert_eq!(above.outcome, Outcome::Parametric, "{:?}", above.notes);
    let height = |doc: &Document<MockKernel>| {
        let assembly = doc.assembly();
        let arm = assembly
            .children(ComponentUid::ROOT)
            .find(|o| assembly.occurrence_name(o.uid) == "Arm:1")
            .unwrap()
            .uid;
        doc.placement(arm).unwrap().translation[2]
    };
    assert!((height(&doc) - 20.0).abs() < 1e-6, "{}", height(&doc));
    doc.set_parameter_expression("w", "60 mm", None).unwrap();
    assert!((height(&doc) - 30.0).abs() < 1e-6, "{}", height(&doc));
    // The later move of a part takes the place of the earlier one.
    let [view] = doc.explode_views() else {
        panic!("{:?}", doc.explode_views())
    };
    assert_eq!(view.name, "Apart");
    let [step] = view.steps.as_slice() else {
        panic!("{:?}", view.steps)
    };
    assert_eq!(step.distance.as_deref(), Some("15 mm"));
}

/// A parameter in a namespace keeps its value and the formulas that use it.
#[test]
fn parameters_in_namespaces_are_followed() {
    let mut v = design(
        json!([{"id": 1, "name": "Plate", "type": "box", "body_names": ["Plate"],
        "corner": ["Plate.Width / 2", 0, 0], "length": "Plate.Width", "width": "10",
        "height": "5", "operation": "new_body"}]),
    );
    v["params"] = json!([{"name": "Plate.Width", "expr": "80 mm", "unit": "mm"},
        {"name": "E", "expr": "5 mm", "unit": "mm"}]);
    let (mut doc, report) = import(v);
    let f = record(&report, "Plate");
    assert_eq!(f.outcome, Outcome::Parametric, "{:?}", f.notes);
    let bounds = |doc: &Document<MockKernel>| {
        let body = doc.bodies()[0].uid;
        let b = doc.body_shape(body).unwrap().bounds.unwrap();
        (b.min[0], b.max[0])
    };
    assert_eq!(bounds(&doc), (40.0, 120.0));
    doc.set_parameter_expression("Plate_Width", "100 mm", None)
        .unwrap();
    assert_eq!(bounds(&doc), (50.0, 150.0));
    // `E` is MitCad's constant: the file's parameter is `E_`.
    let p = doc.parameters();
    assert_eq!(p.value(p.find("E_").unwrap()), Some(5.0));
}

/// Two options of a sketch: lines mirrored about an axis whose ends may
/// slide (format 76) stay mirrored, and a driven dimension's parameter
/// (format 75) reads the measured value for the features after it.
#[test]
fn mirrored_lines_and_a_measured_value_follow_the_sketch() {
    let mut v = design(json!([
        {"id": 1, "name": "Lines", "type": "sketch",
         "plane": {"type": "origin", "name": "XY"},
         "sketch": {
            "points": [
                {"id": "origin", "pos": [0, 0], "fixed": true},
                {"id": "p1", "pos": [0, 30]},
                {"id": "p2", "pos": [10, 0]}, {"id": "p3", "pos": [30, 20]},
                {"id": "p4", "pos": [-14, 4]}, {"id": "p5", "pos": [-25, 15]}],
            "curves": [
                {"id": "c1", "type": "line", "a": 0, "b": 1, "construction": true},
                {"id": "c2", "type": "line", "a": 2, "b": 3},
                {"id": "c3", "type": "line", "a": 4, "b": 5}],
            "constraints": [
                {"id": "k1", "type": "fix", "p": 1},
                {"id": "k2", "type": "horizontal_points", "p": 0, "q": 2},
                {"id": "k3", "type": "distance_x", "p": 0, "q": 2, "value": 10, "param": "d1"},
                {"id": "k4", "type": "distance_x", "p": 2, "q": 3, "value": 20},
                {"id": "k5", "type": "distance_y", "p": 2, "q": 3, "value": 20},
                {"id": "k6", "type": "symmetric_lines", "a": 1, "b": 2, "l": 0},
                {"id": "k7", "type": "distance", "p": 0, "q": 2, "value": 10,
                 "driven": true, "driven_param": "reach"}]}},
        {"id": 2, "name": "Block", "type": "box", "body_names": ["Block"],
         "corner": [0, 0, 0], "length": "2 * reach", "width": "10", "height": "5",
         "operation": "new_body"}]));
    v["params"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "d1", "expr": "w / 4", "unit": "mm", "model": true}));
    let (mut doc, report) = import(v);
    let [sketch] = report.sketches.as_slice() else {
        panic!("{:?}", report.sketches)
    };
    assert!(sketch.dropped.is_empty(), "{:?}", sketch.dropped);
    assert_eq!(
        (sketch.constraints_mapped, sketch.dimensions_mapped),
        (3, 4)
    );
    let block = record(&report, "Block");
    assert_eq!(block.outcome, Outcome::Parametric, "{:?}", block.notes);
    let check = |doc: &Document<MockKernel>, reach: f64| {
        let f = doc.features().find(|f| f.name == "Lines").unwrap();
        let FeatureDef::Sketch(def) = &f.def else {
            panic!("Lines is not a sketch")
        };
        let solved = &doc.sketch_output(f.uid).unwrap().solved;
        // The second line's ends lie on the first one's mirror.
        let mut ends = 0;
        for id in def.entities.iter().filter_map(|e| match &e.kind {
            mitcad_model::sketch::EntityKind::Point { .. } => Some(&e.id),
            _ => None,
        }) {
            let [x, y] = solved.points[id];
            if x < -1.0 {
                assert!((x + y + reach).abs() < 1e-6, "{x}, {y}");
                ends += 1;
            }
        }
        // Its ends and the two mirrored points on it.
        assert_eq!(ends, 4);
        let body = doc.bodies()[0].uid;
        let b = doc.body_shape(body).unwrap().bounds.unwrap();
        assert!((b.max[0] - 2.0 * reach).abs() < 1e-6, "{:?}", b.max);
    };
    check(&doc, 10.0);
    doc.set_parameter_expression("w", "80 mm", None).unwrap();
    check(&doc, 20.0);
}

/// Distances to the edges of circles (formats 28 to 90), an arc's sweep and
/// a sketch pasted beside its plane (format 102).
#[test]
fn distances_to_circles_hold_and_a_pasted_sketch_lies_beside_its_plane() {
    let sketch = json!({
        "plane_translation": [5, 0, 10],
        "points": [
            {"id": "origin", "pos": [0, 0], "fixed": true},
            {"id": "p1", "pos": [30, 0]},
            {"id": "p2", "pos": [-20, -12]}, {"id": "p3", "pos": [20, -12]},
            {"id": "p4", "pos": [0, 50]}, {"id": "p5", "pos": [10, 50]},
            {"id": "p6", "pos": [0, 60]}, {"id": "p7", "pos": [0, 20]}],
        "curves": [
            {"id": "c1", "type": "circle", "c": 0, "r": 5},
            {"id": "c2", "type": "circle", "c": 1, "r": 3},
            {"id": "c3", "type": "line", "a": 2, "b": 3},
            {"id": "c4", "type": "arc", "c": 4, "a": 5, "b": 6}],
        "constraints": [
            {"id": "k1", "type": "horizontal_points", "p": 0, "q": 1},
            {"id": "k2", "type": "horizontal", "l": 2},
            {"id": "k3", "type": "radius", "c": 0, "value": 5},
            {"id": "k4", "type": "radius", "c": 1, "value": 3},
            {"id": "k5", "type": "circle_circle_distance", "a": 0, "b": 1, "circles": "far_a",
             "value": 32, "param": "d1"},
            {"id": "k6", "type": "line_circle_distance", "l": 2, "c": 0, "far": true,
             "value": 17},
            {"id": "k7", "type": "arc_sweep", "c": 3, "value": std::f64::consts::FRAC_PI_2},
            {"id": "k8", "type": "point_circle_distance", "p": 7, "c": 0, "value": 15}]});
    let mut v = design(json!([
        {"id": 1, "name": "Rings", "type": "sketch",
         "plane": {"type": "origin", "name": "XY"}, "sketch": sketch}]));
    v["params"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "d1", "expr": "w - 8", "unit": "mm", "model": true}));
    let (mut doc, report) = import(v);
    let made = &report.sketches[0];
    assert!(made.dropped.is_empty(), "{:?}", made.dropped);
    assert_eq!((made.constraints_mapped, made.dimensions_mapped), (2, 6));
    let sketch = doc.features().find(|f| f.name == "Rings").unwrap().uid;
    let has = |doc: &Document<MockKernel>, at: [f64; 2]| {
        let output = doc.sketch_output(sketch).unwrap();
        assert_eq!(output.frame.origin, [5.0, 0.0, 10.0]);
        let near = |p: &[f64; 2]| (p[0] - at[0]).abs() < 1e-6 && (p[1] - at[1]).abs() < 1e-6;
        output.solved.points.values().any(near)
    };
    assert!(has(&doc, [30.0, 0.0]));
    doc.set_parameter_expression("w", "50 mm", None).unwrap();
    assert!(has(&doc, [40.0, 0.0]));
}

/// A loft that closes in a dome or whose section is a loop of 3D curves,
/// faces offset each on its own, a coil of a sketch's profile, a flange on
/// stretches of an edge, copies placed by another component's placements, a
/// box with a margin of its own on each side and a crowned boundary patch
/// are placeholders rather than other shapes.
#[test]
fn shapes_mitcad_builds_otherwise_are_placeholders() {
    let loft =
        |section: Value| json!({"id": 2, "name": "Step", "type": "loft", "sections": [section]});
    for (feature, word) in [
        (
            loft(json!({"sketch": 1, "point": "p1", "tip": "tangent"})),
            "dome",
        ),
        (
            loft(json!({"sketch": 1, "loop_3d": ["w1", "w2"]})),
            "3D curves",
        ),
        (
            json!({"id": 2, "name": "Step", "type": "surface_offset", "body": "B",
                "distance": "1", "corners": "apart"}),
            "one sheet",
        ),
        (
            json!({"id": 2, "name": "Step", "type": "coil", "base": [0, 0, 0], "sketch": 1,
                "pitch": "2", "turns": "3"}),
            "profile of a sketch",
        ),
        (
            json!({"id": 2, "name": "Step", "type": "sheet_flange", "height": "10",
                "angle": "90 deg", "edges": [{"point": [0, 0, 0],
                    "segments": [{"from": 0.0, "to": 0.5}]}]}),
            "split into stretches",
        ),
        (
            json!({"id": 2, "name": "Step", "type": "move", "bodies": ["B"],
                "translate": [0, 0, 0], "copy": true, "copy_frames": [
                    [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [5, 0, 0, 1]]]}),
            "placements in another component",
        ),
        (
            json!({"id": 2, "name": "Step", "type": "bounding_solid", "bodies": [],
                "contents": true, "margins": ["1", "1", "2", "2", "0", "5"]}),
            "on each side",
        ),
    ] {
        let (_, report) = import(design(json!([feature])));
        let step = record(&report, "Step");
        assert_eq!(step.outcome, Outcome::Unmapped, "{:?}", step.notes);
        assert!(step.notes.join(" ").contains(word), "{:?}", step.notes);
    }
    let line = |id: &str, a: u32| json!({"id": id, "type": "line", "a": a, "b": a + 1});
    let point = |id: &str, x: f64, y: f64| json!({"id": id, "pos": [x, y], "fixed": true});
    let (_, report) = import(design(json!([
        {"id": 1, "name": "Square", "type": "sketch", "plane": {"type": "origin", "name": "XY"},
         "sketch": {"points": [point("origin", 0.0, 0.0), point("a", 0.0, 0.0),
                               point("b", 10.0, 0.0), point("c", 10.0, 10.0),
                               point("d", 0.0, 10.0)],
                    "curves": [line("l1", 1), line("l2", 3)], "constraints": []}},
        {"id": 2, "name": "Dome", "type": "surface_boundary", "sketch": 1,
         "curves": ["l1", "l2"], "crown": 0.5}])));
    let dome = record(&report, "Dome");
    assert_eq!(dome.outcome, Outcome::Unmapped, "{:?}", dome.notes);
}

/// An equation curve's sines take a plain number in degrees (format 69), in
/// radians in a design saved before.
#[test]
fn sines_of_an_equation_curve_are_in_degrees() {
    for (format, end) in [(mitcad_solidcraft::format::PINNED, "90"), (68, "PI / 2")] {
        let mut v = design(json!([
            {"id": 1, "name": "Arc", "type": "sketch",
             "plane": {"type": "origin", "name": "XY"},
             "sketch": {
                "points": [{"id": "p1", "pos": [10, 0]}, {"id": "p2", "pos": [7, 7]},
                    {"id": "p3", "pos": [0, 10]}],
                "curves": [{"id": "s1", "type": "spline", "pts": [0, 1, 2]}],
                "constraints": [],
                "equations": [{"curve": "s1", "x": "10 * cos(t)", "y": "10 * sin(t)",
                    "start": "0", "end": end, "tolerance": 0.02}]}}]));
        v["format"] = json!(format!("solidcraft/{format}"));
        let (doc, report) = import(v);
        assert!(
            !report.sketches[0]
                .dropped
                .iter()
                .any(|d| d.contains("equation"))
        );
        let sketch = doc.features().find(|f| f.name == "Arc").unwrap().uid;
        let solved = &doc.sketch_output(sketch).unwrap().solved;
        let s = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
        assert!(
            solved
                .points
                .values()
                .any(|p| (p[0] - s).abs() < 1e-6 && (p[1] - s).abs() < 1e-6),
            "format {format}: {:?}",
            solved.points
        );
    }
}

/// Faces fitted again are a Rebuild Surface of the same degree, spans and
/// tolerance; one with another degree each way is a placeholder.
#[test]
fn rebuilt_faces_are_a_rebuild_surface() {
    let rebuild = |id: u64, name: &str, v: u32| {
        json!({"id": id, "name": name, "type": "surface_rebuild", "body": "Skin", "faces": [],
            "degree": {"u": 3, "v": v}, "spans": {"u": 4, "v": 2}, "tolerance": "w / 2000"})
    };
    let (doc, report) = import(design(json!([
        {"id": 1, "name": "Block", "type": "box", "body_names": ["B"], "corner": [0, 0, 0],
         "length": "10", "width": "10", "height": "10", "operation": "new_body"},
        {"id": 2, "name": "Offset", "type": "surface_offset", "body": "B", "distance": "1 mm",
         "body_names": ["Skin"], "chain": true},
        rebuild(3, "Refit", 3),
        rebuild(4, "Uneven", 2)])));
    let f = record(&report, "Refit");
    assert_eq!(f.outcome, Outcome::Partial, "{:?}", f.notes);
    assert_eq!(record(&report, "Uneven").outcome, Outcome::Unmapped);
    let specs = doc.kernel().specs.borrow();
    assert!(
        specs
            .iter()
            .any(|s| s == "rebuild_surface(0 faces, 0.02, degree 3, 4 x 2 spans, g2)"),
        "{specs:?}"
    );
}

/// A hole whose position no face lies at starts on the face its drill enters,
/// one inside a body on the face behind it; its depth counts from the position
/// where the file says so, and a free position inside a body stays there.
#[test]
fn a_hole_off_every_face_starts_where_its_drill_enters() {
    let hole = |position: Value, more: Value| {
        let mut hole = json!({"id": 2, "name": "Hole", "type": "hole", "position": position,
            "direction": [0, 0, -1], "diameter": "4", "hole": {"type": "simple"}, "depth": "9"});
        for (key, value) in more.as_object().unwrap() {
            hole[key.as_str()] = value.clone();
        }
        let (doc, report) = import(design(json!([
            {"id": 1, "name": "Plate", "type": "box", "corner": [0, 0, 0], "length": "100",
             "width": "60", "height": "10", "body_names": ["Plate"]},
            hole])));
        let entry = record(&report, "Hole");
        let placement = doc.features().find(|f| f.name == "Hole").and_then(|f| {
            let named: FeatureDef<String> = f
                .def
                .map_params(&mut |_, id: &ParamId| Ok::<_, ()>(doc.parameters().name(*id)))
                .unwrap();
            let def = serde_json::to_value(&named).unwrap();
            def.get("placement").cloned()
        });
        (entry.outcome, entry.notes.clone(), placement)
    };
    for (position, more, kind) in [
        (json!([20, 20, 15]), json!({}), "face"),
        (json!([20, 20, 4]), json!({}), "face"),
        (
            json!([20, 20, 15]),
            json!({"measure_from": "position"}),
            "at",
        ),
        (
            json!([20, 20, 4]),
            json!({"position_in_component": true}),
            "at",
        ),
    ] {
        let (outcome, notes, placement) = hole(position.clone(), more.clone());
        assert_eq!(outcome, Outcome::Parametric, "{position} {more}: {notes:?}");
        let placement = placement.unwrap();
        assert_eq!(placement["type"], kind, "{position} {more}: {placement}");
        if kind == "at" {
            let z = position[2].as_f64().unwrap();
            let at = format!("[20.0,20.0,{z:.1}]");
            assert!(placement.to_string().contains(&at), "{placement}");
        }
    }
    // Beside the plate, and over it without cutting it: no face to start on.
    let (outcome, ..) = hole(json!([200, 20, 15]), json!({}));
    assert_eq!(outcome, Outcome::Failed);
    let (outcome, ..) = hole(json!([20, 20, 15]), json!({"participants": ["Other"]}));
    assert_eq!(outcome, Outcome::Failed);
}

/// A wedge is a ruled loft of its two faces, corner to corner, that follows
/// its formulas; one that cannot be made leaves none of its hidden planes and
/// sketches behind.
#[test]
fn a_wedge_is_a_loft_and_a_failed_one_leaves_nothing() {
    let wedge = |more: Value| {
        let mut wedge = json!({"id": 1, "name": "Wedge", "type": "wedge", "body_names": ["Wedge"],
            "corner": ["w", 0, 0], "length": "w", "width": "10", "height": "10",
            "top_x_min": "5", "top_x_max": "w / 2", "top_z_min": "0", "top_z_max": "10",
            "operation": "new_body"});
        for (key, value) in more.as_object().unwrap() {
            wedge[key.as_str()] = value.clone();
        }
        import(design(json!([wedge])))
    };
    let (doc, report) = wedge(json!({}));
    let f = record(&report, "Wedge");
    assert_eq!(f.outcome, Outcome::Parametric, "{:?}", f.notes);
    let loft = doc.features().find(|f| f.name == "Wedge").unwrap();
    let FeatureDef::Loft(loft) = &loft.def else {
        panic!("not a loft: {:?}", loft.def)
    };
    assert!(loft.ruled);
    assert_eq!((loft.sections.len(), loft.matching.len()), (2, 4));
    assert_eq!(doc.bodies().len(), 1);

    let (doc, report) = wedge(json!({"operation": "cut", "participants": ["Nobody"]}));
    assert_eq!(record(&report, "Wedge").outcome, Outcome::Failed);
    let left: Vec<&str> = doc.features().map(|f| f.name.as_str()).collect();
    assert_eq!(left, ["Wedge"], "only its placeholder stays");
}
