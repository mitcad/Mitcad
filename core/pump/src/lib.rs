// SPDX-License-Identifier: MIT
//! The performance of a centrifugal pump with one radial impeller
//! (mitcad#6075), by a mean-line calculation: Euler's equation with
//! Wiesner's slip factor, the losses at one design flow, and published
//! off-design shapes for the curves around it. No mesh, no OCCT, no model
//! types. SI units throughout (m, m³/s, rad, rad/s, W, m²/s); a head is in
//! metres of the liquid pumped.
//!
//! - [`read_impeller`]: the numbers of an impeller read off its bodies'
//!   triangles;
//! - [`Impeller`]: the numbers of an impeller and their checks;
//! - [`Liquid`]: water by its temperature, or another liquid's values;
//! - [`Pump`]: the impeller with its speed, liquid, gaps, roughness and
//!   casing;
//! - [`losses::at_flow`]: the balance of head and power at one flow;
//! - [`solve`]: the design flow with its range, the casing when it is not
//!   known, the curves and the suction head;
//! - [`Blower`]: a wheel in air, with blades bent either way, at every flow,
//!   and [`read_spiral`], what it blows into (mitcad#8138).
//!
//! The sources are named where they are used; the README lists them with
//! the deviations from measured pumps.

pub mod blower;
pub mod control;
pub mod curve;
pub mod design_flow;
pub mod disk;
pub mod error;
pub mod friction;
pub mod impeller;
pub mod leakage;
pub mod liquid;
pub mod losses;
pub mod pump;
pub mod reader;
pub mod ring_cut;
pub mod slip;
pub mod spiral;
pub mod suction;

pub use blower::{Blower, BlowerCurve, BlowerPoint, Spiral};
pub use control::Control;
pub use curve::{CURVE_FROM, CURVE_POINTS, CURVE_TO, CurvePoint};
pub use design_flow::DesignFlow;
pub use error::PumpError;
pub use impeller::{BladeEdge, Impeller};
pub use liquid::Liquid;
pub use losses::{Balance, Velocities};
pub use pump::{Casing, Performance, Pump, Ring, solve, specific_speed};
pub use reader::{ImpellerReading, read_impeller, read_wheel};
pub use ring_cut::{Body, SpinFrame};
pub use spiral::{SpiralReading, read_spiral};
pub use suction::SuctionHead;

/// The standard gravity, m/s².
pub const GRAVITY: f64 = 9.80665;
