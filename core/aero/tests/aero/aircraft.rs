// SPDX-License-Identifier: MIT
//! Whole aircraft: balance, stability, stall, what the test flight takes.

use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_aero::aircraft::GRAVITY;
use mitcad_aero::{
    AeroError, Aircraft, BodyCut, Control, ControlKind, ControlSurface, Fuselage, Mass, Model,
    Motion, Role, Station, Surface,
};
use mitcad_airfoil::{Outline, Section, Source};
use mitcad_vec3 as v3;

use crate::common::{ideal, model, sea_level, station};

fn at(x: f64, y: f64, z: f64, chord: f64, degrees: f64, section: usize) -> Station {
    Station {
        leading: [x, y, z],
        chord,
        twist: degrees.to_radians(),
        section,
    }
}

fn surface(name: &str, role: Role, stations: Vec<Station>) -> Surface {
    Surface {
        name: name.to_owned(),
        role,
        mirrored: role != Role::Fin,
        stations,
    }
}

fn control(name: &str, kind: ControlKind, surface: usize, ends: [f64; 2]) -> ControlSurface {
    ControlSurface {
        name: name.to_owned(),
        kind,
        surface,
        from: ends[0],
        to: ends[1],
        hinge: 0.7,
    }
}

/// A slender body of revolution 0.9 m long.
pub fn fuselage() -> Fuselage {
    let cuts = (0..=20)
        .map(|i| {
            let t = f64::from(i) / 20.0;
            let radius = 0.035 * (4.0 * t * (1.0 - t)).max(0.0).powf(0.75);
            BodyCut {
                at: [-0.2 + 0.9 * t, 0.0, 0.0],
                area: PI * radius * radius,
                perimeter: 2.0 * PI * radius,
                width: 2.0 * radius,
                height: 2.0 * radius,
            }
        })
        .collect();
    Fuselage { cuts, rough: false }
}

/// A glider of 1.6 m and 0.6 kg: a NACA 4410 wing set at 2° with 5° of
/// dihedral, tailplane and fin of NACA 0009, its center of gravity `center`
/// behind the wing's leading edge. Its sections are by the estimate, whose
/// curves are smooth: for what holds whatever the sections are.
pub fn glider(center: f64, fuselage: Option<Fuselage>) -> Aircraft {
    glider_by([Source::Estimate; 2], center, fuselage)
}

/// The same glider with the wing's and the tail's sections by a source each.
pub fn glider_by(by: [Source; 2], center: f64, fuselage: Option<Fuselage>) -> Aircraft {
    let rise = 5.0_f64.to_radians().tan();
    let wing = vec![
        at(0.0, 0.0, 0.0, 0.20, 2.0, 0),
        at(0.0, 0.4, 0.4 * rise, 0.20, 2.0, 0),
        at(0.03, 0.8, 0.8 * rise, 0.14, 2.0, 0),
    ];
    let tail = vec![
        at(0.65, 0.0, 0.02, 0.11, 0.0, 1),
        at(0.67, 0.25, 0.02, 0.09, 0.0, 1),
    ];
    let fin = vec![
        at(0.63, 0.0, 0.02, 0.13, 0.0, 1),
        at(0.69, 0.0, 0.20, 0.08, 0.0, 1),
    ];
    let section = |source: Source, outline: &Outline, aspect: f64| {
        Section::from_outline(source, outline, aspect, Some(0.7), false).expect("section data")
    };
    Aircraft {
        surfaces: vec![
            surface("Wing", Role::Wing, wing),
            surface("Tailplane", Role::Tailplane, tail),
            surface("Fin", Role::Fin, fin),
        ],
        controls: vec![
            control("Elevator", ControlKind::Elevator, 1, [0.0, 1.0]),
            control("Ailerons", ControlKind::Aileron, 0, [0.6, 0.95]),
            control("Rudder", ControlKind::Rudder, 2, [0.0, 1.0]),
        ],
        sections: vec![
            Box::new(section(by[0], &Outline::naca4(0.04, 0.4, 0.10), 12.0)),
            Box::new(section(by[1], &Outline::naca4(0.0, 0.4, 0.09), 6.0)),
        ],
        fuselage,
        mass: Some(Mass {
            mass: 0.6,
            center: [center, 0.0, 0.0],
            inertia: [[0.03, 0.0, 0.0], [0.0, 0.02, 0.0], [0.0, 0.0, 0.05]],
        }),
        extra_drag_area: 0.0,
        air: sea_level(),
    }
}

/// The textbooks' neutral point of a wing with a tail: the places of both
/// lifts, each by its slope, the tail's less by the wing's downwash far
/// behind it, `2 CL / (π AR)`.
#[test]
fn the_neutral_point_follows_the_two_surface_formula() {
    let (formula, both) = two_surfaces();
    // The formula's downwash is the one far behind; at five chords it is a
    // little less: 4 % of the chord.
    assert!((both - formula).abs() < 0.05 * 0.2, "{both} {formula}");
}

/// A wing of 2 m with a chord of 0.2 m, and a tail five chords behind it.
pub fn wing_and_tail() -> Vec<Surface> {
    let wing = vec![station(0.0, 0.0, 0.0, 0.2), station(0.0, 1.0, 0.0, 0.2)];
    let tail = vec![station(1.0, 0.0, 0.15, 0.12), station(1.0, 0.3, 0.15, 0.12)];
    vec![
        surface("Wing", Role::Wing, wing),
        surface("Tail", Role::Tailplane, tail),
    ]
}

/// The neutral point of [`wing_and_tail`] (m) by the textbooks' formula,
/// and as the lattice gives it.
pub fn two_surfaces() -> (f64, f64) {
    let [wing, tail] = [0, 1].map(|k| wing_and_tail().swap_remove(k));
    // The tail alone, as a wing.
    let tail = Surface {
        role: Role::Wing,
        ..tail
    };
    // Force slope and place of its center.
    let slopes = |surfaces: Vec<Surface>| {
        let model = model(Aircraft {
            surfaces,
            controls: Vec::new(),
            sections: vec![ideal(0.01)],
            fuselage: None,
            mass: None,
            extra_drag_area: 0.0,
            air: sea_level(),
        });
        let about = model.moment_point()[0];
        let state = |alpha: f64| {
            model
                .straight(10.0, alpha, &[], None, &Control::none())
                .expect("a state")
        };
        let (up, down) = (state(0.02), state(-0.02));
        let force = (up.force[2] - down.force[2]) / 0.04;
        let moment = (up.pitching() - down.pitching()) / 0.04;
        (force, about - moment / force)
    };
    let (wing_slope, wing_place) = slopes(vec![wing]);
    let (tail_slope, tail_place) = slopes(vec![tail]);
    let (_, both) = slopes(wing_and_tail());
    let pressure = 0.5 * sea_level().density * 100.0;
    let downwash = 2.0 * wing_slope / (pressure * 0.4) / (PI * 10.0);
    let behind = tail_slope * (1.0 - downwash);
    let formula = (wing_slope * wing_place + behind * tail_place) / (wing_slope + behind);
    println!("wing {wing_place:.4} tail {tail_place:.4} both {both:.4} formula {formula:.4}");
    (formula, both)
}

/// Balanced flight carries the weight without a moment, and the numbers of
/// a glider computed apart: about the center of gravity the wing's lift gives
/// +0.064, its sections' own moment −0.106, the drag above it +0.004 and the
/// tailplane at rest +0.055, of which the elevator takes 0.022 a degree.
#[test]
fn level_flight_is_balanced() {
    let model = model(glider(0.075, None));
    let state = model
        .level(8.0, None, &Control::none())
        .expect("a state")
        .expect("a balance");
    let weight = 0.6 * GRAVITY;
    assert!((state.lift / weight - 1.0).abs() < 1e-9);
    assert!(state.pitching().abs() < 1e-9 * weight * 0.2);
    let elevator = model.elevator_of(&state).to_degrees();
    let ratio = state.lift / state.drag;
    println!(
        "angle {:.2} elevator {elevator:.2} ratio {ratio:.2}",
        state.alpha().to_degrees()
    );
    assert!((state.alpha().to_degrees() - 0.53).abs() < 0.3);
    assert!((elevator - 0.73).abs() < 0.3, "{elevator}");
    assert!((ratio - 14.1).abs() < 0.7, "{ratio}");
    // Symmetric: no side force, no roll, no yaw.
    assert!(state.force[1].abs() < 1e-8 * weight);
    assert!(state.moment[0].abs() < 1e-8 * weight && state.moment[2].abs() < 1e-8 * weight);
    // Without a fuselage the strips' forces and moments are all there is.
    let center = model.aircraft.mass.expect("a mass").center;
    let strips = model.lattice.strips().iter().zip(&state.strip_loads);
    let (force, moment) = strips.fold(([0.0; 3], [0.0; 3]), |(f, m), (strip, [own, turning])| {
        let arm = v3::sub(strip.middle(), center);
        (
            v3::add(f, *own),
            v3::add(m, v3::add(*turning, v3::cross(arm, *own))),
        )
    });
    assert!(v3::distance(force, state.force) < 1e-9 * weight);
    assert!(
        v3::distance(moment, state.moment) < 1e-9 * weight,
        "{moment:?}"
    );
}

/// The glider with its wing by the trained model and its tail by either
/// source, against a separate calculation of the same equations at 8 m/s:
/// elevator, lift-to-drag ratio, neutral point, lift slope.
#[test]
fn the_trained_sections_give_the_numbers_worked_out_apart() {
    let none = Control::none();
    for (tail, elevator, ratio, neutral, slope) in [
        (Source::Estimate, 1.49, 15.9, 0.0988, 5.86),
        (Source::Model, 0.31, 16.4, 0.0801, 5.67),
    ] {
        let model = model(glider_by([Source::Model, tail], 0.075, None));
        let results = model.results(Some(8.0), &none).expect("results");
        let level = results.level.expect("a level flight");
        let stall = results.stall.as_ref().expect("a stall");
        let found = results.neutral_point.expect("a neutral point");
        println!("{level:?} {stall:?} {found} {:?}", results.derivatives);
        assert!((level.angle - 0.35).abs() < 0.3, "{}", level.angle);
        assert!(
            (level.elevator - elevator).abs() < 0.3,
            "{}",
            level.elevator
        );
        assert!(
            (level.lift_to_drag - ratio).abs() < 0.8,
            "{}",
            level.lift_to_drag
        );
        assert!((stall.speed / 5.01 - 1.0).abs() < 0.03, "{}", stall.speed);
        assert!((stall.lift / 1.29 - 1.0).abs() < 0.05, "{}", stall.lift);
        assert!((found - neutral).abs() < 0.006, "{found}");
        let d = results.derivatives;
        assert!((d.lift_angle - slope).abs() < 0.4, "{}", d.lift_angle);
        assert!((d.roll_rolling + 0.604).abs() < 0.05, "{}", d.roll_rolling);
        // The tail's sections are below what either source is trusted at.
        let told = |w: &String| w.contains("outside the range");
        assert!(results.warnings.iter().any(told));
    }
}

/// The neutral point with other data of the same sections is the one of an
/// aircraft built with them, and the aircraft keeps its own data.
#[test]
fn other_section_data_give_their_own_neutral_point() {
    let none = Control::none();
    let mut own = model(glider(0.075, None));
    let before = own.neutral_point_at(8.0, 0.0, &none).expect("a point");
    let results = own.results(Some(8.0), &none).expect("results");
    let stored = results.neutral_point.expect("a neutral point");
    assert!((before - stored).abs() < 1e-6, "{before} {stored}");
    let by = [Source::Model, Source::Estimate];
    let built = model(glider_by(by, 0.075, None));
    let wanted = built.neutral_point_at(8.0, 0.0, &none).expect("a point");
    let found = own
        .neutral_point_with(glider_by(by, 0.075, None).sections, 8.0, 0.0, &none)
        .expect("a point");
    assert!((found - wanted).abs() < 1e-9, "{found} {wanted}");
    assert!(own.neutral_point_with(Vec::new(), 8.0, 0.0, &none).is_err());
    let after = own.neutral_point_at(8.0, 0.0, &none).expect("a point");
    assert!((after - before).abs() < 1e-12);
}

/// The whole result of the glider with its fuselage.
#[test]
fn a_glider_gives_every_result() {
    let model = model(glider(0.075, Some(fuselage())));
    let results = model.results(None, &Control::none()).expect("results");
    println!("{:?} {:?}", results.stall, results.best_glide);
    println!(
        "{:?} {:?} {:?}",
        results.neutral_point, results.stability_margin, results.derivatives
    );
    println!("{:?}", results.control_effects);
    println!("{:?}", results.warnings);
    let stall = results.stall.as_ref().expect("a stall");
    assert!((stall.speed / 5.21 - 1.0).abs() < 0.04, "{}", stall.speed);
    assert!((stall.lift / 1.19 - 1.0).abs() < 0.06, "{}", stall.lift);
    assert!(stall.first.starts_with("Wing stalls first"));
    let best = results.best_glide.expect("a glide");
    assert!(best.speed > stall.speed && best.lift_to_drag > 9.0 && best.lift_to_drag < 15.5);
    let glide = (1.0 / best.lift_to_drag).atan();
    assert!((best.glide_angle.to_radians() - glide).abs() < 1e-12);
    assert!(
        results
            .speeds
            .iter()
            .all(|r| r.lift_to_drag <= best.lift_to_drag + 1e-9)
    );
    assert!(
        results
            .speeds
            .windows(2)
            .all(|w| w[0].speed < w[1].speed && w[0].elevator < w[1].elevator)
    );
    // Without the fuselage 0.113; it moves the point forward by its part.
    let chord = results.reference.chord;
    let neutral = results.neutral_point.expect("a neutral point");
    assert!(results.fuselage_margin > 0.0);
    assert!(
        (neutral + results.fuselage_margin * chord - 0.113).abs() < 0.005,
        "{neutral}"
    );
    let margin = results.stability_margin.expect("a margin");
    assert!((margin - (neutral - 0.075) / chord).abs() < 1e-12);
    let d = results.derivatives;
    // Damped in every turning, the nose into the wind, the raised wing up.
    assert!(d.moment_angle < 0.0 && d.moment_pitching < -5.0);
    assert!(
        (-0.60..-0.40).contains(&d.roll_rolling),
        "{}",
        d.roll_rolling
    );
    assert!(d.yaw_yawing < 0.0 && d.yaw_sideslip > 0.0 && d.roll_sideslip < 0.0);
    assert!(d.roll_yawing > 0.0);
    // Trailing edge down on the tail: nose down; positive ailerons roll to
    // the right; positive rudder turns the nose to the right.
    let [elevator, ailerons, rudder] = &results.control_effects[..] else {
        panic!("three controls");
    };
    assert!(elevator.pitch < 0.0 && elevator.roll.abs() < 1e-6);
    assert!(ailerons.roll > 0.0 && ailerons.lift.abs() < 1e-3);
    assert!(rudder.yaw > 0.0 && rudder.pitch.abs() < 0.1 * elevator.pitch.abs());
    // The curves by angle go past the highest lift and hold the parts.
    let highest = results.angles.iter().map(|r| r.lift).fold(0.0, f64::max);
    assert!(results.angles.last().expect("a row").lift < highest);
    for row in &results.angles {
        let sum = row.induced_drag + row.profile_drag + row.body_drag;
        assert!((sum / row.drag - 1.0).abs() < 0.05, "{row:?}");
    }
    // What the test flight takes.
    let count = results.strips.len();
    assert_eq!(results.influence.len(), count * count);
    assert_eq!(results.in_flight.rows.len(), count);
    assert_eq!(
        results.at_stall.as_ref().expect("a stall").rows.len(),
        count
    );
    assert!(results.warnings.iter().any(|w| w.contains("Reynolds")));
    assert!(!results.warnings.iter().any(|w| w.contains("fuselage")));
    assert!(!results.warnings.iter().any(|w| w.contains("not stable")));
}

/// Moving the mass moves the margin by exactly that, not the neutral point.
#[test]
fn the_margin_moves_with_the_mass() {
    let found: Vec<(f64, f64)> = [0.070, 0.090]
        .iter()
        .map(|&center| {
            let model = model(glider(center, None));
            let state = model
                .level(8.0, None, &Control::none())
                .expect("a state")
                .expect("a balance");
            let (_, margin) = model.derivatives(&state, &Control::none()).expect("slopes");
            (margin, center + margin * model.reference.chord)
        })
        .collect();
    println!("{found:?}");
    assert!((found[0].1 - found[1].1).abs() < 5e-4);
    let chord = 0.02 / (found[0].0 - found[1].0);
    assert!((chord - 0.187).abs() < 0.01, "{chord}");
}

/// Too far back the aircraft is not stable, and the result says so.
#[test]
fn a_center_of_gravity_too_far_back_is_told() {
    let model = model(glider(0.13, None));
    let state = model
        .level(8.0, None, &Control::none())
        .expect("a state")
        .expect("a balance");
    let (slopes, margin) = model.derivatives(&state, &Control::none()).expect("slopes");
    assert!(margin < 0.0 && slopes.moment_angle > 0.0);
    let results = model.results(Some(8.0), &Control::none()).expect("results");
    let margin = results.stability_margin.expect("a margin");
    assert!(margin < 0.0, "{margin}");
    let told = "The aircraft is not stable: its center of gravity lies behind the neutral point.";
    assert!(
        results.warnings.iter().any(|w| w == told),
        "{:?}",
        results.warnings
    );
}

/// An aircraft without an elevator flies at the angle and speed its balance
/// gives.
#[test]
fn without_an_elevator_it_flies_by_itself() {
    let mut aircraft = glider(0.075, None);
    aircraft.controls.clear();
    let model = model(aircraft);
    let state = model
        .by_itself(&Control::none())
        .expect("a state")
        .expect("a balance");
    println!(
        "{:.2} m/s at {:.2}°",
        state.speed(),
        state.alpha().to_degrees()
    );
    assert!((state.lift / (0.6 * GRAVITY) - 1.0).abs() < 1e-9);
    assert!(state.pitching().abs() < 1e-8);
    // Computed apart, as in `level_flight_is_balanced`.
    assert!((state.alpha().to_degrees() - 1.43).abs() < 0.4);
    assert!((state.speed() - 7.49).abs() < 0.4);
}

#[test]
fn a_cancelled_calculation_stops() {
    let flag = AtomicBool::new(false);
    let count = std::cell::Cell::new(0);
    let progress = |_, _| {
        count.set(count.get() + 1);
        if count.get() == 3 {
            flag.store(true, Ordering::Relaxed);
        }
    };
    let control = Control::none().with_cancel(&flag).with_progress(&progress);
    let result =
        Model::new(glider(0.075, None), &control).and_then(|model| model.results(None, &control));
    assert_eq!(result.err(), Some(AeroError::Cancelled));
}

/// A slender body's turning moment: twice the pressure times the volume
/// times the difference of the air's shares, which for an ellipsoid ten
/// times as long as thick are 0.021 and 0.960 (Lamb, "Hydrodynamics";
/// quoted by Munk).
#[test]
fn a_fuselage_turns_across_the_flow() {
    let (along, across) = mitcad_aero::fuselage::moved_air(9.97);
    assert!((along - 0.021).abs() < 0.001 && (across - 0.960).abs() < 0.001);
    // Its middle at the point the moment is about.
    let mut body = fuselage();
    for cut in &mut body.cuts {
        cut.at[0] -= 0.25;
    }
    let air = sea_level();
    let (_, up) = body.load(&Motion::straight(10.0, 0.01, 0.0), &air);
    let (_, down) = body.load(&Motion::straight(10.0, -0.01, 0.0), &air);
    let slope = (up[1] - down[1]) / 0.02 / (0.5 * air.density * 100.0);
    assert!((slope / body.moment_slope() - 1.0).abs() < 0.02, "{slope}");
    // Nose up with the flow from below; from the right the nose turns left.
    assert!(up[1] > 0.0);
    let (_, side) = body.load(&Motion::straight(10.0, 0.0, 0.05), &air);
    assert!(side[2] > 0.0);
}

/// A body of 700 by 70 mm at 10 m/s with an elliptic nose and its largest cut
/// from 20 to 60 % of its length. Its friction is worth 308 mm² with its end
/// cut off square. Hoerner's relation of a base's suction (Saltzman, Wang and
/// Iliff, Journal of Spacecraft and Rockets 44(2), 2007, equation (11)) adds
/// 0.029 / √(308 / 3848) · 3848 = 395 mm², so the whole is 2.28 times the
/// friction; an end half as wide makes it 1.2 times, a pointed one adds
/// nothing.
#[test]
fn a_cut_off_tail_drags_behind_it() {
    let body = |end: f64| {
        let cuts = (0..200).map(|i| {
            let t = f64::from(i) / 199.0;
            let radius = 0.035
                * if t < 0.2 {
                    (1.0 - ((0.2 - t) / 0.2).powi(2)).max(0.0).sqrt()
                } else if t < 0.6 {
                    1.0
                } else {
                    1.0 - (1.0 - end) * ((t - 0.6) / 0.4).powf(1.5)
                };
            BodyCut {
                at: [0.7 * t, 0.0, 0.0],
                area: PI * radius * radius,
                perimeter: 2.0 * PI * radius,
                width: 2.0 * radius,
                height: 2.0 * radius,
            }
        });
        Fuselage {
            cuts: cuts.collect(),
            rough: false,
        }
    };
    let air = sea_level();
    let square = body(1.0);
    let friction = 1e6 * square.friction_area(10.0, &air);
    let whole = 1e6 * square.drag_area(10.0, &air);
    assert!((friction - 308.0).abs() < 4.0, "{friction}");
    assert!((whole - friction - 395.0).abs() < 5.0, "{whole}");
    for (end, times) in [(1.0, 2.28), (0.5, 1.2), (0.0, 1.0)] {
        let body = body(end);
        let found = body.drag_area(10.0, &air) / body.friction_area(10.0, &air);
        assert!((found - times).abs() < 0.03, "{end}: {found}");
    }
}

/// The friction of a tube of 700 by 70 mm, smooth and rough. At 8 m/s its
/// Reynolds number is 383,000. Smooth it is Blasius' laminar plate, 1.328/√Re
/// = 0.002145; rough a turbulent one, by the law of Kármán and Schoenherr
/// (0.242/√c = log10(Re c), solved apart) 0.005341. The code's own turbulent
/// law, Prandtl's and Schlichting's, lies within 1 % of that. Raymer's factor
/// for a body ten times as long as thick is 1.085, the skin 0.1539 m². At
/// 15 m/s (719,000) a smooth tube's flow turns turbulent on the way, which
/// leaves half of the rough one's friction.
#[test]
fn a_rough_body_drags_two_and_a_half_times_as_much() {
    let tube = |rough: bool| {
        let cut = |x: f64| BodyCut {
            at: [x, 0.0, 0.0],
            area: PI * 0.035 * 0.035,
            perimeter: PI * 0.07,
            width: 0.07,
            height: 0.07,
        };
        Fuselage {
            cuts: vec![cut(0.0), cut(0.35), cut(0.7)],
            rough,
        }
    };
    let air = sea_level();
    let skin = 1.085 * PI * 0.07 * 0.7;
    let friction = |rough: bool, speed: f64| tube(rough).friction_area(speed, &air) / skin;
    let (smooth, rough) = (friction(false, 8.0), friction(true, 8.0));
    println!("at 8 m/s {smooth:.6} {rough:.6}");
    assert!((smooth / 0.002_145 - 1.0).abs() < 0.003, "{smooth}");
    assert!((rough / 0.005_341 - 1.0).abs() < 0.012, "{rough}");
    let times = friction(true, 15.0) / friction(false, 15.0);
    assert!((times - 1.99).abs() < 0.02, "{times}");
}

/// The nose turns into the wind by the fin's side force at its arm, less the
/// ideal flow's turning of the fuselage. The fin of 0.0216 m² stands on a
/// tailplane, where its slope is 2.98 a radian (as in
/// `a_fin_on_a_tailplane_steers_half_as_much_more`); its quarter chord lies
/// 829 mm behind the center of gravity in the mean. By the wing's 0.32 m² and
/// 1.6 m that is 0.1042. The body of revolution holds π · 0.035² · 0.9 · 3π/16
/// = 2040 cm³; Lamb's integrals for its fineness of 12.9, evaluated apart,
/// give shares of 0.0139 and 0.9729, so it takes 2 · 0.00204 · 0.959 / 0.512
/// = 0.0076 away; its friction and the drag across it, behind the center of
/// gravity, give some 0.0002 back. The center of the fin's lift is known to
/// about 1 % of the arm and its slope to 1 %.
#[test]
fn a_fin_turns_the_nose_into_the_wind_and_a_fuselage_out_of_it() {
    let slope = |fuselage: Option<Fuselage>| {
        let flat = |x: f64, y: f64, z: f64, chord: f64| at(x, y, z, chord, 0.0, 0);
        let model = model(Aircraft {
            surfaces: vec![
                surface(
                    "Wing",
                    Role::Wing,
                    vec![flat(-0.05, 0.0, 0.0, 0.2), flat(-0.05, 0.8, 0.0, 0.2)],
                ),
                surface(
                    "Tailplane",
                    Role::Tailplane,
                    vec![flat(0.8, 0.0, 0.0, 0.12), flat(0.8, 0.25, 0.0, 0.12)],
                ),
                surface(
                    "Fin",
                    Role::Fin,
                    vec![flat(0.8, 0.0, 0.0, 0.14), flat(0.84, 0.0, 0.18, 0.10)],
                ),
            ],
            controls: Vec::new(),
            sections: vec![ideal(0.0)],
            fuselage,
            mass: Some(Mass {
                mass: 0.6,
                center: [0.02, 0.0, 0.0],
                inertia: [[0.03, 0.0, 0.0], [0.0, 0.02, 0.0], [0.0, 0.0, 0.05]],
            }),
            extra_drag_area: 0.0,
            air: sea_level(),
        });
        // Little wind from the side: the drag of the flow across the body
        // grows with its square.
        let yaw = |sideslip: f64| {
            let motion = Motion::straight(10.0, 0.0, sideslip);
            model
                .state(&motion, &[], None, &Control::none())
                .expect("a state")
                .moment[2]
        };
        let pressure = 0.5 * sea_level().density * 100.0;
        -(yaw(0.005) - yaw(-0.005)) / 0.01 / (pressure * 0.32 * 1.6)
    };
    let bare = slope(None);
    let whole = slope(Some(fuselage()));
    println!("without a fuselage {bare:.4}, with one {whole:.4}");
    assert!((bare / 0.1042 - 1.0).abs() < 0.025, "{bare}");
    assert!((bare - whole - 0.0074).abs() < 0.0003, "{whole}");
}

/// At a typed speed whose Reynolds number is trusted the stall may still lie
/// below 60,000, where the method's own limits call it uncertain: 0.3 kg on
/// this wing stall at about 3.7 m/s, which on its mean chord of 0.19 m is
/// 47,000. That is told; at 1.2 kg the stall lies at 94,000.
#[test]
fn an_uncertain_stall_is_told_at_a_typed_speed() {
    for (weight, told) in [(0.3, true), (1.2, false)] {
        let mut aircraft = glider(0.075, None);
        if let Some(mass) = &mut aircraft.mass {
            mass.mass = weight;
        }
        let results = model(aircraft)
            .results(Some(12.0), &Control::none())
            .expect("results");
        assert!(results.stall.is_some());
        let uncertain = |w: &String| w.starts_with("The stall speed is uncertain");
        assert_eq!(
            results.warnings.iter().any(uncertain),
            told,
            "{weight}: {:?}",
            results.warnings
        );
    }
}
