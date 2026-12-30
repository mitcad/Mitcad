// SPDX-License-Identifier: MIT
//! The integrals over an element near the point, or around it.
//!
//! The still part (k = 0) of all four over a flat triangle has a closed
//! form: the potential and its slope by the edges' logarithms and the solid
//! angle (Wilton and others, "Potential integrals for uniform and linear
//! source distributions on polygonal and polyhedral domains", IEEE Trans.
//! Antennas Propag. 32, 1984), the second derivative by the Biot–Savart law
//! of the edges (a sheet of dipoles is a ring of vortices). The rest is
//! smooth and is integrated by Gauss's rule.
//!
//! Around the element's own centroid, in its plane, the radius integrates in
//! closed form and the angle is left:
//!
//! - `L = 1/4π ∮ (1 − e^{−jkR}) / jk dθ`
//! - `N = −jk/2 − 1/4π ∮ e^{−jkR} / R dθ` (the finite part)
//!
//! with `R(θ)` the way to the edge; `M` and `Mᵗ` are 0.

use std::f64::consts::PI;

use super::kernel::kernels;
use crate::Complex;
use crate::cavity::TRIANGLE;
use crate::vector::{Vector, add, cross, dot, length, scale, sub, unit};

/// An element is near while its centroid is closer than so many times its
/// longest edge.
pub(super) const NEAR: f64 = 3.0;

/// Closer than this it is cut in four for the smooth part.
const CLOSE: f64 = 1.2;

/// The points and weights of Gauss's rule of ten points on −1 to 1, the
/// positive half (Abramowitz and Stegun, table 25.4).
const GAUSS: [(f64, f64); 5] = [
    (0.148_874_338_981_631_21, 0.295_524_224_714_752_87),
    (0.433_395_394_129_247_2, 0.269_266_719_309_996_36),
    (0.679_409_568_299_024_4, 0.219_086_362_515_982_04),
    (0.865_063_366_688_984_5, 0.149_451_349_150_580_6),
    (0.973_906_528_517_171_7, 0.066_671_344_308_688_14),
];

/// The four integrals at k = 0 over the triangle, seen from `x`.
fn still(x: Vector, nx: Vector, corners: &[Vector; 3], normal: Vector) -> [f64; 4] {
    let height = dot(sub(x, corners[0]), normal);
    let (mut logarithms, mut angles) = (0.0, 0.0);
    let mut slope = [0.0; 3];
    let mut ring = [0.0; 3];
    for side in 0..3 {
        let (a, b) = (corners[side], corners[(side + 1) % 3]);
        let edge = sub(b, a);
        let Some(along) = unit(edge) else {
            continue;
        };
        let out = cross(along, normal);
        let (to_a, to_b) = (sub(a, x), sub(b, x));
        let across = dot(to_a, out);
        let (from, to) = (dot(to_a, along), dot(to_b, along));
        let (ra, rb) = (length(to_a), length(to_b));
        let square = across * across + height * height;
        if square <= 1e-24 * dot(edge, edge) {
            // On the edge's own line it sees nothing of the edge.
            continue;
        }
        let logarithm = if from + to > 0.0 {
            ((rb + to) / (ra + from)).ln()
        } else {
            ((ra - from) / (rb - to)).ln()
        };
        logarithms += across * logarithm;
        angles += (across * to).atan2(square + height.abs() * rb)
            - (across * from).atan2(square + height.abs() * ra);
        slope = sub(slope, scale(out, logarithm));
        let product = ra * rb;
        let turned = cross(to_a, to_b);
        ring = add(
            ring,
            scale(turned, (ra + rb) / (product * (product + dot(to_a, to_b)))),
        );
    }
    let solid = if height == 0.0 {
        0.0
    } else {
        height.signum() * angles
    };
    let slope = sub(slope, scale(normal, solid));
    let whole = 1.0 / (4.0 * PI);
    [
        whole * (logarithms - height.abs() * angles),
        whole * solid,
        whole * dot(nx, slope),
        -whole * dot(nx, ring),
    ]
}

/// What the wave adds to the still part, by Gauss's rule on the triangle or
/// on its four quarters.
fn moving(
    x: Vector,
    nx: Vector,
    corners: &[Vector; 3],
    normal: Vector,
    k: f64,
    cut: bool,
) -> [Complex; 4] {
    let [a, b, c] = *corners;
    let area = 0.5 * length(cross(sub(b, a), sub(c, a)));
    let mut sum = [Complex::new(0.0, 0.0); 4];
    let mut over = |[a, b, c]: [Vector; 3], area: f64| {
        for ([u, v, w], weight) in TRIANGLE {
            let y = add(add(scale(a, u), scale(b, v)), scale(c, w));
            let apart = sub(x, y);
            let wave = kernels(apart, nx, normal, k);
            let rest = kernels(apart, nx, normal, 0.0);
            for part in 0..4 {
                sum[part] += (wave[part] - rest[part]) * (weight * area);
            }
        }
    };
    if cut {
        let middle = |a: Vector, b: Vector| scale(add(a, b), 0.5);
        let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
        for quarter in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
            over(quarter, 0.25 * area);
        }
    } else {
        over([a, b, c], area);
    }
    sum
}

/// The four integrals over an element near `x` and not around it.
pub(super) fn near(
    x: Vector,
    nx: Vector,
    corners: &[Vector; 3],
    normal: Vector,
    k: f64,
) -> [Complex; 4] {
    let centre = scale(add(add(corners[0], corners[1]), corners[2]), 1.0 / 3.0);
    let size = (0..3)
        .map(|side| length(sub(corners[(side + 1) % 3], corners[side])))
        .fold(0.0, f64::max);
    let cut = length(sub(x, centre)) < CLOSE * size;
    let still = still(x, nx, corners, normal);
    let moving = moving(x, nx, corners, normal, k, cut);
    std::array::from_fn(|part| moving[part] + still[part])
}

/// The integrals over an element seen from its own centroid.
pub(super) fn own(centre: Vector, corners: &[Vector; 3], normal: Vector, k: f64) -> [Complex; 4] {
    let none = Complex::new(0.0, 0.0);
    let (mut l, mut n) = (none, none);
    let jk = Complex::new(0.0, k);
    for side in 0..3 {
        let (a, b) = (
            sub(corners[side], centre),
            sub(corners[(side + 1) % 3], centre),
        );
        let Some(along) = unit(sub(b, a)) else {
            continue;
        };
        let across = dot(a, cross(along, normal));
        let from = dot(a, along).atan2(across);
        let to = dot(b, along).atan2(across);
        let (middle, half) = (0.5 * (from + to), 0.5 * (to - from));
        for (place, weight) in GAUSS {
            for sign in [-1.0, 1.0] {
                let angle = middle + sign * half * place;
                let way = across / angle.cos();
                let wave = Complex::from_polar(1.0, -k * way);
                l += (1.0 - wave) / jk * (weight * half);
                n += wave * (weight * half / way);
            }
        }
    }
    let whole = 1.0 / (4.0 * PI);
    [l * whole, none, none, -jk * 0.5 - n * whole]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The closed forms against Gauss's rule on many small pieces, from a
    /// point beside the triangle and one off its plane.
    #[test]
    fn the_closed_forms_are_the_integrals() {
        let corners = [[0.0, 0.0, 0.0], [1.0, 0.1, 0.0], [0.2, 0.9, 0.0]];
        let normal = [0.0, 0.0, 1.0];
        let nx = unit([0.3, -0.5, 0.8]).expect("a direction");
        for x in [
            [1.4, 0.9, 0.0],
            [0.4, 0.3, 0.35],
            [0.1, 0.8, -0.3],
            [-0.5, 0.0, 0.2],
        ] {
            let mut pieces = vec![corners];
            for _ in 0..5 {
                pieces = pieces
                    .iter()
                    .flat_map(|[a, b, c]| {
                        let middle = |a: &Vector, b: &Vector| scale(add(*a, *b), 0.5);
                        let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
                        [[*a, ab, ca], [ab, *b, bc], [ca, bc, *c], [ab, bc, ca]]
                    })
                    .collect();
            }
            let mut sum = [Complex::new(0.0, 0.0); 4];
            for [a, b, c] in pieces {
                let area = 0.5 * length(cross(sub(b, a), sub(c, a)));
                for ([u, v, w], weight) in TRIANGLE {
                    let y = add(add(scale(a, u), scale(b, v)), scale(c, w));
                    let all = kernels(sub(x, y), nx, normal, 0.0);
                    for part in 0..4 {
                        sum[part] += all[part] * (weight * area);
                    }
                }
            }
            let found = still(x, nx, &corners, normal);
            for part in 0..4 {
                let wanted = sum[part].re;
                assert!(
                    (found[part] - wanted).abs() < 1e-6 * (1.0 + wanted.abs()),
                    "integral {part} from {x:?}: {} for {wanted}",
                    found[part]
                );
            }
        }
    }

    /// From its own centroid at a low frequency: the finite part is that of
    /// the closed form of the edges, and the potential the logarithms'.
    #[test]
    fn an_element_around_the_point() {
        let corners = [[0.0, 0.0, 0.0], [1.0, 0.1, 0.0], [0.2, 0.9, 0.0]];
        let normal = [0.0, 0.0, 1.0];
        let centre = [0.4, 1.0 / 3.0, 0.0];
        let rest = still(centre, normal, &corners, normal);
        let own = own(centre, &corners, normal, 1e-5);
        assert!((own[0].re - rest[0]).abs() < 1e-5 * rest[0].abs());
        assert!((own[3].re - rest[3]).abs() < 1e-5 * rest[3].abs());
        assert_eq!(rest[1], 0.0);
    }
}
