// SPDX-License-Identifier: MIT
//! Items as the `.sldprt` reader gives them (mitcad#6526): bodies known by
//! the items that made a face of each, an extrusion along a direction of its
//! own, and a variable rounding whose radius is level at both ends.

use super::*;
use mitcad_model_api::DocumentApi;

/// The definition of a feature the import made for an item.
fn def_of(doc: &Document<MockKernel>, item: &ItemReport) -> Value {
    let uid = item.features.first().expect("a feature");
    let query = json!({"query": "feature", "uid": uid}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    answer["def"].clone()
}

/// A replay of `items` on the mock kernel.
fn replayed(items: Vec<Value>) -> (Document<MockKernel>, DesignReport) {
    replayed_on(MockKernel::default(), items)
}

/// A replay of `items` on `kernel`.
fn replayed_on(kernel: MockKernel, items: Vec<Value>) -> (Document<MockKernel>, DesignReport) {
    let mut doc = Document::new(kernel);
    let report = import(&mut doc, &timeline_dump(items));
    (doc, report)
}

/// A sketch and three bodies from it, items 1, 2 and 3.
fn three_bodies() -> Vec<Value> {
    let mut items = vec![rectangle_sketch(0)];
    items.extend((1..=3).map(|i| extrude(i, 0, "NewBodyFeatureOperation", "d2")));
    items
}

/// The body an item's own feature made.
fn body_of(report: &DesignReport, item: usize) -> String {
    format!("{}.b0", report.items[item].features[0])
}

#[test]
fn a_deletion_takes_its_bodies_or_all_the_others() {
    let removal = |makers: Value, keep: bool| {
        let mut items = three_bodies();
        items.push(
            json!({"index": 4, "name": "Body-Delete1", "objectType": "RemoveFeature",
            "detail": {"_bodies_by_makers": makers, "_keep": keep}}),
        );
        replayed(items)
    };
    let (doc, report) = removal(json!([[2]]), false);
    let item = &report.items[4];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Read));
    assert_eq!(
        def_of(&doc, item)["bodies"],
        json!([body_of(&report, 2)]),
        "{}",
        report.text()
    );
    assert_eq!(doc.bodies().len(), 2);
    let (doc, report) = removal(json!([[2]]), true);
    assert_eq!(
        def_of(&doc, &report.items[4])["bodies"],
        json!([body_of(&report, 1), body_of(&report, 3)]),
        "{}",
        report.text()
    );
    assert_eq!(doc.bodies().len(), 1);
    // An item that made no face of any body.
    let (doc, report) = removal(json!([[0]]), false);
    assert_ne!(report.items[4].outcome, Outcome::Parametric);
    assert_eq!(doc.bodies().len(), 3);
    // Nothing is left to take away.
    let (_, report) = removal(json!([[1], [2], [3]]), true);
    assert_ne!(report.items[4].outcome, Outcome::Parametric);
}

#[test]
fn a_move_and_a_combine_name_their_bodies_by_their_makers() {
    let mut items = three_bodies();
    items.push(
        json!({"index": 4, "name": "Body-Move/Copy1", "objectType": "MoveFeature",
        "detail": {"inputEntities": [], "_bodies_by_makers": [[2]], "_copy": false,
            "transform": [[1.0, 0.0, 0.0, 5.0], [0.0, 1.0, 0.0, 0.0],
                          [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
            "definition": {"_type": "MoveFeatureFreeMoveDefinition"}}}),
    );
    items.push(
        json!({"index": 5, "name": "Combine1", "objectType": "CombineFeature",
        "detail": {"_bodies_by_makers": [[3], [1]], "operation": "JoinFeatureOperation",
                   "isKeepToolBodies": false}}),
    );
    let (doc, report) = replayed(items);
    let moved = def_of(&doc, &report.items[4]);
    assert_eq!(moved["type"], "move", "{}", report.text());
    assert_eq!(moved["bodies"], json!([body_of(&report, 2)]), "{moved}");
    assert_eq!(moved["transform"]["matrix"][0][3], 50.0, "{moved}");
    let combined = def_of(&doc, &report.items[5]);
    assert_eq!(combined["type"], "combine", "{}", report.text());
    assert_eq!(combined["target"], json!(body_of(&report, 3)), "{combined}");
    assert_eq!(
        combined["tools"],
        json!([body_of(&report, 1)]),
        "{combined}"
    );
}

#[test]
fn an_extrusion_runs_along_the_direction_the_file_names() {
    let mut slanted = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    slanted["detail"]["_direction"] = json!([0.0, 0.6, 0.8]);
    let (doc, report) = replayed(vec![rectangle_sketch(0), slanted]);
    let item = &report.items[1];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    let along: Vec<f64> =
        serde_json::from_value(def_of(&doc, item)["direction"].clone()).expect("a direction");
    for (a, b) in along.iter().zip([0.0, 0.6, 0.8]) {
        assert!((a - b).abs() < 1e-9, "{along:?}");
    }
}

#[test]
fn a_radius_level_at_both_ends_takes_the_models_own_law() {
    let block = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let (doc, _) = replayed(block.clone());
    let (a, b) = doc.bodies()[0].shape.edges[0].clone();
    let rounded = EdgeName::new(a, b).to_string();
    // The kernel gives this edge a middle (mm; 1 mm long), by which the
    // item names it (cm).
    let kernel = MockKernel::default();
    kernel
        .middles
        .borrow_mut()
        .insert(rounded.clone(), [20.0, 0.0, 10.0]);
    let edge = json!({"kind": "edge", "mid_point": [2.0, 0.0, 1.0], "length": 0.1});
    let mut items = block;
    items.push(
        json!({"index": 2, "name": "VarFillet1", "objectType": "FilletFeature",
        "detail": {"edgeSets": [{"_type": "VariableRadiusFilletEdgeSet", "edges": [edge],
            "radiusLaw": "level", "startRadius": param("d5", "2 mm", 0.2, "mm"),
            "endRadius": param("d6", "3 mm", 0.3, "mm")}]}}),
    );
    let (doc, report) = replayed_on(kernel, items);
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    let def = def_of(&doc, item);
    assert_eq!(def["sets"][0]["edges"], json!([rounded]), "{def}");
    assert_eq!(def["sets"][0]["size"]["type"], "variable", "{def}");
    assert!(def["sets"][0]["size"].get("law").is_none(), "{def}");
}

#[test]
fn a_hole_into_a_bore_goes_to_next() {
    let kernel = MockKernel::default();
    kernel.measures_selections.set(true);
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "Hole1", "objectType": "HoleFeature", "detail": {
            "holeType": "SimpleHoleType",
            "holeDiameter": param("d7", "8 mm", 0.8, "mm"),
            "tipAngle": param("d8", "180.0 deg", std::f64::consts::PI, "deg"),
            "isDefaultDirection": true,
            "extentDefinition": {"_type": "ToNextExtentDefinition"},
            "position": [2.0, 1.0, 1.0]
        }}),
    ];
    let (doc, report) = replayed_on(kernel, items);
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    let def = def_of(&doc, item);
    assert_eq!(def["extent"], json!({"type": "to_next"}), "{def}");
    assert_eq!(def["flat"], true, "{def}");
}

/// A hole on a construction plane is drilled against its decoded direction
/// whichever way the replay's plane faces: down from a plane halfway up the
/// box, and up into it from its foot, where the XY plane stands in for the
/// file's plane, also for one that faces down.
#[test]
fn a_hole_on_a_plane_goes_the_way_its_direction_tells() {
    for (height, normal, outward, flip) in [
        (0.5, 1.0, 1.0, false),
        (0.0, 1.0, -1.0, true),
        (0.0, -1.0, -1.0, true),
    ] {
        let kernel = MockKernel {
            face_listing: true,
            ..replay_kernel()
        };
        kernel.measures_selections.set(true);
        let plane = json!({"type": "Plane", "origin": [0.0, 0.0, height],
            "normal": [0.0, 0.0, normal], "uDirection": [1.0, 0.0, 0.0]});
        let items = vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 2, "name": "Hole1 plane", "objectType": "ConstructionPlane",
            "detail": {"geometry": plane, "definition": {
                "_type": "ConstructionPlaneOffsetDefinition",
                "offset": {"kind": "parameter", "value": 0.0, "unit": "cm"},
                "planarEntity": {"kind": "construction_plane", "origin": null,
                    "timeline_index": null, "geometry": plane}}}}),
            json!({"index": 3, "name": "Hole1", "objectType": "HoleFeature", "detail": {
                "holeType": "SimpleHoleType",
                "holeDiameter": param("d7", "8 mm", 0.8, "mm"),
                "tipAngle": param("d8", "180.0 deg", std::f64::consts::PI, "deg"),
                "extentDefinition": {"_type": "DistanceExtentDefinition",
                    "distance": param("d9", "5 mm", 0.5, "mm")},
                "holePositionDefinition": {"_type": "PlaneAndOffsetsHolePositionDefinition",
                    "planarEntity": {"kind": "construction_plane", "origin": null,
                        "timeline_index": 2}},
                "_ipt_direction": [0.0, 0.0, outward],
                "position": [2.0, 1.0, height]
            }}),
        ];
        let (doc, report) = replayed_on(kernel, items);
        let item = &report.items[3];
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
        let def = def_of(&doc, item);
        assert_eq!(def["placement"]["type"], "plane", "{def}");
        assert_eq!(
            def["flip"].as_bool().unwrap_or(false),
            flip,
            "height {height}, normal {normal}, outward {outward}: {def}"
        );
    }
}

/// A cut through all both ways of one body, its sketch in the plane that
/// body stands on: it has no material on one side, and the cut goes through
/// it alone, not through every body.
#[test]
fn a_cut_both_ways_from_a_body_s_foot_cuts_that_body_alone() {
    let mut cut = extrude(4, 0, "CutFeatureOperation", "d4");
    cut.as_object_mut().expect("an item").remove("_f3d");
    let detail = &mut cut["detail"];
    detail["participantBodies"] = json!([{"kind": "body", "objectType": "BRepBody",
        "_f3d": {"producer": 2, "body_index": 0}}]);
    detail["extentType"] = json!("TwoSidesFeatureExtentType");
    detail["hasTwoExtents"] = json!(true);
    for side in ["extentOne", "extentTwo"] {
        detail[side] = json!({"_type": "ThroughAllExtentDefinition"});
    }
    let mut items = three_bodies();
    items.push(cut);
    // (A kernel that measures bodies: the bodies the item names are kept
    // where the design has others, which are counted by their measures.)
    let (doc, report) = replayed_on(replay_kernel(), items);
    let item = &report.items[4];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    let def = def_of(&doc, item);
    assert_eq!(def["operation"], "cut", "{def}");
    assert_eq!(def["participants"], json!([body_of(&report, 2)]), "{def}");
    assert_eq!(def["extent"]["type"], "two_sides", "{def}");
}
