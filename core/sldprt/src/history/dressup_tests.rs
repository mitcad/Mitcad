// SPDX-License-Identifier: MIT
//! Tests of the shells, drafts, face references and thin extrusions
//! (mitcad#2930) on streams laid out as the files lay them out and stored
//! faces with ids.

use serde_json::Value;

use super::design::{Kind, Plane, StoredFaces, design_with};
use super::dressup;
use super::faces::{self, FaceKey, StoredFace};
use super::testdata::{Segment, Stream, TOP};

/// The feature id and stamp of the block's extrusion in these tests.
const EXTRUDE: u32 = 30;
const STAMP: u32 = 1_718_509_253;
/// The id `Stream::name` writes after a node's code.
const OWN_ID: i64 = 0x16;

/// A face record: the marker, two zero bytes, then the entries (feature
/// id, stamp, place), the face itself first.
fn record(s: &mut Stream, entries: &[(u32, u32, &[i32])]) {
    s.bytes
        .extend_from_slice(&[0x3a, 0x81, 1, 0, 0, 0, 0, 0, 0, 0]);
    s.bytes
        .extend_from_slice(&u32::try_from(entries.len() + 1).unwrap().to_le_bytes());
    s.bytes
        .extend_from_slice(&[0, 3, 0, 0, 0x6a, 0x0e, 0x07, 0]);
    for _ in 0..2 {
        s.bytes
            .extend_from_slice(&[0x7d, 0xc3, 0x94, 0x25, 0xad, 0x49, 0xb2, 0x54]);
    }
    s.bytes.extend_from_slice(&[0, 0]);
    for (feature, stamp, place) in entries {
        // The class tag: an end face's or a side face's.
        let tag = if place.len() > 1 { 0x3c } else { 0x41 };
        s.bytes
            .extend_from_slice(&[tag, 0x81, 0, 0, 0x3e, 0x81, 0x40, 0x01]);
        s.bytes.extend_from_slice(&feature.to_le_bytes());
        s.bytes.extend_from_slice(&stamp.to_le_bytes());
        for v in *place {
            s.bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    s.bytes.extend_from_slice(&[0; 24]);
}

/// A block 40 × 20 × 100 mm: a rectangle on the top plane extruded 20 mm
/// up (x 0..40, y 0..20, z 0..100 mm).
fn block(newer: bool) -> Stream {
    let mut s = Stream::new(newer);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
        &[
            Segment::Line(0, 3),
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(3, 1),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    s.declare("moExtrusion_c");
    s.name("Boss-Extrude1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.02);
    s
}

fn rectangle(points: [[f64; 3]; 4]) -> Vec<[f64; 3]> {
    points.to_vec()
}

fn face(id: &[i64], origin: [f64; 3], normal: [f64; 3], loops: Vec<Vec<[f64; 3]>>) -> StoredFace {
    StoredFace {
        ids: vec![id.to_vec()],
        plane: Some((origin, normal)),
        cone: None,
        loops,
    }
}

fn items(design: &super::Design) -> Vec<Value> {
    design.dump["timeline"]["items"].as_array().unwrap().clone()
}

fn xyz(v: &Value) -> [f64; 3] {
    [0, 1, 2].map(|i| v[i].as_f64().unwrap())
}

#[test]
fn records_name_faces_by_feature_stamp_and_place() {
    let mut s = Stream::new(true);
    // A side face with its neighbours: delimited by the next entry.
    record(
        &mut s,
        &[
            (EXTRUDE, STAMP, &[2]),
            (EXTRUDE, STAMP, &[0, 0]),
            (EXTRUDE, STAMP, &[3]),
        ],
    );
    // An end face alone: its place runs on to what follows.
    record(&mut s, &[(EXTRUDE, STAMP, &[1, 0])]);
    let keys = faces::faces_named(&s.bytes, 0, s.bytes.len());
    assert_eq!(keys.len(), 2);
    assert_eq!(
        keys[0],
        FaceKey {
            feature: EXTRUDE,
            stamp: STAMP,
            from: Vec::new(),
            tail: vec![2],
            delimited: true
        }
    );
    let stamp = i64::from(STAMP);
    assert!(keys[0].names(&[74, 30, stamp, 0, 2]));
    assert!(!keys[0].names(&[74, 30, stamp, 0, 3]));
    assert!(!keys[0].names(&[40, 30, stamp, 0, 2, 0]));
    assert!(!keys[0].names(&[74, 31, stamp, 0, 2]));
    // A face a later feature made from it is another face.
    assert!(!keys[0].names(&[65, 22, 99, 0, 74, 30, stamp, 0, 2]));
    assert!(!keys[1].delimited);
    assert!(keys[1].names(&[40, 30, stamp, 0, 1, 0]));
    assert!(!keys[1].names(&[40, 30, stamp, 0, 0, 0]));
}

/// A face a later feature (195) made from an earlier one (190's face
/// `23, -1, 0`): the record nests the earlier name after an entry header
/// in the place; the stored name repeats `kind, id, stamp, 0` per level.
#[test]
fn records_name_faces_made_from_others() {
    let mut s = Stream::new(true);
    // The nested header: a class tag and 00 00, the record's second tag
    // (0x813e, as `record` writes it) and its u16.
    let tag = i32::from_le_bytes([0x9b, 0x80, 0, 0]);
    let id_tag = i32::from_le_bytes([0x3e, 0x81, 0x40, 0x01]);
    let earlier = i32::try_from(STAMP - 200).unwrap();
    record(
        &mut s,
        &[
            (195, STAMP, &[tag, id_tag, 190, earlier, 23, -1, 0]),
            (EXTRUDE, STAMP, &[3]),
        ],
    );
    let keys = faces::faces_named(&s.bytes, 0, s.bytes.len());
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].from, [(190, STAMP - 200)]);
    assert_eq!(keys[0].tail, [23, -1, 0]);
    let (stamp, earlier) = (i64::from(STAMP), i64::from(earlier));
    assert!(keys[0].names(&[59, 195, stamp, 0, 83, 190, earlier, 0, 23, -1, 0]));
    assert!(!keys[0].names(&[59, 195, stamp, 0, 83, 190, earlier, 0, 22, -1, 0]));
    assert!(!keys[0].names(&[83, 190, earlier, 0, 23, -1, 0]));
    // A stored face with a later name beside it is found by either.
    let stored = vec![StoredFace {
        ids: vec![
            vec![81, 214, 99, 0, 0, 0, 0],
            vec![59, 195, stamp, 0, 83, 190, earlier, 0, 23, -1, 0],
        ],
        ..StoredFace::default()
    }];
    assert_eq!(faces::named(&keys[0], &stored).len(), 1);
}

#[test]
fn an_inner_point_lies_in_a_rim_not_in_its_opening() {
    // The top of a 40 × 100 mm block shelled 2 mm: a ring.
    let rim = face(
        &[],
        [0.0, 0.02, 0.0],
        [0.0, 1.0, 0.0],
        vec![
            rectangle([
                [0.0, 0.02, 0.0],
                [0.04, 0.02, 0.0],
                [0.04, 0.02, 0.1],
                [0.0, 0.02, 0.1],
            ]),
            rectangle([
                [0.002, 0.02, 0.002],
                [0.002, 0.02, 0.098],
                [0.038, 0.02, 0.098],
                [0.038, 0.02, 0.002],
            ]),
        ],
    );
    let p = faces::inner_point(&rim).unwrap();
    assert!((p[1] - 0.02).abs() < 1e-12);
    let in_opening = p[0] > 0.002 && p[0] < 0.038 && p[2] > 0.002 && p[2] < 0.098;
    let in_outline = (0.0..=0.04).contains(&p[0]) && (0.0..=0.1).contains(&p[2]);
    assert!(in_outline && !in_opening, "{p:?}");
}

/// The block's stored faces after a 2 mm shell inwards that removed its
/// top face: the rim keeps the top face's id, the +x side its own, its
/// inner wall the shell's id before the side's.
fn shelled_faces() -> Vec<StoredFace> {
    let stamp = i64::from(STAMP);
    vec![
        face(
            &[40, 30, stamp, 0, 1, 0],
            [0.0, 0.02, 0.0],
            [0.0, 1.0, 0.0],
            vec![
                rectangle([
                    [0.0, 0.02, 0.0],
                    [0.04, 0.02, 0.0],
                    [0.04, 0.02, 0.1],
                    [0.0, 0.02, 0.1],
                ]),
                rectangle([
                    [0.002, 0.02, 0.002],
                    [0.002, 0.02, 0.098],
                    [0.038, 0.02, 0.098],
                    [0.038, 0.02, 0.002],
                ]),
            ],
        ),
        face(
            &[74, 30, stamp, 0, 2],
            [0.04, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            vec![rectangle([
                [0.04, 0.0, 0.0],
                [0.04, 0.02, 0.0],
                [0.04, 0.02, 0.1],
                [0.04, 0.0, 0.1],
            ])],
        ),
        face(
            &[65, OWN_ID, 99, 0, 74, 30, stamp, 0, 2],
            [0.038, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            vec![rectangle([
                [0.038, 0.002, 0.002],
                [0.038, 0.02, 0.002],
                [0.038, 0.02, 0.098],
                [0.038, 0.002, 0.098],
            ])],
        ),
    ]
}

#[test]
fn a_shell_removes_the_face_its_record_names() {
    for newer in [false, true] {
        let mut s = block(newer);
        s.declare("moShell_c");
        s.name("Shell1", 0x4000_0000);
        record(&mut s, &[(EXTRUDE, STAMP, &[1, 0]), (EXTRUDE, STAMP, &[2])]);
        s.declare("moLengthParameter_c");
        s.dimension("D1", 0.002);
        let stored = StoredFaces {
            faces: shelled_faces(),
            ..StoredFaces::default()
        };
        let design = design_with(&s.bytes, "test", &stored);
        let shell = design.features.iter().find(|f| f.name == "Shell1").unwrap();
        assert_eq!(shell.kind, Kind::Other("shell"));
        assert!(shell.translated, "{:?}", shell.notes);
        assert!(shell.notes.is_empty(), "{:?}", shell.notes);
        assert!(design.replayable());
        let items = items(&design);
        let item = items.iter().find(|i| i["name"] == "Shell1").unwrap();
        assert_eq!(item["objectType"], "ShellFeature");
        let d = &item["detail"];
        assert!((d["insideThickness"]["value"].as_f64().unwrap() - 0.2).abs() < 1e-12);
        assert_eq!(d["isTangentChain"], false);
        let removed = d["inputEntities"].as_array().unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0]["kind"], "face");
        // On the top face, in its rim (cm).
        let p = xyz(&removed[0]["point_on_face"]);
        assert!((p[1] - 2.0).abs() < 1e-9, "{p:?}");
        assert!(
            !(p[0] > 0.2 && p[0] < 3.8 && p[2] > 0.2 && p[2] < 9.8),
            "{p:?}"
        );
    }
}

#[test]
fn a_shell_whose_face_a_later_feature_changed_is_not_translated() {
    let mut s = block(true);
    s.declare("moShell_c");
    s.name("Shell1", 0x4000_0000);
    // The bottom face, which the stored bodies do not keep.
    record(&mut s, &[(EXTRUDE, STAMP, &[0, 0]), (EXTRUDE, STAMP, &[2])]);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.002);
    let stored = StoredFaces {
        faces: shelled_faces(),
        ..StoredFaces::default()
    };
    let design = design_with(&s.bytes, "test", &stored);
    let shell = design.features.iter().find(|f| f.name == "Shell1").unwrap();
    assert!(!shell.translated);
    assert!(
        shell.notes[0].contains("not on the stored bodies"),
        "{:?}",
        shell.notes
    );
    assert!(!design.replayable());
}

/// A draft's neutral plane block: the words, a u32 0 and a u32, the
/// doubles -1, 1, 1, -1, the point and the normal, a scale.
fn neutral_plane(s: &mut Stream, point: [f64; 3], normal: [f64; 3]) {
    s.bytes
        .extend_from_slice(&[0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff]);
    s.bytes.extend_from_slice(&[0, 0, 0, 0, 0x58, 0x1b, 0, 0]);
    for v in [-1.0f64, 1.0, 1.0, -1.0]
        .into_iter()
        .chain(point)
        .chain(normal)
    {
        s.bytes.extend_from_slice(&v.to_le_bytes());
    }
    s.bytes.extend_from_slice(&[0; 48]);
    s.bytes.extend_from_slice(&1.0f64.to_le_bytes());
    s.bytes.extend_from_slice(&[0; 12]);
}

/// The block with a 3° draft of its +x side face about its top face (the
/// plane block's normal +y), and the stored +x face drafted so that it
/// leans towards `+y` (`towards_normal`) or away from it.
fn drafted(newer: bool, towards_normal: bool) -> (Vec<u8>, StoredFaces) {
    let angle = 3f64.to_radians();
    let mut s = block(newer);
    s.declare("moDraft_c");
    s.name("Draft1", 0x4000_0000);
    s.declare("moAngleParameter_c");
    s.dimension("D1", angle);
    // The neutral face's record comes before the plane block.
    record(&mut s, &[(EXTRUDE, STAMP, &[1, 0]), (EXTRUDE, STAMP, &[2])]);
    neutral_plane(&mut s, [0.0, 0.02, 0.0], [0.0, 1.0, 0.0]);
    // The drafted face's record, twice (the files keep two lists).
    for _ in 0..2 {
        record(
            &mut s,
            &[
                (EXTRUDE, STAMP, &[2]),
                (EXTRUDE, STAMP, &[0, 0]),
                (EXTRUDE, STAMP, &[1, 0]),
            ],
        );
    }
    // The +x face turned about its top edge (y = 20 mm): 20 mm lower it
    // lies tan(3°) × 20 mm farther out (leaning towards +y) or in.
    let shift = 0.02 * angle.tan() * if towards_normal { 1.0 } else { -1.0 };
    let sign = if towards_normal { 1.0 } else { -1.0 };
    let stamp = i64::from(STAMP);
    let faces = vec![face(
        &[74, 30, stamp, 0, 2],
        [0.04, 0.02, 0.0],
        [angle.cos(), sign * angle.sin(), 0.0],
        vec![rectangle([
            [0.04 + shift, 0.0, 0.0],
            [0.04, 0.02, 0.0],
            [0.04, 0.02, 0.1],
            [0.04 + shift, 0.0, 0.1],
        ])],
    )];
    (
        s.bytes,
        StoredFaces {
            faces,
            ..StoredFaces::default()
        },
    )
}

#[test]
fn a_draft_turns_the_faces_its_records_name_about_its_plane() {
    for newer in [false, true] {
        for towards in [true, false] {
            let (stream, stored) = drafted(newer, towards);
            let design = design_with(&stream, "test", &stored);
            let draft = design.features.iter().find(|f| f.name == "Draft1").unwrap();
            assert_eq!(draft.kind, Kind::Other("draft"));
            assert!(draft.translated, "{:?}", draft.notes);
            assert!(design.replayable());
            let items = items(&design);
            let item = items.iter().find(|i| i["name"] == "Draft1").unwrap();
            assert_eq!(item["objectType"], "DraftFeature");
            let d = &item["detail"];
            let angle = d["draftDefinition"]["angle"]["value"].as_f64().unwrap();
            assert!((angle - 3f64.to_radians()).abs() < 1e-12);
            // The neutral plane at the top face; the pull direction the way
            // the stored face leans.
            let plane = &d["plane"]["geometry"];
            let o = xyz(&plane["origin"]);
            assert!(o[0].abs() < 1e-12 && (o[1] - 2.0).abs() < 1e-12 && o[2].abs() < 1e-12);
            let pull = xyz(&plane["normal"]);
            assert_eq!(pull, [0.0, if towards { 1.0 } else { -1.0 }, 0.0]);
            // One face (the two lists name it twice), on the +x side as it
            // was before the draft: x = 40 mm.
            let inputs = d["inputFaces"].as_array().unwrap();
            assert_eq!(inputs.len(), 1);
            let p = xyz(&inputs[0]["point_on_face"]);
            assert!((p[0] - 4.0).abs() < 1e-9, "{p:?}");
            assert!(
                p[1] > 0.0 && p[1] < 2.0 && p[2] > 0.0 && p[2] < 10.0,
                "{p:?}"
            );
        }
    }
}

/// A round boss of radius 10 mm (axis +y through x 20, z 50 mm, y 0 to
/// 20 mm) drafted 3° about the block's top: stored as a cone narrowing
/// upwards. Its record names it; a second record names a face of a
/// feature after the draft (what became of it later), which is no input.
#[test]
fn a_draft_turns_a_cylinder_about_its_plane() {
    let angle = 3f64.to_radians();
    let mut s = block(true);
    s.declare("moDraft_c");
    s.name("Draft1", 0x4000_0000);
    s.declare("moAngleParameter_c");
    s.dimension("D1", angle);
    neutral_plane(&mut s, [0.0, 0.02, 0.0], [0.0, 1.0, 0.0]);
    record(&mut s, &[(EXTRUDE, STAMP, &[5]), (EXTRUDE, STAMP, &[1, 0])]);
    // A face of the node after the draft (`Stream::name` gives every node
    // the id 0x16).
    record(&mut s, &[(0x16, 77, &[3]), (EXTRUDE, STAMP, &[1, 0])]);
    s.reference(0x10);
    s.name("Sketch9", 0x4000_0000);
    let stamp = i64::from(STAMP);
    let ring = |y: f64, r: f64| -> Vec<[f64; 3]> {
        [0.0f64, 90.0, 180.0]
            .iter()
            .map(|a| {
                let a = a.to_radians();
                [0.02 + r * a.cos(), y, 0.05 + r * a.sin()]
            })
            .collect()
    };
    let cone = StoredFace {
        ids: vec![vec![74, 30, stamp, 0, 5]],
        plane: None,
        cone: Some(faces::Cone {
            origin: [0.02, 0.02, 0.05],
            axis: [0.0, 1.0, 0.0],
            radius: 0.01,
            half_angle: -angle,
            material_inside: true,
        }),
        loops: vec![ring(0.0, 0.01 + 0.02 * angle.tan()), ring(0.02, 0.01)],
    };
    // The later feature's face: not looked for (it would not be found).
    let stored = StoredFaces {
        faces: vec![cone],
        ..StoredFaces::default()
    };
    let design = design_with(&s.bytes, "test", &stored);
    let draft = design.features.iter().find(|f| f.name == "Draft1").unwrap();
    assert!(draft.translated, "{:?}", draft.notes);
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Draft1").unwrap()["detail"];
    // Pulled up: the boss narrows that way.
    assert_eq!(xyz(&d["plane"]["geometry"]["normal"]), [0.0, 1.0, 0.0]);
    let inputs = d["inputFaces"].as_array().unwrap();
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0]["geometry"]["type"], "Cylinder");
    // On the 10 mm cylinder half way up, towards the face's middle (+z).
    let p = xyz(&inputs[0]["point_on_face"]);
    for (got, want) in p.iter().zip([2.0, 1.0, 6.0]) {
        assert!((got - want).abs() < 1e-9, "{p:?}");
    }
}

/// A name three levels deep: the first entry nests the second level
/// without a place, the next entry goes on with the third and the place
/// (NIST's FTC 7).
#[test]
fn a_record_continues_a_nested_name_in_its_next_entry() {
    let mut s = Stream::new(true);
    let tag = i32::from_le_bytes([0x9b, 0x80, 0, 0]);
    let id_tag = i32::from_le_bytes([0x3e, 0x81, 0x40, 0x01]);
    record(
        &mut s,
        &[
            (300, 3, &[tag, id_tag, 298, 2]),
            (265, 1, &[12]),
            (EXTRUDE, STAMP, &[3]),
        ],
    );
    let keys = faces::faces_named(&s.bytes, 0, s.bytes.len());
    assert_eq!(keys.len(), 1);
    assert_eq!((keys[0].feature, keys[0].stamp), (300, 3));
    assert_eq!(keys[0].from, [(298, 2), (265, 1)]);
    assert_eq!(keys[0].tail, [12]);
    assert!(keys[0].names(&[56, 300, 3, 0, 56, 298, 2, 0, 74, 265, 1, 0, 12]));
    assert!(!keys[0].names(&[56, 300, 3, 0, 74, 265, 1, 0, 12]));
}

#[test]
fn a_draft_whose_face_does_not_show_its_angle_is_not_translated() {
    let (stream, mut stored) = drafted(true, true);
    // The stored face square to the plane: a later feature changed it.
    stored.faces[0].plane = Some(([0.04, 0.0, 0.0], [1.0, 0.0, 0.0]));
    let design = design_with(&stream, "test", &stored);
    let draft = design.features.iter().find(|f| f.name == "Draft1").unwrap();
    assert!(!draft.translated);
    assert!(draft.notes[0].contains("angle"), "{:?}", draft.notes);
}

#[test]
fn the_neutral_plane_block_is_read() {
    let mut s = Stream::new(true);
    s.bytes.extend_from_slice(&[0; 7]);
    neutral_plane(&mut s, [-0.004, 0.0, 0.003], [1.0, 0.0, 0.0]);
    let (point, normal, _) = dressup::neutral_plane(&s.bytes, 0, s.bytes.len()).unwrap();
    assert_eq!(point, [-0.004, 0.0, 0.003]);
    assert_eq!(normal, [1.0, 0.0, 0.0]);
}

/// The block's rectangle extruded 20 mm up as a thin wall of 2 mm (`D5`;
/// `D6` the unused second side's 10 mm), adding or cutting.
fn thin(cut: bool) -> Vec<u8> {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
        &[
            Segment::Line(0, 3),
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(3, 1),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    if cut {
        // A body to cut first.
        s.declare("moExtrusion_c");
        s.name("Boss-Extrude1", 0x4000_0140);
        s.end_condition(0, false);
        s.declare("ParallelPlaneDistanceDim_c");
        s.dimension("D1", 0.02);
        s.reference(0x10);
        s.name("Sketch2", 0x4000_0000);
        s.sketch(
            &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
            &[
                Segment::Line(0, 3),
                Segment::Line(0, 2),
                Segment::Line(2, 1),
                Segment::Line(3, 1),
            ],
            Some(TOP),
            [0.0, 0.0, 0.0],
        );
    }
    s.declare(if cut { "moCutThin_c" } else { "moExtruThin_c" });
    // Both keep the adding code.
    s.name(if cut { "Cut-Thin1" } else { "Extrude-Thin1" }, 0x4000_0140);
    s.end_condition(0, false);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.02);
    s.reference(0x30);
    s.dimension("D5", 0.002);
    s.reference(0x30);
    s.dimension("D6", 0.01);
    s.bytes
}

/// The stored planes of the rectangle's first side (z = 0 mm, the
/// profile's outside towards -z) and of its wall at `offset` (outwards
/// positive).
fn walls(offset: f64) -> StoredFaces {
    StoredFaces {
        planes: vec![
            Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, -1.0],
            },
            Plane {
                origin: [0.0, 0.0, -offset],
                normal: [0.0, 0.0, 1.0],
            },
        ],
        ..StoredFaces::default()
    }
}

#[test]
fn a_thin_extrusion_s_wall_lies_where_the_stored_faces_show_it() {
    for (offset, location) in [(-0.002, "Side1"), (0.002, "Side2")] {
        let design = design_with(&thin(false), "test", &walls(offset));
        let f = design
            .features
            .iter()
            .find(|f| f.name == "Extrude-Thin1")
            .unwrap();
        assert_eq!(f.kind, Kind::Other("thin extrusion"));
        assert!(f.translated, "{:?}", f.notes);
        assert!(f.notes.is_empty(), "{:?}", f.notes);
        assert!(design.replayable());
        let items = items(&design);
        let d = &items.iter().find(|i| i["name"] == "Extrude-Thin1").unwrap()["detail"];
        assert_eq!(d["operation"], "NewBodyFeatureOperation");
        assert_eq!(d["isThinExtrude"], true);
        assert_eq!(d["thinExtrudeWallLocationOne"], location);
        let t = d["thinExtrudeWallThicknessOne"]["value"].as_f64().unwrap();
        assert!((t - 0.2).abs() < 1e-12);
        let depth = d["extentOne"]["distance"]["value"].as_f64().unwrap();
        assert!((depth - 2.0).abs() < 1e-12);
    }
}

/// A pipe: a circle of radius 21 mm (its seam off the axes) on the front
/// plane extruded 100 mm as a wall of 3 mm, and the stored cylinders of
/// radius 21 and 18 mm.
#[test]
fn a_pipe_s_wall_lies_inside_its_circle() {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    let angle: f64 = 0.297;
    s.sketch(
        &[(0.0, 0.0), (0.021 * angle.cos(), 0.021 * angle.sin())],
        &[Segment::Arc(1, 1, 1, 0)],
        None,
        [0.0, 0.0, 0.0],
    );
    s.declare("moExtruThin_c");
    s.name("Extrude-Thin1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.1);
    s.reference(0x30);
    s.dimension("D5", 0.003);
    s.reference(0x30);
    s.dimension("D6", 0.01);
    let cylinder = |radius: f64| super::design::Cylinder {
        origin: [0.0, 0.0, 0.1],
        axis: [0.0, 0.0, -1.0],
        radius,
        features: [None; 4],
    };
    let stored = StoredFaces {
        cylinders: vec![cylinder(0.021), cylinder(0.018)],
        ..StoredFaces::default()
    };
    let design = design_with(&s.bytes, "test", &stored);
    let f = design
        .features
        .iter()
        .find(|f| f.name == "Extrude-Thin1")
        .unwrap();
    assert!(f.translated, "{:?}", f.notes);
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Extrude-Thin1").unwrap()["detail"];
    assert_eq!(d["thinExtrudeWallLocationOne"], "Side1");
}

/// A centre rectangle: four sides and two diagonals whose records carry
/// bit 3 of the u32 20 bytes after their header (construction lines).
#[test]
fn a_centre_rectangle_s_diagonals_are_construction() {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    let from = s.bytes.len();
    s.sketch(
        &[
            (0.0, 0.0),
            (-0.03, 0.03),
            (0.03, -0.03),
            (0.03, 0.03),
            (-0.03, -0.03),
        ],
        &[
            Segment::Line(2, 4),
            Segment::Line(2, 3),
            Segment::Line(3, 1),
            Segment::Line(4, 1),
            Segment::Line(2, 1),
            Segment::Line(3, 4),
        ],
        None,
        [0.0, 0.0, 0.0],
    );
    // The segments are numbered from 11: the diagonals are 15 and 16.
    for id in [15u32, 16] {
        let mut head = id.to_le_bytes().to_vec();
        head.extend_from_slice(&[0xff, 0xff, 0x1f, 0x00, 0x01]);
        let at = super::archive::find(&s.bytes, &head, from).unwrap();
        s.bytes[at + 4 + 17 + 20] |= 0x8;
    }
    let sketch = super::sketch::read(&s.bytes, from, s.bytes.len());
    assert_eq!(sketch.curves.len(), 6);
    assert_eq!(
        sketch.construction,
        [false, false, false, false, true, true]
    );
    assert!(super::thin::closed(&sketch));
}

#[test]
fn a_cutting_thin_extrusion_cuts() {
    let design = design_with(&thin(true), "test", &walls(-0.002));
    let f = design
        .features
        .iter()
        .find(|f| f.name == "Cut-Thin1")
        .unwrap();
    assert!(f.translated, "{:?}", f.notes);
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Cut-Thin1").unwrap()["detail"];
    assert_eq!(d["operation"], "CutFeatureOperation");
    assert_eq!(d["thinExtrudeWallLocationOne"], "Side1");
}

/// A thin extrusion of `points` and `segments` on the top plane, 20 mm up,
/// its wall 2 mm (`D5`) and its second side's 10 mm (`D6`).
fn thin_of(points: &[(f64, f64)], segments: &[Segment]) -> Vec<u8> {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(points, segments, Some(TOP), [0.0, 0.0, 0.0]);
    s.declare("moExtruThin_c");
    s.name("Extrude-Thin1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.02);
    s.reference(0x30);
    s.dimension("D5", 0.002);
    s.reference(0x30);
    s.dimension("D6", 0.01);
    s.bytes
}

fn thin_detail(stream: &[u8], stored: &StoredFaces) -> Value {
    let design = design_with(stream, "test", stored);
    let f = design
        .features
        .iter()
        .find(|f| f.name == "Extrude-Thin1")
        .unwrap();
    assert!(f.translated, "{:?}", f.notes);
    items(&design)
        .into_iter()
        .find(|i| i["name"] == "Extrude-Thin1")
        .unwrap()["detail"]
        .clone()
}

/// Walls on both sides of the rectangle: 2 mm outside it (D5), 10 mm
/// inside (D6), no face on the profile itself.
#[test]
fn thin_walls_on_both_sides_of_a_profile() {
    let rectangle = thin_of(
        &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
        &[
            Segment::Line(0, 3),
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(3, 1),
        ],
    );
    // The profile's first side is z = 0 (its outside towards -z).
    let stored = StoredFaces {
        planes: vec![
            Plane {
                origin: [0.0, 0.0, -0.002],
                normal: [0.0, 0.0, -1.0],
            },
            Plane {
                origin: [0.0, 0.0, 0.01],
                normal: [0.0, 0.0, 1.0],
            },
        ],
        ..StoredFaces::default()
    };
    let d = thin_detail(&rectangle, &stored);
    assert_eq!(d["thinExtrudeWallLocationOne"], "BothSides");
    let cm = |k: &str| d[k]["value"].as_f64().unwrap();
    assert!((cm("thinExtrudeWallThicknessOne") - 0.2).abs() < 1e-12);
    assert!((cm("_thinExtrudeWallThicknessInside") - 1.0).abs() < 1e-12);
}

/// An open L of two lines: its inside is towards where it bends (the
/// area it encloses with its chord), as for a closed profile.
#[test]
fn a_thin_wall_along_an_open_chain() {
    let l = thin_of(
        &[(0.0, 0.0), (0.04, 0.0), (0.04, -0.1)],
        &[Segment::Line(0, 1), Segment::Line(1, 2)],
    );
    let d = thin_detail(&l, &walls(-0.002));
    assert_eq!(d["thinExtrudeWallLocationOne"], "Side1");
    let d = thin_detail(&l, &walls(0.002));
    assert_eq!(d["thinExtrudeWallLocationOne"], "Side2");
}

#[test]
fn a_thin_wall_the_stored_faces_do_not_show_is_not_translated() {
    // A wall of 3 mm where the thickness is 2 mm.
    let design = design_with(&thin(false), "test", &walls(-0.003));
    let f = design
        .features
        .iter()
        .find(|f| f.name == "Extrude-Thin1")
        .unwrap();
    assert!(!f.translated);
    assert!(f.notes[0].contains("wall"), "{:?}", f.notes);
    assert!(!design.replayable());
}

/// A stored wire of one edge on `curve` over `t` (mm).
fn wire(curves: Vec<mitcad_asm::brep::Curve>, ranges: &[[f64; 2]]) -> mitcad_asm::brep::Body {
    mitcad_asm::brep::Body {
        curves,
        edges: ranges
            .iter()
            .enumerate()
            .map(|(k, t)| mitcad_asm::brep::Edge {
                curve: k,
                t: *t,
                vertices: [0, 0],
                tolerance: 1e-6,
            })
            .collect(),
        ..mitcad_asm::brep::Body::default()
    }
}

/// A left-handed helix of radius 10 mm rising 2 mm a turn up z over three
/// turns: MitCad's helix about z, found from the curve, rises up z turning
/// clockwise (negative angles, negative pitch). A helix whose radius grows
/// is none MitCad draws.
#[test]
fn a_helix_s_stored_curve_is_mitcad_s_fixed_helix() {
    use std::f64::consts::TAU;
    let helix = mitcad_asm::brep::Curve::Helix(mitcad_asm::brep::Helix {
        center: [0.0, 0.0, 0.0],
        major: [10.0, 0.0, 0.0],
        minor: [0.0, -10.0, 0.0],
        pitch: [0.0, 0.0, 2.0],
        scale: 1.0,
        growth: 0.0,
        range: [0.0, 3.0 * TAU],
        spans: 36,
    });
    let w = wire(vec![helix], &[[0.0, 3.0 * TAU]]);
    let path = super::curves::helix_path(&[w]).unwrap();
    let h = &path["helix"];
    let num = |k: &str| h[k].as_f64().unwrap();
    let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
    assert!(close(xyz(&h["axis"]), [0.0, 0.0, 1.0]), "{h}");
    assert!(close(xyz(&h["center"]), [0.0, 0.0, 0.0]), "{h}");
    assert!(close(xyz(&h["x_axis"]), [1.0, 0.0, 0.0]), "{h}");
    assert!((num("radius") - 10.0).abs() < 1e-6, "{h}");
    assert!((num("end_angle") + 3.0 * TAU).abs() < 1e-6, "{h}");
    assert!((num("pitch") + 2.0).abs() < 1e-6, "{h}");
    // Its radius growing a tenth a turn.
    let w = wire(
        vec![mitcad_asm::brep::Curve::Helix(mitcad_asm::brep::Helix {
            center: [0.0, 0.0, 0.0],
            major: [10.0, 0.0, 0.0],
            minor: [0.0, -10.0, 0.0],
            pitch: [0.0, 0.0, 2.0],
            scale: 1.0,
            growth: 0.1,
            range: [0.0, 3.0 * TAU],
            spans: 36,
        })],
        &[[0.0, 3.0 * TAU]],
    );
    assert!(super::curves::helix_path(&[w]).is_err());
}

/// A composite curve stored as an arc and a line out of order: joined end
/// to end from the end only one piece reaches.
#[test]
fn a_composite_curve_s_pieces_join_end_to_end() {
    use std::f64::consts::FRAC_PI_2;
    let arc = mitcad_asm::brep::Curve::Ellipse {
        center: [10.0, 5.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        major_dir: [0.0, -1.0, 0.0],
        major: 5.0,
        minor: 5.0,
    };
    let line = mitcad_asm::brep::Curve::Line {
        origin: [10.0, 0.0, 0.0],
        dir: [-1.0, 0.0, 0.0],
    };
    let w = wire(vec![arc, line], &[[0.0, FRAC_PI_2], [0.0, 10.0]]);
    let path = super::curves::composite_path(&[w]).unwrap();
    let curves = path["fixed_curves"].as_array().unwrap();
    assert_eq!(curves.len(), 2);
    // The arc from (15, 5, 0) back to (10, 0, 0), then the line on.
    assert_eq!(curves[0]["type"], "conic");
    assert!((curves[0]["start"].as_f64().unwrap() - FRAC_PI_2).abs() < 1e-12);
    assert_eq!(curves[0]["end"].as_f64(), Some(0.0));
    assert_eq!(curves[1]["type"], "line");
    assert_eq!(xyz(&curves[1]["start"]), [10.0, 0.0, 0.0]);
    assert_eq!(xyz(&curves[1]["end"]), [0.0, 0.0, 0.0]);
}

/// Gives the node just written the feature id `id` (`Stream::name` writes
/// 0x16 after the code).
fn with_id(s: &mut Stream, id: u32) {
    let at = s.bytes.len() - 24;
    s.bytes[at..at + 4].copy_from_slice(&id.to_le_bytes());
}

/// A sweep of the block's rectangle along a sketch's line: its span names
/// the profile's sketch, then the path's, by their features' ids.
#[test]
fn a_sweep_runs_its_profile_along_the_path_its_span_names() {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    with_id(&mut s, 101);
    s.sketch(
        &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
        &[
            Segment::Line(0, 3),
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(3, 1),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    s.reference(0x10);
    s.name("Sketch2", 0x4000_0000);
    with_id(&mut s, 102);
    s.sketch(
        &[(0.0, 0.0), (0.0, 0.05)],
        &[Segment::Line(0, 1)],
        None,
        [0.0, 0.0, 0.0],
    );
    s.declare("moSweep_c");
    s.name("Sweep1", 0x4000_4002);
    with_id(&mut s, 103);
    for id in [101u32, 102] {
        s.bytes.extend_from_slice(&[0; 12]);
        s.bytes.extend_from_slice(&id.to_le_bytes());
        s.bytes.extend_from_slice(&0x52dc_a1d7u32.to_le_bytes());
        s.bytes.extend_from_slice(&[0; 16]);
    }
    let design = design_with(&s.bytes, "test", &StoredFaces::default());
    let sweep = design.features.iter().find(|f| f.name == "Sweep1").unwrap();
    assert_eq!(sweep.kind, Kind::Other("sweep"));
    assert!(sweep.translated, "{:?}", sweep.notes);
    assert!(design.replayable());
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Sweep1").unwrap()["detail"];
    assert_eq!(d["operation"], "NewBodyFeatureOperation");
    assert_eq!(d["profile"][0]["sketch"], "Sketch1");
    assert_eq!(d["profile"][0]["sketch_timeline_index"], 0);
    assert_eq!(d["path"][0]["kind"], "sketch_entity");
    assert_eq!(d["path"][0]["sketch_timeline_index"], 1);
    assert_eq!(d["path"][0]["id"], "c0");
}

/// An extrusion names its sketch's own area: one loop of every curve that
/// is not construction geometry, whole (a centre rectangle's diagonals
/// left out), so that the replay takes the regions inside them.
#[test]
fn an_extrusion_names_its_sketch_s_curves_as_its_loop() {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    let from = s.bytes.len();
    s.sketch(
        &[
            (0.0, 0.0),
            (-0.03, 0.03),
            (0.03, -0.03),
            (0.03, 0.03),
            (-0.03, -0.03),
        ],
        &[
            Segment::Line(2, 4),
            Segment::Line(2, 3),
            Segment::Line(3, 1),
            Segment::Line(4, 1),
            Segment::Line(2, 1),
            Segment::Line(3, 4),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    for id in [15u32, 16] {
        let mut head = id.to_le_bytes().to_vec();
        head.extend_from_slice(&[0xff, 0xff, 0x1f, 0x00, 0x01]);
        let at = super::archive::find(&s.bytes, &head, from).unwrap();
        s.bytes[at + 4 + 17 + 20] |= 0x8;
    }
    s.declare("moExtrusion_c");
    s.name("Boss-Extrude1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.02);
    let design = design_with(&s.bytes, "test", &StoredFaces::default());
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Boss-Extrude1").unwrap()["detail"];
    let profiles = d["_f3d_profile_loops"].as_array().unwrap();
    assert_eq!(profiles.len(), 1);
    let curves = profiles[0]["loops"][0]["curves"].as_array().unwrap();
    let ids: Vec<&str> = curves.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["c0", "c1", "c2", "c3"]);
    assert_eq!(profiles[0]["loops"][0]["outer"], true);
    assert_eq!(curves[0]["pieces"], 1);
    // Its regions by the stored bodies where the loop is no exact
    // selection; an addition's two or more only where its curves tell
    // (here they do not).
    assert_eq!(d["_profile_by_stored_bodies"], true);
    assert!(d.get("_profile_join_by_stored_bodies").is_none(), "{d}");
    // Its curves cross nowhere (the diagonals are construction geometry).
    assert!(d.get("_profile_among_all").is_none(), "{d}");
}

/// Curves that cross (a square and a line through it) still name their
/// loop, and the addition asks for its regions among all the sketch's,
/// those the stored bodies fill: the file extrudes the regions it selected
/// among crossing contours, which the even-odd ones need not be (a block
/// extruded as a rectangle's part inside a circle, mitcad#2930).
#[test]
fn an_extrusion_of_crossing_curves_names_its_loop() {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[
            (-0.03, 0.03),
            (0.03, -0.03),
            (0.03, 0.03),
            (-0.03, -0.03),
            (-0.05, 0.0),
            (0.05, 0.0),
        ],
        &[
            // Points by their place in the list, from 0: the square, then
            // the line through it, past both its sides.
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(1, 3),
            Segment::Line(3, 0),
            Segment::Line(4, 5),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    s.declare("moExtrusion_c");
    s.name("Boss-Extrude1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.02);
    let design = design_with(&s.bytes, "test", &StoredFaces::default());
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Boss-Extrude1").unwrap()["detail"];
    let curves = d["_f3d_profile_loops"][0]["loops"][0]["curves"]
        .as_array()
        .unwrap();
    assert_eq!(curves.len(), 5, "{d}");
    assert_eq!(d["_profile_by_stored_bodies"], true, "{d}");
    assert_eq!(d["_profile_among_all"], true, "{d}");
}

/// A sketch that draws a contour partly on another (a small rectangle on
/// the corner of a plate's outline, two of its sides on the outline's):
/// the file leaves the small rectangle empty, inside two contours, but the
/// replay counts the sides drawn twice once, so a loop of whole curves
/// would select it too. Its loop's own even-odd regions are not the
/// extrusion's: the replay chooses among all the sketch's regions those
/// the stored bodies fill (an addition whose curves run along one another,
/// mitcad#2930).
#[test]
fn an_extrusion_of_curves_along_one_another_chooses_among_all_regions() {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[
            (0.0, 0.0),
            (-0.09, 0.0),
            (-0.09, 0.045),
            (0.0, 0.045),
            (-0.045, 0.045),
            (-0.045, 0.025),
            (-0.09, 0.025),
        ],
        &[
            // Points by their place in the list, from 0: the outline, then
            // the small rectangle on its corner, its first and last sides
            // on the outline's top and left sides.
            Segment::Line(0, 1),
            Segment::Line(1, 2),
            Segment::Line(2, 3),
            Segment::Line(3, 0),
            Segment::Line(4, 2),
            Segment::Line(4, 5),
            Segment::Line(5, 6),
            Segment::Line(2, 6),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    s.declare("moExtrusion_c");
    s.name("Boss-Extrude1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.02);
    let design = design_with(&s.bytes, "test", &StoredFaces::default());
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Boss-Extrude1").unwrap()["detail"];
    assert_eq!(d["profile"][0]["sketch"], "Sketch1");
    assert_eq!(d["_profile_among_all"], true, "{d}");
    assert_eq!(d["_profile_by_stored_bodies"], true, "{d}");
}

/// A second cut of a sketch an earlier cut used: the file writes the
/// sketch's instance (`Sketch2<3>`) right after the cut's name, and the
/// cut's end condition and depth inside the instance's span.
#[test]
fn an_extrusion_of_a_shared_sketch_reads_its_instance_s_span() {
    let mut s = block(true);
    s.reference(0x10);
    s.name("Sketch2", 0x4000_0000);
    s.sketch(
        &[(0.02, -0.05), (0.025, -0.05)],
        &[Segment::Arc(1, 1, 1, 0)],
        Some(TOP),
        [0.0, -0.02, 0.0],
    );
    s.reference(0x20);
    s.name("Cut-Extrude1", 0x4000_01ca);
    s.end_condition(1, false);
    s.reference(0x20);
    s.name("Cut-Extrude2", 0x4000_01ca);
    s.reference(0x10);
    s.name("Sketch2<3>", 0x4000_0000);
    s.end_condition(0, false);
    s.reference(0x30);
    s.dimension("D1", 0.003);
    let design = design_with(&s.bytes, "test", &StoredFaces::default());
    let cut = design
        .features
        .iter()
        .find(|f| f.name == "Cut-Extrude2")
        .unwrap();
    assert!(cut.translated, "{:?}", cut.notes);
    assert!(design.features.iter().all(|f| f.name != "Sketch2<3>"));
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Cut-Extrude2").unwrap()["detail"];
    assert_eq!(d["operation"], "CutFeatureOperation");
    assert_eq!(d["profile"][0]["sketch"], "Sketch2");
    let depth = d["extentOne"]["distance"]["value"].as_f64().unwrap();
    assert!((depth - 0.3).abs() < 1e-12);
    // A later use of the sketch: its regions chosen by the stored bodies
    // among all the sketch's, its loop sent for that.
    assert_eq!(d["_profile_among_all"], true, "{d}");
    assert_eq!(d["_profile_by_stored_bodies"], true, "{d}");
    assert!(d.get("_f3d_profile_loops").is_some(), "{d}");
}

/// Two fillets of 2 mm on the block's vertical edges at x = 0 and x = 40
/// mm: each stored fillet face carries its fillet's id, which tells their
/// edges apart.
#[test]
fn fillets_of_one_size_are_told_apart_by_their_faces_ids() {
    let mut s = block(true);
    s.declare("Fillet_c");
    s.name("Fillet1", 0x4000_0000);
    with_id(&mut s, 201);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.002);
    s.reference(0x40);
    s.name("Fillet2", 0x4000_0000);
    with_id(&mut s, 202);
    s.reference(0x41);
    s.dimension("D1", 0.002);
    let edge = |x: f64, id: u32| super::edges::BlendEdge {
        size: 0.002,
        size2: 0.002,
        start: [x, 0.0, 0.0],
        end: [x, 0.02, 0.0],
        axis: Some(([x + 0.002, 0.0, 0.002], [0.0, 1.0, 0.0])),
        arc: None,
        features: [Some(id), None, None, None],
        step: None,
        size_on_left: false,
        foot: None,
        along: None,
    };
    let stored = StoredFaces {
        fillets: vec![edge(0.0, 201), edge(0.04, 202)],
        ..StoredFaces::default()
    };
    let design = design_with(&s.bytes, "test", &stored);
    let items = items(&design);
    for (name, x) in [("Fillet1", 0.0), ("Fillet2", 4.0)] {
        let f = design.features.iter().find(|f| f.name == name).unwrap();
        assert!(f.translated, "{name}: {:?}", f.notes);
        let d = &items.iter().find(|i| i["name"] == name).unwrap()["detail"];
        let edges = d["edgeSets"][0]["edges"].as_array().unwrap();
        assert_eq!(edges.len(), 1, "{name}");
        let start = edges[0]["start_point"][0].as_f64().unwrap();
        assert!((start - x).abs() < 1e-9, "{name}: {start}");
    }
}

/// A chamfer of two distances keeps its second distance as D3 (D2 is an
/// angle's): 1.59 mm and 4.5 mm, which its stored face's distances fit.
#[test]
fn a_chamfer_s_second_distance_is_its_d3() {
    let mut s = block(true);
    s.declare("Chamfer_c");
    s.name("Chamfer1", 0x4000_0000);
    with_id(&mut s, 301);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.00159);
    s.dimension("D3", 0.0045);
    let stored = StoredFaces {
        chamfers: vec![super::edges::BlendEdge {
            size: 0.0045,
            size2: 0.00159,
            start: [0.0, 0.0, 0.0],
            end: [0.0, 0.02, 0.0],
            axis: None,
            arc: None,
            features: [Some(301), None, None, None],
            step: None,
            size_on_left: false,
            foot: None,
            along: None,
        }],
        ..StoredFaces::default()
    };
    let design = design_with(&s.bytes, "test", &stored);
    let f = design
        .features
        .iter()
        .find(|f| f.name == "Chamfer1")
        .unwrap();
    assert!(f.translated, "{:?}", f.notes);
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Chamfer1").unwrap()["detail"];
    assert_eq!(
        d["edgeSets"][0]["_type"], "TwoDistancesChamferEdgeSet",
        "{d}"
    );
}

/// A pocket floor's chamfer of two distances, 1.59 mm up its wall and
/// 4.5 mm along its floor (mitcad#2930): each stored edge runs with the
/// face of its first stored size on its left. The edges come in running
/// with the face of the file's first distance (1.59) on their left, with
/// their direction: a straight edge whose first stored size is the 4.5
/// turned, one whose first is the 1.59 as it is, and an arc turned too.
#[test]
fn a_two_distance_chamfer_s_edges_run_with_its_first_distance_on_their_left() {
    let mut s = block(true);
    s.declare("Chamfer_c");
    s.name("Chamfer1", 0x4000_0000);
    with_id(&mut s, 301);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.00159);
    s.dimension("D3", 0.0045);
    let line = |x: f64, size: f64, size2: f64| super::edges::BlendEdge {
        size,
        size2,
        start: [x, 0.0, 0.0],
        end: [x, 0.02, 0.0],
        axis: None,
        arc: None,
        features: [Some(301), None, None, None],
        step: None,
        size_on_left: true,
        foot: None,
        along: None,
    };
    let arc = super::edges::BlendEdge {
        start: [0.035, 0.0, 0.0],
        end: [0.025, 0.0, 0.0],
        arc: Some(super::edges::Arc {
            centre: [0.03, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            radius: 0.005,
            mid: [0.03, -0.005, 0.0],
            length: std::f64::consts::PI * 0.005,
            direction: [-1.0, 0.0, 0.0],
        }),
        ..line(0.0, 0.0045, 0.00159)
    };
    let stored = StoredFaces {
        chamfers: vec![line(0.0, 0.0045, 0.00159), line(0.01, 0.00159, 0.0045), arc],
        ..StoredFaces::default()
    };
    let design = design_with(&s.bytes, "test", &stored);
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Chamfer1").unwrap()["detail"];
    let set = &d["edgeSets"][0];
    assert_eq!(set["_type"], "TwoDistancesChamferEdgeSet", "{d}");
    let edges = set["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 3, "{d}");
    let v = |e: &Value, k: &str| -> Vec<f64> {
        e[k].as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect()
    };
    let close = |a: Vec<f64>, b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
    // Turned: from y = 2 cm down to 0.
    assert!(close(v(&edges[0], "start_point"), [0.0, 2.0, 0.0]), "{d}");
    assert!(
        close(v(&edges[0]["_f3d"], "direction"), [0.0, -1.0, 0.0]),
        "{d}"
    );
    // As it is.
    assert!(close(v(&edges[1], "start_point"), [1.0, 0.0, 0.0]), "{d}");
    assert!(
        close(v(&edges[1]["_f3d"], "direction"), [0.0, 1.0, 0.0]),
        "{d}"
    );
    // The arc: the other way round its circle.
    assert!(close(v(&edges[2], "start_point"), [2.5, 0.0, 0.0]), "{d}");
    assert!(
        close(v(&edges[2]["_f3d"], "direction"), [1.0, 0.0, 0.0]),
        "{d}"
    );
}

/// A chamfer of 2 mm at 70° on a bore's mouth at the floor of a wider
/// counterbore, wider than the 5 mm ring between them: its stored cone runs
/// from the counterbore (radius 17) to the bore (radius 12), whose circle
/// it meets at z = -29.82 mm. Its slope (5 across for 5 / tan 70° along)
/// is the feature's angle to the bore, so its 2 mm lie along the bore: the
/// edge was the bore's circle 2 mm up, towards the ring.
#[test]
fn a_chamfer_that_took_a_step_s_ring_away_by_its_sizes() {
    let mut s = block(true);
    s.declare("Chamfer_c");
    s.name("Chamfer1", 0x4000_0000);
    with_id(&mut s, 35);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.002);
    s.declare("moAngleParameter_c");
    s.dimension("D2", 70f64.to_radians());
    let z = -0.02982;
    let rise = 0.005 / 70f64.to_radians().tan();
    let stored = StoredFaces {
        chamfers: vec![super::edges::BlendEdge {
            size: 0.005,
            size2: rise,
            start: [0.012, 0.0, z],
            end: [0.012, 0.0, z],
            axis: None,
            arc: Some(super::edges::Arc {
                centre: [0.0, 0.0, z],
                normal: [0.0, 0.0, 1.0],
                radius: 0.012,
                mid: [-0.012, 0.0, z],
                length: std::f64::consts::TAU * 0.012,
                direction: [0.0, -1.0, 0.0],
            }),
            features: [Some(35), None, None, None],
            step: Some(super::edges::Step {
                toward: [0.0, 0.0, 1.0],
                slope: 0.005 / rise,
            }),
            size_on_left: false,
            foot: None,
            along: None,
        }],
        ..StoredFaces::default()
    };
    let design = design_with(&s.bytes, "test", &stored);
    let f = design
        .features
        .iter()
        .find(|f| f.name == "Chamfer1")
        .unwrap();
    assert!(f.translated, "{:?}", f.notes);
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Chamfer1").unwrap()["detail"];
    let edge = &d["edgeSets"][0]["edges"][0];
    let centre_z = edge["geometry"]["center"][2].as_f64().unwrap();
    assert!((centre_z - (z + 0.002) * 100.0).abs() < 1e-9, "{edge}");
    assert!((edge["geometry"]["radius"].as_f64().unwrap() - 1.2).abs() < 1e-9);
}

/// A through-all cut whose span holds another object laid out like a
/// blind end condition before its own (which follows ten zero bytes).
#[test]
fn a_cut_s_end_condition_follows_ten_zero_bytes() {
    let mut s = block(true);
    s.reference(0x10);
    s.name("Sketch2", 0x4000_0000);
    s.sketch(
        &[(0.02, -0.05), (0.025, -0.05)],
        &[Segment::Arc(1, 1, 1, 0)],
        Some(TOP),
        [0.0, -0.02, 0.0],
    );
    s.reference(0x20);
    s.name("Cut-Extrude1", 0x4000_01ca);
    // Not zeros before it: another object of the layout (blind).
    s.bytes
        .extend_from_slice(&[0x20, 0, 0, 0, 0, 0, 0, 0, 0x90, 0x43, 0x31, 0x83]);
    s.bytes.extend_from_slice(&[0; 24]);
    s.bytes.extend_from_slice(&[0x55; 6]);
    // The cut's own: through all, after ten zero bytes.
    s.bytes.extend_from_slice(&[0; 10]);
    s.end_condition(1, false);
    let design = design_with(&s.bytes, "test", &StoredFaces::default());
    let cut = design
        .features
        .iter()
        .find(|f| f.name == "Cut-Extrude1")
        .unwrap();
    assert!(cut.translated, "{:?}", cut.notes);
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Cut-Extrude1").unwrap()["detail"];
    assert_eq!(d["extentOne"]["_type"], "ThroughAllExtentDefinition");
}

/// A second cut of a shared sketch that names no face of the stored
/// bodies, whose faces name their features: it changed nothing in the
/// file and comes in suppressed with its definition. Without stored face
/// names it is kept as it is.
#[test]
fn a_later_cut_of_a_shared_sketch_naming_no_stored_face_comes_in_suppressed() {
    let stream = || {
        let mut s = block(true);
        s.reference(0x10);
        s.name("Sketch2", 0x4000_0000);
        s.sketch(
            &[(0.02, -0.05), (0.025, -0.05)],
            &[Segment::Arc(1, 1, 1, 0)],
            Some(TOP),
            [0.0, -0.02, 0.0],
        );
        s.reference(0x20);
        s.name("Cut-Extrude1", 0x4000_01ca);
        s.end_condition(1, false);
        s.reference(0x20);
        s.name("Cut-Extrude2", 0x4000_01ca);
        s.reference(0x10);
        s.name("Sketch2<3>", 0x4000_0000);
        s.end_condition(0, false);
        s.reference(0x30);
        s.dimension("D1", 0.003);
        s
    };
    let cut2 = |stored: &StoredFaces| {
        let s = stream();
        let design = design_with(&s.bytes, "test", stored);
        let feature = design
            .features
            .iter()
            .find(|f| f.name == "Cut-Extrude2")
            .unwrap()
            .clone();
        let item = items(&design)
            .into_iter()
            .find(|i| i["name"] == "Cut-Extrude2")
            .unwrap();
        (feature, item)
    };
    let (feature, item) = cut2(&StoredFaces::default());
    assert!(feature.translated, "{:?}", feature.notes);
    assert!(item.get("isSuppressed").is_none(), "{item}");
    // A stored face naming another feature only.
    let stored = StoredFaces {
        faces: vec![face(
            &[0, 999_999, 1, 0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            Vec::new(),
        )],
        ..StoredFaces::default()
    };
    let (feature, item) = cut2(&stored);
    assert!(feature.translated, "{:?}", feature.notes);
    assert_eq!(item["isSuppressed"], true, "{item}");
    assert_eq!(item["detail"]["operation"], "CutFeatureOperation");
    assert!(
        feature.notes.iter().any(|n| n.contains("changed nothing")),
        "{:?}",
        feature.notes
    );
}

/// A fillet whose edges are not found and which no face of the stored
/// bodies names, where their faces name their features: it left nothing in
/// them and comes in suppressed, the history replayable. Where a stored
/// face names it, its edges not found keep it from the replay.
#[test]
fn a_fillet_naming_no_stored_face_comes_in_suppressed() {
    let stream = || {
        let mut s = block(true);
        s.declare("Fillet_c");
        s.name("Fillet1", 0x4000_0000);
        with_id(&mut s, 201);
        s.declare("moLengthParameter_c");
        s.dimension("D1", 0.002);
        s
    };
    let stored = |id: i64| StoredFaces {
        faces: vec![face(
            &[52, id, 1, 0, 1],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            Vec::new(),
        )],
        ..StoredFaces::default()
    };
    let s = stream();
    let design = design_with(&s.bytes, "test", &stored(999));
    let fillet = design
        .features
        .iter()
        .find(|f| f.name == "Fillet1")
        .unwrap();
    assert!(!fillet.translated);
    assert!(
        fillet.notes.iter().any(|n| n.contains("changed nothing")),
        "{:?}",
        fillet.notes
    );
    assert!(design.suppressed.contains(&"Fillet1".to_owned()));
    assert!(design.replayable());
    // A stored face names it.
    let design = design_with(&s.bytes, "test", &stored(201));
    let fillet = design
        .features
        .iter()
        .find(|f| f.name == "Fillet1")
        .unwrap();
    assert!(!fillet.translated);
    assert!(
        fillet.notes.iter().all(|n| !n.contains("changed nothing")),
        "{:?}",
        fillet.notes
    );
    assert!(!design.replayable());
}

/// A fillet of 2 mm that keeps a second value (D2): one radius where its
/// own stored fillet faces are all of 2 mm, its edges from them; of more
/// than one where one of them is of another radius.
#[test]
fn a_fillet_with_a_second_value_is_one_radius_by_its_faces() {
    let mut s = block(true);
    s.declare("Fillet_c");
    s.name("Fillet1", 0x4000_0000);
    with_id(&mut s, 201);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.002);
    s.dimension("D2", 0.004);
    let edge = |x: f64, size: f64| super::edges::BlendEdge {
        size,
        size2: size,
        start: [x, 0.0, 0.0],
        end: [x, 0.02, 0.0],
        axis: Some(([x + size, 0.0, size], [0.0, 1.0, 0.0])),
        arc: None,
        features: [Some(201), None, None, None],
        step: None,
        size_on_left: false,
        foot: None,
        along: None,
    };
    let fillet = |stored: &StoredFaces| {
        let design = design_with(&s.bytes, "test", stored);
        design
            .features
            .iter()
            .find(|f| f.name == "Fillet1")
            .unwrap()
            .clone()
    };
    let one = StoredFaces {
        fillets: vec![edge(0.0, 0.002), edge(0.04, 0.002)],
        ..StoredFaces::default()
    };
    let f = fillet(&one);
    assert!(f.translated, "{:?}", f.notes);
    let two = StoredFaces {
        fillets: vec![edge(0.0, 0.002), edge(0.04, 0.004)],
        ..StoredFaces::default()
    };
    let f = fillet(&two);
    assert!(!f.translated);
    assert!(
        f.notes.iter().any(|n| n.contains("more than one radius")),
        "{:?}",
        f.notes
    );
}

/// A wrap of a sketch without texts (a square on the block's top, y = 20
/// mm) raised 1 mm: its own top 1 mm above the block's. It comes in as an
/// emboss of the sketch's closed curves, even-odd (`_f3d_profile_loops`),
/// raised by 1 mm onto the block's top (mitcad#2930).
#[test]
fn a_wrap_of_a_sketch_without_texts_takes_its_closed_curves() {
    let mut s = block(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch2", 0x4000_0000);
    s.sketch(
        &[(0.01, -0.02), (0.02, -0.02), (0.02, -0.03), (0.01, -0.03)],
        &[
            Segment::Line(0, 1),
            Segment::Line(1, 2),
            Segment::Line(2, 3),
            Segment::Line(3, 0),
        ],
        Some(TOP),
        [0.0, 0.02, 0.0],
    );
    s.declare("moEmboss_c");
    s.name("Wrap1", 0x4000_0000);
    with_id(&mut s, 301);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.001);
    let square = |y: f64, a: f64, b: f64| vec![vec![[a, y, a], [b, y, a], [b, y, b], [a, y, b]]];
    let stored = StoredFaces {
        faces: vec![
            face(
                &[1, 31, 9, 0],
                [0.0, 0.02, 0.0],
                [0.0, 1.0, 0.0],
                square(0.02, 0.0, 0.04),
            ),
            face(
                &[1, 301, 9, 0],
                [0.0, 0.021, 0.0],
                [0.0, 1.0, 0.0],
                square(0.021, 0.01, 0.02),
            ),
        ],
        ..StoredFaces::default()
    };
    let design = design_with(&s.bytes, "test", &stored);
    let wrap = design.features.iter().find(|f| f.name == "Wrap1").unwrap();
    assert!(wrap.translated, "{:?}", wrap.notes);
    let items = items(&design);
    let item = items.iter().find(|i| i["name"] == "Wrap1").unwrap();
    assert_eq!(item["objectType"], "EmbossFeature");
    let d = &item["detail"];
    assert_eq!(d["depth"]["value"], 0.1, "{d}");
    assert_eq!(d["inputFaces"][0]["geometry"]["type"], "Plane", "{d}");
    assert_eq!(d["profile"][0]["sketch"], "Sketch2", "{d}");
    assert!(d["_f3d_profile_loops"].is_array(), "{d}");
    assert!(d.get("_f3d_text_profiles").is_none(), "{d}");
}

/// A thin extrusion an older save declares as `moBossThin_c` (its wall's
/// dimensions as `moExtruThin_c`'s) comes in as a thin wall, not as a
/// solid extrusion of its profile (mitcad#2930).
#[test]
fn a_thin_extrusion_of_the_older_class_is_a_wall() {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
        &[
            Segment::Line(0, 3),
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(3, 1),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    s.declare("moBossThin_c");
    s.name("Extrude-Thin1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.02);
    s.reference(0x30);
    s.dimension("D5", 0.002);
    s.reference(0x30);
    s.dimension("D6", 0.01);
    let design = design_with(&s.bytes, "test", &walls(-0.002));
    let f = design
        .features
        .iter()
        .find(|f| f.name == "Extrude-Thin1")
        .unwrap();
    assert_eq!(f.kind, Kind::Other("thin extrusion"));
    assert!(f.translated, "{:?}", f.notes);
    let items = items(&design);
    let d = &items.iter().find(|i| i["name"] == "Extrude-Thin1").unwrap()["detail"];
    assert_eq!(d["isThinExtrude"], true, "{d}");
    assert_eq!(d["thinExtrudeWallLocationOne"], "Side1", "{d}");
    let t = d["thinExtrudeWallThicknessOne"]["value"].as_f64().unwrap();
    assert!((t - 0.2).abs() < 1e-12, "{d}");
}

/// A tree kept in a model stream (a part of 2006, mitcad#5923): the part's
/// class declared first (`moPart_c`), then face records, each of its
/// entries (feature id, stamp, place) with two zero words between the
/// stamp and the place where `zeros` is set.
fn model_stream_records(records: &[&[(u32, u32, &[i32])]], zeros: bool) -> Vec<u8> {
    let mut d = vec![0xff, 0xff, 1, 0, 8, 0];
    d.extend_from_slice(b"moPart_c");
    d.extend_from_slice(&[0; 16]);
    for entries in records {
        for _ in 0..2 {
            d.extend_from_slice(&[0x7d, 0xc3, 0x94, 0x25, 0xad, 0x49, 0xb2, 0x54]);
        }
        d.extend_from_slice(&[0, 0]);
        for (feature, stamp, place) in *entries {
            d.extend_from_slice(&[0xd5, 0x80, 0, 0, 0xd1, 0x80, 0xd3, 0]);
            d.extend_from_slice(&feature.to_le_bytes());
            d.extend_from_slice(&stamp.to_le_bytes());
            if zeros {
                d.extend_from_slice(&[0; 8]);
            }
            for v in *place {
                d.extend_from_slice(&v.to_le_bytes());
            }
        }
        d.extend_from_slice(&[0; 24]);
    }
    d
}

/// The face records of a part of 2006 (mitcad#5923, the reporter's parts of
/// GitHub #1840): two zero words between each entry's stamp and its place,
/// which the stored faces' ids do not keep. A shell's removed face, the
/// extrusion's start face (`0, 0`), names the stored face `…, 0, 0, 0` (not
/// its end face `…, 0, 1, 0`); a fillet's record of an edge in fours names
/// the two side faces it lay between. A model stream whose entries keep no
/// such words (an end face's `0, 0`, then the next entry) reads as before.
#[test]
fn records_of_a_part_of_2006_name_faces_without_the_zero_words() {
    let stamp = i64::from(STAMP);
    let start: &[(u32, u32, &[i32])] = &[(EXTRUDE, STAMP, &[0, 0]), (34, 7, &[3])];
    let d = model_stream_records(&[start], true);
    let keys = faces::faces_named(&d, 0, d.len());
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].tail, vec![0, 0]);
    assert!(keys[0].delimited);
    assert!(keys[0].names(&[40, 30, stamp, 0, 0, 0]));
    assert!(!keys[0].names(&[40, 30, stamp, 0, 1, 0]));
    // A fillet's edge between the sides 1 and 4, from the start face to
    // the end face.
    let edge: &[(u32, u32, &[i32])] = &[
        (EXTRUDE, STAMP, &[1]),
        (EXTRUDE, STAMP, &[4]),
        (EXTRUDE, STAMP, &[0, 0]),
        (EXTRUDE, STAMP, &[1, 0]),
    ];
    let d = model_stream_records(&[edge], true);
    let pairs = faces::edge_face_pairs(&d, 0, d.len(), 99);
    assert_eq!(pairs.len(), 1);
    assert!(pairs[0].0.names(&[74, 30, stamp, 0, 1]));
    assert!(pairs[0].1.names(&[74, 30, stamp, 0, 4]));
    assert!(!pairs[0].0.names(&[74, 30, stamp, 0, 0, 0, 1]));
    // Without the zero words: the end face's place is its own two values.
    let d = model_stream_records(&[start], false);
    let keys = faces::faces_named(&d, 0, d.len());
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].tail, vec![0, 0]);
    assert!(keys[0].names(&[40, 30, stamp, 0, 0, 0]));
}
