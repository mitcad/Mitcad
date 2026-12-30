// SPDX-License-Identifier: MIT
//! Whether a quadratic element is valid by FieldCraft's certified test, most
//! of them told without it (mitcad#7201).
//!
//! The test (`quality::element_validity`) proves the Jacobian determinant
//! positive on the whole element: a cubic, whose Bernstein coefficients bound
//! it from below (A. Johnen, J.-F. Remacle and C. Geuzaine, *Geometrical
//! validity of curvilinear finite elements*, J. Comput. Phys. 233:359–372,
//! 2013). It builds that cubic for every kind of element by general products
//! of polynomials, each in memory of its own, and a mesh's finish asks it for
//! every element round every node that moves. For the quadratic tetrahedron
//! the twenty coefficients are written out here ([`proven`]). Where all of
//! them are clear of the test's own bound by far more than rounding, the test
//! ends at once with "valid", so it need not be asked; every other element is
//! still its to judge. The answers are the same.

use fieldcraft_mesh::Result;
use fieldcraft_mesh::quality::jacobian::TET_EDGES;
use fieldcraft_mesh::quality::{Validity, element_validity};
use fieldcraft_model::{ElementKind, MIN_NORMALIZED_JACOBIAN};
use mitcad_vec3::{self as v3, Vec3};

/// A coefficient above this times the product of the columns' longest control
/// vectors is clear of the test's bound, twice [`MIN_NORMALIZED_JACOBIAN`]
/// times that product, and of the rounding of either way to work it out (some
/// hundred operations, each within 1e-16 of the product).
const CLEAR: f64 = 1e3 * MIN_NORMALIZED_JACOBIAN;

/// Elements further out than this (mm) are left to the test, which refuses
/// coordinates beyond its own limit.
const FAR: f64 = 1e6;

/// What a control point adds to the number of the coefficient it counts in:
/// each of the last three adds a digit to base 4, as at most three meet.
const DIGIT: [usize; 4] = [0, 1, 4, 16];

/// The coefficients' numbers end below this.
const NUMBERS: usize = 49;

/// How many products of three control points each coefficient is the mean of;
/// 0 for a number that is none's.
const PRODUCTS: [f64; NUMBERS] = {
    let mut counts = [0.0; NUMBERS];
    let mut n = 0;
    while n < 64 {
        counts[DIGIT[n / 16] + DIGIT[n / 4 % 4] + DIGIT[n % 4]] += 1.0;
        n += 1;
    }
    counts
};

/// Whether the coefficients alone show the element valid, clear of any
/// rounding.
fn proven(points: &[Vec3; 10]) -> bool {
    if !points.as_flattened().iter().all(|x| x.abs() <= FAR) {
        return false;
    }
    let p = points.map(|x| v3::sub(x, points[0]));
    // The quadratic map's control points, by the two corners they are
    // between.
    let mut control = [[[0.0; 3]; 4]; 4];
    for (v, row) in control.iter_mut().enumerate() {
        row[v] = p[v];
    }
    for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
        let ends = v3::scale(v3::add(p[a], p[b]), 0.5);
        let between = v3::sub(v3::scale(p[4 + k], 2.0), ends);
        control[a][b] = between;
        control[b][a] = between;
    }
    // The Jacobian's columns are linear: a vector at each corner.
    let column =
        |k: usize| [0, 1, 2, 3].map(|j| v3::scale(v3::sub(control[k][j], control[0][j]), 2.0));
    let columns = [column(1), column(2), column(3)];
    let longest = |column: &[Vec3; 4]| column.iter().map(|&c| v3::norm(c)).fold(0.0, f64::max);
    let bound = CLEAR * columns.iter().map(longest).product::<f64>();
    let mut sums = [0.0; NUMBERS];
    for (a, &x) in columns[0].iter().enumerate() {
        for (b, &y) in columns[1].iter().enumerate() {
            let normal = v3::cross(x, y);
            for (c, &z) in columns[2].iter().enumerate() {
                sums[DIGIT[a] + DIGIT[b] + DIGIT[c]] += v3::dot(normal, z);
            }
        }
    }
    // False too for what is not a number.
    let clear = |(&sum, &count): (&f64, &f64)| count == 0.0 || sum > bound * count;
    sums.iter().zip(&PRODUCTS).all(clear)
}

/// Whether the element's Jacobian is positive everywhere, by FieldCraft's
/// certified test; its error where the test cannot be made.
pub(crate) fn positive(points: &[Vec3; 10]) -> Result<bool> {
    if proven(points) {
        return Ok(true);
    }
    let check = element_validity(ElementKind::Tet10, points)?;
    Ok(check.validity == Validity::Valid)
}

/// [`positive`], an element the test cannot be made for not valid.
pub(crate) fn valid(points: &[Vec3; 10]) -> bool {
    positive(points).is_ok_and(|valid| valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Elements whose corners and mid nodes lie further and further off a
    /// regular one's: none is proven here that the certified test refuses,
    /// and most of those it takes are, or nothing would be saved.
    #[test]
    fn what_is_proven_is_valid_by_the_certified_test() {
        let mut seed = 3u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5
        };
        let (mut taken, mut proofs, mut refused) = (0, 0, 0);
        for round in 0..3000 {
            let off = 0.6 * f64::from(round) / 3000.0;
            let mut points = [[0.0; 3]; 10];
            for (k, corner) in [[0.0; 3], [1.0, 0.0, 0.0], [0.5, 0.9, 0.0], [0.5, 0.3, 0.8]]
                .into_iter()
                .enumerate()
            {
                points[k] = corner.map(|x| 40.0 + x + off * next());
            }
            for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
                let middle = v3::scale(v3::add(points[a], points[b]), 0.5);
                points[4 + k] = middle.map(|x| x + off * next());
            }
            let certified = element_validity(ElementKind::Tet10, &points)
                .is_ok_and(|check| check.validity == Validity::Valid);
            let quick = proven(&points);
            assert!(certified || !quick, "{points:?}");
            assert_eq!(valid(&points), certified, "{points:?}");
            taken += usize::from(certified);
            proofs += usize::from(quick);
            refused += usize::from(!certified);
        }
        assert!(refused > 300 && taken > 300, "{taken} {refused}");
        assert!(2 * proofs > taken, "{proofs} of {taken}");
    }
}
