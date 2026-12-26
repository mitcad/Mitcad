// SPDX-License-Identifier: MIT
//! The stored direction of horizontal and vertical distances (mitcad#5804).
//!
//! A horizontal or vertical distance holds `b.x - a.x` (`b.y - a.y`), or
//! `a.x - b.x` when its `reversed` flag is set, at its value: any finite
//! number, so that a value that turns negative (an expression such as
//! `r * cos(a)` as `a` crosses 90 degrees) puts `b` on the other side of
//! `a` instead of being refused. The side is stored, not read from the
//! geometry at each solve, which made a point near zero flip from side to
//! side.
//!
//! - A new dimension takes its direction from where its points are when
//!   it is added (`reversed` when `b` lies on `a`'s negative side), so it
//!   measures a positive value there.
//! - A design saved before mitcad#5804: a signed dimension (`"signed":
//!   true`) keeps `b - a`; an unsigned one takes its direction once, from
//!   the saved positions, as the sketch is read
//!   ([`SketchDef::settle_directions`]).
//! - A plain negative number (typed, or saved in an older design) is
//!   stored as its size with the direction turned around
//!   ([`absolute_of_negative`], `SketchEdit::settle_saved_negatives`); an
//!   expression keeps its sign inside it.
//! - Angles are taken modulo a whole turn, and an angle between lines,
//!   handles or segments over 180 degrees as the rest of the turn
//!   ([`applied_value`]).

use std::f64::consts::{PI, TAU};

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::ids::EntityUid;
use crate::values::ValueInput;
use crate::{DimensionKind, EntityKind, Ref, ValueRange};

/// How far below zero an offset must be for `b` to count as on `a`'s
/// negative side when a direction is read from positions, in mm: level
/// points measure positive.
const SIDE_TOLERANCE: f64 = 1e-9;

impl DimensionKind {
    /// A horizontal or vertical distance's direction (mitcad#5804): Some
    /// once it is stored, with whether it measures `a - b`; None for the
    /// other kinds and for one whose direction is still to be read.
    pub fn stored_direction(&self) -> Option<bool> {
        match self {
            Self::HorizontalDistance {
                signed: true,
                reversed,
                ..
            }
            | Self::VerticalDistance {
                signed: true,
                reversed,
                ..
            } => Some(*reversed),
            _ => None,
        }
    }

    /// Turns a horizontal or vertical distance's direction around, keeping
    /// it stored; returns whether it is one.
    pub fn turn_direction(&mut self) -> bool {
        match self {
            Self::HorizontalDistance {
                signed, reversed, ..
            }
            | Self::VerticalDistance {
                signed, reversed, ..
            } => {
                *signed = true;
                *reversed = !*reversed;
                true
            }
            _ => false,
        }
    }

    /// Stores a horizontal or vertical distance's direction from the offset
    /// its points have now (`offset`: `b - a` along its axis) when it has
    /// none yet; one with `reversed` already set keeps it.
    pub(crate) fn settle_direction(&mut self, offset: f64) {
        if let Self::HorizontalDistance {
            signed, reversed, ..
        }
        | Self::VerticalDistance {
            signed, reversed, ..
        } = self
            && !*signed
        {
            if !*reversed {
                *reversed = offset < -SIDE_TOLERANCE;
            }
            *signed = true;
        }
    }

    /// A horizontal or vertical distance's points with its axis (0: x,
    /// 1: y); None for the other kinds.
    pub(crate) fn axis_points(&self) -> Option<(Ref, Ref, usize)> {
        match *self {
            Self::HorizontalDistance { a, b, .. } => Some((a, b, 0)),
            Self::VerticalDistance { a, b, .. } => Some((a, b, 1)),
            _ => None,
        }
    }
}

impl<P> SketchDef<P> {
    /// Stores the direction of each horizontal and vertical distance that
    /// has none (mitcad#5804: one of a design saved before, of an import),
    /// from the stored positions of its points; returns whether any
    /// changed. One whose points cannot be found keeps none (the solver
    /// then holds its size on the side its point is).
    pub fn settle_directions(&mut self) -> bool {
        let mut offsets = Vec::new();
        for (i, d) in self.dimensions.iter().enumerate() {
            if d.kind.stored_direction().is_some() {
                continue;
            }
            let Some((a, b, axis)) = d.kind.axis_points() else {
                continue;
            };
            if let (Some(pa), Some(pb)) = (self.stored_position(a), self.stored_position(b)) {
                offsets.push((i, pb[axis] - pa[axis]));
            }
        }
        let changed = !offsets.is_empty();
        for (i, offset) in offsets {
            self.dimensions[i].kind.settle_direction(offset);
        }
        changed
    }

    /// Where a point, the midpoint of a line or an arc, or a handle's tip
    /// (mitcad#6707) is stored.
    pub(crate) fn stored_position(&self, r: Ref) -> Option<[f64; 2]> {
        let at = |id: EntityUid| match self.entity(id).map(|e| &e.kind) {
            Some(EntityKind::Point { at }) => Some(*at),
            _ => None,
        };
        match r {
            Ref::Point(id) => at(id),
            Ref::Mid(curve) => crate::solve::mid_position(&self.entity(curve)?.kind, at),
            Ref::Curve(_) => None,
            Ref::Tip(h) => crate::spline_handles::stored_tip(&self.entity(h.curve)?.kind, h, at),
        }
    }
}

/// The size of a value that is a plain negative number (`-30`, `-30 mm`,
/// a number below zero), for a horizontal or vertical distance that turns
/// its direction around instead (mitcad#5804); None for any other value,
/// an expression keeping its sign inside it.
pub(crate) fn absolute_of_negative(value: &ValueInput) -> Option<ValueInput> {
    match value {
        ValueInput::Number(v) if v.is_finite() && *v < 0.0 => Some(ValueInput::Number(-v)),
        ValueInput::Number(_) => None,
        ValueInput::Name(text) => {
            let text = text.trim();
            let parsed = mitcad_expr::Expr::parse(text).ok()?;
            if !parsed.is_plain_number() {
                return None;
            }
            let size = if let Some(rest) = text.strip_prefix("(-") {
                format!("({rest}")
            } else {
                text.strip_prefix('-')?.trim_start().to_owned()
            };
            let parsed = mitcad_expr::Expr::parse(&size).ok()?;
            parsed.is_plain_number().then_some(ValueInput::Name(size))
        }
    }
}

/// The value a dimension holds for its parameter's `v` (mitcad#5804): an
/// angle between lines, handles or segments modulo a whole turn, and over
/// half a turn the rest of the turn; an arc's sweep modulo a whole turn
/// (one that comes to 0 stays refused); the other kinds `v` itself.
pub fn applied_value(range: ValueRange, v: f64) -> f64 {
    match range {
        ValueRange::Angle => {
            let n = v.rem_euclid(TAU);
            if n > PI { TAU - n } else { n }
        }
        ValueRange::Sweep => v.rem_euclid(TAU),
        _ => v,
    }
}

impl SketchEdit<'_> {
    /// A horizontal or vertical distance's driving value that is a plain
    /// negative number (an older design's signed dimension saved with
    /// one) becomes its size with the direction turned around
    /// (mitcad#5804), so that the value shown and typed again is the size:
    /// only the sketch's own parameter that no other parameter uses.
    pub(crate) fn settle_saved_negatives(&mut self) {
        let owner = self.owner();
        for i in 0..self.def.dimensions.len() {
            let d = &self.def.dimensions[i];
            if d.kind.stored_direction().is_none() {
                continue;
            }
            let Some(param) = d.value else {
                continue;
            };
            if self.params.owner(param) != Some(owner)
                || !self.params.table().dependents(param).is_empty()
            {
                continue;
            }
            let Some(p) = self.params.get(param) else {
                continue;
            };
            let value = p.value();
            if !(p.expr().is_plain_number() && value < 0.0) {
                continue;
            }
            let shared = self
                .def
                .dimensions
                .iter()
                .enumerate()
                .any(|(j, other)| j != i && other.value == Some(param));
            if shared || self.params.set_value(param, -value).is_err() {
                continue;
            }
            self.def.dimensions[i].kind.turn_direction();
        }
    }
}
