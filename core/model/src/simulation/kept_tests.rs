// SPDX-License-Identifier: MIT
//! What flow studies keep of their results (mitcad#6123) without a kernel:
//! the numbers and curves of a propeller, a pump and an aircraft by name,
//! the settings read off a study's values, the file form, and the
//! document's side with the mock kernel, whose propeller results are put
//! into the session by hand: parameters listed and changed, a result kept,
//! renamed, deleted and its values put back, with undo and the design file.
//! The airflow and solved ranges are `core/model-tests/analysis`
//! (`simulation_range_tests`).

use std::sync::Arc;

use mitcad_aero::reader::Frame;
use mitcad_aero::results::{AngleRow, SpeedRow, Stall};
use mitcad_aero::{AeroResults, Mass, Reference};
use serde_json::json;

use super::aerodynamics::AerodynamicsResults;
use super::kept::*;
use super::light_results::SessionResults;
use super::propeller::PropellerResults;
use super::propeller_tests::{propeller_study, solved};
use super::pump_tests;
use super::*;
use crate::expr::ParamLimits;
use crate::testing::MockKernel;
use crate::{Document, KeptValues, PresentResult, RangeParameter};

fn aircraft() -> AerodynamicsResults {
    let row = |speed: f64, drag: f64| SpeedRow {
        speed,
        angle: 0.5,
        elevator: 0.7,
        drag,
        lift_to_drag: 5.884 / drag,
        sink_rate: speed * drag / 5.884,
        ..SpeedRow::default()
    };
    AerodynamicsResults {
        key: "0a1b".to_owned(),
        frame: Frame {
            origin: [0.0; 3],
            aft: [1.0, 0.0, 0.0],
            right: [0.0, 0.0, -1.0],
            up: [0.0, 1.0, 0.0],
        },
        aero: AeroResults {
            reference: Reference {
                area: 0.3,
                span: 1.6,
                chord: 0.187,
                chord_leading: 0.0,
            },
            mass: Some(Mass {
                mass: 0.6,
                center: [0.075, 0.0, 0.0],
                inertia: [[0.0; 3]; 3],
            }),
            speed: 8.0,
            stall: Some(Stall {
                speed: 5.2,
                lift: 1.19,
                angle: 9.5,
                ..Stall::default()
            }),
            best_glide: Some(row(7.0, 0.4)),
            level: Some(row(8.0, 0.42)),
            neutral_point: Some(0.112),
            stability_margin: Some(0.198),
            angles: vec![
                AngleRow {
                    angle: 0.0,
                    lift: 0.4,
                    ..AngleRow::default()
                },
                AngleRow {
                    angle: 2.0,
                    lift: 0.6,
                    ..AngleRow::default()
                },
            ],
            speeds: vec![row(6.0, 0.41), row(7.0, 0.4), row(8.0, 0.42)],
            ..AeroResults::default()
        },
        section_data: Vec::new(),
        neutral_spread: None,
        notes: Vec::new(),
    }
}

#[track_caller]
fn near(got: Option<f64>, want: f64) {
    assert!(
        got.is_some_and(|got| (got - want).abs() <= 1e-9 * want.abs().max(1.0)),
        "{got:?} instead of {want}"
    );
}

/// Every name once, and as many values as places in each curve.
#[track_caller]
fn well_formed(result: &Snapshot) {
    for (i, number) in result.numbers.iter().enumerate() {
        assert!(
            result.numbers[..i].iter().all(|n| n.name != number.name),
            "{} twice",
            number.name
        );
    }
    for (i, curve) in result.curves.iter().enumerate() {
        assert_eq!(curve.x.len(), curve.y.len(), "{}", curve.name);
        assert!(
            result.curves[..i]
                .iter()
                .all(|c| c.name != curve.name || c.over != curve.over),
            "{} twice",
            curve.name
        );
    }
}

#[test]
fn each_kind_gives_its_numbers_and_curves_by_name() {
    let propeller = solved(&propeller_study().propeller);
    let kept = Snapshot::of(&propeller);
    well_formed(&kept);
    near(kept.number("thrust"), propeller.performance.thrust);
    near(kept.number("power"), propeller.performance.power);
    // Standing still it has no efficiency, and so no such row.
    assert_eq!(kept.number("efficiency"), None);
    assert_eq!(kept.numbers[0].unit, "N");
    let thrust = &kept.curves[0];
    assert_eq!(
        (thrust.name.as_str(), thrust.over.as_str()),
        ("thrust", "flight_speed")
    );
    assert_eq!(thrust.x.len(), propeller.sweep.points.len());

    let values = pump::StudyPump {
        rotation_speed: 2950.0,
        ..pump::StudyPump::default()
    };
    let pump = pump_tests::solved(&values, false);
    let kept = Snapshot::of(&pump);
    well_formed(&kept);
    near(kept.number("head"), pump.best.head);
    near(kept.number("flow"), pump.best.flow);
    assert_eq!(kept.curves[0].name, "head");
    assert_eq!(kept.curves[0].over_unit, "m³/h");
    assert_eq!(kept.warnings, pump.warnings);

    let kept = Snapshot::of(&aircraft());
    well_formed(&kept);
    near(kept.number("stall_speed"), 5.2);
    near(kept.number("lift_to_drag"), 5.884 / 0.42);
    near(kept.number("best_lift_to_drag"), 5.884 / 0.4);
    // Meters in the results, millimeters where they are compared.
    near(kept.number("area"), 300_000.0);
    near(kept.number("span"), 1600.0);
    near(kept.number("ahead_of_neutral_point"), 37.0);
    let sink = kept.curves.iter().find(|c| c.name == "sink_rate").unwrap();
    assert_eq!((sink.over.as_str(), sink.x.len()), ("speed", 3));
}

#[test]
fn a_studys_settings_are_read_off_its_values() {
    let mut study = SimulationStudy::new("Glider", Vec::new());
    study.kind = StudyKind::Aerodynamics;
    study.aerodynamics = serde_json::from_value(json!({
        "surfaces": [{"name": "Wing 1.2", "role": "wing", "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}]}],
        "speed": 8, "mass": 0.6,
        "added_masses": [{"name": "Battery", "mass": 0.2, "at": [-150, 0, 0]}]
    }))
    .unwrap();
    let found = settings(&study);
    let row = |name: &str| {
        let row = found.iter().find(|s| s.name == name);
        row.map(|s| (s.unit.as_str(), s.value.clone()))
            .unwrap_or_else(|| panic!("no {name} in {found:?}"))
    };
    assert_eq!(row("speed"), ("m/s", SettingValue::Number(8.0)));
    assert_eq!(row("mass"), ("kg", SettingValue::Number(0.6)));
    assert_eq!(
        row("added_masses.Battery.mass"),
        ("kg", SettingValue::Number(0.2))
    );
    assert_eq!(
        row("added_masses.Battery.at").0,
        "mm",
        "the unit of a named item's value"
    );
    assert_eq!(
        row("surfaces.Wing 1.2.role").1,
        SettingValue::Text("wing".to_owned())
    );
    assert_eq!(
        row("surfaces.Wing 1.2.bodies").1,
        SettingValue::Text("F1.b0; F2.b0".to_owned())
    );
    // The rest of a study is not among them: a flight changes no result.
    assert!(found.iter().all(|s| !s.name.starts_with("flight")));
    assert!(settings(&super::tests::study()).is_empty());
}

fn kept_result(name: &str) -> Arc<KeptResult> {
    Arc::new(KeptResult {
        name: name.to_owned(),
        result: Snapshot {
            parameters: vec![KeptParameter {
                name: "Pitch".to_owned(),
                value: 150.0,
                text: "150 mm".to_owned(),
            }],
            numbers: vec![KeptNumber {
                name: "thrust".to_owned(),
                unit: "N".to_owned(),
                value: 6.73,
            }],
            curves: vec![KeptCurve {
                name: "thrust".to_owned(),
                unit: "N".to_owned(),
                over: "flight_speed".to_owned(),
                over_unit: "m/s".to_owned(),
                x: vec![0.0, 8.0],
                y: vec![6.73, 4.62],
            }],
            ..Snapshot::default()
        },
    })
}

#[test]
fn the_file_form_keeps_results_and_reads_older_files() {
    // A study without them is written as before, and read back.
    let mut study = propeller_study();
    let written = serde_json::to_value(&study).unwrap();
    assert!(written.get("parameters").is_none());
    assert!(written.get("kept_results").is_none());
    assert_eq!(
        serde_json::from_value::<SimulationStudy>(written).unwrap(),
        study
    );
    study.parameters = vec!["Pitch".to_owned()];
    study.kept_results = vec![kept_result("Result 1")];
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(
        written["kept_results"],
        json!([{"name": "Result 1",
                "parameters": [{"name": "Pitch", "value": 150.0, "text": "150 mm"}],
                "numbers": [{"name": "thrust", "unit": "N", "value": 6.73}],
                "curves": [{"name": "thrust", "unit": "N", "over": "flight_speed",
                            "over_unit": "m/s", "x": [0.0, 8.0], "y": [6.73, 4.62]}]}])
    );
    assert_eq!(
        serde_json::from_value::<SimulationStudy>(written).unwrap(),
        study
    );
}

#[test]
fn checks_refuse_in_words() {
    let refused = |change: &dyn Fn(&mut SimulationStudy)| {
        let mut study = propeller_study();
        change(&mut study);
        study.check().unwrap_err()
    };
    assert_eq!(
        refused(&|s| s.parameters = vec!["Pitch".to_owned(), "Pitch".to_owned()]),
        "Propeller1: parameter Pitch is listed more than once"
    );
    assert_eq!(
        refused(&|s| s.kept_results = vec![kept_result("A"), kept_result("A")]),
        "Propeller1: a kept result A exists"
    );
    assert_eq!(
        refused(&|s| s.kept_results = vec![kept_result(" ")]),
        "Propeller1: a kept result needs a name"
    );
    assert_eq!(
        refused(&|s| {
            let mut kept = kept_result("A");
            Arc::make_mut(&mut kept).result.curves[0].y.pop();
            s.kept_results = vec![kept];
        }),
        "Propeller1: kept result A: its curve thrust has 2 places and 1 values"
    );
    let mut other = super::tests::study();
    other.parameters = vec!["Pitch".to_owned()];
    assert!(
        other
            .check()
            .unwrap_err()
            .contains("only a propeller, pump, external flow or aircraft study")
    );
}

/// A block whose length is the parameter `Pitch`, and a propeller study of
/// it: never solved here, its results are put into the session.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("Pitch", 150.0, "").unwrap();
    doc.add_parameter_expression("Twice", "Pitch * 2", None, "")
        .unwrap();
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": "Pitch", "width": 20, "height": 10, "operation": "new_body"
    }))
    .unwrap();
    doc.add_feature(&block, None).unwrap();
    let mut study = propeller_study();
    study.bodies[0].body = doc.bodies()[0].uid;
    doc.add_simulation_study(study).unwrap();
    doc
}

/// Results of the design as it is.
fn solve(doc: &Document<MockKernel>) {
    let mut results = solved(&propeller_study().propeller);
    results.key = doc.simulation_key("Propeller1").unwrap();
    let id = doc.simulation_study("Propeller1").unwrap().identity.id();
    doc.side_cache::<SessionResults<PropellerResults>>()
        .put(id, Arc::new(results));
}

fn pitch(doc: &Document<MockKernel>) -> f64 {
    let parameters = doc.parameters();
    parameters.value(parameters.find("Pitch").unwrap()).unwrap()
}

fn list(doc: &mut Document<MockKernel>, names: &[&str]) -> Result<(), String> {
    let names: Vec<String> = names.iter().map(|&n| n.to_owned()).collect();
    doc.set_simulation_parameters("Propeller1", &names)
        .map_err(|e| e.to_string())
}

fn set(doc: &mut Document<MockKernel>, name: &str, value: f64) -> Result<Vec<String>, String> {
    doc.change_simulation_parameters("Propeller1", &[(name.to_owned(), value)])
        .map_err(|e| e.to_string())
}

fn keep(doc: &mut Document<MockKernel>, name: Option<&str>) -> Result<String, String> {
    doc.keep_simulation_result("Propeller1", name)
        .map_err(|e| e.to_string())
}

fn take(doc: &mut Document<MockKernel>, name: &str) -> Result<Vec<String>, String> {
    doc.use_simulation_values("Propeller1", KeptValues::Result(name))
        .map_err(|e| e.to_string())
}

#[test]
fn a_studys_parameters_change_the_design() {
    let mut doc = design();
    assert_eq!(
        list(&mut doc, &["Chord"]).unwrap_err(),
        "there is no parameter Chord"
    );
    assert_eq!(
        list(&mut doc, &["Pitch", "Twice"]).unwrap_err(),
        "Twice is driven by the expression “Pitch * 2”: change Pitch instead"
    );
    assert!(
        set(&mut doc, "Pitch", 160.0)
            .unwrap_err()
            .contains("not one of")
    );
    list(&mut doc, &["Pitch"]).unwrap();
    let key = doc.simulation_key("Propeller1").unwrap();
    // The parameter's ordinary edit: one step, what follows it too.
    let changed = set(&mut doc, "Pitch", 160.0).unwrap();
    assert!(changed.contains(&"Pitch".to_owned()) && changed.contains(&"Twice".to_owned()));
    assert_eq!(doc.undo_label(), Some("Change Pitch"));
    assert_eq!(pitch(&doc), 160.0);
    assert_ne!(doc.simulation_key("Propeller1").unwrap(), key);
    // The value it has is no command.
    assert!(set(&mut doc, "Pitch", 160.0).unwrap().is_empty());
    doc.undo().unwrap();
    assert_eq!(pitch(&doc), 150.0);
    assert_eq!(doc.simulation_key("Propeller1").unwrap(), key);
    // Another name: the study follows.
    doc.rename_parameter("Pitch", "Steepness").unwrap();
    assert_eq!(
        doc.simulation_study("Propeller1").unwrap().parameters,
        ["Steepness"]
    );
}

#[test]
fn results_are_kept_compared_and_put_back() {
    let mut doc = design();
    list(&mut doc, &["Pitch"]).unwrap();
    assert_eq!(
        keep(&mut doc, None).unwrap_err(),
        "Propeller1 has no result to keep: solve it first"
    );
    solve(&doc);
    assert_eq!(keep(&mut doc, None).unwrap(), "Result 1");
    assert_eq!(doc.undo_label(), Some("Keep Result 1"));
    // Kept results change nothing the results follow.
    let PresentResult::Current(present) = doc.present_simulation_result("Propeller1").unwrap()
    else {
        panic!("still current");
    };
    let study = doc.simulation_study("Propeller1").unwrap();
    assert_eq!(study.kept_results[0].result, *present);
    assert_eq!(present.parameters[0].text, "150 mm");
    assert!(
        present
            .settings
            .iter()
            .any(|s| s.name == "rotation_speed" && s.value == SettingValue::Number(6000.0))
    );

    set(&mut doc, "Pitch", 180.0).unwrap();
    assert_eq!(
        keep(&mut doc, None).unwrap_err(),
        "Propeller1's result is out of date and cannot be kept: solve it again first"
    );
    solve(&doc);
    assert!(
        keep(&mut doc, Some("Result 1"))
            .unwrap_err()
            .contains("a kept result Result 1 exists")
    );
    assert_eq!(keep(&mut doc, Some(" Steep ")).unwrap(), "Steep");

    // The file has them, and the design without its session's results.
    let read = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(
        read.simulation_study("Propeller1").unwrap(),
        doc.simulation_study("Propeller1").unwrap()
    );
    assert_eq!(
        read.present_simulation_result("Propeller1").unwrap(),
        PresentResult::None
    );

    // Use These Values: one undo step.
    assert!(
        take(&mut doc, "Result 1")
            .unwrap()
            .contains(&"Pitch".to_owned())
    );
    assert_eq!(doc.undo_label(), Some("Use Values of Result 1"));
    assert_eq!(pitch(&doc), 150.0);
    assert!(take(&mut doc, "Result 1").unwrap().is_empty());
    doc.undo().unwrap();
    assert_eq!(pitch(&doc), 180.0);
    assert_eq!(
        take(&mut doc, "Result 9").unwrap_err(),
        "Propeller1 has no kept result Result 9"
    );

    doc.rename_simulation_result("Propeller1", "Result 1", "Flat")
        .unwrap();
    doc.delete_simulation_result("Propeller1", "Steep").unwrap();
    let names = |doc: &Document<MockKernel>| -> Vec<String> {
        let study = doc.simulation_study("Propeller1").unwrap();
        study.kept_results.iter().map(|k| k.name.clone()).collect()
    };
    assert_eq!(names(&doc), ["Flat"]);
    doc.undo().unwrap();
    assert_eq!(names(&doc), ["Flat", "Steep"]);
    // A copy lists the parameters and keeps nothing.
    let copy = doc.copy_simulation_study("Propeller1", None).unwrap();
    let copy = doc.simulation_study(&copy).unwrap();
    assert_eq!(copy.parameters, ["Pitch"]);
    assert!(copy.kept_results.is_empty());
}

#[test]
fn values_the_design_does_not_take_are_refused() {
    let mut doc = design();
    list(&mut doc, &["Pitch"]).unwrap();
    solve(&doc);
    keep(&mut doc, None).unwrap();
    // Limits that do not take the kept value.
    let limits = ParamLimits {
        min: Some("170 mm".to_owned()),
        ..ParamLimits::default()
    };
    doc.set_parameter_limits("Pitch", limits, Some("180 mm"), None)
        .unwrap();
    let why = take(&mut doc, "Result 1").unwrap_err();
    assert!(
        why.contains("Pitch cannot be 150 mm: its limits make it 170 mm"),
        "{why}"
    );
    assert_eq!(pitch(&doc), 180.0);
    let range = |first: f64| RangeParameter {
        name: "Pitch".to_owned(),
        first,
        last: 200.0,
        steps: 3,
    };
    let why = doc
        .simulation_range_estimate("Propeller1", &[range(150.0)], false)
        .unwrap_err();
    assert_eq!(
        why.to_string(),
        "Pitch cannot be 150 mm: its least value is 170 mm"
    );
    // An expression drives it now.
    let limits = ParamLimits::default();
    doc.set_parameter_limits("Pitch", limits, None, None)
        .unwrap();
    doc.add_parameter("Base", 90.0, "").unwrap();
    doc.set_parameter_expression("Pitch", "Base * 2", None)
        .unwrap();
    assert_eq!(
        take(&mut doc, "Result 1").unwrap_err(),
        "Pitch is driven by the expression “Base * 2”: change Base instead"
    );
    assert_eq!(
        doc.simulation_parameter_problem("Pitch").unwrap(),
        "Pitch is driven by the expression “Base * 2”: change Base instead"
    );

    // The design has it no more.
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 100, "width": 20, "height": 10, "operation": "new_body"
    }))
    .unwrap();
    let feature = doc.timeline()[0].entry.uid;
    doc.edit_feature(feature, &block).unwrap();
    doc.delete_parameter("Twice").unwrap();
    doc.delete_parameter("Pitch").unwrap();
    assert_eq!(
        take(&mut doc, "Result 1").unwrap_err(),
        "the values of Result 1 cannot be used: the design has no parameter Pitch any more"
    );
    // The study is still there, its parameter told as missing.
    assert_eq!(
        doc.simulation_parameter_problem("Pitch").unwrap(),
        "there is no parameter Pitch"
    );
    // Another kind of study keeps nothing of it.
    let mut other = doc.simulation_study("Propeller1").unwrap().clone();
    other.kind = StudyKind::Static;
    other.propeller = propeller::StudyPropeller::default();
    doc.edit_simulation_study("Propeller1", other).unwrap();
    let other = doc.simulation_study("Propeller1").unwrap();
    assert!(other.kept_results.is_empty() && other.parameters.is_empty());
}
