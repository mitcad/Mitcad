// SPDX-License-Identifier: MIT
//! The crossover (section E): each way of the loudspeaker has a chain of
//! stages between the amplifier and its drivers, made from rows the user
//! picks ([`Row`]), passive or active; the ways' sound is added with its
//! phase ([`sum`]); the values are fitted to a target and rounded to those
//! that are sold ([`fit`]).
//!
//! A passive chain is worked out with its real load, the drivers' impedance
//! in the box: from the load back to the source, a shunt adds its admittance
//! and a series part its impedance. Several ways hang on one amplifier side
//! by side, so none changes what another gets.

mod filters;
mod fit;
mod parts;
mod sum;

pub use filters::{
    Band, BandShape, Family, Pass, Row, coil_resistance, spare_resistors, transfer, wind_coils,
};
pub use fit::{FitProblem, Fitted, Place, Rounding, Target, Tuned, Value, fit, round_parts};
pub use parts::{Network, Part, PartKind, Series, Stage, WayResult, nearest, way};
pub use sum::{Lowest, Share, Sum, SumInput, Way, sum};
