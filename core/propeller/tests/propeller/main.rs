// SPDX-License-Identifier: MIT
//! The propeller's tests: closed solutions and a second formulation,
//! measured rotors and propellers, blades read off modelled ones, refusals.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups.

mod blades;
mod closed;
mod measured;
mod refusals;
mod support;
mod tn626;
