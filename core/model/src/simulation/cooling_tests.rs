// SPDX-License-Identifier: MIT
//! Cooling studies without a kernel (mitcad#6431): the file form, the checks in
//! words, what the solver is asked, and the results key.

use mitcad_flow::{BodyHeat, OpeningKind};
use serde_json::json;

use super::cooling::{CoolingBody, CoolingHeat, cooling_key, default_emissivity};
use super::*;
use crate::material::MaterialClass;
use crate::transform::Transform;

fn study() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Cooling1",
        "kind": "cooling",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "cooling": {
            "ambient": 30,
            "heat": [{"body": "F1.b0", "power": 12}],
            "emissivities": [{"body": "F2.b0", "emissivity": 0.5}],
            "fans": [{"name": "Fan", "face": "F2:end", "curve": [[0, 25], [36, 0]]}],
            "vents": [{"name": "Grille", "face": "F2:start", "open": 0.6}],
            "detail": "quick"
        }
    }))
    .unwrap()
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let study = study();
    study.check().unwrap();
    assert!(study.cooling.problems().is_empty());
    let cooling = &study.cooling;
    assert_eq!(cooling.down, [0.0, 0.0, -1.0]);
    assert_eq!(cooling.wind, None);
    let written = serde_json::to_value(&study).unwrap();
    assert!(written["cooling"].get("wind").is_none());
    assert!(written["cooling"]["fans"][0].get("inward").is_none());
    let again: SimulationStudy = serde_json::from_value(written).unwrap();
    assert_eq!(again, study);
    // Another study's file has no cooling.
    let plain = SimulationStudy::new("Plain", study.bodies.clone());
    assert!(
        serde_json::to_value(&plain)
            .unwrap()
            .get("cooling")
            .is_none()
    );

    // What the solver is asked: the fan first, its flow in m³/s.
    assert_eq!(cooling.heat_of(&study.bodies[0]), BodyHeat::Power(12.0));
    assert_eq!(cooling.heat_of(&study.bodies[1]), BodyHeat::None);
    let openings = cooling.openings();
    assert_eq!(openings[1].kind, OpeningKind::Vent { open: 0.6 });
    let OpeningKind::Fan { curve, inward } = &openings[0].kind else {
        panic!("the fan comes first");
    };
    assert_eq!((curve[1], *inward), ([0.01, 0.0], false));
    let body = |k: usize| study.bodies[k].body;
    assert_eq!(cooling.emissivity_of(body(1), MaterialClass::Metal), 0.5);
    assert_eq!(cooling.emissivity_of(body(0), MaterialClass::Metal), 0.2);
    assert_eq!(default_emissivity(MaterialClass::Wood), 0.9);
}

#[test]
fn a_heat_is_one_placements_or_every_ones() {
    let mut study = study();
    let placed = |path: &str| StudyBody {
        body: study.bodies[0].body,
        occurrence: serde_json::from_value(json!(path)).unwrap(),
    };
    let (first, second) = (placed("O1"), placed("O2"));
    study.bodies = vec![first.clone(), second.clone()];
    study.cooling.heat.push(CoolingHeat {
        body: first.body,
        occurrence: second.occurrence.clone(),
        power: None,
        temperature: Some(70.0),
    });
    let cooling = &study.cooling;
    assert_eq!(cooling.heat_of(&first), BodyHeat::Power(12.0));
    assert_eq!(cooling.heat_of(&second), BodyHeat::Held(70.0));
}

#[test]
fn checks_refuse_in_words() {
    type Change = dyn Fn(&mut SimulationStudy);
    let refused = |change: &Change| {
        let mut study = study();
        change(&mut study);
        study.check().unwrap_err()
    };
    let cases: [(&Change, &str); 12] = [
        (
            &|s| s.kind = StudyKind::Static,
            "Cooling1: only a cooling study takes heat in moving air",
        ),
        (
            &|s| s.cooling.ambient = -300.0,
            "Cooling1: the air's temperature must be above absolute zero",
        ),
        (
            &|s| s.cooling.down = [0.0; 3],
            "Cooling1: the study needs a direction things fall to",
        ),
        (
            &|s| s.cooling.heat[0].temperature = Some(50.0),
            "Cooling1: a body takes either its heat or a held temperature",
        ),
        (
            &|s| s.cooling.heat[0].power = Some(f64::NAN),
            "Cooling1: a body's heat is not a number",
        ),
        (
            &|s| s.cooling.heat.push(s.cooling.heat[0].clone()),
            "Cooling1: a body is heated twice",
        ),
        (
            &|s| s.bodies.truncate(1),
            "Cooling1: an emissivity names a body that is not in the study",
        ),
        (
            &|s| s.cooling.emissivities[0].emissivity = 1.5,
            "Cooling1: an emissivity must be from 0 to 1",
        ),
        (
            &|s| s.cooling.fans[0].curve = vec![[0.0, 10.0]],
            "Cooling1: Fan: a fan's curve needs at least two points of a flow and a pressure",
        ),
        (
            &|s| s.cooling.vents[0].open = 0.0,
            "Cooling1: Grille: a vent's open share must be above 0 and at most 100 %",
        ),
        (
            &|s| s.cooling.vents[0].name = "Fan".to_owned(),
            "Cooling1: Fan is listed more than once",
        ),
        (
            &|s| s.cooling.vents[0].face = s.cooling.fans[0].face.clone(),
            "Cooling1: Grille: its face has a fan or a vent already",
        ),
    ];
    for (change, words) in cases {
        assert_eq!(refused(change), words);
    }
    let mut cold = study();
    cold.cooling.heat.clear();
    cold.check().unwrap();
    assert!(cold.cooling.problems()[0].contains("nothing heats the bodies"));
}

/// What the bodies conduct makes the key too; the study's name and what
/// another kind takes do not.
#[test]
fn the_key_follows_the_bodies_and_their_materials() {
    let study = study();
    let own = |conductivity: f64| CoolingBody {
        body: study.bodies[0].body,
        version: 7,
        conductivity,
        emissivity: 0.2,
    };
    let here = [Transform::IDENTITY];
    let key = cooling_key(&study, &[own(200.0)], &here);
    let mut renamed = study.clone();
    renamed.name = "Sink".to_owned();
    renamed.contact_tolerance = 3.0;
    assert_eq!(cooling_key(&renamed, &[own(200.0)], &here), key);
    assert_ne!(cooling_key(&study, &[own(150.0)], &here), key);
    let mut hotter = study.clone();
    hotter.cooling.heat[0].power = Some(13.0);
    assert_ne!(cooling_key(&hotter, &[own(200.0)], &here), key);
}
