// SPDX-License-Identifier: MIT
//! The solver's tests: static, modal and buckling analyses against
//! closed-form solutions and the results file, probes and VTK file.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups. The ctests run each test in a process of its
//! own (core/cargo-tests.cmake), so a test sets up all it needs itself.

mod applied_loads;
mod conditions;
mod eigen_analysis;
mod gmres;
mod gpu_backend;
mod loads_along;
mod results_io;
mod sparse_direct;
mod static_analysis;
mod support;
mod vibration;
