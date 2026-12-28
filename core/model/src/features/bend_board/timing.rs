// SPDX-License-Identifier: MIT
//! Where a Bend Board's evaluation spends its time, as one line on standard
//! error with `MITCAD_LOG_TIMING` (mitcad#7177): the feature's own `Timing
//! evaluate` line does not say whether the splits at the hinges, each of
//! the whole rest of the board, or the union of its pieces take it.

use std::io::Write as _;
use std::time::{Duration, Instant};

use crate::ids::FeatureUid;

/// The parts of an evaluation, in the order of the line.
#[derive(Debug, Clone, Copy)]
pub(super) enum Part {
    /// The Kerf Cuts carried to where the board is, and whether each kerf
    /// is still in its place.
    Hinges,
    /// The kernel's splits of the board.
    Splits,
    /// On which side of its hinge each piece of a split lies.
    Sides,
    /// The segments moved to their places.
    Moves,
    /// The wood turned under the kerfs.
    Wedges,
    /// The union of the segments and that wood.
    Union,
    /// The solids counted, and the board on both sides of the bends before.
    Rest,
}

/// One whole line on standard error, written at once, as the features'
/// timing lines (`recompute.rs`, mitcad#2673). (A log: the translations'
/// message scan passes its text by.)
macro_rules! stderr_line {
    ($($arg:tt)*) => {{
        let mut text = format!($($arg)*);
        text.push('\n');
        let _ = std::io::stderr().lock().write_all(text.as_bytes());
    }};
}

/// The parts by their names, in the order of [`Part`].
const NAMES: [&str; 7] = [
    "hinges", "splits", "sides", "moves", "wedges", "union", "rest",
];

/// The time each part took so far; nothing is timed without the variable.
pub(super) struct Timing {
    /// When the part in hand began; None: not asked for.
    since: Option<Instant>,
    times: [Duration; NAMES.len()],
}

impl Timing {
    pub fn start() -> Self {
        Self {
            since: crate::recompute::log_timing().then(Instant::now),
            times: Default::default(),
        }
    }

    /// What was done since the last call (or the start) was `part`.
    pub fn done(&mut self, part: Part) {
        if let Some(since) = &mut self.since {
            let now = Instant::now();
            self.times[part as usize] += now - *since;
            *since = now;
        }
    }

    /// Writes the line, at once as the features' evaluation times are
    /// (mitcad#2673).
    pub fn log(&self, uid: FeatureUid, hinges: usize, shapes: usize) {
        if self.since.is_some() {
            let parts = self.parts();
            stderr_line!("Timing bend board {uid}: {hinges} hinges, {shapes} united: {parts}");
        }
    }

    fn parts(&self) -> String {
        let parts: Vec<String> = NAMES
            .iter()
            .zip(&self.times)
            .map(|(name, time)| format!("{name} {:.2} ms", time.as_secs_f64() * 1e3))
            .collect();
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_are_named_in_their_order_with_their_times() {
        let mut timing = Timing {
            since: Some(Instant::now()),
            times: Default::default(),
        };
        for part in [
            Part::Hinges,
            Part::Splits,
            Part::Sides,
            Part::Moves,
            Part::Wedges,
            Part::Union,
            Part::Rest,
        ] {
            timing.times[part as usize] = Duration::from_micros(1500 * (part as u64 + 1));
        }
        assert_eq!(
            timing.parts(),
            "hinges 1.50 ms, splits 3.00 ms, sides 4.50 ms, moves 6.00 ms, \
             wedges 7.50 ms, union 9.00 ms, rest 10.50 ms"
        );
        // A part done twice adds up.
        timing.done(Part::Splits);
        timing.done(Part::Splits);
        assert!(timing.times[Part::Splits as usize] >= Duration::from_micros(3000));
    }

    #[test]
    fn nothing_is_timed_when_not_asked_for() {
        let mut timing = Timing {
            since: None,
            times: Default::default(),
        };
        timing.done(Part::Union);
        assert_eq!(timing.times, [Duration::ZERO; NAMES.len()]);
    }
}
