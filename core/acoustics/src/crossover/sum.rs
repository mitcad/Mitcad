// SPDX-License-Identifier: MIT
//! The ways' sound added with its phase, and what the amplifiers see.

use super::parts::{Stage, way};
use crate::Complex;
use crate::error::{AcousticsError, setup};

/// A way: its filter and its drivers as the box, the radiation or a
/// measurement gave them, for 1 V at the drivers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    /// From the amplifier to the drivers.
    pub stages: Vec<Stage>,
    /// The impedance of its drivers at each frequency, Ω.
    pub impedance: Vec<Complex>,
    /// The pressure at each point, then at each frequency, Pa for 1 V: with
    /// the way from the driver to the point in its phase, the same time
    /// zero for every way.
    pub pressure: Vec<Vec<Complex>>,
    /// The amplifier channel it hangs on, from 0.
    pub amplifier: usize,
}

/// What to add up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SumInput {
    /// Hz, ascending.
    pub frequencies: Vec<f64>,
    pub ways: Vec<Way>,
    /// The amplifiers' voltage, V (rms).
    pub volts: f64,
}

/// One way's part of the sum.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Share {
    /// The voltage at its drivers over the amplifier's, at each frequency.
    pub transfer: Vec<Complex>,
    /// What the amplifier sees of it alone, Ω.
    pub impedance: Vec<Complex>,
    /// Its pressure at each point, then at each frequency, Pa.
    pub pressure: Vec<Vec<Complex>>,
}

/// An amplifier channel's lowest impedance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lowest {
    /// Hz.
    pub frequency: f64,
    /// Its size, Ω.
    pub impedance: f64,
}

/// The whole loudspeaker through its crossover.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sum {
    /// The pressure at each point, then at each frequency, Pa.
    pub pressure: Vec<Vec<Complex>>,
    /// By way.
    pub shares: Vec<Share>,
    /// By amplifier channel, at each frequency, Ω.
    pub impedance: Vec<Vec<Complex>>,
    /// By amplifier channel.
    pub lowest: Vec<Lowest>,
}

impl SumInput {
    /// Whether every way has a value at every frequency and point.
    pub fn check(&self) -> Result<(), AcousticsError> {
        let count = self.frequencies.len();
        if count == 0 || self.ways.is_empty() {
            return setup("the crossover has no driver with a response");
        }
        let points = self.ways[0].pressure.len();
        let whole = self.ways.iter().all(|way| {
            way.impedance.len() == count
                && way.pressure.len() == points
                && way.pressure.iter().all(|point| point.len() == count)
        });
        if !whole {
            return setup("a driver has no response at some of the crossover's frequencies");
        }
        Ok(())
    }
}

/// Adds the ways up.
pub fn sum(input: &SumInput) -> Result<Sum, AcousticsError> {
    input.check()?;
    let count = input.frequencies.len();
    let none = Complex::new(0.0, 0.0);
    let points = input.ways[0].pressure.len();
    let amplifiers = input.ways.iter().map(|way| way.amplifier + 1).max();
    let mut pressure = vec![vec![none; count]; points];
    let mut admittance = vec![vec![none; count]; amplifiers.unwrap_or(1)];
    let mut shares = Vec::with_capacity(input.ways.len());
    for one in &input.ways {
        let mut share = Share {
            transfer: Vec::with_capacity(count),
            impedance: Vec::with_capacity(count),
            pressure: vec![Vec::with_capacity(count); points],
        };
        for (at, frequency) in input.frequencies.iter().enumerate() {
            let result = way(&one.stages, one.impedance[at], *frequency);
            share.transfer.push(result.transfer);
            share.impedance.push(result.impedance);
            admittance[one.amplifier][at] += result.impedance.inv();
            for (point, whole) in pressure.iter_mut().enumerate() {
                let part = one.pressure[point][at] * result.transfer * input.volts;
                share.pressure[point].push(part);
                whole[at] += part;
            }
        }
        shares.push(share);
    }
    let impedance: Vec<Vec<Complex>> = admittance
        .iter()
        .map(|channel| channel.iter().map(|y| y.inv()).collect())
        .collect();
    let lowest = impedance
        .iter()
        .map(|channel: &Vec<Complex>| {
            let sizes = input.frequencies.iter().zip(channel);
            sizes
                .map(|(frequency, z)| Lowest {
                    frequency: *frequency,
                    impedance: z.norm(),
                })
                // A channel nothing hangs on has no impedance.
                .filter(|one| one.impedance.is_finite())
                .min_by(|a, b| a.impedance.total_cmp(&b.impedance))
                .unwrap_or(Lowest {
                    frequency: input.frequencies[0],
                    impedance: f64::INFINITY,
                })
        })
        .collect();
    Ok(Sum {
        pressure,
        shares,
        impedance,
        lowest,
    })
}
