// SPDX-License-Identifier: MIT
//! The runner run on build trees of its own: ctest, the runner's program
//! and what they write.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups. The ctests run each test in a process of its
//! own (core/cargo-tests.cmake), so a test sets up all it needs itself,
//! with the helpers of `tree`.

mod build_gate;
mod built_beside;
mod cluster_nodes;
mod cluster_off;
mod crates_early;
mod crates_failed;
mod extra_slow;
mod failed_setup;
mod kept_log;
mod queue;
mod step_node;
mod time_limit;
mod time_scale;
mod tree;
