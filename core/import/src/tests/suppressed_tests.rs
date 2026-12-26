// SPDX-License-Identifier: MIT
//! Items suppressed in the file (mitcad#180) on synthetic dumps with the
//! mock kernel: suppressed features with their definitions that build when
//! unsuppressed, runs of them, and placeholders where a definition does not
//! come in.

use super::*;
use mitcad_import_replay::internal::suppressed::{
    CLOSED_RUNS_BREAK, ROLLED_BACK_UNCHECKED, SUPPRESSED_UNCHECKED, SuppressedReport,
};
use mitcad_model_api::DocumentApi;

/// The timeline query's entry of a feature.
fn timeline_item(doc: &Document<MockKernel>, name: &str) -> Value {
    let timeline: Value =
        serde_json::from_str(&doc.query(r#"{"query": "timeline"}"#).unwrap()).unwrap();
    timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no {name} in {timeline}"))
}

/// The volume of the bodies at the marker.
fn volume(doc: &Document<MockKernel>) -> f64 {
    bodies_of(doc).iter().map(|(_, s)| s.volume).sum()
}

/// The volume (the mock kernel's measure) of the bodies `items` make,
/// none of them suppressed.
fn volume_of(items: Vec<Value>) -> f64 {
    let mut doc = Document::new(replay_kernel());
    import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    volume(&doc)
}

/// An extrusion of sketch `sketch`, `mm` long, suppressed in the file by
/// its state bytes (`flags`, as the stream decoder gives them).
fn suppressed_extrude(index: i64, sketch: i64, operation: &str, mm: f64, flags: &str) -> Value {
    let mut item = extrude(index, sketch, operation, &format!("d{}", 10 + index));
    item["detail"]["extentOne"]["distance"] = param(
        &format!("d{}", 10 + index),
        &format!("{mm} mm"),
        mm / 10.0,
        "mm",
    );
    item["_f3d"]["result_no"] = json!(-1);
    item["_f3d"]["flags"] = json!(flags);
    item
}

#[test]
fn a_suppressed_item_comes_in_as_a_suppressed_feature_that_builds_when_unsuppressed() {
    // The block, a join 30 mm long suppressed in the file, a fillet
    // suppressed in the file whose edges are not decoded, then a join.
    let mut fillet = fillet_item(3);
    fillet["_f3d"] = json!({"result_no": -1, "flags": "010000"});
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        suppressed_extrude(2, 0, "JoinFeatureOperation", 30.0, "000100"),
        fillet,
        extrude(4, 0, "JoinFeatureOperation", "d2"),
    ];
    let mut doc = Document::new(replay_kernel());
    let dir = mitcad_model::testing::unique_temp_path("learn-suppressed");
    let options = Options {
        learn: Some(crate::learn::LearnOptions {
            dir: dir.clone(),
            path: None,
        }),
        ..Options::default()
    };
    let report = import_design(&mut doc, &timeline_dump(items), &mut NoGeometry, &options);
    let lines: Vec<Value> = std::fs::read_dir(dir.join("unsettled"))
        .unwrap()
        .flat_map(|e| {
            std::fs::read_to_string(e.unwrap().path())
                .unwrap()
                .lines()
                .map(|s| serde_json::from_str::<Value>(s).unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    let text = report.text();
    // The join: parametric, not checked, suppressed.
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.verified, None, "{text}");
    assert_eq!(item.input_provenance, Some(InputProvenance::Unknown));
    let learned = lines.iter().find(|line| line["item"] == 2).unwrap();
    assert_eq!(learned["status"], "unsettled");
    assert_eq!(learned["answer"]["input_provenance"], "unknown");
    assert_eq!(learned["answer"]["defs"][0]["type"], "extrude");
    assert_eq!(item.note.as_deref(), Some(SUPPRESSED_UNCHECKED), "{text}");
    assert_eq!(item.features.len(), 1, "{text}");
    let uid: FeatureUid = item.features[0].parse().unwrap();
    assert!(doc.feature(uid).unwrap().suppressed, "{text}");
    let entry = timeline_item(&doc, "Extrude2");
    assert_eq!(entry["type"], "extrude", "{entry}");
    assert_eq!(entry["status"], "suppressed", "{entry}");
    // The fillet: a placeholder with the reason.
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Skipped, "{text}");
    assert_eq!(item.input_provenance, None);
    assert!(
        item.note.as_deref().is_some_and(
            |n| n.starts_with("suppressed in the file; its definition did not come in")
        ),
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "Fillet1")["type"], "placeholder");
    assert_eq!(
        report.suppressed,
        SuppressedReport {
            suppressed_as_features: 1,
            suppressed_as_placeholders: 1,
            // The fillet (`010000`).
            suppressed_indirectly: 1,
            ..SuppressedReport::default()
        }
    );
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.ends_with("(suppressed through an item it depends on)")),
        "{text}"
    );
    assert!(
        text.contains("(1 of them through another suppressed item)"),
        "{text}"
    );
    assert!(
        text.contains("suppressed in the file: 1 modeling items as suppressed features, 1 as"),
        "{text}"
    );
    // The bodies are the file's: the join after it is the last item.
    assert_eq!(report.items[4].outcome, Outcome::Parametric, "{text}");
    assert_eq!(doc.bodies().len(), 1, "{text}");
    let block = volume(&doc);
    assert!(
        (block
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                extrude(4, 0, "JoinFeatureOperation", "d2")
            ]))
        .abs()
            < 1e-9,
        "{block}: {text}"
    );
    // Unsuppressed, it builds: the block 30 mm high, its note still there
    // (not checked) as information (mitcad#1040).
    doc.set_suppressed(uid, false).unwrap();
    let entry = timeline_item(&doc, "Extrude2");
    assert_eq!(entry["status"], "ok", "{entry}");
    assert_eq!(entry["level"], "info", "{entry}");
    assert_eq!(
        entry["import"], "Suppressed in the file; not checked against the file's history",
        "{entry}"
    );
    let unsuppressed = volume(&doc);
    assert!(
        (unsuppressed
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                suppressed_extrude(2, 0, "JoinFeatureOperation", 30.0, "000000"),
                extrude(4, 0, "JoinFeatureOperation", "d2")
            ]))
        .abs()
            < 1e-9,
        "{unsuppressed}: {text}"
    );
}

#[test]
fn items_suppressed_in_a_row_are_built_on_each_other_and_suppressed_together() {
    // A sketch and its extrusion, both suppressed in the file (the
    // extrusion needs the sketch built), a second suppressed join, then a
    // join that is not suppressed.
    let mut sketch = rectangle_sketch(2);
    sketch["_f3d"] = json!({"result_no": -1, "flags": "000100"});
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        sketch,
        suppressed_extrude(3, 2, "JoinFeatureOperation", 30.0, "010000"),
        suppressed_extrude(4, 0, "JoinFeatureOperation", 50.0, "010000"),
        extrude(5, 0, "JoinFeatureOperation", "d2"),
    ];
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let text = report.text();
    for i in [2, 3, 4] {
        let uid: FeatureUid = report.items[i].features[0].parse().unwrap();
        assert!(doc.feature(uid).unwrap().suppressed, "{i}: {text}");
    }
    assert!(
        report.items[2]
            .note
            .as_deref()
            .is_some_and(|n| n.ends_with("suppressed in the file")),
        "{text}"
    );
    // (The sketch came in partly: its note says both.)
    let sketch = timeline_item(&doc, "Sketch3");
    assert_eq!(sketch["status"], "suppressed", "{sketch}");
    assert!(
        sketch["import"]
            .as_str()
            .is_some_and(|e| e.ends_with("; suppressed in the file")),
        "{sketch}"
    );
    assert_eq!(report.suppressed.suppressed_as_features, 2, "{text}");
    assert_eq!(report.items[5].outcome, Outcome::Parametric, "{text}");
    let block = volume(&doc);
    assert!(
        (block
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                extrude(5, 0, "JoinFeatureOperation", "d2")
            ]))
        .abs()
            < 1e-9,
        "{block}: {text}"
    );
    assert!(report.warnings.is_empty(), "{text}");
    // The sketch and the first extrusion unsuppressed: it builds.
    for i in [2, 3] {
        let uid: FeatureUid = report.items[i].features[0].parse().unwrap();
        doc.set_suppressed(uid, false).unwrap();
    }
    assert_eq!(timeline_item(&doc, "Extrude3")["level"], "info");
    let unsuppressed = volume(&doc);
    assert!(
        (unsuppressed
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                rectangle_sketch(2),
                suppressed_extrude(3, 2, "JoinFeatureOperation", 30.0, "000000"),
                extrude(5, 0, "JoinFeatureOperation", "d2")
            ]))
        .abs()
            < 1e-9,
        "{unsuppressed}: {text}"
    );
}

#[test]
fn a_suppressed_item_takes_no_guess() {
    // Two fillets whose edges are not decoded, the first suppressed in the
    // file; the history's state after the second lost an edge of the block.
    // The second takes that edge, a guess its state checks. The first, for
    // which it is the same guess, stays a placeholder: nothing could check
    // it there.
    let kernel = || MockKernel {
        edge_points: true,
        edges_bound: true,
        ..replay_kernel()
    };
    let block_items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    // The file's states: the block, and the block with the edge rounded
    // (the edge named by its middle and length, in cm).
    let state = |items: Vec<Value>| {
        let mut file = Document::new(kernel());
        import_design(
            &mut file,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        shapes(&file)
    };
    let block = state(block_items.clone());
    let (a, b) = block[0].edges[0].clone();
    let mut named = fillet_item(2);
    named["detail"]["edgeSets"][0]["edges"] = json!([{"kind": "edge", "length": 0.1,
        "mid_point": edge_point(&a, &b).map(|x| x / 10.0)}]);
    let mut rounding = block_items.clone();
    rounding.push(named);
    let rounded = state(rounding);
    assert_ne!(rounded, block, "the file's rounding was not made");

    let mut suppressed = fillet_item(2);
    suppressed["isSuppressed"] = json!(true);
    let mut second = fillet_item(3);
    second["name"] = json!("Fillet2");
    let mut items = block_items;
    items.extend([suppressed, second]);
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), block, rounded],
        items: HashMap::from([(1, 1), (3, 2)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    let text = report.text();
    // There is a guess: the second fillet's, checked.
    assert_eq!(report.items[3].outcome, Outcome::Parametric, "{text}");
    assert_eq!(report.items[3].verified, Some(true), "{text}");
    assert_eq!(
        report.items[3].input_provenance,
        Some(InputProvenance::Inferred),
        "{text}"
    );
    // The suppressed one does not take it, nor work it out.
    assert_eq!(report.items[2].outcome, Outcome::Skipped, "{text}");
    assert!(report.items[2].features.is_empty(), "{text}");
    assert!(
        report.items[2]
            .note
            .as_deref()
            .is_some_and(|n| n.contains("its edges were not decoded")),
        "{text}"
    );
    assert_eq!(report.suppressed.suppressed_as_placeholders, 1, "{text}");
    assert_eq!(timeline_item(&doc, "Fillet1")["status"], "suppressed");
}

/// An extrusion after the timeline marker in the file.
fn rolled_back_extrude(index: i64, sketch: i64, operation: &str, mm: f64) -> Value {
    let mut item = suppressed_extrude(index, sketch, operation, mm, "000000");
    item["isRolledBack"] = json!(true);
    item
}

#[test]
fn items_after_the_file_marker_come_in_as_features_after_the_marker() {
    // The block, a join 30 mm long and a fillet whose edges are not
    // decoded, both after the file's marker.
    let mut fillet = fillet_item(3);
    fillet["isRolledBack"] = json!(true);
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        rolled_back_extrude(2, 0, "JoinFeatureOperation", 30.0),
        fillet,
    ];
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let text = report.text();
    // The join: a feature, not checked, after the marker.
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.verified, None, "{text}");
    assert_eq!(item.note.as_deref(), Some(ROLLED_BACK_UNCHECKED), "{text}");
    let entry = timeline_item(&doc, "Extrude2");
    assert_eq!(entry["type"], "extrude", "{entry}");
    assert_eq!(entry["status"], "rolled_back", "{entry}");
    // The fillet: a placeholder with the reason.
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Skipped, "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.starts_with("rolled back in the file")
                && n.contains("its definition did not come in")),
        "{text}"
    );
    assert_eq!(
        report.suppressed,
        SuppressedReport {
            rolled_back_as_features: 1,
            rolled_back_as_placeholders: 1,
            ..SuppressedReport::default()
        }
    );
    assert!(
        text.contains("rolled back in the file: 1 modeling items as features after the marker"),
        "{text}"
    );
    // The marker is before the join: the sketch and the block.
    assert_eq!(doc.marker(), 2, "{text}");
    assert_eq!(doc.bodies().len(), 1, "{text}");
    let block = volume(&doc);
    assert!(
        (block
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            ]))
        .abs()
            < 1e-9,
        "{block}: {text}"
    );
    // Moved past it, the join builds: the block 30 mm high.
    let features = doc.features().count();
    doc.set_marker(features).unwrap();
    let joined = volume(&doc);
    assert!(
        (joined
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                suppressed_extrude(2, 0, "JoinFeatureOperation", 30.0, "000000"),
            ]))
        .abs()
            < 1e-9,
        "{joined}: {text}"
    );
}

#[test]
fn a_rolled_back_fillet_without_history_finds_its_edge_by_its_stored_curve() {
    // (mitcad#3987) A design that keeps no history states: the decoder
    // finds the edge of a fillet after the file's marker in no state, so
    // the input has no middle or length, only the curve it stores.
    let block_items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(block_items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (a, b) = shapes(&reference)[0].edges[0].clone();
    let p = edge_point(&a, &b);
    // The mock's edge: 1 mm long along X about its point (cm stored).
    let line = json!({"type": "Line3D",
        "startPoint": [(p[0] - 0.5) / 10.0, p[1] / 10.0, p[2] / 10.0],
        "endPoint": [(p[0] + 0.5) / 10.0, p[1] / 10.0, p[2] / 10.0]});
    let entities = json!([[{"tag": "3", "kind": 0, "ops": [301]}],
                          [{"tag": "4", "kind": 0, "ops": [301]}]]);
    let import = |curves: Value| {
        let edge = json!({"kind": "edge", "_f3d": {"object_id": 77, "recipe": "edge",
            "entities": entities,
            "found": "suppressed in the file: no ASM history of its component holds a state before it",
            "curves": curves}});
        let set = json!({"_type": "ConstantRadiusFilletEdgeSet",
            "radius": param("d5", "2 mm", 0.2, "mm"), "isTangentChain": false,
            "continuity": "TangentSurfaceContinuityType", "edges": [edge]});
        let fillet = json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
            "isRolledBack": true,
            "detail": {"isRollingBallCorner": true, "edgeSets": [set]}});
        let mut items = block_items.clone();
        items.push(fillet);
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report)
    };
    // With the stored curve: the fillet with its definition, after the
    // marker, its edge read.
    let (doc, report) = import(json!([line]));
    let text = report.text();
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.verified, None, "{text}");
    assert_eq!(item.input_provenance, Some(InputProvenance::Read), "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.starts_with(ROLLED_BACK_UNCHECKED)),
        "{text}"
    );
    assert_eq!(
        report.suppressed,
        SuppressedReport {
            rolled_back_as_features: 1,
            ..SuppressedReport::default()
        },
        "{text}"
    );
    let entry = timeline_item(&doc, "Fillet1");
    assert_eq!(entry["type"], "fillet", "{entry}");
    assert_eq!(entry["status"], "rolled_back", "{entry}");
    assert_eq!(doc.marker(), 2, "{text}");
    // Without it the decoder's failure stays the reason of a placeholder.
    let (doc, report) = import(json!([]));
    let text = report.text();
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Skipped, "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("edge set 0, input 0: decoder_unresolved")),
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "Fillet1")["type"], "placeholder");
}

#[test]
fn a_rolled_back_fillet_without_history_finds_its_edge_by_its_side_faces() {
    // (mitcad#3998) A design without history states whose sketch was
    // edited after the fillet was last computed: the curve the fillet's
    // input stores lies where the body has no edge any more. Its two faces
    // are named by tags of the extrusion's operation 301, which the
    // extrusion's side face names give as the faces swept from the
    // sketch's c0 and c1.
    let import = |names: bool| {
        let mut extrusion = extrude(1, 0, "NewBodyFeatureOperation", "d2");
        if names {
            extrusion["_f3d"]["ops"] = json!([301]);
            extrusion["detail"]["_f3d_side_faces"] = json!([
                {"tag": "3", "id": "c0", "sketch_timeline_index": 0},
                {"tag": "4", "id": "c1", "sketch_timeline_index": 0},
                {"tag": "5", "id": "c2", "sketch_timeline_index": 0},
                {"tag": "6", "id": "c3", "sketch_timeline_index": 0}
            ]);
        }
        // The edge as it was: 1 mm along X, far from the block (cm).
        let line = json!({"type": "Line3D", "startPoint": [10.0, 10.0, 10.0],
                          "endPoint": [10.1, 10.0, 10.0]});
        let edge = json!({"kind": "edge", "_f3d": {"object_id": 77, "recipe": "edge",
            "entities": [[{"tag": "3", "kind": 0, "ops": [301]}],
                         [{"tag": "4", "kind": 0, "ops": [301]}]],
            "found": "suppressed in the file: no ASM history of its component holds a state before it",
            "producer": 1, "body_index": 0,
            "curves": [line]}});
        let set = json!({"_type": "ConstantRadiusFilletEdgeSet",
            "radius": param("d5", "2 mm", 0.2, "mm"), "isTangentChain": false,
            "continuity": "TangentSurfaceContinuityType", "edges": [edge]});
        let fillet = json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
            "isRolledBack": true,
            "detail": {"isRollingBallCorner": true, "edgeSets": [set]}});
        let items = vec![rectangle_sketch(0), extrusion, fillet];
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report)
    };
    // By the names: the edge between the side faces of c0 and c1 (the
    // sketch's c5 and c6 in MitCad), read, after the marker.
    let (doc, report) = import(true);
    let text = report.text();
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.input_provenance, Some(InputProvenance::Read), "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.starts_with(ROLLED_BACK_UNCHECKED)),
        "{text}"
    );
    let entry = timeline_item(&doc, "Fillet1");
    assert_eq!(entry["type"], "fillet", "{entry}");
    assert_eq!(entry["status"], "rolled_back", "{entry}");
    let query = json!({"query": "feature", "uid": "F3"}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    assert_eq!(
        answer["def"]["sets"][0]["edges"],
        json!(["E{F2:side(c5[c8,c6])|F2:side(c6[c5,c7])}"]),
        "{answer}"
    );
    // Without the names only the stored curve is left, and the replay has
    // no edge there.
    let (doc, report) = import(false);
    let text = report.text();
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Skipped, "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("edge set 0, input 0: missing_in_replay")),
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "Fillet1")["type"], "placeholder");
}

#[test]
fn a_rolled_back_item_before_an_item_that_is_not_comes_in_as_before() {
    // (A component inserted from another design comes after the root's last
    // item, which is not rolled back: no marker.)
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        rolled_back_extrude(2, 0, "JoinFeatureOperation", 30.0),
        extrude(3, 0, "JoinFeatureOperation", "d2"),
    ];
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.suppressed, SuppressedReport::default(), "{text}");
    assert_eq!(doc.marker(), doc.features().count(), "{text}");
}

#[test]
fn a_rolled_back_fillet_whose_stored_curve_is_stale_finds_its_edge_by_its_names() {
    // (mitcad#4003) A design without history states whose fillets after
    // the marker store the curves they had when last computed: one of them
    // no longer lies on the body (the design was edited before the marker
    // afterwards). Its names are read against the replay: the other
    // fillets' curves pair the block's faces with the file's names.
    let block_items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(block_items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference)[0].clone();
    let role = |r: &str| block.faces.iter().find(|f| f.role == r).unwrap().clone();
    let (start, end) = (role("start"), role("end"));
    // The sides in their order round the profile.
    let sides: Vec<mitcad_model::FaceName> = block
        .faces
        .iter()
        .filter(|f| f.role == "side")
        .cloned()
        .collect();
    assert_eq!(sides.len(), 4);
    // The mock's edge between two faces: 1 mm long along X about its point
    // (cm stored).
    let line = |a: &mitcad_model::FaceName, b: &mitcad_model::FaceName| {
        let p = edge_point(a, b);
        json!({"type": "Line3D",
            "startPoint": [(p[0] - 0.5) / 10.0, p[1] / 10.0, p[2] / 10.0],
            "endPoint": [(p[0] + 0.5) / 10.0, p[1] / 10.0, p[2] / 10.0]})
    };
    // A curve nowhere on the block.
    let stale = json!({"type": "Line3D", "startPoint": [100.0, 100.0, 100.0],
        "endPoint": [100.1, 100.0, 100.0]});
    // The file's names of the block's faces: start 1, end 2, the sides 3 to 6.
    let fillet = |index: i64, n: u32, tags: [&str; 2], curve: Value| {
        let entities = json!([[{"tag": tags[0], "kind": 0, "ops": [301]}],
                              [{"tag": tags[1], "kind": 0, "ops": [301]}]]);
        let edge = json!({"kind": "edge", "_f3d": {"object_id": 70 + index, "recipe": "edge",
            "entities": entities,
            "found": "suppressed in the file: no ASM history of its component holds a state before it",
            "curves": [curve]}});
        let set = json!({"_type": "ConstantRadiusFilletEdgeSet",
            "radius": param(&format!("d{}", 4 + index), "2 mm", 0.2, "mm"),
            "isTangentChain": false,
            "continuity": "TangentSurfaceContinuityType", "edges": [edge]});
        json!({"index": index, "name": format!("Fillet{n}"), "objectType": "FilletFeature",
            "isRolledBack": true,
            "detail": {"isRollingBallCorner": true, "edgeSets": [set]}})
    };
    let import = |with_caps: bool| {
        let mut items = block_items.clone();
        items.push(fillet(2, 1, ["3", "4"], line(&sides[0], &sides[1])));
        // The stale one: between the sides 5 and 6.
        items.push(fillet(3, 2, ["5", "6"], stale.clone()));
        items.push(fillet(4, 3, ["4", "5"], line(&sides[1], &sides[2])));
        if with_caps {
            items.push(fillet(5, 4, ["1", "3"], line(&start, &sides[0])));
            items.push(fillet(6, 5, ["2", "3"], line(&end, &sides[0])));
        }
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report)
    };
    // 3 is the side both of its pairs share, 4 and 5 follow, 1 and 2 are
    // the caps: 6 is the one face of the extrusion left next to 5.
    let (doc, report) = import(true);
    let text = report.text();
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.input_provenance, Some(InputProvenance::Read), "{text}");
    let entry = doc.features().find(|f| f.name == "Fillet2").unwrap();
    let mitcad_model::FeatureDef::Fillet(def) = &entry.def else {
        panic!("Fillet2 is no fillet: {text}");
    };
    assert_eq!(
        def.sets[0].edges,
        vec![mitcad_model::EdgeName::new(
            sides[2].clone(),
            sides[3].clone()
        )],
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "Fillet2")["status"], "rolled_back");
    for k in [2, 4, 5, 6] {
        assert_eq!(report.items[k].outcome, Outcome::Parametric, "{text}");
    }
    // Without the caps' pairs, 6 may be a cap or the next side: the stale
    // fillet stays a placeholder with its reason.
    let (doc, report) = import(false);
    let text = report.text();
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Skipped, "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("edge set 0, input 0: missing_in_replay")),
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "Fillet2")["type"], "placeholder");
}

/// A rectangle as `rectangle_sketch`'s, 10 mm beside it: from (50, 0) mm.
fn rectangle_beside(index: i64) -> Value {
    let mut sketch = rectangle_sketch(index);
    for point in sketch["detail"]["points"].as_array_mut().unwrap() {
        let x = point["xyz"][0].as_f64().unwrap();
        point["xyz"][0] = json!(x + 5.0);
    }
    sketch
}

/// A cut suppressed in the file into the material of a join suppressed
/// before it, whose run a sketch that is not suppressed closed
/// (mitcad#4177: a reported design's suppressed cut into the material of
/// two suppressed revolutions after its sketch): on the bodies without the
/// join the cut cuts into no body; with the join built again it builds, and
/// both come in suppressed with their definitions, suppressed together.
#[test]
fn a_suppressed_cut_into_a_suppressed_join_before_its_sketch_comes_in_with_it() {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        rectangle_beside(2),
        // The join beside the block, suppressed in the file.
        suppressed_extrude(3, 2, "JoinFeatureOperation", 30.0, "000100"),
        // A sketch that is not suppressed: it closes the join's run.
        rectangle_sketch(4),
        // The cut beside the block, into the join's material only.
        suppressed_extrude(5, 2, "CutFeatureOperation", 5.0, "000100"),
        extrude(6, 0, "JoinFeatureOperation", "d2"),
    ];
    let kernel = replay_kernel();
    // (A cut whose tool's bounds miss a body's cuts into no body.)
    kernel.cuts_by_bounds.set(true);
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let text = report.text();
    for i in [3, 5] {
        let item = &report.items[i];
        assert_eq!(item.outcome, Outcome::Parametric, "{i}: {text}");
        assert!(
            item.note
                .as_deref()
                .is_some_and(|n| n.starts_with(SUPPRESSED_UNCHECKED)),
            "{i}: {text}"
        );
        let uid: FeatureUid = item.features[0].parse().unwrap();
        assert!(doc.feature(uid).unwrap().suppressed, "{i}: {text}");
    }
    assert_eq!(timeline_item(&doc, "Extrude5")["type"], "extrude");
    assert_eq!(report.suppressed.suppressed_as_features, 2, "{text}");
    assert_eq!(report.suppressed.suppressed_as_placeholders, 0, "{text}");
    assert_eq!(report.items[6].outcome, Outcome::Parametric, "{text}");
    assert!(report.warnings.is_empty(), "{text}");
    // The bodies as without the suppressed join and cut.
    let block = volume(&doc);
    assert!(
        (block
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                extrude(6, 0, "JoinFeatureOperation", "d2")
            ]))
        .abs()
            < 1e-9,
        "{block}: {text}"
    );
    // Both unsuppressed: the cut builds on the join.
    for i in [3, 5] {
        let uid: FeatureUid = report.items[i].features[0].parse().unwrap();
        doc.set_suppressed(uid, false).unwrap();
    }
    let cut = timeline_item(&doc, "Extrude5");
    assert_eq!(cut["status"], "ok", "{cut}");
}

/// The same cut without the join before it: it cuts into no body on any
/// bodies the import has, and stays a placeholder with the reason.
#[test]
fn a_suppressed_cut_that_cuts_into_no_body_stays_a_placeholder() {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        rectangle_beside(2),
        suppressed_extrude(3, 2, "CutFeatureOperation", 5.0, "000100"),
        extrude(4, 0, "JoinFeatureOperation", "d2"),
    ];
    let kernel = replay_kernel();
    kernel.cuts_by_bounds.set(true);
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.items[3].outcome, Outcome::Skipped, "{text}");
    assert!(
        report.items[3]
            .note
            .as_deref()
            .is_some_and(|n| n.contains("does not cut into any participant body")),
        "{text}"
    );
    assert_eq!(report.suppressed.suppressed_as_placeholders, 1, "{text}");
}

/// The suppressed join and cut of
/// `a_suppressed_cut_into_a_suppressed_join_before_its_sketch_comes_in_with_it`
/// naming their participant body by its record alone (mitcad#4207: a
/// reported design's suppressed revolutions and cut), with a second body
/// apart so that the block is not all bodies (participants that name every
/// body are left out of the definition). The history holds no state with
/// the join: the record's stored body is the block as it was before it.
/// The join finds the block by it; the cut, tried with the join built,
/// finds no body of the replay with the block's stored measures any more,
/// and takes the body the join found by the same record in the same state,
/// which the join built on: the cut's participant is read.
#[test]
fn a_suppressed_cut_finds_its_body_by_its_record_where_a_suppressed_join_built_on_it() {
    let block = |entity: u64| json!([{"kind": "body", "objectType": "BRepBody", "_f3d": {"body_entity": entity}}]);
    // The rectangle of `rectangle_sketch`, `dx` (cm) along x.
    let shifted = |index: i64, dx: f64| {
        let mut sketch = rectangle_sketch(index);
        for point in sketch["detail"]["points"].as_array_mut().unwrap() {
            let x = point["xyz"][0].as_f64().unwrap();
            point["xyz"][0] = json!(x + dx);
        }
        sketch
    };
    // A new body `mm` long. The test kernel measures a body by its shape
    // alone, not by its place (every centre at the origin): bodies of
    // other lengths, so that the block's record fits the block only.
    let body = |index: i64, sketch: i64, mm: f64| {
        let name = format!("d{}", 10 + index);
        let mut item = extrude(index, sketch, "NewBodyFeatureOperation", &name);
        item["detail"]["extentOne"]["distance"] =
            param(&name, &format!("{mm} mm"), mm / 10.0, "mm");
        item
    };
    let mut join = suppressed_extrude(5, 4, "JoinFeatureOperation", 30.0, "000100");
    join["detail"]["participantBodies"] = block(300);
    let mut cut = suppressed_extrude(7, 4, "CutFeatureOperation", 5.0, "000100");
    cut["detail"]["participantBodies"] = block(300);
    // The block (F2.b0), a body far from it (F4.b0), then the suppressed
    // join and cut beside the block, and a third body after them; the
    // history's states are those of the items that are not suppressed.
    let built = |upto: usize| {
        vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            shifted(2, 20.0),
            body(3, 2, 20.0),
            shifted(4, 40.0),
            body(5, 4, 40.0),
        ][..upto]
            .to_vec()
    };
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        shifted(2, 20.0),
        body(3, 2, 20.0),
        rectangle_beside(4),
        join,
        shifted(6, 40.0),
        cut,
        body(8, 6, 40.0),
    ];
    // The history's states: the block after item 1, with the far body
    // after item 3, with the third body after item 8 (the suppressed items
    // have none). Stored bodies by their ids: the block #0, the far body
    // #2, the third body #5.
    let shapes_of = |items: Vec<Value>| {
        let mut doc = Document::new(replay_kernel());
        import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        shapes(&doc)
    };
    let geometry = TestGeometry {
        states: vec![
            shapes_of(built(2)),
            shapes_of(built(4)),
            shapes_of(built(6)),
        ],
        items: HashMap::from([(1, 0), (3, 1), (8, 2)]),
        ids: true,
        ..TestGeometry::default()
    };
    let mut source = serde_json::to_value(timeline_dump(items)).unwrap();
    source["_f3d"] = json!({"appearance": {"bodies": [
        {"entity": 300, "name": "Body1", "blob": "BREP.test.smbh", "record": 0},
        {"entity": 301, "name": "Body2", "blob": "BREP.test.smbh", "record": 2},
        {"entity": 302, "name": "Body3", "blob": "BREP.test.smbh", "record": 5}
    ]}});
    let kernel = replay_kernel();
    kernel.cuts_by_bounds.set(true);
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &dump(source),
        &mut super::body_tests::RecordGeometry(geometry),
        &Options::default(),
    );
    let text = report.text();
    let def = |at: usize| -> Value {
        let uid = report.items[at]
            .features
            .first()
            .cloned()
            .unwrap_or_default();
        serde_json::from_str::<Value>(
            &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
                .unwrap(),
        )
        .unwrap()["def"]
            .clone()
    };
    for i in [5, 7] {
        assert_eq!(report.items[i].outcome, Outcome::Parametric, "{i}: {text}");
        assert_eq!(def(i)["participants"], json!(["F2.b0"]), "{i}: {text}");
    }
    assert_eq!(report.suppressed.suppressed_as_features, 2, "{text}");
}

#[test]
fn a_rolled_back_pattern_repeats_a_rolled_back_fillet_on_its_copies() {
    // (mitcad#4026) A design without history whose marker is before a
    // fillet on the block's first edge (found by its stored curve, as in
    // mitcad#3987) and a circular pattern of the block's extrusion and the
    // fillet, both rolled back. The pattern repeats the fillet on its
    // copies (mitcad#105), as when the replay builds both, its inputs read;
    // before, the rolled-back fillet was not known as a fillet to repeat
    // and the pattern came in with the extrusion alone (inputs inferred).
    let block_items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(block_items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (a, b) = shapes(&reference)[0].edges[0].clone();
    let p = edge_point(&a, &b);
    // The mock's edge: 1 mm long along X about its point (cm stored).
    let line = json!({"type": "Line3D",
        "startPoint": [(p[0] - 0.5) / 10.0, p[1] / 10.0, p[2] / 10.0],
        "endPoint": [(p[0] + 0.5) / 10.0, p[1] / 10.0, p[2] / 10.0]});
    let edge = json!({"kind": "edge", "_f3d": {"object_id": 77, "recipe": "edge",
        "entities": [[{"tag": "3", "kind": 0, "ops": [301]}],
                     [{"tag": "4", "kind": 0, "ops": [301]}]],
        "found": "suppressed in the file: no ASM history of its component holds a state before it",
        "curves": [line]}});
    let set = json!({"_type": "ConstantRadiusFilletEdgeSet",
        "radius": param("d5", "2 mm", 0.2, "mm"), "isTangentChain": false,
        "continuity": "TangentSurfaceContinuityType", "edges": [edge]});
    let mut items = block_items;
    items.push(
        json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
        "isRolledBack": true,
        "detail": {"isRollingBallCorner": true, "edgeSets": [set]}}),
    );
    items.push(
        json!({"index": 3, "name": "C-Pattern1", "objectType": "CircularPatternFeature",
        "isRolledBack": true,
        "detail": {"inputEntities": [
                       {"kind": "feature", "objectType": "ExtrudeFeature", "name": "Extrude1",
                        "timeline_index": 1},
                       {"kind": "feature", "objectType": "FilletFeature", "name": "Fillet1",
                        "timeline_index": 2}],
                   "patternEntityType": "FeaturesPatternType",
                   "axis": {"kind": "construction_axis", "name": "Z", "origin": "Z"},
                   "quantity": param("d6", "2", 2.0, ""),
                   "totalAngle": param("d7", "360 deg", std::f64::consts::TAU, "deg"),
                   "isSymmetric": false,
                   "patternComputeOption": "IdenticalPatternCompute",
                   "suppressedElementsIds": []}}),
    );
    let mut dump = timeline_dump(items);
    for (name, expression, unit) in [("d6", "2", ""), ("d7", "360 deg", "deg")] {
        dump.parameters
            .as_mut()
            .unwrap()
            .model
            .as_mut()
            .unwrap()
            .push(
                serde_json::from_value(
                    json!({"name": name, "expression": expression, "unit": unit}),
                )
                .unwrap(),
            );
    }
    let mut doc = Document::new(MockKernel {
        edge_points: true,
        ..replay_kernel()
    });
    let report = import_design(&mut doc, &dump, &mut NoGeometry, &Options::default());
    let text = report.text();
    let fillet = &report.items[2];
    assert_eq!(fillet.outcome, Outcome::Parametric, "{text}");
    let pattern = &report.items[3];
    assert_eq!(pattern.outcome, Outcome::Parametric, "{text}");
    assert_eq!(pattern.verified, None, "{text}");
    assert_eq!(
        pattern.input_provenance,
        Some(InputProvenance::Read),
        "{text}"
    );
    assert!(
        pattern
            .note
            .as_deref()
            .is_some_and(|n| n.starts_with(ROLLED_BACK_UNCHECKED)
                && n.contains("its fillets and chamfers repeated on the copies")),
        "{text}"
    );
    assert_eq!(
        report.suppressed,
        SuppressedReport {
            rolled_back_as_features: 2,
            ..SuppressedReport::default()
        },
        "{text}"
    );
    let def: Value = serde_json::from_str::<Value>(
        &doc.query(&format!(
            r#"{{"query": "feature", "uid": "{}"}}"#,
            pattern.features[0]
        ))
        .unwrap(),
    )
    .unwrap()["def"]
        .clone();
    // The fillet among the objects.
    assert_eq!(
        def["objects"],
        json!({"type": "features", "features": [
            report.items[1].features[0].clone(),
            fillet.features[0].clone()
        ]}),
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "C-Pattern1")["status"], "rolled_back");
    // Past the marker, the copy of the block gets the fillet's copy, named
    // after the pattern.
    let features = doc.features().count();
    doc.set_marker(features).unwrap();
    let prefix = format!("{}:fillet(", pattern.features[0]);
    assert!(
        shapes(&doc)
            .iter()
            .any(|s| s.faces.iter().any(|f| f.to_string().starts_with(&prefix))),
        "{:?}: {text}",
        shapes(&doc)
    );
}

/// A thread suppressed in the file through the extrusion it depends on
/// (mitcad#4532: a reported plate's tapped holes, whose cut is suppressed).
/// No state of the file holds the extrusion's faces, so the decoder gives
/// the thread's face by its names only: the side face the extrusion's
/// operation 314 named 4, swept from the sketch's c0. With the extrusion's
/// closed run built again the name leads to the extrusion's side face, and
/// the thread comes in suppressed with its definition on it. Without the
/// extrusion's side face names it stays a placeholder whose note says why.
#[test]
fn a_thread_suppressed_through_its_extrusion_finds_its_face_by_its_name() {
    let import = |names: bool| {
        let mut plate = extrude(1, 0, "NewBodyFeatureOperation", "d2");
        plate["_f3d"]["ops"] = json!([301, 302]);
        let mut pin = suppressed_extrude(3, 2, "NewBodyFeatureOperation", 10.0, "000100");
        pin["_f3d"]["ops"] = json!([314, 315]);
        if names {
            pin["detail"]["_f3d_side_faces"] =
                json!([{"tag": "4", "id": "c0", "sketch_timeline_index": 2}]);
        }
        let info = json!({"_type": "ThreadInfo", "threadType": "ISO Metric profile",
            "threadDesignation": "M10x1.5", "threadClass": "6g", "isInternal": false});
        let mut thread = thread_item(5, info, true, 1.0, [0.0; 3]);
        thread["detail"]["inputCylindricalFaces"] = json!([{
            "kind": "face", "objectType": "BRepFace",
            "_f3d": {"recipe": "bounded_face",
                     "entities": [[{"tag": "4", "kind": 0, "ops": [314]}],
                                  [{"tag": "1", "kind": 0, "ops": [301]}],
                                  [{"tag": "2", "kind": 0, "ops": [301]}]],
                     "found": "the face is not in the history state"}}]);
        thread["_f3d"] = json!({"result_no": -1, "flags": "010000", "ops": [316]});
        let items = vec![
            rectangle_sketch(0),
            plate,
            circle_sketch(2),
            pin,
            // A sketch that is not suppressed closes the extrusion's run.
            rectangle_sketch(4),
            thread,
        ];
        let mut doc = Document::new(MockKernel {
            face_listing: true,
            ..replay_kernel()
        });
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report)
    };
    let (mut doc, report) = import(true);
    let text = report.text();
    let thread = &report.items[5];
    assert_eq!(thread.outcome, Outcome::Parametric, "{text}");
    assert!(
        thread
            .note
            .as_deref()
            .is_some_and(|n| n.starts_with(SUPPRESSED_UNCHECKED)),
        "{text}"
    );
    assert_eq!(report.suppressed.suppressed_as_features, 2, "{text}");
    assert_eq!(report.suppressed.suppressed_as_placeholders, 0, "{text}");
    assert_eq!(report.suppressed.suppressed_indirectly, 1, "{text}");
    let pin: FeatureUid = report.items[3].features[0].parse().unwrap();
    let uid: FeatureUid = thread.features[0].parse().unwrap();
    for f in [pin, uid] {
        assert!(doc.feature(f).unwrap().suppressed, "{f}: {text}");
    }
    let entry = timeline_item(&doc, "Thread5");
    assert_eq!(entry["type"], "thread", "{entry}");
    let query = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    let face = answer["def"]["faces"][0]["face"]
        .as_str()
        .unwrap_or_default();
    assert!(face.starts_with(&format!("{pin}:side(c")), "{answer}");
    assert!(report.warnings.is_empty(), "{text}");
    // Both unsuppressed, the thread builds on the extrusion's side face.
    doc.set_suppressed_many(&[pin, uid], false).unwrap();
    let entry = timeline_item(&doc, "Thread5");
    assert_eq!(entry["status"], "ok", "{entry}");

    // Without the names of the extrusion's side faces nothing leads to the
    // face: a placeholder, its note in words.
    let (doc, report) = import(false);
    let text = report.text();
    let thread = &report.items[5];
    assert_eq!(thread.outcome, Outcome::Skipped, "{text}");
    assert!(
        thread.note.as_deref().is_some_and(|n| n.contains(
            "no state stored in the file holds it, and no face built here is the one its name gives"
        ) && n
            .ends_with("(suppressed through an item it depends on)")),
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "Thread5")["type"], "placeholder");
}

/// A suppressed cut tried with a join suppressed before it built again,
/// where a join that is not suppressed between them fails on the joined
/// body (mitcad#4795: a reported design's suppressed join was retried
/// with a fillet suppressed 120 items before it built again, which rebuilt
/// every feature after the fillet for 114 to 190 s before it found that
/// they did not all build): the retry gives up at that join, the cut is
/// not tried there, and its placeholder's note says why in words.
#[test]
fn a_retry_with_the_closed_runs_built_again_gives_up_where_a_feature_fails() {
    let items = || {
        vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            rectangle_beside(2),
            // The join beside the block, suppressed in the file.
            suppressed_extrude(3, 2, "JoinFeatureOperation", 30.0, "000100"),
            // A sketch that is not suppressed closes the join's run.
            rectangle_sketch(4),
            // A join that is not suppressed, on the body the join before
            // it would change.
            extrude(5, 0, "JoinFeatureOperation", "d2"),
            // The cut beside the block, into the suppressed join's material
            // only.
            suppressed_extrude(6, 2, "CutFeatureOperation", 5.0, "000100"),
        ]
    };
    let import = |fail_targets: &[String]| {
        let kernel = replay_kernel();
        // (A cut whose tool's bounds miss a body's cuts into no body.)
        kernel.cuts_by_bounds.set(true);
        kernel
            .boolean_fail_targets
            .borrow_mut()
            .extend(fail_targets.iter().cloned());
        let mut doc = Document::new(kernel);
        let started = std::time::Instant::now();
        let report = import_design(
            &mut doc,
            &timeline_dump(items()),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report, started.elapsed())
    };
    // Where the join after the suppressed one builds on the joined body,
    // the cut comes in with the suppressed join (mitcad#4177).
    let (mut doc, report, _) = import(&[]);
    let text = report.text();
    assert_eq!(report.items[6].outcome, Outcome::Parametric, "{text}");
    assert_eq!(report.suppressed.suppressed_as_features, 2, "{text}");
    // The body the join after it takes when the suppressed join is built:
    // the booleans on it fail below.
    let join: FeatureUid = report.items[3].features[0].parse().unwrap();
    let after: FeatureUid = report.items[5].features[0].parse().unwrap();
    doc.set_suppressed(join, false).unwrap();
    let at = doc.features().position(|f| f.uid == after).unwrap();
    doc.set_marker(at).unwrap();
    let joined: Vec<String> = doc
        .bodies()
        .iter()
        .map(|b| b.shape.history.clone())
        .collect();
    assert!(!joined.is_empty());

    let (doc, report, time) = import(&joined);
    let text = report.text();
    let cut = &report.items[6];
    assert_eq!(cut.outcome, Outcome::Skipped, "{text}");
    let note = cut.note.as_deref().unwrap_or_default();
    assert!(
        note.contains("does not cut into any participant body")
            && note.ends_with(&format!("; {CLOSED_RUNS_BREAK}")),
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "Extrude6")["type"], "placeholder");
    // The suppressed join stays a suppressed feature with its definition,
    // and the join after it builds as before.
    let join = &report.items[3];
    assert_eq!(join.outcome, Outcome::Parametric, "{text}");
    let uid: FeatureUid = join.features[0].parse().unwrap();
    assert!(doc.feature(uid).unwrap().suppressed, "{text}");
    assert_eq!(report.items[5].outcome, Outcome::Parametric, "{text}");
    assert_eq!(timeline_item(&doc, "Extrude5")["status"], "ok");
    assert_eq!(report.suppressed.suppressed_as_features, 1, "{text}");
    assert_eq!(report.suppressed.suppressed_as_placeholders, 1, "{text}");
    assert!(report.warnings.is_empty(), "{text}");
    // The bodies as without the suppressed join and cut.
    assert!(
        (volume(&doc)
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
                extrude(5, 0, "JoinFeatureOperation", "d2"),
            ]))
        .abs()
            < 1e-9,
        "{text}"
    );
    // (A synthetic design of seven items on the mock kernel: well within
    // a second; the reported one's retry took minutes.)
    mitcad_test_time::assert_within("the import", time, std::time::Duration::from_secs(10));
}

/// The design of
/// `a_retry_with_the_closed_runs_built_again_gives_up_where_a_feature_fails`
/// with its suppressed cut in another component, Plate, into no body of its
/// own (mitcad#4795: a reported design's suppressed join into a lid was
/// retried with a fillet of the box suppressed 120 items before it built
/// again): the suppressed join of the root changes no body the cut reads,
/// so the cut is not tried with it built again; the join after it in the
/// root, which fails on the joined body, is not rebuilt, and the cut's
/// placeholder gives the reason its definition did not build.
#[test]
fn a_retry_with_the_closed_runs_leaves_out_those_in_components_the_item_does_not_read() {
    let owned = |mut item: Value, owner: u64| {
        item["_f3d"]["component"] = json!(owner);
        item
    };
    let items = || {
        vec![
            owned(rectangle_sketch(0), 3),
            owned(extrude(1, 0, "NewBodyFeatureOperation", "d2"), 3),
            owned(rectangle_beside(2), 3),
            // The join beside the root's block, suppressed in the file.
            owned(
                suppressed_extrude(3, 2, "JoinFeatureOperation", 30.0, "000100"),
                3,
            ),
            // A sketch that is not suppressed closes the join's run.
            owned(rectangle_sketch(4), 3),
            // A join that is not suppressed, on the body the suppressed
            // join would change.
            owned(extrude(5, 0, "JoinFeatureOperation", "d2"), 3),
            // Plate's block, and a cut beside it suppressed in the file.
            owned(rectangle_sketch(6), 10),
            owned(extrude(7, 6, "NewBodyFeatureOperation", "d2"), 10),
            owned(rectangle_beside(8), 10),
            owned(
                suppressed_extrude(9, 8, "CutFeatureOperation", 5.0, "000100"),
                10,
            ),
        ]
    };
    let dump = || {
        let mut value: Value = serde_json::to_value(timeline_dump(items())).unwrap();
        value["document"] = json!({"root_component": "Assembly"});
        value["components"] = json!([
            {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
            {"name": "Plate", "_f3d": {"object_id": 10}}]);
        value["occurrences"] = json!([
            {"component": "Plate", "_f3d": {"component_object": 10},
             "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0],
                           [0.0, 0.0, 0.0, 1.0]]}]);
        Dump::from_json(&value.to_string()).unwrap()
    };
    let import = |fail_targets: &[String]| {
        let kernel = replay_kernel();
        // (A cut whose tool's bounds miss a body's cuts into no body.)
        kernel.cuts_by_bounds.set(true);
        kernel
            .boolean_fail_targets
            .borrow_mut()
            .extend(fail_targets.iter().cloned());
        let mut doc = Document::new(kernel);
        let started = std::time::Instant::now();
        let report = import_design(&mut doc, &dump(), &mut NoGeometry, &Options::default());
        (doc, report, started.elapsed())
    };
    // The body the join after the suppressed one takes when that one is
    // built: the booleans on it fail below.
    let (mut doc, report, _) = import(&[]);
    let text = report.text();
    assert_eq!(
        report.items[9].component.as_deref(),
        Some("Plate"),
        "{text}"
    );
    assert_eq!(report.items[3].component, None, "{text}");
    let join: FeatureUid = report.items[3].features[0].parse().unwrap();
    let after: FeatureUid = report.items[5].features[0].parse().unwrap();
    doc.set_suppressed(join, false).unwrap();
    let at = doc.features().position(|f| f.uid == after).unwrap();
    doc.set_marker(at).unwrap();
    let joined: Vec<String> = doc
        .bodies()
        .iter()
        .map(|b| b.shape.history.clone())
        .collect();
    assert!(!joined.is_empty());

    let (doc, report, time) = import(&joined);
    let text = report.text();
    let cut = &report.items[9];
    assert_eq!(cut.outcome, Outcome::Skipped, "{text}");
    let note = cut.note.as_deref().unwrap_or_default();
    // (Built again, the join after the suppressed one would have failed:
    // the note would end with CLOSED_RUNS_BREAK.)
    assert!(
        note.contains("does not cut into any participant body")
            && !note.contains("items suppressed in the file before it"),
        "{text}"
    );
    let join = &report.items[3];
    assert_eq!(join.outcome, Outcome::Parametric, "{text}");
    let uid: FeatureUid = join.features[0].parse().unwrap();
    assert!(doc.feature(uid).unwrap().suppressed, "{text}");
    for i in [5, 7] {
        assert_eq!(report.items[i].outcome, Outcome::Parametric, "{i}: {text}");
    }
    assert_eq!(report.suppressed.suppressed_as_features, 1, "{text}");
    assert_eq!(report.suppressed.suppressed_as_placeholders, 1, "{text}");
    assert!(report.warnings.is_empty(), "{text}");
    mitcad_test_time::assert_within("the import", time, std::time::Duration::from_secs(10));
}

/// The root's design of
/// `a_retry_with_the_closed_runs_leaves_out_those_in_components_the_item_does_not_read`
/// with a lid component, Lid, whose fillet, suppressed in the file through
/// a join suppressed before it, rounds an edge that join would make: the
/// decoder found a face of the edge in no state of the lid's history, and
/// the replay has no such edge (mitcad#4929: a reported design's suppressed
/// lid fillet, no definition of which was translated, was retried with
/// the box's features from a fillet suppressed 120 items before it built
/// again, and a chamfer of the box went through over a hundred tries
/// until the check's limit). The root's suppressed join changes no body of
/// the lid, so the fillet is not tried with it built again: the join after
/// it in the root, which fails on the joined body, is not rebuilt, and the
/// fillet's placeholder gives the reason its edge was not found.
#[test]
fn a_retry_of_an_item_whose_named_edges_are_missing_leaves_out_other_components() {
    let owned = |mut item: Value, owner: u64| {
        item["_f3d"]["component"] = json!(owner);
        item
    };
    // The edge as the decoder gives it: its faces named by tags of an
    // operation the replay does not know, its stored curve nowhere on the
    // lid (cm), on the body the lid's block made.
    let line = json!({"type": "Line3D", "startPoint": [10.0, 10.0, 10.0],
                      "endPoint": [10.1, 10.0, 10.0]});
    let edge = json!({"kind": "edge", "_f3d": {"object_id": 77, "recipe": "edge",
        "entities": [[{"tag": "3", "kind": 0, "ops": [301]}],
                     [{"tag": "4", "kind": 0, "ops": [301]}]],
        "found": mitcad_f3d_design::inputs::NO_STATE_UNMADE_FACE,
        "producer": 7, "body_index": 0,
        "curves": [line]}});
    let set = json!({"_type": "ConstantRadiusFilletEdgeSet",
        "radius": param("d20", "2 mm", 0.2, "mm"), "isTangentChain": false,
        "continuity": "TangentSurfaceContinuityType", "edges": [edge]});
    // Suppressed through the join before it (state bytes `010000`).
    let fillet = json!({"index": 10, "name": "Fillet10", "objectType": "FilletFeature",
        "isSuppressed": true,
        "detail": {"isRollingBallCorner": true, "edgeSets": [set]},
        "_f3d": {"result_no": -1, "flags": "010000"}});
    let items = || {
        vec![
            owned(rectangle_sketch(0), 3),
            owned(extrude(1, 0, "NewBodyFeatureOperation", "d2"), 3),
            owned(rectangle_beside(2), 3),
            // The join beside the root's block, suppressed in the file.
            owned(
                suppressed_extrude(3, 2, "JoinFeatureOperation", 30.0, "000100"),
                3,
            ),
            // A sketch that is not suppressed closes the join's run.
            owned(rectangle_sketch(4), 3),
            // A join that is not suppressed, on the body the suppressed
            // join would change.
            owned(extrude(5, 0, "JoinFeatureOperation", "d2"), 3),
            // The lid's block, a join beside it suppressed in the file, and
            // the fillet suppressed through it.
            owned(rectangle_sketch(6), 10),
            owned(extrude(7, 6, "NewBodyFeatureOperation", "d2"), 10),
            owned(rectangle_beside(8), 10),
            owned(
                suppressed_extrude(9, 8, "JoinFeatureOperation", 30.0, "000100"),
                10,
            ),
            owned(fillet.clone(), 10),
        ]
    };
    let dump = || {
        let mut value: Value = serde_json::to_value(timeline_dump(items())).unwrap();
        value["document"] = json!({"root_component": "Assembly"});
        value["components"] = json!([
            {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
            {"name": "Lid", "_f3d": {"object_id": 10}}]);
        value["occurrences"] = json!([
            {"component": "Lid", "_f3d": {"component_object": 10},
             "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0],
                           [0.0, 0.0, 0.0, 1.0]]}]);
        Dump::from_json(&value.to_string()).unwrap()
    };
    let import = |fail_targets: &[String]| {
        let kernel = MockKernel {
            edge_points: true,
            ..replay_kernel()
        };
        kernel
            .boolean_fail_targets
            .borrow_mut()
            .extend(fail_targets.iter().cloned());
        let mut doc = Document::new(kernel);
        let started = std::time::Instant::now();
        let report = import_design(&mut doc, &dump(), &mut NoGeometry, &Options::default());
        (doc, report, started.elapsed())
    };
    // The body the join after the root's suppressed one takes when that
    // one is built: the booleans on it fail below.
    let (mut doc, report, _) = import(&[]);
    let text = report.text();
    assert_eq!(report.items[10].component.as_deref(), Some("Lid"), "{text}");
    assert_eq!(report.items[3].component, None, "{text}");
    let join: FeatureUid = report.items[3].features[0].parse().unwrap();
    let after: FeatureUid = report.items[5].features[0].parse().unwrap();
    doc.set_suppressed(join, false).unwrap();
    let at = doc.features().position(|f| f.uid == after).unwrap();
    doc.set_marker(at).unwrap();
    let joined: Vec<String> = doc
        .bodies()
        .iter()
        .map(|b| b.shape.history.clone())
        .collect();
    assert!(!joined.is_empty());

    let (doc, report, time) = import(&joined);
    let text = report.text();
    let fillet = &report.items[10];
    assert_eq!(fillet.outcome, Outcome::Skipped, "{text}");
    let note = fillet.note.as_deref().unwrap_or_default();
    // (Built again, the join after the root's suppressed one would have
    // failed: the note would end with CLOSED_RUNS_BREAK.)
    assert!(
        note.contains("edge set 0, input 0: missing_in_replay")
            && note.ends_with("(suppressed through an item it depends on)")
            && !note.contains("items suppressed in the file before it"),
        "{text}"
    );
    assert_eq!(timeline_item(&doc, "Fillet10")["type"], "placeholder");
    // Both suppressed joins come in as suppressed features with their
    // definitions, and the joins and blocks that are not suppressed build.
    for i in [3, 9] {
        let join = &report.items[i];
        assert_eq!(join.outcome, Outcome::Parametric, "{i}: {text}");
        let uid: FeatureUid = join.features[0].parse().unwrap();
        assert!(doc.feature(uid).unwrap().suppressed, "{i}: {text}");
    }
    for i in [1, 5, 7] {
        assert_eq!(report.items[i].outcome, Outcome::Parametric, "{i}: {text}");
    }
    assert_eq!(timeline_item(&doc, "Extrude5")["status"], "ok");
    assert_eq!(report.suppressed.suppressed_as_features, 2, "{text}");
    assert_eq!(report.suppressed.suppressed_as_placeholders, 1, "{text}");
    // (A synthetic design of eleven items on the mock kernel: well within
    // a second; the reported one's retry ran until the check's limit.)
    mitcad_test_time::assert_within("the import", time, std::time::Duration::from_secs(10));
}

/// The suppressed join and cut of
/// `a_suppressed_cut_into_a_suppressed_join_before_its_sketch_comes_in_with_it`
/// with a fillet suppressed in the file between them, in the cut's run,
/// whose edge the join takes away (mitcad#5883: a reported design's
/// suppressed fillet of the plate's edges at a tube node came in on the
/// bodies without the suppressed rounding of that node, whose valleys take
/// those edges away, and its failure ended the retries of the later
/// suppressed items of its run, among them a fillet of a hole's edge on a
/// suppressed revolution's face). The fillet comes in on the bodies without
/// the join, by its edge's names. The cut, which cuts into the join's
/// material only, is tried with the join built again: the fillet fails
/// there, and as it is suppressed in the file itself and the cut does not
/// name it, it is left suppressed for that rebuild instead of ending it.
/// Every feature built there builds, and the cut comes in with the join.
#[test]
fn a_retry_with_the_closed_runs_leaves_suppressed_a_feature_of_the_open_run_that_fails_there() {
    let mut extrusion = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    extrusion["_f3d"]["ops"] = json!([301]);
    extrusion["detail"]["_f3d_side_faces"] = json!([
        {"tag": "3", "id": "c0", "sketch_timeline_index": 0},
        {"tag": "4", "id": "c1", "sketch_timeline_index": 0},
        {"tag": "5", "id": "c2", "sketch_timeline_index": 0},
        {"tag": "6", "id": "c3", "sketch_timeline_index": 0}
    ]);
    // The fillet's edge between the side faces of c0 and c1 (the sketch's
    // c5 and c6 in MitCad), its stored curve where the block has no edge,
    // found by its names: no history state holds the item's.
    let line = json!({"type": "Line3D", "startPoint": [10.0, 10.0, 10.0],
                      "endPoint": [10.1, 10.0, 10.0]});
    let edge = json!({"kind": "edge", "_f3d": {"object_id": 77, "recipe": "edge",
        "entities": [[{"tag": "3", "kind": 0, "ops": [301]}],
                     [{"tag": "4", "kind": 0, "ops": [301]}]],
        "found": "suppressed in the file: no ASM history of its component holds a state before it",
        "producer": 1, "body_index": 0,
        "curves": [line]}});
    let set = json!({"_type": "ConstantRadiusFilletEdgeSet",
        "radius": param("d55", "2 mm", 0.2, "mm"), "isTangentChain": false,
        "continuity": "TangentSurfaceContinuityType", "edges": [edge]});
    let fillet = json!({"index": 5, "name": "Fillet1", "objectType": "FilletFeature",
        "_f3d": {"result_no": -1, "flags": "000100"},
        "detail": {"isRollingBallCorner": true, "edgeSets": [set]}});
    let items = vec![
        rectangle_sketch(0),
        extrusion,
        rectangle_beside(2),
        // The join beside the block, suppressed in the file.
        suppressed_extrude(3, 2, "JoinFeatureOperation", 30.0, "000100"),
        // A sketch that is not suppressed: it closes the join's run.
        rectangle_sketch(4),
        // The fillet, suppressed in the file: a run starts with it.
        fillet,
        // The cut beside the block, into the join's material only.
        suppressed_extrude(6, 2, "CutFeatureOperation", 5.0, "000100"),
    ];
    let kernel = MockKernel {
        edge_points: true,
        ..replay_kernel()
    };
    // (A cut whose tool's bounds miss a body's cuts into no body.)
    kernel.cuts_by_bounds.set(true);
    // The join takes away the face of c5 the fillet's edge is on.
    kernel
        .lose
        .borrow_mut()
        .push("F2:side(c5[c8,c6])".parse().unwrap());
    let mut doc = Document::new(kernel);
    let started = std::time::Instant::now();
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let time = started.elapsed();
    let text = report.text();
    // The join, the fillet and the cut: suppressed features with their
    // definitions, the fillet's edge and the cut's profile read.
    for i in [3, 5, 6] {
        let item = &report.items[i];
        assert_eq!(item.outcome, Outcome::Parametric, "{i}: {text}");
        assert!(
            item.note
                .as_deref()
                .is_some_and(|n| n.starts_with(SUPPRESSED_UNCHECKED)),
            "{i}: {text}"
        );
        let uid: FeatureUid = item.features[0].parse().unwrap();
        assert!(doc.feature(uid).unwrap().suppressed, "{i}: {text}");
    }
    assert_eq!(
        report.items[5].input_provenance,
        Some(InputProvenance::Read),
        "{text}"
    );
    let entry = timeline_item(&doc, "Fillet1");
    assert_eq!(entry["type"], "fillet", "{entry}");
    assert_eq!(timeline_item(&doc, "Extrude6")["type"], "extrude");
    assert_eq!(report.suppressed.suppressed_as_features, 3, "{text}");
    assert_eq!(report.suppressed.suppressed_as_placeholders, 0, "{text}");
    assert!(report.warnings.is_empty(), "{text}");
    // The bodies as without the suppressed items.
    assert!(
        (volume(&doc)
            - volume_of(vec![
                rectangle_sketch(0),
                extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            ]))
        .abs()
            < 1e-9,
        "{text}"
    );
    // The join and the cut unsuppressed: the cut builds on the join, as it
    // came in; the fillet, whose edge the join takes away, would not.
    for i in [3, 6] {
        let uid: FeatureUid = report.items[i].features[0].parse().unwrap();
        doc.set_suppressed(uid, false).unwrap();
    }
    let cut = timeline_item(&doc, "Extrude6");
    assert_eq!(cut["status"], "ok", "{cut}");
    let fillet: FeatureUid = report.items[5].features[0].parse().unwrap();
    doc.set_suppressed(fillet, false).unwrap();
    let entry = timeline_item(&doc, "Fillet1");
    assert_ne!(entry["status"], "ok", "{entry}");
    // (Seven items on the mock kernel: well within a second.)
    mitcad_test_time::assert_within("the import", time, std::time::Duration::from_secs(10));
}
