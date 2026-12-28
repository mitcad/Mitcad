// SPDX-License-Identifier: MIT
//! Aircraft that are not a wing with a tailplane and a fin behind it
//! (mitcad#6634): a canard, a V-tail, a second wing. What the flight makes of
//! each is held to the study it comes from, and both to a vortex ring lattice
//! written apart (Katz and Plotkin, chapter 12: its own rings on the bent
//! surfaces, its own forces), its values followed to meshes without end.

use mitcad_aero::{
    Aircraft as StudyAircraft, Control, ControlKind, ControlSurface, Division, Mass as StudyMass,
    Model, Motion, Role, Surface,
};
use mitcad_flight::{Controls, Flow, TrimWanted, find_trim, from_aerodynamics};

use crate::study::{Flapped, settled, surface};
use crate::support::{AIR, near};

const SPEED: f64 = 10.0;

/// The aircraft of these surfaces, the elevator the whole of one of them, its
/// sections without drag as the ring lattice's.
fn built(surfaces: Vec<Surface>, elevator: Option<usize>, center: f64) -> Model {
    let controls = elevator.map(|surface| ControlSurface {
        name: "Elevator".to_owned(),
        kind: ControlKind::Elevator,
        surface,
        from: 0.0,
        to: 1.0,
        hinge: 0.75,
    });
    let aircraft = StudyAircraft {
        surfaces,
        controls: controls.into_iter().collect(),
        sections: vec![
            Box::new(Flapped { drag: 0.0 }),
            Box::new(Flapped { drag: 0.0 }),
        ],
        fuselage: None,
        mass: Some(StudyMass {
            mass: 0.6,
            center: [center, 0.0, 0.0],
            inertia: [[0.045, 0.0, 0.0], [0.0, 0.032, 0.0], [0.0, 0.0, 0.075]],
        }),
        extra_drag_area: 0.0,
        air: AIR,
    };
    let division = |s: &Surface| Division {
        strips: if s.role == Role::Wing { 24 } else { 32 },
        panels: 4,
    };
    Model::divided(aircraft, &division, &Control::none()).expect("a study")
}

/// A straight wing of 1.6 m with a chord of 0.16 m, flat.
fn wing() -> Surface {
    let ends = [[0.0, 0.0, 0.0], [0.0, 0.8, 0.0]];
    surface("Wing", Role::Wing, ends, [0.16; 2], 0.0)
}

/// A canard of 0.5 m half a metre ahead of the wing.
fn canard() -> Model {
    let ends = [[-0.5, 0.0, 0.1], [-0.5, 0.25, 0.1]];
    let canard = surface("Canard", Role::Tailplane, ends, [0.1; 2], 0.0);
    built(vec![wing(), canard], Some(1), -0.08)
}

/// Two panels of 0.25 m, raised by 40°, as the tail.
fn vee() -> Model {
    let (sin, cos) = f64::to_radians(40.0).sin_cos();
    let ends = [[0.65, 0.0, 0.02], [0.65, 0.25 * cos, 0.02 + 0.25 * sin]];
    let tail = surface("V-tail", Role::Tailplane, ends, [0.1; 2], 0.0);
    built(vec![wing(), tail], Some(1), 0.02)
}

/// What the moments change by: the pitching moment by a radian of angle of
/// attack and by a radian of the elevator toward "nose up", the turning
/// moment by a radian of sideslip (N·m, nose up and to the right positive).
#[derive(Clone, Copy, Debug)]
struct Slopes {
    angle: f64,
    elevator: f64,
    sideslip: f64,
}

const STEP: f64 = 0.01;

/// In the study; its elevator turns `way` for the nose to rise, 1 with the
/// trailing edge down.
fn studied(model: &Model, way: f64) -> Slopes {
    let moment = |alpha: f64, sideslip: f64, elevator: f64| {
        let motion = Motion::straight(SPEED, alpha, sideslip);
        model
            .state(&motion, &[way * elevator], None, &Control::none())
            .expect("a state")
            .moment
    };
    let by = |up: [f64; 3], down: [f64; 3], axis: usize| (up[axis] - down[axis]) / (2.0 * STEP);
    Slopes {
        angle: by(moment(STEP, 0.0, 0.0), moment(-STEP, 0.0, 0.0), 1),
        elevator: by(moment(0.0, 0.0, STEP), moment(0.0, 0.0, -STEP), 1),
        // The study's z axis is up.
        sideslip: -by(moment(0.0, STEP, 0.0), moment(0.0, -STEP, 0.0), 2),
    }
}

fn flown(model: Model) -> Slopes {
    let full = mitcad_aero::aircraft::LARGEST_DEFLECTION;
    let mut aircraft = from_aerodynamics(model).expect("an aircraft");
    let mut moment = |alpha: f64, sideslip: f64, elevator: f64| {
        let flow = Flow {
            velocity: [
                SPEED * alpha.cos() * sideslip.cos(),
                SPEED * sideslip.sin(),
                SPEED * alpha.sin() * sideslip.cos(),
            ],
            turn: [0.0; 3],
            down: [0.0, 0.0, 1.0],
            density: AIR.density,
            viscosity: AIR.viscosity,
        };
        let controls = Controls {
            elevator: elevator / full,
            ..Controls::default()
        };
        assert!(aircraft.air.settle(&flow, &controls));
        aircraft.load(&flow, &controls).moment
    };
    let by = |up: [f64; 3], down: [f64; 3], axis: usize| (up[axis] - down[axis]) / (2.0 * STEP);
    Slopes {
        angle: by(moment(STEP, 0.0, 0.0), moment(-STEP, 0.0, 0.0), 1),
        elevator: by(moment(0.0, 0.0, STEP), moment(0.0, 0.0, -STEP), 1),
        sideslip: by(moment(0.0, STEP, 0.0), moment(0.0, -STEP, 0.0), 2),
    }
}

/// The stiffness against the ring lattice within 3 %, the elevator within
/// 6 %: a flap on a surface five times as long as deep is worth a little more
/// than the section's theory says, which the ring lattice bends and the study
/// reads from its section. The flight within 3 % of the study.
fn agree(name: &str, model: Model, way: f64, ring: Slopes) {
    let study = studied(&model, way);
    let flight = flown(model);
    println!("{name}: {ring:?}, the study {study:?}, the flight {flight:?}");
    for (what, ring, study, flight, within) in [
        ("angle", ring.angle, study.angle, flight.angle, 0.03),
        (
            "elevator",
            ring.elevator,
            study.elevator,
            flight.elevator,
            0.06,
        ),
        (
            "sideslip",
            ring.sideslip,
            study.sideslip,
            flight.sideslip,
            0.03,
        ),
    ] {
        if ring == 0.0 {
            // Nothing stands up and nothing drags: no turning moment.
            near(study, 0.0, 1e-6, &format!("{name}, {what}, the study"));
            near(flight, 0.0, 1e-6, &format!("{name}, {what}, the flight"));
        } else {
            near(
                study / ring,
                1.0,
                within,
                &format!("{name}, {what}, the study"),
            );
            near(
                flight / study,
                1.0,
                0.03,
                &format!("{name}, {what}, the flight"),
            );
        }
    }
}

/// A canard's elevator raises the nose with its trailing edge down.
#[test]
fn a_canard_steers_and_steadies_as_a_lattice_apart() {
    let ring = Slopes {
        angle: -3.50,
        elevator: 3.08,
        sideslip: 0.0,
    };
    agree("canard", canard(), 1.0, ring);
    // So it balances the aircraft: the study's elevator is positive with the
    // trailing edge down, the flight's with the nose up.
    let study = canard();
    let level = study
        .level(9.0, None, &Control::none())
        .expect("a state")
        .expect("a balance");
    let elevator = study.elevator_of(&level).to_degrees();
    let wanted = TrimWanted::AtSpeed {
        speed: 9.0,
        throttle: 0.0,
    };
    let mut aircraft = from_aerodynamics(canard()).expect("an aircraft");
    let trim = find_trim(&mut aircraft, wanted).expect("balanced");
    let full = mitcad_aero::aircraft::LARGEST_DEFLECTION.to_degrees();
    assert!(elevator > 1.0, "{elevator}");
    near(full * trim.elevator, elevator, 0.5, "elevator");
    let angle = level.alpha().to_degrees();
    near(trim.angle_of_attack.to_degrees(), angle, 0.3, "angle");
}

/// A V-tail steadies the aircraft up and down and to the sides: by the
/// panels' area times the squares of the cosine and the sine of their rise,
/// but for what each panel does to the other (Purser and Campbell, NACA
/// Report 823, 1945), which the ring lattice has in it.
#[test]
fn a_v_tail_steadies_both_ways_as_a_lattice_apart() {
    let ring = Slopes {
        angle: -5.28,
        elevator: 4.24,
        sideslip: 2.00,
    };
    agree("V-tail", vee(), -1.0, ring);
}

/// Two like wings of 1.5 m one 0.3 m above the other share the lift and have
/// 0.761 of the induced drag an elliptic wing alone has with it: by a lifting
/// line of two wings solved apart. Prandtl's formula for elliptic lift, `(1 +
/// σ) / 2` with σ = 0.485 at this gap (NACA Report 116, 1921), gives 0.743; a
/// rectangular wing alone of this aspect ratio has 1.063. Moving one forward
/// changes nothing for the same lift (Munk, NACA Report 121). The lift at 5°
/// is the ring lattice's 12.5 N, where a wing alone has 7.2.
///
/// The drag's share is held to 0.03: the flight's strips give 0.745 in a
/// program apart, between the formula and the line, which leaves 0.014 below
/// it. Wings that did not feel each other would have 1.063 / 2 = 0.53, one
/// wing with all the lift 1.06.
#[test]
fn a_second_wing_shares_the_lift_and_the_drag() {
    for stagger in [0.0, 0.1] {
        let pair = || {
            let wing = |name: &str, x: f64, z: f64| {
                let ends = [[x, 0.0, z], [x, 0.75, z]];
                surface(name, Role::Wing, ends, [0.2; 2], 0.0)
            };
            let wings = vec![wing("Lower", 0.0, 0.0), wing("Upper", -stagger, 0.3)];
            built(wings, None, 0.05)
        };
        let (_, [lift, drag]) = settled(pair(), SPEED, 5.0, [0.0; 3]);
        let pressure = 0.5 * AIR.density * SPEED * SPEED;
        let share = drag * std::f64::consts::PI * pressure * 1.5 * 1.5 / (lift * lift);
        println!("stagger {stagger}: lift {lift:.3} N, drag {share:.4} of an elliptic wing's");
        near(lift, 12.5, 0.4, "lift");
        near(share, 0.761, 0.03, "induced drag");
        let motion = Motion::straight(SPEED, f64::to_radians(5.0), 0.0);
        let model = pair();
        let study = model
            .state(&motion, &[], None, &Control::none())
            .expect("a state");
        near(lift / study.lift, 1.0, 0.01, "lift by the study's");
        let want = study.induced_drag * (lift / study.lift).powi(2);
        near(drag / want, 1.0, 0.02, "drag by the study's");
    }
}
