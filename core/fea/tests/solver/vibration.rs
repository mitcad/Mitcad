// SPDX-License-Identifier: MIT
//! Vibration response against closed forms (mitcad#6433): a block on an
//! elastic support as the damped oscillator of one mode (its size and its
//! phase, by a swinging force and by its shaken support), a cantilever with
//! a swinging tip force and with its wall shaken against Euler–Bernoulli's
//! beam, and random shaking against Miles' equation (J. W. Miles, "On
//! Structural Fatigue Under Random Loading", J. Aeronautical Sciences 21,
//! 1954). The results file, the refusals and Cancel Solve. The response by
//! the modes against the direct solve is in `src/modal/vibration/tests.rs`.

use crate::support;

use std::f64::consts::PI;
use std::sync::atomic::AtomicBool;

use mitcad_fea::modal::vibration::{
    BaseMotion, Excitation, VibrationResults, VibrationSettings, VibrationSolution, largest_size,
    solve_vibration,
};
use mitcad_fea::probe::{Location, locate};
use mitcad_fea::store::{StoredResults, decode, encode};
use mitcad_fea::{
    BodySetup, Control, FeaError, Load, LoadKind, Material, Mesh, Selection, SolverSettings,
    StaticProblem, Support, SupportKind, Target,
};
use support::block;

const E: f64 = 210_000.0;
/// Steel, tonnes per cubic millimetre.
const RHO: f64 = 7.85e-9;
/// Standard gravity, mm/s².
const G: f64 = 9806.65;

fn near(what: &str, actual: f64, expected: f64, share: f64) {
    let away = (actual - expected).abs() / expected.abs();
    eprintln!(
        "{what}: {actual:.6e}, closed form {expected:.6e}, {:.3} % away",
        100.0 * away
    );
    assert!(away < share, "{what}: {actual}, expected {expected}");
}

fn problem(mesh: Mesh, supports: Vec<Support>, loads: Vec<Load>) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Body".to_owned(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Steel".to_owned(),
            youngs_modulus: Some(E),
            poisson_ratio: Some(0.3),
            density: Some(RHO),
            yield_strength: None,
        }],
        supports,
        loads,
        ..StaticProblem::default()
    }
}

fn held(name: &str, face: u32, kind: SupportKind) -> Support {
    Support {
        name: name.to_owned(),
        selection: Selection::faces(&[face]),
        kind,
    }
}

fn push(force: [f64; 3]) -> Load {
    Load {
        name: "Push".to_owned(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force,
        },
    }
}

fn range(excitation: Excitation, from: f64, to: f64, damping: f64) -> VibrationSettings {
    VibrationSettings {
        excitation,
        from,
        to,
        damping,
        mode_damping: Vec::new(),
    }
}

fn solve(problem: &StaticProblem, settings: &VibrationSettings) -> VibrationSolution {
    solve_vibration(
        problem,
        settings,
        &SolverSettings::default(),
        &Control::none(),
    )
    .expect("solves")
}

fn at(mesh: &Mesh, point: [f64; 3]) -> Location {
    locate(mesh, point).expect("inside the body")
}

/// The oscillator: a steel cube of side 20 that slides along X on an elastic
/// support, whose stiffness gives it 100 Hz.
const NATURAL: f64 = 100.0;
const OSCILLATOR_DAMPING: f64 = 0.05;

fn oscillator_mass() -> f64 {
    RHO * 20.0_f64.powi(3)
}

fn oscillator(loads: Vec<Load>) -> StaticProblem {
    let stiffness = oscillator_mass() * (2.0 * PI * NATURAL).powi(2);
    let spring = SupportKind::Elastic {
        stiffness,
        per_area: false,
        every_direction: false,
    };
    let supports = vec![
        held("Spring", 0, spring),
        held("Side", 2, SupportKind::Frictionless),
        held("Floor", 4, SupportKind::Frictionless),
    ];
    problem(block([20.0; 3], [2, 2, 2]), supports, loads)
}

/// `(1 − r²)² + (2 ζ r)²` of the oscillator.
fn stiff(r: f64) -> f64 {
    (1.0 - r * r).powi(2) + (2.0 * OSCILLATOR_DAMPING * r).powi(2)
}

/// `|U| = F / (k √((1 − r²)² + (2 ζ r)²))`, behind the force by
/// `atan(2 ζ r / (1 − r²))`: below, at and above the natural frequency; a
/// force that is 90° ahead moves it 90° ahead.
#[test]
fn an_oscillators_size_and_phase() {
    let force = 2.0;
    let stiffness = oscillator_mass() * (2.0 * PI * NATURAL).powi(2);
    for ahead in [0.0, 0.5 * PI] {
        let setup = oscillator(vec![push([force, 0.0, 0.0])]);
        let phases = vec![ahead];
        let excitation = Excitation::Loads { phases };
        let solved = solve(&setup, &range(excitation, 10.0, 400.0, OSCILLATOR_DAMPING));
        let results = &solved.results;
        assert_eq!(results.modes.len(), 1);
        let natural = results.modes[0].frequency();
        near("the natural frequency", natural, NATURAL, 1e-3);
        let place = at(&setup.mesh, [10.0, 10.0, 10.0]);
        let frequencies = [20.0, 70.0, natural, 200.0, 400.0];
        let places = results.place(&setup.mesh, place, &frequencies);
        for (frequency, (own, mode)) in frequencies.iter().zip(places) {
            let r = frequency / natural;
            let size = force / (stiffness * stiff(r).sqrt());
            let along = own.displacement[0];
            near(&format!("{frequency:.0} Hz"), along.size(), size, 0.005);
            let phase = ahead - (2.0 * OSCILLATOR_DAMPING * r).atan2(1.0 - r * r);
            let turned = (along.phase() - phase).rem_euclid(2.0 * PI);
            assert!(
                turned.min(2.0 * PI - turned) < 0.005,
                "{frequency} Hz: {} rad, expected {phase}",
                along.phase()
            );
            // Its acceleration is −ω² of its movement.
            let omega = 2.0 * PI * frequency;
            near(
                "the acceleration",
                own.acceleration[0].size(),
                omega * omega * along.size(),
                1e-9,
            );
            assert_eq!(mode, Some(0));
        }
    }
}

/// The shaken support: the movement against it, `a / (ω₁² √…)`, and the
/// block's own acceleration, the transmissibility `√(1 + (2 ζ r)²) / √…`
/// times the support's. The same shaking given as a displacement and as a
/// speed does the same at its frequency.
#[test]
fn a_shaken_oscillator() {
    let setup = oscillator(Vec::new());
    let place = at(&setup.mesh, [10.0, 10.0, 10.0]);
    let acceleration = 0.5 * G;
    let shaken = |motion: BaseMotion, size: f64| {
        let excitation = Excitation::Base {
            direction: [1.0, 0.0, 0.0],
            motion,
            size,
        };
        solve(&setup, &range(excitation, 10.0, 400.0, OSCILLATOR_DAMPING)).results
    };
    let results = shaken(BaseMotion::Acceleration, acceleration);
    let natural = results.modes[0].frequency();
    let square = results.modes[0].eigenvalue;
    let frequencies = [20.0, 70.0, natural, 200.0, 400.0];
    let places = results.place(&setup.mesh, place, &frequencies);
    for (&frequency, (own, _)) in frequencies.iter().zip(&places) {
        let r = frequency / natural;
        let moved = acceleration / (square * stiff(r).sqrt());
        near("the movement", own.displacement[0].size(), moved, 0.005);
        let passed = (1.0 + (2.0 * OSCILLATOR_DAMPING * r).powi(2)).sqrt() / stiff(r).sqrt();
        near(
            &format!("the transmissibility at {frequency:.0} Hz"),
            own.acceleration[0].size() / acceleration,
            passed,
            0.005,
        );
        let omega = 2.0 * PI * frequency;
        for (motion, size) in [
            (BaseMotion::Displacement, acceleration / (omega * omega)),
            (BaseMotion::Speed, acceleration / omega),
        ] {
            let same = shaken(motion, size).place(&setup.mesh, place, &[frequency]);
            let same = same[0].0;
            near(
                "as another motion",
                same.displacement[0].size(),
                moved,
                0.005,
            );
            near(
                "its acceleration",
                same.acceleration[0].size(),
                acceleration * passed,
                0.005,
            );
        }
    }
    // The curve over the range has them too, its top at the resonance.
    let top = results
        .points
        .iter()
        .max_by(|a, b| a.acceleration.value.total_cmp(&b.acceleration.value))
        .expect("points");
    near("the top's frequency", top.frequency, natural, 0.005);
}

/// The cantilever: 400 long, 10 by 10 across, held at x = 0.
const LENGTH: f64 = 400.0;
const SIDE: f64 = 10.0;
const BEAM_DAMPING: f64 = 0.02;
/// β L of its first mode.
const FIRST: f64 = 1.875_104_07;

fn beam(loads: Vec<Load>) -> StaticProblem {
    let mesh = block([LENGTH, SIDE, SIDE], [40, 2, 2]);
    problem(mesh, vec![held("Wall", 0, SupportKind::Fixed)], loads)
}

/// `E I` and the mass per length.
fn beam_values() -> (f64, f64) {
    (E * SIDE.powi(4) / 12.0, RHO * SIDE * SIDE)
}

/// ω₁ of the beam.
fn beam_first() -> f64 {
    let (bending, mass) = beam_values();
    FIRST.powi(2) * (bending / (mass * LENGTH.powi(4))).sqrt()
}

/// A tip force `F cos ωt`: away from the natural frequencies the beam's
/// `F (cosh z sin z − sinh z cos z) / (E I β³ (1 + cosh z cos z))`, z = β L;
/// at the first one `4 F / (m ω₁² 2 ζ)`.
#[test]
fn a_cantilever_with_a_swinging_tip_force() {
    let force = 1.0;
    let setup = beam(vec![push([0.0, 0.0, force])]);
    let phases = vec![0.0];
    let excitation = Excitation::Loads { phases };
    let results = solve(&setup, &range(excitation, 5.0, 200.0, BEAM_DAMPING)).results;
    let (bending, mass) = beam_values();
    let natural = results.modes[0].frequency();
    near("the first mode", natural, beam_first() / (2.0 * PI), 0.01);
    let tip = at(&setup.mesh, [LENGTH, 5.0, 5.0]);
    let frequencies = [5.0, 0.4 * natural, natural, 3.0 * natural];
    let places = results.place(&setup.mesh, tip, &frequencies);
    for (&frequency, (own, _)) in frequencies.iter().zip(&places) {
        let expected = if frequency == natural {
            4.0 * force / (mass * LENGTH * beam_first().powi(2) * 2.0 * BEAM_DAMPING)
        } else {
            let omega = 2.0 * PI * frequency;
            let beta = (mass * omega * omega / bending).powf(0.25);
            let z = beta * LENGTH;
            let shape = z.cosh() * z.sin() - z.sinh() * z.cos();
            (force * shape / (bending * beta.powi(3) * (1.0 + z.cosh() * z.cos()))).abs()
        };
        let size = own.displacement[2].size();
        near(
            &format!("the tip at {frequency:.1} Hz"),
            size,
            expected,
            0.02,
        );
    }
}

/// The wall shaken across the beam at its first natural frequency: the tip
/// moves `1.566 a / (2 ζ ω₁²)` against the wall (the first mode's
/// participation), the stress on the surface halfway along is
/// `E h/2 · w″ `, and the largest stress of the range is at that frequency.
#[test]
fn a_cantilever_shaken_at_its_wall() {
    let setup = beam(Vec::new());
    let excitation = Excitation::Base {
        direction: [0.0, 0.0, 1.0],
        motion: BaseMotion::Acceleration,
        size: G,
    };
    let results = solve(&setup, &range(excitation, 10.0, 200.0, BEAM_DAMPING)).results;
    let natural = results.modes[0].frequency();
    let tip = at(&setup.mesh, [LENGTH, 5.0, 5.0]);
    let own = results.place(&setup.mesh, tip, &[natural])[0].0;
    let moved = 1.566 * G / (2.0 * BEAM_DAMPING * beam_first().powi(2));
    near("the tip", own.displacement[2].size(), moved, 0.02);
    // The first mode's w″ halfway, by its tip.
    let beta = FIRST / LENGTH;
    let z = 0.5 * FIRST;
    let bent = 0.5 * (z.cosh() + z.cos() - 0.734_096 * (z.sinh() + z.sin()));
    let stress = E * 0.5 * SIDE * beta * beta * bent * moved;
    let top = setup
        .mesh
        .nodes
        .iter()
        .position(|p| (p[0] - 200.0).abs() + (p[1] - 5.0).abs() + (p[2] - SIDE).abs() < 1e-6)
        .expect("a node on the top");
    let (sizes, tensors) = results.stress_at(&setup.mesh, natural).expect("the stress");
    near("the stress halfway", sizes[top], stress, 0.02);
    near("its size", tensors[top].von_mises(), sizes[top], 1e-9);
    near("over the range", results.envelope.stress[top], stress, 0.02);
    let worst = results.worst().expect("points");
    near("the worst frequency", worst.frequency, natural, 0.01);
    let largest = results.envelope.stress.iter().copied().fold(0.0, f64::max);
    assert_eq!(largest, worst.stress.value);
    assert_eq!(results.envelope.stress[worst.stress.node], largest);
    near(
        "its frequency",
        results.envelope.stress_frequency[top],
        natural,
        0.01,
    );
}

fn random(
    problem: &StaticProblem,
    direction: [f64; 3],
    density: f64,
    to: f64,
    damping: f64,
) -> VibrationResults {
    let excitation = Excitation::Random {
        direction,
        spectrum: vec![[1.0, density], [to, density]],
    };
    solve(problem, &range(excitation, 1.0, to, damping)).results
}

/// Miles' equation of the oscillator under a flat spectrum S:
/// `a_rms = √(π/2 f₁ Q S)` with Q = 1 / 2ζ, and the movement against the
/// support, `√(π f₁ S / (4 ζ ω₁⁴))`; the damping's own part of the
/// acceleration, 4 ζ² of it, is left out by the first.
#[test]
fn random_shaking_agrees_with_miles() {
    let setup = oscillator(Vec::new());
    let density = 0.01 * G * G;
    let results = random(&setup, [1.0, 0.0, 0.0], density, 2000.0, OSCILLATOR_DAMPING);
    let natural = results.modes[0].frequency();
    let square = results.modes[0].eigenvalue;
    let quality = 1.0 / (2.0 * OSCILLATOR_DAMPING);
    let miles = (0.5 * PI * natural * quality * density).sqrt();
    let moved = (PI * natural * density / (4.0 * OSCILLATOR_DAMPING)).sqrt() / square;
    let place = at(&setup.mesh, [10.0, 10.0, 10.0]);
    let [displacement, acceleration] = results.random_place(&setup.mesh, place);
    near("the RMS acceleration", acceleration[0], miles, 0.02);
    near("the RMS movement", displacement[0], moved, 0.01);
    // The nodes' own fields say the same.
    let fields = results.random.as_ref().expect("random fields");
    let node = setup
        .mesh
        .nodes
        .iter()
        .position(|p| p.iter().all(|x| (x - 10.0).abs() < 1e-9))
        .expect("a node in the middle");
    near(
        "the node's",
        fields.acceleration[node][0],
        acceleration[0],
        1e-6,
    );
    near(
        "the node's movement",
        fields.displacement[node][0],
        displacement[0],
        1e-6,
    );
    assert!(results.points.is_empty() && results.worst().is_none());
}

/// The same of a beam's one mode: its tip, and its stress, which is as many
/// times the tip's movement as at the resonance.
#[test]
fn a_cantilever_shaken_at_random() {
    let setup = beam(Vec::new());
    let density = 0.001 * G * G;
    let across = [0.0, 0.0, 1.0];
    let results = random(&setup, across, density, 150.0, BEAM_DAMPING);
    let first = beam_first();
    let miles = (PI * first / (2.0 * PI) * density / (4.0 * BEAM_DAMPING)).sqrt() / first.powi(2);
    let tip = at(&setup.mesh, [LENGTH, 5.0, 5.0]);
    let [displacement, _] = results.random_place(&setup.mesh, tip);
    near("the RMS of the tip", displacement[2], 1.566 * miles, 0.02);
    let z = 0.5 * FIRST;
    let bent = 0.5 * (z.cosh() + z.cos() - 0.734_096 * (z.sinh() + z.sin()));
    let stress = E * 0.5 * SIDE * (FIRST / LENGTH).powi(2) * bent * 1.566 * miles;
    let top = setup
        .mesh
        .nodes
        .iter()
        .position(|p| (p[0] - 200.0).abs() + (p[1] - 5.0).abs() + (p[2] - SIDE).abs() < 1e-6)
        .expect("a node on the top");
    let fields = results.random.as_ref().expect("random fields");
    near("the RMS stress halfway", fields.stress[top], stress, 0.02);
}

/// A results file with a vibration reads back the same, cut short it is
/// refused.
#[test]
fn a_results_file_with_a_vibration() {
    let setup = oscillator(vec![push([1.0, 0.0, 0.0])]);
    let loads = Excitation::Loads { phases: vec![0.3] };
    let swinging = solve(&setup, &range(loads, 10.0, 400.0, 0.02));
    let base = Excitation::Random {
        direction: [1.0, 0.0, 0.0],
        spectrum: vec![[10.0, 1e5], [100.0, 1e6], [400.0, 1e4]],
    };
    let still = oscillator(Vec::new());
    for solved in [swinging, solve(&still, &range(base, 10.0, 400.0, 0.02))] {
        let stored = StoredResults {
            key: "k1".to_owned(),
            mesh: setup.mesh.clone(),
            bodies: vec!["Body".to_owned()],
            mesh_info: String::new(),
            solution: solved.solution,
            eigen: None,
            thermal: None,
            nonlinear: None,
            contact: None,
            structural: None,
            topology: None,
            printed: None,
            vibration: Some(solved.results),
            impact: None,
        };
        let bytes = encode(&stored);
        assert_eq!(decode(&bytes).expect("reads"), stored);
        for cut in [bytes.len() - 1, bytes.len() - 100, bytes.len() / 2] {
            assert!(matches!(decode(&bytes[..cut]), Err(FeaError::Damaged(_))));
        }
    }
}

#[test]
fn what_cannot_be_solved_is_refused() {
    let refusal = |setup: &StaticProblem, settings: &VibrationSettings| {
        let solved = solve_vibration(
            setup,
            settings,
            &SolverSettings::default(),
            &Control::none(),
        );
        solved.map(|_| ()).expect_err("refused")
    };
    let said = |setup: &StaticProblem, settings: &VibrationSettings, words: &str| {
        let text = refusal(setup, settings).to_string();
        assert!(text.contains(words), "{text}");
    };
    let setup = oscillator(vec![push([1.0, 0.0, 0.0])]);
    let loads = || Excitation::Loads { phases: vec![0.0] };
    let good = range(loads(), 10.0, 100.0, 0.02);
    said(
        &setup,
        &range(loads(), 100.0, 100.0, 0.02),
        "frequency range",
    );
    said(&setup, &range(loads(), 0.0, 100.0, 0.02), "frequency range");
    said(&setup, &range(loads(), 10.0, 100.0, 0.0), "damping");
    said(&setup, &range(loads(), 10.0, 100.0, 0.6), "damping");
    let phaseless = Excitation::Loads { phases: Vec::new() };
    said(&setup, &range(phaseless, 10.0, 100.0, 0.02), "phase");
    let long = Excitation::Base {
        direction: [2.0, 0.0, 0.0],
        motion: BaseMotion::Speed,
        size: 1.0,
    };
    said(&setup, &range(long, 10.0, 100.0, 0.02), "direction");
    let single = Excitation::Random {
        direction: [1.0, 0.0, 0.0],
        spectrum: vec![[10.0, 1.0]],
    };
    said(&setup, &range(single, 10.0, 100.0, 0.02), "spectrum");
    // A body that nothing holds, and a load on the mass.
    let mut free = setup.clone();
    free.supports.clear();
    assert!(matches!(
        refusal(&free, &good),
        FeaError::Unconstrained { .. }
    ));
    let mut heavy = setup;
    heavy.loads[0].kind = LoadKind::Gravity {
        acceleration: [0.0, 0.0, -G],
    };
    said(&heavy, &good, "does not swing");
}

#[test]
fn a_cancelled_vibration_stops() {
    let setup = oscillator(vec![push([1.0, 0.0, 0.0])]);
    let flag = AtomicBool::new(true);
    let solved = solve_vibration(
        &setup,
        &range(Excitation::Loads { phases: vec![0.0] }, 10.0, 100.0, 0.02),
        &SolverSettings::default(),
        &Control::none().with_cancel(&flag),
    );
    assert!(matches!(solved.map(|_| ()), Err(FeaError::Cancelled)));
}

/// The curve over the range is the places' own: at its largest movement's
/// node and frequency both say the same.
#[test]
fn the_curve_is_of_the_places() {
    let setup = beam(vec![push([0.0, 3.0, 4.0])]);
    let excitation = Excitation::Loads { phases: vec![0.0] };
    let results = solve(&setup, &range(excitation, 10.0, 100.0, BEAM_DAMPING)).results;
    let point = results
        .points
        .iter()
        .max_by(|a, b| a.displacement.value.total_cmp(&b.displacement.value))
        .expect("points");
    let node = setup.mesh.nodes[point.displacement.node];
    let place = at(&setup.mesh, node);
    let own = results.place(&setup.mesh, place, &[point.frequency])[0].0;
    let size = |v: &[mitcad_fea::modal::vibration::Complex; 3]| {
        largest_size(&v.map(|c| c.re), &v.map(|c| c.im))
    };
    near(
        "the movement",
        size(&own.displacement),
        point.displacement.value,
        1e-6,
    );
    let (moved, _) = results.amplitudes(point.frequency);
    near(
        "the node's",
        moved[point.displacement.node],
        point.displacement.value,
        1e-9,
    );
}
