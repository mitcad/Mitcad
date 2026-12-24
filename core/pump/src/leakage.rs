// SPDX-License-Identifier: MIT
//! The liquid that runs back to the inlet through a wear ring's gap
//! (Zhang and Li, Physics of Fluids 35, 2023, 077104, eq. A32 to A35).

use std::f64::consts::PI;

use crate::GRAVITY;
use crate::pump::Ring;

/// The flow through a ring's gap under a head difference.
pub fn through(ring: &Ring, head: f64, omega: f64, viscosity: f64) -> f64 {
    if head <= 0.0 {
        return 0.0;
    }
    let ring_speed = ring.diameter / 2.0 * omega;
    let free = (2.0 * GRAVITY * head).sqrt();
    let resistance = |speed: f64| {
        let turning = 1.0 + 0.5 * (ring_speed / speed).powi(2);
        let reynolds = ring.gap * speed / viscosity;
        let lambda = if reynolds <= 996.6 / turning.sqrt() {
            48.0 / reynolds
        } else {
            0.2704 / reynolds.powf(0.25) * turning.powf(0.375)
        };
        1.5 + lambda * ring.length / (2.0 * ring.gap)
    };
    // The speed v with v² (1.5 + λ(v) l / 2b) = 2 g h: the left side grows
    // with v, so halving a bracket always finds it.
    let (mut low, mut high) = (free * 1e-6, free);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if middle * middle * resistance(middle) > free * free {
            high = middle;
        } else {
            low = middle;
        }
    }
    PI * ring.diameter * ring.gap * 0.5 * (low + high)
}
