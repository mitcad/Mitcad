// SPDX-License-Identifier: MIT
//! Airflow studies without a kernel (mitcad#6076): the file form of the
//! wind, the checks in words, the fluids, and the results key.

use serde_json::json;

use super::airflow::{NamedFluid, OwnFluid, StudyDetail, StudyFluid, airflow_key};
use super::*;
use crate::transform::Transform;

fn study() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Airflow1",
        "kind": "airflow",
        "bodies": [{"body": "F1.b0"}],
        "airflow": {"direction": [0, 1, 0], "speed": 20, "detail": "quick", "ground": 30}
    }))
    .unwrap()
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let study = study();
    assert_eq!(study.kind, StudyKind::Airflow);
    let wind = &study.airflow;
    assert_eq!(wind.speed, 20.0);
    assert_eq!(wind.temperature, 15.0);
    assert_eq!(wind.fluid, StudyFluid::Named(NamedFluid::Air));
    assert_eq!(wind.detail, StudyDetail::Quick);
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(written["airflow"]["ground"], json!(30.0));
    assert!(written["airflow"].get("cell_size").is_none());
    let again: SimulationStudy = serde_json::from_value(written).unwrap();
    assert_eq!(again, study);
    // Another study's file has no wind.
    let plain = SimulationStudy::new("Plain", study.bodies.clone());
    let written = serde_json::to_value(&plain).unwrap();
    assert!(written.get("airflow").is_none());
    // Water, a fluid of one's own, and what is neither.
    let fluid = |v: serde_json::Value| serde_json::from_value::<StudyFluid>(v);
    assert_eq!(
        fluid(json!("water")).unwrap(),
        StudyFluid::Named(NamedFluid::Water)
    );
    assert_eq!(
        fluid(json!({"density": 900, "viscosity": 0.1})).unwrap(),
        StudyFluid::Own(OwnFluid {
            density: 900.0,
            viscosity: 0.1
        })
    );
    assert!(fluid(json!("honey")).is_err());
    assert!(fluid(json!({"density": 900})).is_err());
}

#[test]
fn checks_refuse_in_words() {
    let refused = |change: &dyn Fn(&mut SimulationStudy)| {
        let mut study = study();
        change(&mut study);
        study.check().unwrap_err()
    };
    assert_eq!(
        refused(&|s| s.airflow.direction = [0.0; 3]),
        "Airflow1: the flow needs a direction"
    );
    assert_eq!(
        refused(&|s| s.airflow.speed = -1.0),
        "Airflow1: the flow's speed must be positive"
    );
    assert_eq!(
        refused(&|s| s.airflow.cell_size = Some(0.0)),
        "Airflow1: the cell size must be positive"
    );
    assert_eq!(
        refused(&|s| s.airflow.ground = Some(-2.0)),
        "Airflow1: the gap to the ground must be positive"
    );
    assert_eq!(
        refused(&|s| s.kind = StudyKind::Static),
        "Airflow1: only an external flow study takes an incoming flow"
    );
    // What the wind alone keeps from being solved.
    let mut fast = study();
    fast.airflow.speed = 150.0;
    fast.check().unwrap();
    assert!(fast.airflow.problems()[0].contains("one density"));
    let mut hot = study();
    hot.airflow.fluid = StudyFluid::Named(NamedFluid::Water);
    hot.airflow.temperature = 120.0;
    assert!(hot.airflow.problems()[0].contains("the water's temperature"));
}

#[test]
fn the_fluids_have_their_tables_values() {
    let mut wind = study().airflow;
    // The standard atmosphere at sea level, 15 °C.
    let air = wind.fluid().unwrap();
    assert!((air.density - 1.225).abs() < 0.001);
    assert!((air.viscosity - 1.79e-5).abs() < 0.02e-5);
    wind.fluid = StudyFluid::Named(NamedFluid::Water);
    wind.temperature = 20.0;
    let water = wind.fluid().unwrap();
    assert!((water.density - 998.2).abs() < 0.1);
    assert!((water.viscosity - 1.002e-3).abs() < 0.01e-3);
}

/// The wind, the bodies' shapes and their places make the key; the name
/// and what another kind of study takes do not.
#[test]
fn the_key_follows_the_wind_and_the_bodies() {
    let study = study();
    let body = study.bodies[0].body;
    let here = [Transform::IDENTITY];
    let key = airflow_key(&study, &[(body, 7)], &here);
    let mut renamed = study.clone();
    renamed.name = "Tunnel".to_owned();
    renamed.contact_tolerance = 3.0;
    assert_eq!(airflow_key(&renamed, &[(body, 7)], &here), key);
    let mut faster = study.clone();
    faster.airflow.speed = 21.0;
    assert_ne!(airflow_key(&faster, &[(body, 7)], &here), key);
    assert_ne!(airflow_key(&study, &[(body, 8)], &here), key);
    let mut moved = Transform::IDENTITY;
    moved.translation = [0.0, 0.0, 5.0];
    assert_ne!(airflow_key(&study, &[(body, 7)], &[moved]), key);
}
