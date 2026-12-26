// SPDX-License-Identifier: MIT
//! The one replay deadline of an import with a time limit (mitcad#5892).
//!
//! An `.f3d` or `.f3z` import with a time limit runs more than one replay:
//! the documents the design refers to are imported first, each with a
//! replay of its own, and the watchdog runs a try again after the geometry
//! kernel did not return (up to nine tries). Each replay counted the whole
//! limit from its own start, so a large package imported with a limit of
//! 900 s ran for more than two hours and ended without a result. The
//! deadline is set where the import
//! of the design opened starts and is shared by every replay of it: a try
//! run again and a document imported later have the time that is left.
//! Once it is over, a replay tries no definitions: its modelling items take
//! the file's bodies, so the time after it goes to bringing those in and
//! saving the design.

use std::time::Instant;

use mitcad_model::monitor::{now, since};

/// The import's deadline: `seconds` on the import's clock
/// (`mitcad_model::monitor::now`, the clock of every time of the replay)
/// from when the import of the design opened started.
#[derive(Debug, Clone, Copy)]
pub struct ImportDeadline {
    /// When the import of the design opened started.
    started: Instant,
    /// The time limit (s).
    seconds: f64,
}

impl ImportDeadline {
    /// The deadline of `time_limit` seconds from now; none without a
    /// limit above 0 (as before, 0 or less is no limit).
    pub fn from_now(time_limit: Option<f64>) -> Option<Self> {
        time_limit
            .filter(|t| t.is_finite() && *t > 0.0)
            .map(|seconds| Self {
                started: now(),
                seconds,
            })
    }

    /// The time limit it was set with (s).
    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    /// The seconds left of it; 0 once it is over. A replay's
    /// `Options::time_limit` (its remaining items take the file's bodies
    /// once its own clock has passed it; 0: at once).
    pub fn left(&self) -> f64 {
        (self.seconds - since(self.started).as_secs_f64()).max(0.0)
    }

    /// Whether it is over.
    pub fn over(&self) -> bool {
        self.left() <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// No deadline without a limit above 0.
    #[test]
    fn no_deadline_without_a_positive_limit() {
        for limit in [
            None,
            Some(0.0),
            Some(-5.0),
            Some(f64::NAN),
            Some(f64::INFINITY),
        ] {
            assert!(ImportDeadline::from_now(limit).is_none(), "{limit:?}");
        }
        let deadline = ImportDeadline::from_now(Some(900.0)).expect("a deadline");
        assert_eq!(deadline.seconds(), 900.0);
        assert!(deadline.left() <= 900.0 && deadline.left() > 899.0);
        assert!(!deadline.over());
    }

    /// The time left goes on from the import's start for every copy of the
    /// deadline (a try run again, a document's import): it is not counted
    /// again from a later start, and once it is over a replay gets 0.
    #[test]
    fn the_time_left_is_shared_and_not_started_again() {
        mitcad_model::monitor::wall_pace_for_tests();
        // Deadlines of an import that started 100 ms ago.
        let started = now() - Duration::from_millis(100);
        let deadline = ImportDeadline {
            started,
            seconds: 60.0,
        };
        // A try run again copies the deadline: it has what is left.
        let again = deadline;
        let left = again.left();
        assert!(
            left <= 59.9,
            "the copy started the limit again: {left} s left"
        );
        assert!(left > 0.0);
        let short = ImportDeadline {
            started,
            seconds: 0.05,
        };
        let copied = short;
        assert!(short.over() && copied.over());
        assert_eq!(copied.left(), 0.0);
    }
}
