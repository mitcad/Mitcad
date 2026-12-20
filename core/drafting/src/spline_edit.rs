// SPDX-License-Identifier: MIT
//! Edit Spline (mitcad#5220): a spline's fit data and control data
//! changed, the work of the command line's Edit Spline
//! (`crate::command::spline_edit_cmd`), of a fit point's grip
//! ([`crate::grips`]) and of the JSON command `drafting_edit_spline`.
//!
//! - **Fit data** (a spline that has fit points): points added, deleted,
//!   moved and kinked (a corner there), the tangents at the ends and the
//!   fit tolerance set, the spline closed or opened; after each change the
//!   control points are worked out again from the fit points, the tangents,
//!   the tolerance and the kinks ([`refit`], `fit.rs`). Purge drops the fit
//!   data and keeps the control points, so the shape stays.
//! - **Control data**: control points added (a knot inserted: the shape
//!   stays), deleted, moved and weighted, the order raised (the shape
//!   stays). Any of these drops the fit data first, as the fit points no
//!   longer give the spline.
//! - **Method:** a spline of control points takes fit points at its knots
//!   ([`SplineEdit::ToFit`]) keeping its control points and so its shape;
//!   Purge goes the other way.
//! - **Close and Open**: a fit spline is fitted again closed (one smooth
//!   curve round) or open; a spline of control points closes as a
//!   periodic spline of its control points (its first `degree` wrapped
//!   round) and opens to the clamped spline of them again.
//! - **Join**: lines, arcs, open polylines and open splines that meet the
//!   spline's ends become part of it (the joined ones erased); **Reverse**
//!   runs it the other way; **Convert to polyline** puts a polyline of
//!   points along it in its place.
//!
//! A refusal says in words why, naming no entity or coordinate.

mod fit;
pub(crate) mod nurbs;
#[cfg(test)]
mod tests;

use serde::Serialize;

use mitcad_geom2d::bulge::{BulgePath, BulgeVertex};
use mitcad_geom2d::geometry::{Curve2, Nurbs, P2, clamped_uniform_knots};

use crate::entity::{Entity, EntityKind, Polyline, Spline, Vertex};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

pub(crate) use fit::{FitSpec, fit};

/// One change of a spline.
#[derive(Clone, Debug, PartialEq)]
pub enum SplineEdit {
    /// Closes an open spline.
    Close,
    /// Opens a closed spline.
    Open,
    /// Joins lines, arcs, open polylines and open splines that meet its
    /// ends into it.
    Join(Vec<Handle>),
    /// A new fit point after (or before) the fit point `index`.
    AddFit {
        index: usize,
        before: bool,
        at: P2,
    },
    DeleteFit {
        index: usize,
    },
    /// A corner at the spline's point nearest to `at`, which becomes a
    /// fit point (or is one already).
    Kink {
        at: P2,
    },
    MoveFit {
        index: usize,
        to: P2,
    },
    /// The fit data dropped; the control points stay.
    PurgeFit,
    /// The directions at the start and end (None: free of bend).
    Tangents {
        start: Option<P2>,
        end: Option<P2>,
    },
    /// The fit tolerance (0: through the fit points).
    Tolerance(f64),
    /// A control point added at the spline's point nearest to `at`.
    AddControl {
        at: P2,
    },
    DeleteControl {
        index: usize,
    },
    /// The order (degree + 1) raised to this.
    ElevateOrder(u32),
    MoveControl {
        index: usize,
        to: P2,
    },
    Weight {
        index: usize,
        weight: f64,
    },
    /// The spline replaced by a polyline: each knot span divided into
    /// `precision` segments (at least 1).
    ToPolyline {
        precision: u32,
    },
    Reverse,
    /// Fit points at its knots for a spline of control points.
    ToFit,
}

impl SplineEdit {
    /// What it does, in words (an undo step's name).
    pub fn name(&self) -> &'static str {
        match self {
            SplineEdit::Close => "Close",
            SplineEdit::Open => "Open",
            SplineEdit::Join(_) => "Join",
            SplineEdit::AddFit { .. } => "Add fit point",
            SplineEdit::DeleteFit { .. } => "Delete fit point",
            SplineEdit::Kink { .. } => "Kink",
            SplineEdit::MoveFit { .. } => "Move fit point",
            SplineEdit::PurgeFit => "Purge fit data",
            SplineEdit::Tangents { .. } => "Tangents",
            SplineEdit::Tolerance(_) => "Fit tolerance",
            SplineEdit::AddControl { .. } => "Add control point",
            SplineEdit::DeleteControl { .. } => "Delete control point",
            SplineEdit::ElevateOrder(_) => "Elevate order",
            SplineEdit::MoveControl { .. } => "Move control point",
            SplineEdit::Weight { .. } => "Weight",
            SplineEdit::ToPolyline { .. } => "Convert to polyline",
            SplineEdit::Reverse => "Reverse",
            SplineEdit::ToFit => "Fit points",
        }
    }
}

/// What an edit left.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SplineEdited {
    /// The spline's handle (the polyline's after Convert to polyline).
    pub handle: Handle,
    /// `SPLINE`, or `LWPOLYLINE` after Convert to polyline.
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// The entities Join made part of it and erased.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub joined: Vec<Handle>,
}

const NOT_A_SPLINE: &str = "The object is no spline.";
const NO_FIT: &str = "The spline has no fit points: edit its control points.";
const NO_SUCH_FIT: &str = "The spline has no such fit point.";
const NO_SUCH_CONTROL: &str = "The spline has no such control point.";
const BAD_CURVE: &str = "The spline's knots do not fit its control points.";

/// Works its control points out again from its fit data (cubic, without
/// weights): its fit points, tangents, tolerance and kinks, open or
/// closed.
pub fn refit(s: &mut Spline) -> Result<(), String> {
    let (knots, control) = fit(&FitSpec {
        points: &s.fit,
        start: s.start_tangent,
        end: s.end_tangent,
        tolerance: s.fit_tolerance,
        kinks: &s.kinks,
        closed: s.closed,
    })?;
    s.degree = 3;
    s.knots = knots;
    s.control = control;
    s.weights.clear();
    s.periodic = false;
    Ok(())
}

/// The fit points where a spline's knots make a corner: for an interior
/// knot there `degree` times or more, the fit point the spline passes
/// there (DXF keeps no kinks: the reader finds them so).
pub fn kinks_of(s: &Spline) -> Vec<usize> {
    let Some(n) = nurbs::of(s) else {
        return Vec::new();
    };
    if s.fit.len() < 3 || n.degree < 2 {
        return Vec::new();
    }
    let (lo, hi) = n.domain();
    let size = size_of(&s.control);
    let (values, mults) = n.distinct_knots();
    let mut out = Vec::new();
    for (v, m) in values.iter().zip(mults) {
        if *v <= lo || *v >= hi || (m as usize) < n.degree {
            continue;
        }
        let at = n.point(*v);
        if let Some(i) = (1..s.fit.len()).find(|i| dist(s.fit[*i], at) <= 1e-9 * size) {
            out.push(i);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The size coordinates are judged by: the largest of 1 and the points'
/// coordinates.
fn size_of(points: &[P2]) -> f64 {
    points
        .iter()
        .fold(1.0_f64, |m, p| m.max(p[0].abs()).max(p[1].abs()))
}

fn unit(v: P2) -> Result<P2, String> {
    let l = v[0].hypot(v[1]);
    if l.is_finite() && l > 0.0 {
        Ok([v[0] / l, v[1] / l])
    } else {
        Err("A tangent has a direction: give a point other than the end.".to_string())
    }
}

/// The fit data dropped, the control points kept.
fn purge(s: &mut Spline) {
    s.fit.clear();
    s.start_tangent = None;
    s.end_tangent = None;
    s.fit_tolerance = 0.0;
    s.kinks.clear();
}

/// A spline's curve with clamped knots (a periodic one's own curve,
/// clamped at its seam), for the control point edits.
fn clamped_curve(s: &Spline) -> Result<Nurbs, String> {
    let n = nurbs::of(s).ok_or(BAD_CURVE)?;
    nurbs::clamped(&n).ok_or_else(|| BAD_CURVE.to_string())
}

/// Before a control point edit: the fit data dropped and a periodic
/// spline made the same curve with clamped knots (still closed).
fn for_control_edit(s: &mut Spline) -> Result<(), String> {
    purge(s);
    if nurbs::wrapped(s) > 0 || s.periodic {
        let n = clamped_curve(s)?;
        nurbs::set(s, n);
        s.periodic = false;
    }
    Ok(())
}

/// Whether a clamped spline is closed with its first and last control
/// points one point (they move together).
fn joined_ends(s: &Spline) -> bool {
    s.closed
        && s.control.len() > 2
        && dist(s.control[0], s.control[s.control.len() - 1]) <= 1e-12 * size_of(&s.control)
}

/// The control points a person sees and picks: a periodic spline's
/// wrapped ones once, a closed spline's last (its first) not again.
pub fn visible_control(s: &Spline) -> usize {
    let n = s.control.len();
    let wrapped = nurbs::wrapped(s);
    if wrapped > 0 {
        n - wrapped
    } else if joined_ends(s) {
        n - 1
    } else {
        n
    }
}

/// Sets control point `index` and the points that are the same point (a
/// periodic spline's wrapped twin, a closed spline's other end).
fn set_control(s: &mut Spline, index: usize, to: P2) {
    let n = s.control.len();
    let wrapped = nurbs::wrapped(s);
    s.control[index] = to;
    if wrapped > 0 && index < wrapped {
        s.control[n - wrapped + index] = to;
    } else if wrapped == 0 && s.closed && n > 2 && index == 0 {
        // A closed clamped spline's ends move together.
        let last = n - 1;
        if dist(s.control[last], s.control[0]) > 0.0 {
            s.control[last] = to;
        }
    }
}

/// The fit point nearest to `at`.
pub fn nearest_fit(s: &Spline, at: P2) -> Option<usize> {
    nearest(&s.fit, at)
}

/// The control point nearest to `at` (of those a person sees).
pub fn nearest_control(s: &Spline, at: P2) -> Option<usize> {
    nearest(&s.control[..visible_control(s)], at)
}

fn nearest(points: &[P2], at: P2) -> Option<usize> {
    points
        .iter()
        .enumerate()
        .min_by(|a, b| dist(*a.1, at).total_cmp(&dist(*b.1, at)))
        .map(|(i, _)| i)
}

/// A spline with one change made: every change but Join and Convert to
/// polyline, which change other entities too ([`edit_spline`]).
pub fn apply(s: &Spline, edit: &SplineEdit) -> Result<Spline, String> {
    let mut s = s.clone();
    let fitted = !s.fit.is_empty();
    match edit {
        SplineEdit::Close => {
            if s.closed {
                return Err("The spline is closed already.".to_string());
            }
            if fitted {
                s.closed = true;
                refit(&mut s)?;
            } else {
                let n = clamped_curve(&s)?;
                let p = n.degree;
                let mut control = n.control.clone();
                let mut weights = n.weights.clone();
                // The last point on the first one is not a point of its
                // own round a closed curve.
                if control.len() > p + 1 && dist(control[0], control[control.len() - 1]) <= 0.0 {
                    control.pop();
                    weights.pop();
                }
                if control.len() <= p {
                    return Err("The spline has too few control points to close.".to_string());
                }
                nurbs::set(&mut s, nurbs::periodic(&control, &weights, p));
                s.closed = true;
                s.periodic = true;
            }
        }
        SplineEdit::Open => {
            if !s.closed {
                return Err("The spline is open already.".to_string());
            }
            if fitted {
                s.closed = false;
                refit(&mut s)?;
            } else {
                let wrapped = nurbs::wrapped(&s);
                if wrapped > 0 {
                    let n = s.control.len() - wrapped;
                    s.control.truncate(n);
                    if !s.weights.is_empty() {
                        s.weights.truncate(n);
                    }
                    let p = s.degree as usize;
                    s.knots = clamped_uniform_knots(n, p);
                } else {
                    // A closed clamped spline loses the span that closes it.
                    let n = clamped_curve(&s)?;
                    let (values, _) = n.distinct_knots();
                    let (lo, hi) = n.domain();
                    let last_inner = values
                        .iter()
                        .copied()
                        .rfind(|k| *k > lo && *k < hi)
                        .ok_or("The spline has one span only: it cannot be opened.")?;
                    let piece = n
                        .piece(lo, last_inner)
                        .ok_or_else(|| BAD_CURVE.to_string())?;
                    nurbs::set(&mut s, piece);
                }
                s.closed = false;
                s.periodic = false;
            }
        }
        SplineEdit::AddFit { index, before, at } => {
            if !fitted {
                return Err(NO_FIT.to_string());
            }
            if *index >= s.fit.len() {
                return Err(NO_SUCH_FIT.to_string());
            }
            let pos = if *before { *index } else { index + 1 };
            s.fit.insert(pos, *at);
            for k in &mut s.kinks {
                if *k >= pos {
                    *k += 1;
                }
            }
            refit(&mut s)?;
        }
        SplineEdit::DeleteFit { index } => {
            if !fitted {
                return Err(NO_FIT.to_string());
            }
            if *index >= s.fit.len() {
                return Err(NO_SUCH_FIT.to_string());
            }
            let least = if s.closed { 3 } else { 2 };
            if s.fit.len() <= least {
                return Err(if s.closed {
                    "A closed spline keeps three fit points at least.".to_string()
                } else {
                    "A spline keeps two fit points at least.".to_string()
                });
            }
            s.fit.remove(*index);
            s.kinks.retain(|k| k != index);
            for k in &mut s.kinks {
                if *k > *index {
                    *k -= 1;
                }
            }
            refit(&mut s)?;
        }
        SplineEdit::Kink { at } => {
            if !fitted {
                return Err(NO_FIT.to_string());
            }
            let n = nurbs::of(&s).ok_or(BAD_CURVE)?;
            let curve = Curve2::Nurbs(n);
            let (t, _) = curve.closest(*at);
            let q = curve.point(t);
            let size = size_of(&s.fit);
            if let Some(i) = s.fit.iter().position(|f| dist(*f, q) <= 1e-9 * size) {
                if !s.kinks.contains(&i) {
                    s.kinks.push(i);
                    s.kinks.sort_unstable();
                }
            } else {
                // Its place among the fit points: after those the curve
                // passes before it.
                let (lo, _) = curve.domain();
                let upper = if s.closed {
                    s.fit.len()
                } else {
                    s.fit.len() - 1
                };
                let pos = s
                    .fit
                    .iter()
                    .enumerate()
                    .filter(|(i, f)| {
                        let u = if *i == 0 { lo } else { curve.closest(**f).0 };
                        u < t
                    })
                    .count()
                    .clamp(1, upper);
                s.fit.insert(pos, q);
                for k in &mut s.kinks {
                    if *k >= pos {
                        *k += 1;
                    }
                }
                s.kinks.push(pos);
                s.kinks.sort_unstable();
            }
            refit(&mut s)?;
        }
        SplineEdit::MoveFit { index, to } => {
            if !fitted {
                return Err(NO_FIT.to_string());
            }
            let Some(p) = s.fit.get_mut(*index) else {
                return Err(NO_SUCH_FIT.to_string());
            };
            *p = *to;
            refit(&mut s)?;
        }
        SplineEdit::PurgeFit => {
            if !fitted {
                return Err("The spline has no fit data to purge.".to_string());
            }
            purge(&mut s);
        }
        SplineEdit::Tangents { start, end } => {
            if !fitted {
                return Err(NO_FIT.to_string());
            }
            s.start_tangent = start.map(unit).transpose()?;
            s.end_tangent = end.map(unit).transpose()?;
            refit(&mut s)?;
        }
        SplineEdit::Tolerance(t) => {
            if !fitted {
                return Err(NO_FIT.to_string());
            }
            if !(t.is_finite() && *t >= 0.0) {
                return Err("A fit tolerance is 0 or more.".to_string());
            }
            s.fit_tolerance = *t;
            refit(&mut s)?;
        }
        SplineEdit::AddControl { at } => {
            for_control_edit(&mut s)?;
            let n = nurbs::of(&s).ok_or(BAD_CURVE)?;
            let (t, _) = Curve2::Nurbs(n.clone()).closest(*at);
            let inserted = n
                .insert_knot(t)
                .ok_or("A control point cannot be added there: pick a point inside the spline.")?;
            nurbs::set(&mut s, inserted.spline);
        }
        SplineEdit::DeleteControl { index } => {
            for_control_edit(&mut s)?;
            if *index >= visible_control(&s) {
                return Err(NO_SUCH_CONTROL.to_string());
            }
            let n = nurbs::of(&s).ok_or(BAD_CURVE)?;
            let removed = n.remove_control_point(*index).ok_or_else(|| {
                format!(
                    "A spline of order {} keeps {} control points at least.",
                    n.degree + 1,
                    n.degree + 1
                )
            })?;
            nurbs::set(&mut s, removed.spline);
            if s.closed && !joined_ends(&s) {
                s.closed = false;
            }
        }
        SplineEdit::ElevateOrder(order) => {
            let order = *order as usize;
            let current = s.degree as usize + 1;
            if order <= current || order > nurbs::MAX_DEGREE + 1 {
                return Err(format!(
                    "The new order is above the spline's order ({current}) and {} at most.",
                    nurbs::MAX_DEGREE + 1
                ));
            }
            for_control_edit(&mut s)?;
            let n = nurbs::of(&s).ok_or(BAD_CURVE)?;
            let raised = nurbs::elevated(&n, order - current)
                .ok_or("The order cannot be raised: the spline's knots do not allow it.")?;
            nurbs::set(&mut s, raised);
        }
        SplineEdit::MoveControl { index, to } => {
            if *index >= visible_control(&s) {
                return Err(NO_SUCH_CONTROL.to_string());
            }
            purge(&mut s);
            set_control(&mut s, *index, *to);
        }
        SplineEdit::Weight { index, weight } => {
            if *index >= visible_control(&s) {
                return Err(NO_SUCH_CONTROL.to_string());
            }
            if !(weight.is_finite() && *weight > 0.0) {
                return Err("A control point's weight is above 0.".to_string());
            }
            purge(&mut s);
            let n = s.control.len();
            if s.weights.len() != n {
                s.weights = vec![1.0; n];
            }
            let wrapped = nurbs::wrapped(&s);
            s.weights[*index] = *weight;
            if wrapped > 0 && *index < wrapped {
                s.weights[n - wrapped + index] = *weight;
            } else if wrapped == 0 && *index == 0 && joined_ends(&s) {
                s.weights[n - 1] = *weight;
            }
            if s.weights.iter().all(|w| *w == 1.0) {
                s.weights.clear();
            }
        }
        SplineEdit::Reverse => {
            let n = nurbs::of(&s).ok_or(BAD_CURVE)?;
            nurbs::set(&mut s, nurbs::reversed(&n));
            if fitted {
                let count = s.fit.len();
                if s.closed {
                    // Still from the first point, the other way round.
                    s.fit[1..].reverse();
                    s.kinks = s.kinks.iter().map(|k| (count - k) % count).collect();
                } else {
                    s.fit.reverse();
                    s.kinks = s.kinks.iter().map(|k| count - 1 - k).collect();
                }
                s.kinks.sort_unstable();
                let (start, end) = (s.start_tangent, s.end_tangent);
                s.start_tangent = end.map(|t| [-t[0], -t[1]]);
                s.end_tangent = start.map(|t| [-t[0], -t[1]]);
            }
        }
        SplineEdit::ToFit => {
            if fitted {
                return Err("The spline has fit points already.".to_string());
            }
            to_fit(&mut s)?;
        }
        SplineEdit::Join(_) | SplineEdit::ToPolyline { .. } => {
            return Err("Join and Convert to polyline change the drawing.".to_string());
        }
    }
    Ok(s)
}

/// A spline of control points given fit points at its knots, its
/// control points kept (the same shape): the points at its distinct
/// knots, the directions at its ends, its corners as kinks.
fn to_fit(s: &mut Spline) -> Result<(), String> {
    if s.periodic || nurbs::wrapped(s) > 0 {
        let n = clamped_curve(s)?;
        nurbs::set(s, n);
        s.periodic = false;
    }
    let n = nurbs::of(s).ok_or(BAD_CURVE)?;
    let (lo, hi) = n.domain();
    let (values, mults) = n.distinct_knots();
    let mut fit = vec![n.point(lo)];
    let mut kinks = Vec::new();
    for (v, m) in values.iter().zip(&mults) {
        if *v > lo && *v < hi {
            if *m as usize >= n.degree {
                kinks.push(fit.len());
            }
            fit.push(n.point(*v));
        }
    }
    fit.push(n.point(hi));
    let size = size_of(&fit);
    let closed = dist(fit[0], fit[fit.len() - 1]) <= 1e-9 * size;
    if closed {
        fit.pop();
        if fit.len() < 3 {
            return Err("The spline has too few knots to take fit points.".to_string());
        }
        s.closed = true;
    } else {
        let tangent = |t: f64| unit(n.eval(t)[1]).ok();
        s.start_tangent = tangent(lo);
        s.end_tangent = tangent(hi);
    }
    s.fit = fit;
    s.kinks = kinks;
    s.fit_tolerance = 0.0;
    Ok(())
}

/// A spline's polyline: each knot span divided into `precision` steps
/// (at least 1), closed when the spline is.
pub fn polyline_of(s: &Spline, precision: u32) -> Result<Polyline, String> {
    let n = clamped_curve(s)?;
    let mut points = nurbs::points_along(&n, precision.max(1) as usize);
    let closed = n.is_closed();
    if closed && points.len() > 2 {
        points.pop();
    }
    points.dedup();
    Ok(Polyline {
        vertices: points.into_iter().map(Vertex::at).collect(),
        closed,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    })
}

/// The pieces of an entity Join takes, from its start to its end.
fn pieces_of(kind: &EntityKind) -> Result<Vec<Nurbs>, String> {
    let takes = "Join takes lines, arcs, open polylines and open splines.";
    match kind {
        EntityKind::Line(l) => Ok(vec![nurbs::line(l.start, l.end)]),
        EntityKind::Arc(a) => {
            let mut end = a.end_angle;
            while end <= a.start_angle {
                end += std::f64::consts::TAU;
            }
            Ok(vec![nurbs::arc(a.center, a.radius, a.start_angle, end)])
        }
        EntityKind::Polyline(p) if !p.closed && p.vertices.len() >= 2 => {
            let path = BulgePath::new(
                p.vertices
                    .iter()
                    .map(|v| BulgeVertex {
                        at: v.at,
                        bulge: v.bulge,
                        widths: [v.start_width, v.end_width],
                    })
                    .collect(),
                false,
            );
            let mut out = Vec::new();
            for (i, curve) in path.curves().iter().enumerate() {
                let piece = match curve {
                    Curve2::Line { a, b } => nurbs::line(*a, *b),
                    Curve2::Arc {
                        center,
                        radius,
                        start,
                        end,
                    } => nurbs::arc(*center, *radius, *start, *end),
                    _ => return Err(takes.to_string()),
                };
                // A clockwise segment's arc runs from its end.
                let from = p.vertices[i].at;
                let first = piece.control[0];
                let last = piece.control[piece.control.len() - 1];
                out.push(if dist(last, from) < dist(first, from) {
                    nurbs::reversed(&piece)
                } else {
                    piece
                });
            }
            Ok(out)
        }
        EntityKind::Polyline(_) => Err("A closed polyline cannot be joined.".to_string()),
        EntityKind::Spline(s) => {
            if s.closed || s.periodic {
                return Err("A closed spline cannot be joined.".to_string());
            }
            Ok(vec![clamped_curve(s)?])
        }
        _ => Err(takes.to_string()),
    }
}

/// The ends of a clamped curve.
fn ends(n: &Nurbs) -> (P2, P2) {
    (n.control[0], n.control[n.control.len() - 1])
}

/// The spline with the others joined at its ends, as one curve.
fn joined(s: &Spline, others: &[(Handle, EntityKind)]) -> Result<Spline, String> {
    if s.closed || s.periodic {
        return Err("A closed spline cannot be joined to.".to_string());
    }
    let mut chain: Vec<Nurbs> = vec![clamped_curve(s)?];
    let mut rest: Vec<Vec<Nurbs>> = others
        .iter()
        .map(|(_, k)| pieces_of(k))
        .collect::<Result<_, _>>()?;
    let size = chain[0]
        .control
        .iter()
        .chain(rest.iter().flatten().flat_map(|n| n.control.iter()))
        .fold(1.0_f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let tol = 1e-6 * size;
    while !rest.is_empty() {
        let start = ends(&chain[0]).0;
        let end = ends(&chain[chain.len() - 1]).1;
        let found = rest.iter().position(|pieces| {
            let (a, b) = (ends(&pieces[0]).0, ends(&pieces[pieces.len() - 1]).1);
            dist(a, end) <= tol
                || dist(b, end) <= tol
                || dist(a, start) <= tol
                || dist(b, start) <= tol
        });
        let Some(i) = found else {
            return Err("The objects do not meet the spline's ends.".to_string());
        };
        let pieces = rest.remove(i);
        let (a, b) = (ends(&pieces[0]).0, ends(&pieces[pieces.len() - 1]).1);
        let backwards = || -> Vec<Nurbs> { pieces.iter().rev().map(nurbs::reversed).collect() };
        if dist(a, end) <= tol {
            chain.extend(pieces.iter().cloned());
        } else if dist(b, end) <= tol {
            chain.extend(backwards());
        } else if dist(b, start) <= tol {
            let mut before = pieces.clone();
            before.append(&mut chain);
            chain = before;
        } else {
            let mut before = backwards();
            before.append(&mut chain);
            chain = before;
        }
    }
    let whole = nurbs::joined(&chain).ok_or("The objects cannot be made one spline.")?;
    let closed = whole.is_closed();
    let mut out = s.clone();
    purge(&mut out);
    nurbs::set(&mut out, whole);
    out.closed = closed;
    out.periodic = false;
    Ok(out)
}

/// The space's entity of a handle.
fn entity_of(drafting: &Drafting, space: &SpaceId, h: Handle) -> Result<Entity, String> {
    drafting
        .space(space)
        .ok_or("The drawing has no such space.")?
        .get(h)
        .map(|e| (**e).clone())
        .ok_or_else(|| "The object is not in this space.".to_string())
}

/// Gives an entity another geometry, keeping its handle, properties and
/// place in the draw order.
fn put(
    drafting: &mut Drafting,
    space: &SpaceId,
    mut e: Entity,
    kind: EntityKind,
) -> Result<(), String> {
    e.kind = kind;
    drafting.place(&mut e);
    let store = drafting
        .space_mut(space)
        .ok_or("The drawing has no such space.")?;
    if store.replace(e) {
        Ok(())
    } else {
        Err("The object is not in this space.".to_string())
    }
}

/// Changes the spline `handle` of a space by one edit: the spline in its
/// place (a polyline after Convert to polyline), the entities Join takes
/// erased.
pub fn edit_spline(
    drafting: &mut Drafting,
    space: &SpaceId,
    handle: Handle,
    edit: &SplineEdit,
) -> Result<SplineEdited, String> {
    let e = entity_of(drafting, space, handle)?;
    let EntityKind::Spline(s) = &e.kind else {
        return Err(NOT_A_SPLINE.to_string());
    };
    let done = |kind: &'static str, joined: Vec<Handle>| SplineEdited {
        handle,
        kind,
        joined,
    };
    match edit {
        SplineEdit::ToPolyline { precision } => {
            if *precision > 99 {
                return Err("A precision is 0 to 99.".to_string());
            }
            let polyline = polyline_of(s, *precision)?;
            put(drafting, space, e, EntityKind::Polyline(polyline))?;
            Ok(done("LWPOLYLINE", Vec::new()))
        }
        SplineEdit::Join(handles) => {
            let mut others = Vec::new();
            for h in handles {
                if *h == handle || others.iter().any(|(o, _)| o == h) {
                    continue;
                }
                let other = entity_of(drafting, space, *h)?;
                others.push((*h, other.kind));
            }
            if others.is_empty() {
                return Err("Select the objects to join to the spline.".to_string());
            }
            let changed = joined(s, &others)?;
            put(drafting, space, e, EntityKind::Spline(changed))?;
            let store = drafting
                .space_mut(space)
                .ok_or("The drawing has no such space.")?;
            let gone: Vec<Handle> = others.iter().map(|(h, _)| *h).collect();
            store.remove_many(&gone);
            Ok(done("SPLINE", gone))
        }
        _ => {
            let changed = apply(s, edit)?;
            put(drafting, space, e, EntityKind::Spline(changed))?;
            Ok(done("SPLINE", Vec::new()))
        }
    }
}
