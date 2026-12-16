// SPDX-License-Identifier: MIT
//! Toolpath patterns (PT1, `~/Documents/MitCad/designs/MitCad toolpath
//! patterns - plan.md`): several parts from one program. A pattern copies
//! a run of operations (its members) to more places of the setup's work
//! XY, Linear (along a direction) or Grid (along two). Copy 1 is the
//! members as they are; copy `k` is them shifted. Only the program's
//! expansion makes the copies, so an edited operation changes every copy.
//!
//! The copies are cut **By tool** (each member on every copy before the
//! next member: one tool change per member) or **By part** (every member
//! on one copy before the next copy). Between two copies cut with the same
//! tool the tool goes straight up to the safe height, across, and down by
//! the copy's own first move, so no rapid runs at a lower height over a
//! copy (assume nothing of it was cut).
//!
//! Output: the moves shifted in the setup's work offset (the default), or
//! a work offset per copy (G54 for copy 1 of a setup in G54, G55 for copy
//! 2, …): then each copy's operations carry [`ProgramCopy`], the moves
//! stay where they cut (for the simulation and the checks) and the post
//! writes them in the copy's work offset, back where copy 1's are.

use serde::{Deserialize, Serialize};

use crate::CamError;
use crate::program::ProgramOp;
use crate::toolpath::{Move, Toolpath};

/// At most this many copies along one direction.
pub const MAX_PER_DIRECTION: u32 = 1000;
/// At most this many copies in all.
pub const MAX_COPIES: u32 = 10_000;
/// The longest spacing (mm): 100 m.
pub const MAX_SPACING: f64 = 100_000.0;

/// Where the copies are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PatternKind {
    /// `count` copies along `direction` (work XY, any length but zero),
    /// `spacing` apart.
    Linear {
        direction: [f64; 2],
        count: u32,
        spacing: f64,
    },
    /// `count` along `direction` by `count2` along `direction2` (not
    /// parallel to it), row by row.
    Grid {
        direction: [f64; 2],
        count: u32,
        spacing: f64,
        direction2: [f64; 2],
        count2: u32,
        spacing2: f64,
    },
}

/// The order the copies are cut in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternOrder {
    /// Order by operation: each member on every copy before the next
    /// member (one tool change per member).
    #[default]
    ByOperation,
    /// Preserve order: every member on one copy, in the setup's order,
    /// before the next copy.
    PreserveOrder,
    /// Order by tool (PT3): as by operation, the members sorted by their
    /// tool first by the caller ([`crate::sort::by_tool`], which knows what
    /// each depends on): the members are given in that order here.
    ByTool,
}

/// A pattern of operations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub kind: PatternKind,
    #[serde(default)]
    pub order: PatternOrder,
    /// Copies left out, by number (1 is the members as they are).
    #[serde(default)]
    pub skipped: Vec<u32>,
    /// A work offset per copy (G55 for copy 2 of a program in G54 …) in
    /// place of shifted moves.
    #[serde(default)]
    pub work_offsets: bool,
}

/// One copy: its number (1 is the members as they are) and how far it is
/// from copy 1 in work X and Y.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatternCopy {
    pub number: u32,
    pub shift: [f64; 2],
}

/// How a copy's operations are written in a work offset of their own
/// ([`Pattern::work_offsets`]): the work offset (1 to 6 for G54 to G59)
/// and the copy's shift, which the post takes off the moves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgramCopy {
    pub work_offset: u8,
    pub shift: [f64; 2],
}

/// An operation of the expansion: which member (its index among the
/// members), which copy, and the operation as it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternedOp {
    pub member: usize,
    pub copy: u32,
    pub op: ProgramOp,
}

/// A pattern's first or second direction, each refused in whole messages
/// of its own (mitcad#4798).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    First,
    Second,
}

fn unit(direction: [f64; 2], which: Which) -> Result<[f64; 2], CamError> {
    let length = direction[0].hypot(direction[1]);
    if !(length.is_finite() && length > 1e-9) {
        return Err(CamError::new(match which {
            Which::First => "The pattern's first direction must not be zero.",
            Which::Second => "The pattern's second direction must not be zero.",
        }));
    }
    Ok([direction[0] / length, direction[1] / length])
}

fn check_count(count: u32, which: Which) -> Result<(), CamError> {
    if count == 0 {
        return Err(CamError::new(match which {
            Which::First => "The pattern's first count must be at least 1.",
            Which::Second => "The pattern's second count must be at least 1.",
        }));
    }
    if count > MAX_PER_DIRECTION {
        return Err(CamError::new(match which {
            Which::First => {
                format!("The pattern's first count must be at most {MAX_PER_DIRECTION}.")
            }
            Which::Second => {
                format!("The pattern's second count must be at most {MAX_PER_DIRECTION}.")
            }
        }));
    }
    Ok(())
}

fn check_spacing(spacing: f64, which: Which) -> Result<(), CamError> {
    if !(spacing.is_finite() && spacing > 0.0) {
        return Err(CamError::new(match which {
            Which::First => "The pattern's first spacing must be more than zero.",
            Which::Second => "The pattern's second spacing must be more than zero.",
        }));
    }
    if spacing > MAX_SPACING {
        return Err(CamError::new(match which {
            Which::First => "The pattern's first spacing must be at most 100 m.",
            Which::Second => "The pattern's second spacing must be at most 100 m.",
        }));
    }
    Ok(())
}

impl Pattern {
    /// How many copies it has, the skipped ones too.
    pub fn count(&self) -> u32 {
        match self.kind {
            PatternKind::Linear { count, .. } => count,
            PatternKind::Grid { count, count2, .. } => count.saturating_mul(count2),
        }
    }

    /// What is wrong with it: a direction of no length, grid directions
    /// along each other, a count or spacing out of range, too many
    /// copies, a skipped copy it does not have, every copy skipped.
    pub fn validate(&self) -> Result<(), CamError> {
        match self.kind {
            PatternKind::Linear {
                direction,
                count,
                spacing,
            } => {
                unit(direction, Which::First)?;
                check_count(count, Which::First)?;
                check_spacing(spacing, Which::First)?;
            }
            PatternKind::Grid {
                direction,
                count,
                spacing,
                direction2,
                count2,
                spacing2,
            } => {
                let a = unit(direction, Which::First)?;
                let b = unit(direction2, Which::Second)?;
                check_count(count, Which::First)?;
                check_count(count2, Which::Second)?;
                check_spacing(spacing, Which::First)?;
                check_spacing(spacing2, Which::Second)?;
                // Along each other (within about half a degree) the rows
                // would lie on one line.
                if (a[0] * b[1] - a[1] * b[0]).abs() < 0.01 {
                    return Err(CamError::new(
                        "The pattern's two directions must not be along each other.",
                    ));
                }
            }
        }
        let total = self.count();
        if total > MAX_COPIES {
            return Err(CamError::new(format!(
                "A pattern has at most {MAX_COPIES} copies."
            )));
        }
        if let Some(n) = self.skipped.iter().find(|n| **n == 0 || **n > total) {
            return Err(CamError::new(format!(
                "The pattern has no copy {n} to skip: its copies are 1 to {total}."
            )));
        }
        if (1..=total).all(|n| self.skipped.contains(&n)) {
            return Err(CamError::new(
                "Every copy of the pattern is skipped: keep at least one.",
            ));
        }
        Ok(())
    }

    /// Its copies in the order they are cut, the skipped ones left out:
    /// along the first direction, row by row along the second.
    pub fn copies(&self) -> Result<Vec<PatternCopy>, CamError> {
        self.validate()?;
        let (a, n, s, b, m, t) = match self.kind {
            PatternKind::Linear {
                direction,
                count,
                spacing,
            } => (
                unit(direction, Which::First)?,
                count,
                spacing,
                [0.0, 0.0],
                1,
                0.0,
            ),
            PatternKind::Grid {
                direction,
                count,
                spacing,
                direction2,
                count2,
                spacing2,
            } => (
                unit(direction, Which::First)?,
                count,
                spacing,
                unit(direction2, Which::Second)?,
                count2,
                spacing2,
            ),
        };
        let mut copies = Vec::new();
        for j in 0..m {
            for i in 0..n {
                let number = j * n + i + 1;
                if self.skipped.contains(&number) {
                    continue;
                }
                let (u, v) = (f64::from(i) * s, f64::from(j) * t);
                copies.push(PatternCopy {
                    number,
                    shift: [a[0] * u + b[0] * v, a[1] * u + b[1] * v],
                });
            }
        }
        Ok(copies)
    }
}

/// A toolpath moved by `d` in X and Y: its moves, arc centres and drilling
/// cycles' holes; its dwells as they are.
pub fn shifted(path: &Toolpath, d: [f64; 2]) -> Toolpath {
    let at = |p: [f64; 3]| [p[0] + d[0], p[1] + d[1], p[2]];
    let moves = path
        .moves
        .iter()
        .map(|m| match *m {
            Move::Rapid { to } => Move::Rapid { to: at(to) },
            Move::Line { to, feed } => Move::Line { to: at(to), feed },
            Move::Arc {
                to,
                center,
                ccw,
                feed,
            } => Move::Arc {
                to: at(to),
                center: [center[0] + d[0], center[1] + d[1]],
                ccw,
                feed,
            },
        })
        .collect();
    let mut cycles = path.cycles.clone();
    for c in &mut cycles {
        for h in &mut c.holes {
            h[0] += d[0];
            h[1] += d[1];
        }
    }
    Toolpath {
        moves,
        cycles,
        dwells: path.dwells.clone(),
    }
}

/// `path` with `link` before its moves: its cycles and dwells still at
/// their moves.
fn with_link(path: Toolpath, link: Vec<Move>) -> Toolpath {
    if link.is_empty() {
        return path;
    }
    let n = link.len();
    let mut moves = link;
    moves.extend(path.moves);
    let mut cycles = path.cycles;
    for c in &mut cycles {
        c.first += n;
    }
    let mut dwells = path.dwells;
    for d in &mut dwells {
        d.after += n;
    }
    Toolpath {
        moves,
        cycles,
        dwells,
    }
}

/// The operations of a pattern of `members` in the order they are cut,
/// each copy's named "<name>, copy k of n". Between two of them with the
/// same tool the tool goes up to `safe_z` where the first ended, across
/// to above where the second starts, and down by its first move.
/// `work_offset` is the program's (with [`Pattern::work_offsets`] copy `k`
/// is written in `work_offset + k - 1`, at most G59).
pub fn expand(
    members: &[ProgramOp],
    pattern: &Pattern,
    safe_z: f64,
    work_offset: u8,
) -> Result<Vec<PatternedOp>, CamError> {
    let copies = pattern.copies()?;
    if pattern.work_offsets {
        let last = copies.iter().map(|c| c.number).max().unwrap_or(1);
        if u32::from(work_offset) + last - 1 > 6 {
            return Err(CamError::new(format!(
                "A work offset per copy needs G{} to G{} here, past G59: fewer copies, an earlier work \
                 offset for the setup, or shifted coordinates.",
                53 + u32::from(work_offset),
                53 + u32::from(work_offset) + last - 1
            )));
        }
    }
    if !safe_z.is_finite() {
        return Err(CamError::new("The safe height must be a number."));
    }
    let total = pattern.count();
    let mut order: Vec<(usize, PatternCopy)> = Vec::new();
    match pattern.order {
        PatternOrder::ByOperation | PatternOrder::ByTool => {
            for m in 0..members.len() {
                for c in &copies {
                    order.push((m, *c));
                }
            }
        }
        PatternOrder::PreserveOrder => {
            for c in &copies {
                for m in 0..members.len() {
                    order.push((m, *c));
                }
            }
        }
    }
    let mut out: Vec<PatternedOp> = Vec::with_capacity(order.len());
    for (m, copy) in order {
        let member = &members[m];
        let mut path = shifted(&member.toolpath, copy.shift);
        // The link from the one before, with the same tool (a tool change
        // goes up to the safe height already).
        if let Some(before) = out.last()
            && before.op.tool.number == member.tool.number
            && let Some(end) = before.op.toolpath.moves.last().map(Move::to)
            && let Some(start) = path.moves.first().map(Move::to)
        {
            let across = Move::Rapid {
                to: [start[0], start[1], safe_z],
            };
            // Another copy in its own work offset: the post goes up in
            // the one in use before it changes it, so only across.
            let link = if pattern.work_offsets && before.copy != copy.number {
                vec![across]
            } else {
                vec![
                    Move::Rapid {
                        to: [end[0], end[1], safe_z],
                    },
                    across,
                ]
            };
            path = with_link(path, link);
        }
        out.push(PatternedOp {
            member: m,
            copy: copy.number,
            op: ProgramOp {
                name: format!("{}, copy {} of {}", member.name, copy.number, total),
                tool: member.tool.clone(),
                spindle_rpm: member.spindle_rpm,
                spindle: member.spindle,
                coolant: member.coolant,
                toolpath: path,
                copy: pattern.work_offsets.then(|| ProgramCopy {
                    // Checked above: at most 6.
                    work_offset: (u32::from(work_offset) + copy.number - 1) as u8,
                    shift: copy.shift,
                }),
                notes: String::new(),
            },
        });
    }
    Ok(out)
}
