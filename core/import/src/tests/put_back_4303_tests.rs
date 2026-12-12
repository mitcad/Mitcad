// SPDX-License-Identifier: MIT
//! A relationship at which the file puts occurrences back where it had
//! them before a captured position (mitcad#4303), on a synthetic dump with
//! the mock kernel (its components have no faces: sides go on fixed
//! geometry with the file's frames). Base (component object 10,
//! occurrence 100) is grounded at the origin; Arm (20, 200) sits on it;
//! Nut (30, 300) goes on Arm's axis.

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

/// The largest difference of two placements' translations (mm) and of
/// their rotations' entries.
fn off(p: &Transform, q: &Transform) -> f64 {
    (0..3).fold(0.0_f64, |m, i| {
        (0..3).fold(
            m.max((p.translation[i] - q.translation[i]).abs()),
            |m, j| m.max((p.linear[i][j] - q.linear[i][j]).abs()),
        )
    })
}

/// The reported case (mitcad#4303; items 37 to 40 of a frame assembly of
/// the backup corpus): Arm's bottom on Base's top (relationship 1, which
/// leaves x free); a captured position slides Arm 20 mm along x and turns
/// it a quarter about its axis, as the file's slides two bearing housings
/// and the threaded rods in them and turns the rods;
/// relationship 2 puts Nut's axis on Arm's axis (the file's mirrored
/// bearing on a moved rod), and the file's solve also slides Nut 3 mm
/// down the axis, a direction the row leaves free; relationship 3, Nut's
/// bottom on Base's top, names Arm nowhere, and the file has Arm and Nut
/// back where they were before the captured position after it (Arm still
/// turned), where they end.
///
/// Before, relationship 2's solve put Nut on Arm's moved axis, 20 mm from
/// where it ends and 3 mm from where the file has it after the item: left
/// out ("it moves Nut:1 by ..."); and nothing put Arm back, which ended
/// 20 mm from where the file has it. Now relationship 2 comes in (its row
/// holds where the file places the occurrences after it and at its end,
/// and the next item that places Nut puts it back), relationship 3 comes
/// in with a captured position that puts Arm and Nut back where the file
/// has them after it, and both end there. Where the file keeps them where
/// the captured position and relationship 2 left them, nothing is put
/// back.
#[test]
fn a_relationship_puts_back_what_the_file_puts_back_before_a_captured_position() {
    let down = Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], PI).expect("unit axis");
    let up = Transform::IDENTITY;
    let at = |x: f64, z: f64| Transform::translation([x, 0.0, z]);
    // The captured position also turns Arm a quarter about its own axis
    // (z), which the rows leave free, as the file's turns the rods; the
    // file keeps that turn where it puts Arm back.
    let quarter = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], PI / 2.0).expect("unit axis");
    let moved = at(20.0, 0.0).after(&quarter);
    let turned = quarter;
    let (base, arm, nut) = (100, 200, 300);
    for put_back in [true, false] {
        let slid = if put_back {
            at(20.0, -3.0)
        } else {
            at(20.0, 0.0)
        };
        let rows = [
            // Arm's bottom on Base's top.
            (0, 1, (arm, base), (down, up), ["plane", "plane"]),
            // Nut's axis on Arm's axis.
            (2, 2, (nut, arm), (up, up), ["axis", "axis"]),
            // Nut's bottom on Base's top.
            (3, 3, (nut, base), (down, up), ["plane", "plane"]),
        ];
        let mut items = Vec::new();
        let mut params = Vec::new();
        for (index, n, sides, frames, geometry) in rows {
            let (item, param) = relationship(index, n, sides, frames, geometry);
            items.push(item);
            params.push(param);
        }
        items.insert(
            1,
            json!({"index": 1, "name": "Position1", "objectType": "Snapshot",
                "_f3d": {"component": 3},
                "detail": {"positions": [{"occurrence": occurrence(arm),
                                          "transform": cm(&moved)}]}}),
        );
        // The placements the file records: Arm's at the origin, the
        // captured position's, and back at the origin after relationship 3
        // (still turned); Nut's at the origin, on Arm's moved axis after
        // relationship 2, and back after relationship 3.
        let mut arm_steps = vec![
            json!({"index": 0, "object_id": 1, "transform": cm(&up)}),
            json!({"index": 1, "object_id": 2, "transform": cm(&moved)}),
        ];
        let mut nut_steps = vec![
            json!({"index": 0, "object_id": 4, "transform": cm(&up)}),
            json!({"index": 2, "object_id": 5, "transform": cm(&slid)}),
        ];
        if put_back {
            arm_steps.push(json!({"index": 3, "object_id": 3, "transform": cm(&turned)}));
            nut_steps.push(json!({"index": 3, "object_id": 6, "transform": cm(&up)}));
        }
        let (arm_end, nut_end) = if put_back {
            (turned, up)
        } else {
            (moved, slid)
        };
        let v = json!({
            "schema": "mitcad-f3d-dump", "schema_version": 2,
            "source": {"mode": "f3d_stream", "file": "put-back.f3d"},
            "document": {"root_component": "Assembly"},
            "parameters": {"user": [], "model": params},
            "components": [
                {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
                {"name": "Base", "_f3d": {"object_id": 10}},
                {"name": "Arm", "_f3d": {"object_id": 20}},
                {"name": "Nut", "_f3d": {"object_id": 30}}],
            "occurrences": [
                {"component": "Base", "transform": cm(&up), "isGrounded": true,
                 "_f3d": {"object_id": base, "component_object": 10}, "children": []},
                {"component": "Arm", "transform": cm(&arm_end),
                 "_f3d": {"object_id": arm, "component_object": 20,
                          "placements": arm_steps}, "children": []},
                {"component": "Nut", "transform": cm(&nut_end),
                 "_f3d": {"object_id": nut, "component_object": 30,
                          "placements": nut_steps}, "children": []}],
            "timeline": {"items": items}
        });
        let dump = Dump::from_json(&v.to_string()).expect("a dump");
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let text = report.text();
        let r = &report.relationships;
        assert_eq!((r.sets, r.translated), (3, 3), "{put_back}\n{text}");
        let entry = |name: &str| {
            report
                .items
                .iter()
                .find(|i| i.name == name)
                .unwrap_or_else(|| panic!("{name}\n{text}"))
        };
        let second = entry("GeometricRelationship2");
        let note = second.note.clone().unwrap_or_default();
        assert!(!note.contains("it moves"), "{put_back}: {note}\n{text}");
        assert_ne!(second.outcome, Outcome::Skipped, "{put_back}\n{text}");
        // Relationship 3: its set first, then (where the file puts Arm and
        // Nut back) the captured position.
        let third = entry("GeometricRelationship3");
        let defs: Vec<FeatureDef> = third
            .features
            .iter()
            .map(|u| {
                let uid: FeatureUid = u.parse().unwrap();
                doc.feature(uid).unwrap().def.clone()
            })
            .collect();
        assert!(
            matches!(defs.first(), Some(FeatureDef::ConstraintSet(_))),
            "{put_back}: {defs:?}\n{text}"
        );
        let captured: Vec<&FeatureDef> = defs
            .iter()
            .filter(|d| matches!(d, FeatureDef::CapturePosition(_)))
            .collect();
        let note = third.note.clone().unwrap_or_default();
        if put_back {
            let [FeatureDef::CapturePosition(position)] = captured.as_slice() else {
                panic!("one captured position: {defs:?}\n{text}");
            };
            let mut placed: Vec<OccurrenceUid> =
                position.positions.iter().map(|p| p.occurrence).collect();
            placed.sort();
            let mut wanted = vec![uid_of(&doc, "Arm:1"), uid_of(&doc, "Nut:1")];
            wanted.sort();
            assert_eq!(placed, wanted, "{text}");
            assert!(note.contains("puts 2 occurrences back"), "{note}\n{text}");
        } else {
            assert!(captured.is_empty(), "{defs:?}\n{text}");
            assert!(!note.contains("back where"), "{note}\n{text}");
        }
        // Arm and Nut end where the file has them at its end.
        for (name, end) in [("Arm:1", arm_end), ("Nut:1", nut_end)] {
            let p = doc.placement(uid_of(&doc, name)).unwrap();
            assert!(
                off(&p, &end) < 1e-6,
                "{put_back}: {name} at {:?} {:?}\n{text}",
                p.translation,
                p.linear
            );
        }
    }
}
