// SPDX-License-Identifier: MIT
//! Propeller performance (mitcad#6074): thrust, torque and shaft power of
//! an open propeller in air, standing still and in flight, by blade element
//! momentum theory with the losses at tip and hub ([`station`], [`rotor`],
//! [`sweep`]); the blade read off the triangulation of a modelled propeller
//! ([`reader`]) and its load along the radius as strips for a strength
//! analysis ([`loads`]).
//!
//! The solver works in SI units; the reader and the loads in the design's
//! millimeters, newtons and newton millimeters. No OCCT, no kernel and no
//! model types.

pub mod control;
pub mod loads;
pub mod reader;
pub mod rotor;
pub mod station;
pub mod sweep;

pub use control::{Control, PropellerError};
pub use loads::{BladeLoad, LoadStrip, blade_loads};
pub use reader::{Axis, BladeReading, BladeStation, ReadOptions, read_blades};
pub use rotor::{Operation, Performance, RingLoad, Rotor, Station};
pub use sweep::{BrakePoint, CurvePoint, Sweep, sweep};
