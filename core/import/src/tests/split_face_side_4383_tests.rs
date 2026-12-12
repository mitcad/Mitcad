// SPDX-License-Identifier: MIT
//! A face of the file that lies on another face of the replay facing the
//! other way (mitcad#4383): the two pieces of a split have their split
//! faces on each other, of the same area, and a shell that removed the
//! split face of one piece was given the other piece. The lookup takes the
//! face that faces the way the file's face does.

use super::*;

/// A planar face of the file through `point` (mm) facing `normal`, named
/// by the file's own names.
fn face_at(point: [f64; 3], normal: [f64; 3]) -> mitcad_dump::Fingerprint {
    let map = json!({"kind": "face", "objectType": "BRepFace",
        "geometry": {"type": "Plane"}, "point_on_face": point.map(|x| x / 10.0),
        "normal_at_point": normal,
        "_f3d": {"recipe": "bounded_face", "entities": [[{"tag": "9", "kind": 0, "ops": [5]}]]}});
    match mitcad_dump::Reference::from_map(map.as_object().unwrap().clone()) {
        mitcad_dump::Reference::Face(fp) => *fp,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_face_on_another_one_is_the_one_facing_the_files_way() {
    // Two bodies extruded from one profile: their end faces lie on each
    // other (the test kernel's face points come from the names without
    // feature numbers), the first body's facing -x, the second's +x.
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "NewBodyFeatureOperation", "d4"),
    ];
    let mut doc = Document::new(TestKernel {
        face_listing: true,
        facing_back: vec!["F2:".to_owned()],
        ..TestKernel::default()
    });
    import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let ends: Vec<_> = doc
        .bodies()
        .iter()
        .filter_map(|b| {
            let end = b.shape.faces.iter().find(|f| f.role == "end")?;
            Some((b.uid, end.clone()))
        })
        .collect();
    assert_eq!(ends.len(), 2, "two bodies with an end face each");
    let point = face_point(&ends[0].1);
    assert_eq!(
        point,
        face_point(&ends[1].1),
        "the end faces lie on each other"
    );
    let back = ends
        .iter()
        .find(|(_, f)| f.to_string().starts_with("F2:"))
        .cloned()
        .expect("the first body's end face");
    let front = ends
        .iter()
        .find(|(_, f)| !f.to_string().starts_with("F2:"))
        .cloned()
        .expect("the second body's end face");
    // The first body's face comes first in the lookup: facing +x, the
    // file's face is the second body's all the same.
    for (normal, wanted) in [([1.0, 0.0, 0.0], &front), ([-1.0, 0.0, 0.0], &back)] {
        let found =
            mitcad_import_replay::internal::refs::resolve_face(&doc, &face_at(point, normal))
                .expect("the face");
        assert_eq!(&found, wanted, "facing {normal:?}");
    }
}
