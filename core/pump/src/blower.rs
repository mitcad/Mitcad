// SPDX-License-Identifier: MIT
//! A radial wheel in air (mitcad#8138): a blower's pressure at a flow, in its
//! spiral or without a housing, and its curve.
//!
//! The balance is the pump's ([`crate::losses`]) with air as the liquid:
//! Euler's equation with Wiesner's slip, the friction, the incidence, what the
//! spiral mixes away, the leakage at the inlet and the wheel's outer faces.
//! It is asked at every flow, not at the design flow with published shapes
//! around it: those are of pumps, and end at half the flow and at 1.25 times
//! it, while a fan is used from a closed outlet to a free one.
//!
//! Blades may lean forward: an angle past 90° in [`BladeEdge`] is one bent
//! into the rotation. The pump's own checks do not hold here; [`Blower::new`]
//! has the fan's.

use std::f64::consts::PI;
use std::ops::RangeInclusive;

use crate::GRAVITY;
use crate::control::Control;
use crate::design_flow;
use crate::error::PumpError;
use crate::impeller::Impeller;
use crate::liquid::Liquid;
use crate::losses::{self, ROUNDS};
use crate::pump::{Casing, Pump};

/// The blade counts taken.
pub const BLOWER_BLADES: RangeInclusive<u32> = 3..=120;
/// The blade angles taken, from the circumference against the rotation, rad.
const ANGLES: RangeInclusive<f64> = (5.0 * PI / 180.0)..=(175.0 * PI / 180.0);
/// The roughness of the walls, m: a smooth plastic or sheet metal.
const SMOOTH: f64 = 1e-5;
/// The points of a curve, and its smallest flow by the largest.
pub const BLOWER_POINTS: usize = 25;
const CURVE_FROM: f64 = 0.1;
/// The end of the pressure is looked for up to this flow, by the wheel's
/// outlet and its speed, in so many steps.
const MOST_FLOW: f64 = 1.5;
const STEPS: usize = 60;

/// The spiral a wheel blows into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spiral {
    /// Its smallest section beside the tongue, where it ends, m².
    pub throat: f64,
    /// Twice the tongue's distance from the axis, m.
    pub base_diameter: f64,
    /// Along the axis, m.
    pub width: f64,
    /// The free area of the outlet, m².
    pub outlet: f64,
    /// From the smallest section to the outlet, m.
    pub length: f64,
}

/// A wheel with what it runs in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blower {
    pump: Pump,
    spiral: Option<Spiral>,
}

/// A blower at one flow. The pressures are over the air it stands in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlowerPoint {
    /// m³/s.
    pub flow: f64,
    /// The static pressure at the outlet, Pa.
    pub pressure: f64,
    /// With the energy of the speed through the outlet, Pa.
    pub total_pressure: f64,
    /// At the shaft, W.
    pub power: f64,
    /// By the static pressure.
    pub efficiency: f64,
}

/// A blower's curve at one rotation speed.
#[derive(Clone, Debug, PartialEq)]
pub struct BlowerCurve {
    /// By rising flow, the last one without pressure.
    pub points: Vec<BlowerPoint>,
    /// The point with the highest efficiency.
    pub best: BlowerPoint,
}

fn refuse<T>(text: impl Into<String>) -> Result<T, PumpError> {
    Err(PumpError::Value(text.into()))
}

impl Spiral {
    /// The spiral with every length times `factor` (one read in millimetres
    /// for the calculation in metres: 0.001).
    pub fn scaled(&self, factor: f64) -> Self {
        Self {
            throat: self.throat * factor * factor,
            base_diameter: self.base_diameter * factor,
            width: self.width * factor,
            outlet: self.outlet * factor * factor,
            length: self.length * factor,
        }
    }

    /// A spiral that suits a wheel when it delivers `flow` (m³/s) at `omega`
    /// (rad/s): the pump's rule for a throat, with a tongue at 1.1 and a
    /// width of 1.5 times the wheel's.
    pub fn suiting(
        impeller: Impeller,
        omega: f64,
        air: Liquid,
        flow: f64,
    ) -> Result<Self, PumpError> {
        let pump = Pump::of_impeller(impeller, omega, air, impeller.eye_diameter, 1e-3, SMOOTH);
        let throat = design_flow::suiting_throat(&pump, flow, flow)?;
        Ok(Self {
            throat,
            base_diameter: 1.1 * impeller.outlet.diameter,
            width: 1.5 * impeller.outlet.width,
            outlet: throat,
            length: (4.0 * throat / PI).sqrt(),
        })
    }
}

impl Blower {
    /// A wheel (m) turning at `omega` (rad/s) in air; `gap` (m) is the one
    /// between its inlet and the housing's.
    pub fn new(
        impeller: Impeller,
        omega: f64,
        air: Liquid,
        gap: f64,
        spiral: Option<Spiral>,
    ) -> Result<Self, PumpError> {
        air.check()?;
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !BLOWER_BLADES.contains(&impeller.blades) {
            return refuse(format!(
                "the wheel has {} blades; the calculation holds for {} to {}",
                impeller.blades,
                BLOWER_BLADES.start(),
                BLOWER_BLADES.end()
            ));
        }
        for edge in [&impeller.inlet, &impeller.outlet] {
            if !(positive(edge.diameter) && positive(edge.width) && positive(edge.thickness)) {
                return refuse("the wheel's blades have no size");
            }
            if !ANGLES.contains(&edge.angle) {
                return refuse("the wheel's blades lie flat along the circumference");
            }
            if edge.open_share(impeller.blades) < 0.2 {
                return refuse("the blades are so thick that they close the channels between them");
            }
        }
        if impeller.inlet.diameter >= 0.97 * impeller.outlet.diameter {
            return refuse("the blades are too short: they begin almost where they end");
        }
        if !positive(omega) {
            return refuse("the rotation speed must be positive");
        }
        if !positive(gap) {
            return refuse("the gap at the inlet must be positive");
        }
        if let Some(spiral) = &spiral {
            let around = spiral.base_diameter > impeller.outlet.diameter
                && spiral.width >= impeller.outlet.width;
            let sized = [spiral.throat, spiral.outlet, spiral.length]
                .into_iter()
                .all(positive);
            if !(sized && around) {
                return refuse("the spiral does not fit around the wheel");
            }
        }
        let ring = impeller.eye_diameter.min(0.98 * impeller.outlet.diameter);
        Ok(Self {
            pump: Pump::of_impeller(impeller, omega, air, ring, gap, SMOOTH),
            spiral,
        })
    }

    /// The spiral as the pump's losses take it: a short straight nozzle to
    /// the outlet.
    fn casing(&self) -> Casing {
        let outlet = &self.pump.impeller.outlet;
        match self.spiral {
            Some(spiral) => Casing {
                throat_area: spiral.throat,
                base_diameter: spiral.base_diameter,
                width: spiral.width,
                tongue_angle: 0.0,
                nozzle_length: spiral.length,
                nozzle_diameter: (4.0 * spiral.outlet / PI).sqrt(),
            },
            // Only its width counts, for the air beside the wheel.
            None => Casing::around(&self.pump.impeller, outlet.diameter * outlet.width),
        }
    }

    /// The blower at a flow.
    pub fn at_flow(&self, flow: f64) -> Result<BlowerPoint, PumpError> {
        if !(flow.is_finite() && flow > 0.0) {
            return refuse("the flow must be above 0");
        }
        let density = self.pump.liquid.density;
        let (total, power, speed) = match &self.spiral {
            Some(spiral) => {
                let found = losses::at_flow(&self.pump, &self.casing(), flow)?;
                (
                    density * GRAVITY * found.head,
                    found.shaft_power,
                    flow / spiral.outlet,
                )
            }
            None => self.without_housing(flow)?,
        };
        let pressure = total - 0.5 * density * speed * speed;
        Ok(BlowerPoint {
            flow,
            pressure,
            total_pressure: total,
            power,
            efficiency: pressure * flow / power,
        })
    }

    /// The wheel that blows into free air: the total pressure behind it, the
    /// shaft's power and the air's speed there. The whole speed is lost, the
    /// one around the axis with it.
    fn without_housing(&self, flow: f64) -> Result<(f64, f64, f64), PumpError> {
        let casing = self.casing();
        let weight = self.pump.liquid.density * GRAVITY;
        let (mut front, mut all) = (0.0, 0.0);
        for _ in 0..ROUNDS {
            let through = flow + all;
            let wheel = losses::wheel(&self.pump, through)?;
            let v = &wheel.velocities;
            let speed = v.circumferential_outlet.hypot(v.meridional_outlet);
            let head = wheel.blade_head - wheel.friction - wheel.incidence;
            let still = head - speed * speed / (2.0 * GRAVITY);
            let (next_front, next_all) = losses::leaks(&self.pump, still.max(0.0), 0.0);
            if (next_all - all).abs() <= 1e-9 * (flow + next_all) {
                let power = weight * through * wheel.blade_head
                    + losses::faces_power(&self.pump, &casing, front, all);
                return Ok((weight * head, power, speed));
            }
            front = 0.5 * (front + next_front);
            all = 0.5 * (all + next_all);
        }
        Err(PumpError::NotSettled)
    }

    /// The curve from a small flow to the one at which the pressure ends.
    pub fn curve(&self, control: &Control) -> Result<BlowerCurve, PumpError> {
        let outlet = &self.pump.impeller.outlet;
        let whole = outlet.area(self.pump.impeller.blades) * self.pump.outlet_speed();
        // The losses may eat the whole pressure: that is past the end.
        let pressure = |flow: f64| match self.at_flow(flow) {
            Ok(point) => Ok(point.pressure),
            Err(PumpError::NoHead { .. }) => Ok(f64::NEG_INFINITY),
            Err(other) => Err(other),
        };
        let mut ends = None;
        for k in (1..=STEPS).rev() {
            control.check()?;
            let place = |k: usize| MOST_FLOW * whole * k as f64 / STEPS as f64;
            if pressure(place(k))? >= 0.0 {
                ends = Some((place(k), place(k + 1)));
                break;
            }
        }
        let Some((mut low, mut high)) = ends else {
            return Err(PumpError::NoHead {
                speed: self.pump.rpm(),
            });
        };
        for _ in 0..40 {
            let middle = 0.5 * (low + high);
            if pressure(middle)? >= 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        control.report(0.3);
        let mut points = Vec::with_capacity(BLOWER_POINTS);
        for i in 0..BLOWER_POINTS {
            control.check()?;
            let part = i as f64 / (BLOWER_POINTS - 1) as f64;
            points.push(self.at_flow(low * (CURVE_FROM + (1.0 - CURVE_FROM) * part))?);
            control.report(0.3 + 0.7 * part);
        }
        let best = points
            .iter()
            .copied()
            .max_by(|a, b| a.efficiency.total_cmp(&b.efficiency))
            .unwrap_or(points[0]);
        Ok(BlowerCurve { points, best })
    }
}
