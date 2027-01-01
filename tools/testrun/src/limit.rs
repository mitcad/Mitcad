// SPDX-License-Identifier: MIT
//! A test's time limit on a full node (W-144, README.md "A time limit under
//! load"): with more tests on a node than processors a test takes longer
//! without doing more, so the time it waited for a processor does not count.
//! The side that starts the test's ctest keeps the limit (`TimeLimit`; the
//! runner here, `remote::run_job` on a node), as ctest itself stops a test by
//! the clock alone: ctest's own limit is raised above it (`of_ctest`,
//! `ctest::own_test_dir`).

use std::path::Path;

use crate::ctest;
use crate::runner::GRACE;

/// The most a test may take by the clock, however long it waited: this many
/// times its limit.
pub const MOST: f64 = 3.0;
/// How long after `MOST` times the limit ctest stops the test itself, should
/// the side that keeps the limit not have done so, seconds.
const CTEST_AFTER: f64 = 60.0;

/// Whether a test that has run `ran` seconds by the clock and `waited` of them
/// for a processor is over its `limit`. One that hangs asleep waits for none,
/// so it is stopped at its limit.
pub fn over(limit: f64, ran: f64, waited: f64) -> bool {
    ran - waited.max(0.0) >= limit || ran >= MOST * limit
}

/// ctest's own limit of a test whose limit is kept here.
pub fn of_ctest(limit: f64) -> f64 {
    MOST * limit + CTEST_AFTER
}

/// When the runner gives up a test whose limit is kept here or on its node,
/// seconds after its start: no answer has come by then.
pub fn given_up(limit: f64) -> f64 {
    MOST * limit + GRACE
}

/// The time limit of a running test.
#[derive(Clone, Copy, Debug)]
pub struct TimeLimit {
    seconds: f64,
    /// When ctest had read the build tree and started the test itself,
    /// seconds from ctest's own start: its limit counts from there.
    begun: Option<f64>,
}

impl TimeLimit {
    pub fn new(seconds: f64) -> TimeLimit {
        TimeLimit {
            seconds,
            begun: None,
        }
    }

    /// The limit of a command that is no ctest: it counts from its start.
    pub fn of_command(seconds: f64) -> TimeLimit {
        TimeLimit {
            seconds,
            begun: Some(0.0),
        }
    }

    /// Whether the test is over its limit, `wall` seconds after its ctest's
    /// start, having `waited` for a processor; `log`: ctest's output. A ctest
    /// that never starts the test gets `GRACE` more.
    pub fn over(&mut self, wall: f64, waited: f64, log: &Path) -> bool {
        if self.begun.is_none() && ctest::has_started(log) {
            self.begun = Some(wall);
        }
        match self.begun {
            Some(begun) => over(self.seconds, wall - begun, waited),
            None => wall >= self.seconds + GRACE,
        }
    }
}

/// The note of a test stopped at its `limit` after `wall` seconds, `waited` of
/// them for a processor.
pub fn stopped_note(limit: f64, wall: f64, waited: f64) -> String {
    let waited = waited.min(wall);
    if waited < 1.0 {
        format!("stopped at its time limit of {limit:.0} s")
    } else if wall >= MOST * limit {
        format!(
            "stopped at {MOST:.0} times its time limit of {limit:.0} s; it waited {waited:.0} s for a processor"
        )
    } else {
        format!(
            "stopped at its time limit of {limit:.0} s, {waited:.0} s in which it waited for a processor not counted"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_for_a_processor_does_not_count_up_to_three_times_the_limit() {
        // A test of 60 s that takes twice its time on a full node.
        assert!(!over(60.0, 100.0, 50.0));
        assert!(over(60.0, 110.0, 50.0));
        // Asleep it waits for no processor: stopped as by the clock.
        assert!(!over(60.0, 59.9, 0.0));
        assert!(over(60.0, 60.0, 0.0));
        // Whatever it waited, three times the limit is the end.
        assert!(!over(60.0, 179.9, 179.0));
        assert!(over(60.0, 180.0, 179.0));
        // ctest and the runner's last resort come after that.
        assert!(of_ctest(60.0) > 180.0 && given_up(60.0) > of_ctest(60.0));
    }

    #[test]
    fn the_limit_counts_from_the_tests_own_start() {
        let log = std::env::temp_dir().join(format!("mitcad-testrun-limit-{}", std::process::id()));
        std::fs::write(&log, "Test project /b\nConstructing a list of tests\n").unwrap();
        let mut limit = TimeLimit::new(2.0);
        // ctest still reads a large build tree.
        assert!(!limit.over(5.0, 0.0, &log));
        std::fs::write(&log, "Test project /b\ntest 7\n    Start 7: x.y\n\n").unwrap();
        assert!(!limit.over(6.0, 0.0, &log));
        assert!(!limit.over(7.9, 0.0, &log));
        assert!(limit.over(8.0, 0.0, &log));
        std::fs::remove_file(&log).unwrap();
    }
}
