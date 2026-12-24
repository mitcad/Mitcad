// SPDX-License-Identifier: MIT
//! Rainflow counting (mitcad#6150): a load history taken apart into the
//! cycles that do its damage, after ASTM E1049-85, "Standard Practices for
//! Cycle Counting in Fatigue Analysis": section 5.4.4 for a history that
//! happens once, 5.4.5 for one that repeats.

/// A cycle found in a history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CountedCycle {
    /// The highest less the lowest value.
    pub range: f64,
    /// Halfway between them.
    pub mean: f64,
    /// 1, or 0.5 for half a cycle.
    pub count: f64,
}

impl CountedCycle {
    fn between(a: f64, b: f64, count: f64) -> Self {
        Self {
            range: (a - b).abs(),
            mean: 0.5 * (a + b),
            count,
        }
    }
}

/// The history's turning points: its first and last value and each peak and
/// valley between them; equal values in a row once.
pub fn reversals(history: &[f64]) -> Vec<f64> {
    let mut found: Vec<f64> = Vec::new();
    for &value in history {
        match found[..] {
            [.., last] if last == value => {}
            // On in the same direction: the turning point moves.
            [.., before, last] if (last > before) == (value > last) => {
                let end = found.len() - 1;
                found[end] = value;
            }
            _ => found.push(value),
        }
    }
    found
}

/// The cycles of a history that happens once (5.4.4): what is left at the
/// end, and each range that holds the start, count as half cycles.
pub fn rainflow(history: &[f64]) -> Vec<CountedCycle> {
    let mut cycles = Vec::new();
    let mut open: Vec<f64> = Vec::new();
    for value in reversals(history) {
        open.push(value);
        while let [.., a, b, c] = open[..] {
            let (y, x) = ((a - b).abs(), (b - c).abs());
            if x < y {
                break;
            }
            let end = open.len();
            if end == 3 {
                // Y holds the start: half a cycle, and the start moves on.
                cycles.push(CountedCycle::between(a, b, 0.5));
                open.remove(0);
            } else {
                cycles.push(CountedCycle::between(a, b, 1.0));
                open.drain(end - 3..end - 1);
            }
        }
    }
    cycles.extend(
        open.windows(2)
            .map(|pair| CountedCycle::between(pair[0], pair[1], 0.5)),
    );
    cycles
}

/// The cycles of one pass of a history that repeats (5.4.5): started at its
/// highest value and closed there again, it has whole cycles only, and the
/// largest of them reaches from its highest value to its lowest.
pub fn rainflow_repeating(history: &[f64]) -> Vec<CountedCycle> {
    let turns = reversals(history);
    let Some(top) = (0..turns.len()).max_by(|&a, &b| turns[a].total_cmp(&turns[b])) else {
        return Vec::new();
    };
    // From the highest value round to itself; the joint of the end and the
    // start may be no turning point.
    let mut round: Vec<f64> = turns[top..].iter().chain(&turns[..top]).copied().collect();
    round.push(turns[top]);
    let mut cycles = Vec::new();
    let mut open: Vec<f64> = Vec::new();
    for value in reversals(&round) {
        open.push(value);
        while let [.., a, b, c] = open[..] {
            if (b - c).abs() < (a - b).abs() {
                break;
            }
            cycles.push(CountedCycle::between(a, b, 1.0));
            let end = open.len();
            open.drain(end - 3..end - 1);
        }
    }
    cycles
}
