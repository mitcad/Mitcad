// SPDX-License-Identifier: MIT
//! A steady wind that grows with height.

use mitcad_vec3::Vec3;

/// The height the wind's speed is given at (m).
pub const WIND_HEIGHT: f64 = 2.0;

/// A steady wind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wind {
    /// At [`WIND_HEIGHT`] over the ground (m/s).
    pub speed: f64,
    /// Where it blows from, clockwise seen from above, from the heading the
    /// flight starts with (radians): 0 a head wind, π/2 from the right.
    pub from: f64,
}

impl Wind {
    /// The air's velocity at a height, in the ground's axes: the one-seventh
    /// power law, the usual one for open ground.
    pub fn at(&self, height: f64) -> Vec3 {
        if self.speed == 0.0 {
            return [0.0; 3];
        }
        let speed = self.speed * (height.max(0.0) / WIND_HEIGHT).powf(1.0 / 7.0);
        let (sin, cos) = self.from.sin_cos();
        [-speed * cos, -speed * sin, 0.0]
    }
}
