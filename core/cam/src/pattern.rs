// SPDX-License-Identifier: MIT
//! Toolpath patterns (PT1, `~/Documents/MitCad/designs/MitCad toolpath
//! patterns - plan.md`): several parts from one program. A pattern copies
//! a run of operations (its members) to more places of the setup's work
//! XY, Linear (along a direction), Grid (along two) or Circular (about an
//! axis along the work Z). Copy 1 is the members as they are; copy `k` is
//! them shifted, or turned about the axis ([`CopyPlace`]): its moves keep
//! their form, an arc an arc. Only the program's expansion makes the
//! copies, so an edited operation changes every copy.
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
use crate::toolpath::{Move, Toolpath, arc_sweep};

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
    /// `count` copies about `center` (work XY), counter-clockwise from
    /// copy 1 for an `angle` above zero (degrees): a full circle has them
    /// `angle / count` apart, less than that `angle / (count - 1)`, the
    /// last one at `angle`, as the design's Circular Pattern has them.
    Circular {
        center: [f64; 2],
        count: u32,
        angle: f64,
        /// Each copy turned about the center; off: only moved, as `about`
        /// (a point of copy 1) goes round it.
        rotate: bool,
        about: [f64; 2],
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

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Where a copy is: copy 1 turned about the work zero by `turn` degrees
/// (counter-clockwise seen from above), then moved by `shift`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyPlace {
    pub shift: [f64; 2],
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
}

/// The cosine and sine of an angle in degrees, exact at quarter turns.
fn cos_sin(degrees: f64) -> (f64, f64) {
    let d = degrees.rem_euclid(360.0);
    for (at, found) in [
        (0.0, (1.0, 0.0)),
        (90.0, (0.0, 1.0)),
        (180.0, (-1.0, 0.0)),
        (270.0, (0.0, -1.0)),
        (360.0, (1.0, 0.0)),
    ] {
        if (d - at).abs() < 1e-10 {
            return found;
        }
    }
    let (sin, cos) = d.to_radians().sin_cos();
    (cos, sin)
}

impl CopyPlace {
    /// Only moved.
    pub fn moved(shift: [f64; 2]) -> CopyPlace {
        CopyPlace { shift, turn: 0.0 }
    }

    /// Only turned, about the work zero.
    fn turned(turn: f64) -> CopyPlace {
        CopyPlace {
            shift: [0.0, 0.0],
            turn,
        }
    }

    /// Turned by `turn` degrees about `center`.
    pub fn turned_about(center: [f64; 2], turn: f64) -> CopyPlace {
        let to = CopyPlace::turned(turn).at()(center);
        CopyPlace {
            shift: [center[0] - to[0], center[1] - to[1]],
            turn,
        }
    }

    /// Whether the copy is turned, not only moved.
    pub fn turns(&self) -> bool {
        self.turn != 0.0
    }

    /// Where a point of copy 1 is in the copy (work X and Y).
    pub fn at(&self) -> impl Fn([f64; 2]) -> [f64; 2] + Copy + use<> {
        let (shift, turns) = (self.shift, self.turns());
        let (cos, sin) = cos_sin(self.turn);
        move |p| {
            // (Only moved: the sums alone, as before there were turns.)
            let q = if turns {
                [cos * p[0] - sin * p[1], sin * p[0] + cos * p[1]]
            } else {
                p
            };
            [q[0] + shift[0], q[1] + shift[1]]
        }
    }

    /// The place that takes the copy back to copy 1.
    pub fn back(&self) -> CopyPlace {
        let turn = if self.turns() { -self.turn } else { 0.0 };
        let shift = CopyPlace::turned(turn).at()([-self.shift[0], -self.shift[1]]);
        CopyPlace { shift, turn }
    }

    /// Whether the two are one place, to `within` (mm; degrees, for the
    /// turns).
    pub fn is_near(&self, other: &CopyPlace, within: f64) -> bool {
        let turn = (self.turn - other.turn).rem_euclid(360.0);
        (0..2).all(|k| (self.shift[k] - other.shift[k]).abs() <= within)
            && turn.min(360.0 - turn) <= within
    }

    /// The corners of the box from `min` to `max` in the copy,
    /// counter-clockwise.
    pub fn corners(&self, min: [f64; 2], max: [f64; 2]) -> [[f64; 2]; 4] {
        [min, [max[0], min[1]], max, [min[0], max[1]]].map(self.at())
    }
}

/// One copy: its number (1 is the members as they are) and where it is:
/// turned about the work zero by `turn` degrees (written only when it is
/// turned), then `shift` in work X and Y.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatternCopy {
    pub number: u32,
    pub shift: [f64; 2],
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
}

impl PatternCopy {
    pub fn place(&self) -> CopyPlace {
        CopyPlace {
            shift: self.shift,
            turn: self.turn,
        }
    }
}

/// Whether the stock (work X and Y from `min` to `max`) of two of the
/// copies overlaps, each turned with its copy. Stock that only touches
/// does not.
pub fn stock_overlaps(copies: &[PatternCopy], min: [f64; 2], max: [f64; 2]) -> bool {
    /// Overlaps up to this (mm) are touching.
    const TOUCH: f64 = 1e-6;
    let middle = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    let across = (max[0] - min[0]).hypot(max[1] - min[1]);
    let mut stocks: Vec<([f64; 2], [[f64; 2]; 4])> = copies
        .iter()
        .map(|c| (c.place().at()(middle), c.place().corners(min, max)))
        .collect();
    stocks.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    // Whether a side of `a` has all of `b` outside it.
    let apart = |a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]| {
        (0..4).any(|i| {
            let (p, q) = (a[i], a[(i + 1) % 4]);
            let side = [q[0] - p[0], q[1] - p[1]];
            let length = side[0].hypot(side[1]);
            length > 0.0
                && b.iter()
                    .all(|c| (side[0] * (c[1] - p[1]) - side[1] * (c[0] - p[0])) / length <= TOUCH)
        })
    };
    stocks.iter().enumerate().any(|(i, (at, a))| {
        stocks[i + 1..]
            .iter()
            .take_while(|(other, _)| other[0] - at[0] < across)
            .filter(|(other, _)| (other[1] - at[1]).abs() < across)
            .any(|(_, b)| !apart(a, b) && !apart(b, a))
    })
}

/// [`stock_overlaps`] for upright round bars about `middle`: two copies of
/// a bar overlap when their axes are nearer than its diameter.
pub fn round_stock_overlaps(copies: &[PatternCopy], middle: [f64; 2], diameter: f64) -> bool {
    /// Overlaps up to this (mm) are touching.
    const TOUCH: f64 = 1e-6;
    let mut at: Vec<[f64; 2]> = copies.iter().map(|c| c.place().at()(middle)).collect();
    at.sort_by(|a, b| a[0].total_cmp(&b[0]));
    at.iter().enumerate().any(|(i, a)| {
        at[i + 1..]
            .iter()
            .take_while(|b| b[0] - a[0] < diameter)
            .any(|b| (b[0] - a[0]).hypot(b[1] - a[1]) < diameter - TOUCH)
    })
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
            PatternKind::Circular { count, .. } => count,
        }
    }

    /// What is wrong with it: a direction of no length, grid directions
    /// along each other, a count, spacing or angle out of range, too many
    /// copies, a skipped copy 0, every copy skipped, turned copies in work
    /// offsets of their own. A skipped number past the last copy is kept
    /// and has no effect: the count may follow a parameter.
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
            PatternKind::Circular {
                center,
                count,
                angle,
                rotate,
                about,
            } => {
                if !center.iter().chain(&about).all(|v| v.is_finite()) {
                    return Err(CamError::new("The pattern's axis cannot be found."));
                }
                check_count(count, Which::First)?;
                if !(angle.is_finite() && angle.abs() > 1e-9) {
                    return Err(CamError::new("The pattern's angle must not be zero."));
                }
                if angle.abs() > 360.0 + 1e-9 {
                    return Err(CamError::new(
                        "The pattern's angle must be at most a full circle.",
                    ));
                }
                if self.work_offsets && rotate {
                    return Err(CamError::new(
                        "A work offset cannot turn a copy: turn off Rotate Copies or Work Offset per Copy.",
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
        if self.skipped.contains(&0) {
            return Err(CamError::new(
                "The pattern has no copy 0 to skip: its copies are numbered from 1.",
            ));
        }
        if (1..=total).all(|n| self.skipped.contains(&n)) {
            return Err(CamError::new(
                "Every copy of the pattern is skipped: keep at least one.",
            ));
        }
        Ok(())
    }

    /// Its copies in the order they are cut, the skipped ones left out:
    /// along the first direction, row by row along the second; round the
    /// circle the way of the angle.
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
            PatternKind::Circular {
                center,
                count,
                angle,
                rotate,
                about,
            } => {
                let full = (angle.abs() - 360.0).abs() <= 1e-9;
                let steps = if full { count } else { count.max(2) - 1 };
                let place = |number: u32| {
                    let turn = angle * f64::from(number - 1) / f64::from(steps);
                    let turned = CopyPlace::turned_about(center, turn);
                    if number == 1 {
                        CopyPlace::default()
                    } else if rotate {
                        turned
                    } else {
                        let to = turned.at()(about);
                        CopyPlace::moved([to[0] - about[0], to[1] - about[1]])
                    }
                };
                return Ok((1..=count)
                    .filter(|number| !self.skipped.contains(number))
                    .map(|number| {
                        let CopyPlace { shift, turn } = place(number);
                        PatternCopy {
                            number,
                            shift,
                            turn,
                        }
                    })
                    .collect());
            }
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
                    turn: 0.0,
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

/// Two ends of an arc nearer than this in X and Y (mm) are one point.
const ONE_POINT: f64 = 1e-9;

/// A toolpath where a copy is ([`CopyPlace`]): moved, or turned with every
/// move in its form. An arc stays an arc the same way round (so climb stays
/// climb) with its radius, a helix a helix, a full circle a full circle; the
/// heights, feeds, cycles and dwells are the original's.
pub fn placed(path: &Toolpath, place: CopyPlace) -> Toolpath {
    if !place.turns() {
        return shifted(path, place.shift);
    }
    let at = place.at();
    let at3 = |p: [f64; 3]| {
        let q = at([p[0], p[1]]);
        [q[0], q[1], p[2]]
    };
    let mut moves: Vec<Move> = Vec::with_capacity(path.moves.len());
    // Where the original's move starts.
    let mut from: Option<[f64; 3]> = None;
    for m in &path.moves {
        let turned = match *m {
            Move::Rapid { to } => Move::Rapid { to: at3(to) },
            Move::Line { to, feed } => Move::Line { to: at3(to), feed },
            Move::Arc {
                to,
                center,
                ccw,
                feed,
            } => {
                let mut end = at3(to);
                // An arc whose ends meet is a full turn, or none at all:
                // which of them must not hang on the turn's rounding.
                let sweep = from
                    .filter(|f| (f[0] - to[0]).hypot(f[1] - to[1]) <= ONE_POINT)
                    .map(|f| arc_sweep([f[0], f[1]], [to[0], to[1]], center, ccw));
                if let Some(sweep) = sweep
                    && sweep.abs() <= std::f64::consts::PI
                {
                    Move::Line { to: end, feed }
                } else {
                    if sweep.is_some()
                        && let Some(start) = moves.last().map(Move::to)
                    {
                        (end[0], end[1]) = (start[0], start[1]);
                    }
                    Move::Arc {
                        to: end,
                        center: at(center),
                        ccw,
                        feed,
                    }
                }
            }
        };
        moves.push(turned);
        from = Some(m.to());
    }
    let mut cycles = path.cycles.clone();
    for c in &mut cycles {
        for h in &mut c.holes {
            *h = at(*h);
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
/// each copy's named "<name>, copy k of n" and where it is. Between two of them with the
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
        let mut path = placed(&member.toolpath, copy.place());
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
