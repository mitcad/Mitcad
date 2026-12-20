// SPDX-License-Identifier: MIT
//! The time scale of a slower machine for the tests (mitcad#2683).
//!
//! `MITCAD_TEST_TIME_SCALE`, a whole number from 1 to 100 (1 when unset or
//! empty), says how many times longer than on the usual machines the tests
//! may take on the machine that runs them. A test that checks its own speed
//! checks against its limit times this factor ([`assert_within`],
//! [`limit`]), so that a slower machine's full check does not fail on its
//! speed alone; the failure message says which limit applied. With the
//! variable unset every limit is as written.
//!
//! The same factor scales the ctests' timeouts (cmake/TestTimeScale.cmake,
//! when the build is configured), the corpus children's time limit
//! (core/tests/parallel_runs.cpp) and the limits of tools/check-all.sh
//! (tools/test-time-scale.sh); the C++ tests read it through
//! tools/test-bundle/test_time_scale.hpp, which parses it the same way.
//!
//! The code is in `test_time.rs`: a file whose name starts with `test`,
//! which the model messages' scan (tools/translations) leaves out, so that
//! the helper's texts for the tests' logs are no model message templates.

//!
//! A speed check of work done on the test's own thread measures that
//! thread's processor time with [`ThreadClock`] (`test_thread_clock.rs`,
//! mitcad#4671), so that a loaded machine's waits for a processor do not
//! count; the wall time stays for work spread over threads.
//!
//! The process's processor time, all its threads together
//! ([`process_cpu_time`], `test_process_clock.rs`, mitcad#5512), times the
//! steps of `mitcad-cli run --timings` beside their wall time, so that a
//! timing test can tell a step's own work from its waits for a processor.

mod test_process_clock;
mod test_thread_clock;
mod test_time;

pub use test_process_clock::*;
pub use test_thread_clock::*;
pub use test_time::*;
