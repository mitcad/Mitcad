// SPDX-License-Identifier: MIT
//! The settings that go with a body taken off its study (mitcad#7014),
//! besides the four that `simulation_bodies_off_7014_tests` takes off
//! through the api, and what stays.

use serde_json::json;

use super::bodies_off::{BodySetting, SettingOff, take_settings_off};
use super::{SimulationStudy, StudyBody};
use crate::ids::OccurrenceUid;

/// A study with every setting that names a body, for the body F2.b0 and for
/// another one, but a cooling study's. Kept as data: no kind of study takes them
/// all.
fn study() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Frame",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "loads": [{"name": "Push", "faces": ["F2:top"], "type": "force", "force": [0, 0, -10]}],
        "mesh": {"local": [
            {"bodies": ["F2.b0", "F1.b0"], "size": 2},
            {"bodies": ["F2.b0"], "size": 1},
            {"bodies": ["F2.b0"], "faces": ["F1:top"], "size": 3},
            {"faces": ["F2:top"], "size": 1}
        ]},
        "idealisations": [
            {"body": "F1.b0", "as": "beam"},
            {"body": "F2.b0", "as": "shell", "thickness": 3.0}
        ],
        "thermal": [
            {"name": "Heater", "bodies": ["F2.b0"], "type": "heat_generation", "power": 5},
            {"name": "Air", "bodies": ["F1.b0", "F2.b0"], "type": "convection",
             "coefficient": 10, "ambient": 20}
        ],
        "topology": {"keep_bodies": ["F2.b0"]},
        "contacts": [
            {"name": "Folds", "type": "frictionless", "itself": "F2.b0"},
            {"name": "Seam", "sides": [["F1:top"], ["F2:top"]]}
        ],
        "bolts": [
            {"name": "Bolt1", "bolt": "body", "body": "F2.b0", "preload": "force", "force": 100},
            {"name": "Bolt2", "bolt": "body", "body": "F1.b0", "preload": "force", "force": 100}
        ],
        "aerodynamics": {
            "surfaces": [{"name": "Wing", "role": "wing",
                          "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}]}],
            "controls": [
                {"name": "Flap", "kind": "aileron", "surface": "Wing",
                 "bodies": [{"body": "F2.b0"}]},
                {"name": "Tab", "kind": "aileron", "surface": "Wing",
                 "bodies": [{"body": "F2.b0"}], "from": 0.5, "to": 0.9, "hinge": 0.7}
            ],
            "fuselage": [{"body": "F2.b0"}]
        }
    }))
    .unwrap()
}

/// Every body where its own path puts it; one without a path at O1.
fn path(body: &StudyBody) -> Vec<OccurrenceUid> {
    if body.occurrence.is_empty() {
        vec!["O1".parse().unwrap()]
    } else {
        body.occurrence.0.clone()
    }
}

fn row(setting: BodySetting, name: Option<&str>) -> SettingOff {
    SettingOff {
        body: serde_json::from_value(json!({"body": "F2.b0"})).unwrap(),
        setting,
        name: name.map(str::to_owned),
    }
}

#[test]
fn every_setting_of_the_body_goes_and_the_others_stay() {
    let mut study = study();
    let before = study.bodies.clone();
    study.bodies.pop();
    let off = take_settings_off(&mut study, &before, &path);
    assert_eq!(
        off,
        [
            row(BodySetting::MeshSize, None),
            row(BodySetting::Shell, None),
            row(BodySetting::ThermalCondition, Some("Heater")),
            row(BodySetting::ThermalCondition, Some("Air")),
            row(BodySetting::KeptBody, None),
            row(BodySetting::Contact, Some("Folds")),
            row(BodySetting::Bolt, Some("Bolt1")),
            row(BodySetting::AircraftPart, Some("Wing")),
            row(BodySetting::AircraftPart, Some("Flap")),
            row(BodySetting::AircraftPart, Some("Tab")),
            row(BodySetting::AircraftPart, None),
        ]
    );
    let left = serde_json::to_value(&study).unwrap();
    assert_eq!(
        left["mesh"]["local"],
        json!([
            {"bodies": ["F1.b0"], "size": 2.0},
            {"faces": ["F1:top"], "size": 3.0},
            {"faces": ["F2:top"], "size": 1.0}
        ])
    );
    assert_eq!(study.idealisations.len(), 1);
    // The heater would heat every body without one of its own.
    assert_eq!(study.thermal.len(), 1);
    assert_eq!(left["thermal"][0]["bodies"], json!(["F1.b0"]));
    assert!(study.topology.keep_bodies.is_empty());
    assert_eq!(study.contacts.len(), 1);
    assert_eq!(study.contacts[0].name, "Seam");
    assert_eq!(study.bolts.len(), 1);
    assert_eq!(study.bolts[0].name, "Bolt2");
    let aircraft = &study.aerodynamics;
    assert_eq!(aircraft.surfaces[0].bodies.len(), 1);
    // The flap was its body; the tab is given by its ends too.
    assert_eq!(aircraft.controls.len(), 1);
    assert_eq!(aircraft.controls[0].name, "Tab");
    assert!(aircraft.fuselage.is_empty());
    // A load follows the design by its faces' names.
    assert_eq!(study.loads.len(), 1);
}

/// A screw in two places: what names the screw stays with the one left, what
/// names a placement goes with it.
#[test]
fn a_placement_taken_off_takes_only_its_own_settings() {
    let mut study: SimulationStudy = serde_json::from_value(json!({
        "name": "Joint",
        "bodies": [{"body": "F2.b0"}, {"body": "F2.b0", "occurrence": "O2"}],
        "materials": [{"body": "F2.b0", "material": "steel"}],
        "topology": {"keep_bodies": ["F2.b0", {"body": "F2.b0", "occurrence": "O1"}]},
        "bolts": [
            {"name": "Bolt1", "bolt": "body", "body": "F2.b0", "occurrence": "O1",
             "preload": "force", "force": 100},
            {"name": "Bolt2", "bolt": "body", "body": "F2.b0", "occurrence": "O2",
             "preload": "force", "force": 100}
        ]
    }))
    .unwrap();
    let before = study.bodies.clone();
    study.bodies.remove(0);
    let off = take_settings_off(&mut study, &before, &path);
    let placed: StudyBody =
        serde_json::from_value(json!({"body": "F2.b0", "occurrence": "O1"})).unwrap();
    assert_eq!(
        off,
        [
            SettingOff {
                body: placed.clone(),
                setting: BodySetting::KeptBody,
                name: None,
            },
            SettingOff {
                body: placed,
                setting: BodySetting::Bolt,
                name: Some("Bolt1".to_owned()),
            },
        ]
    );
    assert_eq!(study.materials.len(), 1);
    assert_eq!(study.topology.keep_bodies.len(), 1);
    assert_eq!(study.bolts.len(), 1);
    assert_eq!(study.bolts[0].name, "Bolt2");
}

/// A heat that names a placement goes with it, one of every placement and the
/// emissivity with the last (mitcad#7706).
#[test]
fn a_heat_goes_with_its_placement() {
    let mut study: SimulationStudy = serde_json::from_value(json!({
        "name": "Cooling1",
        "kind": "cooling",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0", "occurrence": "O1"},
                   {"body": "F2.b0", "occurrence": "O2"}],
        "cooling": {
            "heat": [{"body": "F2.b0", "power": 1},
                     {"body": "F2.b0", "occurrence": "O2", "temperature": 70}],
            "emissivities": [{"body": "F2.b0", "emissivity": 0.5}]
        }
    }))
    .unwrap();
    let before = study.bodies.clone();
    let placed = study.bodies.pop().unwrap();
    let off = take_settings_off(&mut study, &before, &path);
    let heat = SettingOff {
        body: placed,
        setting: BodySetting::Heat,
        name: None,
    };
    assert_eq!(off, [heat]);
    study.check().unwrap();
    assert_eq!(study.cooling.heat.len(), 1);
    assert_eq!(study.cooling.emissivities.len(), 1);

    let before = study.bodies.clone();
    study.bodies.pop();
    let off = take_settings_off(&mut study, &before, &path);
    let rows = [BodySetting::Heat, BodySetting::Emissivity].map(|setting| row(setting, None));
    assert_eq!(off, rows);
    study.check().unwrap();
}
