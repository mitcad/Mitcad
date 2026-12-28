// SPDX-License-Identifier: MIT
//! Test flight of a model aircraft (mitcad#6077): a rigid body with six
//! degrees of freedom, integrated at a fixed step ([`body`], [`session`]),
//! whose air forces are summed at every step over the strips of its wings
//! and tail ([`strips`]), so that damping, stall and a bad balance come out
//! of the geometry. The aircraft's trimmed state and its slow and fast
//! motions come from the same forces ([`trim`], [`modes`]).
//!
//! No OCCT, no kernel, no model types and no threads: the aircraft comes in
//! as plain data, in metres, kilograms, seconds and radians.
//!
//! **Axes.** The aircraft's own (body) axes have their origin at its centre
//! of mass: x forward, y to the right, z down. The ground's axes are flat
//! and do not turn: x along the heading the flight starts with, y to its
//! right, z down, so a height is `-z`.
//!
//! **Limits.** Rigid fixed-wing models at low speed (no compressibility).
//! Stall is quasi-steady: stall and spin are indicative, spins are not
//! validated. The downwash keeps the direction it was computed for: good to
//! about 15 to 20 degrees of angle of attack. The mass of the air moved with
//! the wing is left out ([`air::AirModel::moved_air`] tells how much it is).
//! No ground effect, take-off, landing roll, propeller wash or gusts.

// Matrix code indexes several arrays with one index.
#![allow(clippy::needless_range_loop)]

pub mod aero;
pub mod air;
pub mod aircraft;
pub mod body;
pub mod error;
pub mod linalg;
pub mod linear;
pub mod modes;
pub mod script;
pub mod session;
pub mod strips;
pub mod thrust;
pub mod trim;
pub mod wind;

pub use aero::from_aerodynamics;
pub use air::{AirModel, Controls, Flow, Load};
pub use aircraft::Aircraft;
pub use body::{Mass, Quat, State};
pub use error::FlightError;
pub use linalg::Complex;
pub use mitcad_airfoil::{Air, Reading, SectionData};
pub use modes::{Mode, ModeKind, Modes, find_modes};
pub use script::{Control, Script, Track, fly};
pub use session::{End, Event, FlightSession, FlightState, Start};
pub use strips::{BodyAir, Influence, Leg, Strip, StripModel};
pub use thrust::{Engine, Propeller, PropellerCurves};
pub use trim::{Trim, TrimWanted, find_trim};
pub use wind::Wind;
