// SPDX-License-Identifier: MIT
//! Features on other components' bodies, captured positions and joins to
//! a target kept apart (mitcad#5520; cloud report #2132), on the mock
//! kernel.

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureDef, OccurrenceUid, Transform};
use serde_json::{Value, json};

use super::*;

fn import(design: Value, options: &SolidcraftOptions) -> (Document<MockKernel>, SolidcraftReport) {
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    // Booleans of boxes give boxes: a cut that spans a body across two
    // axes shortens it along the third.
    doc.kernel().box_booleans.set(true);
    doc.kernel().box_faces.set(true);
    let report = import_solidcraft_file(&mut doc, file, "h.solidcraft", options).unwrap();
    (doc, report)
}

fn record<'r>(report: &'r SolidcraftReport, name: &str) -> &'r FeatureReport {
    report
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no record of {name}: {:?}", report.features))
}

fn body(doc: &Document<MockKernel>, name: &str) -> BodyUid {
    doc.bodies()
        .iter()
        .find(|b| b.name == name)
        .unwrap_or_else(|| panic!("no body {name}: {:?}", doc.bodies()))
        .uid
}

/// A rectangle sketch's points and lines, corners `lo` and `hi`.
fn rectangle(lo: [f64; 2], hi: [f64; 2]) -> Value {
    json!({
        "points": [
            {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
            {"id": "p1", "pos": [lo[0], lo[1]], "fixed": true},
            {"id": "p2", "pos": [hi[0], lo[1]], "fixed": true},
            {"id": "p3", "pos": [hi[0], hi[1]], "fixed": true},
            {"id": "p4", "pos": [lo[0], hi[1]], "fixed": true}],
        "curves": [
            {"id": "l1", "type": "line", "a": 1, "b": 2},
            {"id": "l2", "type": "line", "a": 2, "b": 3},
            {"id": "l3", "type": "line", "a": 3, "b": 4},
            {"id": "l4", "type": "line", "a": 4, "b": 1}],
        "constraints": []})
}

/// The path text of an occurrence (`O2`).
fn path(o: OccurrenceUid) -> String {
    o.to_string()
}

/// A cut of one component whose target is another component's body
/// (mitcad#5520): it is built in the body's component at its place in the
/// timeline, its profile taken from the sketch in its own component
/// through a profile link, and it follows an edit of that sketch.
#[test]
fn a_cut_on_another_components_body_is_built_there_and_follows_its_sketch() {
    // Board (component 101) at z + 2, a box 20 x 10 x 10; Handle
    // (component 102) at x + 10. The Handle's sketch at z0 (Handle's
    // coordinates) covers the board across x and y, and cuts 30 mm down:
    // in the Board's coordinates the cut reaches z0 - 2, so the board keeps
    // z0 - 2 to 10.
    let design = json!({"format": "solidcraft/63", "name": "Cross", "units": "mm", "params": [],
        "components": [{"id": 101, "name": "Board"}, {"id": 102, "name": "Handle"}],
        "occurrences": [
            {"id": 201, "component": 101, "name": "Board:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 2, 1]]},
            {"id": 202, "component": 102, "name": "Handle:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [10, 0, 0, 1]]}],
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "component": 101, "body_names": ["Board"],
         "corner": [0, 0, 0], "length": "20", "width": "10", "height": "10",
         "operation": "new_body"},
        {"id": 2, "name": "Sketch1", "type": "sketch", "component": 102, "param_names": ["z0"],
         "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "8 mm"},
         "sketch": rectangle([-15.0, -5.0], [15.0, 15.0])},
        {"id": 3, "name": "Cut1", "type": "extrude", "component": 102, "sketch": 2,
         "profiles": {"type": "all"}, "extent": {"distance": "30", "direction": "negative"},
         "operation": "cut", "targets": ["Board"]}]});
    let height = |doc: &Document<MockKernel>| {
        let shape = doc
            .body_shape(body(doc, "Board"))
            .expect("the board's shape");
        let b = doc
            .kernel()
            .bounding_box(shape)
            .unwrap()
            .expect("the board's bounds");
        (b.min[2], b.max[2])
    };

    let (doc, report) = import(design.clone(), &SolidcraftOptions::default());
    let cut = record(&report, "Cut1");
    assert_eq!(cut.outcome, Outcome::Partial, "{:?}", cut.notes);
    assert!(
        cut.notes
            .first()
            .is_some_and(|n| n.starts_with("built in component Board, not in component Handle")),
        "{:?}",
        cut.notes
    );
    let board = body(&doc, "Board");
    let entry = doc.features().find(|f| f.name == "Cut1").expect("Cut1");
    assert_eq!(Some(entry.component), doc.body_component(board));
    assert!(doc.status(entry.uid).is_some_and(|s| s.is_ok()));
    let FeatureDef::Extrude(def) = &entry.def else {
        panic!("Cut1 is not an extrude: {:?}", entry.def)
    };
    assert_eq!(def.participants, vec![board]);
    let sketch = doc
        .features()
        .find(|f| f.name == "Sketch1")
        .expect("Sketch1");
    assert_ne!(
        sketch.component, entry.component,
        "the sketch stays in Handle"
    );
    let (handle_at, board_at) = {
        let assembly = doc.assembly();
        (
            assembly.paths_to(sketch.component)[0][0],
            assembly.paths_to(entry.component)[0][0],
        )
    };
    for p in &def.profiles {
        let link = p.link.as_ref().expect("a profile linked from Handle");
        assert_eq!(link.source.to_string(), path(handle_at));
        assert_eq!(link.target.to_string(), path(board_at));
    }
    let (low, high) = height(&doc);
    assert!(
        (low - 6.0).abs() < 1e-6 && (high - 10.0).abs() < 1e-6,
        "{low} {high}"
    );

    // The Handle's sketch 2 mm lower: the cut reaches 2 mm lower too.
    let options = SolidcraftOptions {
        set_parameters: vec![("z0".to_owned(), "6 mm".to_owned())],
        ..SolidcraftOptions::default()
    };
    let (doc, _) = import(design, &options);
    let (low, high) = height(&doc);
    assert!(
        (low - 4.0).abs() < 1e-6 && (high - 10.0).abs() < 1e-6,
        "{low} {high}"
    );
}

/// A Combine of the root whose target is a component's body (mitcad#5520):
/// built in that component; a tool of another component is linked there
/// and taken away, as the file's Combine takes it.
#[test]
fn a_root_combine_of_a_components_bodies_is_built_in_that_component() {
    let design = json!({"format": "solidcraft/63", "name": "Combine", "units": "mm", "params": [],
        "components": [{"id": 101, "name": "Mount"}, {"id": 102, "name": "Handle"}],
        "occurrences": [
            {"id": 201, "component": 101, "name": "Mount:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]},
            {"id": 202, "component": 102, "name": "Handle:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [5, 0, 0, 1]]}],
        "features": [
        {"id": 1, "name": "Box1", "type": "box", "component": 101, "body_names": ["Side"],
         "corner": [0, 0, 0], "length": "10", "width": "10", "height": "10",
         "operation": "new_body"},
        {"id": 2, "name": "Box2", "type": "box", "component": 101, "body_names": ["Plate"],
         "corner": [5, 0, 0], "length": "10", "width": "10", "height": "10",
         "operation": "new_body"},
        {"id": 3, "name": "Box3", "type": "box", "component": 102, "body_names": ["Grip"],
         "corner": [0, 0, 5], "length": "10", "width": "10", "height": "10",
         "operation": "new_body"},
        {"id": 4, "name": "Combine1", "type": "combine", "operation": "join",
         "target": "Side", "tools": ["Plate"], "keep_tools": false},
        {"id": 5, "name": "Combine2", "type": "combine", "operation": "join",
         "target": "Side", "tools": ["Grip"], "keep_tools": false}]});
    let (doc, report) = import(design, &SolidcraftOptions::default());
    let side = body(&doc, "Side");
    let mount = doc.body_component(side).expect("Side's component");
    for name in ["Combine1", "Combine2"] {
        let r = record(&report, name);
        assert_eq!(r.outcome, Outcome::Partial, "{name}: {:?}", r.notes);
        assert!(
            r.notes[0].starts_with("built in component Mount, not in the root component"),
            "{name}: {:?}",
            r.notes
        );
        let entry = doc.features().find(|f| f.name == name).expect(name);
        assert_eq!(entry.component, mount, "{name}");
        assert!(
            doc.status(entry.uid).is_some_and(|s| s.is_ok()),
            "{name}: {:?}",
            doc.status(entry.uid)
        );
    }
    let links = |name: &str| match &doc.features().find(|f| f.name == name).unwrap().def {
        FeatureDef::Combine(c) => c.tool_links.clone(),
        other => panic!("{name} is not a combine: {other:?}"),
    };
    assert!(links("Combine1").is_empty(), "{:?}", links("Combine1"));
    let grip_links = links("Combine2");
    assert_eq!(grip_links.len(), 1, "{grip_links:?}");
    let handle = doc
        .assembly()
        .children(ComponentUid::ROOT)
        .find(|o| o.component != mount)
        .map(|o| o.uid)
        .expect("Handle's occurrence");
    let link = grip_links.values().next().unwrap();
    assert_eq!(link.source.to_string(), path(handle));
    // The tools are taken away: Side is the one body left.
    let names: Vec<String> = doc.bodies().iter().map(|b| b.name.clone()).collect();
    assert_eq!(names, ["Side"], "{names:?}");
}

/// A Join To Object saved with `to_body_apart` by SolidCraft itself
/// (format 49 on) whose target is the body it runs to joins it
/// (mitcad#5520: the reported design's side board came in as a body of its
/// own, and every later feature named the bodies one off); a design saved
/// before format 40 keeps it apart as before (mitcad#1603).
#[test]
fn a_join_to_its_target_saved_with_the_body_apart_joins_it() {
    use mitcad_model::features::Operation as ModelOperation;
    for (format, joins) in [("solidcraft/63", true), ("solidcraft/39", false)] {
        let v = json!({"format": format, "name": "J", "params": [], "features": [
            {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10",
             "height": "10", "body_names": ["Body1"]},
            {"id": 2, "name": "Sketch1", "type": "sketch",
             "plane": {"type": "offset", "base": {"type": "origin", "name": "XY"}, "distance": "20"},
             "sketch": rectangle([2.0, 2.0], [4.0, 4.0])},
            {"id": 3, "name": "Extrude1", "type": "extrude", "sketch": 2, "profiles": {"type": "all"},
             "extent": {"distance": "10", "to": [3, 3, 10], "to_body_apart": true},
             "operation": "join", "targets": ["Body1"]}]});
        let (doc, report) = import(v, &SolidcraftOptions::default());
        let entry = doc.features().find(|f| f.name == "Extrude1").unwrap();
        let FeatureDef::Extrude(def) = &entry.def else {
            panic!("Extrude1 is not an extrude: {:?}", entry.def)
        };
        let names: Vec<String> = doc.bodies().iter().map(|b| b.name.clone()).collect();
        if joins {
            assert_eq!(def.operation, ModelOperation::Join, "{format}");
            assert_eq!(def.participants, vec![body(&doc, "Body1")], "{format}");
            assert_eq!(
                record(&report, "Extrude1").outcome,
                Outcome::Parametric,
                "{format}"
            );
            assert_eq!(names, ["Body1"], "{format}");
        } else {
            assert_eq!(def.operation, ModelOperation::NewBody, "{format}");
            assert_eq!(names.len(), 2, "{format}: {names:?}");
        }
    }
}

fn rotation_z(t: &Transform) -> f64 {
    t.linear[1][0].atan2(t.linear[0][0])
}

/// Captured positions (format 69, mitcad#5520): a move of a free
/// occurrence by a translation is a `move_occurrence` whose distances keep
/// the file's parameters; joints' values are a `capture_position` of the
/// occurrences the joints move there, the occurrences starting where the
/// file builds its first feature (the joint at its value before the
/// captured positions, the free occurrence at its `base_transform`); a
/// joint the file does not have is named and left out.
#[test]
fn captured_positions_move_occurrences_and_set_joint_values() {
    let quarter = std::f64::consts::FRAC_PI_2;
    // Base (grounded); Arm turned by its revolute joint to the base, a
    // quarter turn now (the joint at 0 before the captured positions);
    // Cart moved 30 mm along x by the first captured position.
    let frame = json!({"type": "frame", "origin": [0, 0, 0], "z": [0, 0, 1], "x": [1, 0, 0]});
    let design = json!({"format": "solidcraft/63", "name": "Capture", "units": "mm", "params": [],
        "components": [{"id": 101, "name": "Base"}, {"id": 102, "name": "Arm"}, {"id": 103, "name": "Cart"}],
        "occurrences": [
            {"id": 201, "component": 101, "name": "Base:1", "grounded": true,
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]},
            // Rz(-90°): the joint's A side (Arm) at q = 90° is turned back
            // by q about the base's z.
            {"id": 202, "component": 102, "name": "Arm:1",
             "transform": [[0, -1, 0, 0], [1, 0, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]},
            {"id": 203, "component": 103, "name": "Cart:1",
             "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [30, 0, 0, 1]],
             "base_transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]}],
        "assembly": {"joints": [
            {"id": 80, "name": "Revolute Joint1", "kind": "revolute", "flip": true,
             "a": {"occurrence": 202, "snap": frame}, "b": {"occurrence": 201, "snap": frame},
             "angle": 0.0, "offset": 0.0, "offset_xy": [0.0, 0.0], "limits": [null],
             "values": [quarter], "base_values": [0.0], "captured": [quarter]}]},
        "features": [
        {"id": 1, "name": "CapturePosition1", "type": "capture_position", "param_names": ["dx", "dy", "dz"],
         "moves": [{"occurrence": 203, "path": [203], "space": "world",
                    "translate": ["30 mm", "0 mm", "0 mm"]}]},
        {"id": 2, "name": "CapturePosition2", "type": "capture_position",
         "joints": [{"joint": 80, "values": [quarter]}]},
        {"id": 3, "name": "CapturePosition3", "type": "capture_position",
         "joints": [{"joint": 75, "values": [1.0]}]}]});
    let (doc, report) = import(design, &SolidcraftOptions::default());
    let occurrence = |name: &str| {
        let assembly = doc.assembly();
        assembly
            .children(ComponentUid::ROOT)
            .find(|o| assembly.occurrence_name(o.uid) == name)
            .map(|o| (o.uid, o.transform))
            .unwrap_or_else(|| panic!("no occurrence {name}"))
    };
    // Where they start: Arm at the joint's earlier value, Cart at its base.
    let (arm, arm_start) = occurrence("Arm:1");
    let (cart, cart_start) = occurrence("Cart:1");
    assert!(rotation_z(&arm_start).abs() < 1e-9, "{arm_start:?}");
    assert!(cart_start.translation[0].abs() < 1e-9, "{cart_start:?}");

    let first = record(&report, "CapturePosition1");
    assert_eq!(first.outcome, Outcome::Parametric, "{:?}", first.notes);
    let entry = doc
        .features()
        .find(|f| f.name == "CapturePosition1")
        .unwrap();
    let FeatureDef::MoveOccurrence(m) = &entry.def else {
        panic!("not a move: {:?}", entry.def)
    };
    assert_eq!(m.occurrences, vec![cart]);
    let dx = doc.parameters().find("dx").expect("the move's x distance");
    assert_eq!(doc.parameters().value(dx), Some(30.0));

    let second = record(&report, "CapturePosition2");
    assert_eq!(second.outcome, Outcome::Parametric, "{:?}", second.notes);
    let entry = doc
        .features()
        .find(|f| f.name == "CapturePosition2")
        .unwrap();
    let FeatureDef::CapturePosition(c) = &entry.def else {
        panic!("not a captured position: {:?}", entry.def)
    };
    assert_eq!(c.positions.len(), 1, "{:?}", c.positions);
    assert_eq!(c.positions[0].occurrence, arm);
    let turned = rotation_z(&c.positions[0].transform);
    assert!((turned + quarter).abs() < 1e-9, "{turned}");

    let third = record(&report, "CapturePosition3");
    assert_eq!(third.outcome, Outcome::Unmapped, "{:?}", third.notes);
    assert!(
        third.notes[0].contains("a joint the file does not have"),
        "{:?}",
        third.notes
    );

    // At the end of the timeline they stand where the file saved them.
    let arm_end = doc.placement(arm).expect("Arm's placement");
    let cart_end = doc.placement(cart).expect("Cart's placement");
    assert!((rotation_z(&arm_end) + quarter).abs() < 1e-9, "{arm_end:?}");
    assert!(
        (cart_end.translation[0] - 30.0).abs() < 1e-9,
        "{cart_end:?}"
    );
}

/// A sketch attached to a face (its `anchor`) lies on the face where the
/// face is now, though the file saved its plane where the face was when
/// the sketch was drawn (mitcad#5520: the face moved 40 mm along its normal
/// with a later edit; SolidCraft finds the plane on the face again, the
/// import had put the sketch 40 mm beside it). Its place in the plane and
/// its axes stay. A face sketch without an anchor keeps its saved plane, as
/// before.
#[test]
fn a_sketch_attached_to_a_face_lies_on_the_face_where_it_is_now() {
    let circle = json!({"points": [{"id": "origin", "pos": [0, 0], "fixed": true},
                                   {"id": "c1.center", "pos": [3, 4], "fixed": true}],
                        "curves": [{"id": "c1", "type": "circle", "c": 1, "r": 2.0}]});
    // The box's top is at z 10; both sketches were saved 40 mm below it.
    let saved = json!({"origin": [1, 2, -30], "x_dir": [0, 1, 0], "y_dir": [-1, 0, 0]});
    let anchor = json!({"coordinates": [0.0, 0.0], "x_axis": [1.0, 0.0],
        "target": {"body": "Body1", "certificate": {"kind": "lineage"}, "point": [5, 5, 10]}});
    let design = json!({"format": "solidcraft/91", "name": "F", "units": "mm", "params": [], "features": [
        {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10",
         "height": "10", "body_names": ["Body1"]},
        {"id": 2, "name": "Sketch1", "type": "sketch",
         "plane": {"type": "face", "at": [5, 5, 10], "plane": saved, "anchor": anchor},
         "sketch": circle},
        {"id": 3, "name": "Sketch2", "type": "sketch",
         "plane": {"type": "face", "at": [5, 5, 10], "plane": saved},
         "sketch": circle}]});
    // The mock's box sides are planes to `face_geometry` too, as a sketch
    // on a face reads its face when it evaluates.
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "f.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    let frame = |name: &str| {
        let uid = doc.features().find(|f| f.name == name).unwrap().uid;
        doc.sketch_output(uid)
            .unwrap_or_else(|| {
                panic!(
                    "{name} does not evaluate: {:?}; {:?}",
                    doc.status(uid),
                    record(&report, name).notes
                )
            })
            .frame
    };
    let on = frame("Sketch1");
    for (got, want) in [
        (on.origin, [1.0, 2.0, 10.0]),
        (on.x_axis, [0.0, 1.0, 0.0]),
        (on.y_axis, [-1.0, 0.0, 0.0]),
    ] {
        let off: f64 = got.iter().zip(want).map(|(a, b)| (a - b).abs()).sum();
        assert!(off < 1e-9, "Sketch1: {got:?}, not {want:?}");
    }
    assert!(
        record(&report, "Sketch1")
            .notes
            .iter()
            .any(|n| n.starts_with("it lies on its face where the face is now")),
        "{:?}",
        record(&report, "Sketch1").notes
    );
    let kept = frame("Sketch2");
    assert!((kept.origin[2] + 30.0).abs() < 1e-9, "Sketch2: {kept:?}");
}

/// A plane through a point keeps its base's axes, moved along the base's
/// normal through the point, as SolidCraft makes it: a sketch on a YZ
/// plane through a point is drawn with its x along y and its y along z
/// (mitcad#5520: the mount's side boards, sketched on such a plane, came in
/// a quarter turn about the plane's normal, standing along y, since the
/// sketch took MitCad's frame of the plane).
#[test]
fn a_sketch_on_a_plane_through_a_point_keeps_the_base_planes_axes() {
    let design = json!({"format": "solidcraft/91", "name": "T", "units": "mm", "params": [], "features": [
        {"id": 1, "name": "Plane1", "type": "construction_plane",
         "plane": {"type": "through_point", "base": {"type": "origin", "name": "YZ"},
                   "point": {"type": "point", "p": [150, 187, 48]}}},
        {"id": 2, "name": "Sketch1", "type": "sketch",
         "plane": {"type": "construction", "feature": 1},
         "sketch": rectangle([-10.0, 28.0], [10.0, 618.0])}]});
    let (doc, report) = import(design, &SolidcraftOptions::default());
    assert_ne!(
        record(&report, "Plane1").outcome,
        Outcome::Failed,
        "{:?}",
        record(&report, "Plane1").notes
    );
    let uid = doc.features().find(|f| f.name == "Sketch1").unwrap().uid;
    let frame = doc.sketch_output(uid).expect("Sketch1 evaluates").frame;
    for (got, want) in [
        (frame.origin, [150.0, 0.0, 0.0]),
        (frame.x_axis, [0.0, 1.0, 0.0]),
        (frame.y_axis, [0.0, 0.0, 1.0]),
    ] {
        let off: f64 = got.iter().zip(want).map(|(a, b)| (a - b).abs()).sum();
        assert!(off < 1e-9, "Sketch1: {got:?}, not {want:?}");
    }
    assert!(
        !record(&report, "Sketch1")
            .notes
            .iter()
            .any(|n| n.contains("is MitCad's")),
        "{:?}",
        record(&report, "Sketch1").notes
    );
}
