// SPDX-License-Identifier: MIT
//! Phase 3's tests (mitcad#3277, mitcad#1335 section 9): steady-state heat
//! conduction and thermal stress against closed-form solutions, on
//! structured tet10 meshes built in the test (no mesher, no kernel).
//!
//! One test binary, the files of this folder its modules (mitcad#2496): a
//! new test file here is declared below in the order of the names.

mod conduction;
mod contacts;
mod mesh;
mod thermal_stress;
mod transient;
