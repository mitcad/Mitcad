// SPDX-License-Identifier: MIT
//! The balance of head and power at one flow: what the blades give the
//! liquid, what is lost on the way, what leaks and what the impeller's
//! outer faces take (Zhang and Li, Physics of Fluids 35, 2023, 077104,
//! appendix; called ZL below).

use std::f64::consts::PI;

use crate::GRAVITY;
use crate::disk::{self, Side};
use crate::error::PumpError;
use crate::friction;
use crate::impeller::BladeEdge;
use crate::leakage;
use crate::pump::{Casing, Pump, Ring};
use crate::slip;

/// The rounds in which the leakage and the head must settle; each halves
/// the difference.
pub(crate) const ROUNDS: usize = 200;

/// The liquid's velocities at the blades, m/s, and the angles at which it
/// meets and leaves them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Velocities {
    /// The blades' inlet edge's speed, the liquid's speed through the inlet
    /// and its speed relative to the blades.
    pub blade_inlet: f64,
    pub meridional_inlet: f64,
    pub relative_inlet: f64,
    /// The angle at which the liquid meets the blades, from the
    /// circumference, rad.
    pub flow_angle_inlet: f64,
    /// The blades' outlet edge's speed, the liquid's through the outlet,
    /// around the axis and relative to the blades.
    pub blade_outlet: f64,
    pub meridional_outlet: f64,
    pub circumferential_outlet: f64,
    pub relative_outlet: f64,
    /// The angle at which the liquid leaves the impeller, seen from the
    /// casing, from the circumference, rad.
    pub flow_angle_outlet: f64,
}

/// Where the head and the power go at one flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balance {
    /// The flow the pump delivers, what leaks back inside it, and the part
    /// of that through the front ring.
    pub flow: f64,
    pub leakage: f64,
    pub front_leakage: f64,
    /// The head the blades give, and the one the pump delivers.
    pub blade_head: f64,
    pub head: f64,
    /// The head the blades do not give because the liquid leaves them in
    /// the widening channels: taken off `blade_head` and in `slip_factor`
    /// already.
    pub kept_back: f64,
    /// The heads lost: friction in the impeller, incidence at its inlet,
    /// mixing behind it, friction in the volute, the nozzle.
    pub friction: f64,
    pub incidence: f64,
    pub mixing: f64,
    pub volute: f64,
    pub nozzle: f64,
    /// The power of the impeller's outer faces, seals and bearings, and
    /// the shaft's.
    pub disk_power: f64,
    pub shaft_power: f64,
    /// ρ g Q H over the shaft's power.
    pub efficiency: f64,
    pub slip_factor: f64,
    pub velocities: Velocities,
}

impl Balance {
    /// The head lost in the impeller.
    pub fn impeller_loss(&self) -> f64 {
        self.friction + self.incidence
    }

    /// The head lost behind the impeller.
    pub fn casing_loss(&self) -> f64 {
        self.mixing + self.volute + self.nozzle
    }
}

/// The velocities when `through` passes the impeller with the slip factor
/// `sigma` (ZL A1, A6). The liquid enters without turning.
pub fn velocities(pump: &Pump, through: f64, sigma: f64) -> Velocities {
    let impeller = &pump.impeller;
    let blade_inlet = pump.omega * impeller.inlet.diameter / 2.0;
    let blade_outlet = pump.outlet_speed();
    let meridional_inlet = through / impeller.inlet.area(impeller.blades);
    let meridional_outlet = through / impeller.outlet.area(impeller.blades);
    let circumferential_outlet =
        sigma * blade_outlet - meridional_outlet / impeller.outlet.angle.tan();
    Velocities {
        blade_inlet,
        meridional_inlet,
        relative_inlet: blade_inlet.hypot(meridional_inlet),
        flow_angle_inlet: meridional_inlet.atan2(blade_inlet),
        blade_outlet,
        meridional_outlet,
        circumferential_outlet,
        relative_outlet: (blade_outlet - circumferential_outlet).hypot(meridional_outlet),
        flow_angle_outlet: meridional_outlet.atan2(circumferential_outlet),
    }
}

fn speed_head(speed: f64) -> f64 {
    speed * speed / (2.0 * GRAVITY)
}

/// The hydraulic diameter of a channel's section at an edge: four times
/// its area over its outline (ZL A7; their shorter A8 lacks a factor π).
fn channel(edge: &BladeEdge, blades: u32) -> f64 {
    let around = PI * edge.diameter;
    2.0 * around * edge.width / (f64::from(blades) * edge.width + around)
}

/// The hydraulic diameter of the impeller's channels and the Reynolds
/// number in them.
fn in_channels(pump: &Pump, v: &Velocities) -> (f64, f64) {
    let impeller = &pump.impeller;
    let hydraulic = 0.5
        * (channel(&impeller.inlet, impeller.blades) + channel(&impeller.outlet, impeller.blades));
    let mean = 0.5 * (v.relative_inlet + v.relative_outlet);
    (hydraulic, mean * hydraulic / pump.liquid.viscosity)
}

/// The friction head lost in the impeller (ZL A4, A6). The blade's length
/// is the impeller's own; ZL's A5 is their pump's.
fn impeller_friction(pump: &Pump, v: &Velocities) -> f64 {
    let (hydraulic, reynolds) = in_channels(pump, v);
    let lambda = friction::pipe(reynolds, pump.roughness / hydraulic);
    let mean = 0.5 * (v.relative_inlet + v.relative_outlet);
    lambda * pump.impeller.length() / hydraulic * speed_head(mean)
}

/// The head that the widening channels keep from the liquid when `through`
/// passes the impeller, and the slip factor with it.
///
/// Its size is ZL's diffusion loss (A9, A10). ZL take it as head given and
/// lost again. Measured pumps say that it is not given at all: the liquid
/// leaves the blades and turns less, as with more slip. The head is the
/// same either way, the shaft's power is not (the crate's README, "What the
/// measured pumps changed").
pub fn slip(pump: &Pump, through: f64) -> (f64, f64) {
    let impeller = &pump.impeller;
    let sigma = slip::wiesner(impeller);
    let v = velocities(pump, through, sigma);
    let (_, reynolds) = in_channels(pump, &v);
    let widening = PI * (impeller.outlet.diameter - impeller.inlet.diameter)
        / (2.0 * f64::from(impeller.blades) * impeller.length());
    let opening = 2.0 * widening.atan().to_degrees();
    let kept = friction::diffuser(opening, reynolds) * speed_head(v.relative_inlet);
    (kept, sigma - GRAVITY * kept / v.blade_outlet.powi(2))
}

/// The mean speed around the volute (ZL A14).
pub(crate) fn volute_speed(casing: &Casing, flow: f64) -> f64 {
    flow * (1.0 - casing.tongue_angle / (2.0 * PI)) / casing.throat_area
}

/// The mixing, volute and nozzle heads lost (ZL A11 to A21).
fn in_casing(pump: &Pump, casing: &Casing, flow: f64, v: &Velocities) -> (f64, f64, f64) {
    let viscosity = pump.liquid.viscosity;
    let speed = volute_speed(casing, flow);
    let outlet = &pump.impeller.outlet;
    let mixing = speed_head((1.0 - outlet.width / casing.width) * v.meridional_outlet)
        + speed_head(v.circumferential_outlet - speed);
    let start = 0.5 * (casing.base_diameter - outlet.diameter) * casing.width;
    let section = 0.5 * (start + casing.throat_area);
    let hydraulic = 4.0 * section / (casing.width + 2.0 * section / casing.width);
    let length = PI * casing.base_diameter - casing.base_diameter * casing.tongue_angle / 2.0;
    let lambda = friction::pipe(speed * hydraulic / viscosity, pump.roughness / hydraulic);
    let volute = lambda * length / hydraulic * speed_head(speed);
    let throat = casing.throat_diameter();
    let mean = 0.5 * (throat + casing.nozzle_diameter);
    let nozzle_speed = 4.0 * flow / (PI * mean * mean);
    let reynolds = nozzle_speed * mean / viscosity;
    let widening = (casing.nozzle_diameter - throat) / (2.0 * casing.nozzle_length);
    let opening = 2.0 * widening.atan().to_degrees();
    let nozzle_friction =
        friction::pipe(reynolds, pump.roughness / mean) * casing.nozzle_length / mean;
    let nozzle = nozzle_friction * speed_head(nozzle_speed)
        + friction::diffuser(opening, reynolds) * speed_head(speed);
    (mixing, volute, nozzle)
}

/// The head that drives the leakage through a ring: the pump's less the
/// volute's speed and less what the liquid turning beside the impeller
/// holds back (ZL A28 to A31).
fn ring_head(pump: &Pump, ring: &Ring, head: f64, volute_speed: f64) -> f64 {
    let outer = pump.impeller.outlet.diameter / 2.0;
    let reynolds = pump.omega * outer * outer / pump.liquid.viscosity;
    let casing_wall = friction::wall(reynolds, pump.roughness / outer);
    let impeller_wall = friction::wall(reynolds, pump.outer_roughness / outer);
    let turning = pump.omega / (1.0 + (casing_wall / impeller_wall).sqrt());
    let inner = ring.diameter / 2.0;
    let held = turning * turning * (outer * outer - inner * inner) / (2.0 * GRAVITY);
    head - speed_head(volute_speed) - held
}

/// The leakage through the front ring and through both, at a head.
pub(crate) fn leaks(pump: &Pump, head: f64, volute_speed: f64) -> (f64, f64) {
    let through = |ring: &Ring| {
        leakage::through(
            ring,
            ring_head(pump, ring, head, volute_speed),
            pump.omega,
            pump.liquid.viscosity,
        )
    };
    let front = through(&pump.front_ring);
    (front, front + pump.rear_ring.as_ref().map_or(0.0, through))
}

/// The power of both outer faces (ZL A36 to A42).
pub(crate) fn faces_power(pump: &Pump, casing: &Casing, front: f64, all: f64) -> f64 {
    let outer = pump.impeller.outlet.diameter / 2.0;
    let face = |inner: f64, leakage: f64| {
        let side = Side {
            outer,
            inner,
            gap: pump.side_gap,
            volute_width: casing.width,
            roughness: pump.outer_roughness,
            leakage,
        };
        disk::power(&side, pump.omega, &pump.liquid)
    };
    // Without a ring behind it the rear face reaches the shaft; the power
    // near the axis is next to nothing.
    let rear = pump.rear_ring.map_or(0.2 * outer, |r| r.diameter / 2.0);
    face(pump.front_ring.diameter / 2.0, front) + face(rear, all - front)
}

/// What the wheel does when `through` passes it: the velocities with the slip,
/// the head its blades give and the two lost in it.
pub(crate) struct Wheel {
    pub kept_back: f64,
    pub slip_factor: f64,
    pub velocities: Velocities,
    pub blade_head: f64,
    pub friction: f64,
    pub incidence: f64,
}

/// See [`Wheel`]; no head when the blades give none.
pub(crate) fn wheel(pump: &Pump, through: f64) -> Result<Wheel, PumpError> {
    let (kept_back, slip_factor) = slip(pump, through);
    let v = velocities(pump, through, slip_factor);
    let blade_head = v.blade_outlet * v.circumferential_outlet / GRAVITY;
    if blade_head.is_nan() || blade_head <= 0.0 {
        return Err(PumpError::NoHead { speed: pump.rpm() });
    }
    let friction = impeller_friction(pump, &v);
    // The shock loss of the pump texts: the difference between the blades'
    // speed and the one at which the liquid would meet them straight, along
    // the circumference. Galvas (NASA TN D-7487, 1973, eq. B43 and B44) loses
    // only its part across the blade, sin² β of this; at the best flow that is
    // under 0.4 % of the head.
    let incidence =
        speed_head(v.blade_inlet - v.meridional_inlet / pump.impeller.inlet.angle.tan());
    Ok(Wheel {
        kept_back,
        slip_factor,
        velocities: v,
        blade_head,
        friction,
        incidence,
    })
}

/// The balance when the pump delivers `flow`. The leakage and the head
/// depend on each other: repeated until they settle.
pub fn at_flow(pump: &Pump, casing: &Casing, flow: f64) -> Result<Balance, PumpError> {
    let no_head = || PumpError::NoHead { speed: pump.rpm() };
    let (mut front, mut all) = (0.0, 0.0);
    for _ in 0..ROUNDS {
        let through = flow + all;
        let Wheel {
            kept_back,
            slip_factor: sigma,
            velocities: v,
            blade_head,
            friction,
            incidence,
        } = wheel(pump, through)?;
        let (mixing, volute, nozzle) = in_casing(pump, casing, flow, &v);
        let head = blade_head - friction - incidence - mixing - volute - nozzle;
        if head.is_nan() || head <= 0.0 {
            return Err(no_head());
        }
        let (next_front, next_all) = leaks(pump, head, volute_speed(casing, flow));
        if (next_all - all).abs() <= 1e-12 * (flow + next_all) {
            let disk_power = faces_power(pump, casing, front, all);
            let weight = pump.liquid.density * GRAVITY;
            let shaft_power = weight * through * blade_head + disk_power;
            return Ok(Balance {
                flow,
                leakage: all,
                front_leakage: front,
                blade_head,
                head,
                kept_back,
                friction,
                incidence,
                mixing,
                volute,
                nozzle,
                disk_power,
                shaft_power,
                efficiency: weight * flow * head / shaft_power,
                slip_factor: sigma,
                velocities: v,
            });
        }
        // Halfway: more leakage lowers the head that drives it.
        front = 0.5 * (front + next_front);
        all = 0.5 * (all + next_all);
    }
    Err(PumpError::NotSettled)
}
