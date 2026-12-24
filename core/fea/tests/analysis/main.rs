// SPDX-License-Identifier: MIT
//! Phase 1's analysis tests of mitcad#3283 on meshes of boxes built in the
//! tests: the touching faces found and bodies bonded (mitcad#1335 section
//! 7.4), the iterative solver's multigrid (section 6).
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names. The ctests run each test in a process
//! of its own, so a test sets up all it needs itself.

mod blocks;
mod bonded;
mod convergence;
mod multigrid;
mod printed;
