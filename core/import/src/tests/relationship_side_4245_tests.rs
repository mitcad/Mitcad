// SPDX-License-Identifier: MIT
//! A relationship set between two free occurrences moves the one the file
//! moves (mitcad#4245), on a synthetic dump with the mock kernel (its
//! components have no faces: sides go on fixed geometry with the file's
//! frames). Nothing is grounded, as in the reported end cap assembly: Cap
//! (component object 10, occurrence 100) and Relief (20, 200) stay at the
//! origin; Holder (30, 300) is placed by a captured position and then by
//! two relationships with Cap.

use mitcad_model::features::ConstraintType;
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

fn occurrence(object: i64) -> Value {
    json!({"kind": "occurrence", "_f3d": {"path": [object], "context_component": 3}})
}

/// A relationship item at `index` named `GeometricRelationship<n>`, its
/// one align row's side one on occurrence `one` with frame `frames.0`,
/// side two on `two` with `frames.1` (each in its own component), and its
/// offset parameter `d<20 + n>` (0 mm).
fn relationship(
    index: i64,
    n: i64,
    (one, two): (i64, i64),
    frames: (Transform, Transform),
    geometry: [&str; 2],
) -> (Value, Value) {
    let name = format!("GeometricRelationship{n}");
    let param = format!("d{}", 20 + n);
    let offset = json!({"kind": "parameter", "name": param, "expression": "0 mm",
        "value": 0.0, "unit": "mm"});
    let row = json!({"type": "align", "geometry": geometry, "sense": "opposed",
        "occurrenceOne": occurrence(one), "occurrenceTwo": occurrence(two),
        "offset": offset,
        "_f3d": {"type_code": 5, "frames": [cm(&frames.0), cm(&frames.1)]}});
    let item = json!({"index": index, "name": name, "objectType": "GeometricRelationship",
        "detail": {"rows": [row]}, "_f3d": {"component": 3}});
    let model = json!({"name": param, "role": "Offset", "expression": "0 mm", "value": 0.0,
        "unit": "mm", "createdBy": {"kind": "feature", "objectType": "GeometricRelationship",
        "name": name, "timeline_index": index}});
    (item, model)
}

fn uid_of(doc: &Document<MockKernel>, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == name)
        .map(|o| o.uid)
        .expect(name)
}

/// How far a placement is from another: the distance of the translations
/// (mm) and the largest difference of the rotations' entries.
fn apart(p: &Transform, q: &Transform) -> (f64, f64) {
    let length = (0..3)
        .map(|i| (p.translation[i] - q.translation[i]).powi(2))
        .sum::<f64>()
        .sqrt();
    let turn = (0..3).fold(0.0_f64, |m, i| {
        (0..3).fold(m, |m, j| m.max((p.linear[i][j] - q.linear[i][j]).abs()))
    });
    (length, turn)
}

/// The reported case (mitcad#4245; items #95 and #96 of an end cap
/// assembly's three versions): Holder's bottom on Relief's top, Relief's
/// bottom on Cap's top and its axis on Cap's centre axis (relationships 1
/// to 3, holding where the file places the occurrences); a captured
/// position puts Holder 3 mm off Cap's second axis; relationship 4 makes
/// Holder's axis (side one) concentric with that axis (side two, the
/// row's `a`): the file moves Holder onto it and keeps Cap and Relief in
/// place. Relationship 5 then puts Holder's side face on a plane of Cap:
/// the file turns Holder a quarter turn about the axis.
///
/// Before, the set's solve kept Holder (related first) where it was and
/// moved Cap off its two relationships with Relief, then moved all three
/// part of the way: near none of the poses the import accepts, both
/// relationships were left out ("it moves Cap:1 by ..."). Now each comes
/// in, Cap and Relief stay at the origin and Holder ends where the file
/// places it after each item.
#[test]
fn a_set_moves_the_occurrence_the_file_moves_not_the_one_it_keeps_in_place() {
    let frame = mitcad_model::joints::frame;
    let down = Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], PI).expect("unit axis");
    let quarter = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], PI / 2.0).expect("unit axis");
    let up = Transform::IDENTITY;
    // Holder: where the captured position puts it, where relationship 4
    // and relationship 5 leave it in the file (its end placement).
    let captured = Transform::translation([0.5, -3.0, 2.0]);
    let on_axis = Transform::translation([0.0, -6.0, 2.0]);
    let turned = on_axis.after(&quarter);
    let (cap, relief, holder) = (100, 200, 300);
    let rows = [
        // Holder's bottom on Relief's top.
        (
            0,
            1,
            (holder, relief),
            (down, Transform::translation([0.0, 0.0, 2.0])),
            ["plane", "plane"],
        ),
        // Relief's bottom on Cap's top.
        (1, 2, (relief, cap), (down, up), ["plane", "plane"]),
        // Relief's axis on Cap's centre axis.
        (2, 3, (relief, cap), (up, up), ["axis", "axis"]),
        // Holder's axis concentric with Cap's second axis.
        (
            4,
            4,
            (holder, cap),
            (up, Transform::translation([0.0, -6.0, 0.0])),
            ["axis", "axis"],
        ),
        // Holder's side face (through its axis, facing -x) on Cap's plane
        // y = -6 (facing +y).
        (
            5,
            5,
            (holder, cap),
            (
                frame([0.0; 3], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
                frame([2.0, -6.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ),
            ["plane", "plane"],
        ),
    ];
    let mut items = Vec::new();
    let mut params = Vec::new();
    for (index, n, sides, frames, geometry) in rows {
        let (item, param) = relationship(index, n, sides, frames, geometry);
        items.push(item);
        params.push(param);
    }
    items.insert(
        3,
        json!({"index": 3, "name": "Position1", "objectType": "Snapshot",
            "_f3d": {"component": 3},
            "detail": {"positions": [{"occurrence": occurrence(holder),
                                      "transform": cm(&captured)}]}}),
    );
    let at_origin = cm(&Transform::IDENTITY);
    let v = json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "end-cap.f3d"},
        "document": {"root_component": "Assembly"},
        "parameters": {"user": [], "model": params},
        "components": [
            {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
            {"name": "Cap", "_f3d": {"object_id": 10}},
            {"name": "Relief", "_f3d": {"object_id": 20}},
            {"name": "Holder", "_f3d": {"object_id": 30}}],
        "occurrences": [
            {"component": "Cap", "transform": at_origin,
             "_f3d": {"object_id": cap, "component_object": 10}, "children": []},
            {"component": "Relief", "transform": at_origin,
             "_f3d": {"object_id": relief, "component_object": 20}, "children": []},
            {"component": "Holder", "transform": cm(&turned),
             "_f3d": {"object_id": holder, "component_object": 30, "placements": [
                 {"index": 3, "object_id": 1, "transform": cm(&captured)},
                 {"index": 4, "object_id": 2, "transform": cm(&on_axis)},
                 {"index": 5, "object_id": 3, "transform": cm(&turned)}]},
             "children": []}],
        "timeline": {"items": items}
    });
    let dump = Dump::from_json(&v.to_string()).expect("a dump");
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let text = report.text();
    let r = &report.relationships;
    assert_eq!((r.sets, r.translated), (5, 5), "{text}");
    for n in 4..=5 {
        let name = format!("GeometricRelationship{n}");
        let item = report
            .items
            .iter()
            .find(|i| i.name == name)
            .expect("the relationship's entry");
        let note = item.note.clone().unwrap_or_default();
        assert!(!note.contains("it moves"), "{name}: {note}\n{text}");
        assert_ne!(item.outcome, Outcome::Skipped, "{name}\n{text}");
        let uid: FeatureUid = item.features[0].parse().unwrap();
        let FeatureDef::ConstraintSet(set) = &doc.feature(uid).unwrap().def else {
            panic!("a constraint set");
        };
        assert_eq!(set.rows.len(), 1, "{name}");
        assert_eq!(set.rows[0].kind, ConstraintType::Align, "{name}");
    }
    // Cap and Relief stay where the file keeps them; Holder ends where the
    // file places it after relationship 5.
    for (name, want, length, turn) in [
        ("Cap:1", Transform::IDENTITY, 1e-4, 1e-6),
        ("Relief:1", Transform::IDENTITY, 1e-4, 1e-6),
        ("Holder:1", turned, 1e-4, 1e-6),
    ] {
        let p = doc.placement(uid_of(&doc, name)).unwrap();
        let (l, t) = apart(&p, &want);
        assert!(l < length && t < turn, "{name}: {p:?}\n{text}");
    }
}
