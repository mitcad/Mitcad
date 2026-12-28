// SPDX-License-Identifier: MIT
//! Fold along a curved line in a document (mitcad#6787): what it takes,
//! what follows it and what it refuses, with the mock kernel. The body's
//! geometry: `core/model/src/sheet/folded/creased_tests.rs`, and with the
//! real kernel `cli.sheet_curved_fold`.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, PI};

fn rules(process: Option<&str>) -> Value {
    let mut rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    if let Some(process) = process {
        rules["process"] = json!(process);
    }
    rules
}

struct Sheet {
    doc: Document<MockKernel>,
    body: BodyUid,
    /// A sketch on the sheet's front with the bend lines.
    lines: FeatureUid,
}

impl Sheet {
    /// A 40 x 20 sheet 1 thick.
    fn new(process: Option<&str>) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let rules = doc.add_feature(&def(rules(process)), None).unwrap().uid;
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
            .unwrap()
            .region;
        let face = json!({"type":"sheet_face","rules":rules,
            "profiles":[{"sketch":sketch,"region":region}]});
        let face = doc.add_feature(&def(face), None).unwrap().uid;
        assert_eq!(doc.status(face), Some(&FeatureStatus::Ok));
        let lines = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        Self {
            doc,
            body: BodyUid::new(face, 0),
            lines,
        }
    }

    /// The id of the curve a sketch command adds.
    fn curve(&mut self, mut command: Value) -> String {
        command["sketch"] = json!(self.lines);
        let before = self.curves();
        self.doc.command(&command.to_string()).unwrap();
        self.curves()
            .into_iter()
            .find(|c| !before.contains(c))
            .expect("a new curve")
    }

    fn curves(&self) -> Vec<String> {
        self.query(json!({"query":"sketch","uid":self.lines}))["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["id"].as_str())
            .filter(|id| id.starts_with('c'))
            .map(str::to_owned)
            .collect()
    }

    /// An arc from edge to edge: 40 wide and 4 high, so of radius 52.
    fn arc(&mut self) -> String {
        self.curve(json!({"cmd":"sketch.arc","mode":"three_point",
            "start":[0,8],"through":[20,12],"end":[40,8]}))
    }

    fn query(&self, query: Value) -> Value {
        serde_json::from_str(&self.doc.query(&query.to_string()).unwrap()).unwrap()
    }

    fn state(&self) -> Value {
        self.query(json!({"query":"sheet_state","body":self.body}))
    }

    fn fold(&self, curves: &[&str], angle: f64) -> Value {
        let mut fold = json!({"type":"sheet_fold","body":self.body,
            "panel":{"feature":self.body.feature,"slot":0},
            "line":{"sketch":self.lines,"curve":curves[0]},
            "stationary_side":"left","angle":angle});
        if curves.len() > 1 {
            fold["chain"] = json!(curves[1..]);
        }
        fold
    }

    fn add(&mut self, feature: Value) -> FeatureUid {
        self.doc.add_feature(&def(feature), None).unwrap().uid
    }

    /// The message a feature fails with.
    fn refused(&mut self, feature: Value) -> String {
        let uid = self.add(feature);
        let Some(FeatureStatus::Failed(message)) = self.doc.status(uid) else {
            panic!("not refused: {:?}", self.doc.status(uid));
        };
        let message = message.to_string();
        self.doc.undo();
        message
    }
}

#[test]
fn a_board_sheet_folds_along_an_arc_and_follows_its_angle() {
    let mut sheet = Sheet::new(Some("board"));
    let arc = sheet.arc();
    let flat = sheet.state();
    let fold = sheet.fold(&[&arc], FRAC_PI_2);
    let uid = sheet.add(fold);
    assert_eq!(sheet.doc.status(uid), Some(&FeatureStatus::Ok));
    let folded = sheet.state();
    assert_eq!(folded["status"], "valid");
    let shape = sheet.doc.body_shape(sheet.body).unwrap().clone();
    // The two sides' fronts and backs, their walls, and at each slanted end
    // of the line two strips of the joint.
    let count = |role: &str| shape.faces.iter().filter(|f| f.role == role).count();
    assert_eq!((count("sheet_front"), count("sheet_back")), (2, 2));
    assert_eq!(count("sheet_side0"), 6);
    assert_eq!(count("sheet_crease"), 4);
    // The names stay when the angle changes, and the shape does not.
    let changed = sheet.fold(&[&arc], FRAC_PI_3);
    sheet.doc.edit_feature(uid, &def(changed)).unwrap();
    let less = sheet.doc.body_shape(sheet.body).unwrap().clone();
    let names = |faces: &[mitcad_model::topo::FaceName]| {
        let mut names: Vec<String> = faces.iter().map(ToString::to_string).collect();
        names.sort();
        names
    };
    assert_eq!(names(&less.faces), names(&shape.faces));
    assert_ne!(less.bounds, shape.bounds);
    // Kept over a save, and undone to the flat sheet.
    let mut opened = Document::from_json(&sheet.doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(
        names(&opened.body_shape(sheet.body).unwrap().faces),
        names(&less.faces)
    );
    sheet.doc.undo();
    assert_eq!(sheet.state(), folded);
    sheet.doc.undo();
    assert_eq!(sheet.state(), flat);
}

#[test]
fn the_flat_pattern_is_the_blank_with_the_crease_as_an_arc() {
    let mut sheet = Sheet::new(Some("board"));
    let arc = sheet.arc();
    let fold = sheet.fold(&[&arc], FRAC_PI_2);
    let uid = sheet.add(fold);
    for side in ["front", "back"] {
        sheet
            .doc
            .command(
                &json!({"cmd":"set_flat_pattern","body":sheet.body,"reference_side":side})
                    .to_string(),
            )
            .unwrap();
        let pattern = sheet.query(json!({"query":"flat_pattern","body":sheet.body}));
        assert_eq!(pattern["status"], "valid", "{pattern}");
        assert!((pattern["area"].as_f64().unwrap() - 800.0).abs() < 1e-9);
        let [bend] = pattern["bends"].as_array().unwrap().as_slice() else {
            panic!("{pattern}");
        };
        assert_eq!(bend["bend"], json!({"feature":uid,"slot":0}));
        // Folded towards the back.
        assert_eq!(
            bend["direction"],
            if side == "back" { "up" } else { "down" }
        );
        assert_eq!(bend["centerlines"], json!([]));
        let [crease] = bend["crease"].as_array().unwrap().as_slice() else {
            panic!("{bend}");
        };
        assert_eq!(crease["type"], "arc", "{crease}");
        assert!((crease["radius"].as_f64().unwrap() - 52.0).abs() < 1e-9);
        let turn = crease["end_angle"].as_f64().unwrap() - crease["start_angle"].as_f64().unwrap();
        assert!((turn - 2.0 * (20.0_f64 / 52.0).asin()).abs() < 1e-9);
    }
    // It is no press-brake bend: the bend order has none.
    let pattern = sheet.query(json!({"query":"flat_pattern","body":sheet.body}));
    assert_eq!(pattern["bend_order"]["bends"], json!([]), "{pattern}");
}

#[test]
fn unfold_lays_the_sheet_flat_and_refold_folds_it_back() {
    let mut sheet = Sheet::new(Some("board"));
    let arc = sheet.arc();
    let flat = sheet.state();
    let fold = sheet.fold(&[&arc], FRAC_PI_2);
    sheet.add(fold);
    let folded = sheet.state();
    let panel = json!({"feature":sheet.body.feature,"slot":0});
    let unfold = sheet.add(json!({"type":"sheet_unfold","body":sheet.body,
        "stationary":panel,"bends":[]}));
    assert_eq!(sheet.doc.status(unfold), Some(&FeatureStatus::Ok));
    assert_eq!(sheet.state()["charts"], flat["charts"]);
    // Laid flat its Flat Pattern keeps the crease.
    sheet
        .doc
        .command(&json!({"cmd":"set_flat_pattern","body":sheet.body}).to_string())
        .unwrap();
    let pattern = sheet.query(json!({"query":"flat_pattern","body":sheet.body}));
    assert_eq!(pattern["bends"][0]["crease"][0]["type"], "arc", "{pattern}");
    // A second fold waits for the first.
    let second = sheet.fold(&[&arc], 0.5);
    let message = sheet.refused(second);
    assert!(message.contains("has bends or more faces"), "{message}");
    let refold = sheet.add(json!({"type":"sheet_refold","body":sheet.body,"unfold":unfold}));
    assert_eq!(sheet.doc.status(refold), Some(&FeatureStatus::Ok));
    assert_eq!(sheet.state()["charts"], folded["charts"]);
}

#[test]
fn metal_and_laser_sheet_are_refused_in_words() {
    for process in [None, Some("metal"), Some("laser_sheet")] {
        let mut sheet = Sheet::new(process);
        let arc = sheet.arc();
        let fold = sheet.fold(&[&arc], FRAC_PI_2);
        let message = sheet.refused(fold);
        assert!(
            message.contains("A press brake folds along straight lines only")
                && message.contains("Process Board"),
            "{message}"
        );
    }
}

#[test]
fn a_folded_sheet_takes_no_other_sheet_feature() {
    let mut sheet = Sheet::new(Some("board"));
    let arc = sheet.arc();
    let higher = sheet.curve(json!({"cmd":"sketch.arc","mode":"three_point",
        "start":[0,14],"through":[20,18],"end":[40,14]}));
    let fold = sheet.fold(&[&arc], FRAC_PI_2);
    sheet.add(fold);
    let second = sheet.fold(&[&higher], 0.5);
    let flange = json!({"type":"sheet_flange","body":sheet.body,
        "boundary":{"panel":{"feature":sheet.body.feature,"slot":0},
            "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
        "angle":FRAC_PI_2,"length":{"mode":"tangent","value":15},"position":"inside"});
    for feature in [second, flange] {
        let message = sheet.refused(feature);
        assert!(
            message.contains("a sheet folded along a curved line takes no other"),
            "{message}"
        );
    }
}

#[test]
fn a_later_edit_that_breaks_the_fold_is_refused_with_its_places() {
    let mut sheet = Sheet::new(Some("board"));
    let first = sheet.curve(json!({"cmd":"sketch.add_line","start":[0,8],"end":[20,8]}));
    let fold = sheet.fold(&[&first], FRAC_PI_2);
    let uid = sheet.add(fold);
    // An arc that leaves the line at a corner.
    let bent = sheet.curve(json!({"cmd":"sketch.arc","mode":"three_point",
        "start":[20,8],"through":[30,12],"end":[40,8]}));
    let chained = sheet.fold(&[&first, &bent], FRAC_PI_2);
    sheet.doc.edit_feature(uid, &def(chained)).unwrap();
    let Some(FeatureStatus::Failed(message)) = sheet.doc.status(uid) else {
        panic!("{:?}", sheet.doc.status(uid));
    };
    assert!(message.contains("has a corner"), "{message}");
    let feature = sheet.query(json!({"query":"feature","uid":uid}));
    let places = &feature["notices"][0]["places"];
    assert_eq!(places.as_array().map(Vec::len), Some(1), "{feature}");
    // The angle: a half turn has no crease.
    let arc = sheet.arc();
    let over = sheet.fold(&[&arc], PI);
    sheet.doc.edit_feature(uid, &def(over)).unwrap();
    assert!(
        matches!(sheet.doc.status(uid), Some(FeatureStatus::Failed(m))
            if m.contains("less than 180"))
    );
}

#[test]
fn folding_refuses_a_curved_fold_in_words() {
    // It turns about no straight bend line (mitcad#6759).
    let mut sheet = Sheet::new(Some("board"));
    let arc = sheet.arc();
    let fold = sheet.fold(&[&arc], FRAC_PI_2);
    let uid = sheet.add(fold);
    assert_eq!(sheet.doc.status(uid), Some(&FeatureStatus::Ok));
    let asked = json!({"query":"sheet_folding","body":sheet.body}).to_string();
    let error = sheet.doc.query(&asked).unwrap_err().to_string();
    assert!(error.contains("folded along a curved line"), "{error}");
}
