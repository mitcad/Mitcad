// SPDX-License-Identifier: MIT
//! Linear static analysis against exact and analytic values (mitcad#1335,
//! section 16, phase 1): a constant-stress patch, a cantilever (Timoshenko
//! beam), a thick tube under internal pressure (Lamé), the loads' and
//! reactions' balance, load cases, the pre-check's messages and the two
//! solvers against each other. The meshes are built in the tests
//! (`support`), with no mesher and no kernel.

use crate::support;

use std::f64::consts::PI;
use std::sync::atomic::AtomicBool;

use mitcad_fea::{
    Axis, BodySetup, Control, FeaError, Load, LoadCase, LoadKind, Material, Mesh, Selection,
    SolverChoice, SolverSettings, StaticProblem, Support, SupportKind, Target, precheck,
    solve_static,
};
use support::{MidNodes, block, face_nodes, mapped, tube};

const E: f64 = 210_000.0;
const NU: f64 = 0.3;
/// Steel, tonnes per cubic millimetre.
const RHO: f64 = 7.85e-9;
const GLOBAL: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn steel() -> Material {
    Material {
        name: "Steel".to_string(),
        youngs_modulus: Some(E),
        poisson_ratio: Some(NU),
        density: Some(RHO),
        yield_strength: Some(250.0),
    }
}

fn problem(mesh: Mesh, name: &str) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: name.to_string(),
            material: 0,
        }],
        materials: vec![steel()],
        ..StaticProblem::default()
    }
}

fn support(name: &str, faces: &[u32], kind: SupportKind) -> Support {
    Support {
        name: name.to_string(),
        selection: Selection::faces(faces),
        kind,
    }
}

fn load(name: &str, kind: LoadKind) -> Load {
    Load {
        name: name.to_string(),
        kind,
    }
}

fn direct() -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Direct,
        ..SolverSettings::default()
    }
}

fn iterative() -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Iterative,
        tolerance: 1e-13,
        ..SolverSettings::default()
    }
}

fn close(actual: f64, expected: f64, relative: f64) -> bool {
    (actual - expected).abs() <= relative * expected.abs().max(f64::MIN_POSITIVE)
}

fn assert_vec_close(actual: [f64; 3], expected: [f64; 3], tolerance: f64, what: &str) {
    for k in 0..3 {
        assert!(
            (actual[k] - expected[k]).abs() <= tolerance,
            "{what}: {actual:?}, expected {expected:?} (±{tolerance})"
        );
    }
}

/// Three symmetry planes and a tension on the far face of a block whose
/// inner nodes are moved (straight-sided, distorted elements): the stress
/// is σxx = p at every node, the displacement linear (the patch test).
#[test]
fn constant_stress_patch() {
    let mesh = mapped([3, 3, 3], MidNodes::Straight, |p| {
        let s = |x: f64| (PI * x).sin();
        [
            p[0] + 0.04 * s(p[0]) * (2.0 * PI * p[1]).sin(),
            p[1] + 0.04 * s(p[1]) * (2.0 * PI * p[2]).sin(),
            p[2] + 0.04 * s(p[2]) * (2.0 * PI * p[0]).sin(),
        ]
    });
    let p = 50.0;
    let mut setup = problem(mesh, "Block");
    setup.supports = vec![
        support("Plane X", &[0], SupportKind::Frictionless),
        support("Plane Y", &[2], SupportKind::Frictionless),
        support("Plane Z", &[4], SupportKind::Frictionless),
    ];
    setup.loads = vec![load(
        "Tension",
        LoadKind::Pressure {
            faces: vec![1],
            pressure: -p,
        },
    )];
    for settings in [direct(), iterative()] {
        let solution = solve_static(&setup, &settings, &Control::none()).expect("solves");
        let result = &solution.cases[0];
        for (element, stresses) in result.stress.iter().enumerate() {
            for tensor in stresses {
                let expected = [p, 0.0, 0.0, 0.0, 0.0, 0.0];
                for (value, want) in tensor.0.iter().zip(expected) {
                    assert!(
                        (value - want).abs() < 1e-6 * p,
                        "element {element}: {tensor:?}"
                    );
                }
            }
        }
        for (node, x) in setup.mesh.nodes.iter().enumerate() {
            let u = result.displacement[node];
            let expected = [p / E * x[0], -NU * p / E * x[1], -NU * p / E * x[2]];
            assert_vec_close(u, expected, 1e-9, &format!("node {node}"));
        }
        // The planes carry the tension: −p · 1 · 1 along X.
        assert!(close(result.reactions[0].force[0], -p, 1e-8));
        assert!(result.reactions[1].force[1].abs() < 1e-8 * p);
    }
}

/// A prescribed displacement in a rotated coordinate system on a rotated
/// block held by three frictionless planes: a uniaxial stress E δ / L
/// along the rotated axis.
#[test]
fn prescribed_displacement_in_a_rotated_frame() {
    let (c, s) = ((PI / 6.0).cos(), (PI / 6.0).sin());
    let axes = [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]];
    let length = 40.0;
    let mesh = mapped([4, 2, 2], MidNodes::Straight, |p| {
        let local = [p[0] * length, p[1] * 10.0, p[2] * 10.0];
        [
            local[0] * axes[0][0] + local[1] * axes[1][0],
            local[0] * axes[0][1] + local[1] * axes[1][1],
            local[2],
        ]
    });
    let delta = 0.02;
    let mut setup = problem(mesh, "Block");
    setup.supports = vec![
        support("Plane 1", &[0], SupportKind::Frictionless),
        support("Plane 2", &[2], SupportKind::Frictionless),
        support("Plane 3", &[4], SupportKind::Frictionless),
        support(
            "Pull",
            &[1],
            SupportKind::Displacement {
                axes,
                values: [Some(delta), None, None],
            },
        ),
    ];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let result = &solution.cases[0];
    let sigma = E * delta / length;
    for stresses in &result.stress {
        for tensor in stresses {
            assert!(close(tensor.von_mises(), sigma, 1e-6), "{tensor:?}");
            let [first, second, third] = tensor.principal();
            assert!(
                close(first, sigma, 1e-6)
                    && second.abs() < 1e-6 * sigma
                    && third.abs() < 1e-6 * sigma
            );
        }
    }
    for node in face_nodes(&setup.mesh, 1) {
        let u = result.displacement[node];
        let along = u[0] * axes[0][0] + u[1] * axes[0][1];
        assert!(close(along, delta, 1e-9), "node {node}: {u:?}");
    }
    // The pull's reaction: σ · A along the rotated axis.
    let force = result.reactions[3].force;
    assert_vec_close(
        force,
        [sigma * 100.0 * c, sigma * 100.0 * s, 0.0],
        1e-6 * sigma * 100.0,
        "pull",
    );
}

fn cantilever(n: [usize; 3], settings: &SolverSettings) -> (StaticProblem, f64) {
    let (length, width, height) = (100.0, 10.0, 10.0);
    let mesh = block([length, width, height], n);
    let mut setup = problem(mesh, "Beam");
    setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
    setup.loads = vec![load(
        "Tip",
        LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -100.0],
        },
    )];
    let solution = solve_static(&setup, settings, &Control::none()).expect("solves");
    let tip = face_nodes(&setup.mesh, 1);
    let mean = tip
        .iter()
        .map(|&node| solution.cases[0].displacement[node][2])
        .sum::<f64>()
        / tip.len() as f64;
    (setup, -mean)
}

/// A cantilever's tip deflection against Timoshenko's beam theory
/// (bending F L³ / 3 E I plus shear F L / κ G A, κ = 10 (1 + ν) /
/// (12 + 11 ν)), and the error falling as the mesh is refined.
#[test]
fn cantilever_tip_deflection() {
    let (force, length, width, height): (f64, f64, f64, f64) = (100.0, 100.0, 10.0, 10.0);
    let inertia = width * height.powi(3) / 12.0;
    let shear_modulus = E / (2.0 * (1.0 + NU));
    let kappa = 10.0 * (1.0 + NU) / (12.0 + 11.0 * NU);
    let expected = force * length.powi(3) / (3.0 * E * inertia)
        + force * length / (kappa * shear_modulus * width * height);
    let (_, coarse) = cantilever([5, 1, 1], &direct());
    let (setup, fine) = cantilever([30, 3, 3], &direct());
    let coarse_error = (coarse - expected).abs() / expected;
    let fine_error = (fine - expected).abs() / expected;
    assert!(
        fine_error < 0.01,
        "tip deflection {fine}, expected {expected}"
    );
    assert!(
        fine_error < coarse_error,
        "errors {coarse_error} (coarse), {fine_error} (fine)"
    );
    // The wall carries the load and its moment.
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let reaction = &solution.cases[0].reactions[0];
    assert_vec_close(
        reaction.force,
        [0.0, 0.0, force],
        1e-8 * force,
        "wall force",
    );
    // About the origin: minus the load's (L, w/2, h/2) × (0, 0, −F).
    assert_vec_close(
        reaction.moment,
        [force * width / 2.0, -force * length, 0.0],
        1e-6 * force * length,
        "wall moment",
    );
    // Bending stress at the wall: M c / I = F L (h / 2) / I, at its order.
    let (_, peak) = solution.cases[0].max_von_mises(&setup.mesh);
    let nominal = force * length * (height / 2.0) / inertia;
    assert!(
        peak > 0.8 * nominal && peak < 3.0 * nominal,
        "peak {peak}, nominal {nominal}"
    );
    let (_, factor) = solution.cases[0]
        .min_safety_factor(&setup)
        .expect("a yield strength");
    assert!(close(factor, 250.0 / peak, 1e-9));
}

/// The direct and the iterative solver agree.
#[test]
fn direct_and_iterative_agree() {
    let (setup, _) = cantilever([10, 2, 2], &direct());
    let a = solve_static(&setup, &direct(), &Control::none()).expect("direct");
    let b = solve_static(&setup, &iterative(), &Control::none()).expect("iterative");
    assert_eq!(a.method, mitcad_fea::Method::Direct);
    assert_eq!(b.method, mitcad_fea::Method::Iterative);
    assert!(b.cases[0].iterations > 0);
    let (_, largest) = a.cases[0].max_displacement();
    for (u, v) in a.cases[0].displacement.iter().zip(&b.cases[0].displacement) {
        assert_vec_close(*u, *v, 1e-6 * largest, "direct against iterative");
    }
}

/// A thick tube under internal pressure in plane strain (frictionless ends
/// and symmetry planes on a quarter): Lamé's radial displacement and hoop
/// stress at the bore.
#[test]
fn thick_tube_under_pressure() {
    let (inner, outer, pressure) = (10.0, 20.0, 100.0);
    let mesh = tube(inner, outer, PI / 2.0, 5.0, [8, 12, 1]);
    let mut setup = problem(mesh, "Tube");
    setup.supports = vec![
        support("Symmetry", &[2, 3], SupportKind::Frictionless),
        support("Ends", &[4, 5], SupportKind::Frictionless),
    ];
    setup.loads = vec![load(
        "Bore",
        LoadKind::Pressure {
            faces: vec![0],
            pressure,
        },
    )];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let result = &solution.cases[0];
    let a = pressure * inner * inner / (outer * outer - inner * inner);
    let b = a * outer * outer;
    let hoop = a + b / (inner * inner);
    let radial = a - b / (inner * inner);
    let expected_u = inner / E * (1.0 + NU) * ((1.0 - NU) * hoop - NU * radial);
    let stress = result.nodal_stress(&setup.mesh);
    for node in face_nodes(&setup.mesh, 0) {
        let x = setup.mesh.nodes[node];
        let r = (x[0] * x[0] + x[1] * x[1]).sqrt();
        let e_r = [x[0] / r, x[1] / r, 0.0];
        let e_t = [-e_r[1], e_r[0], 0.0];
        let u = result.displacement[node];
        let u_r = u[0] * e_r[0] + u[1] * e_r[1];
        assert!(
            close(u_r, expected_u, 0.01),
            "node {node}: radial {u_r}, expected {expected_u}"
        );
        let m = stress[node].matrix();
        let mut s_t = 0.0;
        for i in 0..3 {
            for j in 0..3 {
                s_t += e_t[i] * m[3 * i + j] * e_t[j];
            }
        }
        assert!(
            close(s_t, hoop, 0.03),
            "node {node}: hoop {s_t}, expected {hoop}"
        );
    }
}

/// Only one plane held: the pre-check names the three free motions.
#[test]
fn rigid_motion_is_named() {
    let mut setup = problem(block([10.0, 10.0, 10.0], [1, 1, 1]), "Block");
    setup.supports = vec![support("Plane", &[0], SupportKind::Frictionless)];
    let error = precheck(&setup).expect_err("the block can move");
    assert_eq!(
        error,
        FeaError::Unconstrained {
            body: "Block".to_string(),
            motions: vec![
                "move along Y".to_string(),
                "move along Z".to_string(),
                "rotate about X".to_string()
            ],
        }
    );
    assert_eq!(
        error.to_string(),
        "body Block can move along Y, move along Z and rotate about X"
    );
    let free = problem(block([10.0, 10.0, 10.0], [1, 1, 1]), "Loose");
    match precheck(&free) {
        Err(FeaError::Unconstrained { motions, .. }) => assert_eq!(motions.len(), 6),
        other => panic!("{other:?}"),
    }
}

/// A pin that leaves the axial motion free is reported; held axially too,
/// it carries a side load.
#[test]
fn pin_support() {
    let mesh = tube(10.0, 20.0, PI / 2.0, 10.0, [2, 4, 2]);
    let axis = Axis {
        origin: [0.0, 0.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };
    let pin = |axial| SupportKind::Pin {
        axis,
        radial: true,
        tangential: true,
        axial,
    };
    let mut setup = problem(mesh, "Lug");
    setup.supports = vec![support("Pin", &[0], pin(false))];
    match precheck(&setup) {
        Err(FeaError::Unconstrained { motions, .. }) => {
            assert_eq!(motions, vec!["move along Z".to_string()])
        }
        other => panic!("{other:?}"),
    }
    setup.supports = vec![support("Pin", &[0], pin(true))];
    setup.loads = vec![load(
        "Side",
        LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [300.0, 200.0, 0.0],
        },
    )];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    assert_vec_close(
        solution.cases[0].reactions[0].force,
        [-300.0, -200.0, 0.0],
        1e-6,
        "pin",
    );
}

/// Gravity, a face force, an edge force and a vertex force in load cases:
/// the reactions balance each, and a combined case is the sum of its
/// parts.
#[test]
fn load_cases_and_balance() {
    let size = [20.0, 10.0, 30.0];
    let mut setup = problem(block(size, [2, 1, 3]), "Column");
    setup.supports = vec![support("Base", &[4], SupportKind::Fixed)];
    let g = 9806.65;
    setup.loads = vec![
        load(
            "Weight",
            LoadKind::Gravity {
                acceleration: [0.0, 0.0, -g],
            },
        ),
        load(
            "Push",
            LoadKind::Force {
                target: Target::Faces(vec![5]),
                force: [1000.0, 0.0, 0.0],
            },
        ),
        // The top edge along X at y = 10 (edge tag 10 + 0 + corner 3).
        load(
            "Edge",
            LoadKind::Force {
                target: Target::Edges(vec![13]),
                force: [0.0, 400.0, 0.0],
            },
        ),
        // The top far corner (u = 1, v = 1, w = 1: vertex 7).
        load(
            "Corner",
            LoadKind::Force {
                target: Target::Vertices(vec![7]),
                force: [0.0, 0.0, -250.0],
            },
        ),
    ];
    setup.load_cases = vec![
        LoadCase {
            name: "Weight".to_string(),
            loads: vec![(0, 1.0)],
        },
        LoadCase {
            name: "Push".to_string(),
            loads: vec![(1, 1.0)],
        },
        LoadCase {
            name: "Both".to_string(),
            loads: vec![(0, 1.0), (1, 2.0)],
        },
        LoadCase {
            name: "Edge and corner".to_string(),
            loads: vec![(2, 1.0), (3, 1.0)],
        },
    ];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let [weight, push, both, edge] = &solution.cases[..] else {
        panic!("four cases");
    };
    assert_eq!(both.load_case, "Both");
    let mass = RHO * size[0] * size[1] * size[2];
    assert_vec_close(
        weight.reactions[0].force,
        [0.0, 0.0, mass * g],
        1e-9 * mass * g,
        "weight",
    );
    assert_vec_close(
        push.reactions[0].force,
        [-1000.0, 0.0, 0.0],
        1e-8 * 1000.0,
        "push",
    );
    // The push acts at the top face's centre (10, 5, 30).
    let applied = [0.0, 1000.0 * 30.0, -1000.0 * 5.0];
    assert_vec_close(
        push.reactions[0].moment,
        applied.map(|m| -m),
        1e-6 * 30_000.0,
        "push moment",
    );
    assert_vec_close(
        edge.reactions[0].force,
        [0.0, -400.0, 250.0],
        1e-8 * 400.0,
        "edge and corner",
    );
    let (_, largest) = both.max_displacement();
    for node in 0..setup.mesh.nodes.len() {
        let sum =
            [0, 1, 2].map(|k| weight.displacement[node][k] + 2.0 * push.displacement[node][k]);
        assert_vec_close(
            both.displacement[node],
            sum,
            1e-9 * largest,
            "superposition",
        );
    }
}

/// A remote force and moment: the base's reaction balances the force and
/// its moment about the origin.
#[test]
fn remote_load_balance() {
    let mut setup = problem(block([20.0, 20.0, 40.0], [2, 2, 3]), "Post");
    setup.supports = vec![support("Base", &[4], SupportKind::Fixed)];
    let point = [10.0, 10.0, 100.0];
    let force = [50.0, -20.0, 10.0];
    let moment = [0.0, 0.0, 3000.0];
    setup.loads = vec![load(
        "Arm",
        LoadKind::Remote {
            faces: vec![5],
            point,
            force,
            moment,
        },
    )];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let reaction = &solution.cases[0].reactions[0];
    assert_vec_close(reaction.force, force.map(|f| -f), 1e-8 * 50.0, "force");
    let arm = [
        point[1] * force[2] - point[2] * force[1],
        point[2] * force[0] - point[0] * force[2],
        point[0] * force[1] - point[1] * force[0],
    ];
    let expected = [0, 1, 2].map(|k| -(moment[k] + arm[k]));
    assert_vec_close(reaction.moment, expected, 1e-6 * 5000.0, "moment");
}

/// A bearing load in a half bore: the held outside carries it.
#[test]
fn bearing_load_balance() {
    let mesh = tube(10.0, 20.0, PI, 8.0, [2, 8, 2]);
    let mut setup = problem(mesh, "Eye");
    setup.supports = vec![support("Outside", &[1], SupportKind::Fixed)];
    let force = [0.0, 500.0, 0.0];
    setup.loads = vec![load(
        "Shaft",
        LoadKind::Bearing {
            faces: vec![0],
            axis: Axis {
                origin: [0.0, 0.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            force,
        },
    )];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let reaction = solution.cases[0].reactions[0].force;
    assert!(close(reaction[1], -500.0, 1e-8), "{reaction:?}");
    assert!(reaction[2].abs() < 1e-8 * 500.0, "{reaction:?}");
    assert!(reaction[0].abs() < 1e-8 * 500.0, "{reaction:?}");
}

/// A bearing load carries its force and nothing across it also on faces that
/// do not lie even about it: a half bore pushed 45° off its middle (the
/// cosine about the force alone would push 17.5 % sideways), where the
/// pressure is still one a shaft can give. On a quarter bore pushed along
/// its edge every normal but one points to the same side: refused.
#[test]
fn a_bearing_load_off_the_middle_of_its_faces() {
    let loaded = |sweep: f64, angle: f64| {
        let mesh = tube(10.0, 20.0, sweep, 8.0, [2, 8, 2]);
        let shaft = load(
            "Shaft",
            LoadKind::Bearing {
                faces: vec![0],
                axis: Axis {
                    origin: [0.0, 0.0, 0.0],
                    direction: [0.0, 0.0, 1.0],
                },
                force: [1000.0 * angle.cos(), 1000.0 * angle.sin(), 0.0],
            },
        );
        let density = |_: usize| -> Result<f64, FeaError> { Ok(0.0) };
        mitcad_fea::loads::nodal_forces(&mesh, &shaft, &density).map(|forces| {
            forces.iter().fold([0.0; 3], |sum, f| {
                [sum[0] + f[0], sum[1] + f[1], sum[2] + f[2]]
            })
        })
    };
    for angle in [0.5 * PI, 0.25 * PI, 0.8 * PI] {
        let sum = loaded(PI, angle).expect("carries it");
        let off = [
            sum[0] - 1000.0 * angle.cos(),
            sum[1] - 1000.0 * angle.sin(),
            sum[2],
        ];
        assert!(off.iter().all(|d| d.abs() < 1e-6), "{angle}: {sum:?}");
    }
    let error = loaded(0.5 * PI, 0.0).expect_err("refused");
    assert!(error.to_string().contains("pick the whole hole"), "{error}");
}

#[test]
fn missing_material_value_is_refused() {
    let mut setup = problem(block([1.0, 1.0, 1.0], [1, 1, 1]), "Block");
    setup.materials[0].youngs_modulus = None;
    setup.supports = vec![support("Base", &[4], SupportKind::Fixed)];
    let error = solve_static(&setup, &direct(), &Control::none()).expect_err("refused");
    assert_eq!(error.to_string(), "Young's modulus not given for Steel");
    setup.materials[0].youngs_modulus = Some(E);
    setup.materials[0].density = None;
    setup.loads = vec![load(
        "Weight",
        LoadKind::Gravity {
            acceleration: [0.0, 0.0, -9806.65],
        },
    )];
    let error = solve_static(&setup, &direct(), &Control::none()).expect_err("refused");
    assert_eq!(error.to_string(), "density not given for Steel");
}

#[test]
fn conflicting_supports_are_refused() {
    let mut setup = problem(block([10.0, 10.0, 10.0], [1, 1, 1]), "Block");
    setup.supports = vec![
        support("Base", &[4], SupportKind::Fixed),
        support(
            "Lift",
            &[0],
            SupportKind::Displacement {
                axes: GLOBAL,
                values: [Some(0.1), None, None],
            },
        ),
    ];
    match precheck(&setup) {
        Err(FeaError::Setup(text)) => assert!(text.contains("conflicting"), "{text}"),
        other => panic!("{other:?}"),
    }
}

/// Three supports meet at a node and two of them conflict (mitcad#6902):
/// the message names those two, wherever they are in the study's order.
#[test]
fn a_conflict_names_the_two_supports_that_conflict() {
    let displaced = |name: &str, faces: &[u32], axes, x| {
        let values = [Some(x), None, None];
        support(name, faces, SupportKind::Displacement { axes, values })
    };
    // Every node of the wall is on it and held by all three supports.
    let wall = &[0];
    let up = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let slide = displaced("Slide", wall, up, 0.0);
    let hold = support("Hold", wall, SupportKind::Frictionless);
    let grip = displaced("Grip", wall, GLOBAL, 0.1);
    let refused = |supports: &[&Support]| {
        let mut setup = problem(block([10.0, 10.0, 10.0], [1, 1, 1]), "Block");
        setup.supports = supports.iter().map(|s| (*s).clone()).collect();
        match precheck(&setup) {
            Err(FeaError::Setup(text)) => text,
            other => panic!("{other:?}"),
        }
    };
    for (order, named) in [
        ([&hold, &slide, &grip], "supports Hold and Grip prescribe"),
        ([&slide, &hold, &grip], "supports Hold and Grip prescribe"),
        ([&grip, &hold, &slide], "supports Grip and Hold prescribe"),
    ] {
        let text = refused(&order);
        assert!(text.starts_with(named), "{text}");
    }

    // Any two of these agree, the three together do not: all are named.
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let slanted = [[half, 0.0, half], [-half, 0.0, half], [0.0, -1.0, 0.0]];
    let pull = displaced("Pull", wall, slanted, 0.1);
    let text = refused(&[&hold, &slide, &pull]);
    assert!(
        text.starts_with("supports Hold, Slide and Pull prescribe"),
        "{text}"
    );
}

#[test]
fn support_selecting_nothing_is_refused() {
    let mut setup = problem(block([10.0, 10.0, 10.0], [1, 1, 1]), "Block");
    setup.supports = vec![support("Lost", &[99], SupportKind::Fixed)];
    assert_eq!(
        precheck(&setup),
        Err(FeaError::Setup(
            "support Lost selects nothing in the mesh".to_string()
        ))
    );
}

#[test]
fn cancel_and_memory_limit() {
    let (setup, _) = cantilever([4, 1, 1], &direct());
    let cancelled = AtomicBool::new(true);
    let control = Control::none().with_cancel(&cancelled);
    assert_eq!(
        solve_static(&setup, &direct(), &control),
        Err(FeaError::Cancelled)
    );
    let tight = SolverSettings {
        memory_limit: 1000,
        ..SolverSettings::default()
    };
    match solve_static(&setup, &tight, &Control::none()) {
        Err(FeaError::TooLarge {
            dofs,
            needed,
            limit,
        }) => {
            assert!(dofs > 0 && needed > limit && limit == 1000);
        }
        other => panic!("{other:?}"),
    }
}
