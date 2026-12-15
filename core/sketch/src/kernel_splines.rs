// SPDX-License-Identifier: MIT
//! Sketch splines in the form the geometry kernel builds (mitcad#4817).
//!
//! The kernel, which builds a sketch's profiles and through which the view
//! draws its curves, takes a B-spline whose inner knots repeat at most
//! `degree` times and whose end knots at most `degree + 1` times. Insert
//! DXF makes its splines that way since mitcad#4682 (`dxf_spline.rs`); a
//! sketch it made before may hold a spline as the drawing wrote it, which
//! the sketch's solve takes but the view cannot draw, so that only its
//! points show.
//!
//! - [`settle`] makes such a stored spline what Insert DXF makes now
//!   ([`crate::dxf_spline`]'s `kernel_pieces`): one spline where its pieces
//!   meet, with one control point at each joint, split where they do not,
//!   the extra copies of an end knot dropped with the control points they
//!   leave without influence. Each piece keeps the sketch's own point
//!   entities; the first keeps the spline's id, the others get new ones,
//!   and a control point no curve uses any more goes when nothing else in
//!   the sketch refers to it. A design file does this when it loads, and
//!   says so in its warnings.
//! - [`kernel_form_problem`] says in words why the kernel refuses a
//!   spline's knots, for the warning the sketch's recompute gives when the
//!   kernel cannot build one of its curves.

use std::collections::BTreeSet;

use mitcad_dxf::Point2;

use crate::def::SketchDef;
use crate::dxf_spline::kernel_pieces;
use crate::ids::EntityUid;
use crate::{Entity, EntityKind, Ref};

/// The distance (mm) within which the control points on the two sides of
/// a repeated knot meet, as Insert DXF takes it.
const TOLERANCE: f64 = 1e-6;

/// Knots closer than this are one, as the view groups them.
const SAME_KNOT: f64 = 1e-9;

/// How often each distinct knot repeats, in order; knots within
/// [`SAME_KNOT`] of the first of their run are one.
fn runs(knots: &[f64]) -> Vec<usize> {
    let mut runs: Vec<usize> = Vec::new();
    let mut first = f64::NAN;
    for k in knots {
        match runs.last_mut() {
            Some(run) if (k - first).abs() < SAME_KNOT => *run += 1,
            _ => {
                runs.push(1);
                first = *k;
            }
        }
    }
    runs
}

/// Whether an inner knot (neither the first nor the last value) repeats
/// more than `degree` times.
fn has_inner_break(degree: usize, knots: &[f64]) -> bool {
    let runs = runs(knots);
    runs.len() > 2 && runs[1..runs.len() - 1].iter().any(|m| *m > degree)
}

/// Why the geometry kernel cannot build a spline of `degree` with
/// `control` control points and these knots, in words; None when its
/// knots are in a form it takes. Empty knots, or not as many as the
/// control points and the degree need, are the clamped uniform knots the
/// view and the kernel then take.
pub fn kernel_form_problem(degree: usize, control: usize, knots: &[f64]) -> Option<&'static str> {
    if knots.is_empty() || knots.len() != control + degree + 1 {
        return None;
    }
    if knots.iter().any(|k| !k.is_finite()) {
        return Some("its knots are not finite numbers");
    }
    if knots.windows(2).any(|w| w[1] < w[0]) {
        return Some("its knots decrease");
    }
    let runs = runs(knots);
    if runs.len() < 2 {
        return Some("all its knots are the same, so it has no length");
    }
    let last = runs.len() - 1;
    if runs[0] > degree + 1 || runs[last] > degree + 1 {
        return Some("a knot at one of its ends repeats more often than its degree plus one");
    }
    if runs[1..last].iter().any(|m| *m > degree) {
        return Some("a knot inside it repeats more often than its degree");
    }
    None
}

/// What [`settle`] changed in a sketch's splines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settled {
    /// Splines whose pieces meet, each now one spline with one control
    /// point where they meet.
    pub joined: usize,
    /// Splines whose pieces do not meet, split.
    pub split: usize,
    /// The splines those were split into.
    pub pieces: usize,
    /// Splines that only lost end control points that had no influence on
    /// their shape.
    pub trimmed: usize,
}

impl Settled {
    /// Whether nothing was changed.
    pub fn is_empty(&self) -> bool {
        self.joined == 0 && self.split == 0 && self.trimmed == 0
    }

    /// What was changed, in words, for the design's load warnings.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.joined > 0 {
            parts.push(format!(
                "joined into one spline where their pieces meet: {}",
                self.joined
            ));
        }
        if self.split > 0 {
            parts.push(format!(
                "split where their pieces do not meet: {}, now {} splines",
                self.split, self.pieces
            ));
        }
        if self.trimmed > 0 {
            parts.push(format!(
                "without the end control points that had no influence on their shape: {}",
                self.trimmed
            ));
        }
        format!(
            "splines saved in a form the geometry kernel cannot build, so that they were not \
             shown and bounded no profile, are now in the form it builds, with the same shape; {}",
            parts.join("; ")
        )
    }
}

/// Whether the sketch has a spline by control points whose knots the
/// geometry kernel does not take ([`kernel_form_problem`]): what
/// [`settle`] looks at.
pub fn has_unsettled(def: &SketchDef) -> bool {
    def.entities.iter().any(|e| match &e.kind {
        EntityKind::Spline {
            degree,
            control,
            knots,
            ..
        } => kernel_form_problem(*degree as usize, control.len(), knots).is_some(),
        _ => false,
    })
}

/// The sketch's splines by control points whose knots the geometry kernel
/// does not take ([`kernel_form_problem`]) made in the form it builds, the
/// same curves (see the module documentation). A spline that cannot be a
/// curve at all, or whose control points are not the sketch's points,
/// stays as it is: the sketch's recompute names it.
pub fn settle(def: &mut SketchDef) -> Settled {
    let mut settled = Settled::default();
    let mut dropped: Vec<EntityUid> = Vec::new();
    let mut i = 0;
    while i < def.entities.len() {
        let original = def.entities[i].clone();
        i += 1;
        let EntityKind::Spline {
            degree,
            control,
            weights,
            knots,
        } = &original.kind
        else {
            continue;
        };
        let p = *degree as usize;
        if kernel_form_problem(p, control.len(), knots).is_none() {
            continue;
        }
        let at: Option<Vec<Point2>> = control
            .iter()
            .map(|id| match def.entity(*id).map(|e| &e.kind) {
                Some(EntityKind::Point { at }) => Some(Point2::new(at[0], at[1])),
                _ => None,
            })
            .collect();
        let Some(at) = at else {
            continue;
        };
        let Ok(pieces) = kernel_pieces(p, &at, weights, knots, TOLERANCE) else {
            continue;
        };
        let kinds: Vec<EntityKind> = pieces
            .iter()
            .map(|piece| EntityKind::Spline {
                degree: *degree,
                control: piece.index.iter().map(|k| control[*k]).collect(),
                weights: piece.weights.clone(),
                knots: piece.knots.clone(),
            })
            .collect();
        let kept: BTreeSet<EntityUid> = kinds.iter().flat_map(EntityKind::points).collect();
        dropped.extend(control.iter().copied().filter(|id| !kept.contains(id)));
        if kinds.len() > 1 {
            settled.split += 1;
            settled.pieces += kinds.len();
        } else if has_inner_break(p, knots) {
            settled.joined += 1;
        } else {
            settled.trimmed += 1;
        }
        let mut kinds = kinds.into_iter();
        if let Some(first) = kinds.next() {
            def.entities[i - 1].kind = first;
        }
        for kind in kinds {
            let id = def.next_entity();
            def.entities.insert(
                i,
                Entity {
                    id,
                    kind,
                    ..original.clone()
                },
            );
            i += 1;
        }
    }
    remove_unused(def, &dropped);
    settled
}

/// The points among `dropped` that nothing in the sketch refers to any
/// more (no curve, constraint, dimension or other record), removed; a
/// fixed one stays.
fn remove_unused(def: &mut SketchDef, dropped: &[EntityUid]) {
    if dropped.is_empty() {
        return;
    }
    // Everything but the entities as text, where another record (an
    // offset, a pattern, a projection, a block, a step) names a point.
    let mut rest = def.clone();
    rest.entities.clear();
    let Ok(rest) = rest.map_params(&mut |_, id| Ok::<String, ()>(format!("{id:?}"))) else {
        return;
    };
    let Ok(text) = serde_json::to_string(&rest) else {
        return;
    };
    let unused: BTreeSet<EntityUid> = dropped
        .iter()
        .copied()
        .filter(|id| {
            let name = Ref::Point(*id);
            def.entity(*id).is_some_and(|e| {
                matches!(e.kind, EntityKind::Point { .. }) && !e.fixed && e.axis.is_none()
            }) && !def.entities.iter().any(|e| e.kind.points().contains(id))
                && !def
                    .constraints
                    .iter()
                    .any(|c| c.kind.refs().contains(&name))
                && !def.dimensions.iter().any(|d| d.kind.refs().contains(&name))
                && !text.contains(&format!("\"{name}\""))
        })
        .collect();
    def.entities.retain(|e| !unused.contains(&e.id));
}
