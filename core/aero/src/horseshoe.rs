// SPDX-License-Identifier: MIT
//! The velocity around a horseshoe vortex: a bound leg from `a` to `b` and
//! two legs trailing from its ends to infinity along one direction. By the
//! Biot-Savart law (Katz and Plotkin, "Low-Speed Aerodynamics", 2nd ed.,
//! Cambridge 2001: the straight vortex segment and the horseshoe).
//!
//! The vortex runs in along the leg at `a`, along the bound leg from `a` to
//! `b`, and out along the leg at `b`. With the legs along the air's way, a
//! positive one lifts towards `direction × (b − a)`.

use std::f64::consts::PI;

use mitcad_vec3::{Vec3, add, add_scaled, cross, dot, norm, scale, sub};

/// Closer to a vortex line than this share of the distance to its ends, a
/// point is on it: no velocity of its own.
const ON_LINE: f64 = 1e-12;

/// The velocity at `p` by a straight vortex of 1 m²/s from `a` to `b`,
/// with a core of radius `core` in which it falls to zero.
pub fn segment(p: Vec3, a: Vec3, b: Vec3, core: f64) -> Vec3 {
    let (r1, r2, along) = (sub(p, a), sub(p, b), sub(b, a));
    let (n1, n2) = (norm(r1), norm(r2));
    let across = cross(r1, r2);
    let square = dot(across, across);
    if n1 == 0.0 || n2 == 0.0 || square <= ON_LINE * ON_LINE * (n1 * n2) * (n1 * n2) {
        return [0.0; 3];
    }
    let ends = dot(along, r1) / n1 - dot(along, r2) / n2;
    let width = core * core * dot(along, along);
    scale(across, ends / (4.0 * PI * (square + width)))
}

/// The velocity at `p` by a vortex of 1 m²/s that starts at `from` and runs
/// to infinity along the unit vector `direction`.
pub fn ray(p: Vec3, from: Vec3, direction: Vec3, core: f64) -> Vec3 {
    let r = sub(p, from);
    let distance = norm(r);
    let across = cross(direction, r);
    let square = dot(across, across);
    if distance == 0.0 || square <= ON_LINE * ON_LINE * distance * distance {
        return [0.0; 3];
    }
    let ends = 1.0 + dot(r, direction) / distance;
    scale(across, ends / (4.0 * PI * (square + core * core)))
}

/// How the velocity of [`ray`] at `p` changes as the ray along x turns
/// toward y, by the tangent of the turn (m/s for a whole one).
pub fn blown(p: Vec3, from: Vec3) -> Vec3 {
    let r = sub(p, from);
    let distance = norm(r);
    let square = r[1] * r[1] + r[2] * r[2];
    // `distance − x`, exact also far along the ray.
    let behind = if r[0] > 0.0 {
        square / (distance + r[0])
    } else {
        distance - r[0]
    };
    if square <= ON_LINE * ON_LINE * distance * distance {
        return [0.0; 3];
    }
    let by = 1.0 / (4.0 * PI * distance * behind);
    let along = cross([1.0, 0.0, 0.0], r);
    add_scaled(
        scale(cross([0.0, 1.0, 0.0], r), by),
        along,
        by * r[1] / behind,
    )
}

/// The velocity at `p` by the two trailing legs of a horseshoe of 1 m²/s.
pub fn trailing(p: Vec3, a: Vec3, b: Vec3, direction: Vec3, core: f64) -> Vec3 {
    sub(ray(p, b, direction, core), ray(p, a, direction, core))
}

/// The velocity at `p` by a whole horseshoe of 1 m²/s.
pub fn horseshoe(p: Vec3, a: Vec3, b: Vec3, direction: Vec3, core: f64) -> Vec3 {
    add(segment(p, a, b, core), trailing(p, a, b, direction, core))
}
