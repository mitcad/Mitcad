// SPDX-License-Identifier: MIT
//! What a drop or a knock leaves: a hard ball on a held plate, a corner that
//! yields, a plate that breaks, the time found by itself, mass scaling, the
//! same numbers with any number of threads, and the results file.

use mitcad_fea::impact::results::{END, HIGHEST};
use mitcad_fea::impact::{Ball, Floor, ImpactSolution, estimate_impact};
use mitcad_fea::store::{StoredResults, decode, encode};
use mitcad_fea::surface_lines::{element_edges, element_edges_left, put_lines};
use mitcad_fea::{
    BodyLaw, Control, FeaError, Hardening, ImpactProblem, RateLaw, Selection, Support, SupportKind,
};

use crate::common::{close, material, problem, solve};
use crate::support::block;

const GRAVITY: f64 = 9806.65;
/// The speed of a fall from one meter.
const FROM_A_METER: f64 = 4428.7;

/// A plastic that yields at 40 MPa.
fn yielding() -> BodyLaw {
    BodyLaw {
        hardening: Some(Hardening::Curve(vec![[0.02, 40.0], [0.5, 55.0]])),
        ..BodyLaw::default()
    }
}

/// A plastic block that falls from a meter onto its corner.
fn corner_drop(cells: [usize; 3]) -> ImpactProblem {
    let mesh = block([40.0, 30.0, 20.0], cells);
    let mut dropped = problem(mesh, 1, material(2000.0, 0.35, 1.1e-9), None);
    dropped.laws = vec![yielding()];
    // The corner at the origin goes first.
    let up = [40.0, 30.0, 20.0];
    let size = f64::sqrt(40.0 * 40.0 + 30.0 * 30.0 + 20.0 * 20.0);
    dropped.velocities = vec![up.map(|x| -FROM_A_METER * x / size)];
    dropped.gravity = up.map(|x| -GRAVITY * x / size);
    dropped.floor = Some(Floor {
        normal: up,
        friction: 0.2,
    });
    dropped
}

#[test]
fn a_corner_yields_and_the_time_is_found() {
    let dropped = corner_drop([8, 6, 4]);
    let estimate = estimate_impact(&dropped).expect("it can be solved");
    let solved = solve(&dropped);
    let impact = &solved.impact;
    assert!(impact.automatic);
    assert_eq!(impact.planned, estimate.end);
    // It jumps off again, and the solve ends when it is over.
    assert!(!impact.touching, "{:?} of {}", impact.touched, impact.end);
    assert!(impact.end <= impact.planned);
    assert!(impact.steps as f64 <= 1.6 * estimate.steps);
    let [first, _] = impact.touched.expect("it touches");
    assert_eq!(first, 0.0);
    // The struck corner yields and stays pressed in; nothing far from it.
    let body = &impact.bodies[0];
    assert!(body.plastic > 0.02, "{}", body.plastic);
    assert!(mitcad_vec3::norm(solved.mesh.nodes[body.plastic_node]) < 10.0);
    assert!(mitcad_vec3::norm(solved.mesh.nodes[body.permanent_node]) < 10.0);
    assert!((0.05..6.0).contains(&body.permanent), "{}", body.permanent);
    // The highest stress is at least the yield stress, and both cases show
    // it.
    assert!(impact.highest.value > 39.9, "{}", impact.highest.value);
    let [highest, end] = solved.solution.cases.as_slice() else {
        panic!("two cases");
    };
    assert_eq!(
        (highest.load_case.as_str(), end.load_case.as_str()),
        (HIGHEST, END)
    );
    let (_, value) = highest.max_von_mises(&solved.mesh);
    close("the highest stress", value, impact.highest.value, 1e-9);
    // The nodes of the most stressed element share it; the one told is one.
    let told = solved
        .mesh
        .elements
        .iter()
        .zip(&highest.stress)
        .find_map(|(element, stress)| {
            let at = element
                .nodes
                .iter()
                .position(|n| *n == impact.highest_node)?;
            Some(stress[at].von_mises())
        })
        .expect("a node of the mesh");
    close("the stress where it is told", told, value, 1e-9);
    // The push on the floor turns the speed around: at least m v, at most
    // twice that and the weight's.
    let push: f64 = impact
        .history
        .times
        .windows(2)
        .zip(&impact.history.floor[1..])
        .map(|(t, force)| (t[1] - t[0]) * force)
        .sum();
    let once = impact.mass * FROM_A_METER;
    assert!((once..2.1 * once).contains(&push), "{push} of {once}");
    assert!(impact.floor_force.value > 0.0);
    assert!(body.acceleration.value > 100.0 * GRAVITY);
    let energies = impact.energies();
    assert!(energies.plastic > 0.0 && energies.friction >= 0.0);
    assert!(impact.energy_error() < 0.02, "{}", impact.energy_error());
}

/// A plate held at its rim and struck in its middle by a steel ball.
fn knocked(thickness: f64, mass: f64, speed: f64) -> ImpactProblem {
    let mesh = block(
        [60.0, 60.0, thickness],
        [12, 12, (0.5 * thickness) as usize],
    );
    let mut knock = problem(mesh, 1, material(2500.0, 0.35, 1.2e-9), Some(1.5e-3));
    knock.supports = vec![Support {
        name: "Rim".to_owned(),
        selection: Selection::faces(&[0, 1, 2, 3]),
        kind: SupportKind::Fixed,
    }];
    knock.ball = Some(Ball {
        mass,
        radius: 10.0,
        at: [30.0, 30.0, thickness],
        velocity: [0.0, 0.0, -speed],
    });
    knock
}

#[test]
fn a_ball_gives_a_held_plate_what_it_loses() {
    let knock = knocked(4.0, 3.3e-5, 1000.0);
    let solved = solve(&knock);
    let impact = &solved.impact;
    let history = &impact.history;
    // The push on the ball is its change of speed.
    let push: f64 = history
        .times
        .windows(2)
        .zip(&history.ball[1..])
        .map(|(t, force)| (t[1] - t[0]) * force)
        .sum();
    let came = 3.3e-5 * 1000.0;
    assert!((came..2.05 * came).contains(&push), "{push} of {came}");
    // The plate is stressed under the ball or at its rim, not at a corner.
    let at = solved.mesh.nodes[impact.highest_node];
    assert!(at[0] + at[1] > 10.0, "{at:?}");
    // The energy the ball brought is still there.
    assert!(impact.energy_error() < 0.02, "{}", impact.energy_error());
    let brought = 0.5 * 3.3e-5 * 1e6;
    close(
        "the energy at first",
        history.energies[0].kinetic,
        brought,
        1e-9,
    );
    // The rim does not move.
    let last = impact.frames.last().expect("moments are kept");
    for (node, u) in last.displacement.iter().enumerate() {
        if solved.mesh.nodes[node][0] == 0.0 {
            assert_eq!(*u, [0.0; 3]);
        }
    }
}

#[test]
fn a_brittle_plate_breaks_and_a_tough_one_does_not() {
    let with = |breaking: Option<f64>| {
        let mut knock = knocked(2.0, 2e-4, 12_000.0);
        knock.settings.end = Some(4e-4);
        knock.laws = vec![BodyLaw {
            breaking,
            ..yielding()
        }];
        solve(&knock)
    };
    let tough = with(None);
    assert!(tough.impact.broken.is_empty());
    assert!(!tough.impact.bodies[0].breaks);
    let brittle = with(Some(0.02));
    let impact = &brittle.impact;
    assert!(!impact.broken.is_empty());
    assert_eq!(impact.bodies[0].broken, impact.broken.len());
    assert!(
        impact
            .broken
            .windows(2)
            .all(|two| two[0].time <= two[1].time)
    );
    // The surface is drawn without what broke, and whole before it did.
    let mesh = &brittle.mesh;
    let zero = vec![0.0; mesh.nodes.len()];
    let still = vec![[0.0; 3]; mesh.nodes.len()];
    let first = impact.broken[0].time;
    let surface = |time| {
        impact
            .broken_surface(mesh, &zero, &still, 0.0, time)
            .expect("the mesh is good")
    };
    assert!(surface(0.5 * first).is_none());
    let whole = mitcad_fea::surface::node_field(mesh, &zero, None, 0.0);
    let left = surface(impact.end).expect("a hole");
    assert_ne!(left.triangles.len(), whole.triangles.len());
    // The elements' edges over what is left (mitcad#6728): its own vertices,
    // the same ones at rest and as drawn.
    let numbers: Vec<f64> = (0..mesh.nodes.len()).map(|n| n as f64).collect();
    let at_rest = impact
        .broken_surface(mesh, &numbers, &[], 0.0, impact.end)
        .expect("the mesh is good")
        .expect("a hole");
    assert_eq!(at_rest.points, left.points);
    assert_eq!(at_rest.triangles, left.triangles);
    let edges = element_edges_left(&at_rest, mesh);
    assert!(!edges.is_empty());
    let mut drawn = left.clone();
    let pairs = put_lines(&mut drawn, &left, &edges, None);
    assert_eq!(pairs.len(), edges.len());
    assert_eq!(drawn.points.len(), left.points.len());
    // On a surface with every element the same edges as the faces give.
    let all = mitcad_fea::surface::node_field(mesh, &numbers, None, 0.0);
    let faces = element_edges(&all, all.triangles.len());
    assert_eq!(element_edges_left(&all, mesh).len(), faces.len());
}

#[test]
fn heavier_elements_take_longer_steps() {
    let light = corner_drop([4, 3, 2]);
    let step = estimate_impact(&light).expect("it can be solved").step;
    let mut heavy = light;
    heavy.settings.mass_scaling = Some(1.5 * step);
    let estimate = estimate_impact(&heavy).expect("it can be solved");
    close("the step", estimate.step, 1.5 * step, 1e-9);
    heavy.settings.end = Some(1e-4);
    let solved = solve(&heavy);
    assert!(solved.impact.added_mass > 0.0);
    // The body's own mass is told without it.
    let own = 1.1e-9 * 40.0 * 30.0 * 20.0;
    close("the mass", solved.impact.mass, own, 1e-9);
    assert!(solved.impact.energy_error() < 0.02);
}

/// The results without the clock's part, which is another every time.
fn without_clock(mut solved: ImpactSolution) -> ImpactSolution {
    solved.impact.seconds = 0.0;
    solved.impact.estimated_seconds = 0.0;
    solved
}

#[test]
fn any_number_of_threads_gives_the_same_numbers() {
    let mut dropped = corner_drop([8, 6, 4]);
    dropped.settings.end = Some(1.5e-4);
    dropped.laws[0].rate = Some(RateLaw {
        coefficient: 0.02,
        reference: 1e-3,
    });
    let with = |threads: usize| {
        let mut problem = dropped.clone();
        problem.settings.threads = Some(threads);
        without_clock(solve(&problem))
    };
    let one = with(1);
    assert!(one.impact.bodies[0].follows_speed);
    for threads in [2, 5] {
        assert!(with(threads) == one, "{threads} threads give other numbers");
    }
}

#[test]
fn a_kept_impact_reads_back_the_same() {
    let mut knock = knocked(2.0, 2e-4, 12_000.0);
    knock.settings.end = Some(2e-4);
    knock.settings.frames = 5;
    knock.laws = vec![BodyLaw {
        breaking: Some(0.02),
        ..yielding()
    }];
    let solved = solve(&knock);
    // The start and the five asked for.
    assert_eq!(solved.impact.frames.len(), 6);
    let results = StoredResults {
        key: "k1".to_owned(),
        mesh: solved.mesh,
        bodies: vec!["Plate".to_owned()],
        mesh_info: String::new(),
        solution: solved.solution,
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: Some(solved.impact),
    };
    let bytes = encode(&results);
    assert!(decode(&bytes).expect("reads") == results);
    for cut in [bytes.len() - 1, bytes.len() - 5000, bytes.len() / 2] {
        assert!(
            matches!(decode(&bytes[..cut]), Err(FeaError::Damaged(_))),
            "cut at {cut}"
        );
    }
}

#[test]
fn a_solve_stops_when_it_is_cancelled() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let flag = AtomicBool::new(false);
    let seen = std::cell::Cell::new(0.0);
    let progress = |_: mitcad_fea::Stage, share: f64| {
        seen.set(share);
        if share > 0.05 {
            flag.store(true, Ordering::Relaxed);
        }
    };
    let control = Control::none().with_cancel(&flag).with_progress(&progress);
    let answer = mitcad_fea::solve_impact(&corner_drop([4, 3, 2]), &control);
    assert_eq!(answer, Err(FeaError::Cancelled));
    assert!(seen.get() < 0.3, "{}", seen.get());
}
