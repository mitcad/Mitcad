// SPDX-License-Identifier: MIT
//! The acoustics of a loudspeaker (mitcad#7998): our own calculations, from
//! papers and textbooks, with no OCCT, no kernel and no model types. Meshes
//! come in as plain arrays with a group for each face; results are plain
//! numbers.
//!
//! | Section | Module | |
//! |---|---|---|
//! | A | [`driver`], [`files`] | a driver's values from either side, `.wdr`, `.frd`, `.zma` |
//! | B | [`response`], [`alignment`] | the box as a circuit, at once; volumes and tunings to suggest |
//! | C | [`cavity`] | the air inside by finite elements, the walls by their modes, both coupled |
//! | D | [`radiation`] | the sound outside by boundary elements |
//! | E | [`crossover`] | filters, the sum of the ways, a fit to a target, values that are sold |
//!
//! Units are SI: m, kg, s, N, Pa, V, Ω, Hz. Amplitudes are phasors of a
//! time that runs as `e^{+jωt}` and rms, so that a wave going out is
//! `e^{−jkr}/r`. The crate's README has an example of each section and says
//! which commit fixed the interface.

// Dense matrix and element code indexes several arrays with one index.
#![allow(clippy::needless_range_loop)]

pub mod air;
pub mod alignment;
pub mod cavity;
pub mod control;
pub mod crossover;
pub mod curve;
pub mod driver;
pub mod error;
pub mod files;
pub mod radiation;
pub mod response;
pub mod surface;

mod dense;
mod material;
mod threads;
mod vector;

/// A complex number.
pub type Complex = num_complex::Complex64;

pub use air::{Air, REFERENCE_PRESSURE, decibels, frequencies, level, unwrapped_phase};
pub use alignment::{Alignment, AlignmentKind, alignments};
pub use cavity::{
    Absorber, AirFace, AirMesh, AirModes, Cavity, CavityChannel, CavityDriver, CavityInput,
    CavityRadiator, CavityResponse, Meeting, Mouth, OpenMode, Opening, air_modes,
};
pub use control::{Control, Progress};
pub use curve::Curve;
pub use driver::{
    Completed, Contradiction, Driver, DriverValues, PassiveRadiator, Quantity, complete,
};
pub use error::AcousticsError;
pub use material::{EqualFluid, miki, usual};
pub use radiation::{
    Compute, FrequencyResult, Method, Motion, Plane, RadiationProblem, RadiationResults,
    RadiationSettings, SurfaceSolution, Symmetry, solve_radiation,
};
pub use response::{
    BoxModel, Chamber, ChamberLosses, Channel, ChannelResponse, Filling, LOUD_PORT, Limit, Loudest,
    MountedDriver, MountedRadiator, Mover, Port, PortEnd, Response, Side, Space, Tuning,
    USUAL_PORT_Q, Wiring,
};
pub use surface::{Surface, WallMode, Walls};
pub use vector::Vector;
