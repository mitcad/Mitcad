// SPDX-License-Identifier: MIT
//! Phase 5's tests (mitcad#1335 sections 11 and 16, mitcad#3279): the
//! nonlinear analysis against analytic values on meshes built in the
//! tests: a bar in tension past yield (bilinear hardening, small and large
//! displacements), a cantilever with a large tip rotation against the
//! elastica, the load steps' halving and the plain message when the load
//! cannot be carried, the follower pressure, moments and loads on an arm
//! that turn with their faces, and the results file.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names. The ctests run each test in a process
//! of its own, so a test sets up all it needs itself.

mod bar;
mod carried;
mod common;
mod elastica;
mod pin;
mod steps;
#[path = "../solver/support/mod.rs"]
mod support;
