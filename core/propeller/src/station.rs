// SPDX-License-Identifier: MIT
//! One ring of the propeller's disk: the angle `φ` at which the air meets
//! the blade there, found so that the blades' forces equal the change of
//! the air's momentum through the ring.
//!
//! With the flight speed `V`, the blade's own speed `U = Ωr`, the solidity
//! `σ = B c / (2πr)`, the section's force across and along the disk `cn`
//! and `ct`, the loss factor `F` and `m = 4 F |sin φ|`, thrust and torque
//! give
//!
//! ```text
//! W (m sin φ − σ cn) = m V        W (m cos φ + σ ct) = m U
//! ```
//!
//! and without the speed `W` one equation without a division,
//!
//! ```text
//! g(φ) = U (m sin φ − σ cn) − V (m cos φ + σ ct) = 0
//! ```
//!
//! which needs no special case standing still (`V = 0`). In flat flow it is
//! negative for every blade pitched above its angle without lift and at 90°
//! positive, so an angle always exists there and bisection finds it; a
//! blade pitched below that has it on the other side of flat flow. Only a
//! blade pitched backward against air much faster than itself has none. The
//! equation is derived
//! here from the momentum balance of blade element momentum theory as Ning
//! states it ("A simple solution method for the blade element momentum
//! equations with guaranteed convergence", Wind Energy 17, 2014), whose
//! own form divides by the flight speed.
//!
//! The losses are Prandtl's in Glauert's form, at the tip and the hub. The
//! rotation delays the stall near the hub: Snel, Houwink and Bosschers,
//! "Sectional prediction of lift coefficients on rotating wind turbine
//! blades in stall" (ECN-C-93-052, 1994).
//!
//! A ring that takes more than 0.4 of the air's speed, as a heavily loaded
//! wind turbine or a braking propeller does, is past what the momentum
//! balance describes: [`kept`] has Buhl's correction for it. Glauert's form of
//! the losses is as good for a turbine, whose wake's pitch is given by the
//! same angle, and Snel's delay was measured on turbines in the first place.

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_airfoil::Reading;

/// Up to which share of the radius the rotation delays the stall fully; it
/// fades from there to the tip.
const DELAY_TO: f64 = 0.8;
/// The angle of attack from which the delay fades, and where it has ended.
const DELAY_ANGLES: (f64, f64) = (30.0 * PI / 180.0, 50.0 * PI / 180.0);
/// The axial speed taken from the flow, by the flight speed, past which the
/// momentum balance no longer describes a braking propeller or a turbine;
/// beyond it [`kept`] has Buhl's correction.
const MOST_BRAKED: f64 = 0.4;

/// What a ring is solved for.
#[derive(Clone, Copy, Debug)]
pub struct Ring {
    /// Flight speed along the axis, m/s.
    pub speed: f64,
    /// Rotation, rad/s.
    pub rotation: f64,
    /// The ring's radius, m.
    pub radius: f64,
    pub hub_radius: f64,
    pub tip_radius: f64,
    pub blades: usize,
    pub chord: f64,
    /// The chord's angle to the plane of rotation, rad.
    pub twist: f64,
    /// Whether the flow leaks round the blade's inner end too.
    pub hub_loss: bool,
}

/// The flow at a ring and the section's coefficients in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flow {
    /// The angle of the air to the plane of rotation, rad.
    pub inflow: f64,
    /// The air's speed at the section, m/s.
    pub speed: f64,
    /// The angle of attack, rad.
    pub attack: f64,
    pub section: Reading,
    /// The force coefficient along the thrust.
    pub axial: f64,
    /// The force coefficient against the rotation.
    pub tangential: f64,
    /// Whether the ring takes more than [`MOST_BRAKED`] of the air's speed,
    /// so that the momentum balance alone does not hold and the measured
    /// correction stands in for it.
    pub outside: bool,
}

/// The share of the flight speed that is left at a ring which brakes the air:
/// `load` is `σ |cn| / (4 F sin² φ)`, `loss` the loss factor `F`.
///
/// To the load at which [`MOST_BRAKED`] is taken this is the momentum
/// balance, `1 / (1 + load)`. A rotor loaded more leaves a wake that the
/// balance does not know, and thrust goes on rising. Glauert's empirical
/// relation takes over there, in the form of Buhl, "A New Empirical
/// Relationship between Thrust Coefficient and Induction Factor for the
/// Turbulent Windmill State" (NREL/TP-500-36834, 2005), which has the loss
/// factor in it and joins the balance with its value and its slope: with the
/// share `a` taken,
///
/// ```text
/// CT = 8/9 + (4 F − 40/9) a + (50/9 − 4 F) a²  =  4 F load (1 − a)²
/// ```
///
/// Solved for `1 − a` so that no denominator passes through 0.
fn kept(load: f64, loss: f64) -> f64 {
    let ends = MOST_BRAKED / (1.0 - MOST_BRAKED);
    if load <= ends {
        return 1.0 / (1.0 + load);
    }
    let root = (16.0 * loss * loss + 32.0 * loss * (load - ends)).sqrt();
    4.0 / (20.0 / 3.0 - 4.0 * loss + root)
}

/// Prandtl's loss of a blade's end at `f`.
fn loss(f: f64) -> f64 {
    2.0 / PI * (-f).exp().min(1.0).acos()
}

/// The section's lift with its stall delayed by the rotation.
pub(crate) fn delayed(ring: &Ring, attack: f64, read: Reading) -> Reading {
    if attack > 0.0 && read.attached_lift > read.cl {
        with_delay(ring, attack, read, 1.0)
    } else {
        read
    }
}

/// The same for a rotor in the wind, on whichever side the lift is. It can
/// stand still or turn slowly in fast air, and what does not turn delays
/// nothing: the delay goes with the square of the share the blade's own
/// speed has in the air's (Lindenburg, "Modelling of rotational augmentation
/// based on engineering considerations and measurements", ECN-RX-04-131,
/// 2004).
fn delayed_in_wind(ring: &Ring, attack: f64, read: Reading) -> Reading {
    let side = attack.signum();
    if side * read.attached_lift > side * read.cl {
        let own = (ring.turning() / ring.undisturbed().max(f64::MIN_POSITIVE)).powi(2);
        with_delay(ring, attack.abs(), read, own)
    } else {
        read
    }
}

/// `attack` is the angle's size, `part` the share of the delay there is.
fn with_delay(ring: &Ring, attack: f64, mut read: Reading, part: f64) -> Reading {
    let (from, to) = DELAY_ANGLES;
    let by_angle = ((to - attack) / (to - from)).clamp(0.0, 1.0);
    let outward = ring.radius / ring.tip_radius;
    let by_radius = ((1.0 - outward) / (1.0 - DELAY_TO)).clamp(0.0, 1.0);
    let share = (3.0 * (ring.chord / ring.radius).powi(2)).min(1.0);
    read.cl += part * share * by_angle * by_radius * (read.attached_lift - read.cl);
    read
}

/// What a ring is solved as.
#[derive(Clone, Copy, PartialEq)]
enum As {
    Propeller,
    /// A rotor in the wind: the stall's delay is [`delayed_in_wind`]'s, and
    /// the air may turn the blade backward.
    InWind,
}

/// The ring's equation at one angle.
struct Balance {
    read: Reading,
    axial: f64,
    tangential: f64,
    /// `4 F |sin φ|`.
    momentum: f64,
    /// `m sin φ − σ cn`, or what the correction puts in its place.
    along: f64,
    value: f64,
}

impl Ring {
    /// The blade's own speed.
    fn turning(&self) -> f64 {
        self.rotation * self.radius
    }

    /// The speed of the undisturbed air at the section, for its Reynolds
    /// and Mach number.
    pub fn undisturbed(&self) -> f64 {
        self.speed.hypot(self.turning())
    }

    fn solidity(&self) -> f64 {
        self.blades as f64 * self.chord / (2.0 * PI * self.radius)
    }

    /// The loss factor at an inflow angle.
    pub fn losses(&self, inflow: f64) -> f64 {
        let s = inflow.sin().abs().max(1e-9);
        let half = 0.5 * self.blades as f64;
        let mut factor = loss(half * (self.tip_radius - self.radius) / (self.radius * s));
        if self.hub_loss {
            factor *= loss(half * (self.radius - self.hub_radius) / (self.hub_radius * s));
        }
        factor.max(1e-6)
    }

    fn balance(&self, inflow: f64, section: &dyn Fn(f64) -> Reading, solved: As) -> Balance {
        let attack = self.twist - inflow;
        let read = match solved {
            As::Propeller => delayed(self, attack, section(attack)),
            As::InWind => delayed_in_wind(self, attack, section(attack)),
        };
        let (s, c) = inflow.sin_cos();
        let axial = read.cl * c - read.cd * s;
        let tangential = read.cl * s + read.cd * c;
        let loss = self.losses(inflow);
        let momentum = 4.0 * loss * s.abs();
        let solidity = self.solidity();
        let mut along = momentum * s - solidity * axial;
        // Air that comes on and is braked, by more than the balance holds for.
        if self.speed > 0.0 && s > 0.0 && axial < 0.0 {
            let load = -solidity * axial / (momentum * s);
            if load > MOST_BRAKED / (1.0 - MOST_BRAKED) {
                along = momentum * s / kept(load, loss);
            }
        }
        Balance {
            read,
            axial,
            tangential,
            momentum,
            along,
            value: self.turning() * along - self.speed * (momentum * c + solidity * tangential),
        }
    }

    /// The angles the root is looked for between, rising from 0: closer
    /// where the flow is flat, and about the undisturbed air's own angle.
    fn angles(&self) -> Vec<f64> {
        let mut list: Vec<f64> = [
            0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0, 9.0, 12.0, 15.0, 19.0, 24.0, 30.0, 38.0,
            48.0, 60.0, 75.0, 90.0,
        ]
        .map(|degrees: f64| degrees.to_radians())
        .to_vec();
        if self.speed > 0.0 {
            let own = self.speed.atan2(self.turning());
            list.extend(
                [0.25, 0.5, 0.7, 0.85, 1.0, 1.15, 1.3, 1.6, 2.0]
                    .map(|share| share * own)
                    .into_iter()
                    .filter(|angle| *angle < FRAC_PI_2),
            );
        }
        list.sort_by(f64::total_cmp);
        list
    }

    /// Two angles between which the equation rises through 0: the first on
    /// the way up from flat flow, so that the solution stays the same one
    /// from one speed to the next; a ring that pushes the air back standing
    /// still has it below 0. In the wind the last place to look is past 90°,
    /// where the air turns the blade backward.
    fn bracket(&self, value: &dyn Fn(f64) -> f64, solved: As) -> Option<(f64, f64)> {
        let angles = self.angles();
        let at_zero = value(0.0);
        let (mut last, mut before) = (0.0, at_zero);
        for &angle in &angles {
            let now = value(angle);
            if before < 0.0 && now >= 0.0 {
                return Some((last, angle));
            }
            (last, before) = (angle, now);
        }
        if solved == As::InWind {
            for step in 1..=36 {
                let angle = FRAC_PI_2 + f64::from(step) * PI / 72.0;
                let now = value(angle);
                if before < 0.0 && now >= 0.0 {
                    return Some((last, angle));
                }
                (last, before) = (angle, now);
            }
        }
        (last, before) = (0.0, at_zero);
        for &angle in &angles {
            let now = value(-angle);
            if now < 0.0 && before >= 0.0 {
                return Some((-angle, last));
            }
            (last, before) = (-angle, now);
        }
        None
    }

    /// The flow at the ring; `section` gives the blade's coefficients at an
    /// angle of attack. None only for a blade pitched backward, or straight
    /// along the axis, in air much faster than itself.
    pub fn solve(&self, section: &dyn Fn(f64) -> Reading) -> Option<Flow> {
        self.solve_as(section, As::Propeller)
    }

    /// The same for a rotor in the wind ([`crate::turbine`]): it may stand
    /// still, and a blade that the wind turns backward has a flow too.
    pub fn solve_in_wind(&self, section: &dyn Fn(f64) -> Reading) -> Option<Flow> {
        self.solve_as(section, As::InWind)
    }

    fn solve_as(&self, section: &dyn Fn(f64) -> Reading, solved: As) -> Option<Flow> {
        let value = |inflow: f64| self.balance(inflow, section, solved).value;
        let (mut low, mut high) = self.bracket(&value, solved)?;
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if value(middle) < 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        let inflow = 0.5 * (low + high);
        let found = self.balance(inflow, section, solved);
        let (s, c) = inflow.sin_cos();
        let (m, solidity) = (found.momentum, self.solidity());
        let speed = if m < 1e-9 {
            self.undisturbed()
        } else {
            m * self.undisturbed() / found.along.hypot(m * c + solidity * found.tangential)
        };
        let taken = self.speed - speed * s;
        Some(Flow {
            inflow,
            speed,
            attack: self.twist - inflow,
            section: found.read,
            axial: found.axial,
            tangential: found.tangential,
            outside: self.speed > 0.0 && taken > MOST_BRAKED * self.speed,
        })
    }
}
