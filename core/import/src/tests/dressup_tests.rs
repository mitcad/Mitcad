// SPDX-License-Identifier: MIT
//! Fillets, chamfers, shells, replaced and moved faces, and embossing.

use super::*;
use mitcad_model_api::DocumentApi;

#[test]
fn edges_the_decoder_found_by_their_names_come_first() {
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
    let names = json!({"recipe": "edge", "entities": [[{"tag": "3", "kind": 0, "ops": [301]}],
                       [{"tag": "4", "kind": 0, "ops": [301]}]]});
    let replay = |edge: Value| {
        let mut items = block_items.clone();
        let set = json!({"radius": param("d5", "2 mm", 0.2, "mm"), "edges": [edge]});
        let fillet = json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
                            "detail": {"edgeSets": [set]}});
        items.push(fillet);
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        )
    };
    // Found in the history: the decoder wrote its geometry (cm).
    let report = replay(json!({"kind": "edge", "length": 0.1,
        "mid_point": [p[0] / 10.0, p[1] / 10.0, p[2] / 10.0],
        "_f3d": {"found": "BREP.x.smbh before state 4", "recipe": "edge", "entities": names["entities"]}}));
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(
        item.note.as_deref(),
        Some("edges found by their names in the file"),
        "{}",
        report.text()
    );
    // Not found: the edges are left to the history (here there is none).
    let report = replay(json!({"kind": "edge",
        "_f3d": {"found": "a face of the edge is not in the history state", "recipe": "edge",
                 "entities": names["entities"]}}));
    let item = &report.items[2];
    assert_ne!(item.outcome, Outcome::Parametric);
    assert!(
        report.text().contains("no history to find them"),
        "{}",
        report.text()
    );
    assert!(
        report
            .text()
            .contains("edge set 0, input 0: decoder_unresolved")
    );
    assert!(
        report
            .text()
            .contains("a face of the edge is not in the history state")
    );
    // The decoder succeeded, but the replay does not have that edge:
    // keep this separate from a recipe the decoder could not resolve.
    let report = replay(json!({"kind": "edge", "length": 0.1,
        "mid_point": [1000.0, 1000.0, 1000.0],
        "_f3d": {"found": "BREP.x.smbh before state 4", "recipe": "edge", "entities": names["entities"]}}));
    assert!(
        report
            .text()
            .contains("edge set 0, input 0: missing_in_replay")
    );
    assert!(report.text().contains("BREP.x.smbh before state 4"));
}

/// An edge the file names whose faces its history no longer joins (the
/// decoder: "no edge between the faces named") is no input of the file's
/// operation: the others come first, noted as left out and not read; an
/// edge the decoder did not resolve for another reason is not left out.
#[test]
fn edges_the_file_no_longer_has_are_left_out() {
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
    let names = json!([[{"tag": "3", "kind": 0, "ops": [301]}],
                       [{"tag": "4", "kind": 0, "ops": [301]}]]);
    let found = json!({"kind": "edge", "length": 0.1,
        "mid_point": [p[0] / 10.0, p[1] / 10.0, p[2] / 10.0],
        "_f3d": {"object_id": 7, "found": "BREP.x.smbh before state 4", "recipe": "edge",
                 "entities": names}});
    let replay = |why: &str| {
        let lost = json!({"kind": "edge",
            "_f3d": {"object_id": 8, "found": why, "recipe": "edge", "entities": names}});
        let mut items = block_items.clone();
        let set = json!({"radius": param("d5", "2 mm", 0.2, "mm"), "edges": [found, lost]});
        items.push(
            json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
                          "detail": {"edgeSets": [set]}}),
        );
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        )
    };
    for why in [
        "no edge between the faces named",
        "a face of the edge is not in the history state",
    ] {
        let report = replay(why);
        let item = &report.items[2];
        assert_eq!(
            item.outcome,
            Outcome::Parametric,
            "{why}: {}",
            report.text()
        );
        assert_eq!(
            item.note.as_deref(),
            Some("edges found by their names in the file; 1 edge the file no longer has left out"),
            "{why}"
        );
        assert_eq!(item.input_provenance, Some(InputProvenance::Inferred));
    }
    // Another reason (the names fit several edges): the set is not
    // reduced.
    let report = replay("2 edges fit the names");
    assert_ne!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
}

/// The edges of a face a chamfer's set selects (the decoder turned the face
/// into its edges: a `bounded_face` recipe found "an edge of a face") are
/// named by the file as the edges of an edge recipe are: the chamfer's
/// inputs are read; an edge of that recipe the decoder did not take from a
/// face is not.
#[test]
fn a_chamfer_of_a_faces_edges_is_read() {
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
    let entities = json!([[{"tag": "3", "kind": 0, "ops": [301]}],
                          [{"tag": "4", "kind": 0, "ops": [301]}]]);
    let provenance = |recipe: &str, found: &str| {
        let edge = json!({"kind": "edge", "length": 0.1,
            "mid_point": [p[0] / 10.0, p[1] / 10.0, p[2] / 10.0],
            "_f3d": {"object_id": 7, "found": found, "recipe": recipe,
                     "entities": entities}});
        let mut items = block_items.clone();
        items.push(
            json!({"index": 2, "name": "Chamfer1", "objectType": "ChamferFeature",
            "detail": {"chamferType": "EqualDistanceChamferType",
                       "cornerType": "ChamferCornerType",
                       "edgeSets": [{"edges": [edge], "isTangentChain": true,
                                     "distance": param("d5", "2 mm", 0.2, "mm")}]}}),
        );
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
        assert_eq!(
            report.items[2].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
        report.items[2].input_provenance
    };
    let state = "BREP.x.smbh before state 4";
    assert_eq!(provenance("edge", state), Some(InputProvenance::Read));
    assert_eq!(
        provenance("bounded_face", &format!("{state} (an edge of a face)")),
        Some(InputProvenance::Read)
    );
    assert_ne!(
        provenance("bounded_face", state),
        Some(InputProvenance::Read)
    );
}

#[test]
fn fillet_and_chamfer_options_come_in_as_their_definitions() {
    // The block's first edge, fingerprinted as external dumps do it (cm).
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
    let edge = json!({"kind": "edge", "mid_point": [p[0] / 10.0, p[1] / 10.0, p[2] / 10.0],
                      "length": 0.1});
    let fillet = |set: Value| {
        let mut set = set;
        set["edges"] = json!([edge]);
        json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
               "detail": {"edgeSets": [set]}})
    };
    let radius = param("d5", "2 mm", 0.2, "mm");
    let three = param("d6", "3 mm", 0.3, "mm");
    for item in [
        fillet(
            json!({"radius": radius, "continuity": "CurvatureSurfaceContinuityType",
                      "tangencyWeight": param("d7", "1.5", 1.5, "")}),
        ),
        fillet(
            json!({"_type": "VariableRadiusFilletEdgeSet", "startRadius": radius,
                      "endRadius": radius, "midRadii": [three], "midPositions": [0.25]}),
        ),
        // A tangent set's weight (mitcad#4862): 2 shapes its conic, 1 is
        // the rolling ball.
        fillet(
            json!({"radius": radius, "continuity": "TangentSurfaceContinuityType",
                      "tangencyWeight": param("d7", "2", 2.0, "")}),
        ),
        fillet(
            json!({"radius": radius, "continuity": "TangentSurfaceContinuityType",
                      "tangencyWeight": param("d7", "1", 1.0, "")}),
        ),
        fillet(
            json!({"_type": "AsymmetricFilletEdgeSet", "offsetOne": radius,
                      "offsetTwo": three, "isFlipped": true}),
        ),
        json!({"index": 2, "name": "Chamfer1", "objectType": "ChamferFeature",
               "detail": {"edgeSets": [{"edges": [edge], "distance": radius}],
                          "cornerType": "MiterCornerType"}}),
    ] {
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        let mut items = block_items.clone();
        items.push(item);
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        let outcome = &report.items[2];
        assert_eq!(outcome.outcome, Outcome::Parametric, "{}", report.text());
        let def: Value = serde_json::from_str::<Value>(
            &doc.query(&format!(
                r#"{{"query": "feature", "uid": "{}"}}"#,
                outcome.features[0]
            ))
            .unwrap(),
        )
        .unwrap()["def"]
            .clone();
        let value = |slot: &Value| {
            let parameters = doc.parameters();
            match slot.as_str() {
                Some(name) => parameters
                    .get(parameters.find(name).unwrap())
                    .map(|p| p.value()),
                None => slot.as_f64(),
            }
        };
        let set = &def["sets"][0];
        match def["type"].as_str().unwrap() {
            "chamfer" => assert_eq!(def["corner"], "miter"),
            // Weight 1: the plain rolling ball rounding.
            _ if def.get("sets").is_none() => {
                assert_eq!(value(&def["radius"]), Some(2.0), "{def}");
                assert_eq!(Candidate::new(def.clone()).tolerance(), history::RELATIVE);
                continue;
            }
            // Weight 2: the file's own conic, held to the plain tolerance.
            _ if set["size"]["type"] == "constant" && set.get("continuity").is_none() => {
                assert_eq!(value(&set["tangency_weight"]), Some(2.0), "{def}");
                assert_eq!(value(&set["size"]["radius"]), Some(2.0));
                assert_eq!(Candidate::new(def.clone()).tolerance(), history::RELATIVE);
                continue;
            }
            _ if set["continuity"] == "curvature" => {
                assert_eq!(value(&set["tangency_weight"]), Some(1.5));
                // The file's own cross-section (mitcad#3878): held to the
                // plain tolerance.
                assert_eq!(set["section"], "two_span");
                assert_eq!(Candidate::new(def.clone()).tolerance(), history::RELATIVE);
                continue;
            }
            _ if set["size"]["type"] == "variable" => {
                assert_eq!(set["size"]["mid"][0]["position"], 0.25);
                assert_eq!(value(&set["size"]["mid"][0]["radius"]), Some(3.0));
                // The file's own law through the radii (mitcad#3687): held
                // to the plain tolerance.
                assert_eq!(set["size"]["law"], "natural");
                assert_eq!(Candidate::new(def.clone()).tolerance(), history::RELATIVE);
                continue;
            }
            _ => {
                assert_eq!(set["size"]["type"], "asymmetric");
                assert_eq!(value(&set["size"]["distance1"]), Some(2.0));
                assert_eq!(value(&set["size"]["distance2"]), Some(3.0));
                assert_eq!(set["size"]["flip"], true);
            }
        }
        // Mitcad's own shapes: matched against the history more loosely.
        assert_eq!(
            Candidate::new(def.clone()).tolerance(),
            history::CONVENTIONS
        );
    }
    let plain = json!({"type": "fillet", "sets": [{"size": {"type": "constant", "radius": 2}}]});
    assert_eq!(Candidate::new(plain).tolerance(), history::RELATIVE);
}

/// A distance and angle chamfer whose face the file does not say (no
/// `isFlipped`, as the `.ipt` import reads it): the distance may lie on
/// either face of the edge, and the history state chooses (mitcad#235).
#[test]
fn a_distance_and_angle_chamfers_face_comes_from_the_history() {
    let block_items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut block = Document::new(replay_kernel());
    import_design(
        &mut block,
        &timeline_dump(block_items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (a, b) = shapes(&block)[0].edges[0].clone();
    let p = edge_point(&a, &b);
    let edge = json!({"kind": "edge", "mid_point": [p[0] / 10.0, p[1] / 10.0, p[2] / 10.0],
                      "length": 0.1});
    let mut items = block_items.clone();
    items.push(
        json!({"index": 2, "name": "Chamfer1", "objectType": "ChamferFeature",
        "detail": {"edgeSets": [{"_type": "DistanceAndAngleChamferEdgeSet", "edges": [edge],
                                 "distance": param("d5", "2 mm", 0.2, "mm"),
                                 "angle": param("d6", "15 deg", 0.2617993877991494, "rad")}]}}),
    );
    let full = timeline_dump(items);
    let import = |geometry: &mut dyn StoredGeometry<MockShape>| {
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        let report = import_design(&mut doc, &full, geometry, &Options::default());
        let uid = report.items[2].features[0].clone();
        let def: Value = serde_json::from_str::<Value>(
            &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                .unwrap(),
        )
        .unwrap()["def"]
            .clone();
        (doc, report, def)
    };
    // Without the history: the distance on the edge's first face.
    let (mut reference, report, def) = import(&mut NoGeometry);
    assert_eq!(report.items[2].outcome, Outcome::Parametric);
    assert_ne!(def["flip"], true, "{def}");
    let before = shapes(&reference);
    // The file's state: the distance on the other face.
    let mut flipped = def.clone();
    flipped["flip"] = json!(true);
    let uid: mitcad_model::FeatureUid = report.items[2].features[0].parse().unwrap();
    reference
        .edit_feature(uid, &serde_json::from_value(flipped).unwrap())
        .unwrap();
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&block), shapes(&reference)],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    assert_ne!(before, shapes(&reference));
    let (_, report, def) = import(&mut geometry);
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(report.items[2].verified, Some(true), "{}", report.text());
    assert_eq!(def["flip"], true, "{def}");
}

/// A chamfer set without its tangent chain (mitcad#2037) comes in with
/// `tangent_chain` false: parametric where the file's body is the one the
/// chamfer builds, the file's body where it is not (the history check).
#[test]
fn a_chamfer_without_its_tangent_chain_comes_in_or_falls_back() {
    let block_items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut block = Document::new(replay_kernel());
    import_design(
        &mut block,
        &timeline_dump(block_items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (a, b) = shapes(&block)[0].edges[0].clone();
    let p = edge_point(&a, &b);
    let edge = json!({"kind": "edge", "mid_point": [p[0] / 10.0, p[1] / 10.0, p[2] / 10.0],
                      "length": 0.1});
    let chamfer = |distance: Value| {
        json!({"index": 2, "name": "Chamfer1", "objectType": "ChamferFeature",
               "detail": {"chamferType": "EqualDistanceChamferType",
                          "cornerType": "ChamferCornerType",
                          "edgeSets": [{"edges": [edge.clone()], "isTangentChain": false,
                                        "distance": distance}]}})
    };
    let dump = |distance: Value| {
        let mut items = block_items.clone();
        items.push(chamfer(distance));
        timeline_dump(items)
    };
    let two = dump(param("d5", "2 mm", 0.2, "mm"));
    let import = |full: &Dump, geometry: &mut dyn StoredGeometry<MockShape>| {
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        let report = import_design(&mut doc, full, geometry, &Options::default());
        (doc, report)
    };
    // Without the history: MitCad's own chamfer, without the chain.
    let (reference, report) = import(&two, &mut NoGeometry);
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let uid = report.items[2].features[0].clone();
    let def: Value = serde_json::from_str::<Value>(
        &reference
            .query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap()["def"]
        .clone();
    assert_eq!(def["sets"][0]["tangent_chain"], false, "{def}");
    // The file's body is the one the chamfer builds: parametric, verified.
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&block), shapes(&reference)],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let (_, report) = import(&two, &mut geometry);
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(report.items[2].verified, Some(true), "{}", report.text());
    // The file's body is another (a bevel of 3 mm): the file's bodies. Its
    // own parameter: d5 is 2 mm in the dump's model table, which the import
    // reads a named parameter from.
    let (wider, _) = import(&dump(param("d6", "3 mm", 0.3, "mm")), &mut NoGeometry);
    assert_ne!(shapes(&wider), shapes(&reference));
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&block), shapes(&wider)],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let (_, report) = import(&two, &mut geometry);
    assert_eq!(
        report.items[2].outcome,
        Outcome::Fallback,
        "{}",
        report.text()
    );
}

/// A replace face of the block's top onto the XY plane, as external dumps give
/// it (no source faces), and the history with the file's result.
fn replace_face_history() -> (Vec<Value>, TestGeometry, String) {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "ReplaceFace1", "objectType": "ReplaceFaceFeature",
               "detail": {"targetFaces": [{"kind": "construction_plane", "name": "XY", "origin": "XY"}],
                          "isTangentChain": true}}),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference);
    let top = block[0]
        .faces
        .iter()
        .find(|f| f.to_string().starts_with("F2:end("))
        .expect("the block's top")
        .to_string();
    add(
        &mut reference,
        json!({"type": "replace_face", "body": "F2.b0", "faces": [top], "target": "xy",
               "tangent_chain": false}),
    );
    let geometry = TestGeometry {
        states: vec![Vec::new(), block, shapes(&reference)],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    (items, geometry, top)
}

#[test]
fn replace_faces_come_in_with_the_faces_the_history_lost() {
    let (items, mut geometry, top) = replace_face_history();
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items.clone()),
        &mut geometry,
        &Options::default(),
    );
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.verified, Some(true));
    let def: Value = serde_json::from_str::<Value>(
        &doc.query(&format!(
            r#"{{"query": "feature", "uid": "{}"}}"#,
            item.features[0]
        ))
        .unwrap(),
    )
    .unwrap()["def"]
        .clone();
    assert_eq!(def["type"], "replace_face");
    assert_eq!(def["faces"], json!([top]));
    assert_eq!(def["target"], "xy");
    assert_eq!(def["tangent_chain"], false);

    // Without a history the faces are not known: the file's bodies instead.
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_ne!(report.items[2].outcome, Outcome::Parametric);
    let note = report.items[2].note.clone().unwrap_or_default();
    assert!(
        note.contains("source faces were not decoded"),
        "{}",
        report.text()
    );
    // Replace faces follow Mitcad's conventions: matched more loosely.
    assert_eq!(
        Candidate::new(json!({"type": "replace_face"})).tolerance(),
        history::CONVENTIONS
    );
}

/// A replace face whose faces and tangent chain the stream decoder read
/// (mitcad#4376): the face it names, the chain as stored, its inputs read.
/// A face the replay does not have leaves the faces to the history, as for
/// a dump that names none.
#[test]
fn replace_faces_the_file_names_come_in_read() {
    let (items, geometry, top) = replace_face_history();
    let run = |point: [f64; 3], mut geometry: TestGeometry| {
        let mut items = items.clone();
        items[2]["detail"]["isTangentChain"] = json!(false);
        items[2]["detail"]["sourceFaces"] = json!([{"kind": "face", "objectType": "BRepFace",
            "geometry": {"type": "Plane"}, "point_on_face": point.map(|x| x / 10.0),
            "_f3d": {"recipe": "face"}}]);
        let mut doc = Document::new(MockKernel {
            face_listing: true,
            ..replay_kernel()
        });
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut geometry,
            &Options::default(),
        );
        let def = report.items[2].features.first().map(|uid| {
            serde_json::from_str::<Value>(
                &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                    .unwrap(),
            )
            .unwrap()["def"]
                .clone()
        });
        (report, def)
    };
    let point = face_point(&top.parse::<mitcad_model::FaceName>().unwrap());
    let again = TestGeometry {
        states: geometry.states.clone(),
        items: geometry.items.clone(),
        ..TestGeometry::default()
    };
    let (report, def) = run(point, geometry);
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.verified, Some(true), "{}", report.text());
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Read),
        "{}",
        report.text()
    );
    let def = def.unwrap();
    assert_eq!(def["faces"], json!([top]), "{def}");
    assert_eq!(def["target"], "xy", "{def}");
    assert_eq!(def["tangent_chain"], false, "{def}");
    // A face the replay does not have: the faces the history lost.
    let (report, def) = run([999.0, 999.0, 999.0], again);
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Inferred),
        "{}",
        report.text()
    );
    assert_eq!(def.unwrap()["faces"], json!([top]));
}

/// A replace face whose tangent chain the stream decoder read on
/// (mitcad#4429): the file's chain carries the faces tangent to those
/// replaced along with them, so the read replace face carries them
/// (`carry_tangent`), its inputs read, verified against the history made
/// with it.
#[test]
fn replace_faces_with_the_files_tangent_chain_carry_it() {
    let (items, geometry, top) = replace_face_history();
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    add(
        &mut reference,
        json!({"type": "replace_face", "body": "F2.b0", "faces": [top], "target": "xy",
               "tangent_chain": true, "carry_tangent": true}),
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), geometry.states[1].clone(), shapes(&reference)],
        items: geometry.items.clone(),
        ..TestGeometry::default()
    };
    let point = face_point(&top.parse::<mitcad_model::FaceName>().unwrap());
    let mut items = items;
    items[2]["detail"]["isTangentChain"] = json!(true);
    items[2]["detail"]["sourceFaces"] = json!([{"kind": "face", "objectType": "BRepFace",
        "geometry": {"type": "Plane"}, "point_on_face": point.map(|x| x / 10.0),
        "_f3d": {"recipe": "face"}}]);
    let mut doc = Document::new(MockKernel {
        face_listing: true,
        ..replay_kernel()
    });
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.verified, Some(true), "{}", report.text());
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Read),
        "{}",
        report.text()
    );
    let def = serde_json::from_str::<Value>(
        &doc.query(&format!(
            r#"{{"query": "feature", "uid": "{}"}}"#,
            item.features[0]
        ))
        .unwrap(),
    )
    .unwrap()["def"]
        .clone();
    assert_eq!(def["faces"], json!([top]), "{def}");
    assert!(def["tangent_chain"].as_bool().unwrap_or(true), "{def}");
    assert_eq!(def["carry_tangent"], true, "{def}");
}

#[test]
fn a_fillet_with_edge_references_the_file_lost_says_so() {
    // The file names an edge that is not in the model where the fillet was
    // made (no edge lies between the faces it names): the application that
    // wrote the file keeps the geometry the item had before. The history's
    // state is not what any definition of the item's inputs makes (the
    // state's radius is another), so it falls back, and its note says why.
    use mitcad_model::FilletSize;
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let kernel = MockKernel {
        edge_points: true,
        ..replay_kernel()
    };
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference);
    let data = kernel.brep_data(&block[0]).unwrap();
    let (stored, _) = kernel.import_brep(FeatureUid(9), &data, 0).unwrap();
    let edge = EdgeName::new(stored.faces[0].clone(), stored.faces[1].clone());
    let set = FilletSet {
        edges: std::slice::from_ref(&edge),
        faces: &[],
        size: FilletSize::Constant { radius: 3.0 },
        tangent_chain: true,
        curvature: false,
        weight: 0.0,
        two_span: false,
    };
    let filleted = kernel
        .fillet(FeatureUid(10), &stored, &[set], true)
        .unwrap();
    let lost = |found: &str| {
        json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
        "detail": {"edgeSets": [{"radius": param("d5", "2 mm", 0.2, "mm"), "edges": [{
            "kind": "edge",
            "_f3d": {"found": found, "recipe": "edge",
                     "entities": [[{"tag": "3", "kind": 0, "ops": [301]}],
                                  [{"tag": "4", "kind": 0, "ops": [301]}]]}
        }]}]}})
    };
    let import = |found: &str| {
        let mut with = items.clone();
        with.push(lost(found));
        let mut geometry = TestGeometry {
            states: vec![Vec::new(), block.clone(), vec![filleted.clone()]],
            items: HashMap::from([(1, 1), (2, 2)]),
            ..TestGeometry::default()
        };
        let mut doc = Document::new(MockKernel {
            edge_points: true,
            ..replay_kernel()
        });
        import_design(
            &mut doc,
            &timeline_dump(with),
            &mut geometry,
            &Options::default(),
        )
    };
    for found in [
        "no edge between the faces named",
        "a face of the edge is not in the history state",
    ] {
        let report = import(found);
        let item = &report.items[2];
        assert_eq!(item.outcome, Outcome::Fallback, "{}", report.text());
        let note = item.note.clone().unwrap_or_default();
        assert!(
            note.starts_with("1 of its 1 edge references are lost in the file"),
            "{note}"
        );
    }
    // Other reasons the decoder found no edge are not the file's.
    let report = import("2 edges fit the names");
    let note = report.items[2].note.clone().unwrap_or_default();
    assert!(!note.contains("are lost in the file"), "{note}");
}

#[test]
fn a_shell_reports_when_its_body_is_inferred_from_the_only_solid() {
    let flags = json!({"isTangentChain": true, "shellType": "RoundedOffsetShellType"});
    for (body, with_flags, provenance) in [
        (
            json!({"kind": "body", "objectType": "BRepBody",
                   "_f3d": {"producer": 1, "body_index": 0}}),
            false,
            InputProvenance::Unknown,
        ),
        // The body, thickness, type and tangent-chain flag all decoded.
        (
            json!({"kind": "body", "objectType": "BRepBody",
                   "_f3d": {"producer": 1, "body_index": 0}}),
            true,
            InputProvenance::Read,
        ),
        (
            json!({"kind": "body", "objectType": "BRepBody"}),
            false,
            InputProvenance::Inferred,
        ),
    ] {
        let mut detail = json!({
            "inputEntities": [body],
            "insideThickness": {"kind": "parameter", "value": 0.1}
        });
        if with_flags {
            for (key, value) in flags.as_object().unwrap() {
                detail[key] = value.clone();
            }
        }
        let items = vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 2, "objectType": "ShellFeature", "detail": detail}),
        ];
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &timeline_dump(items));
        let shell = &report.items[2];
        assert_eq!(shell.outcome, Outcome::Parametric, "{}", report.text());
        assert_eq!(shell.input_provenance, Some(provenance));
        let feature: Value = serde_json::from_str(
            &doc.query(&json!({"query": "feature", "uid": shell.features[0]}).to_string())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(feature["def"]["body"], "F2.b0");
    }
}

/// A shell of the block whose removed face the dump does not name, only
/// how many it removes (the `.ipt` import's): the face the next history
/// state lost.
#[test]
fn a_shell_removes_the_faces_the_history_lost() {
    let shell = json!({"index": 2, "name": "Shell1", "objectType": "ShellFeature",
        "detail": {"inputEntities": [{"kind": "body", "objectType": "BRepBody",
                                      "_f3d": {"producer": 1, "body_index": 0}}],
                   "insideThickness": {"kind": "parameter", "value": 0.1},
                   "isTangentChain": false, "shellType": "SharpOffsetShellType",
                   "_ipt_removed_faces": 1}});
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        shell,
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference);
    let top = block[0]
        .faces
        .iter()
        .find(|f| f.to_string().starts_with("F2:end("))
        .expect("the block's top")
        .to_string();
    add(
        &mut reference,
        json!({"type": "shell", "body": "F2.b0", "faces": [top], "inside": 1,
               "tangent_chain": false}),
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), block, shapes(&reference)],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items.clone()),
        &mut geometry,
        &Options::default(),
    );
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    let def: Value = serde_json::from_str::<Value>(
        &doc.query(&format!(
            r#"{{"query": "feature", "uid": "{}"}}"#,
            item.features[0]
        ))
        .unwrap(),
    )
    .unwrap()["def"]
        .clone();
    assert_eq!(def["faces"], json!([top]));

    // Without a history the faces are not known.
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_ne!(report.items[2].outcome, Outcome::Parametric);
}

/// An emboss (mitcad#458) comes in as Mitcad's: the decoded profiles of
/// its sketch on the face the file names, sunk where the file's depth is
/// negative; profiles moved across the face are not translated.
#[test]
fn an_emboss_comes_in_on_its_face() {
    let kernel = || MockKernel {
        face_listing: true,
        ..replay_kernel()
    };
    let base = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(base.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let top = reference.bodies()[0]
        .shape
        .faces
        .iter()
        .find(|f| f.role == "end")
        .cloned()
        .expect("a top face");
    let point = face_point(&top).map(|x| x / 10.0);
    // Sketch3: the rectangle again, without its dimension.
    let mut sketch = rectangle_sketch(2);
    sketch["detail"]
        .as_object_mut()
        .unwrap()
        .remove("dimensions");
    let emboss = |across: f64| {
        json!({"index": 3, "name": "Emboss1", "objectType": "EmbossFeature", "detail": {
            "profile": [{"kind": "profile", "sketch": "Sketch3", "sketch_timeline_index": 2}],
            "inputFaces": [{"kind": "face", "objectType": "BRepFace",
                "geometry": {"type": "Plane"}, "point_on_face": point,
                "_f3d": {"recipe": "bounded_face"}}],
            "depth": param("d6", "-1 mm", -0.1, "mm"),
            "horizontalDistance": param("d7", "0 mm", across, "mm"),
            "verticalDistance": param("d8", "0 mm", 0.0, "mm"),
            "rotationAngle": param("d9", "0.0 deg", 0.0, "deg")}})
    };
    let run = |across: f64| {
        let mut items = base.clone();
        items.extend([sketch.clone(), emboss(across)]);
        let mut doc = Document::new(kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        let query = json!({"query": "feature", "uid": "F4"}).to_string();
        let def = doc
            .query(&query)
            .ok()
            .and_then(|a| serde_json::from_str::<Value>(&a).ok())
            .map(|a| a["def"].clone())
            .filter(|d| d["type"] == "emboss");
        (report, def)
    };
    let (report, def) = run(0.0);
    let item = report.items.iter().find(|i| i.name == "Emboss1").unwrap();
    assert!(
        matches!(item.outcome, Outcome::Parametric | Outcome::Partial),
        "{}",
        report.text()
    );
    let def = def.expect("an emboss");
    assert_eq!(def["mode"], "sink", "{def}");
    assert_eq!(
        def["face"],
        json!({"body": "F2.b0", "face": top.to_string()})
    );
    assert_eq!(def["profiles"][0]["sketch"], "F3", "{def}");

    // Moved across the face: no counterpart.
    let (report, def) = run(0.5);
    let item = report.items.iter().find(|i| i.name == "Emboss1").unwrap();
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("moved across the face")),
        "{}",
        report.text()
    );
    assert!(def.is_none());
}

#[test]
fn moved_faces_come_in_as_a_move_face() {
    let kernel = || MockKernel {
        face_listing: true,
        ..replay_kernel()
    };
    let base = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(base.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let top = reference.bodies()[0]
        .shape
        .faces
        .iter()
        .find(|f| f.role == "end")
        .cloned()
        .expect("a top face");
    let point = face_point(&top).map(|x| x / 10.0);
    // The top moved up 0.5 cm, as the decoder gives it (the matrix in cm).
    // `copies` references of the top face: two of the file's faces can
    // resolve to one face of the import (mitcad#2085).
    let moved = |transform: Value, copies: usize| {
        let face = json!({"kind": "face", "objectType": "BRepFace",
            "geometry": {"type": "Plane"}, "point_on_face": point,
            "_f3d": {"recipe": "bounded_face"}});
        let mut detail = json!({"faces": vec![face; copies]});
        if !transform.is_null() {
            detail["transform"] = transform;
        }
        json!({"index": 2, "name": "MoveFace1", "objectType": "MoveFaceFeature",
               "detail": detail})
    };
    let run = |transform: Value, copies: usize| {
        let mut items = base.clone();
        items.push(moved(transform, copies));
        let mut doc = Document::new(kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        let query = json!({"query": "feature", "uid": "F3"}).to_string();
        let def = doc
            .query(&query)
            .ok()
            .and_then(|a| serde_json::from_str::<Value>(&a).ok())
            .map(|a| a["def"].clone())
            .filter(|d| d["type"] == "move_face");
        (report, def)
    };
    let up = json!([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.5],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    // Named once or twice, the face is listed once (mitcad#2085: twice
    // was refused as "a face is listed more than once").
    for copies in [1, 2] {
        let (report, def) = run(up.clone(), copies);
        let item = report.items.iter().find(|i| i.name == "MoveFace1").unwrap();
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        assert_eq!(item.input_provenance, Some(InputProvenance::Read));
        let def = def.expect("a move face");
        assert_eq!(def["body"], "F2.b0", "{def}");
        assert_eq!(def["faces"], json!([top.to_string()]));
        assert_eq!(def["transform"]["type"], "free");
        assert_eq!(def["transform"]["matrix"][2][3], json!(5.0));
    }

    // Its motion not decoded: not translated.
    let (report, def) = run(Value::Null, 1);
    let item = report.items.iter().find(|i| i.name == "MoveFace1").unwrap();
    assert_ne!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("motion was not decoded")),
        "{}",
        report.text()
    );
    assert!(def.is_none());
}

/// A draft (mitcad#1363) comes in as MitCad's `draft`: about its neutral
/// face pulled out of the material (`flip`, as the file's face drafts
/// pull), about an origin plane along its normal; the other way is a
/// guess after it, and a zero angle is not translated.
#[test]
fn drafts_come_in_about_their_neutral_plane() {
    let kernel = || MockKernel {
        face_listing: true,
        ..replay_kernel()
    };
    let base = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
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
    let bottom = faces.iter().find(|f| f.role == "start").cloned().unwrap();
    let face = |f: &mitcad_model::FaceName| {
        json!({"kind": "face", "objectType": "BRepFace", "geometry": {"type": "Plane"},
               "point_on_face": face_point(f).map(|x| x / 10.0),
               "_f3d": {"recipe": "bounded_face"}})
    };
    let drafted = |plane: Value, value: f64| {
        json!({"index": 2, "name": "Draft1", "objectType": "DraftFeature", "detail": {
            "inputFaces": [face(&side)], "plane": plane, "isTangentChain": true,
            "draftDefinition": {"_type": "AngleExtentDefinition",
                                "angle": param("d7", "5 deg", value, "deg")},
            "_f3d_angle_two": param("d8", "0.0 deg", 0.0, "deg")}})
    };
    let run = |item: Value| {
        let value = item["detail"]["draftDefinition"]["angle"]["value"].clone();
        let mut items = base.clone();
        items.push(item);
        let dump = dump(json!({
            "schema": "mitcad-f3d-dump", "schema_version": 2,
            "source": {"mode": "f3d_stream", "file": "test.f3d"},
            "parameters": {"model": [
                {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm"},
                {"name": "d3", "expression": "0.0 deg", "value": 0.0, "unit": "deg"},
                {"name": "d7", "expression": "5 deg", "value": value, "unit": "deg"},
                {"name": "d8", "expression": "0.0 deg", "value": 0.0, "unit": "deg"}
            ]},
            "timeline": {"items": items}
        }));
        let mut doc = Document::new(kernel());
        let report = import_design(&mut doc, &dump, &mut NoGeometry, &Options::default());
        let query = json!({"query": "feature", "uid": "F3"}).to_string();
        let def = doc
            .query(&query)
            .ok()
            .and_then(|a| serde_json::from_str::<Value>(&a).ok())
            .map(|a| a["def"].clone())
            .filter(|d| d["type"] == "draft");
        (report, def)
    };
    let angle = 5f64.to_radians();

    // About the bottom face: pulled out of the material.
    let (report, def) = run(drafted(face(&bottom), angle));
    let item = report.items.iter().find(|i| i.name == "Draft1").unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Read));
    let def = def.expect("a draft");
    assert_eq!(def["body"], "F2.b0", "{def}");
    assert_eq!(def["faces"], json!([side.to_string()]));
    assert_eq!(
        def["plane"],
        json!({"body": "F2.b0", "face": bottom.to_string()})
    );
    assert_eq!(def["flip"], true, "{def}");
    // (`tangent_chain` true is the default, left out.)
    assert_ne!(def["tangent_chain"], false, "{def}");
    assert_eq!(def["angle"], "d7", "{def}");
    assert!(def.get("angle2").is_none_or(Value::is_null), "{def}");

    // About the XY plane: along its normal.
    let xy = json!({"kind": "construction_plane", "name": "XY", "origin": "XY"});
    let (report, def) = run(drafted(xy, angle));
    let item = report.items.iter().find(|i| i.name == "Draft1").unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    let def = def.expect("a draft");
    assert_eq!(def["plane"], "xy", "{def}");
    assert_ne!(def["flip"], true, "{def}");

    // A zero angle: not translated.
    let (report, def) = run(drafted(face(&bottom), 0.0));
    let item = report.items.iter().find(|i| i.name == "Draft1").unwrap();
    assert_ne!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("angle zero")),
        "{}",
        report.text()
    );
    assert!(def.is_none());

    // The `.ipt` decoder gives the flip of the pull direction it read
    // (mitcad#2789): taken as given, either way, instead of the `.f3d`
    // file's pull out of the material.
    for flip in [false, true] {
        let mut item = drafted(face(&bottom), angle);
        item["detail"]["_ipt_flip"] = json!(flip);
        let (report, def) = run(item);
        let item = report.items.iter().find(|i| i.name == "Draft1").unwrap();
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        let def = def.expect("a draft");
        // (`flip` false is the default, left out.)
        assert_eq!(def["flip"].as_bool().unwrap_or(false), flip, "{def}");
        assert_eq!(def["plane"]["face"], bottom.to_string(), "{def}");
    }
}

/// A one-face offset (mitcad#2716) comes in as MitCad's `offset_face` on
/// the face the file names, by the file's distance parameter, its inputs
/// read: the faces and the distance are decoded fields, the faces found
/// as Move Face finds its own. A reference among them that is not a face
/// leaves the inputs not fully accounted for.
#[test]
fn a_one_face_offset_comes_in_with_its_inputs_read() {
    let kernel = || MockKernel {
        face_listing: true,
        ..replay_kernel()
    };
    let base = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(base.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let side = reference.bodies()[0]
        .shape
        .faces
        .iter()
        .find(|f| f.role == "side")
        .cloned()
        .expect("a side face");
    let face = json!({"kind": "face", "objectType": "BRepFace",
        "geometry": {"type": "Plane"}, "point_on_face": face_point(&side).map(|x| x / 10.0),
        "_f3d": {"recipe": "bounded_face"}});
    let run = |faces: Vec<Value>| {
        let mut items = base.clone();
        items.push(json!({"index": 2, "name": "OffsetFaces1",
            "objectType": "OffsetFacesFeature",
            "detail": {"inputFaces": faces, "distance": param("d5", "2 mm", 0.2, "mm")}}));
        let mut doc = Document::new(kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        let query = json!({"query": "feature", "uid": "F3"}).to_string();
        let def = doc
            .query(&query)
            .ok()
            .and_then(|a| serde_json::from_str::<Value>(&a).ok())
            .map(|a| a["def"].clone())
            .filter(|d| d["type"] == "offset_face");
        (report, def)
    };

    let (report, def) = run(vec![face.clone()]);
    let item = report
        .items
        .iter()
        .find(|i| i.name == "OffsetFaces1")
        .unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Read));
    let def = def.expect("an offset face");
    assert_eq!(def["body"], "F2.b0", "{def}");
    assert_eq!(def["faces"], json!([side.to_string()]), "{def}");
    assert_eq!(def["distance"], "d5", "{def}");
    // The file's offset carries the smooth faces running along the face,
    // its roundings across kept at their radius (mitcad#4531).
    assert_eq!(def["carry_tangent"], true, "{def}");

    // With a reference that is not a face beside it: the face is still
    // offset, but its inputs are not all accounted for.
    let body = json!({"kind": "body", "objectType": "BRepBody",
        "_f3d": {"producer": 1, "body_index": 0}});
    let (report, def) = run(vec![face, body]);
    let item = report
        .items
        .iter()
        .find(|i| i.name == "OffsetFaces1")
        .unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Unknown));
    assert_eq!(
        def.expect("an offset face")["faces"],
        json!([side.to_string()])
    );
}

/// A draft whose faces turn each about its own fixed edge (the `.ipt`
/// decoder's `_ipt_fixed_edges`, mitcad#2834: fixed edges at several
/// heights) comes in as MitCad's draft with `fixed_edges`, each face's edge
/// in the faces' order, its inputs read; edges that do not match the faces
/// one for one are not translated.
#[test]
fn drafts_about_fixed_edges_come_in_with_each_face_s_edge() {
    let kernel = || MockKernel {
        face_listing: true,
        edge_points: true,
        ..replay_kernel()
    };
    let base = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(base.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let shape = shapes(&reference)[0].clone();
    let sides: Vec<_> = shape
        .faces
        .iter()
        .filter(|f| f.role == "side")
        .cloned()
        .collect();
    // Each side's edge at the top for the first, at the bottom for the
    // second.
    let edge_on = |face: &mitcad_model::FaceName, role: &str| {
        shape
            .edges
            .iter()
            .find(|(a, b)| (a == face && b.role == role) || (b == face && a.role == role))
            .cloned()
            .expect("an edge of the side")
    };
    let (first, second) = (sides[0].clone(), sides[1].clone());
    let edges = [edge_on(&first, "end"), edge_on(&second, "start")];
    let face = |f: &mitcad_model::FaceName| {
        json!({"kind": "face", "objectType": "BRepFace", "geometry": {"type": "Plane"},
               "point_on_face": face_point(f).map(|x| x / 10.0),
               "_f3d": {"recipe": "bounded_face"}})
    };
    let edge = |(a, b): &(mitcad_model::FaceName, mitcad_model::FaceName)| {
        json!({"kind": "edge", "objectType": "BRepEdge", "length": 0.1,
               "mid_point": edge_point(a, b).map(|x| x / 10.0)})
    };
    let run = |fixed: Value| {
        let mut items = base.clone();
        items.push(
            json!({"index": 2, "name": "Draft1", "objectType": "DraftFeature", "detail": {
            "inputFaces": [face(&first), face(&second)],
            "plane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "isTangentChain": true, "_ipt_flip": false, "_ipt_fixed_edges": fixed,
            "draftDefinition": {"_type": "AngleExtentDefinition",
                                "angle": param("d7", "5 deg", 5f64.to_radians(), "deg")}}}),
        );
        let dump = dump(json!({
            "schema": "mitcad-f3d-dump", "schema_version": 2,
            "source": {"mode": "f3d_stream", "file": "test.f3d"},
            "parameters": {"model": [
                {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm"},
                {"name": "d3", "expression": "0.0 deg", "value": 0.0, "unit": "deg"},
                {"name": "d7", "expression": "5 deg", "value": 5f64.to_radians(), "unit": "deg"}
            ]},
            "timeline": {"items": items}
        }));
        let mut doc = Document::new(kernel());
        let report = import_design(&mut doc, &dump, &mut NoGeometry, &Options::default());
        let query = json!({"query": "feature", "uid": "F3"}).to_string();
        let def = doc
            .query(&query)
            .ok()
            .and_then(|a| serde_json::from_str::<Value>(&a).ok())
            .map(|a| a["def"].clone())
            .filter(|d| d["type"] == "draft");
        (report, def)
    };

    let (report, def) = run(json!([edge(&edges[0]), edge(&edges[1])]));
    let item = report.items.iter().find(|i| i.name == "Draft1").unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Read));
    let def = def.expect("a draft");
    assert_eq!(
        def["faces"],
        json!([first.to_string(), second.to_string()]),
        "{def}"
    );
    let name = |(a, b): &(mitcad_model::FaceName, mitcad_model::FaceName)| {
        mitcad_model::EdgeName::new(a.clone(), b.clone()).to_string()
    };
    assert_eq!(
        def["fixed_edges"],
        json!([name(&edges[0]), name(&edges[1])]),
        "{def}"
    );
    assert_eq!(def["plane"], "xy", "{def}");

    // One edge for two faces: not translated.
    let (report, def) = run(json!([edge(&edges[0])]));
    let item = report.items.iter().find(|i| i.name == "Draft1").unwrap();
    assert_ne!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("fixed edges were not decoded")),
        "{}",
        report.text()
    );
    assert!(def.is_none());
}

/// A parting-line draft (mitcad#4618): its pull plane and a parting tool of
/// two faces, the top and the bottom, which the drafted sides meet along
/// edges, come in as MitCad's draft from a parting line: the edges between
/// the drafted faces and the tool's faces, the pull plane as the draft's
/// pull direction (`pull`, mitcad#4819), its inputs read. A two-sided one
/// comes in with its second angle on the other side (mitcad#4819).
#[test]
fn parting_line_drafts_come_in_with_the_edges_at_the_parting_tool() {
    let kernel = || MockKernel {
        face_listing: true,
        edge_points: true,
        ..replay_kernel()
    };
    let base = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(base.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let shape = shapes(&reference)[0].clone();
    let sides: Vec<_> = shape
        .faces
        .iter()
        .filter(|f| f.role == "side")
        .cloned()
        .collect();
    let top = shape
        .faces
        .iter()
        .find(|f| f.role == "end")
        .cloned()
        .expect("a top");
    let bottom = shape
        .faces
        .iter()
        .find(|f| f.role == "start")
        .cloned()
        .expect("a bottom");
    let face = |f: &mitcad_model::FaceName| {
        json!({"kind": "face", "objectType": "BRepFace", "geometry": {"type": "Plane"},
               "point_on_face": face_point(f).map(|x| x / 10.0),
               "_f3d": {"recipe": "bounded_face"}})
    };
    let run = |tool: Value, two_sided: bool| {
        let mut items = base.clone();
        let mut detail = json!({
            "inputFaces": [face(&sides[0]), face(&sides[1])],
            "_f3d_pull_plane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "_f3d_parting_tool": tool,
            "isTangentChain": true,
            "draftDefinition": {"_type": "AngleExtentDefinition",
                                "angle": param("d7", "5 deg", 5f64.to_radians(), "deg")}});
        if two_sided {
            detail["_f3d_angle_two"] = param("d8", "3 deg", 3f64.to_radians(), "deg");
        }
        items.push(
            json!({"index": 2, "name": "Draft1", "objectType": "DraftFeature",
                          "detail": detail}),
        );
        let dump = dump(json!({
            "schema": "mitcad-f3d-dump", "schema_version": 2,
            "source": {"mode": "f3d_stream", "file": "test.f3d"},
            "parameters": {"model": [
                {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm"},
                {"name": "d3", "expression": "0.0 deg", "value": 0.0, "unit": "deg"},
                {"name": "d7", "expression": "5 deg", "value": 5f64.to_radians(), "unit": "deg"},
                {"name": "d8", "expression": "3 deg", "value": 3f64.to_radians(), "unit": "deg"}
            ]},
            "timeline": {"items": items}
        }));
        let mut doc = Document::new(kernel());
        let report = import_design(&mut doc, &dump, &mut NoGeometry, &Options::default());
        let query = json!({"query": "feature", "uid": "F3"}).to_string();
        let def = doc
            .query(&query)
            .ok()
            .and_then(|a| serde_json::from_str::<Value>(&a).ok())
            .map(|a| a["def"].clone())
            .filter(|d| d["type"] == "draft");
        (report, def)
    };

    let (report, def) = run(json!([face(&top), face(&bottom)]), false);
    let item = report.items.iter().find(|i| i.name == "Draft1").unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Read));
    let def = def.expect("a draft");
    assert_eq!(
        def["faces"],
        json!([sides[0].to_string(), sides[1].to_string()]),
        "{def}"
    );
    let name = |a: &mitcad_model::FaceName, b: &mitcad_model::FaceName| {
        mitcad_model::EdgeName::new(a.clone(), b.clone()).to_string()
    };
    // Each side meets both faces of the tool, in the faces' order.
    assert_eq!(
        def["parting_edges"],
        json!([
            name(&sides[0], &top),
            name(&sides[0], &bottom),
            name(&sides[1], &top),
            name(&sides[1], &bottom)
        ]),
        "{def}"
    );
    // The pull direction as `pull`, as the Draft command writes it
    // (mitcad#4819), not as the plane.
    assert_eq!(def["pull"], "xy", "{def}");
    assert!(def.get("plane").is_none(), "{def}");
    assert!(def.get("angle2").is_none(), "{def}");

    // One face of the tool: the edges along it.
    let (_, def) = run(json!([face(&top)]), false);
    assert_eq!(
        def.expect("a draft")["parting_edges"],
        json!([name(&sides[0], &top), name(&sides[1], &top)])
    );

    // Two-sided (mitcad#4819): the second angle drafts the faces on the
    // other side of the parting line; parametric, its sides inferred.
    let (report, def) = run(json!([face(&top)]), true);
    let item = report.items.iter().find(|i| i.name == "Draft1").unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Inferred));
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("two-sided")),
        "{}",
        report.text()
    );
    let def = def.expect("a draft");
    assert_eq!(def["angle"], "d7", "{def}");
    assert_eq!(def["angle2"], "d8", "{def}");
    assert_eq!(def["pull"], "xy", "{def}");
    assert_eq!(
        def["parting_edges"],
        json!([name(&sides[0], &top), name(&sides[1], &top)])
    );
}

/// A shell whose removed face the `.ipt` decoder named takes that face, also
/// without a history; a named face that is not on the replay's body leaves
/// the removed faces to the history (mitcad#6194).
#[test]
fn a_shell_removes_the_face_the_file_names() {
    let kernel = || MockKernel {
        face_listing: true,
        ..replay_kernel()
    };
    let base = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(base.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let top = reference.bodies()[0]
        .shape
        .faces
        .iter()
        .find(|f| f.role == "end")
        .cloned()
        .expect("a top face");
    let on_top = face_point(&top).map(|x| x / 10.0);
    // The file's history: nothing, the block, the block hollowed out with
    // its top removed.
    let block = shapes(&reference);
    add(
        &mut reference,
        json!({"type": "shell", "body": "F2.b0", "faces": [top.to_string()], "inside": 1,
               "tangent_chain": false}),
    );
    let mut history = TestGeometry {
        states: vec![Vec::new(), block, shapes(&reference)],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let run = |point: [f64; 3], geometry: &mut dyn StoredGeometry<MockShape>| {
        let mut items = base.clone();
        items.push(
            json!({"index": 2, "name": "Shell1", "objectType": "ShellFeature",
            "detail": {"inputEntities": [
                           {"kind": "body", "objectType": "BRepBody",
                            "_f3d": {"producer": 1, "body_index": 0}},
                           {"kind": "face", "objectType": "BRepFace",
                            "geometry": {"type": "Plane"}, "point_on_face": point,
                            "_f3d": {"recipe": "bounded_face"}}],
                       "insideThickness": {"kind": "parameter", "value": 0.1},
                       "isTangentChain": false, "shellType": "SharpOffsetShellType",
                       "_ipt_removed_faces": 1}}),
        );
        let mut doc = Document::new(kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            geometry,
            &Options::default(),
        );
        // The faces the shell removed.
        let faces = report.items[2].features.first().map(|uid| {
            let value: Value = serde_json::from_str(
                &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
                    .unwrap(),
            )
            .unwrap();
            value["def"]["faces"].clone()
        });
        (report, faces)
    };
    let (report, faces) = run(on_top, &mut NoGeometry);
    let shell = &report.items[2];
    assert_eq!(shell.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(shell.input_provenance, Some(InputProvenance::Read));
    assert_eq!(faces, Some(json!([top.to_string()])));

    // A face not on the body: the face the next state lost.
    let (report, faces) = run([500.0, 500.0, 500.0], &mut history);
    let shell = &report.items[2];
    assert_eq!(shell.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(
        shell.input_provenance,
        Some(InputProvenance::Inferred),
        "{}",
        report.text()
    );
    assert_eq!(faces, Some(json!([top.to_string()])));
}
