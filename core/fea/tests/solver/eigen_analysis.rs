// SPDX-License-Identifier: MIT
//! Modal analysis and linear buckling against analytic values
//! (mitcad#1335 sections 8 and 16, phase 2; mitcad#3276): a cantilever's
//! and a free–free beam's natural frequencies (Euler–Bernoulli), a simply
//! supported thick plate's modes (the exact three-dimensional solution, the
//! flexural Rayleigh–Lamb equation), an Euler column's buckling load, each
//! within 1 % on the finest mesh with the error falling as the mesh is
//! refined; the rigid modes of a free body, the effective masses, a
//! frequency range, the prestress, two bodies bonded into one beam and the
//! refusals in words. The meshes are
//! built in the tests (`support`), with no mesher and no kernel.

use crate::support;

use std::f64::consts::PI;

use mitcad_fea::{
    BodySetup, BoundaryFace, BucklingSettings, Contact, ContactKind, Control, EigenSolution,
    FeaError, Load, LoadCase, LoadKind, Material, Mesh, ModalSettings, ModeRequest, PartLoad,
    Selection, SolverChoice, SolverSettings, StaticProblem, Support, SupportKind, Target, Tet10,
    solve_buckling, solve_modal,
};
use support::{block, tube};

const E: f64 = 210_000.0;
const NU: f64 = 0.3;
/// Steel, tonnes per cubic millimetre.
const RHO: f64 = 7.85e-9;
const GLOBAL: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The beams: 400 long (X), 10 by 10 across.
const LENGTH: f64 = 400.0;
const SIDE: f64 = 10.0;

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

fn lowest(count: usize) -> ModalSettings {
    ModalSettings {
        modes: ModeRequest::Lowest(count),
        prestress: None,
    }
}

fn modal(setup: &StaticProblem, settings: &ModalSettings) -> EigenSolution {
    solve_modal(
        setup,
        settings,
        &SolverSettings::default(),
        &Control::none(),
    )
    .expect("solves")
}

fn frequencies(solution: &EigenSolution) -> Vec<f64> {
    solution
        .summary
        .modes
        .iter()
        .map(|m| m.frequency())
        .collect()
}

fn relative(actual: f64, expected: f64) -> f64 {
    (actual - expected).abs() / expected.abs()
}

/// `sqrt(E I / (ρ A L⁴))` of the beams (rad/s per eigenvalue squared).
fn beam_scale() -> f64 {
    let area = SIDE * SIDE;
    let inertia = SIDE.powi(4) / 12.0;
    (E * inertia / (RHO * area * LENGTH.powi(4))).sqrt()
}

/// A cantilever along X held at its face x = 0.
fn cantilever(n: [usize; 3]) -> StaticProblem {
    let mut setup = problem(block([LENGTH, SIDE, SIDE], n), "Beam");
    setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
    setup
}

/// A cantilever's two lowest bending frequencies (each a pair: the square
/// section bends alike in Y and Z) against Euler–Bernoulli's
/// `ω = (β L)² sqrt(E I / ρ A L⁴)`, β L = 1.87510 and 4.69409; the error
/// falling with the mesh; the first pair's effective mass 61.3 % of the
/// beam's, across Y and Z.
#[test]
fn cantilever_natural_frequencies() {
    let first = 1.875_104_07_f64.powi(2) * beam_scale() / (2.0 * PI);
    let second = 4.694_091_13_f64.powi(2) * beam_scale() / (2.0 * PI);
    let coarse = frequencies(&modal(&cantilever([15, 1, 1]), &lowest(4)));
    let fine_solution = modal(&cantilever([60, 3, 3]), &lowest(4));
    let fine = frequencies(&fine_solution);
    for (mode, expected) in [(0, first), (1, first), (2, second), (3, second)] {
        assert!(
            relative(fine[mode], expected) < 0.01,
            "mode {} at {} Hz, expected {expected} Hz",
            mode + 1,
            fine[mode]
        );
        assert!(
            relative(fine[mode], expected) < relative(coarse[mode], expected),
            "mode {}: {} Hz (fine) is not closer to {expected} Hz than {} Hz (coarse)",
            mode + 1,
            fine[mode],
            coarse[mode]
        );
    }
    let summary = &fine_solution.summary;
    assert!(summary.modes.iter().all(|m| !m.rigid));
    // The beam's mass ρ V, and the first bending pair's effective mass
    // across Y and Z: 0.6131 of it in each direction.
    let mass = RHO * LENGTH * SIDE * SIDE;
    assert!(relative(summary.total_mass[0], mass) < 1e-9);
    let bending: f64 = summary.modes[..2]
        .iter()
        .map(|m| m.effective_mass[1] + m.effective_mass[2])
        .sum();
    assert!(
        relative(bending, 2.0 * 0.6131 * mass) < 0.02,
        "effective mass {bending}, beam {mass}"
    );
    let axial: f64 = summary.modes[..2].iter().map(|m| m.effective_mass[0]).sum();
    assert!(axial < 1e-3 * mass, "axial {axial}");
    // The shapes: the largest displacement 1, the free end moving most.
    let shape = &fine_solution.shapes.cases[0];
    assert_eq!(shape.load_case, "Mode 1");
    let (node, largest) = shape.max_displacement();
    assert!((largest - 1.0).abs() < 1e-12);
    let setup = cantilever([60, 3, 3]);
    assert!((setup.mesh.nodes[node][0] - LENGTH).abs() < 1e-9);
}

/// A free–free beam: six rigid modes at about 0 Hz, marked, carrying the
/// whole mass; then the first bending pair at `(4.73004)² sqrt(E I /
/// ρ A L⁴)` within 1 %, its frequency falling as the mesh is refined.
#[test]
fn free_free_beam() {
    let expected = 4.730_040_74_f64.powi(2) * beam_scale() / (2.0 * PI);
    let free = |n| problem(block([LENGTH, SIDE, SIDE], n), "Beam");
    let coarse = modal(&free([15, 1, 1]), &lowest(8));
    let fine = modal(&free([60, 3, 3]), &lowest(8));
    // The frequencies of both meshes, shown when an assertion fails.
    for (name, solution) in [("coarse", &coarse), ("fine", &fine)] {
        let listed: Vec<String> = solution
            .summary
            .modes
            .iter()
            .map(|m| {
                format!(
                    "{:.4} Hz{}",
                    m.frequency(),
                    if m.rigid { " rigid" } else { "" }
                )
            })
            .collect();
        eprintln!(
            "free-free beam, {name} mesh: {}; expected {expected:.4} Hz",
            listed.join(", ")
        );
    }
    let modes = &fine.summary.modes;
    assert_eq!(modes.len(), 8);
    for mode in &modes[..6] {
        assert!(mode.rigid, "{modes:?}");
        assert!(mode.frequency() < 1e-3 * expected, "{}", mode.frequency());
    }
    for (index, mode) in modes[6..].iter().enumerate() {
        assert!(!mode.rigid);
        let coarse_frequency = coarse.summary.modes[6 + index].frequency();
        assert!(
            relative(mode.frequency(), expected) < 0.01,
            "{} Hz, expected {expected} Hz",
            mode.frequency()
        );
        // Convergence: each mesh's frequency is an upper bound of the
        // exact 3D one (Rayleigh–Ritz), falling as the mesh is refined.
        // The exact 3D frequency of a free beam lies a little below
        // Euler–Bernoulli's (shear and rotary inertia, and no clamped end
        // stiffening it as a cantilever's), so the stiff coarse mesh can
        // land nearer the beam theory by chance: the fall is what is checked.
        assert!(
            mode.frequency() < coarse_frequency,
            "mode {}: {} Hz (fine) is not below {coarse_frequency} Hz (coarse)",
            7 + index,
            mode.frequency()
        );
    }
    // The rigid modes carry the whole mass along each axis.
    let mass = RHO * LENGTH * SIDE * SIDE;
    for axis in 0..3 {
        let carried: f64 = modes[..6].iter().map(|m| m.effective_mass[axis]).sum();
        assert!(
            relative(carried, mass) < 1e-6,
            "axis {axis}: {carried} of {mass}"
        );
    }
}

/// The lowest flexural frequency of a simply supported plate of thickness
/// `2 d` for the in-plane wave number `k` (the exact solution of 3D
/// elasticity with diaphragm edges: the flexural Rayleigh–Lamb equation
/// `tanh(q d) 4 k² p q = tanh(p d) (k² + q²)²`, `p² = k² − ω²/c_L²`,
/// `q² = k² − ω²/c_T²`), found by a scan and bisection below the shear
/// wave's ω = c_T k.
fn plate_frequency(k: f64, d: f64) -> f64 {
    let shear = E / (2.0 * (1.0 + NU));
    let lame = E * NU / ((1.0 + NU) * (1.0 - 2.0 * NU));
    let c_l = ((lame + 2.0 * shear) / RHO).sqrt();
    let c_t = (shear / RHO).sqrt();
    let f = |w: f64| {
        let p = (k * k - (w / c_l).powi(2)).sqrt();
        let q = (k * k - (w / c_t).powi(2)).sqrt();
        (q * d).tanh() * 4.0 * k * k * p * q - (p * d).tanh() * (k * k + q * q).powi(2)
    };
    let (low, high) = (1e-6 * c_t * k, 0.999_999 * c_t * k);
    let steps = 20_000;
    let mut a = low;
    let mut fa = f(a);
    for i in 1..=steps {
        let b = low + (high - low) * i as f64 / steps as f64;
        let fb = f(b);
        if fa * fb < 0.0 {
            let (mut lo, mut hi) = (a, b);
            for _ in 0..200 {
                let mid = 0.5 * (lo + hi);
                if f(lo) * f(mid) <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return 0.5 * (lo + hi) / (2.0 * PI);
        }
        a = b;
        fa = fb;
    }
    panic!("no flexural root");
}

/// A square plate 100 × 100 × 10, its edges simply supported as diaphragms
/// (on x = 0 and 100 the displacements along Y and Z held, on y = 0 and
/// 100 those along X and Z): its modes (1, 1) and the pair (1, 2), (2, 1)
/// against the exact 3D solution, the error falling with the mesh.
#[test]
fn simply_supported_plate_modes() {
    let (side, thickness) = (100.0, 10.0);
    let plate = |n| {
        let mut setup = problem(block([side, side, thickness], n), "Plate");
        setup.supports = vec![
            support(
                "Ends X",
                &[0, 1],
                SupportKind::Displacement {
                    axes: GLOBAL,
                    values: [None, Some(0.0), Some(0.0)],
                },
            ),
            support(
                "Ends Y",
                &[2, 3],
                SupportKind::Displacement {
                    axes: GLOBAL,
                    values: [Some(0.0), None, Some(0.0)],
                },
            ),
        ];
        setup
    };
    let first = plate_frequency(PI * 2f64.sqrt() / side, thickness / 2.0);
    let second = plate_frequency(PI * 5f64.sqrt() / side, thickness / 2.0);
    let coarse = frequencies(&modal(&plate([4, 4, 1]), &lowest(3)));
    let fine = frequencies(&modal(&plate([12, 12, 2]), &lowest(3)));
    for (mode, expected) in [(0, first), (1, second), (2, second)] {
        assert!(
            relative(fine[mode], expected) < 0.01,
            "mode {} at {} Hz, expected {expected} Hz",
            mode + 1,
            fine[mode]
        );
        assert!(relative(fine[mode], expected) < relative(coarse[mode], expected));
    }
}

/// A column fixed at its foot and loaded along its axis at the top:
/// Euler's `P = π² E I / (4 L²)`. Pulled with 1000 N, the column buckles
/// only under the load reversed: the multipliers are −P / 1000, marked
/// reversed; pushed, +P / 1000. The error falls with the mesh.
#[test]
fn euler_column_buckling() {
    let inertia = SIDE.powi(4) / 12.0;
    let critical = PI * PI * E * inertia / (4.0 * LENGTH * LENGTH);
    let column = |n, force: f64| {
        let mut setup = cantilever(n);
        setup.loads = vec![Load {
            name: "Top".to_string(),
            kind: LoadKind::Force {
                target: Target::Faces(vec![1]),
                force: [force, 0.0, 0.0],
            },
        }];
        setup
    };
    let settings = BucklingSettings {
        modes: 2,
        load_case: 0,
    };
    let solve = |setup: &StaticProblem| {
        solve_buckling(
            setup,
            &settings,
            &SolverSettings::default(),
            &Control::none(),
        )
        .expect("solves")
    };
    let pulled = solve(&column([60, 3, 3], 1000.0));
    let coarse = solve(&column([15, 1, 1], 1000.0));
    let expected = -critical / 1000.0;
    for (index, mode) in pulled.summary.modes.iter().enumerate() {
        assert!(mode.reversed());
        assert!(
            relative(mode.eigenvalue, expected) < 0.01,
            "multiplier {}, expected {expected}",
            mode.eigenvalue
        );
        let coarse_value = coarse.summary.modes[index].eigenvalue;
        assert!(relative(mode.eigenvalue, expected) < relative(coarse_value, expected));
    }
    assert_eq!(pulled.summary.load_case.as_deref(), Some("Load case 1"));
    let pushed = solve(&column([30, 2, 2], -1000.0));
    let first = &pushed.summary.modes[0];
    assert!(!first.reversed());
    assert!(
        relative(first.eigenvalue, critical / 1000.0) < 0.02,
        "{first:?}"
    );
    // The buckling shape bends sideways: the top moves across, not along.
    let shape = &pushed.shapes.cases[0];
    let (node, _) = shape.max_displacement();
    let moved = shape.displacement[node];
    assert!(
        moved[0].abs() < 0.1 * (moved[1].abs() + moved[2].abs()),
        "{moved:?}"
    );
}

/// A pressure on the free end of the same column buckles it at Euler's
/// load too: the end has a free edge, where a pressure that turned with it
/// would push across the column, and made symmetric half of that push left no
/// multiplier in the direction of the load. Given on the whole face and as
/// a pressure on a part of the faces; pressed on its sides besides, by a
/// tenth of it, the end is still an area of its own.
#[test]
fn a_pressure_on_a_free_end_buckles_the_column_as_a_force_does() {
    let critical = PI * PI * E * SIDE.powi(4) / 12.0 / (4.0 * LENGTH * LENGTH);
    let pressure = 1000.0 / (SIDE * SIDE);
    let on_part = |faces: &[u32], pressure: f64| LoadKind::OnPart {
        faces: faces.to_vec(),
        area: None,
        load: PartLoad::Pressure {
            pressure,
            liquid: None,
        },
    };
    let whole = LoadKind::Pressure {
        faces: vec![1],
        pressure,
    };
    let first = |kinds: Vec<LoadKind>| {
        let mut setup = cantilever([30, 2, 2]);
        setup.loads = kinds
            .into_iter()
            .enumerate()
            .map(|(index, kind)| Load {
                name: format!("Pressure {index}"),
                kind,
            })
            .collect();
        let settings = BucklingSettings {
            modes: 1,
            load_case: 0,
        };
        let solver = SolverSettings::default();
        let solution =
            solve_buckling(&setup, &settings, &solver, &Control::none()).expect("solves");
        solution.summary.modes[0].eigenvalue
    };
    for kinds in [vec![whole], vec![on_part(&[1], pressure)]] {
        let found = first(kinds);
        assert!(
            relative(found, critical / 1000.0) < 0.02,
            "multiplier {found}"
        );
    }
    // Pressed all round alike nothing buckles it, so a tenth on the sides
    // makes the multiplier 1 / 0.9 times as high; with the sides' edges at the
    // free end taken by half it is 1 / 1.03 times.
    let sides = 0.1 * pressure;
    let found = first(vec![on_part(&[1], pressure), on_part(&[2, 3, 4, 5], sides)]);
    assert!(
        relative(found, critical / 1000.0) < 0.1,
        "multiplier {found} with pressed sides"
    );
}

/// Two meshes as two bodies, the second beside the first and its face tags
/// after the first's six.
fn beside(mut first: Mesh, second: Mesh, across: f64) -> Mesh {
    let nodes = first.nodes.len();
    let elements = first.elements.len();
    first
        .nodes
        .extend(second.nodes.iter().map(|x| [x[0], x[1] + across, x[2]]));
    first
        .elements
        .extend(second.elements.iter().map(|tet| Tet10 {
            nodes: tet.nodes.map(|node| node + nodes),
            body: 1,
        }));
    first
        .faces
        .extend(second.faces.iter().map(|face| BoundaryFace {
            element: face.element + elements,
            local: face.local,
            face: face.face + 6,
        }));
    first
}

/// A slender bar in tension and a strut in compression. The two lowest
/// multipliers in size are the bar's, reversed; the strut's own, Euler's
/// `P = π² E I / (4 L²)` over its load, is the one the loads reach, and it
/// is added to them. With the strut pushed so little that it lies above
/// 100 times the loads, nothing is added.
#[test]
fn the_first_multiplier_of_the_loads_is_found_behind_reversed_ones() {
    let side = 2.0 * SIDE;
    let mut mesh = beside(
        block([LENGTH, SIDE, SIDE], [30, 2, 2]),
        block([LENGTH, side, side], [30, 2, 2]),
        5.0 * SIDE,
    );
    // Vertices and edges are not used here.
    mesh.edges.clear();
    mesh.vertices.clear();
    let mut setup = problem(mesh, "Bar");
    setup.bodies.push(BodySetup {
        name: "Strut".to_string(),
        material: 0,
    });
    setup.supports = vec![support("Wall", &[0, 6], SupportKind::Fixed)];
    let critical = |side: f64| PI * PI * E * side.powi(4) / 12.0 / (4.0 * LENGTH * LENGTH);
    let mut multipliers = |push: f64| -> Vec<f64> {
        setup.loads = [(1, 1000.0), (7, -push)]
            .into_iter()
            .map(|(face, force)| Load {
                name: format!("Load {face}"),
                kind: LoadKind::Force {
                    target: Target::Faces(vec![face]),
                    force: [force, 0.0, 0.0],
                },
            })
            .collect();
        let solution = solve_buckling(
            &setup,
            &BucklingSettings {
                modes: 2,
                load_case: 0,
            },
            &SolverSettings::default(),
            &Control::none(),
        )
        .expect("solves");
        assert_eq!(solution.shapes.cases.len(), solution.summary.modes.len());
        let found: Vec<f64> = solution
            .summary
            .modes
            .iter()
            .map(|mode| mode.eigenvalue)
            .collect();
        assert_eq!(solution.summary.only_reversed(), found.len() == 2);
        found
    };
    let found = multipliers(1000.0);
    assert_eq!(found.len(), 3, "{found:?}");
    for value in &found[..2] {
        assert!(
            relative(*value, -critical(SIDE) / 1000.0) < 0.02,
            "{found:?}"
        );
    }
    assert!(
        relative(found[2], critical(side) / 1000.0) < 0.02,
        "{found:?}"
    );
    // 432 times the load.
    let found = multipliers(100.0);
    assert_eq!(found.len(), 2, "{found:?}");
}

/// A long tube under outside pressure buckles into an ellipse at
/// `p = 3 E' I / R³` with `E' = E / (1 − ν²)`, since the pressure stays
/// square to the wall; at `4 E' I / R³` it would if it kept its first
/// directions (H. E. Williams, JPL Technical Report 32-1421, NASA, 1970,
/// p. 16). A quarter of a ring held between two planes, radius 100, wall 2:
/// 0.4615 MPa. The outside given as a pressure and as one on a part of the
/// faces, alike.
#[test]
fn a_tube_under_outside_pressure() {
    let (radius, wall) = (100.0, 2.0);
    let expected =
        3.0 * E / (1.0 - NU * NU) * wall * wall * wall / 12.0 / (radius * radius * radius);
    let mesh = tube(
        radius - 0.5 * wall,
        radius + 0.5 * wall,
        0.5 * PI,
        5.0,
        [1, 24, 1],
    );
    let mut setup = problem(mesh, "Tube");
    setup.supports = vec![support(
        "Symmetry",
        &[2, 3, 4, 5],
        SupportKind::Frictionless,
    )];
    let pressure = 0.1;
    for kind in [
        LoadKind::Pressure {
            faces: vec![1],
            pressure,
        },
        LoadKind::OnPart {
            faces: vec![1],
            area: None,
            load: PartLoad::Pressure {
                pressure,
                liquid: None,
            },
        },
    ] {
        setup.loads = vec![Load {
            name: "Outside".to_string(),
            kind,
        }];
        let solution = solve_buckling(
            &setup,
            &BucklingSettings {
                modes: 1,
                load_case: 0,
            },
            &SolverSettings::default(),
            &Control::none(),
        )
        .expect("solves");
        let found = solution.summary.modes[0].eigenvalue * pressure;
        assert!(
            relative(found, expected) < 0.015,
            "buckles at {found} MPa, expected {expected}"
        );
    }
}

/// Every mode in a frequency range: the cantilever's modes below 400 Hz
/// are its two bending pairs; from 100 Hz to 400 Hz, the second pair
/// only. The same values as the lowest modes of the same mesh.
#[test]
fn modes_in_a_frequency_range() {
    let setup = cantilever([30, 2, 2]);
    let reference = frequencies(&modal(&setup, &lowest(4)));
    let range = |min: f64, max: f64| {
        frequencies(&modal(
            &setup,
            &ModalSettings {
                modes: ModeRequest::Range { min, max },
                prestress: None,
            },
        ))
    };
    let all = range(0.0, 400.0);
    assert_eq!(all.len(), 4, "{all:?}");
    for (found, expected) in all.iter().zip(&reference) {
        assert!(relative(*found, *expected) < 1e-8, "{all:?} {reference:?}");
    }
    let upper = range(100.0, 400.0);
    assert_eq!(upper.len(), 2, "{upper:?}");
    assert!(relative(upper[0], reference[2]) < 1e-8);
    assert!(upper.iter().all(|f| *f >= 100.0 && *f <= 400.0));
    assert!(range(1.0, 2.0).is_empty());
}

/// A prestress: the cantilever pushed along its axis vibrates lower,
/// pulled higher, about as `ω² = ω₀² (1 − P / P_cr)`; pushed past its
/// buckling load it has no stable state and is refused in words.
#[test]
fn prestress_shifts_the_frequencies() {
    let n = [30, 2, 2];
    let with_force = |force: f64| {
        let mut setup = cantilever(n);
        setup.loads = vec![Load {
            name: "Top".to_string(),
            kind: LoadKind::Force {
                target: Target::Faces(vec![1]),
                force: [force, 0.0, 0.0],
            },
        }];
        setup.load_cases = vec![LoadCase {
            name: "Axial".to_string(),
            loads: vec![(0, 1.0)],
        }];
        setup
    };
    let base = frequencies(&modal(&cantilever(n), &lowest(2)))[0];
    let critical = solve_buckling(
        &with_force(-1.0),
        &BucklingSettings {
            modes: 1,
            load_case: 0,
        },
        &SolverSettings::default(),
        &Control::none(),
    )
    .expect("solves")
    .summary
    .modes[0]
        .eigenvalue;
    let prestressed = |force: f64, modes: ModeRequest| {
        solve_modal(
            &with_force(force),
            &ModalSettings {
                modes,
                prestress: Some(0),
            },
            &SolverSettings::default(),
            &Control::none(),
        )
    };
    let half = prestressed(-0.5 * critical, ModeRequest::Lowest(2)).expect("solves");
    assert_eq!(half.summary.load_case.as_deref(), Some("Axial"));
    let ratio = (half.summary.modes[0].frequency() / base).powi(2);
    assert!(ratio > 0.4 && ratio < 0.6, "ω²/ω₀² = {ratio}");
    let pulled = prestressed(0.5 * critical, ModeRequest::Lowest(2)).expect("solves");
    let ratio = (pulled.summary.modes[0].frequency() / base).powi(2);
    assert!(ratio > 1.4 && ratio < 1.6, "ω²/ω₀² = {ratio}");
    // Past it a range of frequencies is refused as the lowest modes are,
    // wherever it begins.
    for modes in [
        ModeRequest::Lowest(2),
        ModeRequest::Range {
            min: 0.0,
            max: 600.0,
        },
        ModeRequest::Range {
            min: 100.0,
            max: 600.0,
        },
    ] {
        match prestressed(-1.2 * critical, modes) {
            Err(FeaError::Setup(text)) => assert!(text.contains("buckling load"), "{text}"),
            other => panic!("{modes:?}: {other:?}"),
        }
    }
}

/// The refusals in words: a material without density, a modal analysis
/// forced onto the iterative solver, a buckling load case that loads
/// nothing, a buckling analysis of a free body.
#[test]
fn refusals_in_words() {
    let mut light = cantilever([2, 1, 1]);
    light.materials[0].density = None;
    match solve_modal(
        &light,
        &lowest(2),
        &SolverSettings::default(),
        &Control::none(),
    ) {
        Err(FeaError::Material(text)) => assert_eq!(text, "density not given for Steel"),
        other => panic!("{other:?}"),
    }
    let iterative = SolverSettings {
        choice: SolverChoice::Iterative,
        ..SolverSettings::default()
    };
    match solve_modal(
        &cantilever([2, 1, 1]),
        &lowest(2),
        &iterative,
        &Control::none(),
    ) {
        Err(FeaError::Setup(text)) => assert!(text.contains("direct solver"), "{text}"),
        other => panic!("{other:?}"),
    }
    let mut unloaded = cantilever([2, 1, 1]);
    unloaded.loads = vec![Load {
        name: "Nothing".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0; 3],
        },
    }];
    let settings = BucklingSettings {
        modes: 1,
        load_case: 0,
    };
    match solve_buckling(
        &unloaded,
        &settings,
        &SolverSettings::default(),
        &Control::none(),
    ) {
        Err(FeaError::Setup(text)) => assert!(text.contains("nothing to buckle"), "{text}"),
        other => panic!("{other:?}"),
    }
    let mut loose = unloaded.clone();
    loose.supports.clear();
    assert!(matches!(
        solve_buckling(
            &loose,
            &settings,
            &SolverSettings::default(),
            &Control::none()
        ),
        Err(FeaError::Unconstrained { .. })
    ));
    match solve_modal(
        &cantilever([2, 1, 1]),
        &lowest(0),
        &SolverSettings::default(),
        &Control::none(),
    ) {
        Err(FeaError::Setup(text)) => assert!(text.contains("1 to 200 modes"), "{text}"),
        other => panic!("{other:?}"),
    }
}

/// Two boxes as the bodies of one problem, the second moved by `offset`
/// (its face tags are the first's + 6), bonded where the first's face
/// `joint[0]` and the second's `joint[1]` meet.
fn bonded(first: Mesh, second: Mesh, offset: [f64; 3], joint: [u32; 2]) -> StaticProblem {
    let mut setup = problem(first, "First");
    let mesh = &mut setup.mesh;
    let (nodes, elements) = (mesh.nodes.len(), mesh.elements.len());
    mesh.nodes.extend(
        second
            .nodes
            .iter()
            .map(|x| [0, 1, 2].map(|k| x[k] + offset[k])),
    );
    mesh.elements
        .extend(second.elements.iter().map(|element| Tet10 {
            nodes: element.nodes.map(|node| node + nodes),
            body: 1,
        }));
    mesh.faces
        .extend(second.faces.iter().map(|face| BoundaryFace {
            element: face.element + elements,
            local: face.local,
            face: face.face + 6,
        }));
    setup.bodies.push(BodySetup {
        name: "Second".to_string(),
        material: 0,
    });
    setup.contacts = vec![Contact {
        name: "Glue".to_string(),
        kind: ContactKind::Bonded,
        sides: [vec![joint[0]], vec![joint[1]]],
        tolerance: 0.1,
        conductance: None,
    }];
    setup
}

/// The beam cut in two halves bonded end to end, on meshes that do not
/// match.
fn halves() -> StaticProblem {
    bonded(
        block([LENGTH / 2.0, SIDE, SIDE], [30, 3, 3]),
        block([LENGTH / 2.0, SIDE, SIDE], [25, 2, 2]),
        [LENGTH / 2.0, 0.0, 0.0],
        [1, 6],
    )
}

/// The beam split along its length into two strips half as thick, glued
/// face to face.
fn strips() -> StaticProblem {
    bonded(
        block([LENGTH, SIDE, SIDE / 2.0], [40, 2, 1]),
        block([LENGTH, SIDE, SIDE / 2.0], [30, 3, 1]),
        [0.0, 0.0, SIDE / 2.0],
        [5, 10],
    )
}

/// Bodies bonded together vibrate as one: held at one end, both beams have
/// the whole cantilever's first pair (Euler–Bernoulli, 52.2 Hz) and mass,
/// and no rigid mode of a loose half. Loose, the halves vibrated at 212 Hz
/// beside six modes at 0 Hz, the strips at 26 Hz.
#[test]
fn bonded_bodies_vibrate_as_one() {
    let expected = 1.875_104_07_f64.powi(2) * beam_scale() / (2.0 * PI);
    let mass = RHO * LENGTH * SIDE * SIDE;
    for (name, mut setup, wall) in [
        ("halves", halves(), vec![0]),
        ("strips", strips(), vec![0, 6]),
    ] {
        setup.supports = vec![support("Wall", &wall, SupportKind::Fixed)];
        let solution = modal(&setup, &lowest(2));
        let summary = &solution.summary;
        for mode in &summary.modes {
            assert!(!mode.rigid, "{name}: {mode:?}");
            assert!(
                relative(mode.frequency(), expected) < 0.02,
                "{name}: {} Hz, expected {expected} Hz",
                mode.frequency()
            );
        }
        assert!(relative(summary.total_mass[0], mass) < 1e-9, "{name}");
        // The free end moves most.
        let shape = &solution.shapes.cases[0];
        let (node, _) = shape.max_displacement();
        assert!((setup.mesh.nodes[node][0] - LENGTH).abs() < 1e-9, "{name}");
    }
}

/// Free, the bonded halves are one free body: six rigid modes, not twelve,
/// then the free–free beam's first pair.
#[test]
fn free_bonded_bodies_have_six_rigid_modes() {
    let expected = 4.730_040_74_f64.powi(2) * beam_scale() / (2.0 * PI);
    let solution = modal(&halves(), &lowest(8));
    let modes = &solution.summary.modes;
    assert_eq!(modes.len(), 8);
    for mode in &modes[..6] {
        assert!(mode.rigid, "{modes:?}");
        assert!(mode.frequency() < 1e-3 * expected, "{}", mode.frequency());
    }
    for mode in &modes[6..] {
        assert!(!mode.rigid, "{modes:?}");
        assert!(
            relative(mode.frequency(), expected) < 0.02,
            "{} Hz, expected {expected} Hz",
            mode.frequency()
        );
    }
}

/// Bodies bonded together buckle as one: Euler's `π² E I / (4 L²)` of the
/// whole section, 2699 N, for the strips (loose, each its own column, 675 N)
/// and for the halves, the outer one held by its contact alone (it was
/// refused as free to move).
#[test]
fn bonded_bodies_buckle_as_one() {
    let inertia = SIDE.powi(4) / 12.0;
    let critical = PI * PI * E * inertia / (4.0 * LENGTH * LENGTH);
    for (name, mut setup, wall, end) in [
        ("halves", halves(), vec![0], vec![7]),
        ("strips", strips(), vec![0, 6], vec![1, 7]),
    ] {
        setup.supports = vec![support("Wall", &wall, SupportKind::Fixed)];
        setup.loads = vec![Load {
            name: "Push".to_string(),
            kind: LoadKind::Force {
                target: Target::Faces(end),
                force: [-1000.0, 0.0, 0.0],
            },
        }];
        let solution = solve_buckling(
            &setup,
            &BucklingSettings {
                modes: 2,
                load_case: 0,
            },
            &SolverSettings::default(),
            &Control::none(),
        )
        .expect("solves");
        for mode in &solution.summary.modes {
            assert!(
                relative(mode.eigenvalue, critical / 1000.0) < 0.02,
                "{name}: multiplier {}, expected {}",
                mode.eigenvalue,
                critical / 1000.0
            );
        }
    }
}

/// A contact that opens has no linear modes: refused by name.
#[test]
fn a_contact_that_opens_has_no_modes() {
    let mut setup = halves();
    setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
    setup.contacts[0].kind = ContactKind::Separating;
    let error = solve_modal(
        &setup,
        &lowest(2),
        &SolverSettings::default(),
        &Control::none(),
    )
    .expect_err("refused");
    assert_eq!(
        error.to_string(),
        "contact Glue opens and slides: a modal or buckling analysis takes bonded contacts only"
    );
}
