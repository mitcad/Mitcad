// SPDX-License-Identifier: MIT
//! The aircraft solver's tests: closed solutions, a textbook's swept wing,
//! measured wings, whole aircraft, any flight of a solved one, which mass to
//! move, refusals.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups.

mod advice;
mod aircraft;
mod closed;
mod common;
mod live;
mod loft;
mod measured;
mod reading;
mod refusals;
mod tapered;
