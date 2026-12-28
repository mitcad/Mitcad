// SPDX-License-Identifier: MIT
//! What flows through pipework, from the flow data of its components
//! (mitcad#7193; the format is in `docs/libraries.md`, *Flow data*).
//!
//! - [`Block`] reads an **evaluated** flow block: numbers and inline points
//!   only, as the model's `flow_data` query gives it. A path, junction or
//!   store with something this version does not know is kept as not
//!   calculated, with why.
//! - [`Network`] is a small reference calculation: parts joined at their
//!   ends, pressures held and flows fed at ends, each part in its
//!   [`State`]. It proves that the format holds what a calculation needs,
//!   and refuses ([`Refusal`]) to give a number where data are missing.
//! - [`Fluid`] gives a liquid's or air's density, viscosity and specific
//!   heat at a temperature.
//!
//! Units are the format's: mm, m³/h, kPa gauge, metres of head, W, rpm, °C,
//! kg/m³, mm²/s; specific heat in kJ/(kg K), heat in kW, heights in metres.
//! Pressures are total pressures. Nothing here has texts for users: the
//! crate has no command and no user interface.

mod block;
mod curve;
mod fluid;
mod laws;
mod network;
mod tee;

pub use block::{
    Block, Coefficient, End, Junction, Kv, KvPlace, Law, Local, Loss, Mover, Path, Points,
    Position, Reference, Rise, Setting, SettingKind, Store, StoreKind, Way,
};
pub use curve::Curve;
pub use fluid::{Fluid, Medium};
pub use laws::{Duty, State, Unknown, drop_at, flow_at_velocity, velocity};
pub use network::{Answer, At, Network, PartId, Refusal};

/// Standard gravity, m/s².
pub const GRAVITY: f64 = 9.80665;
