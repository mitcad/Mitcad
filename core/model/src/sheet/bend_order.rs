// SPDX-License-Identifier: MIT
//! The order a press brake makes a sheet's bends in (mitcad#3124, Bend
//! Order).
//!
//! The bends numbered are those the bend table lists: the bends with a line
//! on the Flat Pattern. Until the order is set, it is automatic: from the
//! outside in (the bend line farthest from the middle of the blank first),
//! bends as far out one after the other by the length of their lines (the
//! shorter first), and bends alike in both by their ids, so that the order
//! is the same every time. A set order is kept with the Flat Pattern item
//! (`FlatPatternDef::bend_order`): its bends that are gone from the sheet
//! are passed over, so the others keep their order, and bends added after
//! it follow it, in their automatic order, with the next numbers.

use super::BendId;
use super::flat::{FlatBend, FlatLine, FlatPattern};

/// Distances and lengths within this are the same to the automatic order
/// (mm): the geometric tolerance of the model's sheets, so that a symmetric
/// blank's bends rank by their ids, not by rounding.
const SAME: f64 = 0.01;

/// The bends numbered: those with a line on the Flat Pattern.
fn listed(bends: &[FlatBend]) -> impl Iterator<Item = &FlatBend> {
    bends.iter().filter(|bend| !bend.centerlines.is_empty())
}

/// How far a bend line runs from a point: the distance from the point to
/// the line through it (to its start when it has no length).
fn distance(line: &FlatLine, point: [f64; 2]) -> f64 {
    let d = [line.end[0] - line.start[0], line.end[1] - line.start[1]];
    let r = [point[0] - line.start[0], point[1] - line.start[1]];
    let length = d[0].hypot(d[1]);
    if length <= f64::EPSILON {
        return r[0].hypot(r[1]);
    }
    (d[0] * r[1] - d[1] * r[0]).abs() / length
}

fn length(line: &FlatLine) -> f64 {
    (line.end[0] - line.start[0]).hypot(line.end[1] - line.start[1])
}

/// The middle of the bends' lines, for a blank without an outline.
fn middle_of_lines(bends: &[FlatBend]) -> [f64; 2] {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for line in listed(bends).flat_map(|bend| &bend.centerlines) {
        for p in [line.start, line.end] {
            for i in 0..2 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
    }
    if min[0].is_finite() && max[0].is_finite() {
        [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]
    } else {
        [0.0, 0.0]
    }
}

/// The automatic order of the bends of a blank whose middle is `middle`
/// (flat coordinates): from the outside in, then the shorter first, then
/// by id.
pub fn automatic(bends: &[FlatBend], middle: [f64; 2]) -> Vec<BendId> {
    let steps = |value: f64| {
        if value.is_finite() {
            (value / SAME).round() as i64
        } else {
            0
        }
    };
    let mut keyed: Vec<(i64, i64, BendId)> = listed(bends)
        .map(|bend| {
            let out = bend
                .centerlines
                .iter()
                .map(|line| distance(line, middle))
                .fold(0.0, f64::max);
            let long: f64 = bend.centerlines.iter().map(length).sum();
            (-steps(out), steps(long), bend.bend)
        })
        .collect();
    keyed.sort();
    keyed.into_iter().map(|(_, _, bend)| bend).collect()
}

/// The order in force: the set order's bends that the sheet still has, in
/// their order, then the others in their automatic order. Empty `set`:
/// the automatic order.
pub fn numbered(bends: &[FlatBend], set: &[BendId], middle: [f64; 2]) -> Vec<BendId> {
    let automatic = automatic(bends, middle);
    let mut order: Vec<BendId> = Vec::with_capacity(automatic.len());
    for bend in set {
        if automatic.contains(bend) && !order.contains(bend) {
            order.push(*bend);
        }
    }
    for bend in automatic {
        if !order.contains(&bend) {
            order.push(bend);
        }
    }
    order
}

/// The order in force of a Flat Pattern's bends with the order `set`
/// (empty: automatic), the middle of the blank its outline's.
pub fn of_pattern<S>(pattern: &FlatPattern<S>, set: &[BendId]) -> Vec<BendId> {
    let middle = pattern
        .bounds()
        .filter(|(min, max)| min.iter().chain(max).all(|v| v.is_finite()))
        .map_or_else(
            || middle_of_lines(&pattern.bends),
            |(min, max)| [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0],
        );
    numbered(&pattern.bends, set, middle)
}

/// Why bends cannot be numbered so, in words (no ids: the person picked
/// them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// A pick is no bend with a line on the Flat Pattern.
    NotABend,
    /// A bend is picked twice.
    Twice,
    /// The first number leaves the picked bends no room: the sheet's
    /// bends are numbered up to `bends`, so the first number is from 1 to
    /// `last`.
    Number { bends: usize, last: usize },
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotABend => f.write_str(
                "a picked bend has no bend line on the Flat Pattern; pick bends of this sheet",
            ),
            Self::Twice => f.write_str("a bend is picked twice; pick each bend once"),
            Self::Number { bends, last } => write!(
                f,
                "the first number of the picked bends is from 1 to {last}: the sheet's bends are \
                 numbered up to {bends}"
            ),
        }
    }
}

/// The order in which `picked` bends, in the order they were picked, take
/// the numbers from `first` (1 for the first bend) on, and the others keep
/// their order around them: picking every bend in turn from 1 orders them
/// all, picking one bend with a number moves it there.
pub fn reordered(
    current: &[BendId],
    picked: &[BendId],
    first: usize,
) -> Result<Vec<BendId>, Refusal> {
    for (i, bend) in picked.iter().enumerate() {
        if !current.contains(bend) {
            return Err(Refusal::NotABend);
        }
        if picked[..i].contains(bend) {
            return Err(Refusal::Twice);
        }
    }
    let last = current.len() + 1 - picked.len().min(current.len());
    if first == 0 || first > last {
        return Err(Refusal::Number {
            bends: current.len(),
            last,
        });
    }
    let others: Vec<BendId> = current
        .iter()
        .filter(|bend| !picked.contains(*bend))
        .copied()
        .collect();
    // `first` is at most `last`, so the others have room before it.
    let (before, after) = others.split_at(first - 1);
    Ok([before, picked, after].concat())
}
