// SPDX-License-Identifier: MIT
//! A fuselage's drag and turning moment.
//!
//! **Moment and side force:** a slender body in the flow at an angle: the
//! turning moment without a force of the ideal flow (Munk, "The
//! Aerodynamic Forces on Airship Hulls", NACA Report 184, 1924), with the
//! shares of the air moved along and across a body of its fineness (an
//! ellipsoid's: Lamb, "Hydrodynamics"), and the drag of the flow across it
//! at larger angles (Allen and Perkins, "A Study of Effects of Viscosity on
//! Flow over Slender Inclined Bodies of Revolution", NACA Report 1048,
//! 1951).
//!
//! **Drag:** a flat plate's friction over the wetted surface, with a factor
//! for the fineness (Raymer, "Aircraft Design: A Conceptual Approach"), and
//! behind a cut-off tail the suction on its base (Hoerner's relation in
//! Saltzman, Wang and Iliff, Journal of Spacecraft and Rockets 44(2), 2007,
//! equation (11)): the more friction before it, the thicker the layer that
//! covers the base and the less the suction.

use std::f64::consts::PI;

use mitcad_airfoil::Air;
use mitcad_vec3::{Vec3, add, cross, norm, scale};
use serde::{Deserialize, Serialize};

use crate::lattice::Motion;

/// The drag coefficient of a long cylinder across the flow below the change
/// of its boundary layer.
const ACROSS: f64 = 1.2;
/// The Reynolds number a smooth body's layer turns turbulent at.
const CHANGE: f64 = 5.0e5;
/// A base's drag coefficient times the root of the drag coefficient of the
/// body before it, both by the base's area (Hoerner).
const BASE: f64 = 0.029;

/// A cut across the fuselage.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyCut {
    /// Its middle (m).
    pub at: Vec3,
    /// m².
    pub area: f64,
    /// m.
    pub perimeter: f64,
    /// Across y and z (m).
    pub width: f64,
    pub height: f64,
}

/// A fuselage as cuts from its nose to its tail.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fuselage {
    pub cuts: Vec<BodyCut>,
    /// Whether its flow is turbulent from the nose.
    pub rough: bool,
}

/// The shares of the air an ellipsoid of a fineness moves with it along
/// and across its axis.
pub fn moved_air(fineness: f64) -> (f64, f64) {
    if fineness < 1.001 {
        return (0.5, 0.5);
    }
    let e2 = 1.0 - 1.0 / (fineness * fineness);
    let e = e2.sqrt();
    let log = ((1.0 + e) / (1.0 - e)).ln();
    let along = 2.0 * (1.0 - e2) / (e2 * e) * (0.5 * log - e);
    let across = 1.0 / e2 - (1.0 - e2) / (2.0 * e2 * e) * log;
    (along / (2.0 - along), across / (2.0 - across))
}

/// The share of a long cylinder's drag across the flow a body of a
/// fineness has (after the measured cylinders of finite length in Hoerner).
fn end_loss(fineness: f64) -> f64 {
    (0.53 + 0.02 * fineness).clamp(0.5, 0.9)
}

impl Fuselage {
    fn sum(&self, value: impl Fn(&BodyCut) -> f64) -> f64 {
        self.cuts
            .windows(2)
            .map(|w| 0.5 * (value(&w[0]) + value(&w[1])) * (w[1].at[0] - w[0].at[0]))
            .sum()
    }

    pub fn length(&self) -> f64 {
        match (self.cuts.first(), self.cuts.last()) {
            (Some(a), Some(b)) => b.at[0] - a.at[0],
            _ => 0.0,
        }
    }

    pub fn volume(&self) -> f64 {
        self.sum(|c| c.area)
    }

    /// The outer surface but for the ends.
    pub fn wetted(&self) -> f64 {
        self.cuts
            .windows(2)
            .map(|w| {
                let along = w[1].at[0] - w[0].at[0];
                let radius = |c: &BodyCut| c.perimeter / (2.0 * PI);
                let slant = along.hypot(radius(&w[1]) - radius(&w[0]));
                0.5 * (w[0].perimeter + w[1].perimeter) * slant
            })
            .sum()
    }

    /// The length over the diameter of a circle with the largest cut.
    pub fn fineness(&self) -> f64 {
        let largest = self.cuts.iter().map(|c| c.area).fold(0.0, f64::max);
        if largest <= 0.0 {
            return 0.0;
        }
        self.length() / (4.0 * largest / PI).sqrt()
    }

    /// The drag coefficient times its area (m²) along the flow.
    pub fn drag_area(&self, speed: f64, air: &Air) -> f64 {
        let fore = self.friction_area(speed, air);
        let base = self.cuts.last().map_or(0.0, |c| c.area);
        if fore <= 0.0 || base <= 0.0 {
            return fore;
        }
        fore + BASE / (fore / base).sqrt() * base
    }

    /// The friction's part of it.
    pub fn friction_area(&self, speed: f64, air: &Air) -> f64 {
        let reynolds = air.reynolds(speed, self.length()).max(1.0);
        let laminar = 1.328 / reynolds.sqrt();
        let turbulent = 0.455 / reynolds.max(1e3).log10().powf(2.58);
        let friction = if self.rough {
            turbulent.max(laminar)
        } else if reynolds < CHANGE {
            laminar
        } else {
            (turbulent - 1700.0 / reynolds).max(laminar)
        };
        let f = self.fineness().max(1.0);
        friction * (1.0 + 60.0 / f.powi(3) + f / 400.0) * self.wetted()
    }

    /// The force (N) and the moment about the origin (N·m) in a motion.
    pub fn load(&self, motion: &Motion, air: &Air) -> (Vec3, Vec3) {
        let length = self.length();
        let volume = self.volume();
        if self.cuts.len() < 2 || length <= 0.0 || volume <= 0.0 {
            return ([0.0; 3], [0.0; 3]);
        }
        let middle = |axis: usize| self.sum(|c| c.area * c.at[axis]) / volume;
        let center = [middle(0), middle(1), middle(2)];
        let wind = motion.at(center);
        let speed = norm(wind);
        if speed <= 0.0 {
            return ([0.0; 3], [0.0; 3]);
        }
        let pressure = 0.5 * air.density * speed * speed;
        let mut force = scale(wind, pressure * self.drag_area(speed, air) / speed);
        // The ideal flow's moment turns the body across the flow: 2 q V (k2
        // − k1) sin α cos α, about the axis across both.
        let (along, across) = moved_air(self.fineness());
        let sideways = [0.0, wind[1], wind[2]];
        // The force of each part of the nose is along the flow across it,
        // that of the tail against it.
        let turning = scale(
            cross([-1.0, 0.0, 0.0], sideways),
            air.density * volume * (across - along) * wind[0],
        );
        let mut moment = add(cross(center, force), turning);
        // The flow across the body, part by part.
        let share = ACROSS * end_loss(self.fineness());
        for w in self.cuts.windows(2) {
            let at = scale(add(w[0].at, w[1].at), 0.5);
            let wind = motion.at(at);
            let side = [0.0, wind[1], wind[2]];
            let across = norm(side);
            let step = w[1].at[0] - w[0].at[0];
            // The breadth seen from the flow across.
            let (width, height) = (
                0.5 * (w[0].width + w[1].width),
                0.5 * (w[0].height + w[1].height),
            );
            let breadth = if across > 0.0 {
                (width * side[2] / across).hypot(height * side[1] / across)
            } else {
                0.0
            };
            let push = scale(side, 0.5 * air.density * across * share * breadth * step);
            force = add(force, push);
            moment = add(moment, cross(at, push));
        }
        (force, moment)
    }

    /// The slope of the turning moment about the origin with the angle of
    /// attack over the dynamic pressure (m³ per radian): its part of the
    /// neutral point.
    pub fn moment_slope(&self) -> f64 {
        let (along, across) = moved_air(self.fineness());
        2.0 * self.volume() * (across - along)
    }
}
