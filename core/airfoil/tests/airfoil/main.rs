// SPDX-License-Identifier: MIT
//! The section data's tests: the outline and thin airfoil theory, cuts of
//! triangulations, the curves over every angle, the estimate against
//! measured airfoils, the trained model, the air.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups.

mod air;
mod cuts;
mod measured;
mod outlines;
mod polars;
mod sections;
mod trained;
