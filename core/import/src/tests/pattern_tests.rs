// SPDX-License-Identifier: MIT
//! Rectangular, circular and path patterns of features and bodies.

use super::*;
use mitcad_model_api::DocumentApi;

#[test]
fn pattern_provenance_marks_only_omitted_dressup_inputs() {
    wall_clock();
    let mut doc = Document::new(MockKernel::default());
    let dump = timeline_dump(Vec::new());
    let options = Options::default();
    let mut geometry = NoGeometry;
    let mut oracle = Oracle::new(&mut geometry);
    oracle.enabled = false;
    // Candidate translation needs only the imported feature identities;
    // no geometry is evaluated or selected in this test.
    let mut importer = Importer {
        lost_edges: Default::default(),
        body_scope: body_scope::Scope::capture(&doc).enter(&doc),
        families: &crate::ReplayFamilies,
        oracle,
        doc: &mut doc,
        dump: &dump,
        options: &options,
        params: ParamMap::default(),
        sketches: HashMap::new(),
        features: HashMap::from([
            (1, "F2".parse().unwrap()),
            (2, "F3".parse().unwrap()),
            (3, "F4".parse().unwrap()),
            (5, "F6".parse().unwrap()),
        ]),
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
        dressups: HashMap::from([
            (2, vec!["F3".parse().unwrap()]),
            (3, vec!["F4".parse().unwrap()]),
            (5, vec!["F7".parse().unwrap()]),
        ]),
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
    let feature = |index: i64, kind: &str| json!({"kind": "feature", "objectType": kind, "timeline_index": index});
    let plain = feature(1, "ExtrudeFeature");
    let fillet = feature(2, "FilletFeature");
    let chamfer = feature(3, "ChamferFeature");
    for kind in [
        "CircularPatternFeature",
        "RectangularPatternFeature",
        "MirrorFeature",
    ] {
        for (inputs, expected) in [
            (
                vec![plain.clone()],
                vec![(vec!["F2"], InputProvenance::Unknown)],
            ),
            (
                vec![plain.clone(), fillet.clone(), chamfer.clone()],
                vec![
                    (vec!["F2", "F3", "F4"], InputProvenance::Unknown),
                    (vec!["F2"], InputProvenance::Inferred),
                ],
            ),
            (
                vec![fillet.clone(), chamfer.clone()],
                vec![(vec!["F3", "F4"], InputProvenance::Unknown)],
            ),
        ] {
            let item = serde_json::from_value(json!({"index": 4, "objectType": kind,
            "detail": {
                "inputEntities": inputs,
                "axis": {"kind": "construction_axis", "origin": "Z"},
                "quantity": {"kind": "parameter", "value": 2.0, "unit": ""},
                "totalAngle": {"kind": "parameter", "value": 180.0, "unit": "deg"},
                "directionOne": [1.0, 0.0, 0.0],
                "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
                "distanceOne": {"kind": "parameter", "value": 1.0, "unit": "cm"},
                "mirrorPlane": {"kind": "construction_plane", "origin": "YZ"},
                "isCombine": false
            }}))
            .unwrap();
            let candidates = importer.translate_op(kind, &item).unwrap();
            let multiplier = if kind == "MirrorFeature" { 2 } else { 1 };
            assert_eq!(candidates.len(), expected.len() * multiplier, "{kind}");
            // Without history, the complete selection remains first. The
            // mirror's opposite-combine candidates keep their prior flags.
            for (candidate, (features, provenance)) in candidates.iter().zip(&expected) {
                assert_eq!(candidate.input_provenance, *provenance, "{kind}");
                assert_eq!(
                    candidate.defs[0]["objects"],
                    json!({"type": "features", "features": features}),
                    "{kind}"
                );
                assert!(!candidate.guess, "{kind}");
            }
            for candidate in &candidates[expected.len()..] {
                assert!(candidate.guess);
                assert_eq!(candidate.input_provenance, InputProvenance::Inferred);
            }
        }
    }
    // The settings the file stores (mitcad#186) make the complete selection
    // read, and tried before the history's suggestions; without them (or
    // with an omitted dressup) it stays unknown.
    for (kind, settings, key, expected) in [
        (
            "CircularPatternFeature",
            json!({"isSymmetric": true, "patternComputeOption": "OptimizedPatternCompute",
                   "suppressedElementsIds": [2]}),
            "compute",
            "optimized",
        ),
        (
            "RectangularPatternFeature",
            json!({"isSymmetricInDirectionOne": true,
                   "patternDistanceType": "ExtentPatternDistanceType",
                   "patternComputeOption": "IdenticalPatternCompute",
                   "suppressedElementsIds": []}),
            "distance_type",
            "extent",
        ),
        (
            "MirrorFeature",
            json!({"patternComputeOption": "IdenticalPatternCompute"}),
            "compute",
            "identical",
        ),
    ] {
        for with in [true, false] {
            let mut detail = json!({
                "inputEntities": [plain.clone()],
                "axis": {"kind": "construction_axis", "origin": "Z"},
                "quantity": {"kind": "parameter", "value": 2.0, "unit": ""},
                "totalAngle": {"kind": "parameter", "value": 180.0, "unit": "deg"},
                "directionOne": [1.0, 0.0, 0.0],
                "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
                "distanceOne": {"kind": "parameter", "value": 1.0, "unit": "cm"},
                "mirrorPlane": {"kind": "construction_plane", "origin": "YZ"},
                "isCombine": false
            });
            if with {
                for (k, v) in settings.as_object().unwrap() {
                    detail[k] = v.clone();
                }
            }
            let item =
                serde_json::from_value(json!({"index": 4, "objectType": kind, "detail": detail}))
                    .unwrap();
            let candidates = importer.translate_op(kind, &item).unwrap();
            let c = &candidates[0];
            assert_eq!(c.first, with, "{kind} {with}");
            assert_eq!(
                c.input_provenance,
                if with {
                    InputProvenance::Read
                } else {
                    InputProvenance::Unknown
                },
                "{kind} {with}"
            );
            if with {
                assert_eq!(c.defs[0][key], expected, "{kind}");
            }
        }
    }
    // A direction named by an axis that is not an origin axis is tried by
    // its stored vector as well, after the axis (the replay's axis need not
    // point where the file's does); an origin axis points where its vector
    // does, so only one definition is made.
    for (axis, count) in [
        (json!({"kind": "construction_axis", "timeline_index": 2}), 2),
        (json!({"kind": "construction_axis", "origin": "X"}), 1),
    ] {
        let item = serde_json::from_value(
            json!({"index": 4, "objectType": "RectangularPatternFeature",
            "detail": {"inputEntities": [plain.clone()],
                       "directionOneEntity": axis, "directionOne": [0.0, -1.0, 0.0],
                       "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
                       "distanceOne": {"kind": "parameter", "value": -1.0, "unit": "cm"}}}),
        )
        .unwrap();
        let candidates = importer
            .translate_op("RectangularPatternFeature", &item)
            .unwrap();
        assert_eq!(candidates.len(), count, "{axis}");
        if count == 2 {
            assert_eq!(candidates[0].defs[0]["direction1"]["axis"], "F3");
            assert_eq!(
                candidates[1].defs[0]["direction1"]["axis"],
                json!({"origin": [0.0, 0.0, 0.0], "direction": [0.0, -1.0, 0.0]})
            );
            assert_eq!(
                candidates[1].defs[0]["direction1"]["distance"],
                candidates[0].defs[0]["direction1"]["distance"]
            );
        }
    }
    // An origin axis whose stored vector points the other way (mitcad#641):
    // the copies go against the axis, the distance negated.
    for (vector, distance) in [([1.0, 0.0, 0.0], -10.0), ([-1.0, 0.0, 0.0], 10.0)] {
        let item = serde_json::from_value(
            json!({"index": 4, "objectType": "RectangularPatternFeature",
            "detail": {"inputEntities": [plain.clone()],
                       "directionOneEntity": {"kind": "construction_axis", "origin": "X"},
                       "directionOne": vector,
                       "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
                       "distanceOne": {"kind": "parameter", "value": -1.0, "unit": "cm"}}}),
        )
        .unwrap();
        let candidates = importer
            .translate_op("RectangularPatternFeature", &item)
            .unwrap();
        let direction = &candidates[0].defs[0]["direction1"];
        assert_eq!(direction["axis"], "x");
        assert_eq!(direction["distance"].as_f64(), Some(distance), "{vector:?}");
    }
    // So does an axis of its own that runs the other way (mitcad#719).
    for (vector, distance) in [([1.0, 0.0, 0.0], -10.0), ([-1.0, 0.0, 0.0], 10.0)] {
        let item = serde_json::from_value(
            json!({"index": 4, "objectType": "RectangularPatternFeature",
            "detail": {"inputEntities": [plain.clone()],
                       "directionOneEntity": {"kind": "construction_axis",
                           "geometry": {"type": "InfiniteLine3D",
                                        "origin": [0.0, 0.0, 0.0], "direction": [1.0, 0.0, 0.0]}},
                       "directionOne": vector,
                       "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
                       "distanceOne": {"kind": "parameter", "value": -1.0, "unit": "cm"}}}),
        )
        .unwrap();
        let candidates = importer
            .translate_op("RectangularPatternFeature", &item)
            .unwrap();
        let direction = &candidates[0].defs[0]["direction1"];
        assert_eq!(
            direction["axis"],
            json!({"origin": [0.0, 0.0, 0.0], "direction": [1.0, 0.0, 0.0]})
        );
        assert_eq!(direction["distance"].as_f64(), Some(distance), "{vector:?}");
    }
    // A symmetric direction (mitcad#4975): the file puts an even count's
    // extra copy ahead of the original, MitCad's symmetric direction behind
    // it, so the direction is turned round (its distance negated), and back
    // where the stored vector already turns it.
    for (vector, symmetric, distance) in [
        ([1.0, 0.0, 0.0], true, -10.0),
        ([-1.0, 0.0, 0.0], true, 10.0),
        ([1.0, 0.0, 0.0], false, 10.0),
    ] {
        let item = serde_json::from_value(
            json!({"index": 4, "objectType": "RectangularPatternFeature",
            "detail": {"inputEntities": [plain.clone()],
                       "directionOneEntity": {"kind": "construction_axis", "origin": "X"},
                       "directionOne": vector,
                       "isSymmetricInDirectionOne": symmetric,
                       "quantityOne": {"kind": "parameter", "value": 4.0, "unit": ""},
                       "distanceOne": {"kind": "parameter", "value": 1.0, "unit": "cm"}}}),
        )
        .unwrap();
        let candidates = importer
            .translate_op("RectangularPatternFeature", &item)
            .unwrap();
        let direction = &candidates[0].defs[0]["direction1"];
        assert_eq!(direction["symmetric"], symmetric, "{vector:?}");
        assert_eq!(
            direction["distance"].as_f64(),
            Some(distance),
            "{vector:?} {symmetric}"
        );
    }
    // By extent, a symmetric direction (mitcad#6249): the file measures it
    // from the original to the farthest copy, MitCad over the whole span, so
    // that the copies lie the file's extent / floor(q / 2) apart: 70 mm and
    // 9 elements 17.5 mm (the reported design's holes), 4 elements over
    // 30 mm 15 mm. A direction that is not symmetric, and a spacing, stay.
    for (kind, symmetric, quantity, distance) in [
        ("ExtentPatternDistanceType", true, 9.0, 7.0),
        ("ExtentPatternDistanceType", true, 4.0, 3.0),
        ("ExtentPatternDistanceType", true, 3.0, 7.0),
        ("ExtentPatternDistanceType", true, 2.0, 7.0),
        ("ExtentPatternDistanceType", true, 1.0, 7.0),
        ("ExtentPatternDistanceType", false, 9.0, 7.0),
        ("SpacingPatternDistanceType", true, 9.0, 7.0),
    ] {
        let number =
            |value: f64, unit: &str| json!({"kind": "parameter", "value": value, "unit": unit});
        let item = serde_json::from_value(
            json!({"index": 4, "objectType": "RectangularPatternFeature",
            "detail": {"inputEntities": [plain.clone()],
                       "directionOneEntity": {"kind": "construction_axis", "origin": "Z"},
                       "directionOne": [0.0, 0.0, 1.0],
                       "isSymmetricInDirectionOne": symmetric,
                       "quantityOne": number(quantity, ""),
                       "distanceOne": number(distance, "cm"),
                       "directionTwoEntity": {"kind": "construction_axis", "origin": "X"},
                       "directionTwo": [1.0, 0.0, 0.0],
                       "isSymmetricInDirectionTwo": symmetric,
                       "quantityTwo": number(quantity, ""),
                       "distanceTwo": number(-distance, "cm"),
                       "patternDistanceType": kind}}),
        )
        .unwrap();
        let candidates = importer
            .translate_op("RectangularPatternFeature", &item)
            .unwrap();
        let def = &candidates[0].defs[0];
        let by_extent = kind.starts_with("Extent");
        assert_eq!(
            def["distance_type"],
            if by_extent { "extent" } else { "spacing" }
        );
        for (direction, sign) in [("direction1", 1.0), ("direction2", -1.0)] {
            let taken = def[direction]["distance"].as_f64().unwrap();
            // (Turned round where symmetric, mitcad#4975.)
            let turned = if symmetric { -sign } else { sign };
            if by_extent && symmetric && quantity > 1.0 {
                let step = taken / (quantity - 1.0);
                let expected = turned * 10.0 * distance / (quantity / 2.0_f64).floor();
                assert!((step - expected).abs() < 1e-9, "{def}");
            } else {
                assert_eq!(taken, turned * 10.0 * distance, "{def}");
            }
        }
    }
    // A tapped hole's pattern copies its thread with it (mitcad#719).
    let item = serde_json::from_value(json!({"index": 6, "objectType": "CircularPatternFeature",
    "detail": {
        "inputEntities": [feature(5, "HoleFeature")],
        "axis": {"kind": "construction_axis", "origin": "Z"},
        "quantity": {"kind": "parameter", "value": 2.0, "unit": ""},
        "totalAngle": {"kind": "parameter", "value": 180.0, "unit": "deg"}
    }}))
    .unwrap();
    let candidates = importer
        .translate_op("CircularPatternFeature", &item)
        .unwrap();
    assert_eq!(
        candidates[0].defs[0]["objects"],
        json!({"type": "features", "features": ["F6", "F7"]})
    );
    // A hole whose guesses are asked for in parts (mitcad#719) has none
    // after its first part where nothing is guessed: without the history,
    // and with the history but no decoded position (its definitions are
    // the history's alone).
    let hole = |position: bool| -> mitcad_dump::TimelineItem {
        let mut detail = json!({
            "holeType": "SimpleHoleType",
            "holeDiameter": {"kind": "parameter", "value": 0.5, "unit": "mm"},
            "extentDefinition": {"_type": "DistanceExtentDefinition",
                                 "distance": {"kind": "parameter", "value": 1.0, "unit": "mm"}}
        });
        if position {
            detail["position"] = json!([1.0, 1.0, 1.0]);
        }
        serde_json::from_value(json!({"index": 7, "objectType": "HoleFeature", "detail": detail}))
            .unwrap()
    };
    for (oracle, position) in [(false, true), (true, false)] {
        importer.oracle.enabled = oracle;
        importer.guesses = Some(crate::Guesses::default());
        let _ = importer.translate_op("HoleFeature", &hole(position));
        let guesses = importer.guesses.take().unwrap();
        assert!(guesses.done, "oracle {oracle}, position {position}");
    }
    importer.oracle.enabled = false;
}

#[test]
fn a_rectangular_pattern_uses_named_bodies_and_decoded_directions_without_history() {
    for sketch_axes in [false, true] {
        let mut detail = json!({
            "inputEntities": [{"kind": "body", "objectType": "BRepBody",
                               "_f3d": {"producer": 1, "body_index": 0}}],
            "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
            "quantityTwo": {"kind": "parameter", "value": 3.0, "unit": ""},
            "distanceOne": {"kind": "parameter", "value": -5.0},
            "distanceTwo": {"kind": "parameter", "value": 4.0},
            "directionOne": [2.0, 0.0, 0.0],
            "directionTwo": [0.0, 7.0, 0.0]
        });
        if sketch_axes {
            detail.as_object_mut().unwrap().remove("directionOne");
            detail.as_object_mut().unwrap().remove("directionTwo");
            for (key, curve) in [("directionOneEntity", "c0"), ("directionTwoEntity", "c1")] {
                detail[key] = json!({"kind": "sketch_entity", "objectType": "SketchLine",
                    "sketch_timeline_index": 0, "id": curve});
            }
        }
        let dump = timeline_dump(vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 2, "name": "Pattern", "objectType": "RectangularPatternFeature",
                   "detail": detail}),
        ]);
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let item = &report.items[2];
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        assert_eq!(doc.bodies().len(), 6);
        let value: Value = serde_json::from_str(
            &doc.query(&format!(
                r#"{{"query": "feature", "uid": "{}"}}"#,
                item.features[0]
            ))
            .unwrap(),
        )
        .unwrap();
        let def = &value["def"];
        assert_eq!(
            def["objects"],
            json!({"type": "bodies", "bodies": ["F2.b0"]})
        );
        let parameters = doc.parameters();
        let distance = |direction: &str| {
            parameters.value(
                parameters
                    .find(def[direction]["distance"].as_str().unwrap())
                    .unwrap(),
            )
        };
        assert_eq!(distance("direction1"), Some(-50.0));
        assert_eq!(distance("direction2"), Some(40.0));
        if sketch_axes {
            assert_eq!(def["direction1"]["axis"]["sketch"], "F1");
            assert_eq!(def["direction2"]["axis"]["sketch"], "F1");
            assert_ne!(
                def["direction1"]["axis"]["curve"],
                def["direction2"]["axis"]["curve"]
            );
        } else {
            assert_eq!(
                def["direction1"]["axis"]["direction"],
                json!([1.0, 0.0, 0.0])
            );
            assert_eq!(
                def["direction2"]["axis"]["direction"],
                json!([0.0, 1.0, 0.0])
            );
        }
    }
}

#[test]
fn a_circular_pattern_uses_its_decoded_sketch_axis_without_history() {
    let dump = timeline_dump(vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "Pattern", "objectType": "CircularPatternFeature",
        "detail": {
            "inputEntities": [{"kind": "body", "objectType": "BRepBody",
                               "_f3d": {"producer": 1, "body_index": 0}}],
            "axis": {"kind": "sketch_entity", "objectType": "SketchLine",
                     "sketch_timeline_index": 0, "id": "c0"},
            "quantity": {"kind": "parameter", "value": 3.0, "unit": ""},
            "totalAngle": {"kind": "parameter", "value": std::f64::consts::PI, "unit": "rad"}
        }}),
    ]);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(doc.bodies().len(), 3);
    let value: Value = serde_json::from_str(
        &doc.query(&format!(
            r#"{{"query": "feature", "uid": "{}"}}"#,
            item.features[0]
        ))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(value["def"]["axis"]["sketch"], "F1");
    assert_eq!(
        value["def"]["objects"],
        json!({"type": "bodies", "bodies": ["F2.b0"]})
    );
}

/// A circular pattern turns about the file's stored axis line: where the
/// axis the replay resolves points the other way (the origin Y axis, whose
/// Mitcad direction is +Y, stored as (0, -1, 0)), the angle is negated, so
/// that a partial pattern goes the file's way round (mitcad#719).
#[test]
fn a_circular_pattern_turns_the_way_of_its_stored_axis() {
    let mut angles = Vec::new();
    for stored in [[0.0, -1.0, 0.0], [0.0, 1.0, 0.0]] {
        let dump = timeline_dump(vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 2, "name": "Pattern", "objectType": "CircularPatternFeature",
            "detail": {
                "inputEntities": [{"kind": "body", "objectType": "BRepBody",
                                   "_f3d": {"producer": 1, "body_index": 0}}],
                "axis": {"kind": "construction_axis", "name": "Y", "origin": "Y"},
                "quantity": {"kind": "parameter", "value": 3.0, "unit": ""},
                "totalAngle": {"kind": "parameter", "value": 0.5, "unit": "rad"},
                "_f3d_axis": {"origin": [0.0, 0.0, 0.0], "direction": stored}
            }}),
        ]);
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let item = &report.items[2];
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        let value: Value = serde_json::from_str(
            &doc.query(&format!(
                r#"{{"query": "feature", "uid": "{}"}}"#,
                item.features[0]
            ))
            .unwrap(),
        )
        .unwrap();
        assert_eq!(value["def"]["axis"], "y");
        let name = value["def"]["angle"].as_str().unwrap().to_owned();
        let parameters: Value =
            serde_json::from_str(&doc.query(r#"{"query": "parameters"}"#).unwrap()).unwrap();
        let found = parameters
            .as_array()
            .or_else(|| parameters["parameters"].as_array())
            .unwrap()
            .iter()
            .find(|p| p["name"] == name.as_str())
            .unwrap()
            .clone();
        angles.push(found["value"].as_f64());
    }
    let [Some(against), Some(along)] = angles[..] else {
        panic!("{angles:?}");
    };
    assert!(
        (against + 0.5).abs() < 1e-9 && (along - 0.5).abs() < 1e-9,
        "{angles:?}"
    );
}

/// Faces of a pattern of faces whose recipes name each other as neighbours
/// but which the replay has apart take the face between them, the one face
/// that meets both and no other selected face (mitcad#719: a corner rounded
/// after the selection was made). The plate's top and bottom meet every
/// wall, and walls that still meet need nothing.
#[test]
fn a_face_selection_takes_the_face_between_neighbours_it_names() {
    use mitcad_dump::EntityName;
    let tag = |t: &str| {
        vec![EntityName {
            tag: t.to_owned(),
            kind: 0,
            ops: vec![7],
        }]
    };
    let recipe = |own: &str, neighbours: &[&str]| {
        std::iter::once(tag(own))
            .chain(neighbours.iter().map(|n| tag(n)))
            .collect::<Vec<_>>()
    };
    // A triangle of walls a, b, c between top t and bottom u: a and b meet
    // in the recipes, the replay has the rounding r between them.
    let named = vec![
        recipe("a", &["t", "b", "c", "u"]),
        recipe("b", &["t", "a", "c", "u"]),
        recipe("c", &["t", "a", "b", "u"]),
    ];
    let body: BodyUid = "F2.b0".parse().unwrap();
    let faces: Vec<(BodyUid, String)> = ["A", "B", "C"]
        .iter()
        .map(|f| (body, (*f).to_owned()))
        .collect();
    let pair = |x: &str, y: &str| [x.to_owned(), y.to_owned()];
    let mut walls = vec![
        pair("A", "R"),
        pair("R", "B"),
        pair("B", "C"),
        pair("C", "A"),
    ];
    for w in ["A", "B", "C", "R"] {
        walls.push(pair(w, "T"));
        walls.push(pair(w, "U"));
    }
    let edges = walls.clone();
    let found =
        mitcad_import_replay::internal::ops::bridging_faces(&named, &faces, &mut |_| edges.clone());
    assert_eq!(found, [(body, "R".to_owned())]);
    // A face of that name on another body selected too is another face.
    let other: BodyUid = "F5.b0".parse().unwrap();
    let mut named_other = named.clone();
    named_other.push(recipe("r", &["t"]));
    let mut with_other = faces.clone();
    with_other.push((other, "R".to_owned()));
    let found =
        mitcad_import_replay::internal::ops::bridging_faces(&named_other, &with_other, &mut |b| {
            if b == body { edges.clone() } else { Vec::new() }
        });
    assert_eq!(found, [(body, "R".to_owned())]);
    // Where a and b meet, nothing is added.
    let mut closed: Vec<[String; 2]> = walls
        .into_iter()
        .filter(|[x, y]| x != "R" && y != "R")
        .collect();
    closed.push(pair("A", "B"));
    assert!(
        mitcad_import_replay::internal::ops::bridging_faces(&named, &faces, &mut |_| closed
            .clone())
        .is_empty()
    );
}

/// A rectangular pattern along an edge the replay runs the other way from
/// the file's stored vector negates its distance, so that the copies go
/// the file's way (mitcad#719).
#[test]
fn a_rectangular_pattern_along_an_edge_goes_the_stored_way() {
    let kernel = || MockKernel {
        face_listing: true,
        edge_points: true,
        ..replay_kernel()
    };
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let faces = reference.bodies()[0].shape.faces.clone();
    let top = faces.iter().find(|f| f.role == "end").cloned().unwrap();
    let side = faces.iter().find(|f| f.role == "side").cloned().unwrap();
    let mut values = Vec::new();
    for vector in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]] {
        let mut items = items.clone();
        items.push(
            json!({"index": 2, "name": "Pattern", "objectType": "RectangularPatternFeature",
            "detail": {
                "inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature",
                                   "timeline_index": 1}],
                "directionOneEntity": {"kind": "edge", "objectType": "BRepEdge", "length": 0.1,
                    "mid_point": edge_point(&top, &side).map(|x| x / 10.0)},
                "directionOne": vector,
                "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
                "distanceOne": {"kind": "parameter", "value": 3.0, "unit": "cm"}
            }}),
        );
        let mut doc = Document::new(kernel());
        // The edge's line runs along +x in the replay.
        doc.kernel().edge_curves.borrow_mut().insert(
            mitcad_model::EdgeName::new(top.clone(), side.clone()).to_string(),
            mitcad_model::datum::CurveGeometry::Line {
                start: [0.0; 3],
                end: [1.0, 0.0, 0.0],
            },
        );
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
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
        assert!(def["direction1"]["axis"]["edge"].is_string(), "{def}");
        let params = doc.parameters();
        values.push(
            def["direction1"]["distance"]
                .as_str()
                .and_then(|n| params.find(n))
                .and_then(|id| params.get(id))
                .map(|p| p.value()),
        );
    }
    assert_eq!(values, [Some(30.0), Some(-30.0)]);
}

/// A path pattern of a body along a sketch line (mitcad#468), as the stream
/// decoder gives it (`settings` false: without the start point, flip,
/// orientation and symmetry) or as a dump does.
fn path_pattern_item(path: Value, settings: bool) -> Value {
    let mut detail = json!({
        "inputEntities": [{"kind": "body", "objectType": "BRepBody",
                           "_f3d": {"producer": 1, "body_index": 0}}],
        "patternEntityType": "BodiesPatternType",
        "path": path,
        "quantity": {"kind": "parameter", "value": 3.0, "unit": ""},
        "distance": {"kind": "parameter", "value": 1.5, "unit": "mm"},
        "patternDistanceType": "SpacingPatternDistanceType",
        "patternComputeOption": "AdjustPatternCompute",
        "suppressedElementsIds": []
    });
    if settings {
        for (k, v) in [
            ("startPoint", json!(0.0)),
            ("isFlipDirection", json!(true)),
            ("isOrientationAlongPath", json!(false)),
            ("isSymmetric", json!(false)),
        ] {
            detail[k] = v;
        }
    }
    json!({"index": 2, "name": "PathPattern", "objectType": "PathPatternFeature",
           "detail": detail})
}

#[test]
fn a_path_pattern_follows_its_sketch_line() {
    let line = json!([{"_type": "PathEntity", "entity": {"kind": "sketch_entity",
        "objectType": "SketchLine", "sketch_timeline_index": 0, "id": "c0"}}]);
    for settings in [false, true] {
        let dump = timeline_dump(vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            path_pattern_item(line.clone(), settings),
        ]);
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let item = &report.items[2];
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        assert_eq!(doc.bodies().len(), 3);
        let value: Value = serde_json::from_str(
            &doc.query(&format!(
                r#"{{"query": "feature", "uid": "{}"}}"#,
                item.features[0]
            ))
            .unwrap(),
        )
        .unwrap();
        let def = &value["def"];
        assert_eq!(def["type"], "path_pattern");
        // One curve of the sketch (its id renumbered, points first).
        assert_eq!(def["path"]["sketch"], "F1");
        assert!(def["path"]["curve"].is_string(), "{def}");
        assert_eq!(
            def["objects"],
            json!({"type": "bodies", "bodies": ["F2.b0"]})
        );
        assert_eq!(def["distance_type"], "spacing");
        // Given, the settings are read; else the defaults, inferred.
        assert_eq!(def["flip"].as_bool().unwrap_or(false), settings);
        let provenance = if settings {
            InputProvenance::Read
        } else {
            InputProvenance::Inferred
        };
        assert_eq!(item.input_provenance, Some(provenance), "{}", report.text());
    }
}

#[test]
fn a_stream_decoded_path_pattern_reads_its_flags_centre_and_joined_copies() {
    // mitcad#673: the stream decoder's flag bytes, the objects' centre
    // (cm) that places the original on the path, and a pattern of a new
    // body's feature that made no body: its copies join that body.
    let line = json!([{"_type": "PathEntity", "entity": {"kind": "sketch_entity",
        "objectType": "SketchLine", "sketch_timeline_index": 0, "id": "c0"}}]);
    let mut item = path_pattern_item(line, false);
    let detail = &mut item["detail"];
    detail["inputEntities"] = json!([{"kind": "feature", "objectType": "ExtrudeFeature",
                                      "name": "Extrude1", "timeline_index": 1}]);
    detail["patternEntityType"] = json!("FeaturesPatternType");
    detail["isFlipDirection"] = json!(false);
    detail["isOrientationAlongPath"] = json!(true);
    detail["isSymmetric"] = json!(false);
    detail["_f3d_objects_center"] = json!([0.25, 0.5, 1.0]);
    detail["_f3d_new_bodies"] = json!(0);
    let dump = timeline_dump(vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        item,
    ]);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Read),
        "{}",
        report.text()
    );
    let value: Value = serde_json::from_str(
        &doc.query(&format!(
            r#"{{"query": "feature", "uid": "{}"}}"#,
            item.features[0]
        ))
        .unwrap(),
    )
    .unwrap();
    let def = &value["def"];
    assert_eq!(def["start_point"], json!([2.5, 5.0, 10.0]), "{def}");
    assert_eq!(def["along_path"], json!(true), "{def}");
    assert_eq!(def["combine"], json!(true), "{def}");
    // The copies joined the extrusion's body.
    assert_eq!(doc.bodies().len(), 1);
}

#[test]
fn a_symmetric_path_pattern_by_extent_takes_the_whole_span() {
    // The file's extent runs from the original to the farthest copy
    // (mitcad#6249), as a rectangular pattern's symmetric direction: 3
    // copies over 15 mm lie 15 mm apart, a span of 30 mm.
    let line = json!([{"_type": "PathEntity", "entity": {"kind": "sketch_entity",
        "objectType": "SketchLine", "sketch_timeline_index": 0, "id": "c0"}}]);
    for (symmetric, factor) in [(true, 2.0), (false, 1.0)] {
        let mut item = path_pattern_item(line.clone(), true);
        item["detail"]["patternDistanceType"] = json!("ExtentPatternDistanceType");
        item["detail"]["isSymmetric"] = json!(symmetric);
        let spacing = item["detail"]["distance"]["value"].as_f64().unwrap();
        let dump = timeline_dump(vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            item,
        ]);
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        let item = &report.items[2];
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        let value: Value = serde_json::from_str(
            &doc.query(&format!(
                r#"{{"query": "feature", "uid": "{}"}}"#,
                item.features[0]
            ))
            .unwrap(),
        )
        .unwrap();
        let def = &value["def"];
        assert_eq!(def["distance_type"], "extent", "{def}");
        assert_eq!(def["symmetric"].as_bool().unwrap_or(false), symmetric);
        let distance = def["distance"].as_str().expect("a parameter");
        let values: Value =
            serde_json::from_str(&doc.query(r#"{"query": "parameters"}"#).unwrap()).unwrap();
        let taken = values
            .as_array()
            .or_else(|| values["parameters"].as_array())
            .into_iter()
            .flatten()
            .find(|p| p["name"] == distance)
            .and_then(|p| p["value"].as_f64())
            .unwrap_or_else(|| panic!("{distance} in {values}"));
        // (Lengths are stored in centimetres.)
        assert!((taken - factor * 10.0 * spacing).abs() < 1e-9, "{taken}");
    }
}

/// The stored geometry of the tests, with each state asked for logged
/// ("state N") in `log`, where the test kernel's hooks log too.
struct Logged {
    inner: TestGeometry,
    log: Arc<std::sync::Mutex<Vec<String>>>,
}

impl StoredGeometry<MockShape> for Logged {
    fn state_count(&mut self) -> usize {
        self.inner.state_count()
    }

    fn item_state(&mut self, index: i64) -> Option<usize> {
        self.inner.item_state(index)
    }

    fn item_components(&mut self, index: i64) -> Option<Vec<u64>> {
        self.inner.item_components(index)
    }

    fn state(&mut self, index: usize) -> Result<Vec<StoredBody<MockShape>>, String> {
        self.log.lock().unwrap().push(format!("state {index}"));
        self.inner.state(index)
    }

    fn final_bodies(&mut self) -> Result<Vec<StoredBody<MockShape>>, String> {
        self.inner.final_bodies()
    }
}

/// A path pattern of the block's body with a history (nothing, the block,
/// the block and its copies; `broken`: the states that cannot be built),
/// imported with the states asked for and the copies made logged in order
/// ("state N", "copy"): the report, the document and the log.
fn path_pattern_with_history(
    broken: Vec<usize>,
) -> (DesignReport, Document<MockKernel>, Vec<String>) {
    let line = json!([{"_type": "PathEntity", "entity": {"kind": "sketch_entity",
        "objectType": "SketchLine", "sketch_timeline_index": 0, "id": "c0"}}]);
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        path_pattern_item(line, true),
    ];
    let state = |n: usize| {
        let mut reference = Document::new(replay_kernel());
        import_design(
            &mut reference,
            &timeline_dump(items[..n].to_vec()),
            &mut NoGeometry,
            &Options::default(),
        );
        shapes(&reference)
    };
    let mut geometry = Logged {
        inner: TestGeometry {
            states: vec![Vec::new(), state(2), state(3)],
            items: HashMap::from([(1, 1), (2, 2)]),
            broken,
            ..TestGeometry::default()
        },
        log: Arc::default(),
    };
    let kernel = replay_kernel();
    let log = Arc::clone(&geometry.log);
    *kernel.on_call.borrow_mut() = Some((
        "transform_shape",
        Box::new(move |_: &MockKernel| log.lock().unwrap().push("copy".to_owned())),
    ));
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    let log = geometry.log.lock().unwrap().clone();
    (report, doc, log)
}

#[test]
fn a_path_pattern_asks_for_its_state_after_evaluating_its_first_definition() {
    // mitcad#701: an item asks for its own state only when it compares a
    // result against it, so that a large state heals while the item's
    // first definition is evaluated. The result is the same.
    let (report, doc, log) = path_pattern_with_history(Vec::new());
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(doc.bodies().len(), 3, "{}", report.text());
    let first = |entry: &str| log.iter().position(|e| e == entry);
    let state = first("state 2").expect("its state is asked for");
    let copy = first("copy").expect("the pattern made copies");
    assert!(copy < state, "{log:?}");
    // Asked for once.
    assert_eq!(log.iter().filter(|e| *e == "state 2").count(), 1, "{log:?}");
}

#[test]
fn a_path_pattern_whose_state_does_not_rebuild_keeps_nothing_of_its_try() {
    // mitcad#701: the state turns out not to rebuild only after the first
    // definition was evaluated; nothing of that try is kept, and the item
    // is taken unchecked as when its state was asked for first.
    let (report, doc, _) = path_pattern_with_history(vec![2]);
    let item = &report.items[2];
    let note = item.note.clone().unwrap_or_default();
    assert!(
        note.contains("not checked: its state in the file's history could not be rebuilt"),
        "{}",
        report.text()
    );
    assert_eq!(item.features.len(), 1, "{}", report.text());
    let patterns = doc
        .features()
        .filter(|f| f.def.type_name() == "path_pattern")
        .count();
    assert_eq!(patterns, 1, "{}", report.text());
    assert_eq!(doc.bodies().len(), 3, "{}", report.text());
}

#[test]
fn a_path_pattern_along_edges_is_not_translated() {
    // The path is an edge of the block, by its middle and length (cm), so
    // that it is found and the refusal is the path's, not the edge's.
    let mut items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (a, b) = shapes(&reference)[0].edges[0].clone();
    let edge = json!([{"_type": "PathEntity", "entity": {"kind": "edge",
        "objectType": "BRepEdge", "length": 0.1,
        "mid_point": edge_point(&a, &b).map(|x| x / 10.0)}}]);
    items.push(path_pattern_item(edge, true));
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
    let item = &report.items[2];
    assert_ne!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("its path is a chain of edges")),
        "{}",
        report.text()
    );
}

#[test]
fn route_b_patterns_and_holes_fall_back() {
    // The stream decoder gives a pattern's angle only: no inputs, no axis.
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "C-Pattern1", "objectType": "CircularPatternFeature",
               "detail": {"totalAngle": param("d7", "360 deg", std::f64::consts::TAU, "deg")}}),
    ];
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[2].outcome,
        Outcome::Skipped,
        "{}",
        report.text()
    );
    assert!(
        report.items[2]
            .note
            .as_deref()
            .unwrap()
            .contains("no inputs"),
        "{}",
        report.text()
    );
}

#[test]
fn a_pattern_gets_the_extrusion_profiles_it_copies() {
    for learning in [false, true] {
        check_pattern_reselects_decoded_profiles(learning, false);
    }
    // A feature between the extrusion and the pattern: the other
    // definition is checked first with the features after the extrusion
    // rolled back, then edited in (mitcad#2966); the outcome is the same.
    check_pattern_reselects_decoded_profiles(false, true);
}

/// The extrusion's other profiles give the pattern's state, but with an
/// invalid copy: not taken where the import asks for valid bodies
/// ([`Options::validate`], mitcad#6465), and the extrusion keeps the
/// definition that gave its own state.
#[test]
fn another_profile_that_makes_an_invalid_copy_is_not_taken() {
    for validate in [false, true] {
        let (items, mut geometry, pattern) = reselecting_design(false);
        let mut doc = Document::new(MockKernel {
            alike: true,
            // (The copies: shapes moved.)
            invalid: Some("moved("),
            ..replay_kernel()
        });
        let options = Options {
            validate,
            ..Options::default()
        };
        let report = import_design(&mut doc, &timeline_dump(items), &mut geometry, &options);
        let text = report.text();
        let (outcome, region) = if validate {
            (Outcome::Fallback, LARGE)
        } else {
            (Outcome::Parametric, SMALL)
        };
        assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
        assert_eq!(report.items[pattern as usize].outcome, outcome, "{text}");
        let def: Value =
            serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap())
                .unwrap();
        assert_eq!(def["def"]["profiles"][0]["region"], region, "{text}");
    }
}

/// The items of [`check_pattern_reselects_decoded_profiles`]'s design.
fn items_len(between: bool) -> usize {
    if between { 4 } else { 3 }
}

/// Two rectangles, an extrusion of the small one whose decoded loops select
/// the large one first, (`between`: a sketch,) and a circular pattern of the
/// extrusion; with the file's bodies and the pattern's index. Both
/// rectangles extruded give the same body as far as the history tells (on a
/// test kernel that measures every body alike), but only the file's region
/// gives the pattern's copies.
fn reselecting_design(between: bool) -> (Vec<Value>, TestGeometry, i64) {
    let mut items = decoded_small_rectangle();
    // The decoded loops select the large rectangle first. Without a
    // learning dump, deferring every other set used to discard the small
    // rectangle needed by the later pattern (mitcad#181).
    for (k, curve) in items[1]["detail"]["_f3d_profile_loops"][0]["loops"][0]["curves"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        curve["id"] = json!(format!("c{k}"));
        curve["primary"] = json!(k);
    }
    let pattern = if between { 3 } else { 2 };
    if between {
        items.push(two_rectangles(2));
    }
    items.push(
        json!({"index": pattern, "name": "C-Pattern1", "objectType": "CircularPatternFeature",
                      "detail": {"quantity": param("d6", "2", 2.0, "")}}),
    );
    let file = reference(vec![
        extrusion_of(SMALL),
        json!({"type": "circular_pattern", "objects": {"type": "features", "features": ["F2"]},
               "axis": "z", "quantity": 2, "angle": std::f64::consts::TAU, "symmetric": false,
               "compute": "adjust"}),
    ]);
    let extruded = file.bodies()[..1].iter().map(|b| b.shape.clone()).collect();
    let geometry = TestGeometry {
        states: vec![Vec::new(), extruded, shapes(&file)],
        items: HashMap::from([(1, 1), (pattern, 2)]),
        ..TestGeometry::default()
    };
    (items, geometry, pattern)
}

fn check_pattern_reselects_decoded_profiles(learning: bool, between: bool) {
    // The extrusion takes the large rectangle, which gives its state too,
    // and the pattern after it changes it to the file's.
    let (items, mut geometry, pattern) = reselecting_design(between);
    let mut doc = Document::new(MockKernel {
        alike: true,
        ..replay_kernel()
    });
    let dir = mitcad_model::testing::unique_temp_path("learn-revised");
    let options = Options {
        learn: learning.then(|| crate::learn::LearnOptions {
            dir: dir.clone(),
            path: None,
        }),
        ..Options::default()
    };
    let report = import_design(&mut doc, &timeline_dump(items), &mut geometry, &options);
    let settled = learning.then(|| {
        let settled = std::fs::read_dir(dir.join("settled"))
            .unwrap()
            .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
            .collect::<String>();
        let _ = std::fs::remove_dir_all(&dir);
        settled
    });
    let outcomes: Vec<_> = report.items.iter().map(|i| i.outcome).collect();
    assert!(
        outcomes.iter().all(|o| *o == Outcome::Parametric) && outcomes.len() == items_len(between),
        "{}",
        report.text()
    );
    assert_eq!(report.items[pattern as usize].verified, Some(true));
    assert_eq!(
        report.items[1].input_provenance,
        Some(InputProvenance::Inferred)
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    assert_eq!(def["def"]["profiles"][0]["region"], SMALL);
    // (The large rectangle was the first guess.)
    assert!(
        report.items[1]
            .note
            .as_deref()
            .unwrap_or_default()
            .contains("chosen for C-Pattern1"),
        "{}",
        report.text()
    );
    // The learning answer follows the final extrusion, not the initially
    // accepted region that the pattern made it replace.
    let Some(settled) = settled else { return };
    let lines: Vec<Value> = settled
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let line = lines.iter().find(|line| line["item"] == 1).unwrap();
    assert_eq!(line["answer"]["input_provenance"], "inferred");
    assert_eq!(line["status"], "settled");
    let profile = &line["answer"]["defs"][0]["profiles"][0];
    assert_eq!(profile["sketch"], "T0");
    let region = profile["region"].as_u64().unwrap() as usize;
    let mut outer: Vec<&str> = line["context"]["sketches"]["T0"]["regions"][region]["outer"]
        .as_array()
        .unwrap()
        .iter()
        .map(|curve| curve.as_str().unwrap())
        .collect();
    outer.sort_unstable();
    assert_eq!(outer, ["c4", "c5", "c6", "c7"]);
}

#[test]
fn a_rectangular_pattern_without_directions_finds_a_hexagonal_lattice() {
    // The oldest item version stores no directions (mitcad#74): the file's
    // pattern repeats the extrusion along x and at 60° to it, on both sides.
    let lattice = json!({"type": "rectangular_pattern",
        "objects": {"type": "features", "features": ["F2"]},
        "direction1": {"axis": "x", "quantity": 2, "distance": 30, "symmetric": true},
        "direction2": {"axis": {"origin": [0.0, 0.0, 0.0],
                                "direction": [0.5, 3f64.sqrt() / 2.0, 0.0]},
                       "quantity": 2, "distance": 30, "symmetric": true},
        "distance_type": "spacing", "original_bodies": true});
    let file = reference(vec![extrusion_of(SMALL), lattice]);
    let extruded = file.bodies()[..1].iter().map(|b| b.shape.clone()).collect();
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), extruded, shapes(&file)],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let distance = param("d9", "30 mm", 3.0, "mm");
    let items = vec![
        two_rectangles(0),
        json!({"index": 1, "name": "Extrude1", "objectType": "ExtrudeFeature",
               "detail": {"operation": "NewBodyFeatureOperation",
                          "profile": [{"kind": "profile", "sketch": "Sketch1",
                                       "sketch_timeline_index": 0}],
                          "extentType": "OneSideFeatureExtentType",
                          "extentOne": {"_type": "DistanceExtentDefinition",
                                        "distance": param("d2", "10 mm", 1.0, "mm")}}}),
        json!({"index": 2, "name": "R-Pattern1", "objectType": "RectangularPatternFeature",
               "detail": {"inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature",
                                             "name": "Extrude1", "timeline_index": 1}],
                          "patternEntityType": "FeaturesPatternType",
                          "quantityOne": param("d7", "2", 2.0, ""),
                          "quantityTwo": param("d8", "2", 2.0, ""),
                          "distanceOne": distance, "distanceTwo": distance}}),
    ];
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap()).unwrap();
    let def = &def["def"];
    assert_eq!(def["direction1"]["symmetric"], json!(true), "{def}");
    let across = def["direction2"]["axis"]["direction"][1]
        .as_f64()
        .unwrap_or_default();
    assert!((across - 3f64.sqrt() / 2.0).abs() < 1e-9, "{def}");
    assert_eq!(def["original_bodies"], json!(true), "{def}");
}

#[test]
fn patterns_of_features_with_a_chamfer_repeat_it_on_the_copies() {
    // The block with a chamfer on its first edge, and a circular pattern
    // of the extrusion and the chamfer (mitcad#105).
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
    let mut items = block_items;
    items.push(
        json!({"index": 2, "name": "Chamfer1", "objectType": "ChamferFeature",
        "detail": {"edgeSets": [{"edges": [edge], "distance": param("d5", "2 mm", 0.2, "mm")}]}}),
    );
    items.push(
        json!({"index": 3, "name": "C-Pattern1", "objectType": "CircularPatternFeature",
        "detail": {"inputEntities": [
                       {"kind": "feature", "objectType": "ExtrudeFeature", "name": "Extrude1",
                        "timeline_index": 1},
                       {"kind": "feature", "objectType": "ChamferFeature", "name": "Chamfer1",
                        "timeline_index": 2}],
                   "patternEntityType": "FeaturesPatternType",
                   "axis": {"kind": "construction_axis", "name": "Z", "origin": "Z"},
                   "quantity": param("d6", "2", 2.0, ""),
                   "totalAngle": param("d7", "360 deg", std::f64::consts::TAU, "deg"),
                   "isSymmetric": false}}),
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
    let pattern = &report.items[3];
    assert_eq!(pattern.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(
        pattern.note.as_deref(),
        Some("its fillets and chamfers repeated on the copies")
    );
    let chamfer = &report.items[2].features[0];
    let def: Value = serde_json::from_str::<Value>(
        &doc.query(&format!(
            r#"{{"query": "feature", "uid": "{}"}}"#,
            pattern.features[0]
        ))
        .unwrap(),
    )
    .unwrap()["def"]
        .clone();
    // The chamfer among the objects (the first definition tried).
    assert_eq!(
        def["objects"],
        json!({"type": "features", "features": ["F2", chamfer]})
    );
    // The copy of the block got the chamfer's copy, named after the pattern.
    let prefix = format!("{}:chamfer(", pattern.features[0]);
    assert!(
        shapes(&doc)
            .iter()
            .any(|s| s.faces.iter().any(|f| f.to_string().starts_with(&prefix))),
        "{:?}",
        shapes(&doc)
    );
}

#[test]
fn patterns_with_read_inputs_or_a_missing_feature_are_not_searched() {
    let read = |provenance, guess| {
        let mut c = Candidate::new(json!({"type": "rectangular_pattern"}));
        c.input_provenance = provenance;
        c.guess = guess;
        c
    };
    let not_searched = ops::pattern_not_searched;
    // The decoded definitions have read inputs: no history suggestions.
    for kind in ["CircularPatternFeature", "RectangularPatternFeature"] {
        let decoded = Ok(vec![
            read(InputProvenance::Read, false),
            read(InputProvenance::Unknown, false),
        ]);
        assert!(not_searched(kind, &decoded), "{kind}");
        // Inputs not read, or only guessed ones: the suggestions come too.
        let unknown = Ok(vec![read(InputProvenance::Unknown, false)]);
        assert!(!not_searched(kind, &unknown), "{kind}");
        let guessed = Ok(vec![read(InputProvenance::Read, true)]);
        assert!(!not_searched(kind, &guessed), "{kind}");
        // The copied feature did not come in: the copies of another one
        // are not the file's.
        let missing = Err(ops::PATTERNED_NOT_IMPORTED.to_owned());
        assert!(not_searched(kind, &missing), "{kind}");
        let other = Err("direction one was not decoded".to_owned());
        assert!(!not_searched(kind, &other), "{kind}");
    }
    // Mirrors and other items keep their suggestions.
    let decoded = Ok(vec![read(InputProvenance::Read, false)]);
    assert!(!not_searched("MirrorFeature", &decoded));
}

#[test]
fn an_align_moves_its_bodies_and_a_pattern_of_a_paste_copies_the_pasted_bodies() {
    // (mitcad#641) A paste of an extruded body, an align that moves the
    // copy by the motion it stores (cm), and a pattern of the paste: the
    // pattern copies the body the paste brought.
    let body = |producer: i64| {
        json!({"kind": "body", "objectType": "BRepBody",
               "_f3d": {"producer": producer, "body_index": 0}})
    };
    let dump = timeline_dump(vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "CopyPasteBodies1", "objectType": "CopyPasteBodies",
               "detail": {"sourceBody": [body(1)]}}),
        json!({"index": 3, "name": "Align1", "objectType": "AlignFeature",
               "detail": {"inputEntities": [body(2)],
                          "transform": [[1.0, 0.0, 0.0, 1.4], [0.0, 0.0, -1.0, 0.27],
                                        [0.0, 1.0, 0.0, 1.4], [0.0, 0.0, 0.0, 1.0]]}}),
        json!({"index": 4, "name": "Pattern", "objectType": "RectangularPatternFeature",
               "detail": {
                   "inputEntities": [{"kind": "feature", "objectType": "CopyPasteBodies",
                                      "name": "CopyPasteBodies1", "timeline_index": 2}],
                   "patternEntityType": "FeaturesPatternType",
                   "directionOneEntity": {"kind": "construction_axis", "origin": "X"},
                   "directionOne": [1.0, 0.0, 0.0],
                   "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
                   "distanceOne": {"kind": "parameter", "value": 8.4, "unit": "mm"}}}),
    ]);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let def = |i: usize| -> Value {
        let item = &report.items[i];
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        let value: Value = serde_json::from_str(
            &doc.query(&format!(
                r#"{{"query": "feature", "uid": "{}"}}"#,
                item.features[0]
            ))
            .unwrap(),
        )
        .unwrap();
        value["def"].clone()
    };
    let paste = def(2);
    assert_eq!(paste["copy"], true);
    let align = def(3);
    assert_eq!(align["type"], "move");
    assert_eq!(align["bodies"], json!(["F3.b0"]));
    assert_eq!(
        align["transform"]["matrix"],
        json!([
            [1.0, 0.0, 0.0, 14.0],
            [0.0, 0.0, -1.0, 2.7],
            [0.0, 1.0, 0.0, 14.0]
        ])
    );
    assert_eq!(
        report.items[3].input_provenance,
        Some(InputProvenance::Inferred)
    );
    let pattern = def(4);
    assert_eq!(
        pattern["objects"],
        json!({"type": "bodies", "bodies": ["F3.b0"]})
    );
}

#[test]
fn a_pattern_of_a_pattern_also_tries_the_inner_patterns_features_once() {
    // mitcad#2529: a design of an older build patterns an earlier pattern,
    // and its history copies only that pattern's own features, once at each
    // copy. After the read objects (the inner pattern, repeated at every
    // place it put its features), the inner pattern's features come as a
    // candidate of their own, inferred, with a note.
    let mut items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    items.push(
        json!({"index": 2, "name": "C-Pattern1", "objectType": "CircularPatternFeature",
        "detail": {"inputEntities": [
                       {"kind": "feature", "objectType": "ExtrudeFeature", "name": "Extrude1",
                        "timeline_index": 1}],
                   "patternEntityType": "FeaturesPatternType",
                   "axis": {"kind": "construction_axis", "name": "Z", "origin": "Z"},
                   "quantity": param("d6", "2", 2.0, ""),
                   "totalAngle": param("d7", "360 deg", std::f64::consts::TAU, "deg"),
                   "isSymmetric": false}}),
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
    let mut doc = Document::new(replay_kernel());
    let report = import_design(&mut doc, &dump, &mut NoGeometry, &Options::default());
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let extrusion: FeatureUid = report.items[1].features[0].parse().unwrap();
    let inner: FeatureUid = report.items[2].features[0].parse().unwrap();

    let empty = timeline_dump(Vec::new());
    let options = Options::default();
    let mut geometry = NoGeometry;
    let mut oracle = Oracle::new(&mut geometry);
    oracle.enabled = false;
    let mut importer = Importer {
        lost_edges: Default::default(),
        body_scope: body_scope::Scope::capture(&doc).enter(&doc),
        families: &crate::ReplayFamilies,
        oracle,
        doc: &mut doc,
        dump: &empty,
        options: &options,
        params: ParamMap::default(),
        sketches: HashMap::new(),
        features: HashMap::from([(1, extrusion), (2, inner)]),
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
    let pattern = json!({"kind": "feature", "objectType": "CircularPatternFeature",
                         "name": "C-Pattern1", "timeline_index": 2});
    for kind in ["RectangularPatternFeature", "CircularPatternFeature"] {
        let item = serde_json::from_value(json!({"index": 3, "objectType": kind,
        "detail": {
            "inputEntities": [pattern.clone()],
            "axis": {"kind": "construction_axis", "origin": "X"},
            "quantity": {"kind": "parameter", "value": 2.0, "unit": ""},
            "totalAngle": {"kind": "parameter", "value": 180.0, "unit": "deg"},
            "directionOne": [1.0, 0.0, 0.0],
            "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
            "distanceOne": {"kind": "parameter", "value": 1.0, "unit": "cm"}
        }}))
        .unwrap();
        let candidates = importer.translate_op(kind, &item).unwrap();
        let objects: Vec<&Value> = candidates.iter().map(|c| &c.defs[0]["objects"]).collect();
        let mut expected = vec![
            json!({"type": "features", "features": [inner.to_string()]}),
            json!({"type": "features", "features": [extrusion.to_string()]}),
        ];
        // A rectangular pattern also tries the inner pattern's other
        // element, its features as that element placed them (mitcad#2722,
        // as a path pattern does, mitcad#2710).
        if kind == "RectangularPatternFeature" {
            expected.push(json!({"type": "features", "features": [inner.to_string()]}));
        }
        assert_eq!(objects, expected.iter().collect::<Vec<_>>(), "{kind}");
        if kind == "RectangularPatternFeature" {
            let last = &candidates[2];
            assert_eq!(last.defs[0]["inner_elements"], json!([1]), "{kind}");
            assert_eq!(last.input_provenance, InputProvenance::Inferred, "{kind}");
            assert_eq!(
                last.note.as_deref(),
                Some(
                    "the features of one element of the pattern it copies, as that element \
                     placed them, once at each copy (checked against the history)"
                ),
                "{kind}"
            );
        } else {
            assert!(
                candidates
                    .iter()
                    .all(|c| c.defs[0].get("inner_elements").is_none())
            );
        }
        assert_ne!(
            candidates[0].input_provenance,
            InputProvenance::Inferred,
            "{kind}"
        );
        assert_eq!(
            candidates[1].input_provenance,
            InputProvenance::Inferred,
            "{kind}"
        );
        assert_eq!(
            candidates[1].note.as_deref(),
            Some(
                "the features of the pattern it copies, once at each copy (checked against the history)"
            ),
            "{kind}"
        );
    }
    // A pattern of the extrusion alone has no such candidate.
    let item = serde_json::from_value(json!({"index": 3, "objectType": "RectangularPatternFeature",
    "detail": {
        "inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature", "name": "Extrude1",
                           "timeline_index": 1}],
        "directionOne": [1.0, 0.0, 0.0],
        "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
        "distanceOne": {"kind": "parameter", "value": 1.0, "unit": "cm"}
    }}))
    .unwrap();
    assert_eq!(
        importer
            .translate_op("RectangularPatternFeature", &item)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_mirror_of_an_extrusion_up_to_an_object_also_tries_it_mirrored_as_it_is() {
    // mitcad#2529: Adjust rebuilds the image of an extrusion up to an
    // object up to the same object (through the body between them, where
    // the object lies on the original's side); a design's mirror of such a
    // cut removes only the cut's own volume. After the read candidates, the
    // mirror with Identical (the tool mirrored as it is) comes as a guess.
    // The block, and a second extrusion of its rectangle up to the block's
    // corner (as an_extrusion_up_to_a_vertex_comes_in_up_to_the_point).
    let block = || {
        vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]
    };
    let mut first = Document::new(MockKernel::default());
    import(&mut first, &timeline_dump(block()));
    let top = first
        .body_shape(BodyUid::new(FeatureUid(2), 0))
        .expect("the block")
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|f| f.contains(":end("))
        .expect("a top face");
    let vertex = format!("V{{{top}}}")
        .parse::<mitcad_model::VertexName>()
        .unwrap()
        .to_string();
    let mut items = block();
    let mut item = extrude(2, 0, "NewBodyFeatureOperation", "d2");
    let detail = item["detail"].as_object_mut().unwrap();
    detail.remove("taperAngleOne");
    detail.insert(
        "extentOne".to_owned(),
        json!({"_type": "ToEntityExtentDefinition",
               "entity": {"kind": "vertex", "objectType": "BRepVertex", "point": [4.0, 0.0, 1.0]}}),
    );
    items.push(item);
    let mut doc = Document::new(MockKernel::default());
    doc.kernel()
        .vertex_points
        .borrow_mut()
        .insert(vertex, [40.0, 0.0, 10.0]);
    let report = import(&mut doc, &timeline_dump(items));
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let by_distance: FeatureUid = report.items[1].features[0].parse().unwrap();
    let up_to: FeatureUid = report.items[2].features[0].parse().unwrap();

    let empty = timeline_dump(Vec::new());
    let options = Options::default();
    let mut geometry = NoGeometry;
    let mut oracle = Oracle::new(&mut geometry);
    oracle.enabled = false;
    let mut importer = Importer {
        lost_edges: Default::default(),
        body_scope: body_scope::Scope::capture(&doc).enter(&doc),
        families: &crate::ReplayFamilies,
        oracle,
        doc: &mut doc,
        dump: &empty,
        options: &options,
        params: ParamMap::default(),
        sketches: HashMap::new(),
        features: HashMap::from([(1, by_distance), (2, up_to)]),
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
    for (index, moved) in [(2, true), (1, false)] {
        let item = serde_json::from_value(json!({"index": 3, "objectType": "MirrorFeature",
        "detail": {
            "inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature",
                               "timeline_index": index}],
            "mirrorPlane": {"kind": "construction_plane", "origin": "YZ"},
            "isCombine": false
        }}))
        .unwrap();
        let candidates = importer.translate_op("MirrorFeature", &item).unwrap();
        // The mirror as read and its join flag the other way; for the
        // extrusion up to the corner, the mirror as it is after them.
        assert_eq!(candidates.len(), if moved { 3 } else { 2 }, "{index}");
        assert_eq!(candidates[0].defs[0]["compute"], "adjust");
        if moved {
            let last = &candidates[2];
            assert_eq!(last.defs[0]["compute"], "identical");
            assert_eq!(
                last.defs[0]["objects"],
                json!({"type": "features", "features": [up_to.to_string()]})
            );
            assert!(last.guess);
            assert_eq!(last.input_provenance, InputProvenance::Inferred);
            assert_eq!(
                last.note.as_deref(),
                Some(
                    "its extrusions up to an object mirrored as they are (a guess the history checks)"
                )
            );
        }
    }
}

#[test]
fn a_path_pattern_of_a_pattern_copies_the_element_the_file_copies() {
    // mitcad#2710: a design of an older build patterns an earlier pattern
    // along a path and copies only the features of the inner pattern's
    // element at the path's start (here its second, 30 mm along x), which
    // need not be the inner pattern's originals. The objects' centre the
    // file keeps lies there; the history holds that one copy.
    let line = json!([{"_type": "PathEntity", "entity": {"kind": "sketch_entity",
        "objectType": "SketchLine", "sketch_timeline_index": 0, "id": "c0"}}]);
    let mut path = path_pattern_item(line, false);
    path["index"] = json!(3);
    let detail = &mut path["detail"];
    detail["inputEntities"] = json!([{"kind": "feature", "objectType": "RectangularPatternFeature",
                                      "name": "R-Pattern1", "timeline_index": 2}]);
    detail["patternEntityType"] = json!("FeaturesPatternType");
    detail["isFlipDirection"] = json!(false);
    detail["isOrientationAlongPath"] = json!(false);
    detail["isSymmetric"] = json!(false);
    detail["_f3d_objects_center"] = json!([2.5, 0.0, 0.0]);
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "R-Pattern1", "objectType": "RectangularPatternFeature",
        "detail": {
            "inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature",
                               "name": "Extrude1", "timeline_index": 1}],
            "patternEntityType": "FeaturesPatternType",
            "directionOne": [1.0, 0.0, 0.0],
            "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
            "distanceOne": {"kind": "parameter", "value": 3.0, "unit": "cm"}
        }}),
        path,
    ];
    let built = |n: usize| {
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items[..n].to_vec()),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report)
    };
    // Without the history: the pattern of the whole inner pattern, as
    // read.
    let (mut reference, report) = built(4);
    assert_eq!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let uid: mitcad_model::FeatureUid = report.items[3].features[0].parse().unwrap();
    let def = |doc: &Document<MockKernel>, uid: &str| -> Value {
        serde_json::from_str::<Value>(
            &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                .unwrap(),
        )
        .unwrap()["def"]
            .clone()
    };
    let read = def(&reference, &uid.to_string());
    assert!(read.get("inner_elements").is_none(), "{read}");
    let all = shapes(&reference);
    // The file's state: the copies of the inner pattern's element 1 only.
    let mut file = read.clone();
    file["inner_elements"] = json!([1]);
    reference
        .edit_feature(uid, &serde_json::from_value(file).unwrap())
        .unwrap();
    assert_ne!(all, shapes(&reference));
    let mut geometry = TestGeometry {
        states: vec![
            Vec::new(),
            shapes(&built(2).0),
            shapes(&built(3).0),
            shapes(&reference),
        ],
        items: HashMap::from([(1, 1), (2, 2), (3, 3)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items.clone()),
        &mut geometry,
        &Options::default(),
    );
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.verified, Some(true), "{}", report.text());
    let found = def(&doc, &item.features[0]);
    assert_eq!(found["inner_elements"], json!([1]), "{found}");
    assert_eq!(found["objects"], read["objects"], "{found}");
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Inferred),
        "{}",
        report.text()
    );
}

#[test]
fn a_rectangular_pattern_of_a_pattern_copies_the_element_the_file_copies() {
    // mitcad#2722: as mitcad#2710's path pattern, a design of an older
    // build patterns an earlier pattern in a row and copies at each copy
    // only the features of the inner pattern's second element (30 mm along
    // x), not its originals; the history holds those copies only.
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "R-Pattern1", "objectType": "RectangularPatternFeature",
        "detail": {
            "inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature",
                               "name": "Extrude1", "timeline_index": 1}],
            "patternEntityType": "FeaturesPatternType",
            "directionOne": [1.0, 0.0, 0.0],
            "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
            "distanceOne": {"kind": "parameter", "value": 3.0, "unit": "cm"}
        }}),
        json!({"index": 3, "name": "R-Pattern2", "objectType": "RectangularPatternFeature",
        "detail": {
            "inputEntities": [{"kind": "feature", "objectType": "RectangularPatternFeature",
                               "name": "R-Pattern1", "timeline_index": 2}],
            "patternEntityType": "FeaturesPatternType",
            "directionOne": [0.0, 1.0, 0.0],
            "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
            "distanceOne": {"kind": "parameter", "value": 2.0, "unit": "cm"}
        }}),
    ];
    let built = |n: usize| {
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items[..n].to_vec()),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report)
    };
    // Without the history: the pattern of the whole inner pattern, as
    // read.
    let (mut reference, report) = built(4);
    assert_eq!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let uid: mitcad_model::FeatureUid = report.items[3].features[0].parse().unwrap();
    let def = |doc: &Document<MockKernel>, uid: &str| -> Value {
        serde_json::from_str::<Value>(
            &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                .unwrap(),
        )
        .unwrap()["def"]
            .clone()
    };
    let read = def(&reference, &uid.to_string());
    assert_eq!(read["type"], "rectangular_pattern", "{read}");
    assert!(read.get("inner_elements").is_none(), "{read}");
    let all = shapes(&reference);
    // The file's state: the copies of the inner pattern's element 1 only.
    let mut file = read.clone();
    file["inner_elements"] = json!([1]);
    reference
        .edit_feature(uid, &serde_json::from_value(file).unwrap())
        .unwrap();
    assert_ne!(all, shapes(&reference));
    let mut geometry = TestGeometry {
        states: vec![
            Vec::new(),
            shapes(&built(2).0),
            shapes(&built(3).0),
            shapes(&reference),
        ],
        items: HashMap::from([(1, 1), (2, 2), (3, 3)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items.clone()),
        &mut geometry,
        &Options::default(),
    );
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.verified, Some(true), "{}", report.text());
    let found = def(&doc, &item.features[0]);
    assert_eq!(found["type"], "rectangular_pattern", "{found}");
    assert_eq!(found["inner_elements"], json!([1]), "{found}");
    assert_eq!(found["objects"], read["objects"], "{found}");
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Inferred),
        "{}",
        report.text()
    );
}

#[test]
fn a_mirror_of_an_extrusion_that_changed_nothing_mirrors_the_tool_that_holds_it() {
    // mitcad#2711: a cut of one of an earlier cut's regions, up to the same
    // face, changed nothing in the file (its tool lies in what the earlier
    // cut removed): it is skipped as failed in the file. A mirror of it
    // mirrors its tool as the file built it, which the earlier cut's tool
    // holds: the earlier cut, its tool mirrored as it is (Identical) first,
    // then with the compute option read, inferred guesses the history
    // checks. Rebuilt at the mirrored place up to the same face, the image
    // ran through the body between them.
    let cut = |regions: &[&str]| {
        let profiles: Vec<Value> = regions
            .iter()
            .map(|r| json!({"sketch": "F2", "region": r}))
            .collect();
        json!({"type": "extrude", "operation": "cut", "flip": false, "profiles": profiles,
               "extent": {"type": "to_object",
                          "object": {"type": "face", "body": "F1.b0", "face": "F1:end(r1)"}}})
    };
    let holder: FeatureUid = "F3".parse().unwrap();
    let mut unchanged = unchanged::Unchanged::default();
    unchanged.keep_tool(holder, 2, &cut(&["r{c1}", "r{c2}"]));
    unchanged.keep_tried(3, [cut(&["r{c2}"])].iter());
    assert_eq!(unchanged.failed(3), Some(holder));

    let mut doc = Document::new(MockKernel::default());
    let empty = timeline_dump(Vec::new());
    let options = Options::default();
    let mut geometry = NoGeometry;
    let mut oracle = Oracle::new(&mut geometry);
    oracle.enabled = false;
    let mut importer = Importer {
        lost_edges: Default::default(),
        body_scope: body_scope::Scope::capture(&doc).enter(&doc),
        families: &crate::ReplayFamilies,
        oracle,
        doc: &mut doc,
        dump: &empty,
        options: &options,
        params: ParamMap::default(),
        sketches: HashMap::new(),
        features: HashMap::from([(2, holder)]),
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
        unchanged,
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
    let mirror = |index: i64| -> TimelineItem {
        serde_json::from_value(json!({"index": 4, "objectType": "MirrorFeature",
        "detail": {
            "inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature",
                               "timeline_index": index}],
            "mirrorPlane": {"kind": "construction_plane", "origin": "XY"},
            "isCombine": false
        }}))
        .unwrap()
    };
    let candidates = importer
        .translate_op("MirrorFeature", &mirror(3))
        .expect("the mirror of the cut that holds its object");
    let computes: Vec<&Value> = candidates.iter().map(|c| &c.defs[0]["compute"]).collect();
    assert_eq!(computes, [&json!("identical"), &json!("adjust")]);
    for c in &candidates {
        assert_eq!(c.defs[0]["type"], "mirror");
        assert_eq!(
            c.defs[0]["objects"],
            json!({"type": "features", "features": [holder.to_string()]})
        );
        assert!(c.guess);
        assert_eq!(c.input_provenance, InputProvenance::Inferred);
        assert_eq!(c.note.as_deref(), Some(ops::HELD_OBJECT));
        assert_eq!(c.defs[0]["combine"], false);
    }
    // mitcad#3002: the file keeps a join flag set on the reported base's
    // mirror of features (a mirror of bodies' setting); MitCad's mirror of
    // features refuses to join, and the images of features join no body.
    let mut joined = mirror(3);
    if let Some(Detail::Other(map)) = &mut joined.detail {
        map.insert("isCombine".to_owned(), json!(true));
    }
    let candidates = importer
        .translate_op("MirrorFeature", &joined)
        .expect("the mirror of the cut that holds its object");
    assert_eq!(candidates.len(), 2);
    assert!(candidates.iter().all(|c| c.defs[0]["combine"] == false));
    // An object that did not come in and that no earlier tool holds: as
    // before, the mirror says so.
    assert_eq!(
        importer
            .translate_op("MirrorFeature", &mirror(5))
            .err()
            .as_deref(),
        Some(ops::PATTERNED_NOT_IMPORTED)
    );
    // An object that came in is mirrored as read, not through the holder.
    let read = importer.translate_op("MirrorFeature", &mirror(2)).unwrap();
    assert!(
        read.iter()
            .all(|c| c.note.as_deref() != Some(ops::HELD_OBJECT))
    );
    assert_eq!(read[0].defs[0]["compute"], "adjust");
}

#[test]
fn a_rectangular_pattern_of_one_inner_element_tries_it_first_from_its_own_start() {
    // mitcad#2846: as in mitcad#2722, the file's rectangular pattern copies
    // the inner pattern's second element (30 mm along x) at each of its
    // copies, each copy an operation of its own in the history (states 3
    // and 4). The reported base tried the read objects (every inner
    // element) first from the state before the item's first operation and
    // ran out of the item's time there; from the state before its last
    // operation the first copy is in the bodies already. The item's change
    // in the history lies on the line of the inner element's place along
    // the pattern's direction: that element's definition comes first, and
    // the one attempt allowed here gives the item's state from its start.
    // mitcad#3029: the item's settings are not all stored here, so the
    // history's guesses (copies of Extrude1, ranked by the volume they
    // add) come with its definitions; from the item's own start their
    // volume comes near the change, and the inner element's definition
    // must still come before them.
    let items = |quantity: f64| {
        vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 2, "name": "R-Pattern1", "objectType": "RectangularPatternFeature",
            "detail": {
                "inputEntities": [{"kind": "feature", "objectType": "ExtrudeFeature",
                                   "name": "Extrude1", "timeline_index": 1}],
                "patternEntityType": "FeaturesPatternType",
                "directionOne": [1.0, 0.0, 0.0],
                "quantityOne": {"kind": "parameter", "value": 2.0, "unit": ""},
                "distanceOne": {"kind": "parameter", "value": 3.0, "unit": "cm"}
            }}),
            json!({"index": 3, "name": "R-Pattern2", "objectType": "RectangularPatternFeature",
            "detail": {
                "inputEntities": [{"kind": "feature", "objectType": "RectangularPatternFeature",
                                   "name": "R-Pattern1", "timeline_index": 2}],
                "patternEntityType": "FeaturesPatternType",
                "directionOne": [0.0, 1.0, 0.0],
                "quantityOne": {"kind": "parameter", "value": quantity, "unit": ""},
                "distanceOne": {"kind": "parameter", "value": 2.0, "unit": "cm"}
            }}),
        ]
    };
    let built = |quantity: f64, n: usize| {
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(items(quantity)[..n].to_vec()),
            &mut NoGeometry,
            &Options::default(),
        );
        (doc, report)
    };
    let def = |doc: &Document<MockKernel>, uid: &str| -> Value {
        serde_json::from_str::<Value>(
            &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                .unwrap(),
        )
        .unwrap()["def"]
            .clone()
    };
    // The file's states after each copy: the copies of the inner
    // pattern's element 1 only.
    let one_element = |quantity: f64| {
        let (mut doc, report) = built(quantity, 4);
        assert_eq!(
            report.items[3].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
        let uid: mitcad_model::FeatureUid = report.items[3].features[0].parse().unwrap();
        let read = def(&doc, &uid.to_string());
        assert!(read.get("inner_elements").is_none(), "{read}");
        let all = shapes(&doc);
        let mut file = read.clone();
        file["inner_elements"] = json!([1]);
        doc.edit_feature(uid, &serde_json::from_value(file).unwrap())
            .unwrap();
        assert_ne!(all, shapes(&doc));
        (shapes(&doc), read)
    };
    let (first_copy, _) = one_element(2.0);
    let (both_copies, read) = one_element(3.0);
    let mut geometry = TestGeometry {
        states: vec![
            Vec::new(),
            shapes(&built(3.0, 2).0),
            shapes(&built(3.0, 3).0),
            first_copy,
            both_copies,
        ],
        items: HashMap::from([(1, 1), (2, 2), (3, 4)]),
        starts: HashMap::from([(3, 2)]),
        ..TestGeometry::default()
    };
    let options = Options {
        max_attempts: 1,
        ..Options::default()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items(3.0)),
        &mut geometry,
        &options,
    );
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.verified, Some(true), "{}", report.text());
    let found = def(&doc, &item.features[0]);
    assert_eq!(found["type"], "rectangular_pattern", "{found}");
    assert_eq!(found["inner_elements"], json!([1]), "{found}");
    assert_eq!(found["objects"], read["objects"], "{found}");
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Inferred),
        "{}",
        report.text()
    );
}

/// An `.ipt` mirror (`_ipt_edges_by_name`, mitcad#3108) whose features hold
/// a fillet tries each definition with the images of the fillet rounding
/// only the edges they have by their names first, then as it was (the
/// edges also found at their mirrored places): the file's image of a boss
/// rounded where it meets one side wall has no rounding where it meets the
/// opposite wall. Without the mark, as before.
#[test]
fn an_ipt_mirror_of_a_fillet_tries_its_edges_by_name_first() {
    wall_clock();
    let mut b = mitcad_model::test_support::block();
    let edge = mitcad_model::test_support::top_edge(b.extrude, 1, &b.region, 0);
    let fillet = b.fillet(&[&edge], 1.0);
    let extrude = b.extrude;
    let mut doc = b.doc;
    let dump = timeline_dump(Vec::new());
    let options = Options::default();
    let mut geometry = NoGeometry;
    let mut oracle = Oracle::new(&mut geometry);
    oracle.enabled = false;
    let mut importer = Importer {
        lost_edges: Default::default(),
        body_scope: body_scope::Scope::capture(&doc).enter(&doc),
        families: &crate::ReplayFamilies,
        oracle,
        doc: &mut doc,
        dump: &dump,
        options: &options,
        params: ParamMap::default(),
        sketches: HashMap::new(),
        features: HashMap::from([(1, extrude), (2, fillet)]),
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
        dressups: HashMap::from([(2, vec![fillet])]),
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
    // The `.ipt` decoder's references name no object type.
    let mirror = |marked: bool| -> TimelineItem {
        let mut detail = json!({
            "inputEntities": [{"kind": "feature", "timeline_index": 1},
                              {"kind": "feature", "timeline_index": 2}],
            "patternEntityType": "FeaturesPatternType",
            "mirrorPlane": {"kind": "construction_plane", "origin": "YZ"}
        });
        if marked {
            detail["_ipt_edges_by_name"] = json!(true);
        }
        serde_json::from_value(json!({"index": 3, "objectType": "MirrorFeature",
                                      "detail": detail}))
        .unwrap()
    };
    let plain = importer
        .translate_op("MirrorFeature", &mirror(false))
        .unwrap();
    assert!(
        plain
            .iter()
            .all(|c| c.defs[0].get("edges_by_name").is_none()),
        "{:?}",
        plain.iter().map(|c| &c.defs).collect::<Vec<_>>()
    );
    let marked = importer
        .translate_op("MirrorFeature", &mirror(true))
        .unwrap();
    assert_eq!(marked.len(), 2 * plain.len());
    for (k, c) in plain.iter().enumerate() {
        let (by_name, as_was) = (&marked[2 * k], &marked[2 * k + 1]);
        assert_eq!(by_name.defs[0]["edges_by_name"], true, "{:?}", by_name.defs);
        assert_eq!(by_name.defs[0]["objects"], c.defs[0]["objects"]);
        assert_eq!(by_name.guess, c.guess);
        assert_eq!(as_was.defs, c.defs);
    }
    assert_eq!(
        marked[0].defs[0]["objects"],
        json!({"type": "features", "features": [extrude.to_string(), fillet.to_string()]})
    );
}

/// mitcad#4080: a pattern or mirror whose objects leave out the fillets and
/// chamfers the file selected with them (inferred) looks on for a closer
/// definition after an approximate match, so that the file's own selection,
/// which repeats the roundings, is tried too; the file's selection as read,
/// a history guess and other features do not.
#[test]
fn patterns_of_inferred_objects_look_for_a_closer_definition() {
    let candidate = |kind: &str, provenance: InputProvenance, guess: bool| {
        let mut c = Candidate::new(json!({"type": kind}));
        c.input_provenance = provenance;
        c.guess = guess;
        c
    };
    for kind in [
        "circular_pattern",
        "rectangular_pattern",
        "path_pattern",
        "mirror",
    ] {
        assert!(
            inferred_copies(&candidate(kind, InputProvenance::Inferred, false)),
            "{kind}"
        );
        assert!(!inferred_copies(&candidate(
            kind,
            InputProvenance::Read,
            false
        )));
        assert!(!inferred_copies(&candidate(
            kind,
            InputProvenance::Unknown,
            false
        )));
        assert!(!inferred_copies(&candidate(
            kind,
            InputProvenance::Inferred,
            true
        )));
    }
    assert!(!inferred_copies(&candidate(
        "fillet",
        InputProvenance::Inferred,
        false
    )));
    assert!(!inferred_copies(&candidate(
        "extrude",
        InputProvenance::Inferred,
        false
    )));
}

/// mitcad#4434: a circular pattern of three that selects two extrusions and
/// the 0.4 mm rounding of four narrow faces between them. Its copies without
/// the rounding (inferred) come within 3.1e-5 of the file's state, the
/// rounding before it within 6.7e-8 of its own; the copies with the
/// rounding, the file's selection as read, within 8.9e-7. The first match
/// is not taken while the file's selection may come closer, and the closer
/// one takes its place. Copies that already match within the exact measure
/// look for nothing more, so files whose copies are stored without their
/// roundings take no longer.
#[test]
fn a_pattern_without_its_rounding_gives_way_to_the_rounded_copies() {
    let pattern = |objects: &[&str], provenance: InputProvenance| {
        let mut c = Candidate::new(json!({"type": "circular_pattern", "quantity": "d19",
            "objects": {"type": "features", "features": objects}}));
        c.input_provenance = provenance;
        c
    };
    let without = pattern(&["F7", "F5"], InputProvenance::Inferred);
    let with = pattern(&["F7", "F5", "F8"], InputProvenance::Read);
    // The copies without the rounding made the difference themselves: the
    // bodies before them carried 6.7e-8.
    assert!(inferred_copies(&without) && introduced(3.1e-5, 6.7e-8));
    // The file's own selection is not one that looks for more.
    assert!(!inferred_copies(&with));
    // The rounded copies come closer and are taken.
    assert!(closer(&with, 8.9e-7, 3.1e-5));
    assert!(!closer(&with, 3.1e-5, 3.1e-5));
    // Copies within the exact measure are taken as they are.
    assert!(!introduced(5e-6, 0.0));
}

/// A pattern of a feature that came in and of one the file keeps no result
/// for (suppressed there) copies the first alone: the second has no tool,
/// and the file's copies hold nothing of it (mitcad#6194: a chain wheel's
/// gap cut by two profiles, one of them suppressed).
#[test]
fn a_pattern_leaves_out_an_object_the_file_keeps_no_result_for() {
    let (mut items, mut geometry) = block_history(Vec::new());
    let object = |index: i64| {
        json!({"kind": "feature", "objectType": "ExtrudeFeature",
               "name": format!("Extrude{index}"), "timeline_index": index})
    };
    items.push(
        json!({"index": 3, "name": "C-Pattern1", "objectType": "CircularPatternFeature",
        "detail": {
            "inputEntities": [object(1), object(2)],
            "patternEntityType": "FeaturesPatternType",
            "axis": {"kind": "construction_axis", "name": "Z", "origin": "Z"},
            "quantity": {"kind": "parameter", "value": 2.0, "unit": ""},
            "totalAngle": {"kind": "parameter", "value": std::f64::consts::TAU, "unit": "rad"}
        }}),
    );
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    add(
        &mut reference,
        json!({"type": "circular_pattern", "axis": "z", "quantity": 2,
               "angle": std::f64::consts::TAU,
               "objects": {"type": "features", "features": ["F2"]}}),
    );
    geometry.states[2] = shapes(&reference);
    geometry.items = HashMap::from([(1, 1), (3, 2)]);
    geometry.without_result = vec![2];
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[2].outcome,
        Outcome::Skipped,
        "{}",
        report.text()
    );
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    let value: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": item.features[0]}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        value["def"]["objects"],
        json!({"type": "features", "features": ["F2"]})
    );
}
