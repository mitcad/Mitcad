// SPDX-License-Identifier: MIT
//! Body operations: combines, splits, copies and removals, and how the bodies they use are found.

use super::*;
use mitcad_model_api::DocumentApi;

/// The body fingerprint of an external dump for a replayed body (its volume in
/// cm³, as the test kernel measures it).
fn body_fingerprint(doc: &Document<MockKernel>, uid: &str) -> Value {
    let shape = doc.body_shape(uid.parse().unwrap()).unwrap();
    let volume = doc.kernel().mass_properties(shape).unwrap().volume / 1000.0;
    json!({"kind": "body", "objectType": "BRepBody", "name": doc.body_name(uid.parse().unwrap()),
           "volume": volume})
}

#[test]
fn add_in_body_operations_map_to_mitcad_features() {
    // Two blocks, then a combine, a circular pattern of the first extrude
    // and a mirror of the remaining body, as external dumps give them.
    let first = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let bodies: Vec<String> = reference
        .bodies()
        .iter()
        .map(|b| b.uid.to_string())
        .collect();
    assert_eq!(bodies.len(), 2, "two extrudes of the same region set");
    let target = body_fingerprint(&reference, &bodies[0]);
    let tool = body_fingerprint(&reference, &bodies[1]);
    let mut items = first;
    items.push(
        json!({"index": 3, "name": "Combine1", "objectType": "CombineFeature",
        "detail": {"targetBody": target, "toolBodies": [tool], "operation": "CutFeatureOperation",
                   "isKeepToolBodies": true, "isNewComponent": false}}),
    );
    items.push(json!({"index": 4, "name": "C-Pattern1", "objectType": "CircularPatternFeature",
        "detail": {"inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature",
                                      "name": "Extrude1", "timeline_index": 1}],
                   "patternEntityType": "FeaturesPatternType",
                   "axis": {"kind": "construction_axis", "name": "Z", "origin": "Z"},
                   "quantity": param("d6", "4", 4.0, ""), "totalAngle": param("d7", "360 deg", std::f64::consts::TAU, "deg"),
                   "isSymmetric": false, "patternComputeOption": "IdenticalPatternCompute",
                   "suppressedElementsIds": [2]}}));
    let mut dump = timeline_dump(items);
    for (name, expression, unit) in [("d6", "4", ""), ("d7", "360 deg", "deg")] {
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
    let mut doc = Document::new(replay_kernel());
    let report = import_design(&mut doc, &dump, &mut NoGeometry, &Options::default());
    let def = |uid: &str| -> Value {
        serde_json::from_str::<Value>(
            &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                .unwrap(),
        )
        .unwrap()["def"]
            .clone()
    };
    assert_eq!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let combine = def(&report.items[3].features[0]);
    assert_eq!(combine["target"], bodies[0].as_str());
    assert_eq!(combine["tools"], json!([bodies[1]]));
    assert_eq!(combine["operation"], "cut");
    assert_eq!(combine["keep_tools"], true);
    let pattern = &report.items[4];
    assert_eq!(pattern.outcome, Outcome::Parametric, "{}", report.text());
    let pattern = def(&pattern.features[0]);
    assert_eq!(
        pattern["objects"],
        json!({"type": "features", "features": ["F2"]})
    );
    assert_eq!(pattern["axis"], json!("z"));
    assert_eq!(pattern["quantity"], "d6");
    assert_eq!(pattern["angle"], "d7");
    assert_eq!(pattern["compute"], "identical");
    assert_eq!(pattern["suppressed_elements"], json!([2]));
}

#[test]
fn bodies_the_decoder_named_are_found_by_points_on_their_edges() {
    // A block, then a move of it, the body given as the decoder gives it:
    // names and middle points of some of its edges (cm).
    let first = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(MockKernel {
        edge_points: true,
        ..replay_kernel()
    });
    import_design(
        &mut reference,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (uid, shape) = (reference.bodies()[0].uid, shapes(&reference)[0].clone());
    let points: Vec<[f64; 3]> = shape
        .edges
        .iter()
        .take(3)
        .map(|(a, b)| edge_point(a, b).map(|x| x / 10.0))
        .collect();
    let body = |points: Value| {
        json!({"kind": "body", "objectType": "BRepBody",
               "_f3d": {"recipe": "body", "entities": [[{"tag": "304", "kind": 7, "ops": []}]],
                        "edge_points": points}})
    };
    let replay_with = |body: Value, definition: Value| {
        let mut items = first.clone();
        let transform = json!([
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 0.5],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0]
        ]);
        let mut detail = json!({"inputEntities": [body], "transform": transform});
        if !definition.is_null() {
            detail["definition"] = definition;
        }
        let item = json!({"index": 2, "name": "Move1", "objectType": "MoveFeature",
                          "detail": detail});
        items.push(item);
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
    let replay = |body: Value| replay_with(body, Value::Null);
    let (report, def) = replay(body(json!(points)));
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def = def.unwrap();
    assert_eq!(def["bodies"], json!([uid.to_string()]));
    assert_eq!(def["transform"]["matrix"][0][3], json!(10.0));
    // Without its definition decoded: the matrix stands in.
    assert_eq!(
        report.items[2].input_provenance,
        Some(InputProvenance::Unknown)
    );
    // A free move as decoded: the matrix is its input.
    let (report, def) = replay_with(
        body(json!(points)),
        json!({"_type": "MoveFeatureFreeMoveDefinition"}),
    );
    assert_eq!(def.unwrap()["transform"]["type"], "free");
    assert_eq!(
        report.items[2].input_provenance,
        Some(InputProvenance::Read)
    );
    // A translation along the axes by its distances (cm).
    let (report, def) = replay_with(
        body(json!(points)),
        json!({"_type": "MoveFeatureTranslateXYZDefinition",
               "xDistance": param("d5", "10 mm", 1.0, "mm"),
               "yDistance": param("d6", "5 mm", 0.5, "mm"),
               "zDistance": param("d7", "0 mm", 0.0, "mm")}),
    );
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def = def.unwrap();
    assert_eq!(def["transform"]["type"], "translate_xyz", "{def}");
    assert_eq!(
        report.items[2].input_provenance,
        Some(InputProvenance::Read)
    );
    // A point on no edge of the replay: not found.
    let (report, _) = replay(body(json!([[123.0, 0.0, 0.0]])));
    assert_ne!(report.items[2].outcome, Outcome::Parametric);
}

/// A removal and a copy of bodies, found by the points of the body's edges.
#[test]
fn a_removal_and_a_copy_of_bodies_are_features() {
    let first = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(MockKernel {
        edge_points: true,
        ..replay_kernel()
    });
    import_design(
        &mut reference,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (uid, shape) = (reference.bodies()[0].uid, shapes(&reference)[0].clone());
    let points: Vec<[f64; 3]> = shape
        .edges
        .iter()
        .take(3)
        .map(|(a, b)| edge_point(a, b).map(|x| x / 10.0))
        .collect();
    let body = json!({"kind": "body", "objectType": "BRepBody",
                      "_f3d": {"recipe": "body", "entities": [[{"tag": "304", "kind": 7, "ops": []}]],
                               "edge_points": points}});
    let replay = |object_type: &str, name: &str, detail: Value| {
        let mut items = first.clone();
        items.push(json!({"index": 2, "name": name, "objectType": object_type,
                          "detail": detail,
                          "_f3d": {"base_name": name.trim_end_matches(char::is_numeric)}}));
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
        let def = report.items[2].features.first().map(|uid| {
            serde_json::from_str::<Value>(
                &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                    .unwrap(),
            )
            .unwrap()["def"]
                .clone()
        });
        (report, doc, def)
    };
    let (report, doc, def) = replay(
        "RemoveFeature",
        "RemoveBody-Body1",
        json!({"itemToRemove": body}),
    );
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(
        def.unwrap(),
        json!({"type": "remove_body", "bodies": [uid.to_string()]})
    );
    assert!(doc.bodies().is_empty());
    let (report, doc, def) = replay(
        "CopyPasteBodies",
        "CopyPasteBodies1",
        json!({"sourceBody": [body]}),
    );
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def = def.unwrap();
    assert_eq!(def["type"], json!("move"));
    assert_eq!(def["copy"], json!(true));
    assert_eq!(doc.bodies().len(), 2);
    // A cut whose body the file lost keeps the cached result: not a feature.
    let (report, _, _) = replay("CopyPasteBodies", "CutPasteBodies1", json!({}));
    assert_ne!(report.items[2].outcome, Outcome::Parametric);
    assert!(
        report.items[2]
            .note
            .as_deref()
            .is_some_and(|n| n.contains("missing in the file")),
        "{}",
        report.text()
    );
}

/// A combine named only by the items that made its bodies (the decoder's
/// `_f3d.producer`, mitcad#96), whose tool the file consumed: the history
/// keeps the tool as it was, so it is left out from the combine's state
/// on, and the combine comes in with its tool consumed.
#[test]
fn a_combine_finds_its_bodies_by_their_producers_and_consumes_its_tool() {
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(vec![
            two_rectangles(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]),
        &mut NoGeometry,
        &Options::default(),
    );
    let s0 = shapes(&reference);
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": small}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    let s1 = shapes(&reference);
    let tool = reference
        .body_shape("F3.b0".parse().unwrap())
        .unwrap()
        .clone();
    add(
        &mut reference,
        json!({"type": "combine", "target": "F2.b0", "tools": ["F3.b0"], "operation": "join"}),
    );
    let mut s2 = shapes(&reference);
    s2.push(tool);
    let produced = |producer: i64| {
        json!({"kind": "body", "objectType": "BRepBody",
               "_f3d": {"producer": producer, "body_index": 0}})
    };
    let items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 3, "name": "Combine1", "objectType": "CombineFeature",
               "detail": {"targetBody": produced(1), "toolBodies": [produced(2)],
                          "operation": "JoinFeatureOperation", "isKeepToolBodies": false}}),
    ];
    let mut geometry = TestGeometry {
        states: vec![s0, s1, s2],
        items: HashMap::from([(1, 0), (2, 1), (3, 2)]),
        ids: true,
        ..TestGeometry::default()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    let combine = &report.items[3];
    assert_eq!(combine.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(combine.verified, Some(true));
    let def: Value = serde_json::from_str(
        &doc.query(&format!(
            r#"{{"query": "feature", "uid": "{}"}}"#,
            combine.features[0]
        ))
        .unwrap(),
    )
    .unwrap();
    let tool = &report.items[2].features[0];
    assert_eq!(def["def"]["tools"], json!([format!("{tool}.b0")]));
    assert_ne!(def["def"]["keep_tools"], true);
    // The file's join keeps its pieces in one body (mitcad#2986).
    assert_eq!(def["def"]["one_body"], true, "{def}");
    // The stored design without the consumed tool: nothing to replace.
    assert_eq!(doc.bodies().len(), 1);
    assert_eq!(report.bodies.len(), 1, "{}", report.text());
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
}

/// A split whose history holds two operations (the first piece cut off,
/// then the rest split), only the second named by the item, comes in as two
/// base features (mitcad#181): the bodies the item made are the new bodies
/// of both, in the file's order, the bodies the file keeps keeping their
/// ids (`StoredBody::lineage`). A later input naming the split's first new
/// body (`body_index` 0) is the piece the first operation cut off, as it is
/// after the second.
#[test]
fn a_split_in_two_operations_made_the_new_bodies_of_both() {
    wall_clock();
    let whole = MockShape::imported("whole", 12);
    let kept = MockShape::imported("kept piece", 6);
    let rest = MockShape::imported("rest", 9);
    let first = MockShape::imported("first new piece", 7);
    let second = MockShape::imported("second new piece", 8);
    let items = vec![
        json!({"index": 0, "name": "Base Feature1", "objectType": "BaseFeature"}),
        json!({"index": 1, "name": "Split1", "objectType": "SplitBodyFeature", "detail": {}}),
    ];
    let mut geometry = TestGeometry {
        states: vec![
            vec![whole.clone()],
            vec![rest.clone(), kept.clone()],
            vec![first.clone(), kept.clone(), second.clone()],
        ],
        items: HashMap::from([(0, 0), (1, 2)]),
        starts: HashMap::from([(1, 0)]),
        ids: true,
        lineages: vec![vec![1], vec![2, 1], vec![2, 1, 3]],
        ..TestGeometry::default()
    };
    let mut doc = Document::new(replay_kernel());
    let dump = timeline_dump(items);
    let options = Options::default();
    let mut importer = Importer {
        lost_edges: Default::default(),
        body_scope: body_scope::Scope::capture(&doc).enter(&doc),
        families: &crate::ReplayFamilies,
        oracle: Oracle::new(&mut geometry),
        doc: &mut doc,
        dump: &dump,
        options: &options,
        params: ParamMap::default(),
        sketches: HashMap::new(),
        features: HashMap::new(),
        report: DesignReport::default(),
        pending: Vec::new(),
        mesh_bodies: Vec::new(),
        meshes_before_moves: Vec::new(),
        translating: None,
        cut_sources: std::cell::OnceCell::new(),
        pasted_from_elsewhere: Default::default(),
        cleaned_bodies: Default::default(),
        cleaned_bases: Default::default(),
        cleaning: false,
        finishing: false,
        undo_floor: 0,
        file_ends: Vec::new(),
        items_low: 0,
        low_from: None,
        unchanged: Default::default(),
        defined: Default::default(),
        at_final: false,
        past_states: false,
        cut_both_sides: false,
        started: std::time::Instant::now(),
        components: components::Components::default(),
        component: ComponentUid::ROOT,
        sketch_copies: HashMap::new(),
        part_sketches: HashMap::new(),
        stopped_at: Cell::new(None),
        trying: false,
        alternatives: HashMap::new(),
        guesses: None,
        defer_guesses: false,
        own_state: None,
        untranslated: None,
        faces_refused: false,
        departure_traced: false,
        face_surplus: 0,
        surplus_traced: 0,
        missing_fonts: Vec::new(),
        kernel_failed: false,
        unbuilt_dressups: None,
        start_bases: HashMap::new(),
        sliver_profiles: HashMap::new(),
        deadline: None,
        captures: captures::Captures::default(),
        memory_released: 0,
        frame_entities: Default::default(),
        workers: Default::default(),
        learn: None,
        dressups: HashMap::new(),
        notes: Default::default(),
        suppressed: Default::default(),
        made_ahead: HashMap::new(),
        exact_pairs: None,
        waited: Default::default(),
        deviations: Default::default(),
        deviated: Default::default(),
        deviated_log: Default::default(),
        deviation_points: Default::default(),
        sources: None,
        linker: None,
        focus_paths: HashMap::new(),
        link_paths: Default::default(),
    };
    importer.run();
    assert_eq!(
        importer.report.items[1].outcome,
        Outcome::Fallback,
        "{}",
        importer.report.text()
    );
    let (made, own) = importer.made_by(1);
    assert!(!own);
    let histories: Vec<String> = made
        .iter()
        .map(|b| importer.doc.body_shape(*b).unwrap().history.clone())
        .collect();
    assert_eq!(histories.len(), 2, "{histories:?}");
    assert!(histories[0].contains("first new piece"), "{histories:?}");
    assert!(histories[1].contains("second new piece"), "{histories:?}");
}

/// The bodies a cut with decoded participants is tried on (mitcad#181):
/// where the history's state changed only the bodies the file names, not
/// all bodies as well (on all bodies the cut gives those the same, and the
/// others must stay); where it changed others too, all bodies are tried.
#[test]
fn named_participants_alone_when_the_history_changed_only_them() {
    wall_clock();
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(vec![
            two_rectangles(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]),
        &mut NoGeometry,
        &Options::default(),
    );
    let s0 = shapes(&reference);
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": small}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    let s1 = shapes(&reference);
    let items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let named = mitcad_dump::Reference::from_map(
        json!({"kind": "body", "objectType": "BRepBody",
               "_f3d": {"producer": 1, "body_index": 0}})
        .as_object()
        .unwrap()
        .clone(),
    );
    let cut_first = MockShape::imported("the first block cut", 9);
    let cut_second = MockShape::imported("the second block cut", 9);
    for (after, alone) in [
        (vec![cut_first.clone(), s1[1].clone()], true),
        (vec![cut_first, cut_second], false),
    ] {
        let mut geometry = TestGeometry {
            // (The stored design is the bodies before the cut, so that the
            // end of the replay leaves them.)
            states: vec![s0.clone(), s1.clone(), after, s1.clone()],
            items: HashMap::from([(1, 0), (2, 1), (3, 2)]),
            ids: true,
            ..TestGeometry::default()
        };
        let mut doc = Document::new(replay_kernel());
        let dump = timeline_dump(items.clone());
        let options = Options::default();
        let mut importer = Importer {
            lost_edges: Default::default(),
            body_scope: body_scope::Scope::capture(&doc).enter(&doc),
            families: &crate::ReplayFamilies,
            oracle: Oracle::new(&mut geometry),
            doc: &mut doc,
            dump: &dump,
            options: &options,
            params: ParamMap::default(),
            sketches: HashMap::new(),
            features: HashMap::new(),
            report: DesignReport::default(),
            pending: Vec::new(),
            mesh_bodies: Vec::new(),
            meshes_before_moves: Vec::new(),
            translating: None,
            cut_sources: std::cell::OnceCell::new(),
            pasted_from_elsewhere: Default::default(),
            cleaned_bodies: Default::default(),
            cleaned_bases: Default::default(),
            cleaning: false,
            finishing: false,
            undo_floor: 0,
            file_ends: Vec::new(),
            items_low: 0,
            low_from: None,
            unchanged: Default::default(),
            defined: Default::default(),
            at_final: false,
            past_states: false,
            cut_both_sides: false,
            started: std::time::Instant::now(),
            components: components::Components::default(),
            component: ComponentUid::ROOT,
            sketch_copies: HashMap::new(),
            part_sketches: HashMap::new(),
            stopped_at: Cell::new(None),
            trying: false,
            alternatives: HashMap::new(),
            guesses: None,
            defer_guesses: false,
            own_state: None,
            untranslated: None,
            faces_refused: false,
            departure_traced: false,
            face_surplus: 0,
            surplus_traced: 0,
            missing_fonts: Vec::new(),
            kernel_failed: false,
            unbuilt_dressups: None,
            start_bases: HashMap::new(),
            sliver_profiles: HashMap::new(),
            deadline: None,
            captures: captures::Captures::default(),
            memory_released: 0,
            frame_entities: Default::default(),
            workers: Default::default(),
            learn: None,
            dressups: HashMap::new(),
            notes: Default::default(),
            suppressed: Default::default(),
            made_ahead: HashMap::new(),
            exact_pairs: None,
            waited: Default::default(),
            deviations: Default::default(),
            deviated: Default::default(),
            deviated_log: Default::default(),
            deviation_points: Default::default(),
            sources: None,
            linker: None,
            focus_paths: HashMap::new(),
            link_paths: Default::default(),
        };
        importer.run();
        let first = importer.report.items[1].features[0].clone();
        let sketch = importer.sketches[&0].uid;
        let options = importer.participant_options(3, &Some(vec![named.clone()]), "cut", sketch);
        let decoded = vec![format!("{first}.b0")];
        if alone {
            assert_eq!(options, vec![decoded], "{}", importer.report.text());
        } else {
            assert_eq!(
                options,
                vec![decoded, Vec::new()],
                "{}",
                importer.report.text()
            );
        }
    }
}

#[test]
fn planar_faces_are_found_once_per_body_shape() {
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &block_dump());
    let found = || mitcad_import_replay::internal::refs::planar_faces(&doc);
    let plain = found();
    assert!(!plain.is_empty());
    let kept = mitcad_import_replay::internal::refs::KeptPlanes::new();
    assert_eq!(found(), plain);
    assert_eq!(found(), plain);
    // Kept by version: the same version is not looked at again.
    let finds = std::cell::Cell::new(0);
    let find = || {
        finds.set(finds.get() + 1);
        Vec::new()
    };
    mitcad_import_base::planes::planes_of(1, find);
    mitcad_import_base::planes::planes_of(1, find);
    mitcad_import_base::planes::planes_of(2, find);
    assert_eq!(finds.get(), 2);
    drop(kept);
    // Not kept outside an import.
    mitcad_import_base::planes::planes_of(1, find);
    assert_eq!(finds.get(), 3);
}

/// A combine whose target is in one component and its tool in another
/// (the file's assembly context, mitcad#104): the tool comes in by its
/// occurrence link, and the combine goes where its target is.
#[test]
fn a_combine_takes_a_tool_of_another_component_by_its_link() {
    let produced = |producer: i64| {
        json!({"kind": "body", "objectType": "BRepBody",
               "_f3d": {"producer": producer, "body_index": 0}})
    };
    let owned = |mut item: Value, owner: u64| {
        item["_f3d"]["component"] = json!(owner);
        item
    };
    let mut value: Value = serde_json::to_value(timeline_dump(vec![
        owned(rectangle_sketch(0), 3),
        owned(extrude(1, 0, "NewBodyFeatureOperation", "d2"), 3),
        owned(rectangle_sketch(2), 10),
        owned(extrude(3, 2, "NewBodyFeatureOperation", "d2"), 10),
        owned(
            json!({"index": 4, "name": "Combine1", "objectType": "CombineFeature",
                   "detail": {"targetBody": produced(3), "toolBodies": [produced(1)],
                              "operation": "CutFeatureOperation", "isKeepToolBodies": true}}),
            10,
        ),
    ]))
    .unwrap();
    value["document"] = json!({"root_component": "Assembly"});
    value["components"] = json!([
        {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
        {"name": "Plate", "_f3d": {"object_id": 10}}]);
    value["occurrences"] = json!([
        {"component": "Plate", "_f3d": {"component_object": 10},
         "transform": [[1.0, 0.0, 0.0, 5.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0],
                       [0.0, 0.0, 0.0, 1.0]]}]);
    let dump = Dump::from_json(&value.to_string()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let combine = &report.items[4];
    assert_eq!(combine.outcome, Outcome::Parametric, "{}", report.text());
    let uid: FeatureUid = combine.features[0].parse().unwrap();
    let plate = doc.assembly().components[0].uid;
    assert_eq!(doc.feature(uid).unwrap().component, plate);
    let def: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    let tool = format!("{}.b0", report.items[1].features[0]);
    assert_eq!(def["def"]["tools"], json!([tool]));
    assert_eq!(
        def["def"]["tool_links"],
        json!({tool.clone(): {"target": "O1"}})
    );
    // The root's block, moved into Plate (5 cm back along X), cut it.
    let target = format!("{}.b0", report.items[3].features[0]);
    let cut = &doc.body_shape(target.parse().unwrap()).unwrap().history;
    assert!(
        cut.starts_with("cut(") && cut.contains(",-50,0,0)"),
        "{cut}"
    );
}

/// A combine whose history state is a cut while its detail says join: the
/// history's guesses find the cut, unless the `.ipt` decoder read the
/// operation from the record (`_ipt_inputs`), whose operation is not
/// guessed (mitcad#60: a guessed cut of a coil's body took gigabytes).
#[test]
fn a_combine_operation_read_from_its_record_is_not_guessed() {
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(vec![
            two_rectangles(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]),
        &mut NoGeometry,
        &Options::default(),
    );
    let s0 = shapes(&reference);
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": small}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    let s1 = shapes(&reference);
    add(
        &mut reference,
        json!({"type": "combine", "target": "F2.b0", "tools": ["F3.b0"], "operation": "cut",
               "keep_tools": true}),
    );
    let s2 = shapes(&reference);
    let produced = |producer: i64| {
        json!({"kind": "body", "objectType": "BRepBody",
               "_f3d": {"producer": producer, "body_index": 0}})
    };
    let outcome = |laid_out: bool| {
        let mut detail = json!({"targetBody": produced(1), "toolBodies": [produced(2)],
                                "operation": "JoinFeatureOperation", "isKeepToolBodies": true});
        if laid_out {
            detail["_ipt_inputs"] = json!(true);
        }
        let items = vec![
            two_rectangles(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            extrude(2, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 3, "name": "Combine1", "objectType": "CombineFeature",
                   "detail": detail}),
        ];
        let mut geometry = TestGeometry {
            states: vec![s0.clone(), s1.clone(), s2.clone()],
            items: HashMap::from([(1, 0), (2, 1), (3, 2)]),
            ids: true,
            ..TestGeometry::default()
        };
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut geometry,
            &Options::default(),
        );
        (report.items[3].outcome, report.text())
    };
    let (guessed, text) = outcome(false);
    assert_eq!(guessed, Outcome::Parametric, "{text}");
    let (read, text) = outcome(true);
    assert_ne!(read, Outcome::Parametric, "{text}");
}

/// A join or intersection that consumes its tools gives the same solid
/// whichever of its bodies is the target (mitcad#181): such combines share
/// a key, those keeping their tools or cutting have none.
#[test]
fn combines_of_the_same_bodies_give_the_same_result() {
    let combine = |target: &str, tools: &[&str], operation: &str, keep: bool| {
        Candidate::new(json!({"type": "combine", "target": target, "tools": tools,
                              "operation": operation, "keep_tools": keep}))
    };
    let a = same_result_combine(&combine("F1.b0", &["F2.b0", "F3.b0"], "join", false));
    let b = same_result_combine(&combine("F2.b0", &["F1.b0", "F3.b0"], "join", false));
    assert!(a.is_some());
    assert_eq!(a, b);
    assert_ne!(
        a,
        same_result_combine(&combine("F1.b0", &["F2.b0"], "join", false))
    );
    assert!(same_result_combine(&combine("F1.b0", &["F2.b0"], "intersect", false)).is_some());
    assert_eq!(
        same_result_combine(&combine("F1.b0", &["F2.b0"], "join", true)),
        None
    );
    assert_eq!(
        same_result_combine(&combine("F1.b0", &["F2.b0"], "cut", false)),
        None
    );
}

/// A cut that divides its target in two: the target keeps the record of
/// the item that made it, so the cut's own records are its new pieces
/// only, and a removal naming the cut's first record takes the first new
/// piece, not the target's remaining one (the pieces come out in the
/// replay's order, which is not the file's).
#[test]
fn a_removal_by_a_cuts_record_takes_a_new_piece_not_the_target() {
    let produced = |producer: i64, index: i64| {
        json!({"kind": "body", "objectType": "BRepBody",
               "_f3d": {"producer": producer, "body_index": index}})
    };
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 3, "name": "Combine1", "objectType": "CombineFeature",
               "detail": {"targetBody": produced(1, 0), "toolBodies": [produced(2, 0)],
                          "operation": "CutFeatureOperation", "isKeepToolBodies": true}}),
        json!({"index": 4, "name": "RemoveBody-Body3", "objectType": "RemoveFeature",
               "detail": {"itemToRemove": produced(3, 0)}}),
    ];
    let mut doc = Document::new(replay_kernel());
    doc.kernel().split.set(Some(2));
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let combine = &report.items[3];
    assert_eq!(combine.outcome, Outcome::Parametric, "{}", report.text());
    let remove = &report.items[4];
    assert_eq!(remove.outcome, Outcome::Parametric, "{}", report.text());
    let def: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": remove.features[0]}).to_string())
            .unwrap(),
    )
    .unwrap();
    // The new piece of the cut (the cut's own body), not the target F2.b0.
    assert_eq!(
        def["def"]["bodies"],
        json!([format!("{}.b0", combine.features[0])]),
        "{}",
        report.text()
    );
}

const COMBINE_LOCAL_DOCUMENT: &str = "c0ffee00-0000-4000-8000-0000000000a1";

fn combine_body_from(producer: i64) -> Value {
    json!({"kind": "body", "objectType": "BRepBody",
           "_f3d": {"producer": producer, "body_index": 0,
                    "document": COMBINE_LOCAL_DOCUMENT,
                    "recipe": "body", "found": "the body is not in the history state",
                    "entities": [[{"tag": "resolved-by-producer", "kind": 0, "ops": [1]}]]}})
}

fn combine_lost_body(found: &str) -> Value {
    json!({"kind": "body", "objectType": "BRepBody",
           "_f3d": {"object_id": 700, "recipe": "body", "found": found,
                    "document": COMBINE_LOCAL_DOCUMENT,
                    "entities": [[{"tag": "deleted-tool", "kind": 0, "ops": [99]}]]}})
}

fn combine_with_tools(tools: Vec<Value>, keep: bool) -> (Document<MockKernel>, DesignReport) {
    combine_with_tools_and_documents(tools, keep, Vec::new(), None)
}

fn combine_with_tools_and_documents(
    tools: Vec<Value>,
    keep: bool,
    external: Vec<Value>,
    target: Option<Value>,
) -> (Document<MockKernel>, DesignReport) {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "NewBodyFeatureOperation", "d2"),
        extrude(3, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 4, "name": "Combine1", "objectType": "CombineFeature",
               "detail": {"targetBody": target.unwrap_or_else(|| combine_body_from(1)), "toolBodies": tools,
                          "operation": "JoinFeatureOperation", "isKeepToolBodies": keep}}),
    ];
    let mut value = serde_json::to_value(timeline_dump(items)).unwrap();
    value["_f3d"] = json!({"external_documents": external});
    let mut doc = Document::new(replay_kernel());
    let report = import_design(&mut doc, &dump(value), &mut NoGeometry, &Options::default());
    (doc, report)
}

/// A stale selection can retain records of copies a resized pattern no
/// longer produces. Omit only the references the stream proves lost, keep
/// every resolved tool, and report the shortened selection as inferred.
#[test]
fn a_combine_omits_lost_tools_but_keeps_all_resolved_tools() {
    let local = combine_lost_body("the body is not in the history state");
    let mut local_case = local.clone();
    local_case["_f3d"]["document"] = json!(COMBINE_LOCAL_DOCUMENT.to_ascii_uppercase());
    let mut no_document = local.clone();
    no_document["_f3d"]
        .as_object_mut()
        .unwrap()
        .remove("document");
    for keep in [false, true] {
        for lost in [
            None,
            Some(local.clone()),
            Some(local_case.clone()),
            Some(no_document.clone()),
        ] {
            let inferred = lost.is_some();
            let mut tools = vec![combine_body_from(2)];
            if let Some(orphan) = lost {
                tools.push(orphan);
            }
            tools.push(combine_body_from(3));
            let (doc, report) = combine_with_tools(tools, keep);
            let item = &report.items[4];
            assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
            assert_eq!(
                item.input_provenance,
                Some(if inferred {
                    InputProvenance::Inferred
                } else {
                    InputProvenance::Read
                }),
                "{}",
                report.text()
            );
            if inferred {
                assert!(
                    item.note.as_deref().is_some_and(|note| note
                        .contains("1 of its 3 tool body references are lost in the file")),
                    "{}",
                    report.text()
                );
            }
            let def: Value = serde_json::from_str(
                &doc.query(&json!({"query": "feature", "uid": item.features[0]}).to_string())
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(
                def["def"]["tools"],
                json!([
                    format!("{}.b0", report.items[2].features[0]),
                    format!("{}.b0", report.items[3].features[0])
                ])
            );
            assert_eq!(def["def"]["operation"], "join");
            assert_eq!(def["def"]["keep_tools"].as_bool().unwrap_or(false), keep);
            assert_eq!(doc.bodies().len(), if keep { 3 } else { 1 });
        }
    }
}

/// An unresolved body is not necessarily absent from the file: a failed
/// producer, ambiguous recipe or an external dump without stream evidence
/// must keep the combine from silently using only part of its selection.
#[test]
fn a_combine_does_not_omit_unknown_or_ambiguous_tools() {
    let unknown = json!({"kind": "body", "objectType": "BRepBody"});
    let mut producer_not_replayed = combine_lost_body("the body is not in the history state");
    producer_not_replayed["_f3d"]["producer"] = json!(99);
    let mut external = combine_lost_body("the body is not in the history state");
    external["_f3d"]["stored"] = json!("body-record");
    let mut unnamed = combine_lost_body("the body is not in the history state");
    unnamed["_f3d"]["entities"] = json!([]);
    let mut unknown_document = combine_lost_body("the body is not in the history state");
    unknown_document["_f3d"]["document"] = json!("c0ffee00-0000-4000-8000-0000000000d1");
    let mut names_only_in_later_group = combine_lost_body("the body is not in the history state");
    names_only_in_later_group["_f3d"]["entities"] =
        json!([[], [{"tag": "deleted-tool", "kind": 0, "ops": [99]}]]);
    let mut empty_tag = combine_lost_body("the body is not in the history state");
    empty_tag["_f3d"]["entities"] = json!([[{"tag": "", "kind": 0, "ops": [99]}]]);
    let mut geometric_points = combine_lost_body("the body is not in the history state");
    geometric_points["_f3d"]["edge_points"] = json!([[1234.0, 5678.0, 9012.0]]);
    let mut volume_evidence = combine_lost_body("the body is not in the history state");
    volume_evidence["volume"] = json!(1e30);
    let mut geometry_evidence = combine_lost_body("the body is not in the history state");
    geometry_evidence["geometry"] = json!({"type": "Solid"});
    for unresolved in [
        unknown,
        combine_body_from(99),
        producer_not_replayed,
        external,
        unnamed,
        unknown_document,
        names_only_in_later_group,
        empty_tag,
        geometric_points,
        volume_evidence,
        geometry_evidence,
        combine_lost_body("2 bodies fit the names"),
        combine_lost_body("the history state could not be read"),
    ] {
        let (_, report) = combine_with_tools(vec![combine_body_from(2), unresolved.clone()], true);
        assert_ne!(
            report.items[4].outcome,
            Outcome::Parametric,
            "unresolved reference {unresolved}: {}",
            report.text()
        );
    }
    // Local document metadata is not an external reference, but an
    // explicitly declared external GUID remains protected, case ignored.
    let mut declared_external = combine_lost_body("the body is not in the history state");
    declared_external["_f3d"]["document"] = json!("c0ffee00-0000-4000-8000-0000000000b1");
    for metadata in [
        json!({"document_guid": "C0FFEE00-0000-4000-8000-0000000000B1"}),
        json!({"document_guid": "c0ffee00-0000-4000-8000-0000000000c1",
               "guids": ["C0FFEE00-0000-4000-8000-0000000000B1"]}),
    ] {
        let (_, report) = combine_with_tools_and_documents(
            vec![combine_body_from(2), declared_external.clone()],
            true,
            vec![metadata],
            None,
        );
        assert_ne!(
            report.items[4].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
    }
    for tools in [
        Vec::new(),
        vec![combine_lost_body("the body is not in the history state")],
    ] {
        let (_, report) = combine_with_tools(tools, false);
        assert_ne!(
            report.items[4].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
    }
}

/// The history can keep a consumed tool unchanged as cached B-rep data
/// (mitcad#96: a combine named only by the items that made its bodies, the
/// decoder's `_f3d.producer`, finds and consumes its tool). Omitting a
/// genuinely lost reference must not prevent the remaining,
/// producer-resolved tool from being retired from the checked states.
#[test]
fn a_combine_with_lost_references_retires_its_consumed_history_tools() {
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(vec![
            two_rectangles(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]),
        &mut NoGeometry,
        &Options::default(),
    );
    let before_tool = shapes(&reference);
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": small}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    let before_combine = shapes(&reference);
    let tool = reference
        .body_shape("F3.b0".parse().unwrap())
        .unwrap()
        .clone();
    add(
        &mut reference,
        json!({"type": "combine", "target": "F2.b0", "tools": ["F3.b0"], "operation": "join"}),
    );
    let combined = shapes(&reference);
    let mut cached_after = combined.clone();
    cached_after.push(tool);
    let items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 3, "name": "Combine1", "objectType": "CombineFeature",
               "detail": {"targetBody": combine_body_from(1),
                          "toolBodies": [combine_body_from(2),
                              combine_lost_body("the body is not in the history state")],
                          "operation": "JoinFeatureOperation", "isKeepToolBodies": false}}),
    ];
    let mut geometry = TestGeometry {
        states: vec![before_tool, before_combine, cached_after],
        items: HashMap::from([(1, 0), (2, 1), (3, 2)]),
        ids: true,
        ..TestGeometry::default()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.verified, Some(true));
    assert_eq!(item.input_provenance, Some(InputProvenance::Inferred));
    let def: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": item.features[0]}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert!(!def["def"]["keep_tools"].as_bool().unwrap_or(false));
    assert_eq!(
        def["def"]["tools"],
        json!([format!("{}.b0", report.items[2].features[0])])
    );
    // The file's join keeps its pieces in one body (mitcad#2986).
    assert_eq!(def["def"]["one_body"], true, "{def}");
    assert_eq!(doc.bodies().len(), 1);
    assert_eq!(shapes(&doc), combined);
    assert_eq!(report.bodies.len(), 1, "{}", report.text());
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
}

/// A combine whose target and tools the decoder did not read is found with
/// the history (mitcad#3925): its state keeps the consumed tool as it was,
/// so a join that keeps its tool matches it as well as one that consumes
/// it. The decoded keep flag (false) goes first: the join consumes the
/// tool, which leaves the checked states, and the import ends with the
/// file's one body, without a stored-bodies step that takes the kept tool
/// out.
#[test]
fn a_combine_found_with_the_history_follows_the_decoded_keep_flag() {
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(vec![
            two_rectangles(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]),
        &mut NoGeometry,
        &Options::default(),
    );
    let before_tool = shapes(&reference);
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": small}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    let before_combine = shapes(&reference);
    let tool = reference
        .body_shape("F3.b0".parse().unwrap())
        .unwrap()
        .clone();
    add(
        &mut reference,
        json!({"type": "combine", "target": "F2.b0", "tools": ["F3.b0"], "operation": "join"}),
    );
    let combined = shapes(&reference);
    let mut cached_after = combined.clone();
    cached_after.push(tool);
    for (keep, bodies) in [(Some(false), 1), (None, 2)] {
        let mut detail = json!({"operation": "JoinFeatureOperation"});
        if let Some(keep) = keep {
            detail["isKeepToolBodies"] = json!(keep);
        }
        let items = vec![
            two_rectangles(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            extrude(2, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 3, "name": "Combine1", "objectType": "CombineFeature",
                   "detail": detail}),
        ];
        let mut geometry = TestGeometry {
            states: vec![
                before_tool.clone(),
                before_combine.clone(),
                cached_after.clone(),
            ],
            items: HashMap::from([(1, 0), (2, 1), (3, 2)]),
            ids: true,
            ..TestGeometry::default()
        };
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut geometry,
            &Options::default(),
        );
        let item = &report.items[3];
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        assert_eq!(item.verified, Some(true), "{}", report.text());
        assert_eq!(item.input_provenance, Some(InputProvenance::Inferred));
        let def: Value = serde_json::from_str(
            &doc.query(&json!({"query": "feature", "uid": item.features[0]}).to_string())
                .unwrap(),
        )
        .unwrap();
        // Without a decoded flag the history's first match stands: the
        // join that keeps its tool, as before.
        assert_eq!(
            def["def"]["keep_tools"].as_bool().unwrap_or(false),
            keep.is_none(),
            "{keep:?}: {}",
            def["def"]
        );
        assert_eq!(def["def"]["operation"], "join");
        assert_eq!(doc.bodies().len(), bodies, "{keep:?}: {}", report.text());
        if keep == Some(false) {
            assert_eq!(shapes(&doc), combined);
            assert_eq!(report.bodies.len(), 1, "{}", report.text());
            assert!(report.replaced.is_none(), "{}", report.text());
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
    }
}

/// Stale decoder metadata is not enough to discard a tool that its
/// fingerprint still resolves: the replayed body remains an input.
#[test]
fn a_combine_keeps_a_resolved_tool_even_when_its_stream_recipe_looks_lost() {
    let (reference, before) =
        combine_with_tools(vec![combine_body_from(2), combine_body_from(3)], true);
    let expected_tool = format!("{}.b0", before.items[2].features[0]);
    let fingerprint = body_fingerprint(&reference, &expected_tool);
    let mut resolved = combine_lost_body("the body is not in the history state");
    resolved["name"] = fingerprint["name"].clone();
    resolved["volume"] = fingerprint["volume"].clone();
    let (doc, report) = combine_with_tools(vec![resolved, combine_body_from(3)], true);
    let item = &report.items[4];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Unknown));
    let def: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": item.features[0]}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        def["def"]["tools"],
        json!([expected_tool, format!("{}.b0", report.items[3].features[0])])
    );
    assert_eq!(doc.bodies().len(), 3);
}

/// Finding a target by its mass/name fallback does not prove that the
/// declared producer or its document context exists in the replay.
#[test]
fn a_combine_does_not_prove_local_document_from_a_missing_target_producer() {
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            extrude(2, 0, "NewBodyFeatureOperation", "d2"),
            extrude(3, 0, "NewBodyFeatureOperation", "d2"),
        ]),
        &mut NoGeometry,
        &Options::default(),
    );
    let unknown_document = "c0ffee00-0000-4000-8000-0000000000d1";
    let mut target = body_fingerprint(&reference, "F2.b0");
    target["_f3d"] = combine_lost_body("the body is not in the history state")["_f3d"].clone();
    target["_f3d"]["producer"] = json!(99);
    target["_f3d"]["document"] = json!(unknown_document);
    let fp: mitcad_dump::Fingerprint = serde_json::from_value(target.clone()).unwrap();
    assert_eq!(
        refs::resolve_body(&reference, &fp),
        Some("F2.b0".parse().unwrap()),
        "the target is still found by its fingerprint, despite its absent producer"
    );
    let mut orphan = combine_lost_body("the body is not in the history state");
    orphan["_f3d"]["document"] = json!(unknown_document);
    let (_, report) = combine_with_tools_and_documents(
        vec![combine_body_from(2), orphan],
        true,
        Vec::new(),
        Some(target),
    );
    assert_ne!(
        report.items[4].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
}

/// The stored bodies as a blob holds them, by their records
/// (`BREP.test.smbh#<id>`: the same record for the same body in every
/// state), as the file's body records name them.
pub(super) struct RecordGeometry(pub(super) TestGeometry);

impl StoredGeometry<MockShape> for RecordGeometry {
    fn state_count(&mut self) -> usize {
        self.0.state_count()
    }

    fn state(&mut self, index: usize) -> Result<Vec<StoredBody<MockShape>>, String> {
        Ok(self
            .0
            .state(index)?
            .into_iter()
            .map(|mut b| {
                b.source = format!("BREP.test.smbh#{}", b.id.unwrap_or(99));
                b
            })
            .collect())
    }

    fn item_state(&mut self, index: i64) -> Option<usize> {
        self.0.item_state(index)
    }

    fn final_bodies(&mut self) -> Result<Vec<StoredBody<MockShape>>, String> {
        let last = self.0.state_count() - 1;
        self.state(last)
    }
}

/// A reference after a sibling's removal (mitcad#1808): an extrusion made
/// three bodies, a removal took the first, and a move names the third, by
/// its body record and by its index among the extrusion's records (2).
/// The extrusion has two bodies left in the replay, so that index names
/// none of them: the move finds its body through the body's record, as
/// the removal does (the stored body of that record in the state the
/// replay stands for, and the replay's body with its faces and measures),
/// and the state after it is the file's.
#[test]
fn a_reference_after_a_siblings_removal_finds_its_body_by_its_record() {
    // Three rectangles side by side.
    let mut sketch = two_rectangles(0);
    let detail = &mut sketch["detail"];
    for (id, x, y) in [
        ("p8", 7.0, 0.0),
        ("p9", 8.0, 0.0),
        ("p10", 8.0, 2.0),
        ("p11", 7.0, 2.0),
    ] {
        detail["points"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": id, "xyz": [x, y, 0.0]}));
    }
    for (id, a, b) in [
        ("c8", "p8", "p9"),
        ("c9", "p9", "p10"),
        ("c10", "p10", "p11"),
        ("c11", "p11", "p8"),
    ] {
        detail["curves"].as_array_mut().unwrap().push(
            json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b}),
        );
    }
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(vec![sketch.clone()]),
        &mut NoGeometry,
        &Options::default(),
    );
    // The extrusion of the three rectangles: three bodies.
    let regions: Vec<Value> = reference
        .sketch_output("F1".parse().unwrap())
        .unwrap()
        .regions
        .iter()
        .map(|r| json!({"sketch": "F1", "region": r.key.to_string()}))
        .collect();
    assert_eq!(regions.len(), 3);
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": regions,
               "extent": {"type": "distance", "distance": "d2"}, "operation": "new_body"}),
    );
    let s0 = shapes(&reference);
    assert_eq!(s0.len(), 3);
    add(
        &mut reference,
        json!({"type": "remove_body", "bodies": ["F2.b0"]}),
    );
    add(
        &mut reference,
        json!({"type": "move", "bodies": ["F2.b2"],
               "transform": {"type": "free", "matrix": [[1.0, 0.0, 0.0, 0.0],
                                                        [0.0, 1.0, 0.0, 10.0],
                                                        [0.0, 0.0, 1.0, 0.0]]}}),
    );
    let moved = reference
        .body_shape("F2.b2".parse().unwrap())
        .unwrap()
        .clone();
    // The history keeps the removed body as it was (a removal has no state
    // of its own).
    let geometry = TestGeometry {
        states: vec![s0.clone(), vec![s0[0].clone(), s0[1].clone(), moved]],
        items: HashMap::from([(1, 0), (3, 1)]),
        ids: true,
        ..TestGeometry::default()
    };
    // Body objects 300 to 302, records #0 to #2 (the ids of the stored
    // bodies): the first taken out of the design.
    let body = |entity: u64, index: i64| {
        json!({"kind": "body", "objectType": "BRepBody",
               "_f3d": {"producer": 1, "body_index": index, "body_entity": entity}})
    };
    let mut all = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    let profile = all["detail"]["profile"][0].clone();
    all["detail"]["profile"] = json!([profile.clone(), profile.clone(), profile]);
    let items = vec![
        sketch,
        all,
        json!({"index": 2, "name": "RemoveBody-Body1", "objectType": "RemoveFeature",
               "detail": {"itemToRemove": body(300, 0)}}),
        json!({"index": 3, "name": "Move1", "objectType": "MoveFeature",
               "detail": {"inputEntities": [body(302, 2)],
                          "definition": {"_type": "MoveFeatureFreeMoveDefinition"},
                          "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 1.0],
                                        [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]}}),
    ];
    let mut source = serde_json::to_value(timeline_dump(items)).unwrap();
    source["_f3d"] = json!({"appearance": {"bodies": [
        {"entity": 300, "name": "Body1", "blob": "BREP.test.smbh", "record": 0,
         "removed": true},
        {"entity": 301, "name": "Body2", "blob": "BREP.test.smbh", "record": 1},
        {"entity": 302, "name": "Body3", "blob": "BREP.test.smbh", "record": 2}
    ]}});
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &dump(source),
        &mut RecordGeometry(geometry),
        &Options::default(),
    );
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
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(def(2)["bodies"], json!(["F2.b0"]), "{}", report.text());
    // The body of the third record, whichever place the replay gave it
    // among the extrusion's bodies: the state after the move is the file's.
    assert_eq!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(report.items[3].verified, Some(true), "{}", report.text());
    let moved = def(3)["bodies"][0].as_str().unwrap_or_default().to_owned();
    assert!(
        moved.starts_with("F2.b") && moved != "F2.b0",
        "{moved}: {}",
        report.text()
    );
}

/// A reference to a piece of a split (mitcad#4135): a cut leaves a plate in
/// two pieces, and the file gives the cut's new body to the piece the
/// replay keeps the plate's id on (the replay gives it to the first piece
/// in geometric order). A move names that piece by its body record and as
/// the cut's first body: the cut's only body in the replay is the other
/// piece, but the two are pieces of one split, so the record tells which
/// one the move names, and the state after the move is the file's.
#[test]
fn a_reference_to_a_split_piece_takes_the_piece_its_record_names() {
    let boxes = || {
        vec![
            BoundingBox {
                min: [0.0, 0.0, 0.0],
                max: [20.0, 20.0, 10.0],
            },
            BoundingBox {
                min: [20.0, 0.0, 0.0],
                max: [40.0, 20.0, 10.0],
            },
        ]
    };
    let body = |producer: i64, entity: Option<u64>| {
        let mut b = json!({"kind": "body", "objectType": "BRepBody",
                           "_f3d": {"producer": producer, "body_index": 0}});
        if let Some(entity) = entity {
            b["_f3d"]["body_entity"] = json!(entity);
        }
        b
    };
    let mut cut = extrude(2, 0, "CutFeatureOperation", "d4");
    cut["_f3d"]["extrude"]["operation_code"] = json!(2);
    cut["detail"]["participantBodies"] = json!([body(1, None)]);
    let first = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut plate = Document::new(replay_kernel());
    import_design(
        &mut plate,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let s_plate = shapes(&plate);
    assert_eq!(s_plate.len(), 1);
    let mut items = first;
    items.push(cut);
    let mut reference = Document::new(replay_kernel());
    reference.kernel().piece_boxes.replace(Some(boxes()));
    import_design(
        &mut reference,
        &timeline_dump(items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    // The plate keeps its id on the first piece, the cut's own body is the
    // second.
    let piece = |doc: &Document<MockKernel>, uid: &str| {
        doc.body_shape(uid.parse().unwrap()).unwrap().clone()
    };
    let kept = piece(&reference, "F2.b0");
    let other = piece(&reference, "F3.b0");
    assert_eq!(kept.bounds, Some(boxes()[0]));
    let s_cut = shapes(&reference);
    assert_eq!(s_cut.len(), 2);
    add(
        &mut reference,
        json!({"type": "move", "bodies": ["F2.b0"],
               "transform": {"type": "free", "matrix": [[1.0, 0.0, 0.0, 0.0],
                                                        [0.0, 1.0, 0.0, 10.0],
                                                        [0.0, 0.0, 1.0, 0.0]]}}),
    );
    let s_move = shapes(&reference);
    // Stored bodies by their ids: the plate #0, the kept piece #1 (the
    // file's new body of the cut), the other piece #2 (the file's plate).
    let geometry = TestGeometry {
        states: vec![Vec::new(), s_plate, s_cut, s_move],
        items: HashMap::from([(1, 1), (2, 2), (3, 3)]),
        ids: true,
        ..TestGeometry::default()
    };
    let id_of = |shape: &MockShape| {
        geometry
            .states
            .iter()
            .flatten()
            .position(|s| s == shape)
            .unwrap()
    };
    let (new_record, plate_record) = (id_of(&kept), id_of(&other));
    items.push(
        json!({"index": 3, "name": "Move1", "objectType": "MoveFeature",
               "detail": {"inputEntities": [body(2, Some(301))],
                          "definition": {"_type": "MoveFeatureFreeMoveDefinition"},
                          "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 1.0],
                                        [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]}}),
    );
    let mut source = serde_json::to_value(timeline_dump(items)).unwrap();
    source["_f3d"] = json!({"appearance": {"bodies": [
        {"entity": 300, "name": "Body1", "blob": "BREP.test.smbh", "record": plate_record},
        {"entity": 301, "name": "Body2", "blob": "BREP.test.smbh", "record": new_record}
    ]}});
    let mut doc = Document::new(replay_kernel());
    doc.kernel().piece_boxes.replace(Some(boxes()));
    let report = import_design(
        &mut doc,
        &dump(source),
        &mut RecordGeometry(geometry),
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.items[2].outcome, Outcome::Parametric, "{text}");
    let moved = &report.items[3];
    assert_eq!(moved.outcome, Outcome::Parametric, "{text}");
    assert_eq!(moved.verified, Some(true), "{text}");
    assert_eq!(
        moved.input_provenance,
        Some(InputProvenance::Read),
        "{text}"
    );
    let def: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": moved.features[0]}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(def["def"]["bodies"], json!(["F2.b0"]), "{text}");
}

/// A cut and paste of a piece of a split (mitcad#6282): the pieces as in
/// `a_reference_to_a_split_piece_takes_the_piece_its_record_names`, and the
/// item cuts the piece the replay keeps the plate's id on and pastes it into
/// its own component, which the history keeps as the piece and its copy. The
/// item moves the body, so its record is not trusted by itself; the cut's
/// own body, which the index names, is the other piece of the same split, so
/// the record tells which one is copied, and the item's state is the file's.
#[test]
fn a_cut_and_paste_of_a_split_piece_takes_the_piece_its_record_names() {
    let boxes = || {
        vec![
            BoundingBox {
                min: [0.0, 0.0, 0.0],
                max: [20.0, 20.0, 10.0],
            },
            BoundingBox {
                min: [20.0, 0.0, 0.0],
                max: [40.0, 20.0, 10.0],
            },
        ]
    };
    let body = |producer: i64, entity: Option<u64>| {
        let mut b = json!({"kind": "body", "objectType": "BRepBody",
                           "_f3d": {"producer": producer, "body_index": 0}});
        if let Some(entity) = entity {
            b["_f3d"]["body_entity"] = json!(entity);
        }
        b
    };
    let mut cut = extrude(2, 0, "CutFeatureOperation", "d4");
    cut["_f3d"]["extrude"]["operation_code"] = json!(2);
    cut["detail"]["participantBodies"] = json!([body(1, None)]);
    let first = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut plate = Document::new(replay_kernel());
    import_design(
        &mut plate,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let s_plate = shapes(&plate);
    assert_eq!(s_plate.len(), 1);
    let mut items = first;
    items.push(cut);
    let mut reference = Document::new(replay_kernel());
    reference.kernel().piece_boxes.replace(Some(boxes()));
    import_design(
        &mut reference,
        &timeline_dump(items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    // The plate keeps its id on the first piece, the cut's own body is the
    // second.
    let piece = |doc: &Document<MockKernel>, uid: &str| {
        doc.body_shape(uid.parse().unwrap()).unwrap().clone()
    };
    let kept = piece(&reference, "F2.b0");
    let other = piece(&reference, "F3.b0");
    assert_eq!(kept.bounds, Some(boxes()[0]));
    let s_cut = shapes(&reference);
    assert_eq!(s_cut.len(), 2);
    add(
        &mut reference,
        json!({"type": "move", "bodies": ["F2.b0"], "copy": true,
               "transform": {"type": "free", "matrix": [[1.0, 0.0, 0.0, 0.0],
                                                        [0.0, 1.0, 0.0, 0.0],
                                                        [0.0, 0.0, 1.0, 0.0]]}}),
    );
    let s_paste = shapes(&reference);
    assert_eq!(s_paste.len(), 3);
    // Stored bodies by their ids: the plate #0, the kept piece #1 (the
    // file's new body of the cut), the other piece #2 (the file's plate).
    let geometry = TestGeometry {
        states: vec![Vec::new(), s_plate, s_cut, s_paste],
        items: HashMap::from([(1, 1), (2, 2), (3, 3)]),
        ids: true,
        ..TestGeometry::default()
    };
    let id_of = |shape: &MockShape| {
        geometry
            .states
            .iter()
            .flatten()
            .position(|s| s == shape)
            .unwrap()
    };
    let (new_record, plate_record) = (id_of(&kept), id_of(&other));
    items.push(
        json!({"index": 3, "name": "CutPasteBodies1", "objectType": "CopyPasteBodies",
               "detail": {"sourceBody": [body(2, Some(301))]},
               "_f3d": {"base_name": "CutPasteBodies"}}),
    );
    let mut source = serde_json::to_value(timeline_dump(items)).unwrap();
    source["_f3d"] = json!({"appearance": {"bodies": [
        {"entity": 300, "name": "Body1", "blob": "BREP.test.smbh", "record": plate_record},
        {"entity": 301, "name": "Body2", "blob": "BREP.test.smbh", "record": new_record}
    ]}});
    let mut doc = Document::new(replay_kernel());
    doc.kernel().piece_boxes.replace(Some(boxes()));
    let report = import_design(
        &mut doc,
        &dump(source),
        &mut RecordGeometry(geometry),
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.items[2].outcome, Outcome::Parametric, "{text}");
    let paste = &report.items[3];
    assert_eq!(paste.outcome, Outcome::Parametric, "{text}");
    assert_eq!(paste.verified, Some(true), "{text}");
    assert_eq!(
        paste.input_provenance,
        Some(InputProvenance::Read),
        "{text}"
    );
    let def: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": paste.features[0]}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(def["def"]["type"], json!("move"), "{text}");
    assert_eq!(def["def"]["copy"], json!(true), "{text}");
    assert_eq!(def["def"]["bodies"], json!(["F2.b0"]), "{text}");
    assert_eq!(doc.bodies().len(), 3, "{text}");
}

/// A cut pasted into the component it was cut from, whose body the file's
/// design no longer holds (mitcad#3318): the history keeps the block and
/// adds its copy in the item's state, but the stored design holds the copy
/// alone (the block's record names no body of it). The item is the copy
/// with the block taken out, checked against its state without the block,
/// and the replay ends with the stored design's one body by itself: no
/// stored body replaces anything at the end.
#[test]
fn a_cut_whose_body_the_design_no_longer_holds_takes_the_body_out() {
    let first = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference)[0].clone();
    add(
        &mut reference,
        json!({"type": "move", "bodies": ["F2.b0"], "copy": true,
               "transform": {"type": "free", "matrix": [[1.0, 0.0, 0.0, 0.0],
                                                        [0.0, 1.0, 0.0, 0.0],
                                                        [0.0, 0.0, 1.0, 0.0]]}}),
    );
    let both = shapes(&reference);
    assert_eq!(both.len(), 2);
    let copy = both[1].clone();
    // States: the block (Extrude1), the block and its copy (the cut and
    // paste, as the history keeps it), and the stored design: the copy.
    // Stored bodies by their ids: the block #0, the copy #2.
    let geometry = TestGeometry {
        states: vec![Vec::new(), vec![block.clone()], both, vec![copy]],
        items: HashMap::from([(1, 1), (2, 2)]),
        ids: true,
        ..TestGeometry::default()
    };
    let source = json!({"kind": "body", "objectType": "BRepBody",
                        "_f3d": {"producer": 1, "body_index": 0, "body_entity": 300}});
    let mut items = first;
    items.push(
        json!({"index": 2, "name": "CutPasteBodies1", "objectType": "CopyPasteBodies",
               "detail": {"sourceBody": [source]}, "_f3d": {"base_name": "CutPasteBodies"}}),
    );
    let mut value = serde_json::to_value(timeline_dump(items)).unwrap();
    value["_f3d"] = json!({"appearance": {"bodies": [
        {"entity": 300, "name": "Body1", "blob": "BREP.test.smbh", "record": 0},
        {"entity": 301, "name": "Body1 (1)", "blob": "BREP.test.smbh", "record": 2}
    ]}});
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &dump(value),
        &mut RecordGeometry(geometry),
        &Options::default(),
    );
    let text = report.text();
    let paste = &report.items[2];
    assert_eq!(paste.outcome, Outcome::Parametric, "{text}");
    assert_eq!(paste.verified, Some(true), "{text}");
    assert!(
        paste
            .note
            .as_deref()
            .is_some_and(|n| n.contains("the body cut leaves the design")),
        "{text}"
    );
    assert_eq!(doc.bodies().len(), 1, "{text}");
    assert!(
        doc.features().all(|f| f.def.type_name() != "base"),
        "{text}"
    );
    assert_eq!(report.replay_result, ReplayResult::Matching, "{text}");
    assert_eq!(report.replaced, None, "{text}");
}

/// A scale of bodies (mitcad#3935): about the origin by its factor, about
/// a construction point by one factor along each axis, each input read;
/// about a point the file keeps only the place of, that place (inferred).
#[test]
fn a_scale_of_bodies_is_a_scale_feature() {
    let first = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "WorkPoint1", "objectType": "ConstructionPoint",
               "detail": {"geometry": [4.0, 2.0, 1.0]}}),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let uid = reference.bodies()[0].uid.to_string();
    let body = body_fingerprint(&reference, &uid);
    let replay = |detail: Value| {
        let mut items = first.clone();
        items.push(
            json!({"index": 3, "name": "Scale1", "objectType": "ScaleFeature",
                          "detail": detail}),
        );
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &dump(json!({
                "schema": "mitcad-f3d-dump", "schema_version": 2,
                "source": {"mode": "f3d_stream", "file": "test.f3d"},
                "parameters": {"model": [
                    {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm"},
                    {"name": "d7", "expression": "2", "value": 2.0, "unit": ""},
                    {"name": "d8", "expression": "1", "value": 1.0, "unit": ""},
                    {"name": "d9", "expression": "0.5", "value": 0.5, "unit": ""}
                ]},
                "timeline": {"items": items}
            })),
            &mut NoGeometry,
            &Options::default(),
        );
        let def = report.items[3].features.first().map(|uid| {
            serde_json::from_str::<Value>(
                &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                    .unwrap(),
            )
            .unwrap()["def"]
                .clone()
        });
        let point = report.items[2].features.first().map(ToString::to_string);
        (report, def, point)
    };
    // Uniform, about the origin.
    let (report, def, _) = replay(json!({
        "inputEntities": [body.clone()],
        "point": {"kind": "construction_point", "name": "O", "origin": "Origin",
                  "timeline_index": null},
        "scaleFactor": param("d7", "2", 2.0, ""), "isUniform": true}));
    let text = report.text();
    assert_eq!(report.items[3].outcome, Outcome::Parametric, "{text}");
    assert_eq!(
        report.items[3].input_provenance,
        Some(InputProvenance::Read),
        "{text}"
    );
    let def = def.unwrap();
    assert_eq!(def["type"], "scale", "{def}");
    assert_eq!(def["bodies"], json!([uid]), "{def}");
    assert_eq!(def["point"], "origin", "{def}");
    assert_eq!(
        def["scale"],
        json!({"type": "uniform", "factor": "d7"}),
        "{def}"
    );
    // Along the axes, about the construction point before it.
    let (report, def, point) = replay(json!({
        "inputEntities": [body.clone()],
        "point": {"kind": "construction_point", "name": "Corner", "origin": null,
                  "timeline_index": 2},
        "isUniform": false,
        "xScale": param("d7", "2", 2.0, ""), "yScale": param("d8", "1", 1.0, ""),
        "zScale": param("d9", "0.5", 0.5, "")}));
    let text = report.text();
    assert_eq!(report.items[3].outcome, Outcome::Parametric, "{text}");
    assert_eq!(
        report.items[3].input_provenance,
        Some(InputProvenance::Read),
        "{text}"
    );
    let def = def.unwrap();
    assert_eq!(def["point"], json!(point.unwrap()), "{def}");
    assert_eq!(
        def["scale"],
        json!({"type": "non_uniform", "x": "d7", "y": "d8", "z": "d9"}),
        "{def}"
    );
    // About the place the file keeps (cm): that place, inferred.
    let (report, def, _) = replay(json!({
        "inputEntities": [body.clone()],
        "point": {"kind": "construction_point",
                  "geometry": {"type": "Point3D", "origin": [1.0, 2.0, 0.5]}},
        "scaleFactor": param("d7", "2", 2.0, ""), "isUniform": true}));
    let text = report.text();
    assert_eq!(report.items[3].outcome, Outcome::Parametric, "{text}");
    assert_eq!(
        report.items[3].input_provenance,
        Some(InputProvenance::Inferred),
        "{text}"
    );
    assert_eq!(def.unwrap()["point"], json!({"point": [10.0, 20.0, 5.0]}));
    // Without its kind decoded, or without its bodies: not a scale.
    let (report, _, _) = replay(json!({
        "inputEntities": [body],
        "point": {"kind": "construction_point", "name": "O", "origin": "Origin",
                  "timeline_index": null}}));
    assert_ne!(report.items[3].outcome, Outcome::Parametric);
    let (report, _, _) = replay(json!({
        "point": {"kind": "construction_point", "name": "O", "origin": "Origin",
                  "timeline_index": null},
        "scaleFactor": param("d7", "2", 2.0, ""), "isUniform": true}));
    assert_ne!(report.items[3].outcome, Outcome::Parametric);
}

/// A cut and paste whose body was cut from another design (mitcad#4045):
/// the body it names to cut is no body of this design (or the file kept
/// no reference to it), and the file's
/// history adds two bodies in the item's state, the body cut as the
/// history keeps it (no body record of the design names it) and the body
/// pasted (a body record names it). The body cut leaves the states from
/// the item's on, and the base feature of the body pasted, as the file
/// stores it, is the item's translation: parametric, read, the block
/// before it stays the extrusion's, and the replay ends with the stored
/// design's two bodies.
#[test]
fn a_cut_from_another_design_is_the_body_pasted_as_stored() {
    let first = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference)[0].clone();
    // The body pasted is the same solid as the body cut: the test geometry
    // measures a solid by its history and faces, so they share them, and
    // tells stored bodies apart by the whole shape, so the body cut lies
    // elsewhere (other bounds) and stays a stored body of its own.
    let pasted = MockShape::imported("body pasted", 6);
    let mut cut = pasted.clone();
    cut.bounds = Some(mitcad_model::BoundingBox {
        min: [20.0; 3],
        max: [30.0; 3],
    });
    // States: the block (Extrude1), then the block with the body cut and
    // the body pasted (the cut and paste); the stored design keeps the body
    // cut as a solid no body record names. Stored bodies by their ids: the
    // block #0, the body cut #2, the body pasted #3.
    let after = vec![block.clone(), cut, pasted];
    // The body to cut is one of the other design's: no record of this
    // design names it; or the file kept no reference to it at all.
    let source = json!({"kind": "body", "objectType": "BRepBody",
                        "_f3d": {"body_entity": 400}});
    for sources in [json!([source]), json!([])] {
        let geometry = TestGeometry {
            states: vec![
                Vec::new(),
                vec![block.clone()],
                after.clone(),
                after.clone(),
            ],
            items: HashMap::from([(1, 1), (2, 2)]),
            ids: true,
            ..TestGeometry::default()
        };
        let mut items = first.clone();
        items.push(json!({"index": 2, "name": "CutPasteBodies1",
                          "objectType": "CopyPasteBodies",
                          "detail": {"sourceBody": sources},
                          "_f3d": {"base_name": "CutPasteBodies"}}));
        let mut value = serde_json::to_value(timeline_dump(items)).unwrap();
        value["_f3d"] = json!({"appearance": {"bodies": [
            {"entity": 300, "name": "Body1", "blob": "BREP.test.smbh", "record": 0},
            {"entity": 301, "name": "Body2", "blob": "BREP.test.smbh", "record": 3}
        ]}});
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &dump(value),
            &mut RecordGeometry(geometry),
            &Options::default(),
        );
        let text = report.text();
        assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
        let paste = &report.items[2];
        assert_eq!(paste.outcome, Outcome::Parametric, "{sources}: {text}");
        assert_eq!(
            paste.input_provenance,
            Some(InputProvenance::Read),
            "{text}"
        );
        assert!(
            paste
                .note
                .as_deref()
                .is_some_and(|n| n.starts_with("bodies cut from another design")),
            "{text}"
        );
        let uid: FeatureUid = paste.features[0].parse().unwrap();
        assert_eq!(doc.feature(uid).unwrap().def.type_name(), "base", "{text}");
        assert_eq!(doc.import_note(uid), None, "{text}");
        // The block and the body pasted; the body cut is not brought in.
        assert_eq!(doc.bodies().len(), 2, "{text}");
        assert!(
            report.items.iter().all(|i| i.outcome != Outcome::Fallback),
            "{text}"
        );
    }
}

/// [`RecordGeometry`] whose stored design keeps its bodies as given: under
/// records of their own, as a component's blob keeps the bodies a later
/// item moved into the component.
struct DesignElsewhere {
    history: RecordGeometry,
    design: Vec<StoredBody<MockShape>>,
}

impl StoredGeometry<MockShape> for DesignElsewhere {
    fn state_count(&mut self) -> usize {
        self.history.state_count()
    }

    fn state(&mut self, index: usize) -> Result<Vec<StoredBody<MockShape>>, String> {
        self.history.state(index)
    }

    fn item_state(&mut self, index: i64) -> Option<usize> {
        self.history.item_state(index)
    }

    fn final_bodies(&mut self) -> Result<Vec<StoredBody<MockShape>>, String> {
        Ok(self.design.clone())
    }
}

/// A cut and paste of a body cut from another design (mitcad#4045) whose
/// body pasted the stored design keeps under a record of its own
/// (mitcad#5104: a later item moved it into a component, whose blob holds
/// it): no body record names either of the two equal bodies the history
/// adds in the item's state. The body the stored design keeps is the same
/// solid as them, so the first of them is the body cut, which leaves the
/// states from the item's on, and the base feature of the other, the body
/// pasted, is the item's translation (parametric, read). Without that body
/// in the stored design the route is not taken.
#[test]
fn a_body_cut_from_another_design_is_pasted_where_the_design_keeps_it_elsewhere() {
    let first = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(first.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference)[0].clone();
    // The body cut and the body pasted, the same solid (see
    // a_cut_from_another_design_is_the_body_pasted_as_stored).
    let pasted = MockShape::imported("body pasted", 6);
    let mut cut = pasted.clone();
    cut.bounds = Some(mitcad_model::BoundingBox {
        min: [20.0; 3],
        max: [30.0; 3],
    });
    // Stored bodies by their ids: the block #0, the body cut #2, the body
    // pasted #3, none of the latter two named by a body record.
    let after = vec![block.clone(), cut, pasted.clone()];
    let stored = |shape: &MockShape, source: &str| StoredBody {
        shape: shape.clone(),
        name: None,
        source: source.to_owned(),
        component: None,
        id: None,
        lineage: None,
    };
    for keeps_pasted in [true, false] {
        let geometry = TestGeometry {
            states: vec![
                Vec::new(),
                vec![block.clone()],
                after.clone(),
                after.clone(),
            ],
            items: HashMap::from([(1, 1), (2, 2)]),
            ids: true,
            ..TestGeometry::default()
        };
        // The stored design: the block, and the body pasted in another
        // blob (or not at all).
        let mut design = vec![stored(&block, "BREP.test.smbh#0")];
        if keeps_pasted {
            design.push(stored(&pasted, "BREP.other.smbh#1"));
        }
        let mut items = first.clone();
        items.push(json!({"index": 2, "name": "CutPasteBodies1",
                          "objectType": "CopyPasteBodies",
                          "detail": {"sourceBody": []},
                          "_f3d": {"base_name": "CutPasteBodies"}}));
        let mut value = serde_json::to_value(timeline_dump(items)).unwrap();
        value["_f3d"] = json!({"appearance": {"bodies": [
            {"entity": 300, "name": "Body1", "blob": "BREP.test.smbh", "record": 0},
            {"entity": 302, "name": "Body2", "blob": "BREP.other.smbh", "record": 1}
        ]}});
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &dump(value),
            &mut DesignElsewhere {
                history: RecordGeometry(geometry),
                design,
            },
            &Options::default(),
        );
        let text = report.text();
        assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
        let paste = &report.items[2];
        if !keeps_pasted {
            assert_ne!(paste.outcome, Outcome::Parametric, "{text}");
            continue;
        }
        assert_eq!(paste.outcome, Outcome::Parametric, "{text}");
        assert_eq!(
            paste.input_provenance,
            Some(InputProvenance::Read),
            "{text}"
        );
        assert!(
            paste
                .note
                .as_deref()
                .is_some_and(|n| n.starts_with("bodies cut from another design")),
            "{text}"
        );
        let uid: FeatureUid = paste.features[0].parse().unwrap();
        assert_eq!(doc.feature(uid).unwrap().def.type_name(), "base", "{text}");
        // The block and the body pasted; the body cut is not brought in.
        assert_eq!(doc.bodies().len(), 2, "{text}");
        assert!(
            report.items.iter().all(|i| i.outcome != Outcome::Fallback),
            "{text}"
        );
    }
}

/// A combine whose only tool the design no longer has (mitcad#4069): the
/// items that made it are gone (its recipe names a body no history state
/// holds), and the file keeps the tool it cut with in its `.smb` blob
/// under the recipe's names (`_f3d.stored_copy`). The combine works with
/// that copy, which a base feature brings in, and consumes it (the file's
/// design holds no such body after it); without the copy it is not
/// replayed.
#[test]
fn a_combine_cuts_with_the_stored_copy_of_a_tool_the_design_lost() {
    /// No history; the `.smb` blob's copy of the tool.
    struct StoredCopies(MockShape);
    impl StoredGeometry<MockShape> for StoredCopies {
        fn state_count(&mut self) -> usize {
            0
        }
        fn state(&mut self, index: usize) -> Result<Vec<StoredBody<MockShape>>, String> {
            Err(format!("there is no history state {index}"))
        }
        fn final_bodies(&mut self) -> Result<Vec<StoredBody<MockShape>>, String> {
            Ok(Vec::new())
        }
        fn stored_copy(&mut self, source: &str) -> Option<StoredBody<MockShape>> {
            (source == "BREP.test.smb#34").then(|| StoredBody {
                shape: self.0.clone(),
                name: None,
                source: source.to_owned(),
                component: None,
                id: None,
                lineage: None,
            })
        }
    }
    // The tool: the block moved 2 mm along X, half of it in the target.
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]),
        &mut NoGeometry,
        &Options::default(),
    );
    add(
        &mut reference,
        json!({"type": "move", "bodies": ["F2.b0"],
               "transform": {"type": "free", "matrix": [[1.0, 0.0, 0.0, 2.0],
                                                        [0.0, 1.0, 0.0, 0.0],
                                                        [0.0, 0.0, 1.0, 0.0]]}}),
    );
    let tool = shapes(&reference).remove(0);
    let run = |copy: &str| {
        let mut lost = combine_lost_body("the body is not in the history state");
        lost["_f3d"]["stored_copy"] = json!(copy);
        let items = vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 2, "name": "Combine1", "objectType": "CombineFeature",
                   "detail": {"targetBody": combine_body_from(1), "toolBodies": [lost],
                              "operation": "CutFeatureOperation", "isKeepToolBodies": true}}),
        ];
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut StoredCopies(tool.clone()),
            &Options::default(),
        );
        (doc, report)
    };
    let (doc, report) = run("BREP.test.smb#34");
    let text = report.text();
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.input_provenance, Some(InputProvenance::Read), "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("the items that made them are no longer in the design")),
        "{text}"
    );
    let defs: Vec<Value> = item
        .features
        .iter()
        .map(|uid| {
            let v: Value = serde_json::from_str(
                &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
                    .unwrap(),
            )
            .unwrap();
            v["def"].clone()
        })
        .collect();
    let base = defs
        .iter()
        .position(|d| d["type"] == "base")
        .expect("a base feature brings the tool in");
    let combine = defs
        .iter()
        .find(|d| d["type"] == "combine")
        .expect("a combine");
    assert_eq!(defs[base]["bodies"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        combine["tools"],
        json!([format!("{}.b0", item.features[base])]),
        "{text}"
    );
    assert_eq!(combine["operation"], "cut");
    assert!(!combine["keep_tools"].as_bool().unwrap_or(false), "{text}");
    // The target, cut; the tool consumed.
    assert_eq!(doc.bodies().len(), 1, "{text}");
    // Without the copy (the blob does not have it): not replayed.
    let (_, report) = run("BREP.test.smb#35");
    assert_ne!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
}
