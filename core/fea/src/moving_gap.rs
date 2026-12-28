// SPDX-License-Identifier: MIT
//! How the gap between a place of one surface and another surface changes when
//! both move, to the second order (mitcad#7034).
//!
//! A contact round keeps its pairing while the bodies move
//! ([`crate::sliding`]). To the first order the gap `g = n · (x − y(ξ))`
//! changes by `n · (δx − δy)` with the place `ξ` met and the direction `n`
//! kept. Kept for good they are wrong by the square of the movement: two arms
//! that lie on each other and lean together by an angle `θ` then seem to come
//! nearer by `h θ²` (`h` their thickness), and a pressure on them would gain
//! work from leaning. It is a load along the pair of `2 p h` that is not there,
//! under which soft arms buckle to the side. So a round takes the gap with its
//! second order.
//!
//! With the face's tangents `y_α` and metric `a`, its curvature `κ = n · y_αβ`,
//! how the place met moves `ξ = (a − g κ)⁻¹ (t + g b)`, `t_α = y_α · (δx − δy)`,
//! and how the face leans, `b_α = n · δy_α`, the second derivative of the
//! nearest place's distance is
//!
//! `−ξᵀ b' − bᵀ ξ' − ξᵀ κ ξ' + g (b + κ ξ)ᵀ a⁻¹ (b' + κ ξ')`
//!
//! (the linearisation of a frictionless contact's nearest place: Wriggers,
//! "Computational Contact Mechanics"; here at any `g`, held to differences in
//! the tests). It is symmetric: an energy's.

use mitcad_vec3::{self as v3, Vec3};

use crate::element;

type Two = [[f64; 2]; 2];

/// The second derivatives of the six-node triangle's shape functions along
/// `ss`, `st` and `tt`.
const SECOND: [[f64; 3]; 6] = [
    [4.0, 4.0, 4.0],
    [4.0, 0.0, 0.0],
    [0.0, 0.0, 4.0],
    [-8.0, -4.0, 0.0],
    [0.0, 4.0, 0.0],
    [0.0, -4.0, -8.0],
];

/// So near the centre of the face's curvature that `a − g κ` has less than
/// this share of `a`'s determinant, a place has no nearest one to follow.
const NEAREST: f64 = 0.1;

/// The gap's second order at one place: `½ Σ form_ij f_i f_j` of the four
/// linear functions `f` of the nodes' displacements (`ξ`, then `b`).
pub(crate) struct MovingGap {
    /// The slave triangle's nodes, then the master's.
    pub(crate) nodes: [usize; 12],
    /// Each function's share of every node's displacement.
    pub(crate) by: [[Vec3; 12]; 4],
    pub(crate) form: [[f64; 4]; 4],
}

impl MovingGap {
    /// Of the place `shape` of a slave triangle that is `across` from the place
    /// `weights` of the master triangle at `places` along its `normal` there;
    /// none where no nearest place can be followed.
    pub(crate) fn of(
        nodes: [usize; 12],
        shape: &[f64; 6],
        places: &[Vec3; 6],
        weights: &[f64; 6],
        normal: Vec3,
        across: f64,
    ) -> Option<Self> {
        // The place in the master triangle, from its shape functions.
        let w = weights;
        let (s, t) = (w[1] + 0.5 * (w[3] + w[4]), w[2] + 0.5 * (w[4] + w[5]));
        let (_, d) = element::tri6_shape(s, t);
        let mut along = [[0.0; 3]; 2];
        let mut bends = [0.0; 3];
        for k in 0..6 {
            for (sum, share) in along.iter_mut().zip(d[k]) {
                *sum = v3::add_scaled(*sum, places[k], share);
            }
            for (sum, share) in bends.iter_mut().zip(SECOND[k]) {
                *sum += share * v3::dot(places[k], normal);
            }
        }
        let curvature: Two = [[bends[0], bends[1]], [bends[1], bends[2]]];
        let metric: Two = along.map(|a| along.map(|b| v3::dot(a, b)));
        let (metric_inverse, size) = inverse(&metric)?;
        let upright: Two = std::array::from_fn(|i| {
            std::array::from_fn(|j| metric[i][j] - across * curvature[i][j])
        });
        let (follows, left) = inverse(&upright)?;
        if size <= 0.0 || upright[0][0] <= 0.0 || left < NEAREST * size {
            return None;
        }
        let mut by = [[[0.0; 3]; 12]; 4];
        for a in 0..2 {
            for k in 0..6 {
                by[2 + a][6 + k] = v3::scale(normal, d[k][a]);
            }
        }
        for node in 0..12 {
            // `t + g b` of the node.
            let share = if node < 6 {
                shape[node]
            } else {
                -weights[node - 6]
            };
            let pushed: [Vec3; 2] =
                std::array::from_fn(|a| v3::combine(along[a], share, by[2 + a][node], across));
            for a in 0..2 {
                by[a][node] = v3::combine(pushed[0], follows[a][0], pushed[1], follows[a][1]);
            }
        }
        let turned = product(&curvature, &metric_inverse);
        let bent = product(&turned, &curvature);
        let mut form = [[0.0; 4]; 4];
        for i in 0..2 {
            for j in 0..2 {
                let both = across * turned[i][j] - if i == j { 1.0 } else { 0.0 };
                form[i][j] = across * bent[i][j] - curvature[i][j];
                form[i][2 + j] = both;
                form[2 + j][i] = both;
                form[2 + i][2 + j] = across * metric_inverse[i][j];
            }
        }
        Some(Self { nodes, by, form })
    }

    /// The gap's change past the first order when each node has moved by
    /// `moved`, and its derivative by every node's displacement.
    pub(crate) fn change(&self, moved: impl Fn(usize) -> Vec3) -> (f64, [Vec3; 12]) {
        let moved = self.nodes.map(moved);
        let f: [f64; 4] = std::array::from_fn(|i| {
            self.by[i]
                .iter()
                .zip(&moved)
                .map(|(by, moved)| v3::dot(*by, *moved))
                .sum()
        });
        let pull = self.form.map(|row| dot4(&row, &f));
        let mut derivative = [[0.0; 3]; 12];
        for (by, pull) in self.by.iter().zip(pull) {
            for (sum, by) in derivative.iter_mut().zip(by) {
                *sum = v3::add_scaled(*sum, *by, pull);
            }
        }
        (0.5 * dot4(&f, &pull), derivative)
    }
}

pub(crate) fn dot4(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn product(a: &Two, b: &Two) -> Two {
    std::array::from_fn(|i| std::array::from_fn(|j| a[i][0] * b[0][j] + a[i][1] * b[1][j]))
}

/// The inverse and the determinant; none when it is 0 or no number.
fn inverse(m: &Two) -> Option<(Two, f64)> {
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    (det.is_finite() && det != 0.0).then(|| {
        (
            [
                [m[1][1] / det, -m[0][1] / det],
                [-m[1][0] / det, m[0][0] / det],
            ],
            det,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::contacts::project_tri6;

    /// A slave triangle above a bulging master triangle.
    const SLAVE: [Vec3; 6] = [
        [0.1, 0.1, 0.0],
        [0.2, 0.7, 0.0],
        [0.7, 0.2, 0.0],
        [0.15, 0.4, 0.0],
        [0.45, 0.45, 0.0],
        [0.4, 0.15, 0.0],
    ];
    const MASTER: [Vec3; 6] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.1, 0.05],
        [0.1, 0.9, -0.04],
        [0.5, 0.02, 0.08],
        [0.56, 0.5, 0.06],
        [0.04, 0.46, 0.03],
    ];

    /// The gap of the slave triangle's middle and what it is measured with.
    fn gap(x: &[Vec3; 12]) -> (f64, [f64; 6], [f64; 6], Vec3) {
        let (shape, _) = element::tri6_shape(1.0 / 3.0, 1.0 / 3.0);
        let middle = (0..6).fold([0.0; 3], |sum, k| v3::add_scaled(sum, x[k], shape[k]));
        let master: [Vec3; 6] = std::array::from_fn(|k| x[6 + k]);
        let (weights, at, normal) = project_tri6(middle, &master).expect("a triangle");
        let across = v3::dot(v3::sub(middle, at), normal);
        (across, shape, weights, normal)
    }

    /// The gap of the moved triangles is its first and second order together,
    /// but for the movement's third power; the first alone misses its square.
    #[test]
    fn the_gap_follows_the_surfaces_to_the_second_order() {
        for height in [0.05, 0.2, -0.05] {
            let x: [Vec3; 12] = std::array::from_fn(|k| match k {
                0..6 => v3::add(SLAVE[k], [0.0, 0.0, height]),
                _ => MASTER[k - 6],
            });
            let (across, shape, weights, normal) = gap(&x);
            let moving = MovingGap::of(
                std::array::from_fn(|k| k),
                &shape,
                &MASTER,
                &weights,
                normal,
                across,
            )
            .expect("a nearest place");
            // Movements without a pattern.
            let push: [Vec3; 12] = std::array::from_fn(|k| {
                std::array::from_fn(|c| ((3 * k + c) as f64 * 1.7 + 0.4).sin())
            });
            let missed = |by: f64| {
                let there = std::array::from_fn(|k| v3::add_scaled(x[k], push[k], by));
                let first: f64 = (0..12)
                    .map(|k| {
                        let share = if k < 6 { shape[k] } else { -weights[k - 6] };
                        by * share * v3::dot(normal, push[k])
                    })
                    .sum();
                let (second, _) = moving.change(|k| v3::scale(push[k], by));
                let change = gap(&there).0 - across - first;
                (change.abs(), (change - second).abs())
            };
            let ((square, wide), (_, narrow)) = (missed(0.002), missed(0.001));
            assert!(square > 5e-8, "{square}");
            assert!(wide < 0.3 * square, "{wide} of {square}");
            assert!(narrow < 0.2 * wide, "{narrow} after {wide}");
        }
    }

    /// The derivative is the change's own: exact by differences, as the change
    /// is a square.
    #[test]
    fn the_changes_derivative_is_its_own() {
        let x: [Vec3; 12] = std::array::from_fn(|k| match k {
            0..6 => v3::add(SLAVE[k], [0.0, 0.0, 0.1]),
            _ => MASTER[k - 6],
        });
        let (across, shape, weights, normal) = gap(&x);
        let nodes = std::array::from_fn(|k| k);
        let moving =
            MovingGap::of(nodes, &shape, &MASTER, &weights, normal, across).expect("a place");
        let at: [Vec3; 12] =
            std::array::from_fn(|k| std::array::from_fn(|c| 0.1 * ((3 * k + c) as f64).cos()));
        let (_, derivative) = moving.change(|k| at[k]);
        for node in 0..12 {
            for c in 0..3 {
                let there = |by: f64| {
                    let mut at = at;
                    at[node][c] += by;
                    moving.change(|k| at[k]).0
                };
                let slope = (there(0.1) - there(-0.1)) / 0.2;
                assert!((slope - derivative[node][c]).abs() < 1e-12);
            }
        }
        for i in 0..4 {
            for j in 0..4 {
                assert!((moving.form[i][j] - moving.form[j][i]).abs() < 1e-12);
            }
        }
    }
}
