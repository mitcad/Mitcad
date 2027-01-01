// SPDX-License-Identifier: MIT
//! Trim, Extend and Break in a 3D sketch (mitcad#6979): one curve shortened
//! to where the sketch's other curves cross it, lengthened to what it meets,
//! or split into pieces that all stay. The rules are the planar sketch's
//! (`crate::modify`); what differs is space:
//!
//! - **Crossings.** Two curves cross where they come within the sketch's
//!   tolerance of each other ([`REACH`]). Curves that only seem to cross in
//!   a view do not.
//! - **Cuts** are those crossings (reference curves cut too) and the sketch's
//!   lone points and other curves' ends that lie on the curve.
//! - **The curve keeps its id** on its first piece, so that what later
//!   features take of the sketch stays. A piece is exactly on the old curve:
//!   a line, an arc, an elliptical arc, or a spline by control points (a
//!   fit-point spline becomes one, with its hidden control points as points).
//! - **An end made at a cut** is the point that is there, else a new one held
//!   on the crossing curve. Two curves in one plane cross with fewer freedoms
//!   than two in space, so a relation is added only where the sketch still
//!   solves with it and none is redundant ([`SpatialEdit::add_if_free`]).
//! - **Relations and dimensions** of a piece that goes go with it; those of
//!   the pieces that stay stay, on the piece they belong to. What measured
//!   the whole curve goes, said in a note.
//!
//! The sketch starts from what is shown ([`ShownSketch`]): its last solve,
//! which the stored positions may not be after a parameter changed.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_solver::SpatialSurface;
use mitcad_vec3::{add_scaled, cross, distance, dot, norm, scale, sub, unit};

use super::{SpatialEdit, curve_name, finite, point_name};
use crate::ids::EntityUid;
use crate::polygon_segments::{SegmentRef, SegmentTo};
use crate::space_curve::{SpaceCurve, SpaceSpline, meets};
use crate::spatial::{
    SpatialAxis, SpatialConstraintKind, SpatialCurve, SpatialCurveKind, SpatialDimensionKind,
    SpatialInputs, SpatialPlaneRef, SpatialSketchDef, SpatialSketchOutput, SpatialSource,
    check_curve,
};
use crate::spatial_planar::reference_curve3;
use crate::{ConstraintKind, ConstraintUid, DimensionKind, Ref, said};

type V3 = [f64; 3];

/// How near (mm) two curves come where they cross, and a point to a curve it
/// lies on: each is solved to within the solver's tolerance of its place.
pub const REACH: f64 = 10.0 * mitcad_solver::SPATIAL_TOLERANCE;
/// A cut this near (mm) to an end of the curve cuts nothing off.
const AT_END: f64 = 10.0 * REACH;
/// Samples along a curve for where another touches it.
const TOUCH_SAMPLES: usize = 256;

/// The curves of a 3D sketch where they are shown, its reference curves too,
/// and what it was solved with.
#[derive(Debug, Clone)]
pub struct ShownSketch {
    curves: BTreeMap<EntityUid, SpaceCurve>,
    inputs: SpatialInputs,
}

impl ShownSketch {
    /// From the sketch's last evaluation; refused when it did not solve.
    pub fn of(output: Option<&SpatialSketchOutput>) -> Result<Self, String> {
        let output = output.filter(|o| o.is_solved()).ok_or_else(|| {
            "the 3D sketch has no solved geometry now: repair it, or roll the timeline forward \
             to it"
                .to_owned()
        })?;
        let mut curves: BTreeMap<EntityUid, SpaceCurve> = output
            .curves
            .keys()
            .filter_map(|id| Some((*id, SpaceCurve::of(&output.local_curve(*id)?)?)))
            .collect();
        for (id, reference) in &output.references {
            if let Some(curve) = reference_curve3(reference).and_then(|c| SpaceCurve::of(&c)) {
                curves.insert(*id, curve);
            }
        }
        Ok(Self {
            curves,
            inputs: output.inputs(),
        })
    }

    pub fn curve(&self, id: EntityUid) -> Option<&SpaceCurve> {
        self.curves.get(&id)
    }

    pub(super) fn require(&self, id: EntityUid) -> Result<&SpaceCurve, String> {
        self.curves.get(&id).ok_or_else(|| {
            said(
                "the curve does not exist",
                format!("curve {} does not exist", curve_name(id)),
            )
        })
    }

    /// The sketch's extent (mm).
    fn size(&self) -> f64 {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for curve in self.curves.values() {
            for t in curve.params() {
                let p = curve.point(t);
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        let size = distance(lo, hi);
        if size.is_finite() { size.max(1.0) } else { 1.0 }
    }
}

/// One place a curve is cut.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cut {
    t: f64,
    /// The curve that crosses there; None at a point lying on the curve.
    by: Option<EntityUid>,
    /// The sketch's point there, which becomes the piece's end.
    point: Option<EntityUid>,
}

/// A piece of the old curve and the parameters it runs between; `t1 < t0`
/// runs across a closed curve's seam.
#[derive(Debug, Clone, Copy)]
struct Piece {
    id: EntityUid,
    t0: f64,
    t1: f64,
    start: EntityUid,
    end: EntityUid,
}

impl Piece {
    fn holds(&self, t: f64) -> bool {
        if self.t0 <= self.t1 {
            t >= self.t0 && t <= self.t1
        } else {
            t >= self.t0 || t <= self.t1
        }
    }
}

/// What a piece's end is to be held on, once the pieces are there.
type Hold = (EntityUid, EntityUid);

/// The place a Trim is picked at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrimPick {
    pub curve: EntityUid,
    pub at: V3,
}

/// What a Trim or a Break left of a curve: its pieces in order, the curve
/// first (none when it was deleted), and their new ends.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CutMade {
    pub pieces: Vec<EntityUid>,
    pub ends: Vec<EntityUid>,
}

/// Where a Break splits a curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpatialBreakAt {
    /// At the cuts on either side of this place.
    Crossings(V3),
    /// At the curve's point nearest to this place.
    At(V3),
    /// At this point of the sketch, which lies on the curve.
    Point(EntityUid),
}

/// What an Extend runs to besides the sketch's next curve.
#[derive(Debug, Clone, PartialEq)]
pub enum SpatialExtendTo {
    /// A construction plane, a plane of the sketch's frame or another
    /// sketch's plane.
    Plane(SpatialPlaneRef),
    /// A face of a body.
    Face(SpatialSource),
}

impl SpatialExtendTo {
    /// The relation that holds `point` on it.
    pub fn relation(&self, point: EntityUid) -> SpatialConstraintKind {
        match self {
            Self::Plane(plane) => SpatialConstraintKind::OnPlane {
                points: vec![point],
                plane: plane.clone(),
            },
            Self::Face(source) => SpatialConstraintKind::OnFace {
                point,
                source: source.clone(),
            },
        }
    }
}

/// What an Extend made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtendMade {
    /// The curve's new end; None when it closed into a full circle or
    /// ellipse.
    pub end: Option<EntityUid>,
    /// The curve of the sketch it was extended to.
    pub reached: Option<EntityUid>,
}

/// How a curve runs on past one of its ends: along its line, its circle or
/// ellipse, or a spline's end tangent.
#[derive(Debug, Clone)]
pub struct Extension {
    /// 0 at the curve's start, 1 at its end.
    end: usize,
    /// From the end outward.
    path: SpaceCurve,
    /// Its far end is the curve's other end (an arc's gap).
    closes: bool,
}

impl Extension {
    /// How `curve` runs on past its end nearest to `at`.
    fn of(curve: &SpaceCurve, id: EntityUid, at: V3, size: f64) -> Result<Self, String> {
        if curve.is_closed() {
            return Err(said(
                "a closed curve has no end to extend",
                format!("{} is closed", curve_name(id)),
            ));
        }
        let (lo, hi) = curve.domain();
        let at_end = distance(at, curve.point(hi)) <= distance(at, curve.point(lo));
        let end = usize::from(at_end);
        if let SpaceCurve::Round {
            center,
            x,
            y,
            axis,
            major,
            minor,
            start,
            end: stop,
            ..
        } = *curve
        {
            // The gap, from the end picked round to the other one.
            let around = |y: V3, axis: V3, start: f64, end: f64| SpaceCurve::Round {
                center,
                x,
                y,
                axis,
                major,
                minor,
                rise: 0.0,
                start,
                end,
                closed: false,
            };
            let turn = std::f64::consts::TAU;
            let path = if at_end {
                around(y, axis, stop, start + turn)
            } else {
                around(scale(y, -1.0), scale(axis, -1.0), -start, turn - stop)
            };
            return Ok(Self {
                end,
                path,
                closes: true,
            });
        }
        let (from, along) = curve.eval(if at_end { hi } else { lo });
        let outward = unit(if at_end { along } else { scale(along, -1.0) }).ok_or_else(|| {
            said(
                "the curve has no direction at that end to extend it along",
                format!("{} has no tangent at its end", curve_name(id)),
            )
        })?;
        Ok(Self {
            end,
            path: SpaceCurve::Line {
                a: from,
                b: add_scaled(from, outward, 10.0 * size),
            },
            closes: false,
        })
    }

    /// Where it starts: the end picked.
    pub fn from(&self) -> V3 {
        self.path.point(self.path.domain().0)
    }

    /// The first place past the end where it meets `surface`; None when it
    /// does not.
    pub fn first_on(&self, surface: &SpatialSurface) -> Option<V3> {
        let from = self.from();
        let path = match (&self.path, surface) {
            (SpaceCurve::Line { a, b }, SpatialSurface::Plane { origin, normal }) => {
                let along = unit(sub(*b, *a))?;
                let rate = dot(along, *normal);
                if rate.abs() <= 1e-9 {
                    return None;
                }
                let far = dot(sub(*origin, *a), *normal) / rate;
                return (far > AT_END).then(|| add_scaled(*a, along, far));
            }
            // As far as the surface may be, however small the sketch.
            (SpaceCurve::Line { a, b }, _) => {
                let along = unit(sub(*b, *a))?;
                let far = distance(*a, *b) + 10.0 * surface.distance_to(from).abs();
                SpaceCurve::Line {
                    a: *a,
                    b: add_scaled(*a, along, far),
                }
            }
            (path, _) => path.clone(),
        };
        let (lo, hi) = path.domain();
        let off = |t: f64| surface.distance_to(path.point(t));
        const STEPS: usize = 4096;
        let ts: Vec<f64> = (0..=STEPS)
            .map(|i| lo + (hi - lo) * i as f64 / STEPS as f64)
            .collect();
        let away = |t: f64| distance(path.point(t), from) > AT_END;
        // Where it goes through between two places on different sides.
        let through = |mut a: f64, mut b: f64| {
            let side = off(a).signum();
            for _ in 0..200 {
                let middle = 0.5 * (a + b);
                if middle <= a || middle >= b {
                    break;
                }
                if off(middle).signum() == side {
                    a = middle;
                } else {
                    b = middle;
                }
            }
            0.5 * (a + b)
        };
        // An end that lies on the surface already has left it first.
        let first = if off(lo).abs() > REACH {
            0
        } else {
            ts.iter().position(|t| away(*t) && off(*t).abs() > REACH)?
        };
        for i in first..STEPS {
            let (a, b) = (ts[i], ts[i + 1]);
            let (fa, fb) = (off(a), off(b));
            if fa.signum() != fb.signum() {
                let t = through(a, b);
                if away(t) {
                    return Some(path.point(t));
                }
                continue;
            }
            // Touching it without going through.
            if i > first && fa.abs() <= off(ts[i - 1]).abs() && fa.abs() <= fb.abs() {
                let (mut l, mut r) = (ts[i - 1], b);
                for _ in 0..100 {
                    let (x, y) = (l + (r - l) / 3.0, r - (r - l) / 3.0);
                    if off(x).abs() < off(y).abs() {
                        r = y;
                    } else {
                        l = x;
                    }
                }
                let t = 0.5 * (l + r);
                // In and out again between two samples.
                if off(t).signum() != fa.signum() {
                    return Some(path.point(through(ts[i - 1], t)));
                }
                if off(t).abs() <= REACH && away(t) {
                    return Some(path.point(t));
                }
            }
        }
        None
    }
}

/// The refusal of an extension that does not come to what was picked.
pub fn not_reached(id: EntityUid) -> String {
    said(
        "the curve does not meet that plane or face when it is extended from the end picked: pick \
         the other end, or a plane or face ahead of it",
        format!("{}'s extension does not meet the target", curve_name(id)),
    )
}

/// Curves the edits of this module take: the sketch's own.
fn check_own(def: &SpatialSketchDef, id: EntityUid) -> Result<&SpatialCurve, String> {
    let curve = def.curve(id).ok_or_else(|| {
        said(
            "the curve does not exist",
            format!("curve {} does not exist", curve_name(id)),
        )
    })?;
    if curve.is_reference() || def.planar.projected().contains(&id) {
        return Err(said(
            "the curve follows geometry from outside the sketch: draw a curve on it and change \
             that one",
            format!("{} is a reference curve", curve_name(id)),
        ));
    }
    Ok(curve)
}

/// Whether the point `p` cuts the curves it lies on: a lone point, or an end
/// of a curve; no centre and no inner point of a spline.
fn cuts_curves(def: &SpatialSketchDef, p: EntityUid) -> bool {
    let mut used = false;
    for curve in &def.curves {
        if curve.ends().is_some_and(|ends| ends.contains(&p)) {
            return true;
        }
        used |= curve.points().contains(&p);
    }
    !used
}

/// The sketch's point at `at` that a piece cut there ends in: one of the
/// curve `by` first, then any that cuts. An inner fit point of the curve cut
/// itself is one too when another curve ends there.
fn point_at(
    def: &SpatialSketchDef,
    id: EntityUid,
    by: Option<EntityUid>,
    at: V3,
) -> Option<EntityUid> {
    let own = def.curve(id).and_then(SpatialCurve::ends);
    let of_other = by
        .and_then(|c| def.curve(c))
        .map(SpatialCurve::points)
        .unwrap_or_default();
    let free = |p: &EntityUid| own.is_none_or(|ends| !ends.contains(p));
    let near = |p: &EntityUid| {
        def.position(*p)
            .is_some_and(|q| distance(q, at) <= 2.0 * REACH)
    };
    of_other
        .iter()
        .copied()
        .find(|p| free(p) && near(p) && cuts_curves(def, *p))
        .or_else(|| {
            def.points
                .iter()
                .map(|p| p.id)
                .find(|p| free(p) && near(p) && cuts_curves(def, *p))
        })
}

/// Where the curve `id` is cut, in order along it, its own ends left out.
fn cuts(def: &SpatialSketchDef, shown: &ShownSketch, id: EntityUid) -> Result<Vec<Cut>, String> {
    let curve = shown.require(id)?;
    let mut found: Vec<Cut> = Vec::new();
    for (other, c) in &shown.curves {
        if *other == id || def.curve(*other).is_none() {
            continue;
        }
        for hit in meets(curve, c, REACH) {
            if !curve.at_end(hit.ta, AT_END) {
                found.push(Cut {
                    t: hit.ta,
                    by: Some(*other),
                    point: point_at(def, id, Some(*other), curve.point(hit.ta)),
                });
            }
        }
    }
    let own = def.curve(id).map(SpatialCurve::points).unwrap_or_default();
    for p in &def.points {
        if own.contains(&p.id) || !cuts_curves(def, p.id) {
            continue;
        }
        let (t, gap) = curve.closest(p.at);
        if gap <= REACH && !curve.at_end(t, AT_END) {
            found.push(Cut {
                t,
                by: None,
                point: Some(p.id),
            });
        }
    }
    found.sort_by(|a, b| a.t.total_cmp(&b.t));
    // Several at one place are one cut: a crossing's before a lone point's.
    let mut kept: Vec<Cut> = Vec::new();
    for cut in found {
        let place = curve.point(cut.t);
        match kept
            .iter_mut()
            .find(|k| distance(curve.point(k.t), place) <= AT_END)
        {
            Some(there) => {
                there.by = there.by.or(cut.by);
                there.point = there.point.or(cut.point);
            }
            None => kept.push(cut),
        }
    }
    Ok(kept)
}

/// The cuts on either side of `t`: before it and after it, round a closed
/// curve; both None on a closed curve that is not cut twice.
fn around(curve: &SpaceCurve, cuts: &[Cut], t: f64) -> (Option<Cut>, Option<Cut>) {
    if curve.is_closed() {
        if cuts.len() < 2 {
            return (None, None);
        }
        let after = cuts.iter().position(|c| c.t > t).unwrap_or(0);
        let before = (after + cuts.len() - 1) % cuts.len();
        return (Some(cuts[before]), Some(cuts[after]));
    }
    (
        cuts.iter().rev().find(|c| c.t < t).copied(),
        cuts.iter().find(|c| c.t > t).copied(),
    )
}

/// The piece Trim removes at a pick, as points along it: what the
/// application shows before the click (mitcad#6979). The whole curve where
/// nothing cuts it.
pub fn trim_piece(
    def: &SpatialSketchDef,
    shown: &ShownSketch,
    pick: TrimPick,
) -> Result<Vec<V3>, String> {
    check_own(def, pick.curve)?;
    let curve = shown.require(pick.curve)?;
    let found = cuts(def, shown, pick.curve)?;
    let (lo, hi) = curve.domain();
    let (before, after) = around(curve, &found, curve.closest(pick.at).0);
    Ok(curve.points_between(before.map_or(lo, |c| c.t), after.map_or(hi, |c| c.t)))
}

/// The places Break splits a curve at, and its extension, for the
/// application's preview.
pub fn break_places(
    def: &SpatialSketchDef,
    shown: &ShownSketch,
    id: EntityUid,
    at: SpatialBreakAt,
) -> Result<Vec<V3>, String> {
    check_own(def, id)?;
    let curve = shown.require(id)?;
    let splits = splits_at(def, shown, id, at)?;
    Ok(splits.iter().map(|c| curve.point(c.t)).collect())
}

/// How the curve runs on past its end nearest to `at`.
pub fn extension(
    def: &SpatialSketchDef,
    shown: &ShownSketch,
    id: EntityUid,
    at: V3,
) -> Result<Extension, String> {
    check_own(def, id)?;
    Extension::of(shown.require(id)?, id, at, shown.size())
}

/// The first of the sketch's curves an extension meets, where, and whether it
/// comes all the way round to the curve's other end there.
fn next_curve(
    def: &SpatialSketchDef,
    shown: &ShownSketch,
    id: EntityUid,
    extension: &Extension,
) -> Result<(EntityUid, V3, bool), String> {
    let path = &extension.path;
    let (lo, hi) = path.domain();
    let from = extension.from();
    let mut best: Option<(f64, EntityUid)> = None;
    for (other, c) in &shown.curves {
        if *other == id || def.curve(*other).is_none() {
            continue;
        }
        for hit in meets(path, c, REACH) {
            let starts =
                distance(path.point(hit.ta), from) <= AT_END && hit.ta - lo < 0.5 * (hi - lo);
            if !starts && best.is_none_or(|(t, _)| hit.ta < t) {
                best = Some((hit.ta, *other));
            }
        }
    }
    let (t, other) = best.ok_or_else(|| {
        said(
            "no curve of the sketch crosses the curve's extension: pick the other end, or a plane \
             or face to extend it to",
            format!("nothing to extend {} to", curve_name(id)),
        )
    })?;
    let place = path.point(t);
    let round = extension.closes && distance(place, path.point(hi)) <= AT_END;
    Ok((other, place, round))
}

/// The extension Extend would add, as points along it: to `target`, else to
/// the next curve.
pub fn extension_piece(
    def: &SpatialSketchDef,
    shown: &ShownSketch,
    id: EntityUid,
    at: V3,
    target: Option<V3>,
) -> Result<Vec<V3>, String> {
    let extension = extension(def, shown, id, at)?;
    let place = match target {
        Some(place) => place,
        None => next_curve(def, shown, id, &extension)?.1,
    };
    let path = &extension.path;
    let (lo, hi) = path.domain();
    if let SpaceCurve::Line { .. } = path {
        return Ok(vec![extension.from(), place]);
    }
    let t = if distance(place, path.point(hi)) <= AT_END {
        hi
    } else {
        path.closest(place).0
    };
    Ok(path.points_between(lo, t))
}

/// Where a Break splits the curve.
fn splits_at(
    def: &SpatialSketchDef,
    shown: &ShownSketch,
    id: EntityUid,
    at: SpatialBreakAt,
) -> Result<Vec<Cut>, String> {
    let curve = shown.require(id)?;
    if let SpatialBreakAt::Crossings(place) = at {
        let found = cuts(def, shown, id)?;
        let (before, after) = around(curve, &found, curve.closest(place).0);
        let splits: Vec<Cut> = before.into_iter().chain(after).collect();
        if splits.is_empty() {
            return Err(if curve.is_closed() {
                said(
                    "a closed curve breaks between two places where curves cross it or points \
                     lie on it, and this one has fewer",
                    format!("fewer than two cuts on {}", curve_name(id)),
                )
            } else {
                said(
                    "no other curve crosses this curve and no point lies on it, so there is \
                     nowhere to break it",
                    format!(
                        "no curve crosses {} and no point lies on it",
                        curve_name(id)
                    ),
                )
            });
        }
        return Ok(splits);
    }
    if curve.is_closed() {
        return Err(said(
            "a closed curve cannot be opened at one point: break it between two curves crossing \
             it instead",
            format!("{} is closed", curve_name(id)),
        ));
    }
    let (place, named) = match at {
        SpatialBreakAt::Point(p) => {
            let place = def.position(p).ok_or_else(|| super::no_point(p))?;
            (place, Some(p))
        }
        SpatialBreakAt::At(place) | SpatialBreakAt::Crossings(place) => (place, None),
    };
    let (t, gap) = curve.closest(place);
    let own_end = named.is_some_and(|p| {
        def.curve(id)
            .and_then(SpatialCurve::ends)
            .is_some_and(|ends| ends.contains(&p))
    });
    if own_end || curve.at_end(t, AT_END) {
        return Err(said(
            "the curve already ends there: pick a place along it",
            format!("{} ends at the split place", curve_name(id)),
        ));
    }
    if let Some(p) = named
        && gap > 2.0 * REACH
    {
        return Err(said(
            "the point is not on the curve",
            format!("{} is not on {}", point_name(p), curve_name(id)),
        ));
    }
    Ok(vec![Cut {
        t,
        by: None,
        point: named.or_else(|| point_at(def, id, None, curve.point(t))),
    }])
}

/// The old curve's piece as a curve of its own.
fn piece_of(old: &SpaceCurve, t0: f64, t1: f64) -> Option<SpaceCurve> {
    Some(match old {
        SpaceCurve::Line { .. } => SpaceCurve::Line {
            a: old.point(t0),
            b: old.point(t1),
        },
        SpaceCurve::Round {
            center,
            x,
            y,
            axis,
            major,
            minor,
            rise,
            ..
        } => SpaceCurve::Round {
            center: *center,
            x: *x,
            y: *y,
            axis: *axis,
            major: *major,
            minor: *minor,
            rise: *rise,
            start: t0,
            end: if t1 <= t0 {
                t1 + std::f64::consts::TAU
            } else {
                t1
            },
            closed: false,
        },
        SpaceCurve::Spline(s) => SpaceCurve::Spline(s.piece(t0, t1)?),
    })
}

/// What becomes of a relation or dimension of a curve that was cut.
#[derive(PartialEq)]
enum Fate {
    Stays,
    /// To this piece.
    Moves(EntityUid),
    /// Its piece is gone.
    Goes,
    /// It held or measured the whole curve.
    Whole,
}

impl SpatialEdit<'_> {
    /// Puts the points where the sketch is shown, so that the solve after
    /// the edit starts there.
    pub fn start_from(&mut self, output: Option<&SpatialSketchOutput>) {
        if let Some(solved) = output.and_then(|o| o.solved.as_ref()) {
            self.def.store_solved(solved);
        }
    }

    /// The curve `id` free to change: one of the sketch's own, no longer an
    /// original or copy of a Mirror or pattern, nor of an offset kept from a
    /// planar sketch, as the planar sketch frees it.
    fn free_curve(&mut self, id: EntityUid) -> Result<SpatialCurve, String> {
        let curve = check_own(&self.def, id)?.clone();
        for pattern in self.def.patterns_of(id) {
            self.drop_relation(pattern)?;
            self.report.notes.push(said(
                "the pattern's copies are now plain sketch geometry",
                format!("pattern {pattern}'s copies are now plain sketch geometry"),
            ));
        }
        let derived: BTreeSet<EntityUid> = self.def.planar.derived_ids().collect();
        let names =
            |o: &crate::offset::SketchOffset<_>| o.curves.contains(&id) || o.made().contains(&id);
        if self
            .def
            .planar
            .offsets
            .iter()
            .any(|o| names(o) && o.made().iter().any(|c| derived.contains(c)))
        {
            return Err(said(
                "an offset kept from the planar sketch is computed from this curve: change the \
                 curve in a planar sketch",
                format!("a derived offset uses {}", curve_name(id)),
            ));
        }
        let mut freed: Vec<(ConstraintUid, &str)> = Vec::new();
        self.def.planar.offsets.retain(|o| {
            let kept = !names(o);
            if !kept {
                freed.push((o.id, "the offset is no longer linked to its source"));
            }
            kept
        });
        self.def.planar.patterns.retain(|p| {
            let kept = !(p.entities.iter().any(|r| r.uid() == id) || p.copy_ids().contains(&id));
            if !kept {
                freed.push((p.id, "the pattern's copies are now plain sketch geometry"));
            }
            kept
        });
        for (record, words) in freed {
            self.report.removed.push(record.to_string());
            self.report
                .notes
                .push(said(words, format!("{record}: {words}")));
        }
        Ok(curve)
    }

    /// Trims the piece at each pick (Trim), one after another: the curve is
    /// cut back to its cuts on either side of the pick, or deleted where
    /// nothing cuts it (a closed one that is not cut twice). A pick on a
    /// piece an earlier one made takes that piece.
    pub fn trim(
        &mut self,
        shown: &mut ShownSketch,
        picks: &[TrimPick],
    ) -> Result<Vec<CutMade>, String> {
        if picks.is_empty() {
            return Err("pick the part of a curve to trim".to_owned());
        }
        if picks.iter().any(|p| !finite(p.at)) {
            return Err("a coordinate is not finite".to_owned());
        }
        // Each pick on its curve as it is now: a place beside it still finds
        // its piece once an earlier pick has cut the curve.
        let picks: Vec<TrimPick> = picks
            .iter()
            .map(|p| TrimPick {
                curve: p.curve,
                at: shown
                    .curve(p.curve)
                    .map_or(p.at, |c| c.point(c.closest(p.at).0)),
            })
            .collect();
        let mut pieces_of: BTreeMap<EntityUid, Vec<EntityUid>> = BTreeMap::new();
        let mut made = Vec::with_capacity(picks.len());
        for pick in &picks {
            let id = match pieces_of.get(&pick.curve) {
                None => pick.curve,
                Some(pieces) => match pieces
                    .iter()
                    .copied()
                    .filter(|c| {
                        shown
                            .curve(*c)
                            .is_some_and(|k| k.closest(pick.at).1 <= AT_END)
                    })
                    .find(|c| self.def.curve(*c).is_some())
                {
                    Some(piece) => piece,
                    // An earlier pick took it.
                    None => {
                        made.push(CutMade::default());
                        continue;
                    }
                },
            };
            let cut = self.trim_one(shown, id, pick.at)?;
            let pieces = pieces_of
                .entry(pick.curve)
                .or_insert_with(|| vec![pick.curve]);
            pieces.extend(cut.pieces.iter().copied().filter(|c| *c != id));
            made.push(cut);
        }
        Ok(made)
    }

    fn trim_one(
        &mut self,
        shown: &mut ShownSketch,
        id: EntityUid,
        at: V3,
    ) -> Result<CutMade, String> {
        let curve = self.free_curve(id)?;
        let old = shown.require(id)?.clone();
        let found = cuts(&self.def, shown, id)?;
        let (before, after) = around(&old, &found, old.closest(at).0);
        if before.is_none() && after.is_none() {
            shown.curves.remove(&id);
            self.delete_curve(id)?;
            return Ok(CutMade::default());
        }
        let (lo, hi) = old.domain();
        let mut holds: Vec<Hold> = Vec::new();
        let mut ends = Vec::new();
        let mut end_at = |edit: &mut Self, cut: Cut| -> Result<EntityUid, String> {
            let p = edit.cut_point(&old, &cut, &mut holds)?;
            ends.push(p);
            Ok(p)
        };
        let mut spans: Vec<(f64, f64, EntityUid, EntityUid)> = Vec::new();
        if let Some([first, last]) = curve.ends().filter(|_| !old.is_closed()) {
            if let Some(cut) = before {
                spans.push((lo, cut.t, first, end_at(self, cut)?));
            }
            if let Some(cut) = after {
                spans.push((cut.t, hi, end_at(self, cut)?, last));
            }
        } else if let (Some(before), Some(after)) = (before, after) {
            let start = end_at(self, after)?;
            let mut end = end_at(self, before)?;
            if start == end {
                // One point at both: the rest does not close on it.
                end = self.add_point(old.point(before.t))?;
            }
            spans.push((after.t, before.t, start, end));
        }
        let pieces = self.apply_pieces(shown, &curve, &old, &spans, &holds, false)?;
        Ok(CutMade { pieces, ends })
    }

    /// Splits a curve into pieces that all stay (Break). Returns them in
    /// order along it, the curve first; of a closed curve the curve keeps
    /// the rest and a new one takes the piece at the pick.
    pub fn break_curve(
        &mut self,
        shown: &mut ShownSketch,
        id: EntityUid,
        at: SpatialBreakAt,
    ) -> Result<CutMade, String> {
        if let SpatialBreakAt::Crossings(place) | SpatialBreakAt::At(place) = at
            && !finite(place)
        {
            return Err("a coordinate is not finite".to_owned());
        }
        let curve = self.free_curve(id)?;
        let old = shown.require(id)?.clone();
        let splits = splits_at(&self.def, shown, id, at)?;
        let (lo, hi) = old.domain();
        let mut holds: Vec<Hold> = Vec::new();
        let mut ends: Vec<EntityUid> = Vec::new();
        for cut in &splits {
            ends.push(self.cut_point(&old, cut, &mut holds)?);
        }
        let mut spans: Vec<(f64, f64, EntityUid, EntityUid)> = Vec::new();
        if let Some([first, last]) = curve.ends().filter(|_| !old.is_closed()) {
            // What measured a line from end to end keeps doing so.
            if curve.as_line().is_some() {
                self.keep_segment_relations(id)?;
            }
            let mut from = (lo, first);
            for (cut, p) in splits.iter().zip(&ends) {
                spans.push((from.0, cut.t, from.1, *p));
                from = (cut.t, *p);
            }
            spans.push((from.0, hi, from.1, last));
        } else if let ([before, after], [p, q]) = (splits.as_slice(), ends.as_slice()) {
            if p == q {
                return Err(said(
                    "the curves and points that cut this closed curve are all at one place",
                    format!("the cuts of {} are at one place", curve_name(id)),
                ));
            }
            spans.push((after.t, before.t, *q, *p));
            spans.push((before.t, after.t, *p, *q));
        }
        let pieces = self.apply_pieces(shown, &curve, &old, &spans, &holds, true)?;
        self.report.broken.push((id, pieces[1..].to_vec()));
        Ok(CutMade { pieces, ends })
    }

    /// The end a piece gets at a cut: the point there, else a new one, to be
    /// held on the curve that crosses there.
    fn cut_point(
        &mut self,
        old: &SpaceCurve,
        cut: &Cut,
        holds: &mut Vec<Hold>,
    ) -> Result<EntityUid, String> {
        let p = match cut.point {
            Some(p) => p,
            None => self.add_point(old.point(cut.t))?,
        };
        if let Some(by) = cut.by {
            holds.push((p, by));
        }
        Ok(p)
    }

    /// The curve `curve` becomes the pieces `spans` give (parameters on the
    /// old geometry, end points): the first keeps the id, new curves take
    /// the others. `broken`: all of the curve stays.
    fn apply_pieces(
        &mut self,
        shown: &mut ShownSketch,
        curve: &SpatialCurve,
        old: &SpaceCurve,
        spans: &[(f64, f64, EntityUid, EntityUid)],
        holds: &[Hold],
        broken: bool,
    ) -> Result<Vec<EntityUid>, String> {
        let held = self.held_on_sketch_plane();
        let planes = self.planes_of(curve, &held);
        let mut taken: BTreeSet<EntityUid> = BTreeSet::new();
        let mut pieces: Vec<Piece> = Vec::new();
        let mut kinds: Vec<SpatialCurveKind> = Vec::new();
        for (t0, t1, start, end) in spans {
            let geometry = piece_of(old, *t0, *t1).ok_or_else(|| {
                said(
                    "a piece of no length",
                    format!("a piece of {} has no length", curve_name(curve.id)),
                )
            })?;
            kinds.push(self.piece_kind(curve, &geometry, *start, *end, &mut taken)?);
            pieces.push(Piece {
                id: curve.id,
                t0: *t0,
                t1: *t1,
                start: *start,
                end: *end,
            });
        }
        for (k, kind) in kinds.into_iter().enumerate() {
            if k == 0 {
                self.set_kind(curve.id, kind)?;
            } else {
                pieces[k].id = self.add_curve(kind, curve.construction)?;
            }
            if let Some(geometry) = piece_of(old, pieces[k].t0, pieces[k].t1) {
                shown.curves.insert(pieces[k].id, geometry);
            }
        }
        self.hand_over(curve, old, shown, &pieces)?;
        self.release_points(shown, curve, old, &pieces)?;
        self.move_segments(curve.id, &pieces);
        self.drop_lost_segments()?;
        self.drop_loose_tangents(curve.id)?;
        let ids: Vec<EntityUid> = pieces.iter().map(|p| p.id).collect();
        self.join_planes(shown, &planes, &ids);
        self.hold_together(shown, curve, &pieces, broken);
        for (point, on) in holds {
            self.hold_on(shown, *point, *on);
        }
        self.prune_patterns()?;
        self.keep_held(&held)?;
        Ok(ids)
    }

    /// The definition of a piece with the geometry `geometry` between
    /// `start` and `end`, of the kind of the old curve. A spline's poles that
    /// did not move keep their points (`taken` lists those given away), the
    /// others are new points.
    fn piece_kind(
        &mut self,
        curve: &SpatialCurve,
        geometry: &SpaceCurve,
        start: EntityUid,
        end: EntityUid,
        taken: &mut BTreeSet<EntityUid>,
    ) -> Result<SpatialCurveKind, String> {
        Ok(match (&curve.kind, geometry) {
            (SpatialCurveKind::Line { .. }, _) => SpatialCurveKind::Line { start, end },
            (
                SpatialCurveKind::Arc {
                    center,
                    normal,
                    plane,
                    ..
                }
                | SpatialCurveKind::Circle {
                    center,
                    normal,
                    plane,
                    ..
                },
                _,
            ) => SpatialCurveKind::Arc {
                center: *center,
                start,
                end,
                normal: *normal,
                plane: *plane,
            },
            (
                SpatialCurveKind::Ellipse {
                    center,
                    major,
                    minor_radius,
                    normal,
                    frame,
                }
                | SpatialCurveKind::EllipticalArc {
                    center,
                    major,
                    minor_radius,
                    normal,
                    frame,
                    ..
                },
                _,
            ) => SpatialCurveKind::EllipticalArc {
                center: *center,
                major: *major,
                minor_radius: *minor_radius,
                start,
                end,
                normal: *normal,
                frame: *frame,
            },
            (
                SpatialCurveKind::Spline { .. } | SpatialCurveKind::FittedSpline { .. },
                SpaceCurve::Spline(spline),
            ) => self.spline_kind(curve, spline, start, end, taken)?,
            _ => {
                return Err(said(
                    "this curve cannot be cut",
                    format!("{} cannot be cut", curve_name(curve.id)),
                ));
            }
        })
    }

    /// A spline by the poles of `spline`, from `start` to `end`.
    fn spline_kind(
        &mut self,
        curve: &SpatialCurve,
        spline: &SpaceSpline,
        start: EntityUid,
        end: EntityUid,
        taken: &mut BTreeSet<EntityUid>,
    ) -> Result<SpatialCurveKind, String> {
        let old: Vec<EntityUid> = match &curve.kind {
            SpatialCurveKind::Spline { control, .. } => control.clone(),
            _ => Vec::new(),
        };
        let poles = spline.poles();
        let last = poles.len() - 1;
        let mut control = Vec::with_capacity(poles.len());
        for (i, pole) in poles.iter().enumerate() {
            if i == 0 || i == last {
                control.push(if i == 0 { start } else { end });
                continue;
            }
            // The same place from the start, or from the end.
            let from_end = (old.len() + i).checked_sub(poles.len());
            let same = [Some(i), from_end]
                .into_iter()
                .flatten()
                .filter(|k| *k > 0 && *k + 1 < old.len())
                .map(|k| old[k])
                .find(|p| {
                    *p != start
                        && *p != end
                        && !taken.contains(p)
                        && self
                            .def
                            .position(*p)
                            .is_some_and(|at| distance(at, *pole) <= 1e-9)
                });
            let p = match same {
                Some(p) => p,
                None => self.add_point(*pole)?,
            };
            taken.insert(p);
            control.push(p);
        }
        Ok(SpatialCurveKind::Spline {
            degree: spline.degree() as u32,
            control,
            weights: spline.weights().to_vec(),
            knots: spline.knots().to_vec(),
        })
    }

    fn set_kind(&mut self, id: EntityUid, kind: SpatialCurveKind) -> Result<(), String> {
        let slot = self
            .def
            .curves
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or("the curve does not exist")?;
        slot.kind = kind;
        check_curve(slot).map_err(|e| {
            mitcad_model_base::notice::said_after("", &format!("{}: ", curve_name(id)), &e)
        })
    }

    /// Relations and dimensions of the old curve go to the piece they belong
    /// to, or with the piece that went; what held or measured the whole
    /// curve goes, counted in a note.
    fn hand_over(
        &mut self,
        curve: &SpatialCurve,
        old: &SpaceCurve,
        shown: &ShownSketch,
        pieces: &[Piece],
    ) -> Result<(), String> {
        let id = curve.id;
        let is_line = curve.as_line().is_some();
        let (lo, hi) = old.domain();
        let piece_at = |t: f64| -> Fate {
            let near = |piece: &&Piece| {
                let p = old.point(t);
                [piece.t0, piece.t1]
                    .iter()
                    .any(|end| distance(old.point(*end), p) <= AT_END)
            };
            match pieces
                .iter()
                .find(|p| p.holds(t))
                .or_else(|| pieces.iter().find(near))
            {
                Some(piece) if piece.id == id => Fate::Stays,
                Some(piece) => Fate::Moves(piece.id),
                None => Fate::Goes,
            }
        };
        let by_point = |def: &SpatialSketchDef, p: EntityUid| -> Fate {
            // An end of a piece is that piece's, whatever runs near it.
            if let Some(piece) = pieces.iter().find(|q| q.start == p || q.end == p) {
                return if piece.id == id {
                    Fate::Stays
                } else {
                    Fate::Moves(piece.id)
                };
            }
            def.position(p)
                .map_or(Fate::Goes, |at| piece_at(old.closest(at).0))
        };
        let by_touch = |other: EntityUid| -> Fate {
            let Some(c) = shown.curve(other) else {
                return Fate::Stays;
            };
            (0..=TOUCH_SAMPLES)
                .map(|i| lo + (hi - lo) * i as f64 / TOUCH_SAMPLES as f64)
                .map(|t| (t, c.closest(old.point(t)).1))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(Fate::Stays, |(t, _)| piece_at(t))
        };
        let this = Ref::Curve(id);
        let planar = |def: &SpatialSketchDef, relation: &ConstraintKind| -> Fate {
            if relation.holds_middle_of(id) {
                return Fate::Whole;
            }
            match relation {
                ConstraintKind::Coincident {
                    point: Ref::Point(p),
                    entity,
                } if *entity == this => by_point(def, *p),
                ConstraintKind::Tangent { a, b, at } | ConstraintKind::Smooth { a, b, at } => {
                    match at {
                        Some(p) => by_point(def, *p),
                        None => by_touch(if *a == id { *b } else { *a }),
                    }
                }
                ConstraintKind::Equal { .. } if is_line => Fate::Whole,
                ConstraintKind::EqualSpacing { anchors, .. }
                    if is_line && anchors.contains(&this) =>
                {
                    Fate::Whole
                }
                ConstraintKind::Symmetric { a, b, .. } if *a == this || *b == this => Fate::Whole,
                _ => Fate::Stays,
            }
        };
        let mut fates: Vec<(ConstraintUid, Fate)> = Vec::new();
        for c in &self.def.constraints {
            use SpatialConstraintKind as K;
            if !c.kind.curves().contains(&id) {
                continue;
            }
            let fate = match &c.kind {
                K::PointOn { point, .. } => by_point(&self.def, *point),
                K::Tangent { at, .. } | K::Curvature { at, .. } => by_point(&self.def, *at),
                K::Midpoint { .. } => Fate::Whole,
                K::Equal { .. } if is_line => Fate::Whole,
                K::SegmentEqual { to, .. } if is_line && to.segment().is_none() => Fate::Whole,
                K::InPlane { relation, .. } | K::InFrame { relation, .. } => {
                    planar(&self.def, relation)
                }
                _ => Fate::Stays,
            };
            fates.push((c.id, fate));
        }
        for d in &self.def.dimensions {
            use SpatialDimensionKind as D;
            if !d.kind.curves().contains(&id) {
                continue;
            }
            let fate = match &d.kind {
                D::Length { .. } | D::ArcLength { .. } | D::SplineLength { .. } => Fate::Whole,
                D::TangentMagnitude { end, .. } => {
                    let end = if end.index() == 0 { lo } else { hi };
                    piece_at(end)
                }
                // Past a point to an end of the curve (mitcad#8106): a piece's
                // that has both, and not one that ends at the point.
                D::Extension { end, point, .. } => {
                    let to = piece_at(if end.index() == 0 { lo } else { hi });
                    let ends_there = pieces.iter().any(|q| q.start == *point || q.end == *point);
                    if ends_there || by_point(&self.def, *point) != to {
                        Fate::Goes
                    } else {
                        to
                    }
                }
                D::InPlane { dimension, .. } => match dimension {
                    DimensionKind::Length { line } if *line == id => Fate::Whole,
                    DimensionKind::ArcLength { arc } | DimensionKind::ArcAngle { arc }
                        if *arc == id =>
                    {
                        Fate::Whole
                    }
                    _ if dimension.holds_middle_of(id) => Fate::Whole,
                    _ => Fate::Stays,
                },
                _ => Fate::Stays,
            };
            fates.push((d.id, fate));
        }
        let mut whole: Vec<ConstraintUid> = Vec::new();
        for (relation, fate) in fates {
            match fate {
                Fate::Stays => {}
                Fate::Moves(piece) => self.retarget(relation, id, piece),
                Fate::Goes => self.drop_with_spacing(relation)?,
                Fate::Whole => {
                    whole.push(relation);
                    self.drop_with_spacing(relation)?;
                }
            }
        }
        // A point that ends a piece is on it already.
        let idle: Vec<ConstraintUid> = self
            .def
            .constraints
            .iter()
            .filter(|c| {
                let (point, on) = match &c.kind {
                    SpatialConstraintKind::PointOn { point, curve } => (*point, *curve),
                    SpatialConstraintKind::InPlane {
                        relation:
                            ConstraintKind::Coincident {
                                point: Ref::Point(point),
                                entity: Ref::Curve(on),
                            },
                        ..
                    } => (*point, *on),
                    _ => return false,
                };
                pieces.iter().any(|p| p.id == on)
                    && self
                        .def
                        .curve(on)
                        .is_some_and(|k| k.points().contains(&point))
            })
            .map(|c| c.id)
            .collect();
        for relation in idle {
            self.drop_relation(relation)?;
        }
        if !whole.is_empty() {
            let names: Vec<String> = whole.iter().map(ToString::to_string).collect();
            self.report.notes.push(said(
                if whole.len() == 1 {
                    "a relation or dimension that held or measured the whole curve was removed"
                        .to_owned()
                } else {
                    let plural_count = whole.len();
                    format!(
                        "{plural_count} relations or dimensions that held or measured the whole \
                         curve were removed"
                    )
                },
                format!(
                    "{} removed: they held or measured the whole of {}",
                    names.join(", "),
                    curve_name(id)
                ),
            ));
        }
        Ok(())
    }

    /// Drops a relation or dimension; an equal spacing's own dimension goes
    /// with it.
    fn drop_with_spacing(&mut self, id: ConstraintUid) -> Result<(), String> {
        let own: Vec<ConstraintUid> = self
            .def
            .dimensions
            .iter()
            .filter(|d| {
                matches!(
                    &d.kind,
                    SpatialDimensionKind::InPlane {
                        dimension: DimensionKind::Spacing { constraint },
                        ..
                    } if *constraint == id
                )
            })
            .map(|d| d.id)
            .collect();
        self.drop_relation(id)?;
        for d in own {
            // Listed for itself too when it names the curve.
            if self.def.dimension(d).is_some() {
                self.drop_relation(d)?;
            }
        }
        Ok(())
    }

    /// A relation or dimension of the curve `from` becomes one of `to`.
    fn retarget(&mut self, relation: ConstraintUid, from: EntityUid, to: EntityUid) {
        let swap = |c: &mut EntityUid| {
            if *c == from {
                *c = to;
            }
        };
        if let Some(c) = self.def.constraints.iter_mut().find(|c| c.id == relation) {
            match &mut c.kind {
                SpatialConstraintKind::PointOn { curve, .. } => swap(curve),
                SpatialConstraintKind::Tangent { a, b, .. }
                | SpatialConstraintKind::Curvature { a, b, .. } => {
                    swap(a);
                    swap(b);
                }
                SpatialConstraintKind::InPlane { relation, .. }
                | SpatialConstraintKind::InFrame { relation, .. } => match relation {
                    ConstraintKind::Coincident {
                        entity: Ref::Curve(curve),
                        ..
                    } => swap(curve),
                    ConstraintKind::Tangent { a, b, .. } | ConstraintKind::Smooth { a, b, .. } => {
                        swap(a);
                        swap(b);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        if let Some(d) = self.def.dimensions.iter_mut().find(|d| d.id == relation)
            && let SpatialDimensionKind::TangentMagnitude { curve, .. }
            | SpatialDimensionKind::Extension { line: curve, .. } = &mut d.kind
        {
            swap(curve);
        }
    }

    /// Control polygon segments that a later piece of the spline has now
    /// become that piece's.
    fn move_segments(&mut self, id: EntityUid, pieces: &[Piece]) {
        let nets: Vec<(EntityUid, Vec<EntityUid>)> = pieces
            .iter()
            .filter_map(|p| match &self.def.curve(p.id)?.kind {
                SpatialCurveKind::Spline { control, .. } => Some((p.id, control.clone())),
                _ => None,
            })
            .collect();
        let moved = |s: &mut SegmentRef| {
            if s.curve == id
                && let Some((piece, _)) = nets.iter().find(|(_, control)| s.is_in(control))
            {
                s.curve = *piece;
            }
        };
        let moved_to = |to: &mut SegmentTo| {
            if let SegmentTo::Segment(s) = to {
                moved(s);
            }
        };
        for c in &mut self.def.constraints {
            match &mut c.kind {
                SpatialConstraintKind::SegmentAlign { segment, .. }
                | SpatialConstraintKind::SegmentAlignAlong { segment, .. } => moved(segment),
                SpatialConstraintKind::SegmentParallel { segment, to }
                | SpatialConstraintKind::SegmentPerpendicular { segment, to }
                | SpatialConstraintKind::SegmentEqual { segment, to } => {
                    moved(segment);
                    moved_to(to);
                }
                _ => {}
            }
        }
        for d in &mut self.def.dimensions {
            match &mut d.kind {
                SpatialDimensionKind::SegmentLength { segment } => moved(segment),
                SpatialDimensionKind::SegmentAngle { segment, to } => {
                    moved(segment);
                    moved_to(to);
                }
                _ => {}
            }
        }
    }

    /// The old curve's points that no curve uses any more: one on a piece
    /// that stays keeps its relations and lies on it, the others go with
    /// theirs.
    fn release_points(
        &mut self,
        shown: &ShownSketch,
        curve: &SpatialCurve,
        old: &SpaceCurve,
        pieces: &[Piece],
    ) -> Result<(), String> {
        for p in curve.points() {
            if self.def.point(p).is_none()
                || !self.def.curves_at(p).is_empty()
                || !self.def.texts_at(p).is_empty()
            {
                continue;
            }
            let at = self.position(p)?;
            let (t, gap) = old.closest(at);
            let on = pieces
                .iter()
                .find(|piece| gap <= REACH && piece.holds(t))
                .map(|piece| piece.id);
            let tied = self
                .def
                .relations_of(p)
                .iter()
                .any(|k| !self.membership(*k));
            match on {
                Some(piece) if tied => self.hold_on(shown, p, piece),
                _ => self.delete_point_only(p, true)?,
            }
        }
        Ok(())
    }

    /// The planes that hold every point of the curve: the relations that list
    /// them all, and whether On Sketch Plane does.
    fn planes_of(&self, curve: &SpatialCurve, held: &[EntityUid]) -> (Vec<ConstraintUid>, bool) {
        let own = curve.points();
        let lists = |points: &[EntityUid]| own.iter().all(|p| points.contains(p));
        let relations = if curve.is_plane_bound() {
            Vec::new() // its own plane ties its points
        } else {
            self.def
                .constraints
                .iter()
                .filter(|c| match &c.kind {
                    SpatialConstraintKind::PlaneBound { points, .. }
                    | SpatialConstraintKind::FrameBound { points, .. }
                    | SpatialConstraintKind::OnPlane { points, .. } => lists(points),
                    _ => false,
                })
                .map(|c| c.id)
                .collect()
        };
        (relations, lists(held))
    }

    /// The points of `curves` stay in the planes the old curve lay in.
    pub(super) fn join_planes(
        &mut self,
        shown: &ShownSketch,
        planes: &(Vec<ConstraintUid>, bool),
        curves: &[EntityUid],
    ) {
        let points: BTreeSet<EntityUid> = curves
            .iter()
            .filter_map(|c| self.def.curve(*c))
            .flat_map(SpatialCurve::points)
            .collect();
        let points: Vec<EntityUid> = points.into_iter().collect();
        // All at once, else each that still has the freedom to.
        for relation in &planes.0 {
            if !self.add_if_free(shown, |edit| edit.list_on(*relation, &points)) {
                for p in &points {
                    self.add_if_free(shown, |edit| edit.list_on(*relation, &[*p]));
                }
            }
        }
        if planes.1
            && !self.add_if_free(shown, |edit| edit.keep_on_sketch_plane(&points).map(|_| ()))
        {
            for p in &points {
                self.add_if_free(shown, |edit| edit.keep_on_sketch_plane(&[*p]).map(|_| ()));
            }
        }
    }

    /// Adds `new` to the points a plane relation lists.
    fn list_on(&mut self, relation: ConstraintUid, new: &[EntityUid]) -> Result<(), String> {
        if let Some(
            SpatialConstraintKind::PlaneBound { points, .. }
            | SpatialConstraintKind::FrameBound { points, .. }
            | SpatialConstraintKind::OnPlane { points, .. },
        ) = self
            .def
            .constraints
            .iter_mut()
            .find(|c| c.id == relation)
            .map(|c| &mut c.kind)
        {
            for p in new {
                if !points.contains(p) {
                    points.push(*p);
                }
            }
        }
        Ok(())
    }

    /// The pieces stay one curve, as far as relations say it: a line's in
    /// line, an arc's on one circle, a spline's smooth where they meet.
    /// Pieces of an ellipse share its centre and major point.
    fn hold_together(
        &mut self,
        shown: &ShownSketch,
        curve: &SpatialCurve,
        pieces: &[Piece],
        broken: bool,
    ) {
        use SpatialConstraintKind as K;
        for pair in pieces.windows(2) {
            let (a, b) = (pair[0].id, pair[1].id);
            let relations: Vec<K> = match &curve.kind {
                SpatialCurveKind::Ellipse { .. } | SpatialCurveKind::EllipticalArc { .. } => {
                    Vec::new()
                }
                // At the point they share.
                _ if broken => vec![K::Tangent {
                    a,
                    b,
                    at: pair[1].start,
                    sense: None,
                }],
                SpatialCurveKind::Line { .. } => vec![K::Parallel { a, b }],
                SpatialCurveKind::Arc { .. } | SpatialCurveKind::Circle { .. } => {
                    vec![K::Parallel { a, b }, K::Equal { a, b }]
                }
                _ => Vec::new(),
            };
            for kind in relations {
                self.add_if_free(shown, |edit| edit.add_constraint(kind).map(|_| ()));
            }
        }
    }

    /// Holds `point` on the curve `on` where that takes a freedom the sketch
    /// still has: in space, else (both in one plane of the frame) in that
    /// plane.
    fn hold_on(&mut self, shown: &ShownSketch, point: EntityUid, on: EntityUid) {
        let Some(curve) = self.def.curve(on).cloned() else {
            return;
        };
        let there = curve.points().contains(&point)
            || self.def.constraints.iter().any(|c| match &c.kind {
                SpatialConstraintKind::PointOn { point: p, curve } => *p == point && *curve == on,
                SpatialConstraintKind::InPlane {
                    relation: ConstraintKind::Coincident { point: p, entity },
                    ..
                } => *p == Ref::Point(point) && *entity == Ref::Curve(on),
                _ => false,
            });
        if there {
            return;
        }
        let in_space = SpatialConstraintKind::PointOn { point, curve: on };
        if self.add_if_free(shown, |edit| edit.add_constraint(in_space).map(|_| ())) {
            return;
        }
        if curve.is_reference() {
            return;
        }
        let places: Vec<V3> = curve
            .points()
            .into_iter()
            .chain([point])
            .filter_map(|p| self.def.position(p))
            .collect();
        for axis in [SpatialAxis::Z, SpatialAxis::X, SpatialAxis::Y] {
            let k = axis.index();
            if places.iter().any(|p| (p[k] - places[0][k]).abs() > REACH) {
                continue;
            }
            let in_plane = SpatialConstraintKind::InPlane {
                relation: ConstraintKind::coincident(point, Ref::Curve(on)),
                normal: axis,
            };
            if self.add_if_free(shown, |edit| edit.add_constraint(in_plane).map(|_| ())) {
                return;
            }
        }
    }

    /// Makes `change` if the sketch solves with it and it is not redundant
    /// (nor makes another relation so); otherwise leaves the sketch as it
    /// was. Whether it was made.
    fn add_if_free(
        &mut self,
        shown: &ShownSketch,
        change: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> bool {
        let constraints = self.def.constraints.clone();
        let made = self.report.constraints.len();
        let removed = self.report.removed.len();
        let Some(before) = self.redundant(shown) else {
            return false;
        };
        let taken = change(self).is_ok()
            && self
                .redundant(shown)
                .is_some_and(|after| after.is_subset(&before));
        if !taken {
            self.def.constraints = constraints;
            self.report.constraints.truncate(made);
            self.report.removed.truncate(removed);
        }
        taken
    }

    /// The redundant relations of the sketch as it is now; None when it does
    /// not solve.
    fn redundant(&self, shown: &ShownSketch) -> Option<BTreeSet<ConstraintUid>> {
        let params = &*self.params;
        let mut value = |id| params.value(id).ok_or_else(|| "no value".to_owned());
        let mut model = self.def.build_with(&mut value, &shown.inputs).ok()?;
        let solved = model.solve().ok()?;
        Some(solved.status.redundant.into_iter().collect())
    }

    /// Drops the tangencies and curvature continuities of `id` at a point
    /// that is no longer an end of it (a spline's) or on it (an arc's).
    fn drop_loose_tangents(&mut self, id: EntityUid) -> Result<(), String> {
        let Some(curve) = self.def.curve(id).cloned() else {
            return Ok(());
        };
        if curve.as_line().is_some() {
            return Ok(());
        }
        let def = &self.def;
        let same = |p: EntityUid, q: EntityUid| {
            p == q
                || def.constraints.iter().any(|c| {
                    matches!(c.kind, SpatialConstraintKind::Coincident { a, b }
                        if (a == p && b == q) || (a == q && b == p))
                })
        };
        let touches = |at: EntityUid| {
            curve
                .ends()
                .is_some_and(|ends| ends.iter().any(|e| same(*e, at)))
                || (curve.is_round()
                    && def.constraints.iter().any(|c| {
                        matches!(c.kind, SpatialConstraintKind::PointOn { point, curve: on }
                            if on == id && same(point, at))
                    }))
        };
        let loose: Vec<ConstraintUid> = def
            .constraints
            .iter()
            .filter(|c| match c.kind {
                SpatialConstraintKind::Tangent { a, b, at, .. }
                | SpatialConstraintKind::Curvature { a, b, at, .. } => {
                    (a == id || b == id) && !touches(at)
                }
                _ => false,
            })
            .map(|c| c.id)
            .collect();
        for relation in loose {
            self.drop_relation(relation)?;
        }
        Ok(())
    }

    /// Extends a curve at its end nearest to `at` (Extend): to the next
    /// curve of the sketch its extension meets, or to `to`, a plane or face
    /// it meets at the place given. A line runs on along its line, an arc
    /// along its circle, an elliptical arc along its ellipse, a spline
    /// straight along its end's tangent (a fit-point spline becomes one by
    /// control points). An arc extended all the way round becomes a circle.
    pub fn extend(
        &mut self,
        shown: &mut ShownSketch,
        id: EntityUid,
        at: V3,
        to: Option<(&SpatialExtendTo, V3)>,
    ) -> Result<ExtendMade, String> {
        if !finite(at) {
            return Err("a coordinate is not finite".to_owned());
        }
        let curve = self.free_curve(id)?;
        let old = shown.require(id)?.clone();
        let extension = Extension::of(&old, id, at, shown.size())?;
        let (place, reached, round) = match &to {
            // A plane or face through the arc's other end closes it too.
            Some((_, place)) => {
                let path = &extension.path;
                let last = path.point(path.domain().1);
                let round = extension.closes && distance(*place, last) <= AT_END;
                (*place, None, round)
            }
            None => {
                let (other, place, round) = next_curve(&self.def, shown, id, &extension)?;
                (place, Some(other), round)
            }
        };
        let Some(ends) = curve.ends() else {
            return Err(said(
                "a closed curve has no end to extend",
                format!("{} is closed", curve_name(id)),
            ));
        };
        let held = self.held_on_sketch_plane();
        let planes = self.planes_of(&curve, &held);
        let (lo, hi) = old.domain();
        let whole = Piece {
            id,
            t0: lo,
            t1: hi,
            start: ends[0],
            end: ends[1],
        };
        if round {
            self.set_kind(id, closed_kind(&curve, &old)?)?;
            self.hand_over(&curve, &old, shown, &[whole])?;
            self.release_ends(shown, id, &ends)?;
            if let SpaceCurve::Round { start, .. } = old {
                let mut full = old.clone();
                if let SpaceCurve::Round { end, closed, .. } = &mut full {
                    *end = start + std::f64::consts::TAU;
                    *closed = true;
                }
                shown.curves.insert(id, full);
            }
            self.prune_patterns()?;
            self.keep_held(&held)?;
            return Ok(ExtendMade { end: None, reached });
        }
        let moved = ends[extension.end];
        // The point there, else the curve's own end moved when nothing else
        // holds or uses it, else a new point.
        let there = reached.and_then(|c| point_at(&self.def, id, Some(c), place));
        let end = match there {
            Some(p) => p,
            None if self.moves_freely(moved, id, &planes, &held) => {
                self.move_point(moved, place)?;
                moved
            }
            None => self.add_point(place)?,
        };
        let mut new_ends = ends;
        new_ends[extension.end] = end;
        if new_ends[0] == new_ends[1] {
            return Err(said(
                "the curve would end where it starts",
                format!("{} would close on itself", curve_name(id)),
            ));
        }
        let kind = match (&curve.kind, &old) {
            (
                SpatialCurveKind::Spline { .. } | SpatialCurveKind::FittedSpline { .. },
                SpaceCurve::Spline(spline),
            ) => {
                let longer = spline.with_line(extension.end == 0, place).ok_or_else(|| {
                    said(
                        "the spline has no direction at that end to extend it along",
                        format!("{} has no tangent at its end", curve_name(id)),
                    )
                })?;
                let mut taken = BTreeSet::new();
                let kind =
                    self.spline_kind(&curve, &longer, new_ends[0], new_ends[1], &mut taken)?;
                shown.curves.insert(id, SpaceCurve::Spline(longer));
                kind
            }
            _ => {
                let longer = extended(&old, extension.end, place);
                let kind = self.piece_kind(
                    &curve,
                    &longer,
                    new_ends[0],
                    new_ends[1],
                    &mut BTreeSet::new(),
                )?;
                shown.curves.insert(id, longer);
                kind
            }
        };
        self.set_kind(id, kind)?;
        // What measured the curve goes, and the tangent's size or the
        // extension at the end that moved.
        let sizes: Vec<ConstraintUid> = self
            .def
            .dimensions
            .iter()
            .filter(|d| {
                matches!(d.kind, SpatialDimensionKind::TangentMagnitude { curve, end }
                    | SpatialDimensionKind::Extension { line: curve, end, .. }
                    if curve == id && end.index() == extension.end)
            })
            .map(|d| d.id)
            .collect();
        for size in sizes {
            self.drop_relation(size)?;
        }
        self.hand_over(&curve, &old, shown, &[whole])?;
        self.release_ends(shown, id, &curve.points())?;
        self.drop_lost_segments()?;
        self.join_planes(shown, &planes, &[id]);
        match (&to, reached) {
            (Some((target, _)), _) => {
                self.add_constraint(target.relation(end))?;
            }
            (None, Some(other)) => self.hold_on(shown, end, other),
            (None, None) => {}
        }
        self.prune_patterns()?;
        self.keep_held(&held)?;
        Ok(ExtendMade {
            end: Some(end),
            reached,
        })
    }

    /// Whether the curve's own end may move with it: no other curve or text
    /// uses it, and no relation or dimension names it but planes that hold
    /// the whole curve.
    fn moves_freely(
        &self,
        point: EntityUid,
        id: EntityUid,
        planes: &(Vec<ConstraintUid>, bool),
        held: &[EntityUid],
    ) -> bool {
        self.def.curves_at(point) == [id]
            && self.def.texts_at(point).is_empty()
            && self.def.patterns_of(point).is_empty()
            && (planes.1 || !held.contains(&point))
            && self.def.relations_of(point).iter().all(|k| {
                planes.0.contains(k)
                    || (planes.1
                        && matches!(
                            self.def.constraint(*k).map(|c| &c.kind),
                            Some(SpatialConstraintKind::OnSketchPlane { .. })
                        ))
            })
    }

    /// After an extension: the points `old` that the curve no longer uses.
    /// One that other geometry or a relation uses stays, on the curve where
    /// it lies on it; the others go.
    fn release_ends(
        &mut self,
        shown: &ShownSketch,
        id: EntityUid,
        old: &[EntityUid],
    ) -> Result<(), String> {
        let own = self
            .def
            .curve(id)
            .map(SpatialCurve::points)
            .unwrap_or_default();
        let mut kept: Vec<ConstraintUid> = Vec::new();
        for p in old {
            if own.contains(p) || self.def.point(*p).is_none() {
                continue;
            }
            let at = self.position(*p)?;
            let on = shown.curve(id).is_some_and(|c| c.closest(at).1 <= REACH);
            let tied = !self.def.curves_at(*p).is_empty()
                || !self.def.texts_at(*p).is_empty()
                || self
                    .def
                    .relations_of(*p)
                    .iter()
                    .any(|k| !self.membership(*k));
            if tied && on {
                kept.push(self.add_constraint(SpatialConstraintKind::PointOn {
                    point: *p,
                    curve: id,
                })?);
            } else if self.def.curves_at(*p).is_empty() && self.def.texts_at(*p).is_empty() {
                self.delete_point_only(*p, true)?;
            }
        }
        // A tangency of an arc at its old end holds on while that point lies
        // on the arc; a spline's needs the end itself.
        self.drop_loose_tangents(id)?;
        for relation in kept {
            let idle = self
                .redundant(shown)
                .is_none_or(|redundant| redundant.contains(&relation));
            if idle && self.def.constraint(relation).is_some() {
                self.def.constraints.retain(|c| c.id != relation);
                self.report.constraints.retain(|k| *k != relation);
                self.drop_loose_tangents(id)?;
            }
        }
        Ok(())
    }
}

/// The arc's full circle, or the elliptical arc's ellipse.
fn closed_kind(curve: &SpatialCurve, old: &SpaceCurve) -> Result<SpatialCurveKind, String> {
    match (&curve.kind, old) {
        (
            SpatialCurveKind::Arc {
                center,
                normal,
                plane,
                ..
            },
            SpaceCurve::Round { major, .. },
        ) => Ok(SpatialCurveKind::Circle {
            center: *center,
            radius: *major,
            normal: *normal,
            plane: *plane,
        }),
        (
            SpatialCurveKind::EllipticalArc {
                center,
                major,
                minor_radius,
                normal,
                frame,
                ..
            },
            _,
        ) => Ok(SpatialCurveKind::Ellipse {
            center: *center,
            major: *major,
            minor_radius: *minor_radius,
            normal: *normal,
            frame: *frame,
        }),
        _ => Err("only an arc closes into a full circle".to_owned()),
    }
}

/// A line or an arc with its end (0 the start, 1 the end) at `place`.
fn extended(old: &SpaceCurve, end: usize, place: V3) -> SpaceCurve {
    let mut longer = old.clone();
    match &mut longer {
        SpaceCurve::Line { a, b } => *(if end == 0 { a } else { b }) = place,
        SpaceCurve::Round {
            center,
            x,
            y,
            major,
            minor,
            start,
            end: stop,
            ..
        } => {
            let d = sub(place, *center);
            let t = (dot(d, *y) / *minor).atan2(dot(d, *x) / *major);
            let turn = std::f64::consts::TAU;
            if end == 0 {
                *start = *stop - (*stop - t).rem_euclid(turn);
            } else {
                *stop = *start + (t - *start).rem_euclid(turn);
            }
        }
        SpaceCurve::Spline(_) => {}
    }
    longer
}

/// The unit normal of the plane `points` lie in, turned to the side of the
/// frame's Z (then X, then Y); None when they lie on one line.
pub(super) fn plane_normal(points: &[V3]) -> Option<V3> {
    let from = *points.first()?;
    let far = points
        .iter()
        .copied()
        .max_by(|a, b| distance(*a, from).total_cmp(&distance(*b, from)))?;
    let along = unit(sub(far, from))?;
    let aside = points
        .iter()
        .map(|p| cross(along, sub(*p, from)))
        .max_by(|a, b| norm(*a).total_cmp(&norm(*b)))?;
    if norm(aside) <= REACH {
        return None;
    }
    unit(aside).map(turned_up)
}

/// A direction or its opposite, on the side of the frame's Z, then X, then Y.
fn turned_up(n: V3) -> V3 {
    let side = [2, 0, 1]
        .into_iter()
        .map(|k| n[k])
        .find(|v| v.abs() > 1e-9)
        .unwrap_or(1.0);
    if side < 0.0 { scale(n, -1.0) } else { n }
}
