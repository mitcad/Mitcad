// SPDX-License-Identifier: MIT
//! The posts' programs run through the controllers' own code, or, for a
//! controller whose code is not open, through a model of it written from
//! its manual (`haas_classic.rs`).
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups. The ctests run each test in a process of its
//! own (core/cargo-tests.cmake), so a test sets up all it needs itself.

mod controller_sim;
mod haas_classic;
mod linuxcnc_lathe_sim;
mod linuxcnc_mill_sim;
mod linuxcnc_vcarve_sim;
mod sheet_cut_sim;
