// SPDX-License-Identifier: MIT
//! The response by the modes against the direct solve of the damped equations
//! of motion, `(K + iω C − ω² M) U = F`, at single frequencies (mitcad#6433),
//! and the closed forms the fields are made with. The direct solve is dense
//! Gaussian elimination in complex numbers: a check, not a way to solve.

use super::*;
use crate::Material;
use crate::mesh::{BoundaryFace, TET10_EDGES, TET10_FACES, Tet10};
use crate::setup::{BodySetup, Selection, Support, SupportKind, Target};

/// A bar of `cells` cubes of side 10 along X, each cut into six tetrahedra;
/// its ends are the faces 0 and 1.
fn bar(cells: usize) -> Mesh {
    let size = [2 * cells + 1, 3, 3];
    let index = |p: [usize; 3]| p[0] + size[0] * (p[1] + size[1] * p[2]);
    let mut nodes = vec![[0.0; 3]; size[0] * size[1] * size[2]];
    for k in 0..3 {
        for j in 0..3 {
            for i in 0..size[0] {
                nodes[index([i, j, k])] = [5.0 * i as f64, 5.0 * j as f64, 5.0 * k as f64];
            }
        }
    }
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let mut mesh = Mesh {
        nodes,
        ..Mesh::default()
    };
    for cell in 0..cells {
        for (number, order) in orders.iter().enumerate() {
            let mut corners = [[2 * cell, 0, 0]; 4];
            for step in 0..3 {
                corners[step + 1] = corners[step];
                corners[step + 1][order[step]] += 2;
            }
            // The odd orders turn the other way round.
            if [1, 2, 5].contains(&number) {
                corners.swap(1, 2);
            }
            let mut element = [0; 10];
            for (local, p) in corners.iter().enumerate() {
                element[local] = index(*p);
            }
            for (edge, [a, b]) in TET10_EDGES.iter().enumerate() {
                let middle = std::array::from_fn(|k| (corners[*a][k] + corners[*b][k]) / 2);
                element[4 + edge] = index(middle);
            }
            for (local, face) in TET10_FACES.iter().enumerate() {
                for (tag, x) in [(0, 0), (1, 2 * cells)] {
                    if face[..3].iter().all(|&c| corners[c][0] == x) {
                        mesh.faces.push(BoundaryFace {
                            element: mesh.elements.len(),
                            local,
                            face: tag,
                        });
                    }
                }
            }
            mesh.elements.push(Tet10 {
                nodes: element,
                body: 0,
            });
        }
    }
    mesh
}

/// The bar held at one end, two forces on the other.
fn held_bar(cells: usize) -> StaticProblem {
    let push = |name: &str, force: Vec3| Load {
        name: name.to_owned(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force,
        },
    };
    StaticProblem {
        mesh: bar(cells),
        bodies: vec![BodySetup {
            name: "Bar".to_owned(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Steel".to_owned(),
            youngs_modulus: Some(210_000.0),
            poisson_ratio: Some(0.3),
            density: Some(7.85e-9),
            yield_strength: None,
        }],
        supports: vec![Support {
            name: "Wall".to_owned(),
            selection: Selection::faces(&[0]),
            kind: SupportKind::Fixed,
        }],
        loads: vec![
            push("Down", [0.0, 0.0, -20.0]),
            push("Side", [30.0, 10.0, 0.0]),
        ],
        ..StaticProblem::default()
    }
}

/// Solves a dense complex system by elimination with row swaps.
fn eliminated(mut a: Vec<Vec<Complex>>, mut b: Vec<Complex>) -> Vec<Complex> {
    let n = b.len();
    for column in 0..n {
        let pivot = (column..n)
            .max_by(|&i, &j| a[i][column].size().total_cmp(&a[j][column].size()))
            .unwrap();
        a.swap(column, pivot);
        b.swap(column, pivot);
        let (above, below) = a.split_at_mut(column + 1);
        let own = &above[column];
        for (offset, row) in below.iter_mut().enumerate() {
            let factor = row[column].over(own[column]).scaled(-1.0);
            if factor == Complex::default() {
                continue;
            }
            for k in column..n {
                row[k] += factor * own[k];
            }
            let right = b[column];
            b[column + 1 + offset] += factor * right;
        }
    }
    let mut x = vec![Complex::default(); n];
    for row in (0..n).rev() {
        let mut rest = b[row];
        for k in row + 1..n {
            rest += (a[row][k] * x[k]).scaled(-1.0);
        }
        x[row] = rest.over(a[row][row]);
    }
    x
}

/// Rayleigh's damping `α M + β K` in the direct solve, and by mode the share
/// of critical it is, `α / (2 ω) + β ω / 2`, in the response by the modes:
/// the displacement of every node agrees within 1 % of the largest one below,
/// at, between and above the natural frequencies, up to the end of the range.
/// Without the modes left out the slow response is much further away.
#[test]
fn the_response_by_the_modes_is_the_direct_one() {
    let problem = held_bar(5);
    let (solver, control) = (SolverSettings::default(), Control::none());
    let phases = vec![0.0, 1.0];
    let excitation = Excitation::Loads { phases };
    let all = ModalSettings {
        modes: ModeRequest::Lowest(12),
        prestress: None,
    };
    let found = modes_of(&problem, &all, true, &solver, &control).unwrap();
    let natural: Vec<f64> = found.pairs.iter().map(|(value, _)| value.sqrt()).collect();
    let (alpha, beta) = (0.01 * natural[0], 0.01 / natural[0]);
    let to = 1.3 * natural[2] / (2.0 * PI);
    let settings = VibrationSettings {
        excitation: excitation.clone(),
        from: 0.01 * to,
        to,
        damping: 0.02,
        mode_damping: natural
            .iter()
            .map(|w| 0.5 * (alpha / w + beta * w))
            .enumerate()
            .collect(),
    };
    let solved = solve_vibration(&problem, &settings, &solver, &control).unwrap();
    let forces = unit_forces(&problem, &excitation)
        .unwrap()
        .map(|f| found.system.on_equations(&f));
    let n = found.system.count;
    let first = natural[0] / (2.0 * PI);
    for frequency in [settings.from, 0.7 * first, first, 0.5 * to, 0.99 * to] {
        let omega = 2.0 * PI * frequency;
        let mut a = vec![vec![Complex::default(); n]; n];
        for (row, values) in a.iter_mut().enumerate() {
            for (column, value) in values.iter_mut().enumerate() {
                let (k, m) = (
                    found.stiffness.get(row, column),
                    found.mass.get(row, column),
                );
                *value = Complex::new(k - omega * omega * m, omega * (alpha * m + beta * k));
            }
        }
        let right = (0..n)
            .map(|i| Complex::new(forces[0][i], forces[1][i]))
            .collect();
        let x = eliminated(a, right);
        let direct = [
            found
                .system
                .global(&x.iter().map(|v| v.re).collect::<Vec<_>>()),
            found
                .system
                .global(&x.iter().map(|v| v.im).collect::<Vec<_>>()),
        ];
        let by_modes = solved.results.swing(frequency);
        let away = |ours: &Swing| {
            let mut most = (0.0_f64, 0.0_f64);
            for (own, exact) in [(&ours.re, &direct[0]), (&ours.im, &direct[1])] {
                for (u, v) in own.iter().zip(exact) {
                    most.0 = most.0.max(v3::distance(*u, *v));
                    most.1 = most.1.max(v3::norm(*v));
                }
            }
            most.0 / most.1
        };
        let error = away(&by_modes);
        eprintln!("{frequency:.0} Hz: by the modes within {error:.1e} of the direct solve");
        assert!(error < 0.01, "{frequency} Hz: {error}");
        if frequency == settings.from {
            let mut without = solved.results.clone();
            without.rest.clear();
            let cut = away(&without.swing(frequency));
            assert!(
                cut > 5.0 * error,
                "{cut} without the modes left out, {error}"
            );
        }
    }
}

/// The largest size over a period, and its phase, against the period walked
/// through.
#[test]
fn a_periods_largest_size_is_found() {
    for (a, b) in [
        ([3.0, -1.0, 2.0], [0.5, 4.0, -1.0]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        ([0.0, 0.0, 0.0], [0.0, 2.0, 0.0]),
        ([1.0, 1.0, 0.0], [1.0, 1.0, 0.0]),
    ] {
        let size_at = |phase: f64| v3::norm(v3::combine(a, phase.cos(), b, -phase.sin()));
        let walked = (0..3600)
            .map(|i| size_at(f64::from(i) * PI / 1800.0))
            .fold(0.0, f64::max);
        let (size, phase) = swing(dot(&a, &a), dot(&b, &b), dot(&a, &b));
        assert!((size - walked).abs() < 1e-5 * walked, "{size} {walked}");
        assert!((size_at(phase) - size).abs() < 1e-12 * size);
        assert_eq!(size, largest_size(&a, &b));
    }
}

#[test]
fn a_stress_vector_has_the_von_mises_size() {
    let stress = SymTensor([120.0, -40.0, 15.0, 30.0, -22.0, 8.0]);
    let vector = von_mises_vector(&stress);
    let size = dot(&vector, &vector).sqrt();
    assert!((size - stress.von_mises()).abs() < 1e-12 * size);
}

#[test]
fn a_sweep_has_the_ends_and_the_natural_frequencies() {
    let points = sweep(
        10.0,
        1000.0,
        &[(5.0, 0.02), (120.0, 0.02), (900.0, 0.01), (1500.0, 0.02)],
    );
    assert_eq!((points[0], points[points.len() - 1]), (10.0, 1000.0));
    assert!(points.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(points.contains(&120.0) && points.contains(&900.0));
    // Within the resonance's half width there are several.
    let near = points.iter().filter(|f| (**f - 120.0).abs() <= 2.4).count();
    assert!(near >= 7, "{near}");
}

/// A spectrum is straight on logarithmic scales, and nothing outside.
#[test]
fn a_spectrum_is_read_between_its_points() {
    let spectrum = [[20.0, 0.01], [80.0, 0.04], [2000.0, 0.04]];
    let near = |frequency: f64, density: f64| {
        let read = density_at(&spectrum, frequency);
        assert!((read - density).abs() < 1e-12, "{frequency} Hz: {read}");
    };
    near(20.0, 0.01);
    near(40.0, 0.02);
    near(80.0, 0.04);
    near(2000.0, 0.04);
    near(19.0, 0.0);
    near(2001.0, 0.0);
}
