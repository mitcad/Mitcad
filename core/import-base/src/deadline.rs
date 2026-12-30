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
    /// The seconds from the start after which it is over: the limit, or
    /// less for a part of the import ([`ImportDeadline::share`]).
    over_after: f64,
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
                over_after: seconds,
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
        (self.over_after - since(self.started).as_secs_f64()).max(0.0)
    }

    /// The deadline of a part of the import that may take `share` (0 to 1)
    /// of the time left now, the rest being for what comes after it
    /// (mitcad#6827: the documents a design refers to are imported before
    /// its timeline, and took all the time a large package's reading had
    /// left, so that every item of the design itself fell back). It is told
    /// as the import's limit.
    pub fn share(&self, share: f64) -> Self {
        let kept = self.left() * (1.0 - share.clamp(0.0, 1.0));
        Self {
            over_after: self.over_after - kept,
            ..*self
        }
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
            over_after: 60.0,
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
            over_after: 0.05,
        };
        let copied = short;
        assert!(short.over() && copied.over());
        assert_eq!(copied.left(), 0.0);
    }

    /// The part for the documents ends before the import's own limit and
    /// leaves the rest to the design, a part of that part likewise; it
    /// still tells the limit the user gave, and nothing is left of one
    /// that is over.
    #[test]
    fn a_share_leaves_the_rest_to_the_design() {
        mitcad_model::monitor::wall_pace_for_tests();
        let whole = ImportDeadline::from_now(Some(1000.0)).unwrap();
        let part = whole.share(0.5);
        let inner = part.share(0.5);
        assert!((495.0..=500.0).contains(&part.left()), "{}", part.left());
        assert!((245.0..=250.0).contains(&inner.left()), "{}", inner.left());
        assert!(whole.left() > 990.0);
        assert_eq!(part.seconds(), 1000.0);
        let over = ImportDeadline {
            started: now() - Duration::from_millis(100),
            seconds: 0.05,
            over_after: 0.05,
        };
        assert!(over.share(0.5).over());
    }
}
