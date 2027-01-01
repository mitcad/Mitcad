// SPDX-License-Identifier: MIT
//! `mitcad-testrun`: runs a build tree's ctests one `ctest` per test,
//! measures each (wall and CPU time, peak memory of the process tree, the
//! kind of result), keeps the machine's profiles between runs, and either
//! runs the tests at a fixed parallelism (`--measure`) or schedules them by
//! a memory budget and a CPU gate (`--schedule`), on its own or through
//! the cluster's test queue (`--queue`, `--serve`). See README.md.

pub mod backtrace;
pub mod changed;
pub mod cluster;
pub mod concurrency;
pub mod corpus;
pub mod crash;
pub mod crates;
pub mod ctest;
// What loads the file server's disks (mitcad#7575), beside the queue.
#[cfg(unix)]
pub mod disk_load;
pub mod fingerprint;
pub mod gate;
pub mod limit;
pub mod macos_policy;
pub mod objects;
pub mod options;
pub mod processor;
pub mod profile;
pub mod queue;
pub mod remote;
pub mod report;
pub mod runner;
pub mod schedule;
pub mod scratch;
pub mod slow_steps;
pub mod step_node;
pub mod sys;
pub mod time_scale;
// Programs the unit tests write and then start (mitcad#5265).
#[cfg(all(test, unix))]
mod test_program;
