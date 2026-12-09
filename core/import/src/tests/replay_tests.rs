// SPDX-License-Identifier: MIT
//! The replay's basics on the block design: parameters, sketches, extrusions, the geometric tolerance, undo and forked documents.

use super::*;
use mitcad_model_api::DocumentApi;

#[test]
fn the_imports_joins_fuse_within_its_geometric_tolerance() {
    // A join on the block: the document keeps the import's geometric
    // tolerance as its join tolerance (mitcad#298), and the join is made
    // within it.
    let mut source = serde_json::to_value(block_dump()).unwrap();
    source["timeline"]["items"]
        .as_array_mut()
        .unwrap()
        .push(extrude(2, 0, "JoinFeatureOperation", "d2"));
    let mut doc = Document::new(MockKernel::default());
    let options = Options {
        geometric_tolerance: 0.02,
        undo_label: Some("Import".to_owned()),
        ..Options::default()
    };
    let report = import_design(&mut doc, &dump(source), &mut NoGeometry, &options);
    assert_eq!(report.items[2].outcome, Outcome::Parametric);
    assert_eq!(doc.join_tolerance(), Some(0.02));
    assert!(doc.kernel().count("join_within") > 0);
    assert!(
        doc.kernel()
            .specs
            .borrow()
            .iter()
            .all(|s| !s.starts_with("join within") || s == "join within 0.02")
    );
    // Part of the import's one undo step.
    doc.undo();
    assert_eq!(doc.join_tolerance(), None);
    assert!(doc.features().next().is_none());
}

#[test]
fn the_imports_cuts_are_retried_within_its_geometric_tolerance() {
    // A cut into the block goes through the kernel's cut within the
    // document's join tolerance (mitcad#235), which retries a cut that
    // fails exactly with a fuzzy value up to it.
    let mut source = serde_json::to_value(block_dump()).unwrap();
    source["timeline"]["items"]
        .as_array_mut()
        .unwrap()
        .push(extrude(2, 0, "CutFeatureOperation", "d2"));
    let mut doc = Document::new(MockKernel::default());
    let options = Options {
        geometric_tolerance: 0.02,
        ..Options::default()
    };
    import_design(&mut doc, &dump(source), &mut NoGeometry, &options);
    assert!(doc.kernel().count("cut_within") > 0);
    assert!(
        doc.kernel()
            .specs
            .borrow()
            .iter()
            .any(|s| s == "cut within 0.02")
    );
}

#[test]
fn an_extrusion_of_texts_the_file_no_longer_has_says_so() {
    // The text profiles name texts the design no longer has (mitcad#332):
    // no region of the sketch stands in for them.
    let mut source = serde_json::to_value(block_dump()).unwrap();
    source["timeline"]["items"][1]["detail"]["_f3d_missing_texts"] = json!([2696, 2741]);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump(source));
    assert_ne!(report.items[1].outcome, Outcome::Parametric);
    let note = report.items[1].note.clone().unwrap_or_default();
    assert!(
        note.contains(
            "its profile is 2 sketch texts the file no longer has (deleted from Sketch1)"
        ),
        "{note}"
    );
}

#[test]
fn input_provenance_keeps_unknowns_and_reports_the_last_sketch_default() {
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &block_dump());
    // A successful first candidate alone is no proof that every input
    // was read. The sketch is not a modelling candidate and is not counted.
    assert_eq!(report.items[0].input_provenance, None);
    assert_eq!(
        report.items[1].input_provenance,
        Some(InputProvenance::Unknown)
    );
    assert_eq!(
        report.input_counts(),
        BTreeMap::from([(InputProvenance::Unknown, 1)])
    );

    let mut source = serde_json::to_value(block_dump()).unwrap();
    source["timeline"]["items"][1]["detail"]
        .as_object_mut()
        .unwrap()
        .remove("profile");
    let mut doc = Document::new(MockKernel::default());
    let guessed = import(&mut doc, &dump(source));
    // Provenance does not change the established no-history replay rule.
    assert_eq!(guessed.items[1].outcome, Outcome::Parametric);
    assert_eq!(guessed.items[1].features, report.items[1].features);
    assert_eq!(guessed.items[1].verified, None);
    assert_eq!(
        guessed.items[1].input_provenance,
        Some(InputProvenance::Inferred)
    );
    assert_eq!(
        guessed.input_counts(),
        BTreeMap::from([(InputProvenance::Inferred, 1)])
    );
    let json = serde_json::to_value(&guessed).unwrap();
    assert_eq!(json["items"][1]["input_provenance"], "inferred");
    assert!(
        guessed
            .text()
            .contains("modeling inputs: 0 read, 1 inferred, 0 unknown")
    );
}

#[test]
fn parameters_keep_names_and_expressions_in_dependency_order() {
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &block_dump());
    assert_eq!(report.parameters.imported, 5, "{:?}", report.parameters);
    assert!(report.parameters.literal.is_empty());
    assert!(
        report.parameters.mismatched.is_empty(),
        "{:?}",
        report.parameters
    );
    let p = |name: &str| {
        let params = doc.parameters();
        let id = params.find(name).expect(name);
        let p = params.get(id).unwrap();
        (p.expression().to_owned(), p.value())
    };
    assert_eq!(p("width"), ("height * 2".to_owned(), 40.0));
    assert_eq!(p("d1"), ("width".to_owned(), 40.0));
    // Model parameters belong to the items that made them.
    let params = doc.parameters();
    let owner = |name: &str| params.owner(params.find(name).unwrap());
    assert_eq!(owner("d1"), Some(FeatureUid(1)));
    assert_eq!(owner("d2"), Some(FeatureUid(2)));
    assert_eq!(owner("width"), None);
    // The file's favorites keep their star.
    assert!(doc.is_favorite_parameter("height"));
    assert!(!doc.is_favorite_parameter("width"));
}

#[test]
fn sketches_and_extrudes_replay_with_parameters() {
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &block_dump());
    let outcomes: Vec<_> = report.items.iter().map(|i| i.outcome).collect();
    // The polygon constraint (of two lines) is left out, so the sketch is
    // partial.
    assert_eq!(
        outcomes,
        [Outcome::Partial, Outcome::Parametric],
        "{}",
        report.text()
    );
    assert!(
        report.items[0]
            .note
            .as_deref()
            .unwrap()
            .contains("PolygonConstraint: a polygon needs its corners and center")
    );
    let sketch = doc.feature(FeatureUid(1)).unwrap();
    assert_eq!(sketch.name, "Sketch1");
    let FeatureDef::Sketch(s) = &sketch.def else {
        panic!("a sketch");
    };
    assert_eq!(s.entities.len(), 8);
    assert_eq!(s.constraints.len(), 2);
    assert_eq!(s.dimensions.len(), 1);
    assert!(s.frame.is_none());
    let extrude = doc.feature(FeatureUid(2)).unwrap();
    assert_eq!(extrude.name, "Extrude1");
    let def = doc.query(r#"{"query": "feature", "uid": "F2"}"#).unwrap();
    let def: Value = serde_json::from_str(&def).unwrap();
    assert_eq!(def["def"]["extent"]["distance"], "d2");
    assert_eq!(def["def"]["operation"], "new_body");
    assert_eq!(doc.bodies().len(), 1);
    // A parameter edit flows through the imported expressions.
    doc.set_parameter_expression("height", "30 mm", None)
        .unwrap();
    assert_eq!(doc.status(FeatureUid(1)).map(|s| s.is_ok()), Some(true));
}

#[test]
fn undo_takes_back_the_whole_import() {
    let mut doc = Document::new(MockKernel::default());
    let options = Options {
        undo_label: Some("Import block.f3d".to_owned()),
        ..Options::default()
    };
    import_design(&mut doc, &block_dump(), &mut NoGeometry, &options);
    assert_eq!(doc.undo_label(), Some("Import block.f3d"));
    doc.undo();
    assert_eq!(doc.features().count(), 0);
    assert_eq!(doc.parameters().len(), 0);
}

#[test]
fn later_definitions_refer_to_earlier_features() {
    let uids: Vec<FeatureUid> = vec!["F7".parse().unwrap()];
    let mut def = json!({"type": "extrude", "profiles": [{"sketch": "$0", "region": "r{c1}"}],
                         "note": "$1", "other": "$x"});
    substitute(&mut def, &uids);
    assert_eq!(def["profiles"][0]["sketch"], "F7");
    // Unknown indices and other strings stay.
    assert_eq!(def["note"], "$1");
    assert_eq!(def["other"], "$x");
}

#[test]
fn a_document_fork_adds_features_as_the_document_would() {
    // A fork's feature gets the uid the document's would, and its result,
    // adopted, makes adding the same definition to the document reuse it.
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &block_dump());
    let def: FeatureDef<mitcad_model::ValueInput> = serde_json::from_value(json!({
        "type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]}"}],
        "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}))
    .unwrap();
    let mut fork = doc.fork().expect("the mock kernel forks");
    let forked = fork.add_feature(&def, None).unwrap().uid;
    let extrudes = |d: &Document<MockKernel>| d.kernel().calls.borrow().get("extrude").copied();
    assert_eq!(extrudes(&fork), Some(1));
    assert_eq!(doc.adopt_results(&fork, &[forked]), 1);
    let before = extrudes(&doc);
    let added = doc.add_feature(&def, None).unwrap().uid;
    assert_eq!(added, forked);
    assert_eq!(extrudes(&doc), before, "evaluated again");
    assert_eq!(doc.status(added).and_then(|s| s.error()), None);
}

#[test]
fn a_join_may_change_the_volume_by_the_bodies_it_merges() {
    // A prism of 26 mm³ whose join merges a body of 230 mm³ that the
    // history's state still holds: a change of 256 mm³ is possible for a
    // join, not for a cut.
    let candidate = |operation: &str| {
        let mut c = Candidate::new(json!({"type": "extrude", "operation": operation,
            "extent": {"type": "distance", "distance": 1.0}}));
        c.predicted = Some(26.0);
        c
    };
    let kept = |operation: &str, mergeable: f64| {
        feasible("Extrude", vec![candidate(operation)], 256.0, mergeable).len()
    };
    assert_eq!(kept("join", 0.0), 0);
    assert_eq!(kept("join", 230.0), 1);
    assert_eq!(kept("cut", 230.0), 0);
}

#[test]
fn a_join_whose_step_the_history_keeps_may_change_the_volume_by_it() {
    // mitcad#3766: a thin join of three bodies (848, 289 and 63.7 mm³,
    // beside one of 424 it does not touch) whose prism holds 0.007 mm³.
    // The history's state keeps the step that joined the first and the
    // third (911.7) beside the result (1200.7), and the third as it was:
    // a change of 975.4 mm³, which the bodies the state kept alone (487.7)
    // could not make.
    let sig = |volume: f64, x: f64| Sig {
        volume,
        area: volume,
        center: [x, 0.0, 0.0],
        faces: 6,
    };
    let now = [
        sig(848.0, 1.0),
        sig(289.0, 2.0),
        sig(424.0, 3.0),
        sig(63.7, 4.0),
    ];
    let target = [
        sig(911.707, 5.0),
        sig(1200.707, 6.0),
        sig(424.0, 3.0),
        sig(63.7, 4.0),
    ];
    let (change, mergeable) = state_change(&target, &now);
    assert!((change - 975.414).abs() < 1e-6, "{change}");
    assert!((mergeable - 1624.7).abs() < 1e-6, "{mergeable}");
    let mut join = Candidate::new(json!({"type": "extrude", "operation": "join",
        "extent": {"type": "distance", "distance": -0.1}}));
    join.predicted = Some(0.007);
    assert_eq!(
        feasible_any("Extrude13", vec![join.clone()], &[(change, mergeable)]).len(),
        1
    );
    // One new body (the join's result alone): only the kept bodies count.
    let target = [sig(1200.707, 6.0), sig(424.0, 3.0), sig(63.7, 4.0)];
    let (_, mergeable) = state_change(&target, &now);
    assert!((mergeable - 487.7).abs() < 1e-6, "{mergeable}");
}

#[test]
fn an_extrusion_stays_that_can_make_the_files_change_or_the_replays() {
    // mitcad#2966: a cut whose prism holds 44.2 mm³. The file's state
    // before it holds 5.2 mm³ that the replay's earlier items took away,
    // so the file's own change is 49.3 mm³ (more than the prism) and the
    // change from the replay's bodies 44.2 mm³. Against the file's change
    // alone it was not tried; it stays when either change can be made.
    let mut cut = Candidate::new(json!({"type": "extrude", "operation": "cut",
        "extent": {"type": "distance", "distance": 1.0}}));
    cut.predicted = Some(-44.2);
    let file = (-49.35, 0.0);
    let replay = (-44.22, 0.0);
    assert!(feasible("Extrude18", vec![cut.clone()], file.0, file.1).is_empty());
    assert_eq!(
        feasible_any("Extrude18", vec![cut.clone()], &[file, replay]).len(),
        1
    );
    // A change neither can make leaves it out.
    assert!(feasible_any("Extrude18", vec![cut], &[file, (-60.0, 0.0)]).is_empty());
}

#[test]
fn commented_clamping_parameters_stay_live_and_undecoded_ones_are_said() {
    // A user parameter with a comment that clamps another with a min/max
    // chain, and the extrude distance using it (mitcad#3357): the chain
    // comes in as expressions with the comment kept, and a change of the
    // clamped parameter reaches the distance within the clamp.
    let mut source = serde_json::to_value(block_dump()).unwrap();
    source["parameters"]["user"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "name": "Clamped", "expression": "min(200 mm; max(50 mm; width))",
            "value": 5.0, "unit": "mm", "comment": "DO NOT EDIT"
        }));
    source["parameters"]["model"][1]["expression"] = json!("Clamped / 5");
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump(source.clone()));
    assert_eq!(report.parameters.imported, 6, "{:?}", report.parameters);
    assert!(
        report.parameters.literal.is_empty(),
        "{:?}",
        report.parameters
    );
    assert!(
        report.parameters.mismatched.is_empty(),
        "{:?}",
        report.parameters
    );
    assert_eq!(report.parameters.undecoded, 0);
    assert!(report.parameters.undecoded_warning().is_none());
    let p = |doc: &Document<MockKernel>, name: &str| {
        let params = doc.parameters();
        let id = params.find(name).expect(name);
        let p = params.get(id).unwrap();
        (p.expression().to_owned(), p.value(), p.comment().to_owned())
    };
    assert_eq!(
        p(&doc, "Clamped"),
        (
            "min(200 mm; max(50 mm; width))".to_owned(),
            50.0,
            "DO NOT EDIT".to_owned()
        )
    );
    assert_eq!(p(&doc, "d2").0, "Clamped / 5");
    // width = height * 2: 60 mm passes the clamp, 400 mm is held at 200.
    doc.set_parameter_expression("height", "30 mm", None)
        .unwrap();
    assert_eq!(p(&doc, "d2").1, 12.0);
    doc.set_parameter_expression("height", "200 mm", None)
        .unwrap();
    assert_eq!(p(&doc, "d2").1, 40.0);

    // Parameters the decoder could not read are said, in plain words.
    source["_f3d"]["parameter_failures"] = json!(2);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump(source));
    assert_eq!(report.parameters.undecoded, 2);
    let warning = "2 parameters of the file could not be read: the dimensions and parameters \
                   that use them keep their stored values";
    assert!(
        report.warnings.iter().any(|w| w == warning),
        "{:?}",
        report.warnings
    );
    assert!(
        report.text().contains("parameters not decoded: 2"),
        "{}",
        report.text()
    );
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["parameters"]["undecoded"], 2);
}
