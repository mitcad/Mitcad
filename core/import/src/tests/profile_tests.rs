// SPDX-License-Identifier: MIT
//! Extrusion inputs: how the profile and the extent are chosen from the history, the decoded stream and measured regions, and approximate extrusions.

use super::*;
use mitcad_model_api::DocumentApi;

#[test]
fn the_history_chooses_the_profile() {
    // The file's design extruded the small rectangle; the decoder only
    // says "one profile of Sketch1", and the larger one is the first guess.
    let items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let full = timeline_dump(items.clone());
    // What the file has: the same sketch with the small rectangle extruded.
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items[..1].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": small}],
                               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&reference)],
        ..TestGeometry::default()
    };

    // Without the history the first guess is used, the larger rectangle.
    let mut doc = Document::new(replay_kernel());
    let report = import_design(&mut doc, &full, &mut NoGeometry, &Options::default());
    assert_eq!(report.items[1].outcome, Outcome::Parametric);
    assert_eq!(report.items[1].verified, None);
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    assert_ne!(def["def"]["profiles"][0]["region"], small);

    let mut doc = Document::new(replay_kernel());
    let report = import_design(&mut doc, &full, &mut geometry, &Options::default());
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(report.items[1].verified, Some(true));
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    assert_eq!(def["def"]["profiles"][0]["region"], small);
    assert_eq!(def["def"]["extent"]["distance"], "d2");
    assert_eq!(report.history.matched, 1);
    assert!(report.history.reached_end);
    assert_eq!(report.bodies.len(), 1);
    assert_eq!(report.bodies[0].volume_difference, Some(0.0));
}

#[test]
fn the_decoded_profile_loops_choose_the_profile() {
    // mitcad#96: the decoder lists the small rectangle's loop (the file's
    // curve ids with their geometry), so that even without a history the
    // import extrudes it, not the first guess (the larger one).
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(decoded_small_rectangle()),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(report.items[1].outcome, Outcome::Parametric);
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    assert_eq!(def["def"]["profiles"][0]["region"], small);
    assert_eq!(def["def"]["profiles"].as_array().unwrap().len(), 1);
}

/// Imports the decoded small rectangle's extrusion with the given stream
/// fields (and thin wall `(location, thickness)` of the detail): the
/// extrusion's definition and the provenance of its inputs (mitcad#186).
fn decoded_extrusion(raw: Value, thin: Option<(&str, &str)>) -> (Value, Option<InputProvenance>) {
    let mut items = decoded_small_rectangle();
    items[1]["_f3d"]["extrude"] = raw;
    if let Some((location, thickness)) = thin {
        let detail = &mut items[1]["detail"];
        detail["isThinExtrude"] = json!(true);
        detail["thinExtrudeWallLocationOne"] = json!(location);
        detail["thinExtrudeWallThicknessOne"] = param(thickness, "2 mm", 0.2, "mm");
    }
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    (def["def"].clone(), report.items[1].input_provenance)
}

#[test]
fn extrusions_with_every_input_in_the_stream_are_read() {
    // A one-sided distance whose stream carries every field: operation,
    // codes, start, a solid's thin-wall block and an exact profile
    // selection. The stored vector against the sketch's normal flips
    // nothing: the distance's sign gives the direction.
    let raw = |extra: Value| {
        let mut raw = json!({"operation_code": 4, "extent_a": 1, "extent_b": 2,
                             "direction": 1.0, "direction_vector": [0.0, 0.0, -1.0],
                             "flag": 0, "solid": true, "start": 0, "sides": [1, 0],
                             "thin": false, "thin_location": 0});
        for (key, value) in extra.as_object().unwrap() {
            raw[key] = value.clone();
        }
        raw
    };
    let (def, provenance) = decoded_extrusion(raw(json!({})), None);
    assert_ne!(def["flip"], true);
    assert_eq!(def["extent"]["type"], "distance");
    assert!(def.get("thin").is_none());
    assert_eq!(provenance, Some(InputProvenance::Read));
    // The same stream without the side kinds, the start or the thin-wall
    // block leaves an input open: not read.
    for missing in ["sides", "start", "thin"] {
        let mut value = raw(json!({}));
        value.as_object_mut().unwrap().remove(missing);
        let (_, provenance) = decoded_extrusion(value, None);
        assert_ne!(provenance, Some(InputProvenance::Read), "{missing}");
    }
    // A thin wall: the file's side one lies inside the profile, the
    // model's side one outside, so the sides swap; the centre stays.
    for (file, model) in [("Side1", "side2"), ("Center", "center"), ("Side2", "side1")] {
        let location = match file {
            "Side1" => 0,
            "Center" => 1,
            _ => 2,
        };
        let (def, provenance) = decoded_extrusion(
            raw(json!({"thin": true, "thin_location": location})),
            Some((file, "d4")),
        );
        assert_eq!(def["thin"]["location"], model, "{file}");
        assert_eq!(provenance, Some(InputProvenance::Read), "{file}");
    }
    // A thin extrusion the stream does not mark as one is no read input.
    let (_, provenance) = decoded_extrusion(raw(json!({"thin": null})), Some(("Side1", "d4")));
    assert_ne!(provenance, Some(InputProvenance::Read));
}

/// A surface extrusion (`isSolid` false, mitcad#455) comes in as the
/// extrusion with `surface` set: a new surface body of the region's walls.
#[test]
fn a_surface_extrusion_comes_in_as_a_surface() {
    let mut items = decoded_small_rectangle();
    items[1]["detail"]["isSolid"] = json!(false);
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    assert_eq!(def["def"]["surface"], true, "{def}");
    assert_eq!(def["def"]["operation"], "new_body");
    let bodies = doc.bodies();
    assert_eq!(bodies.len(), 1);
    let shape = doc.body_shape(bodies[0].uid).unwrap();
    assert_eq!(
        doc.kernel().body_kind(shape).unwrap(),
        mitcad_model::BodyKind::Sheet
    );
}

/// A one-sided extrusion through all of the decoded small rectangle, after a
/// first one that makes a body: its direction follows the flag byte of the
/// stream (the API reference dumps' `isPositiveDirection`: 0 along the
/// sketch's normal, 1 against it), also where the stored vector says the
/// other way, and the extent is read.
#[test]
fn through_all_direction_follows_the_flag_byte() {
    let import_through_all = |flag: Option<u32>, positive: Option<bool>, two_sided: bool| {
        let mut items = decoded_small_rectangle();
        // The body lies on the side the through-all extrusion goes to.
        let down = if flag == Some(1) { -1.0 } else { 1.0 };
        items[1]["_f3d"]["extrude"] = json!({"operation_code": 4, "direction": down,
                                             "direction_vector": [0.0, 0.0, down]});
        let mut second = items[1].clone();
        second["index"] = json!(2);
        second["name"] = json!("Extrude2");
        // A cut of the first body (the stored vector says the other way).
        let mut raw = json!({"operation_code": 2, "extent_a": 1, "extent_b": 0,
                             "direction": 1.0, "direction_vector": [0.0, 0.0, -down],
                             "solid": true, "start": 0, "sides": [4, 0],
                             "thin": false, "thin_location": 0});
        if let Some(flag) = flag {
            raw["flag"] = json!(flag);
        }
        second["_f3d"]["extrude"] = raw;
        second["detail"]["operation"] = json!("CutFeatureOperation");
        second["detail"]["participantBodies"] = json!([{"kind": "body", "objectType": "BRepBody",
                    "_f3d": {"producer": 1, "body_index": 0}}]);
        let mut extent = json!({"_type": "ThroughAllExtentDefinition"});
        if let Some(positive) = positive {
            extent["isPositiveDirection"] = json!(positive);
        }
        second["detail"]["extentOne"] = extent;
        if two_sided {
            // Side one through all, side two a distance: the codes 4 and 1.
            second["_f3d"]["extrude"]["sides"] = json!([4, 1]);
            second["detail"]["extentType"] = json!("TwoSidesFeatureExtentType");
            second["detail"]["hasTwoExtents"] = json!(true);
            second["detail"]["extentTwo"] = json!({"_type": "DistanceExtentDefinition",
                "distance": param("d9", "1 mm", 0.1, "mm"), "isSymmetric": false});
        }
        items.push(second);
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &timeline_dump(items));
        (
            report.items[2].outcome,
            doc,
            report.items[2].input_provenance,
        )
    };
    let def_of = |doc: &Document<MockKernel>| -> Value {
        let def: Value =
            serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap())
                .unwrap();
        def["def"].clone()
    };
    // Flag 0: along the normal; flag 1: against it.
    let (outcome, doc, provenance) = import_through_all(Some(0), Some(true), false);
    assert_eq!(outcome, Outcome::Parametric);
    let def = def_of(&doc);
    assert_eq!(def["extent"]["type"], "through_all");
    assert_ne!(def["extent"]["both_sides"], true);
    assert_ne!(def["flip"], true);
    assert_eq!(provenance, Some(InputProvenance::Read));
    let (outcome, doc, provenance) = import_through_all(Some(1), Some(false), false);
    assert_eq!(outcome, Outcome::Parametric);
    assert_eq!(def_of(&doc)["flip"], true);
    assert_eq!(provenance, Some(InputProvenance::Read));
    // Without the flag byte the side is a guess: with no history to check
    // it the item is left out.
    let (outcome, _, _) = import_through_all(None, None, false);
    assert_eq!(outcome, Outcome::Skipped);
    // Side one through all and side two a distance: side one goes the
    // way the flag says, and the extent is read.
    for (flag, positive, against) in [(0, true, false), (1, false, true)] {
        let (outcome, doc, provenance) = import_through_all(Some(flag), Some(positive), true);
        assert_eq!(outcome, Outcome::Parametric, "{flag}");
        let def = def_of(&doc);
        assert_eq!(def["extent"]["type"], "two_sides", "{def}");
        assert_eq!(def["flip"] == json!(true), against, "{def}");
        assert_eq!(provenance, Some(InputProvenance::Read), "{flag}");
    }
}

/// Imports the extrusion of the decoded small rectangle against a history
/// whose state is the extrusion of `region` (mitcad#181): its outcome, the
/// region it took and how many times regions were probed.
fn decoded_against_history(region: &str) -> (Outcome, Value, usize) {
    let items = decoded_small_rectangle();
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items[..1].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&reference)],
        items: HashMap::from([(1, 1)]),
        ..TestGeometry::default()
    };
    let kernel = replay_kernel();
    let probes = Arc::clone(&kernel.probes);
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    (
        report.items[1].outcome,
        def["def"]["profiles"].clone(),
        probes.load(std::sync::atomic::Ordering::SeqCst),
    )
}

#[test]
fn decoded_profiles_that_give_the_state_are_taken_without_probing_the_others() {
    // mitcad#181: the decoded profiles' definitions are tried on their own
    // first; the regions the history suggests (found by probing the next
    // states, seconds on large bodies) only when those give no state.
    let small = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";
    let (outcome, profiles, probes) = decoded_against_history(small);
    assert_eq!(outcome, Outcome::Parametric);
    assert_eq!(profiles, json!([{"sketch": "F1", "region": small}]));
    assert_eq!(probes, 0);
}

#[test]
fn decoded_profiles_that_give_no_state_bring_in_the_other_regions() {
    // The file extruded the large rectangle where the decoder read the
    // small one: the other sets of regions come in and give the state.
    let large = "r{c9[c12,c10],c10[c9,c11],c11[c10,c12],c12[c11,c9]}";
    let (outcome, profiles, probes) = decoded_against_history(large);
    assert_eq!(outcome, Outcome::Parametric);
    assert_eq!(profiles, json!([{"sketch": "F1", "region": large}]));
    assert!(probes > 0);
}

#[test]
fn an_external_dump_replays_with_profiles_matched_by_area_and_centroid() {
    // An external dump (SCHEMA.md, made by a test producer):
    // a 20 x 10 mm rectangle with a construction circle, extruded
    // 10 mm, and a construction plane.
    let text = include_str!("../../../f3d/tests/data/external_dump_box.json");
    let dump = Dump::from_json(text).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(&mut doc, &dump, &mut NoGeometry, &Options::default());
    let sketch = &report.items[0];
    assert_eq!(sketch.outcome, Outcome::Parametric, "{}", report.text());
    let extrude = &report.items[1];
    assert_eq!(extrude.object_type, "ExtrudeFeature");
    assert_eq!(extrude.outcome, Outcome::Parametric, "{}", report.text());
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    // The rectangle's region, not the circle's (construction).
    assert_eq!(def["def"]["profiles"].as_array().unwrap().len(), 1);
    assert_eq!(def["def"]["extent"]["distance"], "d2");
    let FeatureDef::Sketch(s) = &doc.feature(FeatureUid(1)).unwrap().def else {
        panic!("a sketch");
    };
    assert!(s.entities.iter().any(|e| e.construction));
    assert_eq!(doc.bodies().len(), 1);
}

#[test]
fn a_measured_profile_may_be_a_union_of_regions() {
    // One profile of both rectangles' area (10 cm²) and centroid: no
    // region of the sketch has them, the two together do.
    let mut feature = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    feature["detail"]["profile"][0]["area"] = json!(10.0);
    feature["detail"]["profile"][0]["centroid"] = json!([2.7, 1.0, 0.0]);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &timeline_dump(vec![two_rectangles(0), feature]));
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    assert_eq!(
        def["def"]["profiles"].as_array().map(Vec::len),
        Some(2),
        "{def}"
    );
}

#[test]
fn selected_boundaries_take_the_regions_inside_them() {
    // Lines across a sketch cut it into six squares of 1 cm² alike; the
    // file selected a boundary round four of them and one round two, which
    // share a square (mitcad#6194): the five squares inside them, each
    // once. The squares' areas alone tell no four of them apart.
    let line = |id: usize, a: [f64; 2], b: [f64; 2]| {
        let p = |k: usize, at: [f64; 2]| json!({"id": format!("p{}", 2 * id + k), "xyz": [at[0], at[1], 0.0]});
        (
            [p(0, a), p(1, b)],
            json!({"id": format!("c{id}"), "type": "SketchLine",
                   "startSketchPoint": format!("p{}", 2 * id),
                   "endSketchPoint": format!("p{}", 2 * id + 1)}),
        )
    };
    let lines: Vec<_> = (0..4)
        .map(|x| ([f64::from(x), 0.0], [f64::from(x), 2.0]))
        .chain((0..3).map(|y| ([0.0, f64::from(y)], [3.0, f64::from(y)])))
        .enumerate()
        .map(|(id, (a, b))| line(id, a, b))
        .collect();
    let mut sketch = two_rectangles(0);
    sketch["detail"]["points"] = lines.iter().flat_map(|l| l.0.clone()).collect();
    sketch["detail"]["curves"] = lines.iter().map(|l| l.1.clone()).collect();
    let selected = |low: [f64; 2], high: [f64; 2]| {
        json!({"kind": "profile", "sketch": "Sketch1", "sketch_timeline_index": 0,
               "area": (high[0] - low[0]) * (high[1] - low[1]),
               "centroid": [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, 0.0],
               "_ipt_loops": [[low, [high[0], low[1]], high, [low[0], high[1]]]]})
    };
    let mut feature = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    feature["detail"]["profile"] = json!([
        selected([0.0, 0.0], [2.0, 2.0]),
        selected([1.0, 0.0], [3.0, 1.0])
    ]);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &timeline_dump(vec![sketch, feature]));
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    // The regions it took: the sketch's five squares inside the boundaries,
    // each once, without the one at (2.5, 1.5) cm.
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    let taken: std::collections::BTreeSet<&str> = def["def"]["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["region"].as_str().unwrap())
        .collect();
    assert_eq!(def["def"]["profiles"].as_array().unwrap().len(), 5);
    let output = doc.sketch_output(FeatureUid(1)).unwrap();
    assert_eq!(output.region_info.len(), 6);
    for r in &output.region_info {
        let outside = r.centroid[0] > 20.0 && r.centroid[1] > 10.0;
        assert_eq!(
            taken.contains(r.profile.key.to_string().as_str()),
            !outside,
            "{:?}",
            r.centroid
        );
    }
}

#[test]
fn prisms_bound_the_change_of_extrusions() {
    let extrude = |extent: Value| Candidate {
        core: CandidateCore::new(json!({"type": "extrude", "extent": extent, "operation": "cut"})),
        note: None,
        guess: true,
        predicted: Some(-100.0),
        input_provenance: crate::InputProvenance::Unknown,
        first: false,
    };
    assert!(bounded(&extrude(
        json!({"type": "distance", "distance": "d1"})
    )));
    let tapered = json!({"type": "two_sides", "side1": {"type": "distance", "taper": "d2"},
                         "side2": {"type": "distance"}});
    assert!(!bounded(&extrude(tapered)));
    assert!(!bounded(&extrude(
        json!({"type": "to_object", "object": {}})
    )));
    // A cut of at most 100 mm³ can remove 90 but not 120.
    assert!(can_change(-100.0, -90.0) && !can_change(-100.0, -120.0));
    assert!(can_change(-100.0, 50.0) && can_change(-100.0, 0.0));
}

#[test]
fn joins_that_remove_material_are_not_taken() {
    let sig = |volume: f64| Sig {
        volume,
        area: 10.0,
        center: [0.0; 3],
        faces: 6,
    };
    let feature = |operation: &str| {
        Candidate::new(json!({"type": "extrude", "operation": operation, "extent": {}}))
    };
    let (join, cut) = (feature("join"), feature("cut"));
    assert!(implausible(&join, &[sig(100.0)], &[sig(99.0)]));
    assert!(!implausible(&join, &[sig(100.0)], &[sig(101.0)]));
    assert!(implausible(&cut, &[sig(100.0)], &[sig(101.0)]));
    assert!(!implausible(&cut, &[sig(100.0)], &[sig(99.0)]));
    // Bodies joined into one hold their overlap once.
    assert!(!implausible(&join, &[sig(100.0), sig(50.0)], &[sig(140.0)]));
}

/// Extrude1 of [`SMALL`] imported on a kernel whose extrusions come out
/// 3e-4 larger than the file's (as regions next to the file's would), which
/// lists new faces with `lists_new_faces` (so it can tell that the larger
/// body's faces lie on the file's within the geometric tolerance).
fn approximate_extrusion(lists_new_faces: bool) -> (DesignReport, Document<MockKernel>) {
    let items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let file = reference(vec![extrusion_of(SMALL)]);
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&file)],
        items: HashMap::from([(1, 1)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(MockKernel {
        skew: true,
        lists_new_faces,
        ..replay_kernel()
    });
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    (report, doc)
}

#[test]
fn an_approximate_extrusion_keeps_its_body_within_the_tolerance() {
    // The closest extrusion is kept. Its body's faces lie on the file's
    // within the geometric tolerance: it was imported correctly and stays
    // (mitcad#285), no base feature replaces it.
    let (report, doc) = approximate_extrusion(true);
    let text = report.text();
    assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
    assert_eq!(report.items[1].verified, Some(true));
    assert!(
        !doc.features().any(|f| matches!(f.def, FeatureDef::Base(_))),
        "{text}"
    );
    assert!(
        !report
            .warnings
            .iter()
            .any(|w| w.contains("brings the bodies")),
        "{text}"
    );
    assert_eq!(report.bodies.len(), 1);
    assert!(
        report.bodies[0]
            .mitcad
            .as_deref()
            .is_some_and(|m| m.starts_with("F2.b0")),
        "{text}"
    );
}

#[test]
fn an_approximate_extrusion_does_not_carry_its_difference() {
    // Where the kernel cannot tell the extrusion's faces to lie on the
    // file's, its body differs: a base feature brings that body to the
    // file's state after it, so that the final bodies are the stored ones
    // exactly. (Before mitcad#285 this happened to a body within the
    // tolerance too, as above.)
    let (report, doc) = approximate_extrusion(false);
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(report.items[1].verified, Some(true));
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    assert_eq!(def["def"]["profiles"][0]["region"], SMALL);
    // The base feature after it, and the stored body exactly.
    assert!(
        matches!(
            doc.feature(FeatureUid(3)).map(|f| &f.def),
            Some(FeatureDef::Base(_))
        ),
        "{}",
        report.text()
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("brings the bodies that differ to the file's state after Extrude1")),
        "{}",
        report.text()
    );
    assert_eq!(report.bodies.len(), 1);
    assert_eq!(report.bodies[0].volume_difference, Some(0.0));
    // A difference the bodies carry from an approximate item before is not
    // the item's own.
    assert!(introduced(3e-4, 0.0) && !introduced(3e-4, 3e-4) && introduced(6e-4, 3e-4));
    assert!(!introduced(5e-6, 0.0));
    // A closer extrusion takes an approximate one's place; a fillet only
    // when it comes closer by a quarter.
    let fillet = Candidate::new(json!({"type": "fillet", "body": "F2.b0", "sets": []}));
    let extrude = Candidate::new(json!({"type": "extrude"}));
    assert!(closer(&extrude, 4.0e-4, 4.4e-4) && !closer(&fillet, 4.0e-4, 4.4e-4));
    assert!(closer(&fillet, 5.2e-6, 1.0e-5) && !closer(&extrude, 5e-4, 4.4e-4));
    // A fillet or chamfer whose faces lie on its state looks for no closer
    // definition (mitcad#4841); one whose faces were not found on it, and
    // an extrusion (its faces asked on their own, mitcad#658), still do.
    let chamfer = Candidate::new(json!({"type": "chamfer", "body": "F2.b0", "sets": []}));
    assert!(settled_by_faces(&fillet, true) && settled_by_faces(&chamfer, true));
    assert!(!settled_by_faces(&fillet, false) && !settled_by_faces(&extrude, true));
}

/// An extrusion of the stream decoder with its raw extent codes and
/// direction vector, without an extent of its own unless `distance`.
fn stream_extrude(index: i64, operation: &str, raw: Value, distance: Option<&str>) -> Value {
    let mut item = extrude(index, 0, operation, "d2");
    item["_f3d"]["extrude"] = raw;
    let detail = item["detail"].as_object_mut().unwrap();
    detail.remove("extentType");
    match distance {
        Some(d) => detail["extentOne"]["distance"] = param(d, "10 mm", 1.0, "mm"),
        None => {
            detail.remove("extentOne");
        }
    }
    item
}

#[test]
fn stream_extent_codes_and_direction_vector_choose_the_extent() {
    // Without a history only the first definition that is not a guess (of
    // the last item).
    let last = |items: Vec<Value>| {
        let n = items.len();
        let dump = timeline_dump(items);
        let mut doc = Document::new(MockKernel::default());
        let report = import(&mut doc, &dump);
        // (The sketch is partial: its polygon constraint is left out.)
        assert!(
            report.items[1..]
                .iter()
                .all(|i| i.outcome == Outcome::Parametric),
            "{}",
            report.text()
        );
        let def: Value = serde_json::from_str(
            &doc.query(&format!(r#"{{"query": "feature", "uid": "F{n}"}}"#))
                .unwrap(),
        )
        .unwrap();
        def["def"].clone()
    };
    let new_body = "NewBodyFeatureOperation";
    let first = |raw: Value, distance: Option<&str>| {
        last(vec![
            rectangle_sketch(0),
            stream_extrude(1, new_body, raw, distance),
        ])
    };
    // The vector against the sketch's normal flips it, whatever the first
    // ±1 of the stream says.
    let def = first(
        json!({"operation_code": 4, "extent_a": 1, "extent_b": 2, "direction": 1.0,
               "direction_vector": [0.0, 0.0, -1.0]}),
        Some("d2"),
    );
    assert_eq!(def["extent"]["type"], "distance");
    assert_eq!(def["flip"], true);
    let def = first(
        json!({"operation_code": 4, "extent_a": 1, "extent_b": 2, "direction": -1.0,
               "direction_vector": [0.0, 0.0, 1.0]}),
        Some("d2"),
    );
    assert_ne!(def["flip"], true);
    // A vector oblique to the sketch's normal tells no side: along the
    // normal (mitcad#104).
    let def = first(
        json!({"operation_code": 4, "extent_a": 1, "extent_b": 2,
               "direction_vector": [0.0, 0.6, -0.8]}),
        Some("d2"),
    );
    assert_ne!(def["flip"], true);
    // Code 3: symmetric, a half each way.
    let def = first(
        json!({"operation_code": 4, "extent_a": 3, "extent_b": 2,
               "direction_vector": [0.0, 0.0, 1.0]}),
        Some("d2"),
    );
    assert_eq!(def["extent"]["type"], "symmetric");
    assert_ne!(def["extent"]["full_length"], true);
    // One side through all (code 0) of a block below the sketch: the
    // stored vector points away from the extrusion.
    let def = last(vec![
        rectangle_sketch(0),
        stream_extrude(
            1,
            new_body,
            json!({"operation_code": 4, "extent_a": 1, "extent_b": 2,
                   "direction_vector": [0.0, 0.0, -1.0]}),
            Some("d2"),
        ),
        stream_extrude(
            2,
            "CutFeatureOperation",
            json!({"operation_code": 2, "extent_a": 1, "extent_b": 0,
                   "direction_vector": [0.0, 0.0, 1.0]}),
            None,
        ),
    ]);
    assert_eq!(def["extent"]["type"], "through_all");
    assert_eq!(def["flip"], true);
}

/// A symmetric extent's length from the stream decoder (mitcad#96): tried
/// first, without a history the only one.
#[test]
fn decoded_symmetric_length_comes_first() {
    for full in [true, false] {
        let dump = timeline_dump(vec![
            rectangle_sketch(0),
            stream_extrude(
                1,
                "NewBodyFeatureOperation",
                json!({"operation_code": 4, "extent_a": 3, "extent_b": 2,
                       "direction_vector": [0.0, 0.0, 1.0], "full_length": full}),
                Some("d2"),
            ),
        ]);
        let mut doc = Document::new(MockKernel::default());
        import(&mut doc, &dump);
        let def: Value =
            serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap())
                .unwrap();
        assert_eq!(def["def"]["extent"]["type"], "symmetric");
        let length = def["def"]["extent"]["full_length"].as_bool();
        assert_eq!(length.unwrap_or(false), full);
    }
}

/// A two-sided extrusion with both sides up to faces the replay does not
/// have (mitcad#104): each side goes up to its face's plane, side one
/// towards the side of the sketch its face lies on.
#[test]
fn two_sided_extrusion_goes_up_to_both_decoded_planes() {
    let face = |z: f64| {
        json!({"kind": "face", "objectType": "BRepFace",
               "point_on_face": [1.0, 1.0, z],
               "geometry": {"type": "Plane", "origin": [0.0, 0.0, z], "normal": [0.0, 0.0, 1.0]},
               "_f3d": {"recipe": "bounded_face", "entities": [[{"tag": "9", "ops": [5]}]]}})
    };
    let mut item = stream_extrude(
        1,
        "NewBodyFeatureOperation",
        json!({"operation_code": 4, "extent_a": 2, "extent_b": 1, "flag": 0,
               "direction_vector": [0.0, 0.0, 1.0], "slot_roles": [17, 17, 65]}),
        None,
    );
    item["detail"]["extentType"] = json!("TwoSidesFeatureExtentType");
    item["detail"]["extentOne"] =
        json!({"_type": "ToEntityExtentDefinition", "entity": face(-0.3)});
    item["detail"]["extentTwo"] = json!({"_type": "ToEntityExtentDefinition", "entity": face(0.5)});
    let dump = timeline_dump(vec![rectangle_sketch(0), item]);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap()).unwrap();
    let extent = &def["def"]["extent"];
    assert_eq!(extent["type"], "two_sides", "{def}");
    let origin = |side: &str| extent[side]["object"]["plane"]["origin"][2].as_f64();
    assert_eq!((origin("side1"), origin("side2")), (Some(-3.0), Some(5.0)));
    assert_eq!(def["def"]["flip"], true);
}

/// A two-sided extrusion up to two objects is read when the stream gives
/// its side codes and start, side one's code and side two's block of the
/// object (its nearest-solution byte), and the direction follows the side
/// of the sketch side one's object lies on.
#[test]
fn two_sides_up_to_objects_are_read_with_the_second_objects_block() {
    let face = |z: f64| {
        json!({"kind": "face", "objectType": "BRepFace",
               "point_on_face": [1.0, 1.0, z],
               "geometry": {"type": "Plane", "origin": [0.0, 0.0, z], "normal": [0.0, 0.0, 1.0]},
               "_f3d": {"recipe": "bounded_face", "entities": [[{"tag": "9", "kind": 0, "ops": [5]}]]}})
    };
    let provenance = |second_minimum: Option<bool>| {
        let mut items = decoded_small_rectangle();
        let mut item = stream_extrude(
            1,
            "NewBodyFeatureOperation",
            json!({"operation_code": 4, "extent_a": 2, "extent_b": 1, "flag": 0,
                   "direction_vector": [0.0, 0.0, 1.0], "slot_roles": [17, 17, 65],
                   "solid": true, "start": 0, "sides": [2, 0],
                   "thin": false, "thin_location": 0}),
            None,
        );
        item["detail"]["extentType"] = json!("TwoSidesFeatureExtentType");
        let one = json!({"_type": "ToEntityExtentDefinition", "entity": face(-0.3),
                             "isMinimumSolution": false});
        let mut two = json!({"_type": "ToEntityExtentDefinition", "entity": face(0.5)});
        if let Some(m) = second_minimum {
            two["isMinimumSolution"] = json!(m);
        }
        item["detail"]["extentOne"] = one;
        item["detail"]["extentTwo"] = two;
        let mut doc = Document::new(replay_kernel());
        item["detail"]["_f3d_profile_loops"] = items[1]["detail"]["_f3d_profile_loops"].clone();
        items[1] = item;
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        assert_eq!(
            report.items[1].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
        report.items[1].input_provenance
    };
    assert_eq!(provenance(Some(false)), Some(InputProvenance::Read));
    assert_ne!(provenance(None), Some(InputProvenance::Read));
}

/// An extrusion up to a vertex (mitcad#1329): the vertex comes in by the
/// faces that meet there, and the extrusion goes up to the point, the
/// plane through it parallel to its sketch, and builds.
#[test]
fn an_extrusion_up_to_a_vertex_comes_in_up_to_the_point() {
    let block = || {
        vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]
    };
    // The block's top face as the replay names it: the only face of the
    // mock's block through its top corner whose plane it knows.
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
    // A second extrusion of the rectangle up to the block's corner at
    // (4, 0, 1) cm.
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
        .insert(vertex.clone(), [40.0, 0.0, 10.0]);
    let report = import(&mut doc, &timeline_dump(items));
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap()).unwrap();
    assert_eq!(def["def"]["extent"]["type"], "to_object", "{def}");
    assert_eq!(
        def["def"]["extent"]["object"],
        json!({"type": "point", "point": {"body": "F2.b0", "vertex": vertex}}),
        "{def}"
    );
    // The corner lies along the sketch's normal.
    assert!(!def["def"]["flip"].as_bool().unwrap_or(false), "{def}");
    assert_eq!(doc.status(FeatureUid(3)).and_then(|s| s.error()), None);
    assert!(doc.body_shape(BodyUid::new(FeatureUid(3), 0)).is_some());
}

/// An extrusion that starts from a curved face (mitcad#1848, GitHub #341):
/// letters on a second sketch cut from a cylinder's side with Start From
/// Object on the cylindrical face come in as a feature that starts from
/// that face, not as the file's bodies.
#[test]
fn an_extrusion_from_a_cylindrical_face_comes_in_as_a_feature() {
    let kernel = || MockKernel {
        face_listing: true,
        ..replay_kernel()
    };
    let mut items = vec![
        circle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let side = reference.bodies()[0]
        .shape
        .faces
        .iter()
        .find(|f| f.role == "side")
        .cloned()
        .expect("the cylinder's side");
    // Sketch3: the letters (a rectangle stands for them), without a
    // dimension.
    let mut letters = rectangle_sketch(2);
    letters["detail"]
        .as_object_mut()
        .unwrap()
        .remove("dimensions");
    items.push(letters);
    let mut cut = extrude(3, 2, "CutFeatureOperation", "d5");
    cut["detail"]["profile"] =
        json!([{"kind": "profile", "sketch": "Sketch3", "sketch_timeline_index": 2}]);
    cut["detail"]["startExtent"] = json!({"_type": "FromEntityStartDefinition",
        "entity": {"kind": "face", "objectType": "BRepFace", "geometry": {"type": "Cylinder"},
                   "point_on_face": face_point(&side).map(|x| x / 10.0)}});
    items.push(cut);
    let mut doc = Document::new(kernel());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F4"}"#).unwrap()).unwrap();
    assert_eq!(def["def"]["operation"], "cut", "{def}");
    assert_eq!(
        def["def"]["start"],
        json!({"type": "object",
               "object": {"type": "face", "body": "F2.b0", "face": side.to_string()}}),
        "{def}"
    );
    assert_eq!(doc.status(FeatureUid(4)).and_then(|s| s.error()), None);
    let asked = doc.kernel().specs.borrow().clone();
    assert!(
        asked
            .iter()
            .any(|s| s.contains(&format!("from object face {side} extend true"))),
        "{asked:?}"
    );
}

/// An extrusion whose profiles the file takes from two sketches on one
/// plane (mitcad#3770: a cut of a hinge slot drawn in each of two
/// sketches). The decoder names the last profile source's sketch and lists
/// the first source's loops, and since mitcad#3770 each source's sketch and
/// loops (`_f3d_profile_sources`): the extrusion's profile is the small
/// rectangle of each sketch, as one profile of their curves
/// (`profile_curves`), the named sketch first.
#[test]
fn profiles_of_two_sketches_come_in_as_one_profile_of_their_curves() {
    let items = decoded_small_rectangle();
    let loops = items[1]["detail"]["_f3d_profile_loops"].clone();
    // The second sketch: the same rectangles 3 cm further along y.
    let mut second = items[0].clone();
    second["index"] = json!(1);
    second["name"] = json!("Sketch2");
    for p in second["detail"]["points"].as_array_mut().unwrap() {
        p["xyz"][1] = json!(p["xyz"][1].as_f64().unwrap() + 3.0);
    }
    for c in second["detail"]["curves"].as_array_mut().unwrap() {
        for end in ["startPoint", "endPoint"] {
            c["geometry"][end][1] = json!(c["geometry"][end][1].as_f64().unwrap() + 3.0);
        }
    }
    let mut extrusion = extrude(2, 1, "NewBodyFeatureOperation", "d2");
    extrusion["detail"]["profile"][0]["sketch"] = json!("Sketch2");
    extrusion["detail"]["_f3d_profile_loops"] = loops.clone();
    extrusion["detail"]["_f3d_profile_sources"] = json!([
        {"sketch": "Sketch1", "sketch_timeline_index": 0, "loops": loops},
        {"sketch": "Sketch2", "sketch_timeline_index": 1, "loops": loops}
    ]);
    let items = vec![items[0].clone(), second, extrusion];
    let mut doc = Document::new(replay_kernel());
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
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap()).unwrap();
    let small = json!(["c13", "c14", "c15", "c16"]);
    assert_eq!(
        def["def"]["profile_curves"],
        json!([{"sketch": "F2", "curves": small}, {"sketch": "F1", "curves": small}]),
        "{def}"
    );
    assert!(def["def"].get("profiles").is_none(), "{def}");
    assert_eq!(def["def"]["extent"]["distance"], "d2", "{def}");
    assert_eq!(doc.status(FeatureUid(3)).and_then(|s| s.error()), None);
}

/// A revolve with two side angles (mitcad#3975): the rectangle (10, 0) to
/// (20, 30) mm beside a centre line from the origin up the Y axis, turned
/// 60 degrees to the first side and 30 to the second. The file's dump.
fn two_sided_revolve_dump(with_revolve: bool) -> Dump {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let line = |id: &str, a: &str, b: &str, centre: bool| {
        json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b,
               "isCenterLine": centre})
    };
    let sketch = json!({
        "index": 0, "name": "Section", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", 0.0, 0.0), p("p1", 1.0, 0.0), p("p2", 2.0, 0.0),
                       p("p3", 2.0, 3.0), p("p4", 1.0, 3.0), p("p5", 0.0, 3.0)],
            "curves": [line("c0", "p1", "p2", false), line("c1", "p2", "p3", false),
                       line("c2", "p3", "p4", false), line("c3", "p4", "p1", false),
                       line("c4", "p0", "p5", true)]
        }
    });
    let (sixty, thirty) = (std::f64::consts::FRAC_PI_3, std::f64::consts::FRAC_PI_6);
    let revolve = json!({
        "index": 1, "name": "Revolve1", "objectType": "RevolveFeature",
        "detail": {
            "operation": "NewBodyFeatureOperation",
            "profile": [{"kind": "profile", "sketch": "Section", "sketch_timeline_index": 0}],
            "axis": {"kind": "sketch_entity", "objectType": "SketchLine", "sketch": "Section",
                     "sketch_timeline_index": 0, "id": "c4"},
            "extentDefinition": {"_type": "TwoSidesAngleExtentDefinition",
                                 "angleOne": param("d1", "60 deg", sixty, "deg"),
                                 "angleTwo": param("d2", "30 deg", thirty, "deg")},
            "isSolid": true
        }
    });
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "test.f3d"},
        "parameters": {"model": [
            {"name": "d1", "expression": "60 deg", "value": sixty, "unit": "deg"},
            {"name": "d2", "expression": "30 deg", "value": thirty, "unit": "deg"}
        ]},
        "timeline": {"items": if with_revolve { vec![sketch, revolve] } else { vec![sketch] }}
    }))
}

/// The revolve's definition as the import made it.
fn revolve_def(doc: &Document<MockKernel>, report: &DesignReport) -> Value {
    item_def(doc, report, 1)
}

/// The definition of the feature the timeline item `item` came in as.
fn item_def(doc: &Document<MockKernel>, report: &DesignReport, item: usize) -> Value {
    let uid = report.items[item].features.first().expect("a feature");
    let value: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    value["def"].clone()
}

/// The file's first side turns the way MitCad counts as negative about the
/// axis line (mitcad#3975, the reference model fell back): its first angle
/// is MitCad's second, tried first; where the history holds the turn in the
/// file's order, that order, the guess after it, gives the state.
#[test]
fn a_two_sided_revolve_turns_its_first_angle_the_files_way() {
    // Without history the first candidate comes in: the file's way.
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &two_sided_revolve_dump(true),
        &mut NoGeometry,
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
    let first = revolve_def(&doc, &report);
    assert_eq!(first["axis"]["sketch"], "F1", "{first}");
    assert_eq!(
        first["extent"],
        json!({"type": "two_sides", "angle1": "d2", "angle2": "d1"}),
        "{first}"
    );
    // A history state turned in the file's order: the second candidate.
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &two_sided_revolve_dump(false),
        &mut NoGeometry,
        &Options::default(),
    );
    // (By the parameters' names, as the import gives them: π/3 as a
    // number in the definition turned 1.0471975511965979 rad, a few units
    // in the last place off the parameter's, and the mock's print of the
    // turn holds every digit.)
    let mut def = first.clone();
    def["extent"] = json!({"type": "two_sides", "angle1": "d1", "angle2": "d2"});
    add(&mut reference, def);
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&reference)],
        items: HashMap::from([(1, 1)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(
        &mut doc,
        &two_sided_revolve_dump(true),
        &mut geometry,
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
    assert_eq!(
        revolve_def(&doc, &report)["extent"],
        json!({"type": "two_sides", "angle1": "d1", "angle2": "d2"}),
        "{text}"
    );
}

/// A surface extrusion (`isSolid` false) of an open chain of sketch lines
/// whose profile names those lines (mitcad#4429): the curves are the file's,
/// exactly, and with the stream's operation, start and extent its inputs are
/// read. A profile that names no curve takes the sketch's curves as a guess:
/// inferred.
#[test]
fn a_surface_extrusion_along_the_curves_its_profile_names_is_read() {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b});
    let chain = json!({
        "index": 0, "name": "Sketch1", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", 3.0, 0.5), p("p1", 1.5, 1.5), p("p2", 0.5, 1.5)],
            "curves": [line("c0", "p0", "p1"), line("c1", "p1", "p2")]
        }
    });
    let curve = |id: &str| {
        json!({"_type": "PathEntity", "entity": {"kind": "sketch_entity",
               "objectType": "SketchLine", "sketch_timeline_index": 0, "id": id}})
    };
    let run = |profile: Value| {
        let mut surface = extrude(1, 0, "NewBodyFeatureOperation", "d2");
        surface["detail"]["profile"] = profile;
        surface["detail"]["isSolid"] = json!(false);
        surface["_f3d"]["extrude"] = json!({"operation_code": 4, "extent_a": 1, "extent_b": 2,
            "direction": 1.0, "direction_vector": [0.0, 0.0, 1.0], "flag": 0, "solid": false,
            "start": 0, "sides": [1, 0], "thin": false, "thin_location": 0});
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &timeline_dump(vec![chain.clone(), surface]),
            &mut NoGeometry,
            &Options::default(),
        );
        // The extrusion's feature by the report (the import numbers its
        // features its own way); none when the item made no feature.
        let def = report.items[1].features.first().map_or(Value::Null, |uid| {
            let found: Value = serde_json::from_str(
                &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                    .unwrap(),
            )
            .unwrap();
            found["def"].clone()
        });
        (report, def)
    };
    let (report, def) = run(json!([curve("c0"), curve("c1")]));
    let item = &report.items[1];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(def["surface"], true, "{def}");
    assert_eq!(
        def["curves"]["curves"].as_array().map(Vec::len),
        Some(2),
        "{def}"
    );
    assert_eq!(
        item.input_provenance,
        Some(InputProvenance::Read),
        "{}",
        report.text()
    );
    // The sketch's curves without the profile naming them: a guess.
    let (report, _) = run(json!([{"kind": "profile", "sketch": "Sketch1",
                                  "sketch_timeline_index": 0}]));
    assert_ne!(
        report.items[1].input_provenance,
        Some(InputProvenance::Read),
        "{}",
        report.text()
    );
}

/// A one-angle revolve (mitcad#4648): the rectangle (10, 0) to (20, 30) mm
/// beside a centre line on the Y axis, drawn up from the origin or down to
/// it, turned 60 degrees; its decoded profile loops select the rectangle.
/// The file's dump.
fn one_angle_revolve_dump(line_up: bool, with_revolve: bool) -> Dump {
    dump(one_angle_revolve_value(line_up, with_revolve))
}

/// [`one_angle_revolve_dump`]'s JSON, for tests that change the revolve.
fn one_angle_revolve_value(line_up: bool, with_revolve: bool) -> Value {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let points = [
        ("p0", 0.0, 0.0),
        ("p1", 1.0, 0.0),
        ("p2", 2.0, 0.0),
        ("p3", 2.0, 3.0),
        ("p4", 1.0, 3.0),
        ("p5", 0.0, 3.0),
    ];
    let at = |id: &str| {
        let (_, x, y) = points.iter().find(|(p, _, _)| *p == id).unwrap();
        [*x, *y, 0.0]
    };
    let line = |id: &str, a: &str, b: &str, centre: bool| {
        json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b,
               "isCenterLine": centre,
               "geometry": {"type": "Line3D", "startPoint": at(a), "endPoint": at(b)}})
    };
    let (start, end) = if line_up { ("p0", "p5") } else { ("p5", "p0") };
    let sketch = json!({
        "index": 0, "name": "Section", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": points.iter().map(|(id, x, y)| p(id, *x, *y)).collect::<Vec<_>>(),
            "curves": [line("c0", "p1", "p2", false), line("c1", "p2", "p3", false),
                       line("c2", "p3", "p4", false), line("c3", "p4", "p1", false),
                       line("c4", start, end, true)]
        }
    });
    let record = |id: &str, k: u64| {
        json!({"id": id, "primary": k, "secondary": 0, "tag": 3, "reversed": false,
               "piece": 1, "pieces": 1})
    };
    let sixty = std::f64::consts::FRAC_PI_3;
    let revolve = json!({
        "index": 1, "name": "Revolve1", "objectType": "RevolveFeature",
        "detail": {
            "operation": "NewBodyFeatureOperation",
            "profile": [{"kind": "profile", "sketch": "Section", "sketch_timeline_index": 0}],
            "axis": {"kind": "sketch_entity", "objectType": "SketchLine", "sketch": "Section",
                     "sketch_timeline_index": 0, "id": "c4"},
            "extentDefinition": {"_type": "AngleExtentDefinition",
                                 "angle": param("d1", "60 deg", sixty, "deg"),
                                 "isSymmetric": false},
            "isSolid": true,
            "_f3d_profile_loops": [{"loops": [{"outer": true, "curves": [
                record("c0", 10), record("c1", 11), record("c2", 12), record("c3", 13)]}],
                "children": []}]
        }
    });
    json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "test.f3d"},
        "parameters": {"model": [
            {"name": "d1", "expression": "60 deg", "value": sixty, "unit": "deg"}
        ]},
        "timeline": {"items": if with_revolve { vec![sketch, revolve] } else { vec![sketch] }}
    })
}

/// The file turns a one-angle revolve's positive angle so that the profile
/// moves toward the sketch's normal (mitcad#4648): with the profile on the
/// right of the axis line (seen from the normal) that is MitCad's negative
/// angle, on its left MitCad's positive one. The sense is read, the turn
/// the other way stays a guess that a history state turned so picks.
#[test]
fn a_one_angle_revolve_turns_the_profile_toward_the_sketch_normal() {
    // The revolve's angle over the file's `d1`: a negated angle is kept as
    // a parameter of its own (`-d1` becomes `d2`), so its value tells.
    let turn = |doc: &Document<MockKernel>, def: &Value| {
        assert_eq!(def["extent"]["type"], "angle", "{def}");
        let p = doc.parameters();
        let value = |name: &str| {
            p.value(p.find(name).expect("a parameter"))
                .expect("a value")
        };
        value(def["extent"]["angle"].as_str().expect("a parameter name")) / value("d1")
    };
    let first = |line_up: bool| {
        let mut doc = Document::new(replay_kernel());
        let report = import_design(
            &mut doc,
            &one_angle_revolve_dump(line_up, true),
            &mut NoGeometry,
            &Options::default(),
        );
        let text = report.text();
        assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
        assert_eq!(
            report.items[1].input_provenance,
            Some(InputProvenance::Read),
            "{text}"
        );
        let def = revolve_def(&doc, &report);
        let ratio = turn(&doc, &def);
        (def, ratio)
    };
    // The line drawn up the Y axis, the profile on its right: MitCad's
    // right hand turn about +Y moves the profile away from +Z.
    let (up, ratio) = first(true);
    assert!((ratio + 1.0).abs() < 1e-9, "{ratio} {up}");
    // The line drawn down to the origin, the profile on its left.
    let (down, ratio) = first(false);
    assert!((ratio - 1.0).abs() < 1e-9, "{ratio} {down}");
    // A history state turned the other way: the guess, not read. (The
    // model turns a negative angle about the reversed axis; the directed
    // kernel tells the two turns apart, the mock's alone does not.)
    let directed = || MockKernel {
        directed: true,
        ..replay_kernel()
    };
    let mut reference = Document::new(directed());
    import_design(
        &mut reference,
        &one_angle_revolve_dump(true, false),
        &mut NoGeometry,
        &Options::default(),
    );
    let mut def = up.clone();
    def["extent"] = json!({"type": "angle", "angle": "d1"});
    add(&mut reference, def);
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&reference)],
        items: HashMap::from([(1, 1)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(directed());
    let report = import_design(
        &mut doc,
        &one_angle_revolve_dump(true, true),
        &mut geometry,
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
    let ratio = turn(&doc, &revolve_def(&doc, &report));
    assert!((ratio - 1.0).abs() < 1e-9, "{ratio} {text}");
    assert_ne!(
        report.items[1].input_provenance,
        Some(InputProvenance::Read),
        "{text}"
    );
}

/// [`one_angle_revolve_value`] with its revolve changed by `change`,
/// imported without history: the document, the import's text, the revolve's
/// definition, and whether its inputs were read.
fn changed_revolve(
    line_up: bool,
    change: impl FnOnce(&mut Value),
) -> (Document<MockKernel>, String, Value, bool) {
    let mut value = one_angle_revolve_value(line_up, true);
    change(&mut value);
    let mut doc = Document::new(replay_kernel());
    let report = import_design(&mut doc, &dump(value), &mut NoGeometry, &Options::default());
    let text = report.text();
    assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
    let read = report.items[1].input_provenance == Some(InputProvenance::Read);
    let def = revolve_def(&doc, &report);
    (doc, text, def, read)
}

/// A one-angle revolve about an axis off the sketch plane (mitcad#4779): an
/// axis of a cylindrical face and a construction axis, both parallel to the
/// Y axis 5 mm above the sketch, pointing up or down Y. The file's positive
/// angle turns the profile toward the sketch's normal, as about a line of
/// the plane (mitcad#4648): MitCad's right hand turn about +Y moves the
/// rectangle at x 10 to 20 mm away from +Z, so the angle is negated; about
/// -Y it is taken as it is. Read either way, about the axis where the file
/// has it.
#[test]
fn a_one_angle_revolve_about_an_axis_off_the_sketch_plane_turns_toward_the_normal() {
    let face = |y: f64| {
        json!({"kind": "face", "objectType": "BRepFace",
               "geometry": {"type": "Cylinder", "origin": [0.0, 0.0, 0.5],
                            "axis": [0.0, y, 0.0], "radius": 0.2}})
    };
    let construction = |y: f64| {
        json!({"kind": "construction_axis", "name": "Axis1", "origin": null,
               "timeline_index": null,
               "geometry": {"type": "InfiniteLine3D", "origin": [0.0, 0.0, 0.5],
                            "direction": [0.0, y, 0.0]}})
    };
    for (axis, y, ratio) in [
        (face(1.0), 1.0, -1.0),
        (face(-1.0), -1.0, 1.0),
        (construction(1.0), 1.0, -1.0),
        (construction(-1.0), -1.0, 1.0),
    ] {
        let (doc, text, def, read) = changed_revolve(true, |v| {
            v["timeline"]["items"][1]["detail"]["axis"] = axis.clone();
        });
        assert_eq!(
            def["axis"],
            json!({"origin": [0.0, 0.0, 5.0], "direction": [0.0, y, 0.0]}),
            "{def}"
        );
        assert_eq!(def["extent"]["type"], "angle", "{def}");
        let p = doc.parameters();
        let value = |name: &str| {
            p.value(p.find(name).expect("a parameter"))
                .expect("a value")
        };
        let turned =
            value(def["extent"]["angle"].as_str().expect("a parameter name")) / value("d1");
        assert!((turned - ratio).abs() < 1e-9, "{turned} {axis} {def}");
        assert!(read, "{text}");
    }
}

/// A revolve with two side angles (mitcad#4779), 60 degrees to the file's
/// first side and 30 to its second: the file turns its first side so that
/// the profile moves toward the sketch's normal, as a one-angle revolve's
/// positive angle (mitcad#3975, mitcad#4648). With the axis line drawn up
/// the Y axis and the profile on its right (the reference layout), MitCad's
/// first angle (the right hand turn) moves the profile away from the normal,
/// so the file's first angle is MitCad's second; with the line drawn down,
/// the profile on its left, the file's order is MitCad's. Read both ways.
#[test]
fn a_two_sided_revolve_turns_its_first_side_toward_the_sketch_normal() {
    let two_sides = |v: &mut Value| {
        let thirty = std::f64::consts::FRAC_PI_6;
        let detail = &mut v["timeline"]["items"][1]["detail"];
        detail["extentDefinition"] = json!({
            "_type": "TwoSidesAngleExtentDefinition",
            "angleOne": param("d1", "60 deg", std::f64::consts::FRAC_PI_3, "deg"),
            "angleTwo": param("d2", "30 deg", thirty, "deg")});
        v["parameters"]["model"]
            .as_array_mut()
            .expect("the parameters")
            .push(json!({"name": "d2", "expression": "30 deg", "value": thirty, "unit": "deg"}));
    };
    for (line_up, extent) in [
        (
            true,
            json!({"type": "two_sides", "angle1": "d2", "angle2": "d1"}),
        ),
        (
            false,
            json!({"type": "two_sides", "angle1": "d1", "angle2": "d2"}),
        ),
    ] {
        let (_, text, def, read) = changed_revolve(line_up, two_sides);
        assert_eq!(def["extent"], extent, "{text}");
        assert!(read, "{text}");
    }
}

/// A first revolution the file stores as a join (mitcad#6011: turned parts
/// of a reported assembly whose first feature is a join): with no body
/// before it there is nothing to join, and it makes the first body, as the
/// file does, read rather than guessed. MitCad's join alone refuses to run
/// without a body, and the item had come in as the file's stored body.
#[test]
fn a_first_revolve_stored_as_a_join_makes_the_first_body() {
    let (doc, text, def, read) = changed_revolve(true, |v| {
        v["timeline"]["items"][1]["detail"]["operation"] = json!("JoinFeatureOperation");
    });
    assert_eq!(def["operation"], "new_body", "{text}");
    assert!(read, "{text}");
    assert_eq!(doc.bodies().len(), 1, "{text}");
}

/// A later revolution stored as a join that touches no body (mitcad#6709: a
/// part's second tube, drawn away from the first). Where the file's state
/// keeps the body before it as it was and has one more, the item is that
/// body, by its own profile, axis and angle; where the state changes the
/// body, the join met it and is not taken for a new one.
#[test]
fn a_later_revolve_joined_to_no_body_makes_a_body_of_its_own() {
    let two = |operation: &str| {
        let mut value = one_angle_revolve_value(true, true);
        let mut second = value["timeline"]["items"][1].clone();
        second["index"] = json!(2);
        second["name"] = json!("Revolve2");
        second["detail"]["operation"] = json!(operation);
        value["timeline"]["items"]
            .as_array_mut()
            .unwrap()
            .push(second);
        dump(value)
    };
    let mut file = Document::new(replay_kernel());
    import_design(
        &mut file,
        &two("NewBodyFeatureOperation"),
        &mut NoGeometry,
        &Options::default(),
    );
    let both = shapes(&file);
    assert_eq!(both.len(), 2);
    let run = |after: Vec<MockShape>| {
        let mut geometry = TestGeometry {
            states: vec![Vec::new(), both[..1].to_vec(), after],
            items: HashMap::from([(1, 1), (2, 2)]),
            ..TestGeometry::default()
        };
        let kernel = replay_kernel();
        *kernel.touch.borrow_mut() = Some(vec![false]);
        let mut doc = Document::new(kernel);
        let report = import_design(
            &mut doc,
            &two("JoinFeatureOperation"),
            &mut geometry,
            &Options::default(),
        );
        (doc, report)
    };
    let (doc, report) = run(both.clone());
    let text = report.text();
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.verified, Some(true), "{text}");
    let (first, own) = (item_def(&doc, &report, 1), item_def(&doc, &report, 2));
    assert_eq!(own["type"], "revolve", "{text}");
    assert_eq!(own["operation"], "new_body", "{text}");
    for input in ["profiles", "axis"] {
        assert_eq!(own[input], first[input], "{text}");
    }
    assert!(
        text.contains("a join that touches no body: a new body"),
        "{text}"
    );
    assert_eq!(doc.bodies().len(), 2, "{text}");
    // The file's join changed the body: no body of its own.
    let mut joined = both[0].clone();
    joined.history.push_str("(joined)");
    let (_, report) = run(vec![joined]);
    let text = report.text();
    assert_ne!(report.items[2].outcome, Outcome::Parametric, "{text}");
    assert!(!text.contains("a join that touches no body"), "{text}");
}
