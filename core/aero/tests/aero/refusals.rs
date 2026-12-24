// SPDX-License-Identifier: MIT
//! What is refused, in words.

use mitcad_aero::{Aircraft, Control, ControlKind, ControlSurface, Model};

use crate::common::{ideal, model, sea_level, tapered};

fn aircraft() -> Aircraft {
    Aircraft {
        surfaces: vec![tapered(8.0, 0.5)],
        controls: Vec::new(),
        sections: vec![ideal(0.01)],
        fuselage: None,
        mass: None,
        extra_drag_area: 0.0,
        air: sea_level(),
    }
}

fn why(aircraft: Aircraft) -> String {
    match Model::new(aircraft, &Control::none()) {
        Ok(_) => panic!("not refused"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn what_cannot_be_computed_is_refused_in_words() {
    let mut none = aircraft();
    none.surfaces.clear();
    assert_eq!(why(none), "the aircraft has no wing");

    let mut flat = aircraft();
    flat.surfaces[0].stations[1].chord = 0.0;
    assert_eq!(why(flat), "Wing: a section has no place or no chord");

    let mut twice = aircraft();
    let last = twice.surfaces[0].stations[1];
    twice.surfaces[0].stations.push(last);
    assert_eq!(
        why(twice),
        "Wing: two sections lie at the same place along the span"
    );

    let mut hinge = aircraft();
    hinge.controls.push(ControlSurface {
        name: "Ailerons".to_owned(),
        kind: ControlKind::Aileron,
        surface: 0,
        from: 0.5,
        to: 0.9,
        hinge: 0.1,
    });
    assert_eq!(
        why(hinge),
        "Ailerons: its ends must lie on Wing and its hinge between 30 and 98 % of the chord"
    );

    let model = model(aircraft());
    let refusal = |speed: Option<f64>| {
        model
            .results(speed, &Control::none())
            .expect_err("a refusal")
            .to_string()
    };
    assert_eq!(refusal(None), "the aircraft needs a mass or a speed");
    assert!(refusal(Some(150.0)).contains("times the speed of sound"));
    assert!(refusal(Some(1.0)).contains("the aircraft is too small or too slow"));
}

/// With a speed and no mass the curves come, and no stall speed.
#[test]
fn without_a_mass_the_forces_at_a_speed_are_given() {
    let results = model(aircraft())
        .results(Some(20.0), &Control::none())
        .expect("results");
    assert!(results.stall.is_none() && results.level.is_none());
    assert!(results.stability_margin.is_none() && results.neutral_point.is_some());
    assert!(!results.angles.is_empty());
}
