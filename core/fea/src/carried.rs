// SPDX-License-Identifier: MIT
//! Moments and loads at a point carried onto faces that move far (a
//! nonlinear analysis with large displacements): a Moment, a Remote load
//! and the pull on a point mass.
//!
//! The coupling of [`crate::loads::remote`] spreads a force `F` at a point
//! `p` and a moment `M` over faces as the traction `F / A + θ × r`, `r` a
//! place from the faces' centroid `c` and `θ = I⁻¹ (M + (p − c) × F)`. Kept
//! as it is while the faces turn by `φ`, such a couple has the moment
//! `M cos φ` only, and a force on an arm never gets the moment of its new
//! lever. So the coupling is worked out on the displaced faces at every
//! iteration, and the point goes with them as if fastened by a rigid arm:
//! `p = c + R (P − C)`, `R` the rotation that fits the faces' motion best in
//! the mean square (Horn, "Closed-form solution of absolute orientation
//! using unit quaternions", J. Opt. Soc. Am. A 4 (1987)). The force and the
//! moment keep their directions.
//!
//! What the load changes when the faces turn by `ω` is a stiffness of its
//! own. With the arm `a = p − c` and `J = ∫ r rᵀ dA` it is
//! `D = a Fᵀ − (a · F) 1 + J [θ]×` on the faces' mean turn (the first two
//! terms the lever's change, the last one the traction turning with the
//! faces; symmetric for a force on an arm, which has a potential). The mean
//! turn is `ω = Bᵀ u`, the columns of `B` the nodal forces of unit moments,
//! so the tangent is `K − B D Bᵀ`: solved with the factor of `K` by the
//! Sherman–Morrison–Woodbury formula ([`corrected`]).

use mitcad_vec3::{self as v3, Vec3};

use crate::element;
use crate::error::FeaError;
use crate::linalg::symmetric_eigen;
use crate::loads::{Out, coupling, remote};
use crate::mesh::Mesh;

/// A force and a moment at a point, carried onto faces.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CarriedLoad {
    /// The load's name, for messages.
    pub(crate) name: String,
    /// Face tags.
    pub(crate) faces: Vec<u32>,
    /// Where the force acts on the bodies as they were (of a moment alone:
    /// anywhere).
    pub(crate) point: Vec3,
    pub(crate) force: Vec3,
    pub(crate) moment: Vec3,
}

/// The stiffness a carried load has of its own: `B D Bᵀ`.
pub(crate) struct Turning {
    /// The columns of `B`: the nodal forces of a unit moment about X, Y
    /// and Z.
    pub(crate) unit_moments: [Vec<Vec3>; 3],
    /// `D`, by rows.
    pub(crate) d: [Vec3; 3],
}

impl CarriedLoad {
    /// Adds its nodal forces at load factor `factor` on `moved` (`mesh`
    /// with its nodes displaced).
    pub(crate) fn add(
        &self,
        mesh: &Mesh,
        moved: &Mesh,
        factor: f64,
        forces: &mut [Vec3],
    ) -> Result<(), FeaError> {
        remote(
            moved,
            &self.name,
            &self.faces,
            self.place(mesh, moved),
            v3::scale(self.force, factor),
            v3::scale(self.moment, factor),
            &mut Out::Nodes(forces),
        )
    }

    /// Where the point is when the faces have moved to `moved`.
    fn place(&self, mesh: &Mesh, moved: &Mesh) -> Vec3 {
        if self.force == [0.0; 3] {
            return self.point;
        }
        // The faces' centroids before and after, each place weighed by the
        // area it had, and the correlation of the places about them.
        let mut area = 0.0;
        let mut before = [0.0; 3];
        let mut after = [0.0; 3];
        let mut places: Vec<(Vec3, Vec3, f64)> = Vec::new();
        for face in mesh.faces_tagged(&self.faces) {
            let nodes = mesh.face_nodes(face);
            let x = nodes.map(|node| mesh.nodes[node]);
            for point in element::surface_points(&x) {
                let mut now = [0.0; 3];
                for (node, n) in nodes.iter().zip(point.shape) {
                    now = v3::add_scaled(now, moved.nodes[*node], n);
                }
                area += point.area;
                before = v3::add_scaled(before, point.point, point.area);
                after = v3::add_scaled(after, now, point.area);
                places.push((point.point, now, point.area));
            }
        }
        if area <= 0.0 {
            return self.point;
        }
        let before = v3::scale(before, 1.0 / area);
        let after = v3::scale(after, 1.0 / area);
        let mut s = [[0.0; 3]; 3];
        for (from, to, weight) in &places {
            let (l, r) = (v3::sub(*from, before), v3::sub(*to, after));
            for i in 0..3 {
                for j in 0..3 {
                    s[i][j] += weight * l[i] * r[j];
                }
            }
        }
        v3::add(after, turned(&s, v3::sub(self.point, before)))
    }

    /// The stiffness of its own at load factor `factor` on `moved`; none
    /// when it has none.
    pub(crate) fn turning(
        &self,
        mesh: &Mesh,
        moved: &Mesh,
        factor: f64,
    ) -> Result<Option<Turning>, FeaError> {
        let force = v3::scale(self.force, factor);
        let moment = v3::scale(self.moment, factor);
        let (_, centroid, inertia) = coupling(moved, &self.faces);
        let arm = v3::sub(self.place(mesh, moved), centroid);
        let Some((inverse, _)) = element::inverse3(inertia) else {
            return Ok(None);
        };
        let about = v3::add(moment, v3::cross(arm, force));
        let theta = inverse.map(|row| v3::dot(row, about));
        let d = lever_stiffness(arm, force, &inertia, theta);
        if d.iter().flatten().all(|value| *value == 0.0) {
            return Ok(None);
        }
        let mut unit_moments: [Vec<Vec3>; 3] =
            std::array::from_fn(|_| vec![[0.0; 3]; mesh.nodes.len()]);
        for (axis, forces) in unit_moments.iter_mut().enumerate() {
            let mut unit = [0.0; 3];
            unit[axis] = 1.0;
            remote(
                moved,
                &self.name,
                &self.faces,
                centroid,
                [0.0; 3],
                unit,
                &mut Out::Nodes(forces),
            )?;
        }
        Ok(Some(Turning { unit_moments, d }))
    }
}

/// `D = a Fᵀ − (a · F) 1 + J [θ]×`, `J = ½ tr(I) 1 − I`.
fn lever_stiffness(arm: Vec3, force: Vec3, inertia: &[Vec3; 3], theta: Vec3) -> [Vec3; 3] {
    let half = 0.5 * (inertia[0][0] + inertia[1][1] + inertia[2][2]);
    let along = v3::dot(arm, force);
    // [θ]× by rows.
    let cross = [
        [0.0, -theta[2], theta[1]],
        [theta[2], 0.0, -theta[0]],
        [-theta[1], theta[0], 0.0],
    ];
    let mut d = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut value = arm[i] * force[j];
            if i == j {
                value -= along;
            }
            for k in 0..3 {
                let spread = if i == k { half } else { 0.0 } - inertia[i][k];
                value += spread * cross[k][j];
            }
            d[i][j] = value;
        }
    }
    d
}

/// `v` turned by the rotation that takes the places `l` to the places `r`
/// best in the mean square, `s` their correlation `Σ w l rᵀ` (Horn 1987: the
/// unit quaternion of the largest eigenvalue).
fn turned(s: &[[f64; 3]; 3], v: Vec3) -> Vec3 {
    let [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]] = *s;
    let n = [
        xx + yy + zz,
        yz - zy,
        zx - xz,
        xy - yx,
        yz - zy,
        xx - yy - zz,
        xy + yx,
        zx + xz,
        zx - xz,
        xy + yx,
        yy - xx - zz,
        yz + zy,
        xy - yx,
        zx + xz,
        yz + zy,
        zz - xx - yy,
    ];
    let (_, vectors) = symmetric_eigen(&n, 4);
    let Some(q) = vectors.last() else {
        return v;
    };
    let (w, axis) = (q[0], [q[1], q[2], q[3]]);
    // v + 2 w (q × v) + 2 q × (q × v)
    let first = v3::cross(axis, v);
    let second = v3::cross(axis, first);
    v3::add_scaled(v3::add_scaled(v, first, 2.0 * w), second, 2.0)
}

/// Solves the system for a right-hand side.
type Solve<'a> = &'a mut dyn FnMut(&[f64]) -> Result<Vec<f64>, FeaError>;

/// The solution of `(K − B D Bᵀ) x = r` from `y = K⁻¹ r`: `columns` the
/// columns of `B` (three for each block of `D`), `solve` the solution with
/// `K`. None when the loads take the stiffness away as the faces turn: past
/// a buckling load.
pub(crate) fn corrected(
    y: Vec<f64>,
    columns: &[Vec<f64>],
    blocks: &[[Vec3; 3]],
    solve: Solve<'_>,
) -> Result<Option<Vec<f64>>, FeaError> {
    let k = columns.len();
    let along = |x: &[f64]| -> Vec<f64> {
        columns
            .iter()
            .map(|column| column.iter().zip(x).map(|(a, b)| a * b).sum())
            .collect()
    };
    // D times a small vector.
    let times_d = |v: &[f64]| -> Vec<f64> {
        (0..k)
            .map(|i| {
                let first = 3 * (i / 3);
                (0..3)
                    .map(|j| blocks[i / 3][i % 3][j] * v[first + j])
                    .sum::<f64>()
            })
            .collect()
    };
    let mut z = Vec::with_capacity(k);
    for column in columns {
        z.push(solve(column)?);
    }
    // S = Bᵀ K⁻¹ B, symmetric, and 1 − D S.
    let s: Vec<Vec<f64>> = z.iter().map(|column| along(column)).collect();
    let mut small = vec![0.0; k * k];
    for j in 0..k {
        let ds = times_d(&s[j]);
        for i in 0..k {
            small[i * k + j] = if i == j { 1.0 } else { 0.0 } - ds[i];
        }
    }
    if symmetric(blocks) && largest_share(&s, &times_d) >= 1.0 {
        return Ok(None);
    }
    let mut right = times_d(&along(&y));
    if solve_small(&mut small, &mut right) <= 0.0 {
        return Ok(None);
    }
    let mut x = y;
    for (column, factor) in z.iter().zip(&right) {
        for (value, part) in x.iter_mut().zip(column) {
            *value += factor * part;
        }
    }
    Ok(Some(x))
}

/// Whether the loads' stiffness is symmetric (forces on arms only).
fn symmetric(blocks: &[[Vec3; 3]]) -> bool {
    blocks.iter().all(|d| {
        let largest = d.iter().flatten().fold(0.0, |m: f64, v| m.max(v.abs()));
        (0..3).all(|i| (0..i).all(|j| (d[i][j] - d[j][i]).abs() <= 1e-9 * largest))
    })
}

/// The largest share of the stiffness a symmetric load stiffness takes away:
/// the largest eigenvalue of `S^½ D S^½`. At 1 the structure buckles; the
/// determinant of `1 − D S` alone would miss two buckling loads passed at
/// once, as a square post has.
fn largest_share(s: &[Vec<f64>], times_d: &dyn Fn(&[f64]) -> Vec<f64>) -> f64 {
    let k = s.len();
    let flat: Vec<f64> = (0..k * k)
        .map(|i| 0.5 * (s[i / k][i % k] + s[i % k][i / k]))
        .collect();
    let (values, vectors) = symmetric_eigen(&flat, k);
    let mut root = vec![vec![0.0; k]; k];
    for (value, vector) in values.iter().zip(&vectors) {
        let size = value.max(0.0).sqrt();
        for i in 0..k {
            for j in 0..k {
                root[i][j] += size * vector[i] * vector[j];
            }
        }
    }
    let d_root: Vec<Vec<f64>> = root.iter().map(|column| times_d(column)).collect();
    let share: Vec<f64> = (0..k * k)
        .map(|at| {
            let (i, j) = (at / k, at % k);
            let entry = |a: usize, b: usize| -> f64 {
                root[a].iter().zip(&d_root[b]).map(|(p, q)| p * q).sum()
            };
            0.5 * (entry(i, j) + entry(j, i))
        })
        .collect();
    let (shares, _) = symmetric_eigen(&share, k);
    shares.last().copied().unwrap_or(0.0)
}

/// Solves the small system `a x = b` in place (Gauss elimination with row
/// exchanges); returns the determinant of `a`, 0 when it is singular.
fn solve_small(a: &mut [f64], b: &mut [f64]) -> f64 {
    let n = b.len();
    let mut determinant = 1.0;
    for column in 0..n {
        let pivot = (column..n)
            .max_by(|p, q| a[p * n + column].abs().total_cmp(&a[q * n + column].abs()))
            .unwrap_or(column);
        if a[pivot * n + column] == 0.0 || !a[pivot * n + column].is_finite() {
            return 0.0;
        }
        if pivot != column {
            for k in 0..n {
                a.swap(pivot * n + k, column * n + k);
            }
            b.swap(pivot, column);
            determinant = -determinant;
        }
        let head = a[column * n + column];
        determinant *= head;
        for row in column + 1..n {
            let factor = a[row * n + column] / head;
            for k in column..n {
                a[row * n + k] -= factor * a[column * n + k];
            }
            b[row] -= factor * b[column];
        }
    }
    for row in (0..n).rev() {
        let rest: f64 = (row + 1..n).map(|k| a[row * n + k] * b[k]).sum();
        b[row] = (b[row] - rest) / a[row * n + row];
    }
    determinant
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rotation that fits best is the one the places were turned by,
    /// also of a flat face (its places lie in one plane).
    #[test]
    fn a_turned_face_gives_its_rotation() {
        let (sin, cos) = 0.7f64.sin_cos();
        // About Y.
        let turn = |p: Vec3| [cos * p[0] + sin * p[2], p[1], cos * p[2] - sin * p[0]];
        let flat = [
            [0.0, -2.0, -1.0],
            [0.0, 2.0, -1.0],
            [0.0, 2.0, 1.0],
            [0.0, -2.0, 1.0],
        ];
        let mut s = [[0.0; 3]; 3];
        for l in flat {
            let r = turn(l);
            for i in 0..3 {
                for j in 0..3 {
                    s[i][j] += l[i] * r[j];
                }
            }
        }
        let arm = [5.0, 1.0, -3.0];
        let (is, right) = (turned(&s, arm), turn(arm));
        assert!(v3::distance(is, right) < 1e-12, "{is:?} {right:?}");
    }

    /// The stiffness of a force on an arm is symmetric: such a load has a
    /// potential, the work of the force at its point.
    #[test]
    fn a_force_on_an_arm_has_a_symmetric_stiffness() {
        let inertia = [[5.0, 0.3, 0.0], [0.3, 4.0, -0.2], [0.0, -0.2, 3.0]];
        let (arm, force) = ([4.0, -1.0, 2.0], [-3.0, 0.5, 1.5]);
        let (inverse, _) = element::inverse3(inertia).expect("it can carry a moment");
        let about = v3::cross(arm, force);
        let theta = inverse.map(|row| v3::dot(row, about));
        let d = lever_stiffness(arm, force, &inertia, theta);
        assert!(symmetric(&[d]), "{d:?}");
    }

    /// `(K − B D Bᵀ) x = r` on a small matrix, and what takes the stiffness
    /// away is told.
    #[test]
    fn the_corrected_solution_solves_the_whole_matrix() {
        let k = [4.0, 5.0, 6.0];
        let columns = vec![
            vec![1.0, 0.5, 0.0],
            vec![0.0, 1.0, 0.0],
            vec![0.2, 0.0, 1.0],
        ];
        let d = [[1.0, 0.2, 0.0], [0.2, 0.5, 0.1], [0.0, 0.1, -2.0]];
        let r = [1.0, 2.0, 3.0];
        let mut solve = |b: &[f64]| -> Result<Vec<f64>, FeaError> {
            Ok(b.iter().zip(k).map(|(b, k)| b / k).collect())
        };
        let y: Vec<f64> = r.iter().zip(k).map(|(r, k)| r / k).collect();
        let x = corrected(y.clone(), &columns, &[d], &mut solve)
            .expect("solves")
            .expect("it keeps its stiffness");
        let turn: Vec<f64> = columns
            .iter()
            .map(|c| c.iter().zip(&x).map(|(a, b)| a * b).sum())
            .collect();
        for row in 0..3 {
            let mut left = k[row] * x[row];
            for (i, column) in columns.iter().enumerate() {
                let load: f64 = (0..3).map(|j| d[i][j] * turn[j]).sum();
                left -= column[row] * load;
            }
            assert!((left - r[row]).abs() < 1e-12, "row {row}: {left}");
        }
        let strong = d.map(|row| row.map(|value| 10.0 * value));
        assert!(
            corrected(y, &columns, &[strong], &mut solve)
                .expect("solves")
                .is_none()
        );
    }
}
