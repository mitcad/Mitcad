// SPDX-License-Identifier: MIT
//! The flight against the aerodynamics study it comes from: the same
//! glider, given as the study takes it, balances and lifts as the study
//! says.

use mitcad_aero::{
    Aircraft as StudyAircraft, BodyCut, Control, ControlKind, ControlSurface, Division, Fuselage,
    Mass as StudyMass, Model, Motion, Role, Station, Surface,
};
use mitcad_airfoil::{Reading, SectionData};
use mitcad_flight::{Flow, Quat, State, Trim, TrimWanted, find_trim, from_aerodynamics};

use crate::support::{AIR, TestSection, near};

const CHORD: f64 = 0.16;

pub fn surface(
    name: &str,
    role: Role,
    ends: [[f64; 3]; 2],
    chords: [f64; 2],
    twist: f64,
) -> Surface {
    let station = |k: usize| Station {
        leading: ends[k],
        chord: chords[k],
        twist,
        section: usize::from(role != Role::Wing),
    };
    Surface {
        name: name.to_owned(),
        role,
        stations: vec![station(0), station(1)],
        mirrored: role != Role::Fin,
    }
}

/// A glider of 1.6 m span, x aft and z up, its center of gravity `center`
/// metres behind the wing's quarter chord; its wing's tips `swept` metres
/// further aft than its middle.
fn study(center: f64, swept: f64) -> Model {
    let wing = surface(
        "Wing",
        Role::Wing,
        [[-0.04, 0.0, 0.0], [swept - 0.04, 0.8, 0.07]],
        [CHORD; 2],
        3.0_f64.to_radians(),
    );
    let tail = surface(
        "Tailplane",
        Role::Tailplane,
        [[0.675, 0.0, 0.02], [0.675, 0.225, 0.02]],
        [0.1; 2],
        2.0_f64.to_radians(),
    );
    let fin = surface(
        "Fin",
        Role::Fin,
        [[0.69, 0.0, 0.02], [0.69, 0.0, 0.2]],
        [0.11; 2],
        0.0,
    );
    let control = |name: &str, kind, surface, from| ControlSurface {
        name: name.to_owned(),
        kind,
        surface,
        from,
        to: 1.0,
        hinge: 0.7,
    };
    let sections: Vec<Box<dyn SectionData>> = vec![
        Box::new(TestSection {
            zero_lift: -2.0_f64.to_radians(),
            moment: -0.04,
            drag: 0.022,
            ..TestSection::default()
        }),
        Box::new(TestSection {
            drag: 0.02,
            ..TestSection::default()
        }),
    ];
    let aircraft = StudyAircraft {
        surfaces: vec![wing, tail, fin],
        controls: vec![
            control("Elevator", ControlKind::Elevator, 1, 0.0),
            control("Ailerons", ControlKind::Aileron, 0, 0.5),
            control("Rudder", ControlKind::Rudder, 2, 0.0),
        ],
        sections,
        fuselage: None,
        mass: Some(StudyMass {
            mass: 0.6,
            center: [center, 0.0, 0.0],
            inertia: [[0.045, 0.0, 0.0], [0.0, 0.032, 0.0], [0.0, 0.0, 0.075]],
        }),
        extra_drag_area: 0.0,
        air: AIR,
    };
    // Fewer strips than usual keep the test short; both take the same.
    let division = |s: &Surface| Division {
        strips: if s.role == Role::Wing { 20 } else { 8 },
        panels: 4,
    };
    Model::divided(aircraft, &division, &Control::none()).expect("a study")
}

fn at_speed(center: f64) -> Trim {
    let mut aircraft = from_aerodynamics(study(center, 0.0)).expect("an aircraft");
    let wanted = TrimWanted::AtSpeed {
        speed: 9.0,
        throttle: 0.0,
    };
    find_trim(&mut aircraft, wanted).expect("balanced")
}

/// Balanced at 9 m/s: angle of attack within 0.3°, the elevator within 1°,
/// the neutral point within 2 % of the chord.
#[test]
fn the_flight_balances_as_the_study() {
    let center = 0.05;
    let model = study(center, 0.0);
    let results = model.results(Some(9.0), &Control::none()).expect("results");
    let level = results.level.expect("a level flight");
    let trim = at_speed(center);
    near(trim.angle_of_attack.to_degrees(), level.angle, 0.3, "angle");
    // The study's elevator is positive with its trailing edge down.
    let full = mitcad_aero::aircraft::LARGEST_DEFLECTION.to_degrees();
    near(-full * trim.elevator, level.elevator, 1.0, "elevator");
    let behind = results.neutral_point.expect("a neutral point") - center;
    near(
        trim.neutral_point_behind / CHORD,
        behind / CHORD,
        0.02,
        "neutral point",
    );
    // The glide: the study's in degrees below the horizon.
    near(-trim.climb.to_degrees(), level.glide_angle, 0.3, "glide");
}

/// In the same flow the settled strips lift and turn as the study's, with a
/// straight and with a swept wing: the lattice's own response is in them.
#[test]
fn the_settled_strips_are_the_studys_solution() {
    for (swept, within) in [(0.0, 0.01), (0.4, 0.02)] {
        let model = study(0.05, swept);
        for degrees in [0.0, 4.0] {
            let alpha = f64::to_radians(degrees);
            let motion = Motion::straight(10.0, alpha, 0.0);
            let want = model
                .state(&motion, &model.neutral(), None, &Control::none())
                .expect("a state");
            let mut aircraft = from_aerodynamics(study(0.05, swept)).expect("an aircraft");
            let flow = Flow {
                velocity: [10.0 * alpha.cos(), 0.0, 10.0 * alpha.sin()],
                turn: [0.0; 3],
                down: [0.0, 0.0, 1.0],
                density: AIR.density,
                viscosity: AIR.viscosity,
            };
            let none = Default::default();
            assert!(aircraft.air.settle(&flow, &none));
            let got = aircraft.load(&flow, &none);
            let (sin, cos) = alpha.sin_cos();
            let lift = got.force[0] * sin - got.force[2] * cos;
            near(lift / want.lift, 1.0, within, "lift");
            // The study takes the induced drag from the wake far behind, the
            // strips theirs from the downwash at the wing.
            let drag = -(got.force[0] * cos + got.force[2] * sin);
            near(drag / want.drag, 1.0, 0.10, "drag");
            // Over the lift on the chord's arm: 2 % of the chord.
            near(
                (got.moment[1] - want.moment[1]) / (want.lift * CHORD),
                0.0,
                0.02,
                "pitching moment",
            );
        }
    }
}

/// In a sideslip they roll as the study's, a flat wing too: the vortices
/// along the chords and the wake that goes to the side are in them. The
/// study's own roll is held to NACA Report 1269 in the study's tests.
#[test]
fn a_sideslip_rolls_the_flight_as_the_study() {
    let flat = || wing_alone(0.8, [0.2, 0.2], 0.0, 0.05, 0.01);
    let glider = || study(0.05, 0.0);
    let alike: [(&dyn Fn() -> Model, f64); 2] = [(&flat, 0.08), (&glider, 0.05)];
    for (model, within) in alike {
        let (sin, cos) = f64::to_radians(4.0).sin_cos();
        let side = f64::to_radians(5.0);
        let study = model();
        let motion = Motion::straight(10.0, f64::to_radians(4.0), side);
        let want = study
            .state(&motion, &study.neutral(), None, &Control::none())
            .expect("a state");
        let mut aircraft = from_aerodynamics(model()).expect("an aircraft");
        let flow = Flow {
            velocity: [
                10.0 * cos * side.cos(),
                10.0 * side.sin(),
                10.0 * sin * side.cos(),
            ],
            turn: [0.0; 3],
            down: [0.0, 0.0, 1.0],
            density: AIR.density,
            viscosity: AIR.viscosity,
        };
        let none = Default::default();
        assert!(aircraft.air.settle(&flow, &none));
        let got = aircraft.load(&flow, &none).moment[0];
        // The study's x is aft: to the left, away from the wind.
        println!("roll {got:.4} N·m, the study {:.4}", -want.moment[0]);
        assert!(got < 0.0);
        near(got / -want.moment[0], 1.0, within, "roll");
    }
}

/// The study's rolling and turning controls keep their sense in flight.
#[test]
fn the_studys_controls_keep_their_sense() {
    let mut aircraft = from_aerodynamics(study(0.05, 0.0)).expect("an aircraft");
    let flow = Flow {
        velocity: [10.0, 0.0, 0.0],
        turn: [0.0; 3],
        down: [0.0, 0.0, 1.0],
        density: AIR.density,
        viscosity: AIR.viscosity,
    };
    let mut moment = |elevator: f64, ailerons: f64, rudder: f64| {
        let controls = mitcad_flight::Controls {
            elevator,
            ailerons,
            rudder,
            throttle: 0.0,
        };
        aircraft.air.settle(&flow, &controls);
        aircraft.load(&flow, &controls).moment
    };
    let rest = moment(0.0, 0.0, 0.0);
    assert!(moment(0.2, 0.0, 0.0)[1] > rest[1] + 1e-3, "nose up");
    assert!(moment(0.0, 0.2, 0.0)[0] > rest[0] + 1e-3, "to the right");
    assert!(moment(0.0, 0.0, 0.2)[2] > rest[2] + 1e-3, "nose right");
}

/// Thin airfoil theory's section with a flap of a quarter of the chord
/// (Glauert; Abbott and von Doenhoff, "Theory of Wing Sections", chapter 4):
/// a turn of the flap is worth 0.609 of it as an angle and turns the section
/// by −0.650 for each radian. No stall.
pub struct Flapped {
    pub drag: f64,
}

impl SectionData for Flapped {
    fn at(&self, alpha: f64, _reynolds: f64, deflection: f64) -> Reading {
        let cl = 2.0 * std::f64::consts::PI * (alpha + 0.609 * deflection);
        Reading {
            cl,
            cd: self.drag,
            cm: -0.650 * deflection,
            attached_lift: cl,
            stalled: false,
        }
    }

    fn stall(&self, _reynolds: f64, _deflection: f64) -> (f64, f64) {
        (-1.5, 1.5)
    }

    fn trusts(&self, _reynolds: f64) -> bool {
        true
    }
}

const TAILLESS_AREA: f64 = 0.288;
const TAILLESS_CHORD: f64 = 0.245;

/// A flying wing of 1.2 m, its leading edge swept by 27°, chords of 0.30 and
/// 0.18 m, 3° of washout, its center of gravity 8 % of the mean chord ahead of
/// the neutral point; its elevator from the middle to `to` of the half span.
fn tailless(to: f64) -> Model {
    let mut wing = surface(
        "Wing",
        Role::Wing,
        [
            [0.0, 0.0, 0.0],
            [0.6 * 27.0_f64.to_radians().tan(), 0.6, 0.0],
        ],
        [0.30, 0.18],
        0.0,
    );
    wing.stations[1].twist = -3.0_f64.to_radians();
    let aircraft = StudyAircraft {
        surfaces: vec![wing],
        controls: vec![ControlSurface {
            name: "Elevator".to_owned(),
            kind: ControlKind::Elevator,
            surface: 0,
            from: 0.0,
            to,
            hinge: 0.75,
        }],
        sections: vec![Box::new(Flapped { drag: 0.012 })],
        fuselage: None,
        mass: Some(StudyMass {
            mass: 0.6,
            center: [0.176, 0.0, 0.0],
            inertia: [[0.03, 0.0, 0.0], [0.0, 0.01, 0.0], [0.0, 0.0, 0.04]],
        }),
        extra_drag_area: 0.0,
        air: AIR,
    };
    let division = |_: &Surface| Division {
        strips: 40,
        panels: 6,
    };
    Model::divided(aircraft, &division, &Control::none()).expect("a study")
}

/// A wing alone, half its span `half`, its leading edge swept by `sweep`
/// degrees, its center of gravity `center` behind its nose.
fn wing_alone(half: f64, chords: [f64; 2], sweep: f64, center: f64, drag: f64) -> Model {
    let back = half * sweep.to_radians().tan();
    let ends = [[0.0, 0.0, 0.0], [back, half, 0.0]];
    let aircraft = StudyAircraft {
        surfaces: vec![surface("Wing", Role::Wing, ends, chords, 0.0)],
        controls: Vec::new(),
        sections: vec![Box::new(Flapped { drag })],
        fuselage: None,
        mass: Some(StudyMass {
            mass: 0.6,
            center: [center, 0.0, 0.0],
            inertia: [[0.03, 0.0, 0.0], [0.0, 0.01, 0.0], [0.0, 0.0, 0.04]],
        }),
        extra_drag_area: 0.0,
        air: AIR,
    };
    let division = |_: &Surface| Division {
        strips: 40,
        panels: 6,
    };
    Model::divided(aircraft, &division, &Control::none()).expect("a study")
}

/// The settled load in a straight flight at `degrees` with these turning
/// rates, its lift and its drag.
pub fn settled(
    model: Model,
    speed: f64,
    degrees: f64,
    turn: [f64; 3],
) -> (mitcad_flight::Load, [f64; 2]) {
    let mut aircraft = from_aerodynamics(model).expect("an aircraft");
    let (sin, cos) = degrees.to_radians().sin_cos();
    let flow = Flow {
        velocity: [speed * cos, 0.0, speed * sin],
        turn,
        down: [0.0, 0.0, 1.0],
        density: AIR.density,
        viscosity: AIR.viscosity,
    };
    let none = Default::default();
    assert!(aircraft.air.settle(&flow, &none));
    let load = aircraft.load(&flow, &none);
    let [x, _, z] = load.force;
    (load, [x * sin - z * cos, -(x * cos + z * sin)])
}

/// The induced drag of a wing does not change with its sweep for the same
/// lift along the span (M. Munk, "The Minimum Induced Drag of Aerofoils",
/// NACA Report 121): the flight's is that of the wake far behind, as the
/// study's. (By the wash at the swept quarter chord it was 0.82 of it at 27°,
/// 0.77 at 35° and 1.14 at −20°.) So a flying wing of 1.2 m swept by 27°
/// glides 14.6 to 1 at a lift coefficient of 0.47 and a profile drag of 0.018,
/// by a lattice worked out apart, not 15.8.
#[test]
fn a_swept_wing_has_the_wakes_induced_drag() {
    for sweep in [-20.0, 0.0, 20.0, 35.0] {
        let of = || wing_alone(0.75, [0.2, 0.2], sweep, 0.1, 0.0);
        let (speed, degrees) = (10.0, 5.0);
        let (_, [lift, drag]) = settled(of(), speed, degrees, [0.0; 3]);
        let model = of();
        let motion = Motion::straight(speed, f64::to_radians(degrees), 0.0);
        let state = model
            .state(&motion, &model.neutral(), None, &Control::none())
            .expect("a state");
        let want = state.induced_drag * (lift / state.lift).powi(2);
        near(drag / want, 1.0, 0.02, &format!("swept by {sweep}°"));
    }
    let model = wing_alone(0.6, [0.30, 0.18], 27.0, 0.176, 0.018);
    let (_, [lift, drag]) = settled(model, 10.0, 7.0, [0.0; 3]);
    let coefficient = lift / (0.5 * AIR.density * 100.0 * TAILLESS_AREA);
    near(coefficient, 0.47, 0.01, "lift coefficient");
    near(lift / drag, 14.6, 0.3, "glide");
}

/// A wing without a tail damps its pitching by the angle the turning makes
/// along its chords (Katz and Plotkin, "Low-Speed Aerodynamics", 2nd ed.,
/// chapter 5): by hand `π/8 c² ρ V S / 2` = 0.026 N·m·s for a straight wing
/// of 1.5 m and the lift at three quarters of the chord on its arm; by a
/// lattice worked out apart 0.0390 in all, 0.0825 for a flying wing swept by
/// 27°. (By the turning at the quarter chord alone 0.002 and 0.025.)
#[test]
fn a_tailless_wing_keeps_its_pitch_damping() {
    for (half, chords, sweep, center, speed, degrees, want, within) in [
        (0.75, [0.2, 0.2], 0.0, 0.0323, 9.0, 6.9, 0.0390, 0.003),
        (0.6, [0.30, 0.18], 27.0, 0.176, 11.0, 6.1, 0.0825, 0.009),
    ] {
        let turning = |rate: f64| {
            let model = wing_alone(half, chords, sweep, center, 0.012);
            settled(model, speed, degrees, [0.0, rate, 0.0]).0.moment[1]
        };
        let damping = -(turning(0.01) - turning(-0.01)) / 0.02;
        near(damping, want, within, "pitch damping");
    }
}

/// An elevator is one piece on one hinge and turns one way, also on a swept
/// wing without a tail, whose middle lies ahead of the center of gravity:
/// "nose up" raises the nose. The pitching moment of a full input by two
/// lattices worked out apart: 0.082 and 0.088 with the elevator on the inner
/// 40 % of the span, 0.154 on 60 %, 0.314 on all of it. (Turned strip by
/// strip it was −0.082, −0.011 and 0.138.) The study is held to these; the
/// flight to the study, within 2 % of the chord for the lift the elevator
/// changes, as the settled strips are: its strips lift at their quarter
/// chord, the lattice farther aft near the middle of a swept wing.
#[test]
fn an_elevator_on_a_swept_wing_turns_one_way() {
    let (speed, alpha) = (11.0, 5.0_f64.to_radians());
    let size = 0.5 * AIR.density * speed * speed * TAILLESS_AREA * TAILLESS_CHORD;
    let flow = Flow {
        velocity: [speed * alpha.cos(), 0.0, speed * alpha.sin()],
        turn: [0.0; 3],
        down: [0.0, 0.0, 1.0],
        density: AIR.density,
        viscosity: AIR.viscosity,
    };
    let full = mitcad_aero::aircraft::LARGEST_DEFLECTION;
    for (to, want, within) in [(0.4, 0.085, 0.008), (0.6, 0.154, 0.012), (1.0, 0.314, 0.02)] {
        let model = tailless(to);
        let by_study = |input: f64| {
            // The trailing edge up.
            let turned = [-input * full];
            let motion = Motion::straight(speed, alpha, 0.0);
            let state = model.state(&motion, &turned, None, &Control::none());
            state.expect("a state").pitching()
        };
        let studied = (by_study(0.2) - by_study(-0.2)) / 0.4 / size;
        let mut aircraft = from_aerodynamics(tailless(to)).expect("an aircraft");
        let mut at = |elevator: f64| {
            let controls = mitcad_flight::Controls {
                elevator,
                ..Default::default()
            };
            assert!(aircraft.air.settle(&flow, &controls));
            aircraft.load(&flow, &controls)
        };
        let (up, down) = (at(0.2), at(-0.2));
        let flown = (up.moment[1] - down.moment[1]) / 0.4 / size;
        // The lift it changes, on an arm of the chord.
        let lift = (up.force[2] - down.force[2]).abs() / 0.4 * TAILLESS_CHORD / size;
        println!("{to}: {flown:.4}, the study {studied:.4}, by a lift of {lift:.3}");
        near(studied, want, within, "nose up in the study");
        near(flown, studied, 0.02 * lift, "as the study");
    }
    // So the aircraft balances at a speed, by raising it (7° of 25°).
    let mut aircraft = from_aerodynamics(tailless(0.4)).expect("an aircraft");
    let wanted = TrimWanted::AtSpeed {
        speed,
        throttle: 0.0,
    };
    let trim = find_trim(&mut aircraft, wanted).expect("balanced");
    near(trim.elevator, 0.29, 0.06, "elevator");
}

/// A flight ends when the aircraft touches the ground: banked by 30° its
/// half span of 0.8 m reaches 0.40 m under the center of gravity, less what
/// its tips stand higher (0.07 m · cos 30°); level, a belly of 60 mm does.
#[test]
fn a_wing_tip_or_the_belly_touches_the_ground_first() {
    let lowest = |aircraft: &mitcad_flight::Aircraft, roll: f64| {
        let state = State {
            position: [0.0, 0.0, -10.0],
            attitude: Quat::from_angles(f64::to_radians(roll), 0.0, 0.0),
            velocity: [9.0, 0.0, 0.0],
            turn: [0.0; 3],
        };
        10.0 - aircraft.lowest(&state)
    };
    let glider = from_aerodynamics(study(0.05, 0.0)).expect("an aircraft");
    let tip = 0.8 * 0.5 - 0.07 * 30.0_f64.to_radians().cos();
    for roll in [30.0, -30.0] {
        near(lowest(&glider, roll), tip, 0.01, "a tip under the center");
    }
    let mut model = study(0.05, 0.0);
    let cut = |x: f64| BodyCut {
        at: [x, 0.0, 0.0],
        area: 0.006,
        perimeter: 0.3,
        width: 0.06,
        height: 0.12,
    };
    model.aircraft.fuselage = Some(Fuselage {
        cuts: vec![cut(-0.2), cut(0.7)],
        rough: false,
    });
    let bodied = from_aerodynamics(model).expect("an aircraft");
    near(
        lowest(&bodied, 0.0),
        0.06,
        1e-9,
        "the belly under the center",
    );
}

/// A glider of 1 m span with a tapered wing raised by 5° and a flat tailplane,
/// its strips as many as usual where a fin stands on the tailplane. `fin`:
/// the heights of its root and its tip over the tailplane and how far it is
/// ahead of it (m).
fn hands_off_glider(fin: Option<[f64; 3]>, incidence: f64, tail: f64, center: f64) -> Model {
    let rise = 0.5 * 5.0_f64.to_radians().tan();
    let wing = surface(
        "Wing",
        Role::Wing,
        [[-0.03, 0.0, 0.0], [-0.01, 0.5, rise]],
        [0.12, 0.08],
        incidence.to_radians(),
    );
    let ends = [[0.41, 0.0, 0.0], [0.41, 0.17, 0.0]];
    let twist = tail.to_radians();
    let tail = surface("Tailplane", Role::Tailplane, ends, [0.075; 2], twist);
    let mut surfaces = vec![wing, tail];
    if let Some([root, tip, ahead]) = fin {
        let ends = [root, tip].map(|z| [0.41 - ahead, 0.0, z]);
        surfaces.push(surface("Fin", Role::Fin, ends, [0.075; 2], 0.0));
    }
    let aircraft = StudyAircraft {
        surfaces,
        controls: Vec::new(),
        sections: vec![
            Box::new(TestSection {
                zero_lift: -3.0_f64.to_radians(),
                moment: -0.07,
                drag: 0.02,
                ..TestSection::default()
            }),
            Box::new(TestSection {
                drag: 0.02,
                ..TestSection::default()
            }),
        ],
        fuselage: None,
        mass: Some(StudyMass {
            mass: 0.3,
            center: [center, 0.0, 0.0],
            inertia: [[0.01, 0.0, 0.0], [0.0, 0.008, 0.0], [0.0, 0.0, 0.018]],
        }),
        extra_drag_area: 0.0,
        air: AIR,
    };
    let division = |s: &Surface| Division {
        strips: match s.role {
            Role::Wing => 20,
            role => Division::of(role).strips,
        },
        panels: 4,
    };
    Model::divided(aircraft, &division, &Control::none()).expect("a study")
}

/// Without a speed it flies as the study says it does by itself, wherever the
/// fin is (mitcad#8089): on the tailplane, a little over it, under it, and
/// away from it. The lowest strip of a fin on the tailplane is 0.8 mm from
/// it, or 0.1 mm with a short fin.
#[test]
fn hands_off_a_fin_on_the_tailplane_changes_no_balance() {
    let up = |root: f64, span: f64| Some([root, root + span, 0.0]);
    let mut cases = vec![(None, 3.0), (None, 0.5), (Some([0.0, 0.13, 0.1]), 3.0)];
    cases.extend([0.0, 0.001, 0.003, 0.005, 0.01, 0.02].map(|gap| (up(gap, 0.13), 3.0)));
    cases.extend([0.0, 0.003].map(|gap| (up(gap, 0.02), 3.0)));
    cases.extend([(up(0.0, 0.06), 3.0), (up(0.0, -0.13), 3.0)]);
    cases.extend([0.0, 0.5, 1.0, 2.0].map(|incidence| (up(0.0, 0.13), incidence)));
    for (fin, incidence) in cases {
        let what = format!("fin {fin:?}, wing at {incidence}°");
        let model = hands_off_glider(fin, incidence, 0.0, 0.01);
        let want = model
            .by_itself(&Control::none())
            .expect("a study")
            .expect("a balance");
        let mut aircraft = from_aerodynamics(model).expect("an aircraft");
        let trim = find_trim(&mut aircraft, TrimWanted::HandsOff { throttle: 0.0 })
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        let angle = trim.angle_of_attack.to_degrees();
        let (speed, study) = (want.speed(), want.alpha().to_degrees());
        println!(
            "{what}: {:.3} m/s at {angle:.3}°, the study {speed:.3} at {study:.3}°",
            trim.speed
        );
        near(angle, study, 0.5, &what);
        near(trim.speed, speed, 0.3, &what);
        assert!(trim.neutral_point_behind > 0.0, "{what}: {trim:?}");
        assert_eq!((trim.elevator, trim.stalled), (0.0, 0.0), "{what}");
    }
}

/// A center of gravity is advised only where it helps, and on the right side
/// also with a fin that points down: too far back the nose rises. With a
/// tailplane that lifts the nose drops, and further back it would balance
/// but not steadily.
#[test]
fn advice_on_the_center_of_gravity_follows_the_moments() {
    let refused = |fin, tail, center| {
        let model = hands_off_glider(fin, 3.0, tail, center);
        let mut aircraft = from_aerodynamics(model).expect("an aircraft");
        find_trim(&mut aircraft, TrimWanted::HandsOff { throttle: 0.0 })
            .expect_err("no balance")
            .to_string()
    };
    for fin in [None, Some([0.0, 0.13, 0.0]), Some([0.0, -0.13, 0.0])] {
        let text = refused(fin, 0.0, 0.14);
        assert!(text.contains("the nose rises"), "{fin:?}: {text}");
        let text = refused(fin, 6.0, 0.01);
        assert!(!text.contains("center of gravity"), "{fin:?}: {text}");
    }
}
