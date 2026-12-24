// SPDX-License-Identifier: MIT
//! The analysis mesher's tests: bodies meshed from surfaces the tests
//! build, the solver on generated meshes (static and heat conduction), and
//! FieldCraft's verification cases on our solver.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups. The ctests run each test in a process of its
//! own (core/cargo-tests.cmake), so a test sets up all it needs itself.

mod bends;
mod diagnosis;
mod heat_bodies;
mod mesh_bodies;
mod sheets;
mod support;
mod surface_sizing;
mod vendored;
mod verification;
