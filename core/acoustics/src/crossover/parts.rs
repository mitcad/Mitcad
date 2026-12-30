// SPDX-License-Identifier: MIT
//! Parts, networks of them, the stages of a way, and the values sold.

use std::f64::consts::TAU;

use super::filters::{Band, Family, Pass, transfer};
use crate::Complex;
use crate::air::ratio;

const ONE: Complex = Complex::new(1.0, 0.0);

/// What a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    Resistor,
    Inductor,
    Capacitor,
}

/// A part of a passive filter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub kind: PartKind,
    /// Ω, H or F.
    pub value: f64,
    /// Its own resistance in series, Ω (a coil's wire; 0 of a resistor).
    pub resistance: f64,
}

impl Part {
    /// A part without a resistance of its own.
    pub fn new(kind: PartKind, value: f64) -> Self {
        Self {
            kind,
            value,
            resistance: 0.0,
        }
    }

    pub fn resistor(value: f64) -> Self {
        Self::new(PartKind::Resistor, value)
    }

    pub fn inductor(value: f64, resistance: f64) -> Self {
        Self {
            resistance,
            ..Self::new(PartKind::Inductor, value)
        }
    }

    pub fn capacitor(value: f64) -> Self {
        Self::new(PartKind::Capacitor, value)
    }

    /// Its impedance, Ω.
    pub fn impedance(&self, frequency: f64) -> Complex {
        let speed = TAU * frequency;
        match self.kind {
            PartKind::Resistor => Complex::new(self.value + self.resistance, 0.0),
            PartKind::Inductor => Complex::new(self.resistance, speed * self.value),
            PartKind::Capacitor => Complex::new(self.resistance, -1.0 / (speed * self.value)),
        }
    }
}

/// Parts joined between two points.
#[derive(Clone, Debug, PartialEq)]
pub enum Network {
    Part(Part),
    Series(Vec<Network>),
    Parallel(Vec<Network>),
}

impl Network {
    /// Its impedance, Ω.
    pub fn impedance(&self, frequency: f64) -> Complex {
        match self {
            Self::Part(part) => part.impedance(frequency),
            Self::Series(all) => all.iter().map(|one| one.impedance(frequency)).sum(),
            Self::Parallel(all) => all
                .iter()
                .map(|one| one.impedance(frequency).inv())
                .sum::<Complex>()
                .inv(),
        }
    }

    /// Calls `visit` with each part.
    pub fn parts<'a>(&'a self, visit: &mut dyn FnMut(&'a Part)) {
        match self {
            Self::Part(part) => visit(part),
            Self::Series(all) | Self::Parallel(all) => {
                all.iter().for_each(|one| one.parts(visit));
            }
        }
    }

    /// The same with each part to change.
    pub fn parts_mut(&mut self, visit: &mut dyn FnMut(&mut Part)) {
        match self {
            Self::Part(part) => visit(part),
            Self::Series(all) | Self::Parallel(all) => {
                all.iter_mut().for_each(|one| one.parts_mut(visit));
            }
        }
    }
}

/// A stage of a way, from the amplifier to the drivers.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// Parts in the line to the drivers.
    Series(Network),
    /// Parts across the line.
    Shunt(Network),
    /// The drivers joined the other way round.
    Inverted,
    /// Active: a gain, dB.
    Gain(f64),
    /// Active: a delay, s.
    Delay(f64),
    /// Active: an equalizer band.
    Equalizer(Band),
    /// Active: a low-pass.
    LowPass {
        family: Family,
        order: usize,
        frequency: f64,
    },
    /// Active: a high-pass.
    HighPass {
        family: Family,
        order: usize,
        frequency: f64,
    },
}

/// What a way gets at one frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayResult {
    /// The voltage at the drivers over the amplifier's.
    pub transfer: Complex,
    /// What the amplifier sees of this way, Ω.
    pub impedance: Complex,
}

/// Works a way out at one frequency for the load `load` (Ω): the impedance
/// of its drivers in the box. Active stages come before the amplifier, so
/// they change the voltage and not the load.
pub fn way(stages: &[Stage], load: Complex, frequency: f64) -> WayResult {
    let mut impedance = load;
    let mut passed = ONE;
    for stage in stages.iter().rev() {
        match stage {
            Stage::Shunt(network) => {
                let across = network.impedance(frequency);
                impedance = (impedance.inv() + across.inv()).inv();
            }
            Stage::Series(network) => {
                let whole = impedance + network.impedance(frequency);
                passed *= impedance / whole;
                impedance = whole;
            }
            Stage::Inverted => passed = -passed,
            Stage::Gain(gain) => passed *= ratio(*gain),
            Stage::Delay(delay) => {
                passed *= Complex::from_polar(1.0, -TAU * frequency * delay);
            }
            Stage::Equalizer(band) => passed *= band.transfer(frequency),
            Stage::LowPass {
                family,
                order,
                frequency: corner,
            } => passed *= transfer(*family, *order, frequency / corner, Pass::Low),
            Stage::HighPass {
                family,
                order,
                frequency: corner,
            } => passed *= transfer(*family, *order, frequency / corner, Pass::High),
        }
    }
    WayResult {
        transfer: passed,
        impedance,
    }
}

/// A series of values that are sold (IEC 60063).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Series {
    E12,
    E24,
}

impl Series {
    /// Its values within a decade.
    pub fn values(self) -> &'static [f64] {
        const E12: [f64; 12] = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];
        const E24: [f64; 24] = [
            1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7,
            5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1,
        ];
        match self {
            Self::E12 => &E12,
            Self::E24 => &E24,
        }
    }

    /// The value sold that lies `steps` above (below) the nearest one.
    pub fn step(self, value: f64, steps: i32) -> f64 {
        let values = self.values();
        let count = values.len() as i32;
        if !(value > 0.0 && value.is_finite()) {
            return value;
        }
        let decade = value.log10().floor() as i32;
        // The nearest by ratio, in this decade or at the ends beside it.
        let mut best = (f64::INFINITY, 0);
        for place in -1..=count {
            let sold = scaled(
                values[place.rem_euclid(count) as usize],
                decade + place.div_euclid(count),
            );
            let off = (value / sold).ln().abs();
            if off < best.0 {
                best = (off, place);
            }
        }
        let place = best.1 + steps;
        scaled(
            values[place.rem_euclid(count) as usize],
            decade + place.div_euclid(count),
        )
    }
}

/// `value` times a power of ten, divided for the negative ones, so that
/// 4.7 µF is the double nearest to it.
fn scaled(value: f64, exponent: i32) -> f64 {
    if exponent < 0 {
        value / 10f64.powi(-exponent)
    } else {
        value * 10f64.powi(exponent)
    }
}

/// The value sold nearest to `value` (by ratio).
pub fn nearest(series: Series, value: f64) -> f64 {
    series.step(value, 0)
}
