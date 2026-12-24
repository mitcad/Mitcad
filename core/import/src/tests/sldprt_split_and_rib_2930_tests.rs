// SPDX-License-Identifier: MIT
//! A split face and a rib as the `.sldprt` reader gives them (mitcad#2930):
//! the faces a split line split come by a point on each piece, not by the
//! history, and a rib says whether its ends run on past its sketch.

use super::*;
use mitcad_model_api::DocumentApi;

/// The definition of a feature the import made for an item.
fn def_of<K: Kernel>(doc: &Document<K>, item: &ItemReport) -> Value
where
    Document<K>: DocumentApi<K>,
{
    let uid = item.features.first().expect("a feature");
    let query = json!({"query": "feature", "uid": uid}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    answer["def"].clone()
}

/// Two pieces of one face name that face once, and the split runs without a
/// history, its inputs read; a face the replay does not have is said.
#[test]
fn a_split_face_whose_faces_are_named_needs_no_history() {
    let kernel = || TestKernel {
        face_listing: true,
        ..TestKernel::default()
    };
    let base = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        rectangle_sketch(2),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(base.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let faces = reference.bodies()[0].shape.faces.clone();
    let side = faces.iter().find(|f| f.role == "side").cloned().unwrap();
    let run = |point: [f64; 3]| {
        let face = json!({"kind": "face", "objectType": "BRepFace",
            "geometry": {"type": "Plane"}, "point_on_face": point.map(|x| x / 10.0)});
        let mut items = base.clone();
        items.push(
            json!({"index": 3, "name": "Split Line1", "objectType": "SplitFaceFeature",
            "detail": {"facesToSplit": [face, face],
                "splittingTool": [{"kind": "profile", "sketch": "Sketch3",
                                   "sketch_timeline_index": 2}]}}),
        );
        let mut doc = Document::new(kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report)
    };
    let (doc, report) = run(face_point(&side));
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Read),
        "{}",
        report.text()
    );
    let def = def_of(&doc, &report.items[3]);
    assert_eq!(def["type"], "split_face", "{def}");
    assert_eq!(def["faces"], json!([side.to_string()]), "{def}");
    let (_, report) = run([999.0, 999.0, 999.0]);
    assert_ne!(report.items[3].outcome, Outcome::Parametric);
    assert!(
        report.text().contains("a face it splits was not found"),
        "{}",
        report.text()
    );
}

/// A rib whose own faces run on past its sketch's ends has Extend Ends.
#[test]
fn a_rib_that_runs_on_past_its_sketch_extends_its_ends() {
    let rib = |extend: bool| {
        json!({"index": 3, "name": "Rib1", "objectType": "RibFeature", "detail": {
            "operation": "JoinFeatureOperation",
            "ribCurves": [{"entity": {"kind": "sketch_entity", "objectType": "SketchCurve",
                                      "sketch_timeline_index": 2, "id": "c0"}}],
            "thickness": {"kind": "parameter", "value": 0.5, "unit": "cm"},
            "thicknessLocation": "symmetric", "extent": {"type": "to_next"},
            "extendEnds": extend, "_ipt_flip": true}})
    };
    for extend in [true, false] {
        let mut doc = Document::new(MockKernel::default());
        let report = import(
            &mut doc,
            &timeline_dump(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                rectangle_sketch(2),
                rib(extend),
            ]),
        );
        assert_eq!(
            report.items[3].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
        let def = def_of(&doc, &report.items[3]);
        assert_eq!(def["type"], "rib", "{def}");
        assert_eq!(def["extend_ends"] == true, extend, "{def}");
        assert_eq!(def["flip"], true, "{def}");
    }
}

/// An addition that touches no body makes a body of its own where the file
/// does so (`_join_or_new_body`); a join that does not say so fails, as one
/// whose inputs came out wrong would.
#[test]
fn a_join_that_touches_no_body_is_a_body_of_its_own() {
    let run = |asked: bool, touches: bool| {
        let mut join = extrude(3, 2, "JoinFeatureOperation", "d2");
        if asked {
            join["detail"]["_join_or_new_body"] = json!(true);
        }
        let mut doc = Document::new(MockKernel::default());
        *doc.kernel().touch.borrow_mut() = Some(vec![touches]);
        let report = import(
            &mut doc,
            &timeline_dump(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                rectangle_sketch(2),
                join,
            ]),
        );
        (doc, report)
    };
    let (doc, report) = run(true, false);
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(def_of(&doc, item)["operation"], "new_body");
    assert_eq!(doc.bodies().len(), 2);
    assert!(
        report
            .text()
            .contains("a join that touches no body: a new body"),
        "{}",
        report.text()
    );
    // One that touches the body joins it.
    let (doc, report) = run(true, true);
    assert_eq!(def_of(&doc, &report.items[3])["operation"], "join");
    assert_eq!(doc.bodies().len(), 1);
    let (_, report) = run(false, false);
    assert_ne!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
}
