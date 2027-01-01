// SPDX-License-Identifier: MIT
//! A rotor in a duct (mitcad#8138): the pressure an axial or a ducted fan
//! gives at a flow, its curve, and the thrust with which it stands.
//!
//! The rings' sections and forces are the propeller's ([`crate::station`]).
//! The duct changes the balance: it holds the flow, so the blades cannot speed
//! the air up on its way, and what they give is a rise of the pressure and a
//! swirl. At a ring with the axial speed `ca`, the blade's own speed `U` and
//! the swirl `cu` behind it, the torque gives
//!
//! ```text
//! σ W² ct / (2 ca) = cu        W² = ca² + (U − cu/2)²
//! ```
//!
//! and the thrust the rise of the pressure `ρ σ W² cn / 2`. A swirl needs a
//! pressure rising outward, which moves the flow outward as well: the axial
//! speeds follow from the simple radial equilibrium, half of the change being
//! done at the blades (an actuator disk's rule).
//!
//! What the walls and the neighboring blades take:
//!
//! - the walls' layers narrow the duct by [`BLOCKED`];
//! - a row of blades cannot turn the flow past a diffusion factor of
//!   [`MOST_DIFFUSION`]: Lieblein, Schwenk and Broderick, "Diffusion Factor
//!   for Estimating Losses and Limiting Blade Loadings in Axial-Flow-
//!   Compressor Blade Elements" (NACA RM E53D01, 1953);
//! - the lift ends at the gap over a depth of twice the gap, and the gap's
//!   vortex adds the drag `0.29 cl^1.5 · gap / blade length` (Vavra,
//!   "Aero-Thermodynamics and Flow in Turbomachines", 1960);
//! - the walls' drag is `0.01 · blade pitch / blade length`, half of what
//!   Howell takes for the thicker layers of a compressor of many stages
//!   ("Fluid Dynamics of Axial Compressors", Proc. IMechE 153, 1945);
//! - a section's camber counts for [`CAMBER`] of thin airfoil theory's angle
//!   without lift.
//!
//! [`BLOCKED`], [`CAMBER`] and the half of the walls' drag were chosen on one
//! fan, the 24 blades of NACA Report 729. The other fans of the crate's
//! README had no part in it.

use std::f64::consts::PI;

use mitcad_airfoil::{Air, estimate::lowest_drag};
use serde::{Deserialize, Serialize};

use crate::control::{Control, PropellerError, refused};
use crate::rotor::{LOW_REYNOLDS, MOST_TIP_MACH, Rotor};
use crate::station::{Ring, delayed};

/// The share of the duct the walls' layers close.
pub const BLOCKED: f64 = 0.05;
/// The diffusion factor a row of blades does not pass.
pub const MOST_DIFFUSION: f64 = 0.6;
/// The share of thin airfoil theory's angle without lift that is left on fan
/// blades.
pub const CAMBER: f64 = 0.8;
/// The depth, in gaps, over which the lift ends at the tip.
const GAP_DEPTH: f64 = 2.0;
const GAP_DRAG: f64 = 0.29;
const WALL_DRAG: f64 = 0.01;
/// How sharply the lift bends to its highest one.
const BEND: f64 = 6.0;
/// The rings, all of one area.
const RINGS: usize = 16;
/// The rounds in which the axial speeds settle, the part of a change taken in
/// each, and the change that counts as none, by the mean speed.
const ROUNDS: usize = 40;
const TAKEN: f64 = 0.3;
const SETTLED: f64 = 2e-3;
/// The least axial speed of a ring, by the mean one: slower air would turn
/// back, which the method does not know.
const SLOWEST: f64 = 0.3;
/// The lift coefficient, by the mean speed, that a row of vanes reaches.
const VANE_LIFT: f64 = 1.0;
/// The share of the speed's energy an opening nozzle turns into pressure, and
/// the share a narrowing one loses.
const WIDENING: f64 = 0.85;
const NARROWING: f64 = 0.02;
/// The flow through a narrow gap by the one without losses.
const GAP_FLOW: f64 = 0.6;
/// The points of a curve.
pub const CURVE_POINTS: usize = 25;
/// The smallest flow of a curve, by the largest.
const CURVE_FROM: f64 = 0.1;
/// The flow, by the blade tips' speed through the whole duct, up to which the
/// end of the pressure is looked for, and its steps.
const MOST_FLOW: f64 = 1.2;
const STEPS: usize = 48;

/// A ring that joins the blades' tips.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TipRing {
    /// Its outer radius, m; the blades end at the rotor's.
    pub outer: f64,
    /// Along the axis, m.
    pub width: f64,
}

/// A row of vanes or struts in the duct.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vanes {
    pub count: usize,
    /// At the middle of the duct, m.
    pub chord: f64,
    /// By the chord.
    pub thickness: f64,
    /// Behind the rotor, where they can take the swirl out.
    pub behind: bool,
}

/// What a rotor runs in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Duct {
    /// Its inner radius at the rotor, m.
    pub radius: f64,
    pub ring: Option<TipRing>,
    pub vanes: Option<Vanes>,
    /// The loss at the inlet by the pressure of the speed at the rotor: 0.03
    /// for a rounded lip, 0.5 for a sharp edge.
    pub inlet: f64,
    /// The free area of the outlet, m².
    pub outlet: f64,
}

/// A rotor in its duct.
pub struct DuctedRotor<'a> {
    rotor: &'a Rotor,
    duct: Duct,
}

/// A fan at one flow. The pressures are over the air the fan stands in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FanPoint {
    /// m³/s.
    pub flow: f64,
    /// The static pressure at the outlet, Pa.
    pub pressure: f64,
    /// With the energy of the speed through the outlet, Pa.
    pub total_pressure: f64,
    /// N·m.
    pub torque: f64,
    /// At the shaft, W.
    pub power: f64,
    /// By the static pressure.
    pub efficiency: f64,
    /// The share of the blades' length that is stalled.
    pub stalled: f64,
}

/// What the blades do at one flow, before the duct's own losses.
#[derive(Clone, Debug, PartialEq)]
pub struct RotorFlow {
    /// The static pressure over the rotor, Pa.
    pub rise: f64,
    /// The energy of the swirl behind it, Pa.
    pub swirl: f64,
    pub torque: f64,
    pub stalled: f64,
    /// The share of the blades' length below
    /// [`LOW_REYNOLDS`].
    pub slow: f64,
}

/// A fan's curve at one rotation speed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FanCurve {
    /// By rising flow, the last one without pressure.
    pub points: Vec<FanPoint>,
    /// The point with the highest efficiency.
    pub best: FanPoint,
}

/// A fan that blows into free air with nothing before it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Standing {
    /// N.
    pub thrust: f64,
    /// m³/s.
    pub flow: f64,
    /// Through the outlet, m/s.
    pub speed: f64,
    pub torque: f64,
    pub power: f64,
    /// The least power for this thrust through the outlet by the shaft's.
    pub figure_of_merit: f64,
    pub stalled: f64,
}

/// The swirl at which a row reaches [`MOST_DIFFUSION`].
fn most_swirl(axial: f64, turning: f64, solidity: f64) -> f64 {
    let whole = axial.hypot(turning);
    let factor =
        |swirl: f64| 1.0 - axial.hypot(turning - swirl) / whole + swirl / (2.0 * solidity * whole);
    let (mut low, mut high) = (0.0, 2.0 * turning);
    for _ in 0..30 {
        let middle = 0.5 * (low + high);
        if factor(middle) < MOST_DIFFUSION {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// The friction of a turbulent layer from the edge on (Prandtl and
/// Schlichting).
fn friction(reynolds: f64) -> f64 {
    0.455 / reynolds.max(1e4).log10().powf(2.58)
}

/// A blade at a ring.
#[derive(Clone, Copy)]
struct Blade {
    radius: f64,
    chord: f64,
    twist: f64,
    zero_lift: f64,
    solidity: f64,
    /// The share of the lift the tip gap leaves.
    left: f64,
}

/// A ring's balance at a swirl.
#[derive(Clone, Copy, Default)]
struct RingFlow {
    swirl: f64,
    /// The rise of the pressure by the density.
    rise: f64,
    stalled: bool,
    slow: bool,
}

impl<'a> DuctedRotor<'a> {
    pub fn new(rotor: &'a Rotor, duct: Duct) -> Result<Self, PropellerError> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let outside = duct.ring.map_or(rotor.radius(), |ring| ring.outer);
        if !(duct.radius.is_finite() && duct.radius > outside && outside >= rotor.radius()) {
            return refused("the duct must be wider than the rotor in it");
        }
        if duct.radius - outside > 0.2 * (rotor.radius() - rotor.hub_radius()) {
            return refused(
                "the gap between the rotor and the duct is over a fifth of the blades' length: that is no duct around the rotor",
            );
        }
        if !(positive(duct.outlet) && duct.inlet.is_finite() && duct.inlet >= 0.0) {
            return refused("the fan's outlet has no area");
        }
        if duct.ring.is_some_and(|ring| !positive(ring.width)) {
            return refused("the ring at the blades' tips has no width");
        }
        if duct
            .vanes
            .is_some_and(|v| v.count == 0 || !positive(v.chord) || !positive(v.thickness))
        {
            return refused("the vanes in the duct have no size");
        }
        Ok(Self { rotor, duct })
    }

    pub fn duct(&self) -> &Duct {
        &self.duct
    }

    /// The gap at the tips or round the ring, m.
    pub fn gap(&self) -> f64 {
        self.duct.radius - self.duct.ring.map_or(self.rotor.radius(), |r| r.outer)
    }

    /// The duct's free area at the rotor, m².
    pub fn area(&self) -> f64 {
        let around = if self.duct.ring.is_some() {
            self.rotor.radius()
        } else {
            self.duct.radius
        };
        PI * (around.powi(2) - self.rotor.hub_radius().powi(2))
    }

    fn check(&self, rotation: f64, air: &Air) -> Result<(), PropellerError> {
        if !(rotation.is_finite() && rotation > 0.0) {
            return refused("the rotation speed must be above 0");
        }
        let mach = rotation * self.rotor.radius() / air.sound;
        if mach > MOST_TIP_MACH {
            return refused(format!(
                "the blade tips move at {mach:.2} times the speed of sound; the method holds up to {MOST_TIP_MACH}: lower the rotation speed"
            ));
        }
        Ok(())
    }

    fn blades(&self) -> Vec<Blade> {
        let (hub, tip) = (self.rotor.hub_radius(), self.rotor.radius());
        let edge =
            |i: usize| (hub * hub + (tip * tip - hub * hub) * i as f64 / RINGS as f64).sqrt();
        // A ring closes the tips: no lift is lost there.
        let depth = if self.duct.ring.is_some() {
            0.0
        } else {
            GAP_DEPTH * self.gap()
        };
        (0..RINGS)
            .map(|i| {
                let (from, to) = (edge(i), edge(i + 1));
                let radius = (0.5 * (from * from + to * to)).sqrt();
                let (chord, twist, zero_lift) = self.rotor.blade_at(radius);
                let lost = if depth > 0.0 {
                    depth * ((-(tip - to) / depth).exp() - (-(tip - from) / depth).exp())
                        / (to - from)
                } else {
                    0.0
                };
                Blade {
                    radius,
                    chord,
                    twist,
                    zero_lift,
                    solidity: self.rotor.blades() as f64 * chord / (2.0 * PI * radius),
                    left: 1.0 - lost,
                }
            })
            .collect()
    }

    /// The flow at a ring through which the air goes at `axial`.
    fn ring(&self, blade: &Blade, axial: f64, rotation: f64, air: &Air) -> Option<RingFlow> {
        let Blade {
            radius,
            chord,
            solidity,
            ..
        } = *blade;
        let (hub, tip) = (self.rotor.hub_radius(), self.rotor.radius());
        let turning = rotation * radius;
        let ring = Ring {
            speed: axial,
            rotation,
            radius,
            hub_radius: hub,
            tip_radius: tip,
            blades: self.rotor.blades(),
            chord,
            twist: blade.twist,
            hub_loss: false,
        };
        let reynolds = air.reynolds(ring.undisturbed(), chord);
        let mach = ring.undisturbed() / air.sound;
        let most = most_swirl(axial, turning, solidity);
        let most_lift = 2.0 * most / (solidity * axial.hypot(turning - 0.5 * most).max(1e-9));
        let length = tip - hub;
        let gap = if self.duct.ring.is_some() {
            0.0
        } else {
            self.gap()
        };
        let walls = WALL_DRAG * 2.0 * PI * radius / (self.rotor.blades() as f64 * length);
        // The torque's balance: above 0 while the swirl is too small.
        let at = |swirl: f64| {
            let along = turning - 0.5 * swirl;
            let square = axial * axial + along * along;
            let inflow = axial.atan2(along);
            let attack = blade.twist - inflow + (1.0 - CAMBER) * blade.zero_lift;
            let read = delayed(
                &ring,
                attack,
                self.rotor.read(radius, attack, reynolds, mach),
            );
            let mut lift = read.cl;
            if lift > 0.0 {
                lift = (lift.powf(-BEND) + most_lift.powf(-BEND)).powf(-1.0 / BEND);
            }
            lift *= blade.left;
            let drag = read.cd + walls + GAP_DRAG * lift.abs().powf(1.5) * gap / length;
            let (s, c) = inflow.sin_cos();
            let balance = solidity * square * (lift * s + drag * c) / (2.0 * axial) - swirl;
            let rise = 0.5 * solidity * square * (lift * c - drag * s);
            (balance, rise, read.stalled)
        };
        const LOOKED: usize = 40;
        let place = |k: usize| turning * (-1.0 + 3.0 * k as f64 / LOOKED as f64);
        let mut before = at(place(0)).0;
        let mut found = None;
        for k in 1..=LOOKED {
            let now = at(place(k)).0;
            if before > 0.0 && now <= 0.0 {
                found = Some((place(k - 1), place(k)));
                break;
            }
            before = now;
        }
        let (mut low, mut high) = found?;
        for _ in 0..24 {
            let middle = 0.5 * (low + high);
            if at(middle).0 > 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        let swirl = 0.5 * (low + high);
        let (_, rise, stalled) = at(swirl);
        Some(RingFlow {
            swirl,
            rise,
            stalled,
            slow: reynolds < LOW_REYNOLDS,
        })
    }

    /// The axial speeds at the rings that the swirl behind them asks for.
    fn axial(&self, blades: &[Blade], rings: &[RingFlow], mean: f64) -> Vec<f64> {
        let whole = |r: &RingFlow| r.rise + 0.5 * r.swirl * r.swirl;
        let mut energy = vec![0.0; blades.len()];
        for i in 1..blades.len() {
            let (a, b) = (i - 1, i);
            let radius = 0.5 * (blades[a].radius + blades[b].radius);
            let swirl = 0.5 * (rings[a].swirl + rings[b].swirl);
            let turned = blades[b].radius * rings[b].swirl - blades[a].radius * rings[a].swirl;
            energy[b] = energy[a] + whole(&rings[b]) - whole(&rings[a]) - swirl / radius * turned;
        }
        let least = energy.iter().copied().fold(f64::INFINITY, f64::min);
        let most = energy.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let speeds = |add: f64| -> Vec<f64> {
            energy
                .iter()
                .map(|e| (2.0 * (e + add)).max(0.0).sqrt())
                .collect()
        };
        let (mut low, mut high) = (-least, -least + 4.0 * mean * mean + most - least);
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if speeds(middle).iter().sum::<f64>() < mean * blades.len() as f64 {
                low = middle;
            } else {
                high = middle;
            }
        }
        speeds(0.5 * (low + high))
            .iter()
            .map(|behind| (0.5 * (mean + behind)).max(SLOWEST * mean))
            .collect()
    }

    /// What the blades do when `flow` goes through the duct at the rotor.
    pub fn rotor_at(
        &self,
        flow: f64,
        rotation: f64,
        air: &Air,
        control: &Control,
    ) -> Result<RotorFlow, PropellerError> {
        self.check(rotation, air)?;
        if !(flow.is_finite() && flow > 0.0) {
            return refused("the flow must be above 0");
        }
        let mean = flow / (self.area() * (1.0 - BLOCKED));
        let blades = self.blades();
        let mut axial = vec![mean; RINGS];
        let mut rings = Vec::new();
        for _ in 0..ROUNDS {
            control.check()?;
            rings = blades
                .iter()
                .zip(&axial)
                .map(|(blade, &speed)| {
                    self.ring(blade, speed, rotation, air).ok_or_else(|| {
                        PropellerError::Refused(format!(
                            "{:.1} mm from the axis no flow can be found",
                            1000.0 * blade.radius
                        ))
                    })
                })
                .collect::<Result<Vec<RingFlow>, _>>()?;
            let asked = self.axial(&blades, &rings, mean);
            let change = asked
                .iter()
                .zip(&axial)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            for (speed, asked) in axial.iter_mut().zip(&asked) {
                *speed += TAKEN * (asked - *speed);
            }
            if change < SETTLED * mean {
                break;
            }
        }
        let count = RINGS as f64;
        let through: f64 = axial.iter().sum();
        let share = |told: fn(&RingFlow) -> bool| {
            rings.iter().filter(|ring| told(ring)).count() as f64 / count
        };
        let turned: f64 = (0..RINGS)
            .map(|i| axial[i] * rings[i].swirl * blades[i].radius)
            .sum();
        let swirled: f64 = (0..RINGS)
            .map(|i| axial[i] * 0.5 * rings[i].swirl.powi(2))
            .sum();
        Ok(RotorFlow {
            rise: air.density * rings.iter().map(|ring| ring.rise).sum::<f64>() / count,
            swirl: air.density * swirled / through,
            torque: air.density * flow * turned / through
                + self
                    .duct
                    .ring
                    .map_or(0.0, |ring| ring_torque(ring, rotation, air)),
            stalled: share(|ring| ring.stalled),
            slow: share(|ring| ring.slow),
        })
    }

    /// The total pressure the vanes lose and the part of the swirl's energy
    /// that is still there behind them, both in Pa.
    fn behind(&self, speed: f64, swirl: f64, air: &Air) -> (f64, f64) {
        let Some(vanes) = self.duct.vanes else {
            return (0.0, swirl);
        };
        let radius = (0.5 * (self.duct.radius.powi(2) + self.rotor.hub_radius().powi(2))).sqrt();
        let solidity = vanes.count as f64 * vanes.chord / (2.0 * PI * radius);
        let turning = if vanes.behind {
            (2.0 * swirl / air.density).sqrt()
        } else {
            0.0
        };
        // Half of the swirl is left on the mean along the vanes.
        let mean = speed.hypot(0.5 * turning);
        let taken = if vanes.behind {
            (0.5 * solidity * VANE_LIFT * mean).min(turning)
        } else {
            0.0
        };
        let drag = lowest_drag(
            air.reynolds(mean, vanes.chord).max(1e4),
            vanes.thickness.min(1.0),
            0.0,
        );
        let lost = 0.5 * air.density * solidity * drag * mean.powi(3) / speed;
        let left = 0.5 * air.density * (turning - taken).powi(2);
        (lost, if vanes.behind { left } else { swirl })
    }

    /// The flow that runs back round the ring at the tips, m³/s.
    fn leak(&self, rise: f64, air: &Air) -> f64 {
        match self.duct.ring {
            Some(ring) if rise > 0.0 => {
                GAP_FLOW
                    * PI
                    * (ring.outer + self.duct.radius)
                    * self.gap()
                    * (2.0 * rise / air.density).sqrt()
            }
            _ => 0.0,
        }
    }

    /// The rotor when the fan delivers `flow`: with a ring at the tips more
    /// goes through it.
    fn delivering(
        &self,
        flow: f64,
        rotation: f64,
        air: &Air,
        control: &Control,
    ) -> Result<RotorFlow, PropellerError> {
        let mut found = self.rotor_at(flow, rotation, air, control)?;
        if self.duct.ring.is_some() {
            let mut leaking = 0.0;
            for _ in 0..12 {
                let next = 0.5 * (leaking + self.leak(found.rise, air));
                let settled = (next - leaking).abs() < 1e-3 * flow;
                leaking = next;
                found = self.rotor_at(flow + leaking, rotation, air, control)?;
                if settled {
                    break;
                }
            }
        }
        Ok(found)
    }

    /// The fan at a flow.
    pub fn at_flow(
        &self,
        flow: f64,
        rotation: f64,
        air: &Air,
        control: &Control,
    ) -> Result<FanPoint, PropellerError> {
        let rotor = self.delivering(flow, rotation, air, control)?;
        let speed = flow / self.area();
        let energy = |speed: f64| 0.5 * air.density * speed * speed;
        let (lost, left) = self.behind(speed, rotor.swirl, air);
        let (here, out) = (energy(speed), energy(flow / self.duct.outlet));
        let nozzle = if out < here {
            (1.0 - WIDENING) * (here - out)
        } else {
            NARROWING * (out - here)
        };
        // The swirl left behind the vanes is no pressure and leaves as heat.
        let total = rotor.rise + rotor.swirl - left - lost - nozzle - self.duct.inlet * here;
        let pressure = total - out;
        let power = rotor.torque * rotation;
        Ok(FanPoint {
            flow,
            pressure,
            total_pressure: total,
            torque: rotor.torque,
            power,
            efficiency: if power > 0.0 {
                pressure * flow / power
            } else {
                0.0
            },
            stalled: rotor.stalled,
        })
    }

    /// The largest flow at which `value`, which falls with the flow, is not
    /// below 0, and the fan there.
    fn end(
        &self,
        rotation: f64,
        air: &Air,
        control: &Control,
        value: &dyn Fn(&FanPoint) -> f64,
    ) -> Result<FanPoint, PropellerError> {
        let whole = rotation * self.rotor.radius() * self.area();
        let mut high = None;
        let mut low = None;
        for k in (1..=STEPS).rev() {
            let flow = MOST_FLOW * whole * k as f64 / STEPS as f64;
            // Where the air is much faster than the blades no flow is found.
            match self.at_flow(flow, rotation, air, control) {
                Ok(point) if value(&point) >= 0.0 => {
                    low = Some(flow);
                    break;
                }
                Ok(_) => high = Some(flow),
                Err(PropellerError::Cancelled) => return Err(PropellerError::Cancelled),
                Err(PropellerError::Refused(_)) => {}
            }
        }
        let (Some(mut low), Some(mut high)) = (low, high) else {
            return refused("the fan gives no pressure at this rotation speed");
        };
        for _ in 0..24 {
            let middle = 0.5 * (low + high);
            if value(&self.at_flow(middle, rotation, air, control)?) >= 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        self.at_flow(low, rotation, air, control)
    }

    /// The curve from a small flow to the one at which the pressure ends.
    pub fn curve(
        &self,
        rotation: f64,
        air: &Air,
        control: &Control,
    ) -> Result<FanCurve, PropellerError> {
        self.check(rotation, air)?;
        let last = self.end(rotation, air, control, &|point| point.pressure)?;
        control.report(0.3);
        let mut points = Vec::with_capacity(CURVE_POINTS);
        for i in 0..CURVE_POINTS - 1 {
            let part = i as f64 / (CURVE_POINTS - 1) as f64;
            let flow = last.flow * (CURVE_FROM + (1.0 - CURVE_FROM) * part);
            points.push(self.at_flow(flow, rotation, air, control)?);
            control.report(0.3 + 0.7 * part);
        }
        points.push(last);
        let best = points
            .iter()
            .copied()
            .max_by(|a, b| a.efficiency.total_cmp(&b.efficiency))
            .unwrap_or(last);
        Ok(FanCurve { points, best })
    }

    /// The fan standing in free air: the flow at which the pressure at the
    /// outlet is the air's own, and the thrust of its jet.
    pub fn standing(
        &self,
        rotation: f64,
        air: &Air,
        control: &Control,
    ) -> Result<Standing, PropellerError> {
        self.check(rotation, air)?;
        let point = self.end(rotation, air, control, &|point| point.pressure)?;
        let speed = point.flow / self.duct.outlet;
        let thrust = air.density * point.flow * speed;
        Ok(Standing {
            thrust,
            flow: point.flow,
            speed,
            torque: point.torque,
            power: point.power,
            // The jet's own energy is all that this thrust needs.
            figure_of_merit: 0.5 * thrust * speed / point.power,
            stalled: point.stalled,
        })
    }
}

/// The torque of the friction outside a ring at the tips.
fn ring_torque(ring: TipRing, rotation: f64, air: &Air) -> f64 {
    let speed = rotation * ring.outer;
    let area = 2.0 * PI * ring.outer * ring.width;
    let around = 2.0 * PI * ring.outer;
    0.5 * air.density * speed * speed * area * friction(air.reynolds(speed, around)) * ring.outer
}
