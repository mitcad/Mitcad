// SPDX-License-Identifier: MIT
//! The wing structure's tests: the ribs' places and keys, their outlines,
//! the spars' members, the openings and the checks.
//!
//! The expected numbers are closed formulas, NACA's own polynomial in
//! `support`, or say where they come from; never this crate's curves.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared below
//! in the order of the names; a file no binary declares fails
//! repo.rust-test-groups.

mod checks;
mod elliptical;
mod envelope;
mod joints;
mod keys;
mod layout;
mod openings;
mod skins;
mod spars;
mod support;
