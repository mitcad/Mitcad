// SPDX-License-Identifier: MIT
//! Phase 6's tests (mitcad#1335 section 12, mitcad#3280): cross-section
//! properties, beam frames, plates under pressure and mixed models of
//! beams, shells and solids, against closed-form solutions, each with a
//! convergence check where the result depends on a mesh.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups. The ctests run each test in a process of its
//! own (core/cargo-tests.cmake), so a test sets up all it needs itself.

mod common;
mod conditions;
mod frames;
mod held;
mod mixed;
mod plates;
mod sections;
#[path = "../solver/support/mod.rs"]
mod support;
