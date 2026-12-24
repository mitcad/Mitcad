// SPDX-License-Identifier: MIT
//! GMRES for the contacts' unsymmetric systems (mitcad#3722): a
//! convection–diffusion grid (a symmetric diffusion and an unsymmetric
//! convection, as the sliding friction's coupling adds to the stiffness)
//! solved to its tolerance, preconditioned by the factor of its symmetric
//! part and by the factor of another matrix (a factor kept from an
//! earlier iteration); a limit of iterations too small is refused as not
//! converged.

use mitcad_fea::solver::{GMRES_TOLERANCE, Prepared, prepare, solve_gmres};
use mitcad_fea::sparse::CsrMatrix;
use mitcad_fea::{Control, FeaError, Method, SolverChoice, SolverSettings};

/// The five-point diffusion of a `k²` grid with the boundary held (its
/// diagonal `4 + shift`), and `convection` times the central difference
/// along the rows (unsymmetric: `+c` to the east, `−c` to the west).
fn grid(k: usize, shift: f64, convection: f64) -> CsrMatrix {
    let index = |i: usize, j: usize| i + k * j;
    let mut rows = Vec::with_capacity(k * k);
    for j in 0..k {
        for i in 0..k {
            let mut row = vec![index(i, j)];
            if i > 0 {
                row.push(index(i - 1, j));
            }
            if i + 1 < k {
                row.push(index(i + 1, j));
            }
            if j > 0 {
                row.push(index(i, j - 1));
            }
            if j + 1 < k {
                row.push(index(i, j + 1));
            }
            row.sort_unstable();
            rows.push(row);
        }
    }
    let mut matrix = CsrMatrix::from_pattern(rows);
    for j in 0..k {
        for i in 0..k {
            let row = index(i, j);
            matrix.add(row, row, 4.0 + shift);
            if i > 0 {
                matrix.add(row, index(i - 1, j), -1.0 - convection);
            }
            if i + 1 < k {
                matrix.add(row, index(i + 1, j), -1.0 + convection);
            }
            if j > 0 {
                matrix.add(row, index(i, j - 1), -1.0);
            }
            if j + 1 < k {
                matrix.add(row, index(i, j + 1), -1.0);
            }
        }
    }
    matrix
}

fn factor(a: &CsrMatrix) -> Prepared {
    let settings = SolverSettings {
        choice: SolverChoice::Direct,
        ..SolverSettings::default()
    };
    let prepared = prepare(a.clone(), &settings, &Control::none(), &|e| (e, 0)).expect("factor");
    assert_eq!(prepared.method(), Method::Direct);
    prepared
}

/// A known solution and its right-hand side.
fn known(a: &CsrMatrix) -> (Vec<f64>, Vec<f64>) {
    let x: Vec<f64> = (0..a.n).map(|i| ((i as f64) * 0.37).sin() + 0.5).collect();
    let mut b = vec![0.0; a.n];
    a.mul(&x, &mut b);
    (x, b)
}

fn relative_residual(a: &CsrMatrix, x: &[f64], b: &[f64]) -> f64 {
    let mut ax = vec![0.0; a.n];
    a.mul(x, &mut ax);
    let r: f64 = ax.iter().zip(b).map(|(p, q)| (p - q) * (p - q)).sum();
    let size: f64 = b.iter().map(|v| v * v).sum();
    (r / size).sqrt()
}

#[test]
fn unsymmetric_system_by_its_symmetric_part() {
    let a = grid(30, 0.0, 0.1);
    let (expected, b) = known(&a);
    let (x, iterations) =
        solve_gmres(&a, &b, &factor(&grid(30, 0.0, 0.0)), 600, &Control::none()).expect("solved");
    assert!(relative_residual(&a, &x, &b) <= 10.0 * GMRES_TOLERANCE);
    let error = x
        .iter()
        .zip(&expected)
        .map(|(x, e)| (x - e).abs())
        .fold(0.0, f64::max);
    assert!(error < 1e-7, "largest error {error}");
    // A preconditioner near the matrix: far fewer iterations than unknowns.
    assert!(
        iterations > 0 && iterations < 200,
        "{iterations} iterations"
    );
}

#[test]
fn a_symmetric_system_by_another_matrix_factor() {
    // The kept factor of an earlier iteration: another diagonal.
    let a = grid(20, 0.3, 0.0);
    let (_, b) = known(&a);
    let kept = factor(&grid(20, 0.0, 0.0));
    let (x, iterations) = solve_gmres(&a, &b, &kept, 600, &Control::none()).expect("solved");
    assert!(relative_residual(&a, &x, &b) <= 10.0 * GMRES_TOLERANCE);
    assert!(iterations < 100, "{iterations} iterations");
    // Its own factor solves it in one iteration.
    let (x, iterations) = solve_gmres(&a, &b, &factor(&a), 600, &Control::none()).expect("solved");
    assert!(relative_residual(&a, &x, &b) <= 10.0 * GMRES_TOLERANCE);
    assert!(iterations <= 2, "{iterations} iterations");
}

#[test]
fn zero_right_hand_side_and_too_few_iterations() {
    let a = grid(20, 0.0, 0.1);
    let symmetric = factor(&grid(20, 0.0, 0.0));
    let (x, iterations) =
        solve_gmres(&a, &vec![0.0; a.n], &symmetric, 600, &Control::none()).expect("zero");
    assert_eq!(iterations, 0);
    assert!(x.iter().all(|v| *v == 0.0));
    let (_, b) = known(&a);
    match solve_gmres(&a, &b, &symmetric, 1, &Control::none()) {
        Err(FeaError::NotConverged {
            iterations,
            residual,
        }) => {
            assert_eq!(iterations, 1);
            assert!(residual > GMRES_TOLERANCE && residual < 1.0, "{residual}");
        }
        other => panic!("{other:?}"),
    }
}
