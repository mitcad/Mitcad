// SPDX-License-Identifier: MIT
//! The numbers of an impeller a mean-line calculation reads.

use std::f64::consts::PI;

use crate::error::{BLADES, PumpError};

/// The blades at their inlet or outlet edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BladeEdge {
    /// The mean diameter of the edge.
    pub diameter: f64,
    /// The channel's width there, from hub to shroud.
    pub width: f64,
    /// The blade's angle from the circumference, rad.
    pub angle: f64,
    /// The blade's thickness, across the blade.
    pub thickness: f64,
}

impl BladeEdge {
    /// The open share of the circumference, 1 − Z s / (π D sin β) (Veres,
    /// NASA TM-106745, 1994, eq. 21).
    pub fn open_share(&self, blades: u32) -> f64 {
        1.0 - f64::from(blades) * self.thickness / (PI * self.diameter * self.angle.sin())
    }

    /// The area the liquid passes through.
    pub fn area(&self, blades: u32) -> f64 {
        PI * self.diameter * self.width * self.open_share(blades)
    }
}

/// An impeller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impeller {
    pub blades: u32,
    pub inlet: BladeEdge,
    pub outlet: BladeEdge,
    /// The suction opening's diameter and the hub's inside it (0 without
    /// one).
    pub eye_diameter: f64,
    pub hub_diameter: f64,
    /// The blade's length along its middle; none: from the angles
    /// ([`Impeller::length`]).
    pub blade_length: Option<f64>,
    /// The largest diameter of the blades' inlet edge, where it meets the
    /// shroud; none: the inlet's.
    pub blade_start: Option<f64>,
}

impl Impeller {
    /// The blade's length: the given one, else that of a blade whose angle
    /// changes evenly over the radius, ∫ dr / sin β by Simpson's rule.
    pub fn length(&self) -> f64 {
        if let Some(length) = self.blade_length {
            return length;
        }
        const PARTS: u32 = 8;
        let radii = (self.outlet.diameter - self.inlet.diameter) / 2.0;
        let (from, to) = (self.inlet.angle, self.outlet.angle);
        let sum: f64 = (0..=PARTS)
            .map(|i| {
                let weight = if i == 0 || i == PARTS {
                    1.0
                } else if i % 2 == 1 {
                    4.0
                } else {
                    2.0
                };
                let angle = from + (to - from) * f64::from(i) / f64::from(PARTS);
                weight / angle.sin()
            })
            .sum();
        radii * sum / (3.0 * f64::from(PARTS))
    }

    /// The impeller with every length times `factor` (an impeller read in
    /// millimetres for the calculation in metres: 0.001).
    pub fn scaled(&self, factor: f64) -> Self {
        let edge = |e: &BladeEdge| BladeEdge {
            diameter: e.diameter * factor,
            width: e.width * factor,
            angle: e.angle,
            thickness: e.thickness * factor,
        };
        Self {
            blades: self.blades,
            inlet: edge(&self.inlet),
            outlet: edge(&self.outlet),
            eye_diameter: self.eye_diameter * factor,
            hub_diameter: self.hub_diameter * factor,
            blade_length: self.blade_length.map(|l| l * factor),
            blade_start: self.blade_start.map(|d| d * factor),
        }
    }

    /// Refuses in words what no calculation can take.
    pub fn check(&self) -> Result<(), PumpError> {
        if !BLADES.contains(&self.blades) {
            return Err(PumpError::Blades(self.blades));
        }
        for (value, what) in [
            (self.inlet.diameter, "the inlet diameter must be positive"),
            (self.inlet.width, "the inlet width must be positive"),
            (
                self.inlet.thickness,
                "the blade thickness at the inlet must be positive",
            ),
            (self.outlet.diameter, "the outlet diameter must be positive"),
            (self.outlet.width, "the outlet width must be positive"),
            (
                self.outlet.thickness,
                "the blade thickness at the outlet must be positive",
            ),
            (
                self.eye_diameter,
                "the suction opening's diameter must be positive",
            ),
            (
                self.blade_length.unwrap_or(1.0),
                "the blade length must be positive",
            ),
            (
                self.blade_start.unwrap_or(1.0),
                "the inlet diameter must be positive",
            ),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(PumpError::Value(what.to_owned()));
            }
        }
        let outlet = self.outlet.angle.to_degrees();
        if outlet > 90.0 + 1e-9 {
            return Err(PumpError::ForwardBlades(outlet));
        }
        // The inlet's design flow is up to 4° flatter than the blade.
        let inlet = self.inlet.angle.to_degrees();
        if !(8.0..=80.0).contains(&inlet) {
            return Err(PumpError::Value(format!(
                "the blade angle at the inlet is {inlet:.0}°; the calculation holds from 8° to 80°"
            )));
        }
        if outlet.is_nan() || outlet < 5.0 {
            return Err(PumpError::Value(format!(
                "the blade angle at the outlet is {outlet:.0}°; the calculation holds from 5° to 90°"
            )));
        }
        if self.inlet.open_share(self.blades) < 0.2 || self.outlet.open_share(self.blades) < 0.2 {
            return Err(PumpError::Value(
                "the blades are so thick that they close the channels between them".to_owned(),
            ));
        }
        if self.inlet.diameter >= 0.95 * self.outlet.diameter {
            return Err(PumpError::Value(
                "the blades are too short: their inlet diameter is almost their outlet diameter"
                    .to_owned(),
            ));
        }
        if !(self.hub_diameter >= 0.0 && self.hub_diameter < self.eye_diameter) {
            return Err(PumpError::Value(
                "the hub must be smaller than the suction opening".to_owned(),
            ));
        }
        Ok(())
    }
}
