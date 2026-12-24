// SPDX-License-Identifier: MIT
//! Which mass to move for a wanted stability margin.

use mitcad_aero::{Aircraft, Control, Mass, PointMass, Step, advise};

use crate::aircraft::{two_surfaces, wing_and_tail};
use crate::common::{ideal, model, sea_level};

fn mass(name: &str, mass: f64, aft: f64) -> PointMass {
    PointMass {
        name: name.to_owned(),
        mass,
        aft,
    }
}

fn whole(mass: f64, center: f64) -> Mass {
    Mass {
        mass,
        center: [center, 0.0, 0.0],
        inertia: [[0.0; 3]; 3],
    }
}

/// By hand: a neutral point at 112 mm and a mean chord of 187 mm want the
/// center of gravity at 112 − 18.7 = 93.3 mm for 10 %. From 75 mm that is
/// 18.3 mm, for a battery of 0.2 of 0.6 kg three times as far: 54.9 mm.
#[test]
fn a_battery_moves_by_the_masses_share() {
    let masses = [mass("Motor", 0.25, -0.18), mass("Battery", 0.2, -0.15)];
    let advice = |fuselage| advise(0.1, 0.112, 0.187, &whole(0.6, 0.075), &masses, fuselage);
    let found = advice(Some([-0.2, 0.7]));
    assert!((found.center - 0.0933).abs() < 1e-12 && (found.shift - 0.0183).abs() < 1e-12);
    // The battery is asked before the heavier motor.
    let Step::Move { index, by, inside } = found.step else {
        panic!("{found:?}");
    };
    assert_eq!((index, inside), (1, true));
    assert!((by - 0.0549).abs() < 1e-12);
    assert_eq!(
        found.words(&masses),
        "For a stability margin of 10 % move Battery 55 mm toward the tail. The center of gravity then moves 18 mm toward the tail."
    );
    let unknown = advice(None);
    assert!(matches!(unknown.step, Step::Move { inside: false, .. }));
    assert!(
        unknown
            .words(&masses)
            .ends_with("check that it fits there.")
    );
}

/// Where the battery has no room, the heaviest other mass that has; else
/// that no single one is enough.
#[test]
fn the_fuselages_ends_decide_which_mass_is_enough() {
    let advice = |target: f64, center: f64, masses: &[PointMass]| {
        let found = advise(
            target,
            0.112,
            0.187,
            &whole(0.6, center),
            masses,
            Some([-0.2, 0.7]),
        );
        (found.step, found.words(masses))
    };
    // Tail-heavy by 28 mm: the battery would have to stand 84 mm ahead of
    // −150, before the nose; the receiver of 0.3 kg by 56 mm from 100.
    let masses = [
        mass("Battery", 0.2, -0.15),
        mass("Receiver", 0.3, 0.1),
        mass("Ballast", 0.1, 0.0),
    ];
    let (step, words) = advice(0.1, 0.1213, &masses);
    let Step::Move { index: 1, by, .. } = step else {
        panic!("{step:?}");
    };
    assert!((by + 0.056).abs() < 1e-12, "{by}");
    assert!(
        words.contains("move Receiver 56 mm toward the nose"),
        "{words}"
    );
    let (step, words) = advice(0.1, 0.1213, &masses[..1]);
    assert_eq!(step, Step::NotEnough);
    assert!(words.contains("must move 28 mm toward the nose"), "{words}");
    assert!(words.contains("No single added mass is enough"), "{words}");
    let (step, words) = advice(0.1, 0.05, &[]);
    assert_eq!(step, Step::NoMasses);
    assert!(words.contains("43 mm toward the tail"), "{words}");
    let (step, words) = advice(0.125, 0.112 - 0.125 * 0.187, &masses);
    assert_eq!(step, Step::Nothing);
    assert!(words.contains("stability margin of 12.5 %"), "{words}");
}

/// A wing with a tail: the advice follows the textbooks' two-surface
/// formula, and the aircraft with the mass moved has the wanted margin.
#[test]
fn the_moved_mass_gives_the_margin_of_the_two_surface_formula() {
    let (formula, computed) = two_surfaces();
    let (chord, center, weight, battery) = (0.2, 0.03, 1.0, 0.25);
    let masses = [mass("Battery", battery, -0.1)];
    let advice = |neutral: f64| {
        let found = advise(0.1, neutral, chord, &whole(weight, center), &masses, None);
        let Step::Move { by, .. } = found.step else {
            panic!("{found:?}");
        };
        by
    };
    let by = advice(computed);
    let hand = (formula - 0.1 * chord - center) * weight / battery;
    println!("by {by:.4} m, by the formula {hand:.4} m");
    // The neutral points agree within 5 % of the chord, and the battery
    // moves by the masses' ratio more.
    assert!((by - hand).abs() < 0.05 * chord * weight / battery);
    let model = model(Aircraft {
        surfaces: wing_and_tail(),
        controls: Vec::new(),
        sections: vec![ideal(0.01)],
        fuselage: None,
        mass: Some(whole(weight, center + by * battery / weight)),
        extra_drag_area: 0.0,
        air: sea_level(),
    });
    let none = Control::none();
    let state = model
        .straight(10.0, 0.0, &[], None, &none)
        .expect("a state");
    let (_, margin) = model.derivatives(&state, &none).expect("slopes");
    assert!((margin - 0.1).abs() < 0.01, "{margin}");
}
