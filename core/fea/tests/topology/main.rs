// SPDX-License-Identifier: MIT
//! Phase 7's tests (mitcad#1335 sections 13 and 16, mitcad#3281): the
//! topology optimisation on meshes built in the tests: the MBB beam and the
//! cantilever of the SIMP papers, a bar against its exact optimum with the
//! error falling as the voxels shrink, the manufacturing constraints, the
//! refusals and the results file.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names. The ctests run each test in a process
//! of its own, so a test sets up all it needs itself.

mod bar;
mod benchmarks;
mod common;
mod constraints;
mod infill;
mod refusals;
#[path = "../solver/support/mod.rs"]
mod support;
