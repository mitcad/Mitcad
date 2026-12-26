// SPDX-License-Identifier: MIT
//! The iterative solver's algebraic multigrid preconditioner (mitcad#1335
//! section 6, mitcad#3283): a scalar Poisson system over several levels
//! in few iterations, and an elastic cantilever large enough for several
//! levels solved as the direct solver solves it, with the rigid-body
//! motions as the near-null space.

use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_fea::solver::{Prepared, prepare};
use mitcad_fea::sparse::CsrMatrix;
use mitcad_fea::{
    BodySetup, ComputeChoice, Control, FeaError, Load, LoadKind, Material, Method, Selection,
    SolverChoice, SolverSettings, StaticProblem, Support, SupportKind, SystemEstimate, Target,
    solve_static,
};

use crate::blocks::{block, nodes_at_x};

/// The seven-point Laplacian of a `k³` grid with the boundary held (the
/// unknowns are the inner points).
fn poisson(k: usize) -> CsrMatrix {
    let index = |i: usize, j: usize, l: usize| i + k * (j + k * l);
    let mut rows = Vec::with_capacity(k * k * k);
    let mut values = Vec::with_capacity(k * k * k);
    for l in 0..k {
        for j in 0..k {
            for i in 0..k {
                let mut row = vec![(index(i, j, l), 6.0)];
                for (di, dj, dl) in [
                    (-1i64, 0i64, 0i64),
                    (1, 0, 0),
                    (0, -1, 0),
                    (0, 1, 0),
                    (0, 0, -1),
                    (0, 0, 1),
                ] {
                    let (a, b, c) = (i as i64 + di, j as i64 + dj, l as i64 + dl);
                    let inside = |v: i64| (0..k as i64).contains(&v);
                    if inside(a) && inside(b) && inside(c) {
                        row.push((index(a as usize, b as usize, c as usize), -1.0));
                    }
                }
                row.sort_by_key(|(col, _)| *col);
                values.push(row.iter().map(|(_, v)| *v).collect::<Vec<f64>>());
                rows.push(row.into_iter().map(|(col, _)| col).collect::<Vec<usize>>());
            }
        }
    }
    let mut matrix = CsrMatrix::from_pattern(rows);
    let mut at = 0;
    for row in values {
        for value in row {
            matrix.vals[at] = value;
            at += 1;
        }
    }
    matrix
}

#[test]
fn multigrid_solves_a_poisson_system_over_several_levels() {
    let a = poisson(30);
    let n = a.n;
    let settings = SolverSettings {
        choice: SolverChoice::Iterative,
        tolerance: 1e-10,
        ..SolverSettings::default()
    };
    let name = |number: usize| (number, 0);
    let prepared = prepare(a.clone(), &settings, &Control::none(), &name).expect("prepared");
    let Prepared::Iterative(pcg) = &prepared else {
        panic!("the iterative solver was asked for");
    };
    assert!(pcg.levels() >= 2, "levels {}", pcg.levels());
    let b = vec![1.0; n];
    let (x, iterations) = prepared.solve(&b, &Control::none()).expect("solves");
    // A diagonal preconditioner needs on the order of the grid's width
    // times a few; a multigrid cycle a count that hardly grows with it.
    assert!(iterations < 40, "{iterations} iterations");
    let mut r = vec![0.0; n];
    a.mul(&x, &mut r);
    let residual: f64 = r
        .iter()
        .zip(&b)
        .map(|(ax, b)| (b - ax).powi(2))
        .sum::<f64>()
        .sqrt();
    assert!(residual <= 1e-9 * (n as f64).sqrt(), "residual {residual}");
}

/// Large enough that its iterations run in a pool of threads (mitcad#7015):
/// Cancel reaches them there, and the same system then solves.
#[test]
fn a_large_solve_stops_at_cancel_and_solves_after_it() {
    let a = poisson(40);
    let settings = SolverSettings {
        choice: SolverChoice::Iterative,
        compute: ComputeChoice::Cpu,
        ..SolverSettings::default()
    };
    let name = |number: usize| (number, 0);
    let prepared = prepare(a.clone(), &settings, &Control::none(), &name).expect("prepared");
    let b = vec![1.0; a.n];
    let cancel = AtomicBool::new(true);
    let stopped = prepared.solve(&b, &Control::none().with_cancel(&cancel));
    assert!(matches!(stopped, Err(FeaError::Cancelled)));
    cancel.store(false, Ordering::Relaxed);
    let (x, iterations) = prepared
        .solve(&b, &Control::none().with_cancel(&cancel))
        .expect("solves");
    assert!((1..60).contains(&iterations), "{iterations} iterations");
    let mut ax = vec![0.0; a.n];
    a.mul(&x, &mut ax);
    let largest = ax.iter().map(|v| (v - 1.0).abs()).fold(0.0, f64::max);
    assert!(largest < 1e-6, "off by {largest}");
}

fn cantilever(cells: [usize; 3]) -> StaticProblem {
    StaticProblem {
        mesh: block([0.0; 3], [100.0, 10.0, 10.0], cells),
        bodies: vec![BodySetup {
            name: "Beam".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Steel".to_string(),
            youngs_modulus: Some(210_000.0),
            poisson_ratio: Some(0.3),
            density: None,
            yield_strength: None,
        }],
        supports: vec![Support {
            name: "Wall".to_string(),
            selection: Selection::faces(&[0]),
            kind: SupportKind::Fixed,
        }],
        loads: vec![Load {
            name: "Tip".to_string(),
            kind: LoadKind::Force {
                target: Target::Faces(vec![1]),
                force: [0.0, -200.0, -1000.0],
            },
        }],
        ..StaticProblem::default()
    }
}

#[test]
fn multigrid_cantilever_agrees_with_the_direct_solver() {
    let setup = cantilever([30, 3, 3]);
    let solve = |choice| {
        let settings = SolverSettings {
            choice,
            tolerance: 1e-10,
            ..SolverSettings::default()
        };
        solve_static(&setup, &settings, &Control::none()).expect("solves")
    };
    let direct = solve(SolverChoice::Direct);
    let iterative = solve(SolverChoice::Iterative);
    assert_eq!(iterative.method, Method::Iterative);
    assert!(iterative.dofs > 5_000, "{} equations", iterative.dofs);
    let iterations = iterative.cases[0].iterations;
    assert!(
        (1..200).contains(&iterations),
        "{iterations} iterations for {} equations",
        iterative.dofs
    );
    let (_, largest) = direct.cases[0].max_displacement();
    for (u, v) in direct.cases[0]
        .displacement
        .iter()
        .zip(&iterative.cases[0].displacement)
    {
        for k in 0..3 {
            assert!(
                (u[k] - v[k]).abs() <= 1e-6 * largest,
                "direct {u:?} against iterative {v:?}"
            );
        }
    }
    // The tip moves down.
    let tip = nodes_at_x(&setup.mesh, 100.0);
    assert!(
        tip.iter()
            .all(|&node| iterative.cases[0].displacement[node][2] < 0.0)
    );
}

#[test]
fn multigrid_iterations_hardly_grow_with_the_mesh() {
    let iterations = |cells| {
        let settings = SolverSettings {
            choice: SolverChoice::Iterative,
            tolerance: 1e-8,
            ..SolverSettings::default()
        };
        solve_static(&cantilever(cells), &settings, &Control::none())
            .expect("solves")
            .cases[0]
            .iterations
    };
    let coarse = iterations([15, 2, 2]);
    let fine = iterations([30, 4, 4]);
    // Eight times the elements; a diagonal preconditioner would need about
    // twice the iterations or more.
    assert!(
        fine <= 2 * coarse + 20,
        "{coarse} iterations, then {fine} on the finer mesh"
    );
}

/// A thin plate bent at one edge, the study the parallel sweeps are for
/// (mitcad#6544): large enough that the matrix' products run on several
/// threads, solved in as many iterations and to the same bits each time, as
/// the direct solver solves it, and in the memory the estimate gives.
#[test]
fn a_bent_plate_is_solved_the_same_every_time_and_as_the_direct_solver() {
    let mut setup = cantilever([24, 24, 1]);
    setup.mesh = block([0.0; 3], [100.0, 100.0, 3.0], [24, 24, 1]);
    let solve = |choice| {
        let settings = SolverSettings {
            choice,
            tolerance: 1e-10,
            ..SolverSettings::default()
        };
        solve_static(&setup, &settings, &Control::none()).expect("solves")
    };
    let first = solve(SolverChoice::Iterative);
    let again = solve(SolverChoice::Iterative);
    assert_eq!(first.method, Method::Iterative);
    assert!(first.dofs > 20_000, "{} equations", first.dofs);
    assert_eq!(first.cases[0].iterations, again.cases[0].iterations);
    assert!(first.cases[0].displacement == again.cases[0].displacement);
    // What the solver held is what a model is refused by: an entry for every
    // two unknowns whose nodes share an element.
    let held = nodes_at_x(&setup.mesh, 0.0);
    let mut pairs = std::collections::HashSet::new();
    for element in &setup.mesh.elements {
        let mut free = element.nodes.to_vec();
        free.retain(|node| !held.contains(node));
        for &a in &free {
            pairs.extend(free.iter().map(|&b| (a, b)));
        }
    }
    let estimate = SystemEstimate {
        nodes: setup.mesh.nodes.len() as f64,
        unknowns: first.dofs as f64,
        entries: 9.0 * pairs.len() as f64,
    };
    let share = first.memory as f64 / estimate.iterative();
    assert!(
        (0.75..1.1).contains(&share),
        "{} bytes held, {} estimated",
        first.memory,
        estimate.iterative()
    );
    let iterations = first.cases[0].iterations;
    assert!((1..300).contains(&iterations), "{iterations} iterations");
    let direct = solve(SolverChoice::Direct);
    let (_, largest) = direct.cases[0].max_displacement();
    for (u, v) in direct.cases[0]
        .displacement
        .iter()
        .zip(&first.cases[0].displacement)
    {
        for k in 0..3 {
            assert!(
                (u[k] - v[k]).abs() <= 1e-5 * largest,
                "direct {u:?} against iterative {v:?}"
            );
        }
    }
}
