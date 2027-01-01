// SPDX-License-Identifier: MIT
//! A rotor that the wind drives (mitcad#8139): what it takes from the wind at
//! one wind and rotation speed, its curves, its best rotation speed and the
//! torque with which it starts.
//!
//! The rings are the propeller's ([`crate::station`]): a wind turbine is a
//! propeller that brakes the air and is turned by it. The wind may come from
//! either side. From the front, the side to which the blades would pull as a
//! propeller, the leading edges are turned toward it: that is how a wind
//! turbine's blade is set, and how a propeller stands in the wind that flies
//! without its motor. From behind, the same rotor is calculated as its mirror
//! image.
//!
//! The coefficients are the usual ones of wind turbines, by the wind speed
//! `V` and the disk's area `A`: `CP = P/(½ ρ V³ A)`, `CT = T/(½ ρ V² A)`, and
//! the tip speed ratio `λ = Ω R / V`.

use std::f64::consts::PI;

use mitcad_airfoil::Air;
use serde::{Deserialize, Serialize};

use crate::control::{Control, PropellerError, refused};
use crate::reader::BladeReading;
use crate::rotor::{MOST_TIP_MACH, Operation, RingLoad, Rotor};

/// The step, in tip speed ratio, in which the best one is looked for, and
/// the highest one looked at.
const STEP: f64 = 0.25;
const MOST_RATIO: f64 = 25.0;
/// The power coefficient at which nothing better comes any more: the blades
/// are turned so fast that their drag takes the power.
const OVER: f64 = -0.3;
/// The points of the curve over the tip speed ratio.
const POINTS: usize = 40;
/// The winds of the curves over the wind speed, and the highest of them at
/// least, m/s: where wind turbines are stopped.
const WINDS: usize = 25;
const MOST_WIND: f64 = 25.0;
/// The wind, m/s, in which the side it comes from is found.
const ASKED_WIND: f64 = 8.0;
/// The camber from which a section has a bent side, by the chord.
const BENT: f64 = 0.005;
/// The golden section.
const GOLDEN: f64 = 0.618_033_988_749_895;

/// The side of the rotor the wind comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindSide {
    /// The side to which the blades would pull as a propeller.
    Front,
    Behind,
}

impl WindSide {
    pub fn other(self) -> Self {
        match self {
            Self::Front => Self::Behind,
            Self::Behind => Self::Front,
        }
    }
}

/// What a rotor in the wind is asked at.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindOperation {
    /// The wind along the axis, m/s.
    pub wind: f64,
    /// With the leading edges ahead, rad/s; 0: standing still.
    pub rotation: f64,
    pub air: Air,
}

/// What one blade has from the wind over a ring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindLoad {
    /// The ring's inner and outer radius, m.
    pub from: f64,
    pub to: f64,
    /// Down the wind, N/m of one blade's length.
    pub thrust: f64,
    /// With the rotation, N/m.
    pub drive: f64,
    /// W/m of one blade's length.
    pub power: f64,
    /// The angle of attack from the side the wind comes from, rad.
    pub attack: f64,
    pub reynolds: f64,
    pub stalled: bool,
    /// Whether the ring is loaded beyond the plain momentum balance.
    pub loaded: bool,
}

impl WindLoad {
    fn of(ring: &RingLoad, rotation: f64) -> Self {
        WindLoad {
            from: ring.from,
            to: ring.to,
            thrust: -ring.axial,
            drive: -ring.tangential,
            power: -ring.tangential * ring.radius() * rotation,
            attack: -ring.attack,
            reynolds: ring.reynolds,
            stalled: ring.stalled,
            loaded: ring.outside,
        }
    }

    /// The ring's middle radius.
    pub fn radius(&self) -> f64 {
        0.5 * (self.from + self.to)
    }
}

/// A rotor in the wind at one operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindPerformance {
    pub operation: WindOperation,
    /// At the shaft, W; negative: the shaft has to drive the rotor.
    pub power: f64,
    /// N·m, with the rotation.
    pub torque: f64,
    /// Down the wind, N.
    pub thrust: f64,
    /// The share of the wind's power taken.
    pub power_coefficient: f64,
    pub thrust_coefficient: f64,
    pub tip_speed_ratio: f64,
    pub tip_mach: f64,
    /// At 75 % of the radius.
    pub reynolds: f64,
    /// The share of the blades' length that is stalled.
    pub stalled: f64,
    /// The share below [`crate::rotor::LOW_REYNOLDS`].
    pub slow: f64,
    /// The share that is loaded beyond the plain momentum balance.
    pub loaded: f64,
    /// Whether the section data is trusted at 75 % of the radius.
    pub trusted: bool,
    pub rings: Vec<WindLoad>,
}

/// A point of the curves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindPoint {
    /// m/s.
    pub wind: f64,
    /// rad/s.
    pub rotation: f64,
    pub tip_speed_ratio: f64,
    /// W.
    pub power: f64,
    /// N·m.
    pub torque: f64,
    /// N.
    pub thrust: f64,
    pub power_coefficient: f64,
    pub thrust_coefficient: f64,
}

impl WindPoint {
    fn of(found: &WindPerformance) -> Self {
        WindPoint {
            wind: found.operation.wind,
            rotation: found.operation.rotation,
            tip_speed_ratio: found.tip_speed_ratio,
            power: found.power,
            torque: found.torque,
            thrust: found.thrust,
            power_coefficient: found.power_coefficient,
            thrust_coefficient: found.thrust_coefficient,
        }
    }
}

/// A rotor's curves in the wind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindCurves {
    /// In the wind asked, by rising tip speed ratio from standing still to
    /// where the wind drives the rotor no more; the best one is among them.
    pub by_ratio: Vec<WindPoint>,
    /// The rotation speed with the most power in the wind asked; none when
    /// the rotor gives no power at any.
    pub best: Option<WindPoint>,
    /// The rotation speed, rad/s, that the rotor reaches when nothing holds
    /// it; none when the blade tips reach the method's limit before.
    pub runaway: Option<f64>,
    /// At the rotation speed asked, by rising wind.
    pub by_wind: Vec<WindPoint>,
    /// At each wind's best rotation speed.
    pub by_wind_at_best: Vec<WindPoint>,
}

/// Where a function that rises to one top and falls has it, between `low`
/// and `high`, after `steps` halvings or so, and its value there.
fn top(
    mut low: f64,
    mut high: f64,
    steps: usize,
    value: &dyn Fn(f64) -> Result<f64, PropellerError>,
) -> Result<f64, PropellerError> {
    let mut a = high - GOLDEN * (high - low);
    let mut b = low + GOLDEN * (high - low);
    let (mut at_a, mut at_b) = (value(a)?, value(b)?);
    for _ in 0..steps {
        if at_a >= at_b {
            high = b;
            (b, at_b) = (a, at_a);
            a = high - GOLDEN * (high - low);
            at_a = value(a)?;
        } else {
            low = a;
            (a, at_a) = (b, at_b);
            b = low + GOLDEN * (high - low);
            at_b = value(b)?;
        }
    }
    Ok(if at_a >= at_b { a } else { b })
}

/// The highest tip speed ratio the method holds for in a wind.
fn most_ratio(wind: f64, air: Air) -> f64 {
    let whole = MOST_TIP_MACH * air.sound / wind;
    // A hair inside, so that rounding does not pass the limit.
    ((whole * whole - 1.0).max(0.0).sqrt() * (1.0 - 1e-9)).min(MOST_RATIO)
}

/// A rotor with the wind from one side: the one that brakes the air it is
/// calculated as.
pub struct Turbine {
    rotor: Rotor,
}

impl Turbine {
    pub fn new(rotor: &Rotor, side: WindSide) -> Self {
        Turbine {
            rotor: match side {
                WindSide::Front => rotor.clone(),
                WindSide::Behind => rotor.mirrored(),
            },
        }
    }

    /// The rotor at an operation, standing still too.
    pub fn performance(
        &self,
        operation: &WindOperation,
        control: &Control,
    ) -> Result<WindPerformance, PropellerError> {
        let WindOperation {
            wind,
            rotation,
            air,
        } = *operation;
        if !(wind.is_finite() && wind > 0.0) {
            return refused("there is no wind: the wind speed must be above 0");
        }
        if !(rotation.is_finite() && rotation >= 0.0) {
            return refused("the rotation speed must not be negative");
        }
        let radius = self.rotor.radius();
        let tip_mach = wind.hypot(rotation * radius) / air.sound;
        if tip_mach > MOST_TIP_MACH {
            return refused(format!(
                "the blade tips move at {tip_mach:.2} times the speed of sound; the method holds up to {MOST_TIP_MACH}: lower the rotation speed"
            ));
        }
        let braking = Operation {
            speed: wind,
            rotation,
            air,
        };
        let sum = self.rotor.rings(&braking, true, control)?;
        let (torque, thrust) = (-sum.torque, -sum.thrust);
        let power = torque * rotation;
        let force = 0.5 * air.density * wind * wind * PI * radius * radius;
        let (reynolds, trusted) = self.rotor.outer_reynolds(&braking);
        Ok(WindPerformance {
            operation: *operation,
            power,
            torque,
            thrust,
            power_coefficient: power / (force * wind),
            thrust_coefficient: thrust / force,
            tip_speed_ratio: rotation * radius / wind,
            tip_mach,
            reynolds,
            stalled: sum.stalled,
            slow: sum.slow,
            loaded: sum.outside,
            trusted,
            rings: sum
                .rings
                .iter()
                .map(|ring| WindLoad::of(ring, rotation))
                .collect(),
        })
    }

    /// The rotor in a wind at a tip speed ratio.
    fn at_ratio(
        &self,
        wind: f64,
        ratio: f64,
        air: Air,
        control: &Control,
    ) -> Result<WindPoint, PropellerError> {
        let operation = WindOperation {
            wind,
            rotation: ratio * wind / self.rotor.radius(),
            air,
        };
        Ok(WindPoint::of(&self.performance(&operation, control)?))
    }

    /// The rotor in a wind from standing still on, in steps of `step` of the
    /// tip speed ratio, to where the blades' drag takes the power.
    fn scan(
        &self,
        wind: f64,
        step: f64,
        air: Air,
        control: &Control,
    ) -> Result<Vec<WindPoint>, PropellerError> {
        let most = most_ratio(wind, air);
        let mut found = Vec::new();
        for i in 0..=(MOST_RATIO / step) as usize {
            let ratio = step * i as f64;
            if ratio > most {
                break;
            }
            let point = self.at_ratio(wind, ratio, air, control)?;
            found.push(point);
            if point.power_coefficient < OVER {
                break;
            }
        }
        Ok(found)
    }

    /// The curves about an operation.
    pub fn curves(
        &self,
        operation: &WindOperation,
        control: &Control,
    ) -> Result<WindCurves, PropellerError> {
        let WindOperation {
            wind,
            rotation,
            air,
        } = *operation;
        // Refuses what is no operation.
        let asked = WindPoint::of(&self.performance(operation, control)?);
        let radius = self.rotor.radius();
        let power = |ratio: f64| {
            self.at_ratio(wind, ratio, air, control)
                .map(|point| point.power_coefficient)
        };
        let scanned = self.scan(wind, STEP, air, control)?;
        control.report(0.1);
        let last = scanned.len() - 1;
        let highest = (0..=last)
            .max_by(|&a, &b| {
                scanned[a]
                    .power_coefficient
                    .total_cmp(&scanned[b].power_coefficient)
            })
            .filter(|&i| scanned[i].power_coefficient > 0.0);
        let best = match highest {
            Some(i) => {
                let low = scanned[i.saturating_sub(1)].tip_speed_ratio;
                let high = scanned[(i + 1).min(last)].tip_speed_ratio;
                let found = self.at_ratio(wind, top(low, high, 20, &power)?, air, control)?;
                // The step itself where the curve has a corner beside it.
                Some(if found.power >= scanned[i].power {
                    found
                } else {
                    scanned[i]
                })
            }
            None => None,
        };
        // Where the power ends past the best.
        let ends = highest.and_then(|i| (i + 1..=last).find(|&k| scanned[k].power < 0.0));
        let end = match ends {
            Some(k) => {
                let (mut low, mut high) =
                    (scanned[k - 1].tip_speed_ratio, scanned[k].tip_speed_ratio);
                for _ in 0..30 {
                    let middle = 0.5 * (low + high);
                    if power(middle)? < 0.0 {
                        high = middle;
                    } else {
                        low = middle;
                    }
                }
                Some(low)
            }
            None => None,
        };
        let far = end.unwrap_or(scanned[last].tip_speed_ratio);
        let mut by_ratio = Vec::with_capacity(POINTS + 1);
        for i in 0..POINTS {
            let ratio = far * i as f64 / (POINTS - 1) as f64;
            by_ratio.push(self.at_ratio(wind, ratio, air, control)?);
        }
        if let Some(best) = best {
            let place = by_ratio.partition_point(|p| p.tip_speed_ratio < best.tip_speed_ratio);
            by_ratio.insert(place, best);
        }
        control.report(0.2);

        let highest_wind = MOST_WIND.max(1.25 * wind);
        let mut winds: Vec<f64> = (1..=WINDS)
            .map(|i| highest_wind * i as f64 / WINDS as f64)
            .filter(|other| (other - wind).abs() > 1e-6 * wind)
            .collect();
        winds.push(wind);
        winds.sort_by(f64::total_cmp);
        let (mut by_wind, mut by_wind_at_best) = (Vec::new(), Vec::new());
        for (i, &other) in winds.iter().enumerate() {
            control.report(0.2 + 0.8 * i as f64 / winds.len() as f64);
            let own = other == wind;
            if own {
                by_wind.push(asked);
            } else if (rotation * radius / other) <= most_ratio(other, air) {
                by_wind.push(self.at_ratio(other, rotation * radius / other, air, control)?);
            }
            let Some(best) = best else {
                continue;
            };
            if own {
                by_wind_at_best.push(best);
            } else if let Some(found) = self.best_near(other, best.tip_speed_ratio, air, control)? {
                by_wind_at_best.push(found);
            }
        }
        control.report(1.0);
        Ok(WindCurves {
            by_ratio,
            best,
            runaway: end.map(|ratio| ratio * wind / radius),
            by_wind,
            by_wind_at_best,
        })
    }

    /// The best rotation speed in a wind, its tip speed ratio not far from
    /// `ratio`, the best one in another wind; none where no power comes.
    fn best_near(
        &self,
        wind: f64,
        ratio: f64,
        air: Air,
        control: &Control,
    ) -> Result<Option<WindPoint>, PropellerError> {
        let most = most_ratio(wind, air);
        let places: Vec<f64> = [0.5, 0.75, 1.0, 1.25, 1.5]
            .map(|share| (share * ratio).min(most))
            .to_vec();
        let power = |ratio: f64| {
            self.at_ratio(wind, ratio, air, control)
                .map(|point| point.power_coefficient)
        };
        let values = places
            .iter()
            .map(|&ratio| power(ratio))
            .collect::<Result<Vec<_>, _>>()?;
        let highest = (0..places.len())
            .max_by(|&a, &b| values[a].total_cmp(&values[b]))
            .unwrap_or(0);
        let low = places[highest.saturating_sub(1)];
        let high = places[(highest + 1).min(places.len() - 1)];
        let found = self.at_ratio(wind, top(low, high, 8, &power)?, air, control)?;
        Ok(Some(found).filter(|point| point.power > 0.0))
    }

    /// The highest power coefficient in the wind the side is found in.
    fn most(&self, control: &Control) -> Result<f64, PropellerError> {
        let air = Air::at(0.0, 15.0).map_err(PropellerError::Refused)?;
        let scanned = self.scan(ASKED_WIND, 2.0 * STEP, air, control)?;
        Ok(scanned
            .iter()
            .map(|point| point.power_coefficient)
            .fold(f64::NEG_INFINITY, f64::max))
    }
}

/// The side from which the wind gives the rotor more power, turning with its
/// leading edges ahead.
pub fn wind_side(rotor: &Rotor, control: &Control) -> Result<WindSide, PropellerError> {
    let front = Turbine::new(rotor, WindSide::Front).most(control)?;
    let behind = Turbine::new(rotor, WindSide::Behind).most(control)?;
    Ok(if behind > front {
        WindSide::Behind
    } else {
        WindSide::Front
    })
}

impl BladeReading {
    /// Whether the outer half of the blades is cambered the wrong way for
    /// wind from `side`: the bent side of a wind turbine's blade lies down
    /// the wind.
    pub fn bent_into_the_wind(&self, side: WindSide) -> bool {
        let outer: Vec<f64> = self
            .stations
            .iter()
            .filter(|station| station.radius >= 0.5 * self.radius)
            .map(|station| station.outline.camber())
            .collect();
        let mean = outer.iter().sum::<f64>() / outer.len().max(1) as f64;
        match side {
            WindSide::Front => mean > BENT,
            WindSide::Behind => mean < -BENT,
        }
    }
}
