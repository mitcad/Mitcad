// SPDX-License-Identifier: MIT
//! The direct solver's sparse LDLᵀ factorisation (faer's, mitcad#3331):
//! solves of grids small and large enough for both of its factorisation
//! kinds, the negative pivots of a shifted matrix against its known
//! eigenvalues (the Sturm sequence check of the eigen analyses), a
//! singular part named in words, and the solver choice by the factor's
//! size from the symbolic analysis.

use std::f64::consts::PI;
use std::sync::Arc;

use mitcad_fea::solver::{DIRECT_PREFERRED, SparseLdlt, SymbolicLdlt, method_for, prepare};
use mitcad_fea::sparse::CsrMatrix;
use mitcad_fea::{Control, FeaError, Method, SolverChoice, SolverSettings};

/// The seven-point Laplacian of a `k³` grid with the boundary held, its
/// diagonal `6 − shift`.
fn laplacian(k: usize, shift: f64) -> CsrMatrix {
    let index = |i: usize, j: usize, l: usize| i + k * (j + k * l);
    let mut rows = Vec::with_capacity(k * k * k);
    let mut values = Vec::with_capacity(k * k * k);
    for l in 0..k {
        for j in 0..k {
            for i in 0..k {
                let mut row = vec![(index(i, j, l), 6.0 - shift)];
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

/// The eigenvalues of [`laplacian`]`(k, 0)`: `Σ (2 − 2 cos(m π / (k + 1)))`
/// over the three axes, `m` from 1 to `k`.
fn laplacian_eigenvalues(k: usize) -> Vec<f64> {
    let axis: Vec<f64> = (1..=k)
        .map(|m| 2.0 - 2.0 * (m as f64 * PI / (k + 1) as f64).cos())
        .collect();
    let mut all = Vec::with_capacity(k * k * k);
    for a in &axis {
        for b in &axis {
            for c in &axis {
                all.push(a + b + c);
            }
        }
    }
    all
}

fn name(number: usize) -> (usize, usize) {
    (number, 0)
}

fn relative_residual(a: &CsrMatrix, x: &[f64], b: &[f64]) -> f64 {
    let mut r = vec![0.0; a.n];
    a.mul(x, &mut r);
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let difference: Vec<f64> = r.iter().zip(b).map(|(r, b)| r - b).collect();
    norm(&difference) / norm(b)
}

#[test]
fn factorises_and_solves_small_and_large_grids() {
    for k in [3, 6, 14] {
        let a = laplacian(k, 0.0);
        let symbolic = Arc::new(SymbolicLdlt::analyse(&a).expect("analysed"));
        let n = a.n;
        // The ordering reduces the fill: far below the dense triangle.
        let dense = n * (n + 1) / 2;
        if k >= 14 {
            assert!(
                symbolic.factor_entries() * 5 < dense,
                "k {k}: {} entries of {dense}",
                symbolic.factor_entries()
            );
        }
        let ldlt = SparseLdlt::factor(&a, symbolic.clone(), &Control::none(), &name)
            .expect("positive definite");
        assert_eq!(ldlt.memory(), symbolic.factor_memory());
        let b: Vec<f64> = (0..n).map(|i| 1.0 + (i % 7) as f64).collect();
        let x = ldlt.solve(&b, &Control::none()).expect("solved");
        let residual = relative_residual(&a, &x, &b);
        assert!(residual < 1e-12, "k {k}: relative residual {residual:e}");
    }
}

#[test]
fn negative_pivots_count_the_eigenvalues_below_the_shift() {
    for (k, shift) in [(5, 0.5), (5, 2.7), (12, 4.05), (12, 0.5)] {
        let eigenvalues = laplacian_eigenvalues(k);
        let gap = eigenvalues
            .iter()
            .map(|value| (value - shift).abs())
            .fold(f64::INFINITY, f64::min);
        assert!(gap > 1e-4, "the shift {shift} lies on an eigenvalue");
        let below = eigenvalues.iter().filter(|&&value| value < shift).count();
        let a = laplacian(k, shift);
        let symbolic = Arc::new(SymbolicLdlt::analyse(&a).expect("analysed"));
        let (ldlt, negative) =
            SparseLdlt::factor_indefinite(&a, symbolic.clone(), &Control::none(), &name)
                .expect("not singular");
        assert_eq!(negative, below, "k {k}, shift {shift}");
        // Positive definite only without negative pivots.
        let definite = SparseLdlt::factor(&a, symbolic, &Control::none(), &name);
        assert_eq!(definite.is_ok(), below == 0, "k {k}, shift {shift}");
        // The indefinite factor still solves.
        let b = vec![1.0; a.n];
        let x = ldlt.solve(&b, &Control::none()).expect("solved");
        let residual = relative_residual(&a, &x, &b);
        assert!(residual < 1e-6, "k {k}: relative residual {residual:e}");
    }
}

#[test]
fn a_singular_part_is_named() {
    // A held grid (equations 0..27) beside a free chain of five equations
    // (27..32) whose rows sum to zero: the chain can move as a whole.
    let grid = laplacian(3, 0.0);
    let free = 5;
    let n = grid.n + free;
    let mut rows: Vec<Vec<usize>> = (0..grid.n).map(|row| grid.row_cols(row).to_vec()).collect();
    for i in 0..free {
        let at = grid.n + i;
        let mut row = Vec::new();
        if i > 0 {
            row.push(at - 1);
        }
        row.push(at);
        if i + 1 < free {
            row.push(at + 1);
        }
        rows.push(row);
    }
    let mut a = CsrMatrix::from_pattern(rows);
    for row in 0..grid.n {
        for &col in grid.row_cols(row) {
            a.add(row, col, grid.get(row, col));
        }
    }
    for i in 0..free {
        let at = grid.n + i;
        if i > 0 {
            a.add(at, at - 1, -1.0);
            a.add(at, at, 1.0);
        }
        if i + 1 < free {
            a.add(at, at + 1, -1.0);
            a.add(at, at, 1.0);
        }
    }
    assert_eq!(a.n, n);
    let symbolic = Arc::new(SymbolicLdlt::analyse(&a).expect("analysed"));
    match SparseLdlt::factor(&a, symbolic, &Control::none(), &name) {
        Err(FeaError::Singular { node, component }) => {
            assert!((grid.n..n).contains(&node), "node {node}");
            assert_eq!(component, 0);
            let text = FeaError::Singular { node, component }.to_string();
            assert!(text.contains("not held"), "{text}");
        }
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("a free chain was factorised"),
    }
}

/// The memory allowed beyond what the direct solver is preferred up to goes
/// to the iterative one: a thin lid of 652 035 unknowns needs 1.8 GiB with
/// it, more than the 1 GiB every study was held to.
#[test]
fn a_model_beyond_the_preferred_factor_is_solved_iteratively_in_the_memory_allowed() {
    const GIB: u64 = 1 << 30;
    let (direct, iterative) = (6 * GIB, 1860 << 20);
    let auto = |limit| method_for(SolverChoice::Auto, direct, iterative, limit);
    assert_eq!(auto(GIB), None);
    assert_eq!(auto(2 * GIB), Some(Method::Iterative));
    // Room for the factor too: still the iterative solver.
    assert_eq!(auto(64 * GIB), Some(Method::Iterative));
    // A small model's method does not depend on the computer's memory where
    // that allows the preferred factor.
    for limit in [DIRECT_PREFERRED, 64 * GIB] {
        let small = method_for(SolverChoice::Auto, DIRECT_PREFERRED, iterative, limit);
        assert_eq!(small, Some(Method::Direct));
    }
    // Such a factor does not fit: the iterative solver.
    let little = method_for(SolverChoice::Auto, DIRECT_PREFERRED, GIB, GIB);
    assert_eq!(little, Some(Method::Iterative));
    // Only the factor fits: the direct solver, whatever its size.
    let only_direct = method_for(SolverChoice::Auto, 3 * GIB, 5 * GIB, 4 * GIB);
    assert_eq!(only_direct, Some(Method::Direct));
    // One asked for is held to the memory allowed alone.
    let asked = |choice, limit| method_for(choice, direct, iterative, limit);
    assert_eq!(asked(SolverChoice::Direct, 2 * GIB), None);
    assert_eq!(asked(SolverChoice::Direct, 6 * GIB), Some(Method::Direct));
    assert_eq!(asked(SolverChoice::Iterative, GIB), None);
    assert_eq!(
        asked(SolverChoice::Iterative, 2 * GIB),
        Some(Method::Iterative)
    );
}

#[test]
fn the_choice_follows_the_factor_size_of_the_symbolic_analysis() {
    let a = laplacian(10, 0.0);
    let needed = SymbolicLdlt::analyse(&a).expect("analysed").factor_memory();
    // The factor's values alone: eight bytes per entry of L.
    let entries = SymbolicLdlt::analyse(&a)
        .expect("analysed")
        .factor_entries() as u64;
    assert!(needed > 8 * entries, "{needed} bytes, {entries} entries");
    let settings = |choice, memory_limit| SolverSettings {
        choice,
        memory_limit,
        ..SolverSettings::default()
    };
    // The direct solver when its factor just fits.
    let prepared = prepare(
        a.clone(),
        &settings(SolverChoice::Auto, needed),
        &Control::none(),
        &name,
    )
    .expect("prepared");
    assert_eq!(prepared.method(), Method::Direct);
    assert_eq!(prepared.memory(), needed);
    // Asked for and a byte short: refused with the factor's size.
    match prepare(
        a.clone(),
        &settings(SolverChoice::Direct, needed - 1),
        &Control::none(),
        &name,
    ) {
        Err(FeaError::TooLarge {
            dofs,
            needed: refused,
            limit,
        }) => {
            assert_eq!((dofs, refused, limit), (a.n, needed, needed - 1));
        }
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("the direct solver was prepared beyond its limit"),
    }
    // Automatic and a byte short: the iterative solver, or a refusal in
    // words when that does not fit either.
    match prepare(
        a.clone(),
        &settings(SolverChoice::Auto, needed - 1),
        &Control::none(),
        &name,
    ) {
        Ok(prepared) => assert_eq!(prepared.method(), Method::Iterative),
        Err(FeaError::TooLarge { needed: other, .. }) => assert!(other >= needed - 1),
        Err(other) => panic!("{other:?}"),
    }
    // Nothing fits in a kilobyte.
    match prepare(
        a.clone(),
        &settings(SolverChoice::Auto, 1000),
        &Control::none(),
        &name,
    ) {
        Err(error @ FeaError::TooLarge { .. }) => {
            assert!(error.to_string().contains("too large"), "{error}");
        }
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("prepared in a kilobyte"),
    }
}
