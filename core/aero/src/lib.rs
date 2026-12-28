// SPDX-License-Identifier: MIT
//! Aerodynamics of a model aircraft (mitcad#6073): a vortex lattice over
//! wing, tail and fin ([`surface`], [`lattice`]), solved once, whose strips
//! are each corrected to the lift, drag and moment of their own section at
//! their own Reynolds number ([`coupling`]), so that stall, profile drag,
//! trim and stability come out of one model ([`aircraft`], [`results`]).
//! The solved aircraft then answers for any angle, speed and deflection
//! ([`live`]), and which mass to move for a wanted stability ([`advice`]).
//!
//! No OCCT, no kernel and no model types: the aircraft comes in as plain
//! data in metres, kilograms, seconds and radians, x aft, y to the right,
//! z up.
//!
//! **Limits** are in [`results::LIMITS`] and go with every result.

// Matrix code indexes several arrays with one index.
#![allow(clippy::needless_range_loop)]

pub mod advice;
pub mod aircraft;
pub mod control;
pub mod coupling;
pub mod dense;
pub mod error;
pub mod fuselage;
pub mod horseshoe;
mod junction;
pub mod lattice;
pub mod live;
pub mod reader;
pub mod results;
pub mod surface;

pub use advice::{Advice, PointMass, Step, advise};
pub use aircraft::{Aircraft, HighestLift, Mass, Model, Reference, State};
pub use control::{Control, Stage};
pub use error::AeroError;
pub use fuselage::{BodyCut, Fuselage};
pub use lattice::{Lattice, Motion};
pub use live::{AirForces, Condition, Live, Range};
pub use results::{AeroResults, LIMITS};
pub use surface::{ControlKind, ControlSurface, Division, Role, Station, Strip, Surface};
