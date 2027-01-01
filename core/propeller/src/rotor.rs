// SPDX-License-Identifier: MIT
//! The whole propeller at one speed and rotation: the rings added up to
//! thrust, torque and power, and the load along a blade.
//!
//! The coefficients are the usual ones of propellers, with the revolutions
//! per second `n` and the diameter `D`: `CT = T/(ρ n² D⁴)`,
//! `CP = P/(ρ n³ D⁵)`, `J = V/(n D)`.

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_airfoil::{Air, Polar, Reading};
use serde::{Deserialize, Serialize};

use crate::control::{Control, PropellerError, refused};
use crate::station::Ring;

/// The rings a blade is divided into, closer together at both ends.
const RINGS: usize = 50;
/// The Mach number of the blade tips past which the section data no longer
/// holds.
pub const MOST_TIP_MACH: f64 = 0.7;
/// The Reynolds number below which even a rough estimate has no ground.
pub const LOW_REYNOLDS: f64 = 20_000.0;

/// A place along the blade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    /// From the axis, m.
    pub radius: f64,
    /// m.
    pub chord: f64,
    /// The chord's angle to the plane of rotation, rad.
    pub twist: f64,
    /// Which of the rotor's section data it has.
    pub section: usize,
}

/// A propeller: its blades' shape from the hub to the tip.
#[derive(Clone, Debug, PartialEq)]
pub struct Rotor {
    blades: usize,
    radius: f64,
    hub_radius: f64,
    stations: Vec<Station>,
    sections: Vec<Polar>,
    hub_loss: bool,
    /// Its sections are read upside down ([`Rotor::mirrored`]).
    mirrored: bool,
}

/// What the propeller is asked at.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Operation {
    /// Flight speed along the axis, m/s.
    pub speed: f64,
    /// rad/s.
    pub rotation: f64,
    pub air: Air,
}

/// The load of one blade over a ring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RingLoad {
    /// The ring's inner and outer radius, m.
    pub from: f64,
    pub to: f64,
    /// Along the axis, N/m of one blade's length, positive with the thrust.
    pub axial: f64,
    /// Against the rotation, N/m.
    pub tangential: f64,
    /// About the quarter chord, leading edge toward the thrust, N·m/m.
    pub moment: f64,
    /// The angle of attack, rad.
    pub attack: f64,
    pub reynolds: f64,
    pub stalled: bool,
    pub outside: bool,
}

impl RingLoad {
    /// The ring's middle radius.
    pub fn radius(&self) -> f64 {
        0.5 * (self.from + self.to)
    }

    /// Its length along the blade.
    pub fn length(&self) -> f64 {
        self.to - self.from
    }
}

/// A propeller's performance at one operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Performance {
    pub operation: Operation,
    /// N.
    pub thrust: f64,
    /// N·m.
    pub torque: f64,
    /// Shaft power, W.
    pub power: f64,
    pub ct: f64,
    pub cp: f64,
    pub advance_ratio: f64,
    /// The share of the shaft power that moves the aircraft; none standing
    /// still and without thrust.
    pub efficiency: Option<f64>,
    /// Standing still: the least power for the thrust by the shaft power.
    pub figure_of_merit: Option<f64>,
    pub tip_mach: f64,
    /// At 75 % of the radius.
    pub reynolds: f64,
    /// The share of the blade's length that is stalled.
    pub stalled: f64,
    /// The share of the blade's length below [`LOW_REYNOLDS`].
    pub slow: f64,
    /// The share of the blade's length that brakes beyond the plain momentum
    /// balance, where Buhl's relation stands in for it.
    pub outside: f64,
    /// Whether the section data is trusted at 75 % of the radius.
    pub trusted: bool,
    pub rings: Vec<RingLoad>,
}

/// The angle by which the flow has left a section wholly, and the least way
/// to it from the stall.
const SEPARATED: (f64, f64) = (20.0 * PI / 180.0, 5.0 * PI / 180.0);

/// The reading of a section in the wind past its stall, between `stall`'s
/// angles and a right one.
///
/// The curves past stall ([`mitcad_airfoil::polar`]) start from the stall
/// point and keep what the nose sucks the section ahead there, which is the
/// whole drive of a turbine's blade and most of its error: a section whose
/// flow has come off has a force square to its chord, as a flat plate has.
/// Measured on the S809 of the 10 m rotor in `tests/propeller/turbines.rs`,
/// the force along the chord is gone between 16° and 20° (NREL/TP-500-29955,
/// table A-3). So it fades here from the stall to there, and the force square
/// to the chord stays. A propeller's readings are left as they were compared
/// with its own measurements.
fn without_suction(read: Reading, attack: f64, stall: (f64, f64)) -> Reading {
    let attack = attack - 2.0 * PI * (attack / (2.0 * PI)).round();
    let side = attack.signum();
    let from = if side > 0.0 { stall.1 } else { -stall.0 };
    let angle = attack.abs();
    if angle <= from || angle >= FRAC_PI_2 {
        return read;
    }
    let (s, c) = angle.sin_cos();
    let lift = side * read.cl;
    let across = lift * c + read.cd * s;
    let mut ahead = lift * s - read.cd * c;
    if ahead > 0.0 {
        let to = SEPARATED.0.max(from + SEPARATED.1);
        ahead *= ((to - angle) / (to - from)).max(0.0);
    }
    Reading {
        cl: side * (across * c + ahead * s),
        cd: across * s - ahead * c,
        ..read
    }
}

/// What the rings of a rotor add up to.
#[derive(Default)]
pub(crate) struct Rings {
    pub thrust: f64,
    pub torque: f64,
    /// Shares of the blade's length, as [`Performance`] has them.
    pub stalled: f64,
    pub slow: f64,
    pub outside: f64,
    pub rings: Vec<RingLoad>,
}

impl Rotor {
    /// A propeller from its stations in rising order.
    pub fn new(
        blades: usize,
        hub_radius: f64,
        radius: f64,
        stations: Vec<Station>,
        sections: Vec<Polar>,
    ) -> Result<Rotor, PropellerError> {
        if !(1..=30).contains(&blades) {
            return refused("a propeller has from 1 to 30 blades");
        }
        if !(hub_radius > 0.0 && radius > hub_radius && radius.is_finite()) {
            return refused("the blades must begin outside the axis and end farther out");
        }
        let usable = stations.iter().all(|s| {
            s.radius.is_finite()
                && s.chord.is_finite()
                && s.chord > 0.0
                && s.twist.is_finite()
                && s.section < sections.len()
        });
        if stations.len() < 2 || !usable || stations.windows(2).any(|w| w[0].radius >= w[1].radius)
        {
            return refused("the blade needs at least two stations with rising radii and a chord");
        }
        Ok(Rotor {
            blades,
            radius,
            hub_radius,
            stations,
            sections,
            hub_loss: true,
            mirrored: false,
        })
    }

    /// The propeller without the loss at the blades' inner ends (blades that
    /// begin at a body as wide as they do).
    pub fn without_hub_loss(mut self) -> Self {
        self.hub_loss = false;
        self
    }

    pub fn blades(&self) -> usize {
        self.blades
    }

    /// m.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// m.
    pub fn hub_radius(&self) -> f64 {
        self.hub_radius
    }

    /// The stations beside a radius and the outer one's share; the ends
    /// hold beyond them.
    fn beside(&self, radius: f64) -> (&Station, &Station, f64) {
        let above = self
            .stations
            .partition_point(|s| s.radius < radius)
            .clamp(1, self.stations.len() - 1);
        let (a, b) = (&self.stations[above - 1], &self.stations[above]);
        let share = ((radius - a.radius) / (b.radius - a.radius)).clamp(0.0, 1.0);
        (a, b, share)
    }

    /// The chord, the twist and the angle without lift at a radius, for a
    /// rotor in a duct ([`crate::ducted`]).
    pub(crate) fn blade_at(&self, radius: f64) -> (f64, f64, f64) {
        let (a, b, share) = self.beside(radius);
        let mix = |x: f64, y: f64| x + share * (y - x);
        let zero = |station: &Station| {
            self.sections[station.section]
                .curves()
                .next()
                .map_or(0.0, |(_, curve)| curve.zero_lift())
        };
        (
            mix(a.chord, b.chord),
            mix(a.twist, b.twist),
            mix(zero(a), zero(b)),
        )
    }

    /// The same in the wind, where the blades work past their stall too
    /// ([`without_suction`]).
    fn read_in_wind(&self, radius: f64, attack: f64, reynolds: f64, mach: f64) -> Reading {
        let read = self.read(radius, attack, reynolds, mach);
        if !read.stalled {
            return read;
        }
        let (a, b, share) = self.beside(radius);
        let [first, second] = [a, b].map(|s| self.sections[s.section].stalls(reynolds));
        let mix = |x: f64, y: f64| x + share * (y - x);
        let stall = (mix(first.0, second.0), mix(first.1, second.1));
        without_suction(
            read,
            attack,
            if self.mirrored {
                (-stall.1, -stall.0)
            } else {
                stall
            },
        )
    }

    /// The section's coefficients at a radius.
    pub(crate) fn read(&self, radius: f64, attack: f64, reynolds: f64, mach: f64) -> Reading {
        let (a, b, share) = self.beside(radius);
        let attack = if self.mirrored { -attack } else { attack };
        let first = self.sections[a.section].at(attack, reynolds);
        let read = if a.section == b.section {
            first
        } else {
            let second = self.sections[b.section].at(attack, reynolds);
            first.blend(&second, share)
        }
        .at_mach(mach);
        if !self.mirrored {
            return read;
        }
        Reading {
            cl: -read.cl,
            cm: -read.cm,
            attached_lift: -read.attached_lift,
            ..read
        }
    }

    /// The rings at an operation whose values are checked; `wind`: the rotor
    /// stands in the wind and may stand still ([`Ring::solve_in_wind`]).
    pub(crate) fn rings(
        &self,
        operation: &Operation,
        wind: bool,
        control: &Control,
    ) -> Result<Rings, PropellerError> {
        let Operation {
            speed,
            rotation,
            air,
        } = *operation;
        let length = self.radius - self.hub_radius;
        let edge = |i: usize| {
            self.hub_radius + 0.5 * length * (1.0 - (PI * i as f64 / RINGS as f64).cos())
        };
        let mut sum = Rings::default();
        for i in 0..RINGS {
            control.check()?;
            let (from, to) = (edge(i), edge(i + 1));
            let radius = 0.5 * (from + to);
            let (a, b, share) = self.beside(radius);
            let mix = |x: f64, y: f64| x + share * (y - x);
            let chord = mix(a.chord, b.chord);
            let ring = Ring {
                speed,
                rotation,
                radius,
                hub_radius: self.hub_radius,
                tip_radius: self.radius,
                blades: self.blades,
                chord,
                twist: mix(a.twist, b.twist),
                hub_loss: self.hub_loss,
            };
            let undisturbed = ring.undisturbed();
            let reynolds = air.reynolds(undisturbed, chord);
            let mach = undisturbed / air.sound;
            let flow = if wind {
                ring.solve_in_wind(&|attack| self.read_in_wind(radius, attack, reynolds, mach))
            } else {
                ring.solve(&|attack| self.read(radius, attack, reynolds, mach))
            }
            .ok_or_else(|| {
                PropellerError::Refused(format!(
                    "{:.1} mm from the axis the air is too fast for the blade's pitch, no flow can be found",
                    1000.0 * radius
                ))
            })?;
            let pressure = 0.5 * air.density * flow.speed * flow.speed * chord;
            let load = RingLoad {
                from,
                to,
                axial: pressure * flow.axial,
                tangential: pressure * flow.tangential,
                moment: pressure * chord * flow.section.cm,
                attack: flow.attack,
                reynolds: air.reynolds(flow.speed, chord),
                stalled: flow.section.stalled,
                outside: flow.outside,
            };
            let all = self.blades as f64 * load.length();
            sum.thrust += all * load.axial;
            sum.torque += all * load.tangential * radius;
            let part = load.length() / length;
            sum.stalled += if load.stalled { part } else { 0.0 };
            sum.slow += if load.reynolds < LOW_REYNOLDS {
                part
            } else {
                0.0
            };
            sum.outside += if load.outside { part } else { 0.0 };
            sum.rings.push(load);
        }
        Ok(sum)
    }

    /// The Reynolds number at 75 % of the radius, and whether the section
    /// data is trusted there.
    pub(crate) fn outer_reynolds(&self, operation: &Operation) -> (f64, bool) {
        let outer = 0.75 * self.radius;
        let (a, b, share) = self.beside(outer);
        let reynolds = operation.air.reynolds(
            operation.speed.hypot(operation.rotation * outer),
            a.chord + share * (b.chord - a.chord),
        );
        (reynolds, self.sections[a.section].trusts(reynolds))
    }

    /// The same rotor for air from the other side, as it is seen in a mirror
    /// that lies in the plane of rotation: it turns the same way, and its
    /// thrust points the other way.
    pub(crate) fn mirrored(&self) -> Rotor {
        let mut other = self.clone();
        other.mirrored = !self.mirrored;
        for station in &mut other.stations {
            station.twist = -station.twist;
        }
        other
    }

    /// The propeller at an operation.
    pub fn performance(
        &self,
        operation: &Operation,
        control: &Control,
    ) -> Result<Performance, PropellerError> {
        let Operation {
            speed,
            rotation,
            air,
        } = *operation;
        if !(rotation.is_finite() && rotation > 0.0) {
            return refused("the rotation speed must be above 0");
        }
        if !(speed.is_finite() && speed >= 0.0) {
            return refused("the flight speed must not be negative");
        }
        let tip_mach = speed.hypot(rotation * self.radius) / air.sound;
        if tip_mach > MOST_TIP_MACH {
            return refused(format!(
                "the blade tips move at {tip_mach:.2} times the speed of sound; the method holds up to {MOST_TIP_MACH}: lower the rotation speed"
            ));
        }
        let Rings {
            thrust,
            torque,
            stalled,
            slow,
            outside,
            rings,
        } = self.rings(operation, false, control)?;
        let turns = rotation / (2.0 * PI);
        let diameter = 2.0 * self.radius;
        let power = torque * rotation;
        let ct = thrust / (air.density * turns.powi(2) * diameter.powi(4));
        let cp = power / (air.density * turns.powi(3) * diameter.powi(5));
        let works = thrust > 0.0 && power > 0.0;
        let (reynolds, trusted) = self.outer_reynolds(operation);
        Ok(Performance {
            operation: *operation,
            thrust,
            torque,
            power,
            ct,
            cp,
            advance_ratio: speed / (turns * diameter),
            efficiency: (works && speed > 0.0).then(|| thrust * speed / power),
            figure_of_merit: (works && speed == 0.0)
                .then(|| ct.powf(1.5) / (cp * (0.5 * PI).sqrt())),
            tip_mach,
            reynolds,
            stalled,
            slow,
            outside,
            trusted,
            rings,
        })
    }
}
