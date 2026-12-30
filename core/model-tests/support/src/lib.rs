// SPDX-License-Identifier: MIT
//! Fixtures the model's test crates share (mitcad#777) that need the JSON
//! api, so they cannot live in the model's `test_support`: BUILD's test
//! library of synthetic parts, a library of valves with a joint
//! (mitcad#7319), a steel frame of the test library's tubes (mitcad#7286),
//! and the api compiled once for the mock kernel for every test crate
//! (mitcad#2867).

pub mod api;
pub mod steel;
pub mod test_library;
pub mod valves;
