// SPDX-License-Identifier: MIT
//! Propeller performance (mitcad#6074): thrust, torque and shaft power of
//! an open propeller in air, standing still and in flight, by blade element
//! momentum theory with the losses at tip and hub ([`station`], [`rotor`],
//! [`sweep`]); the blade read off the triangulation of a modelled propeller
//! ([`reader`]) and its load along the radius as strips for a strength
//! analysis ([`loads`]); the same rotor in the wind, which gives power
//! ([`turbine`], mitcad#8139); and in a duct, as a fan ([`ducted`],
//! mitcad#8138).
//!
//! The solver works in SI units; the reader and the loads in the design's
//! millimeters, newtons and newton millimeters. No OCCT, no kernel and no
//! model types.

pub mod control;
pub mod ducted;
pub mod loads;
pub mod reader;
pub mod rotor;
pub mod station;
pub mod sweep;
pub mod turbine;

pub use control::{Control, PropellerError};
pub use ducted::{Duct, DuctedRotor, FanCurve, FanPoint, RotorFlow, Standing, TipRing, Vanes};
pub use loads::{BladeLoad, LoadStrip, blade_loads};
pub use reader::{
    Axis, BladeReading, BladeStation, DuctReading, ReadOptions, RingReading, RotorUse,
    VanesReading, read_blades, read_duct,
};
pub use rotor::{Operation, Performance, RingLoad, Rotor, Station};
pub use sweep::{BrakePoint, CurvePoint, Sweep, sweep};
pub use turbine::{
    Turbine, WindCurves, WindLoad, WindOperation, WindPerformance, WindPoint, WindSide, wind_side,
};
