// SPDX-License-Identifier: MIT
//! Assembly relationships (mitcad#155) on synthetic dumps with the mock
//! kernel: Base (component object 10) is grounded at the origin
//! (occurrence object 100), Arm (20, occurrence 200) is placed where the
//! test says, and occurrence 900 places a component of another document.
//! The mock's components have no faces: sides go on fixed geometry.

use mitcad_model::features::{ConstraintRow, ConstraintType, GeomRef};
use mitcad_model::{OccurrenceUid, Transform};

use super::*;

const PI: f64 = std::f64::consts::PI;

/// A placement or frame (mm) as the dump's matrix (cm).
fn cm(t: &Transform) -> Value {
    let row = |r: usize| {
        json!([
            t.linear[r][0],
            t.linear[r][1],
            t.linear[r][2],
            t.translation[r] / 10.0
        ])
    };
    json!([row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]])
}

fn occurrence(path: Value) -> Value {
    json!({"kind": "occurrence", "_f3d": {"path": path, "context_component": 3}})
}

/// The offset parameter `d20` of the item at `index` (cm).
fn offset_param(value: f64, index: i64) -> (Value, Value) {
    let expression = format!("{} mm", value * 10.0);
    (
        json!({"kind": "parameter", "name": "d20", "expression": expression, "value": value,
               "unit": "mm"}),
        json!({"name": "d20", "role": "Offset", "expression": expression, "value": value,
               "unit": "mm", "createdBy": {"kind": "feature",
               "objectType": "GeometricRelationship", "name": "GeometricRelationship1",
               "timeline_index": index}}),
    )
}

/// A relationship item at `index` with one row: side one on `one`, side
/// two on `two`, their frames (mm), geometry and offset (cm).
fn relationship(
    index: i64,
    (one, two): (Value, Value),
    frames: [Transform; 2],
    geometry: [&str; 2],
    offset: f64,
) -> (Value, Vec<Value>) {
    let (offset, param) = offset_param(offset, index);
    let row = json!({"type": "align", "geometry": geometry, "sense": "opposed",
        "occurrenceOne": one, "occurrenceTwo": two, "offset": offset,
        "_f3d": {"type_code": 5, "frames": [cm(&frames[0]), cm(&frames[1])]}});
    let item = json!({"index": index, "name": "GeometricRelationship1",
        "objectType": "GeometricRelationship", "detail": {"rows": [row]},
        "_f3d": {"component": 3}});
    (item, vec![param])
}

/// The design with Arm placed at `arm`, the timeline `items` and the
/// model parameters `params`.
fn assembly(arm: &Transform, items: Vec<Value>, params: Vec<Value>) -> Dump {
    let v = json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "relationships.f3d"},
        "document": {"root_component": "Assembly"},
        "parameters": {"user": [], "model": params},
        "components": [
            {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
            {"name": "Base", "_f3d": {"object_id": 10}},
            {"name": "Arm", "_f3d": {"object_id": 20}}],
        "occurrences": [
            {"component": "Base", "transform": cm(&Transform::IDENTITY), "isGrounded": true,
             "_f3d": {"object_id": 100, "component_object": 10}, "children": []},
            {"component": "Arm", "transform": cm(arm),
             "_f3d": {"object_id": 200, "component_object": 20}, "children": []},
            {"component": null, "isReferencedComponent": true, "transform": cm(arm),
             "_f3d": {"object_id": 900, "component_object": 3, "external_key": "00ff"}}],
        "timeline": {"items": items}
    });
    Dump::from_json(&v.to_string()).expect("a dump")
}

/// Arm's bottom (its z = 0, facing down) and Base's top (z = 0, up).
fn bottom_and_top() -> [Transform; 2] {
    let down = Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], PI).expect("unit axis");
    [down, Transform::IDENTITY]
}

fn set_of(doc: &Document<MockKernel>, report: &DesignReport) -> Vec<ConstraintRow> {
    let uid: FeatureUid = report.items[0].features[0].parse().unwrap();
    match &doc.feature(uid).unwrap().def {
        FeatureDef::ConstraintSet(set) => set.rows.clone(),
        other => panic!("a constraint set, not {other:?}"),
    }
}

fn arm_moved(doc: &Document<MockKernel>) -> f64 {
    let a = doc.assembly();
    let arm: OccurrenceUid = a
        .occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == "Arm:1")
        .map(|o| o.uid)
        .expect("Arm:1");
    let p = doc.placement(arm).unwrap();
    let o = a.occurrence(arm).unwrap();
    (0..3).fold(0.0_f64, |m, i| {
        m.max((p.translation[i] - o.transform.translation[i]).abs())
    })
}

#[test]
fn a_plane_on_a_plane_comes_in_where_it_holds() {
    // The file: side two's plane 2 mm from side one's along side one's
    // normal; Arm's bottom 2 mm above Base's top holds it.
    let sides = (occurrence(json!([200])), occurrence(json!([100])));
    let (item, params) = relationship(0, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    let arm = Transform::translation([0.0, 0.0, 2.0]);
    let dump = assembly(&arm, vec![item], params);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let r = &report.relationships;
    assert_eq!(
        (r.sets, r.rows, r.translated, r.fixed_sides),
        (1, 1, 1, 2),
        "{}",
        report.text()
    );
    // No face of the mock's components gives the planes: fixed planes.
    assert_eq!(report.items[0].outcome, Outcome::Partial);
    // Not the faces the file's references name (mitcad#4985): inferred,
    // the note saying for each side why.
    assert_eq!(
        report.items[0].input_provenance,
        Some(InputProvenance::Inferred)
    );
    let note = report.items[0].note.clone().unwrap_or_default();
    for side in ["one", "two"] {
        assert!(
            note.contains(&format!(
                "row 1: side {side}'s plane found by its frame: nothing of the side's bodies \
                 gives its plane where the file's frame is"
            )),
            "{note}"
        );
    }
    let rows = set_of(&doc, &report);
    let row = &rows[0];
    assert_eq!(row.kind, ConstraintType::Align);
    // Side two (Base) is a, side one (Arm) b; the planes face each other.
    assert_eq!(row.a.occurrence.to_string(), "O1");
    assert_eq!(row.b.occurrence.to_string(), "O2");
    assert!(matches!(row.b.geometry, GeomRef::FixedPlane { .. }));
    assert!(!row.flip);
    assert_eq!(doc.parameters().name(row.offset.unwrap()), "d20");
    assert!(arm_moved(&doc) < 1e-9);
    // A parameter change keeps the relation: Arm follows the offset.
    doc.set_parameter("d20", 5.0).unwrap();
    assert!((arm_moved(&doc) - 3.0).abs() < 1e-6, "{}", arm_moved(&doc));
}

#[test]
fn a_relationship_that_does_not_hold_is_left_out() {
    // Arm 3 mm up: the file's 2 mm do not hold there.
    let sides = (occurrence(json!([200])), occurrence(json!([100])));
    let (item, params) = relationship(0, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    let arm = Transform::translation([0.0, 0.0, 3.0]);
    let dump = assembly(&arm, vec![item], params);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(report.relationships.translated, 0, "{}", report.text());
    assert_eq!(report.items[0].outcome, Outcome::Skipped);
    let note = report.items[0].note.clone().unwrap_or_default();
    assert!(
        note.contains("it does not hold where the file places the occurrences"),
        "{note}"
    );
    assert!(arm_moved(&doc) < 1e-9);
}

/// A row a fraction of a micrometre from holding where the file places the
/// occurrences (mitcad#3988: an assembly's rows 1.1e-4 to 2.5e-4 mm off,
/// all left out) holds within the import's geometric tolerance: it comes
/// in with the file's offset, and the solve moves Arm by that much.
#[test]
fn a_row_a_fraction_of_a_micrometre_off_holds_within_the_geometric_tolerance() {
    let sides = (occurrence(json!([200])), occurrence(json!([100])));
    let (item, params) = relationship(0, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    // Arm's bottom 2.00025 mm above Base's top: the file's 2 mm 2.5e-4 mm
    // off.
    let arm = Transform::translation([0.0, 0.0, 2.000_25]);
    let dump = assembly(&arm, vec![item], params);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(report.relationships.translated, 1, "{}", report.text());
    let note = report.items[0].note.clone().unwrap_or_default();
    assert!(!note.contains("does not hold"), "{note}");
    assert!(!note.contains("it moves"), "{note}");
    let rows = set_of(&doc, &report);
    assert_eq!(rows[0].kind, ConstraintType::Align);
    assert!(!rows[0].flip);
    assert_eq!(doc.parameters().name(rows[0].offset.unwrap()), "d20");
    assert!(arm_moved(&doc) <= 2.5e-4 + 1e-9, "{}", arm_moved(&doc));
}

#[test]
fn planes_the_same_way_are_flipped() {
    // Side one's frame facing up instead (Arm below Base): the planes'
    // normals the same way, the offset as it is.
    let up = Transform::IDENTITY;
    let sides = (occurrence(json!([200])), occurrence(json!([100])));
    let (item, params) = relationship(0, sides, [up, up], ["plane", "plane"], 0.2);
    let arm = Transform::translation([0.0, 0.0, -2.0]);
    let dump = assembly(&arm, vec![item], params);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(report.relationships.translated, 1, "{}", report.text());
    let rows = set_of(&doc, &report);
    // The planes' normals the same way: flipped.
    assert!(rows[0].flip);
    assert!(arm_moved(&doc) < 1e-9);
}

#[test]
fn sides_on_components_of_other_documents_and_inside_them() {
    // On occurrence 900 (a component of another document): fixed geometry
    // of the empty component standing for it.
    let sides = (occurrence(json!([900])), occurrence(json!([100])));
    let (item, params) = relationship(0, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    let arm = Transform::translation([0.0, 0.0, 2.0]);
    let dump = assembly(&arm, vec![item], params);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let r = &report.relationships;
    assert_eq!(
        (r.translated, r.inserted_sides),
        (1, 1),
        "{}",
        report.text()
    );
    // Inside it (a level of the path in the other document): left out.
    let sides = (occurrence(json!([900, null])), occurrence(json!([100])));
    let (item, params) = relationship(0, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    let dump = assembly(&arm, vec![item], params);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(report.relationships.translated, 0, "{}", report.text());
    let note = report.items[0].note.clone().unwrap_or_default();
    assert!(
        note.contains("inside a component of another document"),
        "{note}"
    );
}

/// A side inside a component of another document whose document is not
/// linked (mitcad#3923): the placement the file keeps with the side's face
/// (`_f3d.context`, where the occurrence the face was picked in is) puts
/// its frame in the occurrence of that component, and the row comes in on
/// fixed geometry there, counted as a side on a component of another
/// document (not as a fixed side).
#[test]
fn a_side_inside_another_document_goes_on_its_occurrence_by_the_files_placement() {
    // Occurrence 900 at z = 2 mm; inside it, an occurrence of the other
    // document 5 mm along x, whose bottom (its z = 0, facing down) is the
    // face picked: in the root at z = 2 mm, 2 mm above Base's top.
    let arm = Transform::translation([0.0, 0.0, 2.0]);
    let inner = Transform::translation([5.0, 0.0, 0.0]);
    let context = arm.after(&inner);
    let one = occurrence(json!([900, null]));
    let sides = (one, occurrence(json!([100])));
    let (mut item, params) = relationship(0, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    item["detail"]["rows"][0]["entitiesOne"] =
        json!([{"kind": "face", "objectType": "BRepFace", "_f3d": {"context": cm(&context)}}]);
    let dump = assembly(&arm, vec![item.clone()], params.clone());
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let r = &report.relationships;
    assert_eq!(
        (r.sets, r.translated, r.fixed_sides, r.inserted_sides),
        (1, 1, 1, 1),
        "{}",
        report.text()
    );
    let rows = set_of(&doc, &report);
    let row = &rows[0];
    // Side one (inside 900) is b, on 900's occurrence, its plane where the
    // inner occurrence's bottom is in 900's component.
    let a = doc.assembly();
    let o900 = a
        .occurrences
        .iter()
        .find(|o| o.uid != row.a.occurrence.0[0] && a.occurrence_name(o.uid) != "Arm:1")
        .map(|o| o.uid)
        .expect("the occurrence of the other document");
    assert_eq!(row.b.occurrence.0, vec![o900]);
    let GeomRef::FixedPlane { origin, normal, .. } = &row.b.geometry else {
        panic!("a fixed plane: {:?}", row.b.geometry);
    };
    assert!(
        (origin[0] - 5.0).abs() < 1e-9 && origin[1].abs() < 1e-9 && origin[2].abs() < 1e-9,
        "{origin:?}"
    );
    assert!((normal[2] + 1.0).abs() < 1e-9, "{normal:?}");
    assert!(arm_moved(&doc) < 1e-9);
    // Without the placement the side is left out, as before.
    item["detail"]["rows"][0]["entitiesOne"] = json!([{"kind": "face"}]);
    let dump = assembly(&arm, vec![item], params);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(report.relationships.translated, 0, "{}", report.text());
    let note = report.items[0].note.clone().unwrap_or_default();
    assert!(
        note.contains("inside a component of another document"),
        "{note}"
    );
}

/// A point on a plane whose plane is side one's (mitcad#3674: the file
/// lists side one's face, then side two's point): the point is `a`, the
/// plane `b`, the offset measured from the plane, no angle between them.
#[test]
fn a_point_on_side_ones_plane_comes_in_where_it_holds() {
    // Base's origin 2 mm below Arm's bottom: 2 mm above that face along
    // its normal (down).
    let sides = (occurrence(json!([200])), occurrence(json!([100])));
    let (item, params) = relationship(0, sides, bottom_and_top(), ["plane", "point"], 0.2);
    let arm = Transform::translation([0.0, 0.0, 2.0]);
    let dump = assembly(&arm, vec![item], params);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(report.relationships.translated, 1, "{}", report.text());
    let rows = set_of(&doc, &report);
    let row = &rows[0];
    assert_eq!(row.kind, ConstraintType::Align);
    // Side two's point (Base) is a, side one's plane (Arm) b.
    assert_eq!(row.a.occurrence.to_string(), "O1");
    assert!(matches!(row.a.geometry, GeomRef::FixedPoint(_)));
    assert_eq!(row.b.occurrence.to_string(), "O2");
    assert!(matches!(row.b.geometry, GeomRef::FixedPlane { .. }));
    assert_eq!(doc.parameters().name(row.offset.unwrap()), "d20");
    assert!(arm_moved(&doc) < 1e-9);
}

/// An occurrence the relationship itself moves (mitcad#3937): a captured
/// position before the item leaves Arm 5 mm higher than the item puts it,
/// so where the replay has Arm before the item the file's offset does not
/// hold. The row is measured where the file places Arm right after the
/// item (its placements), holds there, and the set moves Arm there.
#[test]
fn a_row_is_measured_where_the_file_places_the_occurrences_after_the_item() {
    let up = |mm: f64| Transform::translation([0.0, 0.0, mm]);
    let position = json!({"index": 0, "name": "Position1", "objectType": "Snapshot",
        "_f3d": {"component": 3},
        "detail": {"positions": [{"occurrence": occurrence(json!([200])),
                                  "transform": cm(&up(7.0))}]}});
    let sides = (occurrence(json!([200])), occurrence(json!([100])));
    let (item, params) = relationship(1, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    let dump = assembly(&up(2.0), vec![position, item], params);
    // Arm's placements: where the captured position and the relationship
    // put it.
    let mut value = serde_json::to_value(&dump).unwrap();
    value["occurrences"][1]["_f3d"]["placements"] = json!([
        {"index": 0, "object_id": 1, "transform": cm(&up(7.0))},
        {"index": 1, "object_id": 2, "transform": cm(&up(2.0))}]);
    let dump = Dump::from_json(&value.to_string()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let r = &report.relationships;
    assert_eq!((r.sets, r.translated), (1, 1), "{}", report.text());
    let note = report.items[1].note.clone().unwrap_or_default();
    assert!(!note.contains("does not hold"), "{note}");
    let uid: FeatureUid = report.items[1].features[0].parse().unwrap();
    let FeatureDef::ConstraintSet(set) = &doc.feature(uid).unwrap().def else {
        panic!("a constraint set");
    };
    assert_eq!(set.rows[0].kind, ConstraintType::Align);
    assert!(!set.rows[0].flip);
    assert_eq!(doc.parameters().name(set.rows[0].offset.unwrap()), "d20");
    // Arm ends where the file places it after the item: 2 mm up.
    assert!(arm_moved(&doc) < 1e-6, "{}", arm_moved(&doc));
}

#[test]
fn a_tangent_without_planar_cylindrical_or_spherical_faces_is_left_out() {
    let detail = json!({"occurrenceOne": occurrence(json!([200])),
        "occurrenceTwo": occurrence(json!([100])),
        "pointOne": [0.0, 0.0, 0.0], "pointTwo": [0.0, 0.0, 0.0]});
    let item = json!({"index": 0, "name": "Tangent Relationship1",
        "objectType": "TangentRelationship", "detail": detail, "_f3d": {"component": 3}});
    let dump = assembly(&Transform::IDENTITY, vec![item], Vec::new());
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(report.relationships.tangents, 1);
    assert_eq!(report.items[0].outcome, Outcome::Skipped);
    let note = report.items[0].note.clone().unwrap_or_default();
    assert!(
        note.contains("not planar, cylindrical or spherical"),
        "{note}"
    );
}

/// A relationship between a frame an earlier relationship places and a
/// nut the item itself moves (mitcad#4006): Arm (the frame, not grounded)
/// sits on Base's top by relationship 1; a captured position leaves Nut
/// (component 30, occurrence 300) 20 mm from where relationship 2 puts it
/// on Arm's slanted face, Arm being that row's side two (`a`). The set
/// moves Nut onto the face and leaves Arm where the file places it (the
/// solve moved Arm off its plane by millimetres and the set was left out).
#[test]
fn a_relationship_moves_the_part_it_places_not_the_frame_placed_before() {
    let r2 = std::f64::consts::FRAC_1_SQRT_2;
    let n = [r2, 0.0, r2];
    let across = [r2, 0.0, -r2];
    let face = mitcad_model::joints::frame([0.0, 0.0, 5.0], across, n);
    let nut_face = mitcad_model::joints::frame([0.0, 0.0, 5.0], across, [-r2, 0.0, -r2]);
    let off = Transform::translation([20.0 * n[0], 0.0, 20.0 * n[2]]);
    // Relationship 1: Arm's bottom on Base's top.
    let (first, mut params) = relationship(
        0,
        (occurrence(json!([200])), occurrence(json!([100]))),
        bottom_and_top(),
        ["plane", "plane"],
        0.0,
    );
    let position = json!({"index": 1, "name": "Position1", "objectType": "Snapshot",
        "_f3d": {"component": 3},
        "detail": {"positions": [{"occurrence": occurrence(json!([300])),
                                  "transform": cm(&off)}]}});
    // Relationship 2: Nut's face (side one) on Arm's slanted face (side
    // two), facing it.
    let (mut second, more) = relationship(
        2,
        (occurrence(json!([300])), occurrence(json!([200]))),
        [nut_face, face],
        ["plane", "plane"],
        0.0,
    );
    second["name"] = json!("GeometricRelationship2");
    second["detail"]["rows"][0]["offset"]["name"] = json!("d21");
    for mut p in more {
        p["name"] = json!("d21");
        if p.get("createdBy").is_some() {
            p["createdBy"]["name"] = json!("GeometricRelationship2");
        }
        params.push(p);
    }
    let v = json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "relationships.f3d"},
        "document": {"root_component": "Assembly"},
        "parameters": {"user": [], "model": params},
        "components": [
            {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
            {"name": "Base", "_f3d": {"object_id": 10}},
            {"name": "Arm", "_f3d": {"object_id": 20}},
            {"name": "Nut", "_f3d": {"object_id": 30}}],
        "occurrences": [
            {"component": "Base", "transform": cm(&Transform::IDENTITY), "isGrounded": true,
             "_f3d": {"object_id": 100, "component_object": 10}, "children": []},
            {"component": "Arm", "transform": cm(&Transform::IDENTITY),
             "_f3d": {"object_id": 200, "component_object": 20}, "children": []},
            {"component": "Nut", "transform": cm(&Transform::IDENTITY),
             "_f3d": {"object_id": 300, "component_object": 30, "placements": [
                 {"index": 1, "object_id": 1, "transform": cm(&off)},
                 {"index": 2, "object_id": 2, "transform": cm(&Transform::IDENTITY)}]},
             "children": []}],
        "timeline": {"items": [first, position, second]}
    });
    let dump = Dump::from_json(&v.to_string()).expect("a dump");
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let r = &report.relationships;
    assert_eq!((r.sets, r.translated), (2, 2), "{}", report.text());
    let note = report.items[2].note.clone().unwrap_or_default();
    assert!(!note.contains("it moves"), "{note}");
    // Arm stays; Nut is on Arm's face, where the file places it.
    let a = doc.assembly();
    for (name, want) in [("Arm:1", [0.0; 3]), ("Nut:1", [0.0; 3])] {
        let o = a
            .occurrences
            .iter()
            .find(|o| a.occurrence_name(o.uid) == name)
            .map(|o| o.uid)
            .expect(name);
        let p = doc.placement(o).unwrap();
        let d = (0..3).fold(0.0_f64, |m, i| m.max((p.translation[i] - want[i]).abs()));
        assert!(d < 1e-6, "{name}: {:?}", p.translation);
        assert!(
            (p.linear[2][2] - 1.0).abs() < 1e-9,
            "{name}: {:?}",
            p.linear
        );
    }
}

/// Two axes made concentric whose file placements keep them 20 mm apart
/// (mitcad#4006: a nut housing's hole 20.13 mm from the rod it was made
/// concentric with, where the file places them): the row does not hold
/// there and is left out instead of pulling Arm over; the same axes
/// together come in.
#[test]
fn axes_apart_where_the_file_places_them_are_left_out() {
    let axis = |x: f64| Transform::translation([x, 0.0, 0.0]);
    for (apart, holds) in [(20.0, false), (0.0, true)] {
        let sides = (occurrence(json!([200])), occurrence(json!([100])));
        let (item, params) = relationship(
            0,
            sides,
            [axis(apart), Transform::IDENTITY],
            ["axis", "axis"],
            0.0,
        );
        let dump = assembly(&Transform::IDENTITY, vec![item], params);
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let note = report.items[0].note.clone().unwrap_or_default();
        if holds {
            assert_eq!(report.relationships.translated, 1, "{}", report.text());
        } else {
            assert_eq!(report.relationships.translated, 0, "{}", report.text());
            assert_eq!(report.items[0].outcome, Outcome::Skipped);
            assert!(
                note.contains("the axes are 20.000000 mm apart there"),
                "{note}"
            );
        }
        assert!(arm_moved(&doc) < 1e-9, "{}", arm_moved(&doc));
    }
}

/// mitcad#4025: a relationship moved an occurrence and the file keeps no
/// placement of that move (the reported frame assembly's magazine, moved
/// back 231 mm along a profile; its next placement is a captured
/// position's). Where the file last placed it before the item the row does
/// not hold (Arm 7 mm up, the file's offset 2 mm); where the file next
/// records it, it does: the row comes in, measured there, and Arm ends
/// where the file places it.
#[test]
fn a_row_is_measured_where_the_file_next_records_an_occurrence_it_keeps_no_move_for() {
    let up = |mm: f64| Transform::translation([0.0, 0.0, mm]);
    let position = |index: i64, name: &str, mm: f64| {
        json!({"index": index, "name": name, "objectType": "Snapshot",
            "_f3d": {"component": 3},
            "detail": {"positions": [{"occurrence": occurrence(json!([200])),
                                      "transform": cm(&up(mm))}]}})
    };
    let sides = (occurrence(json!([200])), occurrence(json!([100])));
    let (item, params) = relationship(1, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    let items = vec![
        position(0, "Position1", 7.0),
        item,
        position(2, "Position2", 2.0),
    ];
    let dump = assembly(&up(2.0), items, params);
    // Arm's placements: the captured positions' only, none for the
    // relationship's move.
    let mut value = serde_json::to_value(&dump).unwrap();
    value["occurrences"][1]["_f3d"]["placements"] = json!([
        {"index": 0, "object_id": 1, "transform": cm(&up(7.0))},
        {"index": 2, "object_id": 2, "transform": cm(&up(2.0))}]);
    let dump = Dump::from_json(&value.to_string()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let text = report.text();
    let r = &report.relationships;
    assert_eq!((r.sets, r.translated), (1, 1), "{text}");
    let item = &report.items[1];
    assert_eq!(item.name, "GeometricRelationship1", "{text}");
    let note = item.note.clone().unwrap_or_default();
    assert!(!note.contains("does not hold"), "{note}\n{text}");
    let uid: FeatureUid = item.features[0].parse().unwrap();
    let FeatureDef::ConstraintSet(set) = &doc.feature(uid).unwrap().def else {
        panic!("a constraint set");
    };
    assert_eq!(set.rows[0].kind, ConstraintType::Align);
    assert!(!set.rows[0].flip);
    assert_eq!(doc.parameters().name(set.rows[0].offset.unwrap()), "d20");
    assert!(arm_moved(&doc) < 1e-6, "{}\n{text}", arm_moved(&doc));
}

/// mitcad#4040: an occurrence no captured position places before the item
/// starts the replay at its end placement, which a later captured position
/// gives it (the reported frame assembly's nut housing, 7.64 mm along a
/// profile and 25 mm higher than the file has it at the relationship that
/// places it). The file has it 2 mm above Base after the item, where the
/// row holds; at its end placement it is 5 mm along x and 9 mm up, and the
/// set's solve, from there, would leave it 5 mm along x, a direction the
/// row leaves free: the set was left out. Arm starts where the file has it
/// after the item, the set comes in without moving it, and the captured
/// position still puts it where it ends. That is also where the item moves
/// Arm itself (inserted 20 mm along x and 6 mm up, put in place by the
/// relationship): a solve from the insert placement would leave it 20 mm
/// along x. Without the later captured position Arm stays at its end
/// placement all through. (A later item moves Arm 5 mm along x before the
/// captured position, as the housing's next relationship does: the next
/// placement the file records after the item is not the captured
/// position's.)
#[test]
fn an_occurrence_starts_where_the_file_has_it_at_the_item_that_places_it() {
    let at = |x: f64, z: f64| Transform::translation([x, 0.0, z]);
    let end = at(5.0, 9.0);
    let inserted = at(-20.0, 6.0);
    for (moved_by_item, captured_later) in [(false, true), (true, true), (false, false)] {
        let sides = (occurrence(json!([200])), occurrence(json!([100])));
        let (item, params) = relationship(1, sides, bottom_and_top(), ["plane", "plane"], 0.2);
        let mut items = vec![item];
        if captured_later {
            items.push(
                json!({"index": 3, "name": "Position1", "objectType": "Snapshot",
                "_f3d": {"component": 3},
                "detail": {"positions": [{"occurrence": occurrence(json!([200])),
                                          "transform": cm(&end)}]}}),
            );
        }
        let dump = assembly(&end, items, params);
        // Arm's placements: its insert's (2 mm up, where the row holds;
        // else away from Base, and the relationship's move to 2 mm up), a
        // later item's move 5 mm along x (the nut housing's next
        // relationship), then its end placement.
        let mut value = serde_json::to_value(&dump).unwrap();
        let later = json!([
            {"index": 2, "object_id": 4, "transform": cm(&at(5.0, 2.0))},
            {"index": 3, "object_id": 2, "transform": cm(&end)}]);
        let mut steps = if moved_by_item {
            json!([
                {"index": 0, "object_id": 1, "transform": cm(&inserted)},
                {"index": 1, "object_id": 3, "transform": cm(&at(0.0, 2.0))}])
        } else {
            json!([{"index": 0, "object_id": 1, "transform": cm(&at(0.0, 2.0))}])
        };
        steps
            .as_array_mut()
            .unwrap()
            .extend(later.as_array().unwrap().iter().cloned());
        value["occurrences"][1]["_f3d"]["placements"] = steps;
        let dump = Dump::from_json(&value.to_string()).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let text = report.text();
        let item = report
            .items
            .iter()
            .find(|i| i.name == "GeometricRelationship1")
            .expect("the relationship's entry");
        let note = item.note.clone().unwrap_or_default();
        let a = doc.assembly();
        let arm = a
            .occurrences
            .iter()
            .find(|o| a.occurrence_name(o.uid) == "Arm:1")
            .map(|o| o.uid)
            .expect("Arm:1");
        let p = doc.placement(arm).unwrap();
        // Arm ends where the file places it at its end either way.
        let off = (0..3).fold(0.0_f64, |m, i| {
            m.max((p.translation[i] - end.translation[i]).abs())
        });
        assert!(
            off < 1e-6,
            "{moved_by_item} {captured_later}: {:?}\n{text}",
            p.translation
        );
        if captured_later {
            assert_eq!(report.relationships.translated, 1, "{text}");
            assert!(!note.contains("it moves"), "{note}\n{text}");
            let uid: FeatureUid = item.features[0].parse().unwrap();
            let FeatureDef::ConstraintSet(set) = &doc.feature(uid).unwrap().def else {
                panic!("a constraint set");
            };
            assert_eq!(set.rows[0].kind, ConstraintType::Align);
            assert!(!set.rows[0].flip);
            assert_eq!(doc.parameters().name(set.rows[0].offset.unwrap()), "d20");
            // It starts where the file has it after the item.
            let own = a.occurrence(arm).unwrap().transform;
            let start = at(0.0, 2.0);
            let moved = (0..3).fold(0.0_f64, |m, i| {
                m.max((own.translation[i] - start.translation[i]).abs())
            });
            assert!(moved < 1e-9, "{:?}\n{text}", own.translation);
        } else {
            // Its end placement is its own: the set's solve from there
            // moves it along x, and the set is left out.
            assert_eq!(report.relationships.translated, 0, "{text}");
            assert!(note.contains("it moves"), "{note}\n{text}");
        }
    }
}

/// mitcad#4040: a relationship moves an occurrence the file records no
/// placement for at the item, and the next placement the file records is
/// a captured position's that moves it further (the reported frame
/// assembly's magazine: moved 231.36 mm back along a profile, then lifted
/// 56.34 mm by the captured position). A captured position before the item
/// has Arm 7 mm up; the row (2 mm) holds where the next one puts it, 3 mm
/// along x and 2 mm up. The set's solve takes Arm down to 2 mm and leaves
/// it where it was along x, which is neither where the file has it before
/// the item nor where it next records it: the set comes in, its row holds,
/// and the captured position puts Arm where the file has it. Where the
/// file's next placement is no captured position's, the set is left out.
#[test]
fn a_set_moving_an_occurrence_the_file_next_places_by_a_captured_position_comes_in() {
    let at = |x: f64, z: f64| Transform::translation([x, 0.0, z]);
    let position = |index: i64, name: &str, t: &Transform| {
        json!({"index": index, "name": name, "objectType": "Snapshot",
            "_f3d": {"component": 3},
            "detail": {"positions": [{"occurrence": occurrence(json!([200])),
                                      "transform": cm(t)}]}})
    };
    let end = at(3.0, 2.0);
    for captured_next in [true, false] {
        let sides = (occurrence(json!([200])), occurrence(json!([100])));
        let (item, params) = relationship(1, sides, bottom_and_top(), ["plane", "plane"], 0.2);
        let mut items = vec![position(0, "Position1", &at(0.0, 7.0)), item];
        if captured_next {
            items.push(position(2, "Position2", &end));
        }
        let dump = assembly(&end, items, params);
        // Arm's placements: the first captured position's, none for the
        // relationship's move, then where the file next has it.
        let mut value = serde_json::to_value(&dump).unwrap();
        value["occurrences"][1]["_f3d"]["placements"] = json!([
            {"index": 0, "object_id": 1, "transform": cm(&at(0.0, 7.0))},
            {"index": 2, "object_id": 2, "transform": cm(&end)}]);
        let dump = Dump::from_json(&value.to_string()).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let text = report.text();
        let item = report
            .items
            .iter()
            .find(|i| i.name == "GeometricRelationship1")
            .expect("the relationship's entry");
        let note = item.note.clone().unwrap_or_default();
        if !captured_next {
            assert_eq!(report.relationships.translated, 0, "{text}");
            assert!(note.contains("it moves"), "{note}\n{text}");
            continue;
        }
        assert_eq!(report.relationships.translated, 1, "{text}");
        assert!(!note.contains("it moves"), "{note}\n{text}");
        let uid: FeatureUid = item.features[0].parse().unwrap();
        let FeatureDef::ConstraintSet(set) = &doc.feature(uid).unwrap().def else {
            panic!("a constraint set");
        };
        assert_eq!(set.rows[0].kind, ConstraintType::Align);
        assert!(!set.rows[0].flip);
        assert_eq!(doc.parameters().name(set.rows[0].offset.unwrap()), "d20");
        // Arm ends where the captured position after the item puts it.
        let a = doc.assembly();
        let arm = a
            .occurrences
            .iter()
            .find(|o| a.occurrence_name(o.uid) == "Arm:1")
            .map(|o| o.uid)
            .expect("Arm:1");
        let p = doc.placement(arm).unwrap();
        let off = (0..3).fold(0.0_f64, |m, i| {
            m.max((p.translation[i] - end.translation[i]).abs())
        });
        assert!(off < 1e-6, "{:?}\n{text}", p.translation);
    }
}

/// mitcad#4159: a relationship slides a part inside a component of another
/// document whose document is not linked, and that component keeps its
/// place (the reported frame assembly's T-nut inside its belt idler
/// sub-assembly, 76.15 mm). The placement the file keeps with the part's
/// face is where the part was picked, before the item: there the row does
/// not hold (offset 6 mm, the file's 2 mm). The first later captured
/// position that lists the part has it where the item left it: the row is
/// measured there, holds, and comes in on fixed geometry of the
/// component's occurrence at that place; nothing moves. Without that
/// captured position the row is left out as before.
#[test]
fn a_side_inside_another_document_the_item_moves_is_where_the_file_next_records_it() {
    // Occurrence 900 at z = 1 mm; inside it, the part picked 5 mm along x
    // and 5 mm up (its bottom, z = 0 facing down, at z = 6 in the root),
    // then moved down to z = 1 in 900 (its bottom 2 mm above Base's top).
    let outer = Transform::translation([0.0, 0.0, 1.0]);
    let picked = outer.after(&Transform::translation([5.0, 0.0, 5.0]));
    let moved = outer.after(&Transform::translation([5.0, 0.0, 1.0]));
    let inner = |path: Value| {
        json!({"kind": "occurrence", "_f3d": {"path": path, "context_component": 3,
               "path_guids": ["00000000-0000-0000-0000-000000000900",
                              "00000000-0000-0000-0000-000000000901"],
               "unknown_levels": [1]}})
    };
    let sides = (inner(json!([900, null])), occurrence(json!([100])));
    let (mut item, params) = relationship(0, sides, bottom_and_top(), ["plane", "plane"], 0.2);
    item["detail"]["rows"][0]["entitiesOne"] =
        json!([{"kind": "face", "objectType": "BRepFace", "_f3d": {"context": cm(&picked)}}]);
    let position = json!({"index": 1, "name": "Position1", "objectType": "Snapshot",
        "_f3d": {"component": 3},
        "detail": {"positions": [{"occurrence": inner(json!([900, null])),
                                  "transform": cm(&moved)}]}});
    for captured_next in [true, false] {
        let mut items = vec![item.clone()];
        if captured_next {
            items.push(position.clone());
        }
        let dump = assembly(&outer, items, params.clone());
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let text = report.text();
        let r = &report.relationships;
        let note = report.items[0].note.clone().unwrap_or_default();
        if !captured_next {
            assert_eq!(r.translated, 0, "{text}");
            assert!(
                note.contains("does not hold where the file places the occurrences"),
                "{note}\n{text}"
            );
            continue;
        }
        assert_eq!(
            (r.sets, r.translated, r.fixed_sides, r.inserted_sides),
            (1, 1, 1, 1),
            "{text}"
        );
        assert!(!note.contains("does not hold"), "{note}\n{text}");
        let rows = set_of(&doc, &report);
        let row = &rows[0];
        // Side one (inside 900) is b, on 900's occurrence, its plane where
        // the captured position has the part's bottom in 900's component.
        let a = doc.assembly();
        let o900 = a
            .occurrences
            .iter()
            .find(|o| o.uid != row.a.occurrence.0[0] && a.occurrence_name(o.uid) != "Arm:1")
            .map(|o| o.uid)
            .expect("the occurrence of the other document");
        assert_eq!(row.b.occurrence.0, vec![o900]);
        let GeomRef::FixedPlane { origin, normal, .. } = &row.b.geometry else {
            panic!("a fixed plane: {:?}", row.b.geometry);
        };
        assert!(
            (origin[0] - 5.0).abs() < 1e-9
                && origin[1].abs() < 1e-9
                && (origin[2] - 1.0).abs() < 1e-9,
            "{origin:?}"
        );
        assert!((normal[2] + 1.0).abs() < 1e-9, "{normal:?}");
        assert_eq!(doc.parameters().name(row.offset.unwrap()), "d20");
        // The occurrence of the other document stays where the file has it.
        let p = doc.placement(o900).unwrap();
        assert!((p.translation[2] - 1.0).abs() < 1e-9, "{:?}", p.translation);
        assert!(arm_moved(&doc) < 1e-9);
    }
}

/// mitcad#4233: an earlier relationship the replay leaves out (its rows
/// not decoded here; in the reported room assembly a tangent that later
/// captured positions move the occurrence off) moved Arm in the file: a
/// captured position has it 7 mm up, the file has it 30 mm along x, turned
/// about z and 2 mm up after that relationship and after the next one,
/// whose row (2 mm) holds there. The replay still has Arm where the
/// captured position put it, and the set's solve takes it down to 2 mm
/// there: near neither where it was nor where the file places it after the
/// item or at its end. The row holds where the file places Arm after the
/// item and at its end, and the next item that places Arm is a captured
/// position: the set comes in, and the captured position puts Arm where the
/// file has it. Where the row does not hold at the end (the captured
/// position lifts Arm 3 mm off), the set is left out as before.
#[test]
fn a_set_holding_where_the_file_places_an_occurrence_comes_in_from_where_an_earlier_one_left_it() {
    let turned = |x: f64, z: f64, angle: f64| {
        Transform::translation([x, 0.0, z])
            .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], angle).expect("unit axis"))
    };
    let position = |index: i64, name: &str, t: &Transform| {
        json!({"index": index, "name": name, "objectType": "Snapshot",
            "_f3d": {"component": 3},
            "detail": {"positions": [{"occurrence": occurrence(json!([200])),
                                      "transform": cm(t)}]}})
    };
    let first = turned(0.0, 7.0, 0.0);
    let after = turned(30.0, 2.0, 0.0685);
    for holds_at_end in [true, false] {
        let end = turned(40.0, if holds_at_end { 2.0 } else { 5.0 }, 0.1);
        // The earlier relationship, left out by the replay.
        let earlier = json!({"index": 1, "name": "GeometricRelationship0",
            "objectType": "GeometricRelationship", "detail": {"rows": []},
            "_f3d": {"component": 3}});
        let sides = (occurrence(json!([200])), occurrence(json!([100])));
        let (item, params) = relationship(2, sides, bottom_and_top(), ["plane", "plane"], 0.2);
        let items = vec![
            position(0, "Position1", &first),
            earlier,
            item,
            position(3, "Position2", &end),
        ];
        let dump = assembly(&end, items, params);
        // Arm's placements: the first captured position's, the earlier
        // relationship's move, the same after the item, then the second
        // captured position's.
        let mut value = serde_json::to_value(&dump).unwrap();
        value["occurrences"][1]["_f3d"]["placements"] = json!([
            {"index": 0, "object_id": 1, "transform": cm(&first)},
            {"index": 1, "object_id": 2, "transform": cm(&after)},
            {"index": 2, "object_id": 3, "transform": cm(&after)},
            {"index": 3, "object_id": 4, "transform": cm(&end)}]);
        let dump = Dump::from_json(&value.to_string()).unwrap();
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let text = report.text();
        let item = report
            .items
            .iter()
            .find(|i| i.name == "GeometricRelationship1")
            .expect("the relationship's entry");
        let note = item.note.clone().unwrap_or_default();
        if !holds_at_end {
            assert_eq!(report.relationships.translated, 0, "{text}");
            assert!(note.contains("it moves"), "{note}\n{text}");
            continue;
        }
        assert_eq!(report.relationships.translated, 1, "{text}");
        assert!(!note.contains("it moves"), "{note}\n{text}");
        let uid: FeatureUid = item.features[0].parse().unwrap();
        let FeatureDef::ConstraintSet(set) = &doc.feature(uid).unwrap().def else {
            panic!("a constraint set");
        };
        assert_eq!(set.rows.len(), 1);
        assert_eq!(set.rows[0].kind, ConstraintType::Align);
        assert!(!set.rows[0].flip);
        assert_eq!(doc.parameters().name(set.rows[0].offset.unwrap()), "d20");
        // Arm ends where the captured position after the item puts it.
        let a = doc.assembly();
        let arm = a
            .occurrences
            .iter()
            .find(|o| a.occurrence_name(o.uid) == "Arm:1")
            .map(|o| o.uid)
            .expect("Arm:1");
        let p = doc.placement(arm).unwrap();
        let off = (0..3).fold(0.0_f64, |m, i| {
            m.max((p.translation[i] - end.translation[i]).abs())
        });
        assert!(off < 1e-6, "{:?}\n{text}", p.translation);
        let turn = (0..3).fold(0.0_f64, |m, i| {
            (0..3).fold(m, |m, j| m.max((p.linear[i][j] - end.linear[i][j]).abs()))
        });
        assert!(turn < 1e-9, "{:?}\n{text}", p.linear);
    }
}
