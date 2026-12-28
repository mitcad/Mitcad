// SPDX-License-Identifier: MIT
//! Phase 4's verification tests of mitcad#3278 (mitcad#1335 sections 10
//! and 16): contacts that open, close and slide, and bolt preload, on
//! meshes built in the tests: Hertz's cylinder on a plane, a block sliding
//! with friction, a bolted joint's preload against the bolt's and the
//! joint's stiffness (a bolt body and a bolt connector), what the contacts
//! refuse and the results file.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names. The ctests run each test in a process
//! of its own, so a test sets up all it needs itself.

// The bonded contacts' box meshes; not every helper is used here.
#[allow(dead_code)]
#[path = "../analysis/blocks.rs"]
mod blocks;
mod bolted;
mod bolted_friction;
mod disc;
mod friction;
mod hertz;
mod refusals;
mod setup;
