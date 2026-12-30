// SPDX-License-Identifier: MIT
//! Airflow studies without a kernel (mitcad#6076): the file form of the
//! wind, the checks in words, the fluids, and the results key.

use serde_json::json;

use super::airflow::{NamedFluid, StudyFluid, airflow_key};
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
