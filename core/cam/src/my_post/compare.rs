// SPDX-License-Identifier: MIT
//! The changed lines between two programs (mitcad#2838): what a repeat
//! post writes differently from the program posted before, line by line,
//! for the comparison Post Process shows before writing.
//!
//! The lines both share at the start and at the end are left aside; the
//! rest is compared by its longest common subsequence where that is small
//! enough to compute (at most [`MAX_CELLS`] pairs of lines), else it is
//! one change. At most [`MAX_SHOWN`] lines are carried in the changes; the
//! counts are always whole.

use serde::Serialize;

/// The most pairs of lines compared one by one.
pub const MAX_CELLS: usize = 4_000_000;
/// The most lines the changes carry.
pub const MAX_SHOWN: usize = 2000;

/// A run of changed lines: lines of the earlier program replaced by lines
/// of the new one (either may be empty).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LineChange {
    /// The first line of the run in the earlier program and in the new one
    /// (1-based, as an editor counts them).
    pub old_line: usize,
    pub new_line: usize,
    pub old: Vec<String>,
    pub new: Vec<String>,
}

/// The changes between two programs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Comparison {
    /// The lines that changed: per run, the longer of its two sides.
    pub changed: usize,
    /// Lines of the earlier program not in the new one, and new lines.
    pub removed: usize,
    pub added: usize,
    pub changes: Vec<LineChange>,
    /// Whether the changes carry every changed line ([`MAX_SHOWN`]).
    pub complete: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Same,
    Removed,
    Added,
}

/// The changed lines from `old` to `new`.
pub fn compare_lines(old: &str, new: &str) -> Comparison {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let a_mid = &a[prefix..a.len() - suffix];
    let b_mid = &b[prefix..b.len() - suffix];
    let steps = if a_mid.is_empty() || b_mid.is_empty() {
        let mut steps = vec![Step::Removed; a_mid.len()];
        steps.extend(vec![Step::Added; b_mid.len()]);
        steps
    } else if (a_mid.len() + 1).saturating_mul(b_mid.len() + 1) <= MAX_CELLS {
        lcs_steps(a_mid, b_mid)
    } else {
        let mut steps = vec![Step::Removed; a_mid.len()];
        steps.extend(vec![Step::Added; b_mid.len()]);
        steps
    };
    let mut result = Comparison {
        complete: true,
        ..Comparison::default()
    };
    let (mut i, mut j) = (prefix, prefix);
    let mut shown = 0usize;
    // The run being read, with its whole counts of removed and added lines.
    let mut run: Option<(LineChange, usize, usize)> = None;
    for step in steps {
        if step == Step::Same {
            close(&mut run, &mut result);
            i += 1;
            j += 1;
            continue;
        }
        let (change, removed, added) = run.get_or_insert_with(|| {
            (
                LineChange {
                    old_line: i + 1,
                    new_line: j + 1,
                    old: Vec::new(),
                    new: Vec::new(),
                },
                0,
                0,
            )
        });
        let (line, side) = if step == Step::Removed {
            *removed += 1;
            i += 1;
            (a[i - 1], &mut change.old)
        } else {
            *added += 1;
            j += 1;
            (b[j - 1], &mut change.new)
        };
        if shown < MAX_SHOWN {
            side.push(line.to_owned());
            shown += 1;
        } else {
            result.complete = false;
        }
    }
    close(&mut run, &mut result);
    result
}

/// Ends a run of changed lines: counted, and kept when it carries lines.
fn close(run: &mut Option<(LineChange, usize, usize)>, result: &mut Comparison) {
    if let Some((change, removed, added)) = run.take() {
        result.removed += removed;
        result.added += added;
        result.changed += removed.max(added);
        if !change.old.is_empty() || !change.new.is_empty() {
            result.changes.push(change);
        }
    }
}

/// The steps from `a` to `b` along their longest common subsequence.
fn lcs_steps(a: &[&str], b: &[&str]) -> Vec<Step> {
    let (n, m) = (a.len(), b.len());
    let width = m + 1;
    // lengths[i * width + j]: the longest common subsequence of a[i..] and
    // b[j..].
    let mut lengths = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lengths[i * width + j] = if a[i] == b[j] {
                lengths[(i + 1) * width + j + 1] + 1
            } else {
                lengths[(i + 1) * width + j].max(lengths[i * width + j + 1])
            };
        }
    }
    let mut steps = Vec::with_capacity(n + m);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            steps.push(Step::Same);
            i += 1;
            j += 1;
        } else if lengths[(i + 1) * width + j] >= lengths[i * width + j + 1] {
            steps.push(Step::Removed);
            i += 1;
        } else {
            steps.push(Step::Added);
            j += 1;
        }
    }
    steps.extend(std::iter::repeat_n(Step::Removed, n - i));
    steps.extend(std::iter::repeat_n(Step::Added, m - j));
    steps
}
