// SPDX-License-Identifier: MIT
//! Impacts (mitcad#6432): the analysis in time against closed formulas and
//! published values, on meshes built in the tests. A bar hitting a wall and
//! two bars hitting each other, whole and in two bonded halves (`bars.rs`);
//! Taylor's copper bar (`taylor.rs`); an elastic ball that bounces and a
//! block stopped by friction (`motion.rs`); a hard ball on a plate, a corner
//! that yields, a plate that breaks, any number of threads and the results
//! file (`drops.rs`); what is refused (`refusals.rs`). The limits are those
//! of the crate's README.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). The ctests run each test in a process
//! of its own, so a test sets up all it needs itself.

mod bars;
mod common;
mod drops;
mod motion;
mod refusals;
#[path = "../solver/support/mod.rs"]
mod support;
mod taylor;
