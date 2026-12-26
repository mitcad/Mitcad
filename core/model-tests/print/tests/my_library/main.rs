// SPDX-License-Identifier: MIT
//! The tests that set My library, the user's print library, which is one
//! for the whole process (`set_user_library`): a binary apart from the
//! crate's other tests, which run in one process and read it.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups. The ctests run each test in a process of its
//! own (core/cargo-tests.cmake), so a test sets up all it needs itself.

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod refresh_presets;
