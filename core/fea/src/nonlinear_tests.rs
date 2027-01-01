// SPDX-License-Identifier: MIT
//! The elements' forces and tangent on several threads (mitcad#7009): a
//! nonlinear solve evaluates every element once per iteration. And the
//! stiffness of pressures that turn with their faces and of contacts on
//! surfaces that move (mitcad#7034). And the iterations of plastic bodies end
//! where whole Newton iterations do (mitcad#7147).

use super::*;

use crate::compute::ComputeChoice;
use crate::contacts::Contact;
use crate::material::Material;
use crate::mesh::Tet10;
use crate::setup::{BodySetup, Selection, Support};

#[path = "../tests/solver/support/mod.rs"]
mod support;

const GLOBAL: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A bar of more elements than one batch on three threads, held at its foot,
/// its top pressed down.
fn pressed_bar() -> StaticProblem {
    let held = |name: &str, face: u32, kind: SupportKind| Support {
        name: name.to_string(),
        selection: Selection::faces(&[face]),
        kind,
    };
    StaticProblem {
        mesh: support::block([3.0, 3.0, 20.0], [3, 3, 20]),
        bodies: vec![BodySetup {
            name: "Bar".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Aluminum".to_string(),
            youngs_modulus: Some(70_000.0),
            poisson_ratio: Some(0.33),
            density: Some(2.7e-9),
            yield_strength: None,
        }],
        supports: vec![
            held("Foot", 4, SupportKind::Fixed),
            held(
                "Top",
                5,
                SupportKind::Displacement {
                    axes: GLOBAL,
                    values: [None, None, Some(-1.0)],
                },
            ),
        ],
        ..StaticProblem::default()
    }
}

/// `f` with the solve of [`pressed_bar`], its material yielding at 50 MPa.
fn on_a_run<T>(f: impl FnOnce(&Run) -> T) -> T {
    let hardening = Hardening::Bilinear {
        yield_strength: 50.0,
        tangent_modulus: 700.0,
    };
    let settings = NonlinearSettings::default();
    let solver = SolverSettings::default();
    on_the_run_of(&pressed_bar(), hardening, &settings, &solver, f)
}

/// `f` with the solve of `problem`, its one body plastic by `hardening`.
fn on_the_run_of<T>(
    problem: &StaticProblem,
    hardening: Hardening,
    settings: &NonlinearSettings,
    solver: &SolverSettings,
    f: impl FnOnce(&Run) -> T,
) -> T {
    let hardening = [Some(hardening)];
    let laws = BodyLaws {
        hardening: &hardening,
        ..BodyLaws::default()
    };
    let model = Model::check(problem, &laws, settings).expect("a complete study");
    let system = System::of(problem, &model.checked, true).expect("free nodes");
    let loading = Loading::of(problem, &model, settings).expect("no loads");
    let near = analysis::rigid_modes(
        &problem.mesh,
        &system.bases,
        &system.equations,
        system.count,
    );
    f(&Run {
        problem,
        model: &model,
        system: &system,
        loading: &loading,
        touching: None,
        settings,
        solver,
        near: &near,
        control: &Control::none(),
        plan: OnceCell::new(),
    })
}

#[test]
fn the_forces_and_the_tangent_are_the_same_on_any_number_of_threads() {
    on_a_run(|run| {
        let mesh = run.mesh();
        assert!(mesh.elements.len() > 3 * ELEMENTS_PER_THREAD);
        // A place without a pattern, some of its points past yield.
        let x: Vec<f64> = (0..run.system.count)
            .map(|k| 1e-3 * (k as f64 * 0.7).sin())
            .collect();
        let u = run.system.displacements(&x, 0.01);
        let bases = run.system.bases_at(&x);
        let committed = vec![[PointState::default(); 4]; mesh.elements.len()];
        let on = |workers: usize| {
            run.evaluate_on(workers, &u, &bases, &committed, &[], true, 0.01)
                .ok()
                .expect("no element turns inside out")
        };
        let one = on(1);
        assert!(one.states.iter().flatten().any(|state| state.alpha > 0.0));
        assert!(one.prescribed.iter().any(|value| *value != 0.0));
        let matrix = one.matrix.as_ref().expect("asked for");
        assert!(matrix.diagonal().iter().all(|value| *value != 0.0));
        for workers in [2, 3, 8] {
            let several = on(workers);
            assert!(several.matrix == one.matrix, "{workers} threads");
            assert!(several.internal == one.internal, "{workers} threads");
            assert!(several.prescribed == one.prescribed, "{workers} threads");
            assert!(several.states == one.states, "{workers} threads");
        }
    });
}

/// The stiffness of a pressure on a bulging face is its forces' derivative, at
/// the nodes inside the pressed area (at a free edge the part that has no
/// potential is left out); of a pressure on a part of the faces too.
#[test]
fn a_pressures_stiffness_is_its_forces_derivative() {
    const TOP: u32 = 5;
    let mesh = support::block([2.0, 2.0, 1.0], [2, 2, 1]);
    let loading = |follower, parts| Loading {
        dead: vec![[0.0; 3]; mesh.nodes.len()],
        follower,
        parts,
        carried: Vec::new(),
    };
    let part = PartPressure {
        faces: vec![TOP],
        area: None,
        pressure: 3.0,
        liquid: None,
    };
    let u: Vec<Vec3> = mesh
        .nodes
        .iter()
        .map(|&[x, y, _]| {
            [
                0.1 * (2.0 * y).sin(),
                0.1 * x * y,
                0.3 * (x + 0.5 * y).sin(),
            ]
        })
        .collect();
    let inside: Vec<usize> = (0..mesh.nodes.len())
        .filter(|&node| {
            let [x, y, z] = mesh.nodes[node];
            z > 0.99 && [x, y].iter().all(|c| (0.01..1.99).contains(c))
        })
        .collect();
    assert_eq!(inside.len(), 9);
    for loading in [
        loading(vec![(vec![TOP], 3.0)], Vec::new()),
        loading(Vec::new(), vec![part]),
    ] {
        let mut stiffness: BTreeMap<(usize, usize, usize, usize), f64> = BTreeMap::new();
        for (element, matrix) in loading.pressing(&mesh, &u, 0.5) {
            let nodes = &mesh.elements[element].nodes;
            for (a, row) in matrix.iter().enumerate() {
                for (b, value) in row.iter().enumerate() {
                    let key = (nodes[a / 3], a % 3, nodes[b / 3], b % 3);
                    *stiffness.entry(key).or_insert(0.0) += *value;
                }
            }
        }
        let mut largest = 0.0f64;
        for &b in &inside {
            for j in 0..3 {
                let forces = |by: f64| {
                    let mut u = u.clone();
                    u[b][j] += by;
                    loading.external(&mesh, &u, 0.5).expect("pressures only")
                };
                // Quadratic in the displacements: the difference is exact.
                let (there, back) = (forces(0.01), forces(-0.01));
                for &a in &inside {
                    for i in 0..3 {
                        let expected = (back[a][i] - there[a][i]) / 0.02;
                        let found = stiffness.get(&(a, i, b, j)).copied().unwrap_or(0.0);
                        assert!((found - expected).abs() < 1e-9, "{found} {expected}");
                        largest = largest.max(found.abs());
                    }
                }
            }
        }
        assert!(largest > 0.1, "{largest}");
    }
}

/// A plastic body's own iterations (`yielding.rs`, mitcad#6954) start ahead,
/// shorten corrections and keep stiffnesses, and yet end each load step where
/// whole Newton iterations from the last converged state do, which solved it
/// before (mitcad#7147): the force that presses, the largest stress, the
/// largest plastic strain and every node's place within 1 %. So do they with
/// the iterative solver, which solves a correction only as exactly as its
/// iteration can use (mitcad#7338). The body is the leaning strut of the
/// reported lattice in `tests/nonlinear/growing.rs`, pressed less far, so that
/// all take its load steps whole.
#[test]
fn a_plastic_bodys_iterations_end_where_whole_newton_iterations_do() {
    const STEPS: usize = 3;
    const DOWN: f64 = 0.3;
    let mut strut = pressed_bar();
    strut.mesh = support::mapped([2, 2, 6], support::MidNodes::Straight, |p| {
        [p[0] * 2.4 + p[2] * 7.5, p[1] * 2.4, p[2] * 7.5]
    });
    let SupportKind::Displacement { values, .. } = &mut strut.supports[1].kind else {
        panic!("the top is pressed down")
    };
    values[2] = Some(-DOWN);
    let curve = Hardening::Curve(vec![
        [0.440933, 47.592701],
        [0.837363, 58.300854],
        [1.254922, 65.237106],
        [1.803063, 71.368614],
    ]);
    let settings = NonlinearSettings {
        steps: STEPS,
        max_iterations: 50,
        max_bisections: 10,
        ..NonlinearSettings::default()
    };
    let push = |result: &StaticResult| -> f64 {
        let top = result.reactions.iter().find(|r| r.support == "Top");
        top.expect("the top's reaction").force[2]
    };
    let stress = |result: &StaticResult| -> f64 {
        let all = result.stress.iter().flatten();
        all.map(SymTensor::von_mises).fold(0.0, f64::max)
    };
    let flowed = |plastic: &[[f64; 10]]| plastic.iter().flatten().copied().fold(0.0, f64::max);
    /// The strut solved, its load steps whole.
    fn solved(run: &Run) -> NonlinearSolution {
        assert!(run.yielding());
        let solution = run.steps().expect("the strut solves");
        let summary = &solution.summary;
        assert!(summary.stopped.is_none(), "{:?}", summary.stopped);
        assert_eq!(summary.increments.len(), STEPS, "a load step was halved");
        assert_eq!(solution.plastic_strain.len(), STEPS);
        solution
    }
    let iterative = SolverSettings {
        choice: SolverChoice::Iterative,
        compute: ComputeChoice::Cpu,
        ..SolverSettings::default()
    };
    let roughly = on_the_run_of(&strut, curve.clone(), &settings, &iterative, solved);
    let direct = SolverSettings::default();
    on_the_run_of(&strut, curve, &settings, &direct, |run| {
        let solution = solved(run);

        let mesh = run.mesh();
        let mut state = State {
            x: vec![0.0; run.system.count],
            pressures: Vec::new(),
            states: vec![[PointState::default(); 4]; mesh.elements.len()],
            u: vec![[0.0; 3]; mesh.nodes.len()],
            known: Known::new(),
            reached: Vec::new(),
            heading: None,
            most: 0.0,
            method: Method::Direct,
            memory: 0,
            device: String::new(),
            gpu_full: None,
            linear_iterations: 0,
            tried: Vec::new(),
            elements_time: Duration::ZERO,
            solver_time: Duration::ZERO,
            stiffnesses: 0,
            preparing: Duration::ZERO,
        };
        for step in 0..STEPS {
            let at = |step: usize| step as f64 / STEPS as f64;
            let start = Start {
                x: state.x.clone(),
                pressures: Vec::new(),
                scale: at(step),
            };
            let mut live = LoadStep {
                from: at(step),
                to: at(step + 1),
                ..LoadStep::default()
            };
            let (outcome, _) = run
                .iterate(&mut state, &start, &mut live, None)
                .expect("a complete study");
            let done = match outcome {
                Outcome::Converged(done) => done,
                Outcome::Failed(why) => panic!("load step {}: {why}", step + 1),
            };
            let before = std::mem::replace(&mut state.states, done.states.clone());
            state.x.clone_from(&done.x);
            state.u.clone_from(&done.u);
            let old = run
                .kept_step(&done, &before, live.to, done.iterations, step)
                .expect("the elements stand");
            let old_plastic = old.plastic_strain.expect("a plastic body");
            for (way, solution) in [("direct", &solution), ("iterative", &roughly)] {
                let new = &solution.steps.cases[step];
                for (what, a, b) in [
                    ("force", push(new), push(&old.result)),
                    ("stress", stress(new), stress(&old.result)),
                    (
                        "plastic strain",
                        flowed(&solution.plastic_strain[step]),
                        flowed(&old_plastic),
                    ),
                ] {
                    println!("load step {}, {way}: {what} {a}, before {b}", step + 1);
                    assert!(
                        b != 0.0 && (a - b).abs() <= 0.01 * b.abs(),
                        "load step {}, {way}: {what} {a}, before {b}",
                        step + 1
                    );
                }
                let apart = new
                    .displacement
                    .iter()
                    .zip(&old.result.displacement)
                    .map(|(a, b)| v3::distance(*a, *b))
                    .fold(0.0, f64::max);
                assert!(
                    apart <= 0.01 * DOWN,
                    "load step {}, {way}: {apart} mm apart",
                    step + 1
                );
            }
        }
    });
}

/// The stiffness of a contact is its forces' derivative also where the bodies
/// have moved since they were paired, the gaps following both surfaces.
#[test]
fn a_contacts_stiffness_is_its_forces_derivative() {
    /// What the upper body's face tags start from.
    const UPPER: u32 = 100;
    /// How far the bodies are in each other: every corner presses.
    const OVERLAP: f64 = 0.06;
    let mut mesh = support::block([2.0, 2.0, 1.0], [2, 2, 1]);
    let upper = support::block([2.0, 2.0, 1.0], [3, 3, 1]);
    let (nodes, elements) = (mesh.nodes.len(), mesh.elements.len());
    let raised = upper
        .nodes
        .iter()
        .map(|&[x, y, z]| [x, y, z + 1.0 - OVERLAP]);
    mesh.nodes.extend(raised);
    mesh.elements.extend(upper.elements.iter().map(|e| Tet10 {
        nodes: e.nodes.map(|node| node + nodes),
        body: 1,
    }));
    mesh.faces.extend(upper.faces.iter().map(|f| BoundaryFace {
        element: f.element + elements,
        face: f.face + UPPER,
        ..*f
    }));
    mesh.edges.clear();
    mesh.vertices.clear();
    let mut problem = StaticProblem {
        mesh,
        ..pressed_bar()
    };
    let mut second = problem.bodies[0].clone();
    second.name = "Upper".to_string();
    problem.bodies.push(second);
    problem.supports = vec![Support {
        name: "Both".to_string(),
        selection: Selection::faces(&[4, UPPER + 5]),
        kind: SupportKind::Fixed,
    }];
    problem.contacts = vec![Contact {
        name: "Between".to_string(),
        kind: ContactKind::Frictionless,
        sides: [vec![5], vec![UPPER + 4]],
        tolerance: 0.1,
        conductance: None,
    }];
    let settings = NonlinearSettings::default();
    let model = Model::check(&problem, &BodyLaws::default(), &settings).expect("a complete study");
    let touching = Touching::of(&problem, &model.checked.elastic).expect("two sides");
    // Movements without a pattern.
    let pattern = |size: f64, turn: f64| -> Vec<Vec3> {
        (0..problem.mesh.nodes.len())
            .map(|node| std::array::from_fn(|c| size * ((3 * node + c) as f64 * turn).sin()))
            .collect()
    };
    let further = |from: &[Vec3], by: &[Vec3], share: f64| -> Vec<Vec3> {
        from.iter()
            .zip(by)
            .map(|(from, by)| v3::add_scaled(*from, *by, share))
            .collect()
    };
    let paired = pattern(0.005, 0.7);
    let pairing = touching
        .pair(&paired, &paired, &Known::new(), 0.0, &Control::none())
        .expect("paired");
    let here = further(&paired, &pattern(0.005, 1.3), 1.0);
    let push = pattern(1.0, 2.1);
    let statuses = pairing.statuses(&problem.contacts, &here);
    assert!(!statuses.is_empty());
    assert!(statuses.iter().all(|s| *s == ContactStatus::Sliding));
    let mut expected = vec![[0.0; 3]; here.len()];
    for part in pairing.stiffness(&problem.contacts, &here) {
        let along = part
            .by
            .each_ref()
            .map(|by| -> f64 { by.iter().map(|(node, by)| v3::dot(*by, push[*node])).sum() });
        for (by, form) in part.by.iter().zip(&part.form) {
            let pull = dot4(form, &along);
            for (node, by) in by {
                expected[*node] = v3::add_scaled(expected[*node], *by, pull);
            }
        }
    }
    let forces = |by: f64| pairing.forces(&problem.contacts, &further(&here, &push, by));
    let (there, back) = (forces(1e-5), forces(-1e-5));
    let largest = expected.iter().map(|f| v3::norm(*f)).fold(0.0, f64::max);
    assert!(largest > 0.0);
    for ((there, back), expected) in there.iter().zip(&back).zip(&expected) {
        let found = v3::scale(v3::sub(*back, *there), 1.0 / 2e-5);
        let off = v3::distance(found, *expected);
        assert!(off < 1e-6 * largest, "{found:?} {expected:?}");
    }
}
