// SPDX-License-Identifier: MIT
//! Simplify Spline (mitcad#5550, GitHub mitcad/Mitcad#1373): one spline
//! loses the points its shape does not need, within a tolerance, changed
//! in place.
//!
//! - **What it takes:** one open or closed spline, through fit points or
//!   by control points (rational ones too). It stays the same curve (its
//!   id and kind, its degree and rationality); no point is added.
//! - **How:** greedy removal by Remove Point's own operation
//!   ([`SketchEdit::remove_spline_point`], `spline_points.rs`). Each step
//!   tries every point that may go: a fit point's spline is fitted again
//!   through the rest ([`mitcad_solver::fitted_spline_2d`], the solve's
//!   own interpolation), a control point goes with one knot
//!   ([`Nurbs::remove_control_point`]). The trial nearest the original
//!   spline wins (on a tie the first in the stored order), and is made when
//!   it is within the tolerance. The spline is solved again after each
//!   removal, and the steps end when no trial is within the tolerance.
//! - **Deviation:** measured both ways by sampling, as Convert to Curve
//!   measures its fit (`to_curve.rs`): from points along the spline as it
//!   was when the command started to the trial, and from points along the
//!   trial back to it; the larger distance counts.
//! - **Kept:** an open spline's ends and a closed control point spline's
//!   closing point (both its ends); points other curves use; with Keep
//!   Constrained Points (the default) points with a constraint or a
//!   dimension, fixed points and fit points with their own tangent;
//!   without it those may go, and their constraints and dimensions go
//!   with them (`removed_conditions`). A control point spline's corners
//!   (an interior knot as often as the degree): the corner's point and
//!   its knot stay, and a trial that would turn the corner's directions on
//!   either side is not made; a closed one's directions at its closing
//!   point alike. With Keep End Directions (the default) an open spline's
//!   end directions: a control point spline's trial must keep them (within
//!   rounding: an exact knot removal does), a fit point spline's ends get
//!   their own tangents in the directions they have (an end a Tangent or
//!   Smooth already holds keeps that). A trial that would move a point
//!   that stays put (shared, fixed, constrained, an end, a corner's point,
//!   listed twice) is not made. Conditions on the curve itself stay.
//! - **Checked:** the sketch is solved once more at the end; when the
//!   solved spline is further from the original than the tolerance, or
//!   the sketch does not solve, the command is refused in words and
//!   nothing changes.
//! - **Unchanged, with the reason:** the spline has the fewest points its
//!   kind needs, every point it has is kept, or no point can go within the
//!   tolerance ([`Unchanged`]).
//! - **Refused:** a curve that is no spline, a projected spline, one a
//!   derived offset computes (or a linked Convert to Curve, or a block
//!   instance: [`SketchEdit::shape_editable`]), an equation curve, a fixed
//!   spline, a tolerance that is not a positive number.
//!
//! A pattern's spline is freed from its pattern as Remove Point frees it.

use std::collections::BTreeSet;

use super::edit::SketchEdit;
use super::geometry::{Curve2, Nurbs, P2};
use super::solve::Solved;
use super::spline_tangents::{FitTangent, HandleDrag, held_ends};
use super::{ConstraintUid, EntityKind, Ref};
use crate::ids::EntityUid;

/// The tolerance when none is given, in millimetres.
pub const DEFAULT_TOLERANCE: f64 = 0.01;

/// Points sampled per knot span of a spline for the deviation.
const SAMPLES_PER_SPAN: usize = 12;

/// The fewest points sampled along a spline for the deviation.
const MIN_SAMPLES: usize = 64;

/// How far a kept direction (an end's, a corner's) may turn, radians: as
/// far as rounding takes an exact knot removal.
const DIRECTION_TOLERANCE: f64 = 1e-8;

/// What Simplify Spline is asked for besides the spline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimplifyOptions {
    /// How far the simplified spline may be from the original, mm.
    pub tolerance: f64,
    /// Keep points with a constraint or dimension, fixed points and fit
    /// points with their own tangent.
    pub keep_constrained: bool,
    /// Keep an open spline's end directions.
    pub keep_end_directions: bool,
}

impl Default for SimplifyOptions {
    fn default() -> Self {
        Self {
            tolerance: DEFAULT_TOLERANCE,
            keep_constrained: true,
            keep_end_directions: true,
        }
    }
}

impl SimplifyOptions {
    /// The tolerance a finite number above zero.
    pub fn check(&self) -> Result<(), String> {
        if !(self.tolerance.is_finite() && self.tolerance > 0.0) {
            return Err(crate::said(
                "the tolerance must be a number greater than 0",
                format!("tolerance {}: a finite number above 0", self.tolerance),
            ));
        }
        Ok(())
    }
}

/// Why a spline stays as it was (not a refusal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unchanged {
    /// It has the fewest points its kind needs.
    Fewest,
    /// Every point it has is kept.
    AllKept,
    /// No point can go within the tolerance.
    NoneWithin,
}

impl Unchanged {
    /// Its name in the command's answer.
    pub fn name(self) -> &'static str {
        match self {
            Self::Fewest => "fewest_points",
            Self::AllKept => "all_kept",
            Self::NoneWithin => "none_within_tolerance",
        }
    }

    /// The reason in words.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Fewest => "the spline has the fewest points it can have",
            Self::AllKept => "every point of the spline is kept",
            Self::NoneWithin => "no point can be removed within the tolerance",
        }
    }
}

/// What Simplify Spline did.
#[derive(Debug, Clone, PartialEq)]
pub struct Simplified {
    /// Its points before and after (a closed control point spline's
    /// closing point once).
    pub before: usize,
    pub after: usize,
    /// The points removed, in the order they went.
    pub removed: Vec<EntityUid>,
    /// The constraints and dimensions that went with them.
    pub removed_conditions: Vec<ConstraintUid>,
    /// How far the result is from the original, mm (0 when unchanged).
    pub deviation: f64,
    /// Why nothing changed; None when points went.
    pub unchanged: Option<Unchanged>,
    /// The spline as it was when the command started.
    pub original: Curve2,
}

impl Simplified {
    pub fn changed(&self) -> bool {
        !self.removed.is_empty()
    }
}

/// A curve with points sampled along it.
struct Sampled {
    curve: Curve2,
    samples: Vec<(f64, P2)>,
}

impl Sampled {
    fn new(curve: Curve2) -> Self {
        let samples = samples(&curve);
        Self { curve, samples }
    }
}

/// Points along a curve: [`SAMPLES_PER_SPAN`] in each knot span of a
/// spline, at least [`MIN_SAMPLES`], both ends included.
fn samples(curve: &Curve2) -> Vec<(f64, P2)> {
    let (lo, hi) = curve.domain();
    let mut breaks = vec![lo];
    if let Curve2::Nurbs(n) = curve {
        let (knots, _) = n.distinct_knots();
        breaks.extend(knots.into_iter().filter(|k| *k > lo && *k < hi));
    }
    breaks.push(hi);
    let spans = breaks.len() - 1;
    let per = SAMPLES_PER_SPAN.max(MIN_SAMPLES.div_ceil(spans.max(1)));
    let mut out = Vec::with_capacity(spans * per + 1);
    for w in breaks.windows(2) {
        for j in 0..per {
            let t = w[0] + (w[1] - w[0]) * j as f64 / per as f64;
            out.push((t, curve.point(t)));
        }
    }
    out.push((hi, curve.point(hi)));
    out
}

/// The distance from `p` to `curve`: a Newton search from `hint`, and the
/// whole curve searched where that ends further than `refine_above` (the
/// local search may stop at a place that is not the nearest).
fn distance(curve: &Curve2, p: P2, hint: f64, refine_above: f64) -> f64 {
    let (_, d) = curve.closest_near(p, hint);
    if d > refine_above {
        d.min(curve.closest(p).1)
    } else {
        d
    }
}

/// How far `candidate` is from `original`, both ways: the samples nearest
/// the parameter `focus` first, where a removal changes the curve most.
/// With `early`, None as soon as it is more than `limit`; else the whole
/// deviation.
fn deviation(
    original: &Sampled,
    candidate: &Curve2,
    focus: f64,
    limit: f64,
    early: bool,
) -> Option<f64> {
    let refine = |worst: f64| (0.5 * limit).max(worst);
    let near_focus = |samples: &[(f64, P2)]| {
        let mut order: Vec<(f64, P2)> = samples.to_vec();
        order.sort_by(|a, b| (a.0 - focus).abs().total_cmp(&(b.0 - focus).abs()));
        order
    };
    let mut worst: f64 = 0.0;
    for (t, p) in near_focus(&original.samples) {
        let d = distance(candidate, p, t, refine(worst));
        if !d.is_finite() {
            return None;
        }
        worst = worst.max(d);
        if early && worst > limit {
            return None;
        }
    }
    for (t, p) in near_focus(&samples(candidate)) {
        let d = distance(&original.curve, p, t, refine(worst));
        if !d.is_finite() {
            return None;
        }
        worst = worst.max(d);
        if early && worst > limit {
            return None;
        }
    }
    Some(worst)
}

/// The points a spline lists: its fit points or its control points.
fn listed(kind: &EntityKind) -> Vec<EntityUid> {
    match kind {
        EntityKind::FittedSpline { points, .. } => points.clone(),
        EntityKind::Spline { control, .. } => control.clone(),
        _ => Vec::new(),
    }
}

/// Its points, each once.
fn distinct(points: &[EntityUid]) -> usize {
    points.iter().collect::<BTreeSet<_>>().len()
}

/// The fewest points the spline's kind keeps (as Remove Point refuses).
fn fewest(kind: &EntityKind) -> usize {
    match kind {
        EntityKind::FittedSpline { closed: false, .. } => 2,
        EntityKind::FittedSpline { closed: true, .. } => 3,
        EntityKind::Spline { degree, .. } => *degree as usize + 1,
        _ => usize::MAX,
    }
}

/// The values of a control point spline's corner knots: interior knots
/// there as often as the degree (the curve passes through a control point
/// there and may turn), with that point's index.
fn corners(n: &Nurbs) -> Vec<(f64, usize)> {
    let (lo, hi) = n.domain();
    let p = n.degree;
    let mut out = Vec::new();
    let mut i = 0;
    while i < n.knots.len() {
        let v = n.knots[i];
        let mut r = i;
        while r + 1 < n.knots.len() && n.knots[r + 1] == v {
            r += 1;
        }
        if v > lo && v < hi && r + 1 - i >= p && i >= 1 {
            // The curve passes through the point before the knot's first
            // index there.
            out.push((v, i - 1));
        }
        i = r + 1;
    }
    out
}

/// How far two directions turn apart, radians (π where one has none).
fn turn(a: P2, b: P2) -> f64 {
    let (la, lb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
    if !(la > 0.0 && lb > 0.0) {
        return std::f64::consts::PI;
    }
    let cross = a[0] * b[1] - a[1] * b[0];
    let dot = a[0] * b[0] + a[1] * b[1];
    cross.atan2(dot).abs()
}

/// Whether a control point spline `trial` keeps the corners of `original`
/// where they are with their directions on both sides, and with `ends`
/// the directions at both ends of its domain (an open spline's ends, a
/// closed one's closing point).
fn keeps_directions(original: &Nurbs, trial: &Nurbs, ends: bool) -> bool {
    let size = original
        .control
        .iter()
        .fold(1.0_f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let near = |a: P2, b: P2| super::geometry::dist(a, b) <= 1e-9 * size;
    let sub = |a: P2, b: P2| [a[0] - b[0], a[1] - b[1]];
    let (before, after) = (corners(original), corners(trial));
    if before.len() != after.len() {
        return false;
    }
    for ((u, c), (v, d)) in before.iter().zip(&after) {
        let (o, t) = (&original.control, &trial.control);
        if u != v || *c + 1 >= o.len() || *d + 1 >= t.len() || *c == 0 || *d == 0 {
            return false;
        }
        if !near(o[*c], t[*d])
            || turn(sub(o[*c], o[*c - 1]), sub(t[*d], t[*d - 1])) > DIRECTION_TOLERANCE
            || turn(sub(o[*c + 1], o[*c]), sub(t[*d + 1], t[*d])) > DIRECTION_TOLERANCE
        {
            return false;
        }
    }
    if ends {
        let (lo, hi) = original.domain();
        if trial.domain() != (lo, hi) {
            return false;
        }
        for t in [lo, hi] {
            if turn(original.eval(t)[1], trial.eval(t)[1]) > DIRECTION_TOLERANCE {
                return false;
            }
        }
    }
    true
}

impl SketchEdit<'_> {
    /// Simplify Spline (see the module documentation): the points of the
    /// spline `id` that can go within the options' tolerance removed, one
    /// at a time. Unchanged with the reason where none can; refused in
    /// words for what it does not take, and where the sketch, solved at the
    /// end, would be further off than the tolerance.
    pub fn simplify_spline(
        &mut self,
        id: EntityUid,
        options: &SimplifyOptions,
    ) -> Result<Simplified, String> {
        options.check()?;
        let entity = self.curve(id)?;
        let kind = entity.kind.clone();
        let fixed = entity.fixed;
        if !matches!(
            kind,
            EntityKind::Spline { .. } | EntityKind::FittedSpline { .. }
        ) {
            return Err(crate::said(
                "Simplify Spline takes a spline",
                format!("c{} is not a spline", id.0),
            ));
        }
        if self.def.equations.iter().any(|q| q.curve == id) {
            return Err(crate::said(
                "an equation curve follows its formulas: change the formulas instead",
                format!("c{} is an equation curve", id.0),
            ));
        }
        if fixed {
            return Err(crate::said(
                "the spline is fixed: unfix it to simplify it",
                format!("c{} is fixed", id.0),
            ));
        }
        self.shape_editable(id)?;
        let solved = self.solved()?;
        let original = solved
            .curves
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("curve c{} is not solved", id.0))?;
        let Curve2::Nurbs(first) = &original else {
            return Err(format!("c{} is not solved as a spline", id.0));
        };
        let first = first.clone();
        let reference = Sampled::new(original.clone());
        let conditions_before = self.condition_ids();
        let before = distinct(&listed(&kind));
        let mut result = Simplified {
            before,
            after: before,
            removed: Vec::new(),
            removed_conditions: Vec::new(),
            deviation: 0.0,
            unchanged: None,
            original,
        };
        if listed(&kind).len() <= fewest(&kind) {
            result.unchanged = Some(Unchanged::Fewest);
            return Ok(result);
        }
        if options.keep_end_directions {
            self.hold_fit_end_directions(id, &solved, &first);
        }
        let mut any_candidate = false;
        loop {
            let kind = self.curve(id)?.kind.clone();
            if listed(&kind).len() <= fewest(&kind) {
                break;
            }
            let solved = self.solved()?;
            let Some(Curve2::Nurbs(current)) = solved.curves.get(&id).cloned() else {
                break;
            };
            let candidates = self.simplify_candidates(id, &kind, &current, options);
            if candidates.is_empty() {
                break;
            }
            any_candidate = true;
            let shown = Curve2::Nurbs(current.clone());
            let mut best: Option<(EntityUid, f64)> = None;
            for (index, point) in &candidates {
                let Some(trial) = self.simplify_trial(
                    id,
                    &kind,
                    &solved,
                    &current,
                    &first,
                    *index,
                    options.keep_end_directions,
                ) else {
                    continue;
                };
                let focus = solved
                    .points
                    .get(point)
                    .map(|at| shown.closest(*at).0)
                    .unwrap_or(current.domain().0);
                let limit = best.map_or(options.tolerance, |(_, d)| d.min(options.tolerance));
                if let Some(d) = deviation(&reference, &trial, focus, limit, true)
                    && best.is_none_or(|(_, b)| d < b)
                {
                    best = Some((*point, d));
                }
            }
            let Some((point, _)) = best else {
                break;
            };
            self.remove_spline_point(id, point)?;
            result.removed.push(point);
        }
        if result.removed.is_empty() {
            // The end tangents Keep End Directions gave go again.
            if let Some(e) = self.def.entity_mut(id) {
                e.kind = kind;
            }
            result.unchanged = Some(if any_candidate {
                Unchanged::NoneWithin
            } else {
                Unchanged::AllKept
            });
            return Ok(result);
        }
        // The final check: the sketch solved with the spline as it is now.
        let solved = self.solved().map_err(|e| {
            mitcad_model_base::notice::said_after(
                "the simplified spline does not solve with the sketch: ",
                &format!("c{}: ", id.0),
                &e,
            )
        })?;
        let shown = solved
            .curves
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("curve c{} is not solved", id.0))?;
        let measured = deviation(
            &reference,
            &shown,
            shown.domain().0,
            options.tolerance,
            false,
        )
        .unwrap_or(f64::INFINITY);
        if measured.is_nan() || measured > options.tolerance * (1.0 + 1e-9) {
            return Err(crate::said(
                "once the sketch is solved the simplified spline is further from the \
                 original than the tolerance: nothing changes",
                format!(
                    "c{} solved is {measured} mm from the original, tolerance {} mm",
                    id.0, options.tolerance
                ),
            ));
        }
        let kind = self.curve(id)?.kind.clone();
        result.after = distinct(&listed(&kind));
        result.deviation = measured;
        let after = self.condition_ids();
        result.removed_conditions = conditions_before.difference(&after).copied().collect();
        Ok(result)
    }

    /// The ids of the sketch's constraints and dimensions.
    fn condition_ids(&self) -> BTreeSet<ConstraintUid> {
        self.def
            .constraints
            .iter()
            .map(|c| c.id)
            .chain(self.def.dimensions.iter().map(|d| d.id))
            .collect()
    }

    /// Whether a constraint or a dimension names the point.
    fn point_constrained(&self, point: EntityUid) -> bool {
        let named = Ref::Point(point);
        self.def
            .constraints
            .iter()
            .any(|c| c.kind.refs().contains(&named))
            || self
                .def
                .dimensions
                .iter()
                .any(|d| d.kind.refs().contains(&named))
    }

    /// Whether another curve uses the point.
    fn point_shared(&self, id: EntityUid, point: EntityUid) -> bool {
        self.def
            .entities
            .iter()
            .any(|e| e.id != id && e.kind.points().contains(&point))
    }

    /// A point that a trial must not move: shared with another curve,
    /// fixed, constrained or listed twice.
    fn stays_put(&self, id: EntityUid, list: &[EntityUid], point: EntityUid) -> bool {
        list.iter().filter(|p| **p == point).count() > 1
            || self.point_shared(id, point)
            || self.def.entity(point).is_some_and(|e| e.fixed)
            || self.point_constrained(point)
    }

    /// The indices of a control point spline's points that neither go nor
    /// move: its ends (a closed one's closing point) and its corners'
    /// points.
    fn kept_indices(list: &[EntityUid], spline: &Nurbs) -> BTreeSet<usize> {
        let n = list.len();
        let mut kept = BTreeSet::new();
        if n >= 2 {
            kept.extend([0, n - 1]);
        }
        kept.extend(corners(spline).into_iter().map(|(_, c)| c));
        kept
    }

    /// The points that may go this step, with their index in the list, in
    /// the stored order (see the module documentation).
    fn simplify_candidates(
        &self,
        id: EntityUid,
        kind: &EntityKind,
        current: &Nurbs,
        options: &SimplifyOptions,
    ) -> Vec<(usize, EntityUid)> {
        let list = listed(kind);
        let n = list.len();
        let (open, own) = match kind {
            EntityKind::FittedSpline {
                closed, tangents, ..
            } => (!*closed, tangents.iter().map(|t| t.point).collect()),
            EntityKind::Spline { .. } => (list.first() != list.last(), Vec::new()),
            _ => return Vec::new(),
        };
        let kept = match kind {
            EntityKind::Spline { .. } => Self::kept_indices(&list, current),
            _ => BTreeSet::new(),
        };
        list.iter()
            .enumerate()
            .filter(|(i, p)| {
                let twice = list.iter().filter(|q| q == p).count() > 1;
                let end = open && (*i == 0 || *i + 1 == n);
                let constrained = self.point_constrained(**p)
                    || self.def.entity(**p).is_some_and(|e| e.fixed)
                    || own.contains(*p);
                !(twice
                    || end
                    || kept.contains(i)
                    || self.point_shared(id, **p)
                    || (options.keep_constrained && constrained))
            })
            .map(|(i, p)| (i, *p))
            .collect()
    }

    /// The spline without its point `index`, as Remove Point would make
    /// it from the solve `solved` (`current` the spline there); None where
    /// Remove Point would refuse it or it would move a point that stays put
    /// (see [`Self::stays_put`]) or an end or a corner's point
    /// ([`Self::kept_indices`]), and where a control point spline would
    /// not keep the corners and directions of `original`
    /// ([`keeps_directions`]: its end directions with
    /// `keep_end_directions`, a closed one's at its closing point always).
    #[allow(clippy::too_many_arguments)]
    fn simplify_trial(
        &self,
        id: EntityUid,
        kind: &EntityKind,
        solved: &Solved,
        current: &Nurbs,
        original: &Nurbs,
        index: usize,
        keep_end_directions: bool,
    ) -> Option<Curve2> {
        match kind {
            EntityKind::FittedSpline {
                points,
                closed,
                tangents,
            } => {
                let solved_own = solved.tangents.get(&id);
                let mut at = Vec::with_capacity(points.len() - 1);
                let mut own = Vec::with_capacity(points.len() - 1);
                for (i, p) in points.iter().enumerate() {
                    if i == index {
                        continue;
                    }
                    at.push(*solved.points.get(p)?);
                    let free = solved_own
                        .and_then(|list| list.iter().find(|(q, _)| q == p))
                        .map(|(_, t)| *t);
                    own.push(
                        free.or_else(|| tangents.iter().find(|t| t.point == *p).map(|t| t.tangent)),
                    );
                }
                let g = mitcad_solver::fitted_spline_2d(&at, *closed, &own)?;
                Some(Curve2::Nurbs(Nurbs {
                    degree: g.degree,
                    control: g.control_points,
                    weights: g.weights,
                    knots: g.knots,
                }))
            }
            EntityKind::Spline { control, .. } => {
                if control.len() != current.control.len() {
                    return None;
                }
                let removal = current.remove_control_point(index)?;
                if corners(current).iter().any(|(k, _)| *k == removal.knot) {
                    return None;
                }
                let kept = Self::kept_indices(control, current);
                if removal
                    .moved
                    .iter()
                    .any(|j| kept.contains(j) || self.stays_put(id, control, control[*j]))
                {
                    return None;
                }
                let closed = control.first() == control.last();
                if !keeps_directions(original, &removal.spline, keep_end_directions || closed) {
                    return None;
                }
                Some(Curve2::Nurbs(removal.spline))
            }
            _ => None,
        }
    }

    /// Keep End Directions on an open fit point spline: each end that
    /// neither has its own tangent nor is held by a Tangent or Smooth gets
    /// its own tangent in the direction the spline `original` has there,
    /// so that the fit through fewer points keeps it.
    fn hold_fit_end_directions(&mut self, id: EntityUid, solved: &Solved, original: &Nurbs) {
        let Some(EntityKind::FittedSpline {
            points,
            closed: false,
            tangents,
        }) = self.def.entity(id).map(|e| e.kind.clone())
        else {
            return;
        };
        if points.len() < 2 {
            return;
        }
        let held = held_ends(&self.def, solved, id, &points, false);
        let mut total = 0.0;
        for w in points.windows(2) {
            let (Some(a), Some(b)) = (solved.points.get(&w[0]), solved.points.get(&w[1])) else {
                return;
            };
            total += super::geometry::dist(*a, *b);
        }
        if total <= 0.0 {
            return;
        }
        let free_solved = solved.tangents.get(&id);
        let (lo, hi) = original.domain();
        let mut add = Vec::new();
        for (k, (point, t)) in [(points[0], lo), (points[points.len() - 1], hi)]
            .into_iter()
            .enumerate()
        {
            let own = tangents.iter().any(|x| x.point == point)
                || free_solved.is_some_and(|list| list.iter().any(|(q, _)| *q == point));
            if own || held[k] != HandleDrag::Free {
                continue;
            }
            let d = original.eval(t)[1];
            let scale = (hi - lo) / total;
            let tangent = [d[0] * scale, d[1] * scale];
            if tangent.iter().all(|v| v.is_finite()) && (tangent[0] != 0.0 || tangent[1] != 0.0) {
                add.push(FitTangent { point, tangent });
            }
        }
        if let Some(EntityKind::FittedSpline { tangents, .. }) =
            self.def.entity_mut(id).map(|e| &mut e.kind)
        {
            tangents.extend(add);
        }
    }
}
