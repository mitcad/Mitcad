// SPDX-License-Identifier: MIT
//! The evaluated wing's tests: sections, split panels, wingtips, the faces'
//! closing, refusals.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared below
//! in the order of the names; a file no binary declares fails
//! repo.rust-test-groups.

mod aligned;
mod elliptical;
mod guided;
mod refusals;
mod sections;
mod shells;
mod split;
mod support;
mod tips;
mod transitions;
mod winglets;
