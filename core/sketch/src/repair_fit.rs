// SPDX-License-Identifier: MIT
//! Fit to Lines and Arcs (mitcad#5835, `repair.rs`): splines, Bézier
//! curves, conics, elliptical arcs and polylines of short lines become
//! lines, arcs and circles within a tolerance (0.01 mm by default), by the
//! fit Trace Image makes of traced paths (`trace_fit.rs`, splines off).
//!
//! - **What is fitted:** the sketch's own profile curves are followed end
//!   to end into stretches, through places where exactly two curves meet
//!   and turn by no more than Max Angle (30° by default); a sharper turn is
//!   a corner and stays where it is. A stretch is fitted when it has a
//!   spline, a conic, an ellipse or an elliptical arc, or three lines or
//!   more (a polyline). A stretch of lines and arcs the fit would make no
//!   fewer is left as it is, and so are circles.
//! - **How:** points along the stretch, each curve's close enough that the
//!   fit's tolerance is their distance from the curves, are fitted by
//!   `trace_fit::plan` with the corner angle Max Angle; a closed stretch
//!   that all lies within the tolerance of one circle becomes that circle.
//! - **Joined as before:** the new curves of an open stretch end at its old
//!   end points, so the stretch's neighbours stay joined to it, also where
//!   both ends are at one place, the corner of a loop (mitcad#6872). Two
//!   end points a Coincident holds together there become one once the old
//!   curves are gone.
//! - **Keep Originals:** the curves fitted stay as construction geometry;
//!   otherwise they go, with their points nothing else uses and a
//!   Coincident that only held their ends together (mitcad#6870).

use std::collections::{BTreeMap, BTreeSet};

use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist, dot, norm};
use crate::ids::EntityUid;
use crate::repair::{Network, network};
use crate::trace_fit::{self, FitOptions, TraceInsert};
use crate::{ConstraintKind, EntityIndex, EntityKind, Ref};

/// Fit to Lines and Arcs' default tolerance (mm).
pub const FIT_TOLERANCE: f64 = 0.01;
/// Its default Max Angle (degrees).
pub const FIT_MAX_ANGLE: f64 = 30.0;

/// Fit to Lines and Arcs' settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineArcOptions {
    /// The largest distance of the new curves from the old (mm).
    pub tolerance: f64,
    /// A join that turns by more than this is a corner kept (degrees).
    pub max_angle: f64,
    /// The curves fitted stay as construction geometry.
    pub keep_originals: bool,
}

impl Default for LineArcOptions {
    fn default() -> Self {
        Self {
            tolerance: FIT_TOLERANCE,
            max_angle: FIT_MAX_ANGLE,
            keep_originals: false,
        }
    }
}

impl LineArcOptions {
    pub fn check(&self) -> Result<(), String> {
        if !(self.tolerance.is_finite() && self.tolerance > 0.0) {
            return Err(crate::said(
                "the tolerance must be more than zero",
                format!("tolerance {}", self.tolerance),
            ));
        }
        if !(self.max_angle.is_finite() && self.max_angle > 0.0 && self.max_angle <= 180.0) {
            return Err(crate::said(
                "Max Angle must be more than 0 and at most 180 degrees",
                format!("max_angle {}", self.max_angle),
            ));
        }
        Ok(())
    }
}

/// What Fit to Lines and Arcs did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinesAndArcs {
    /// The curves fitted (removed, or construction with Keep Originals).
    pub replaced: Vec<EntityUid>,
    /// The new lines, arcs and circles.
    pub made: Vec<EntityUid>,
    pub lines: usize,
    pub arcs: usize,
    pub circles: usize,
    /// The largest distance of the old curves' points from the new (mm).
    pub deviation: f64,
}

/// A stretch: its curves in order, each run forward or not, and whether it
/// closes smoothly on itself.
struct Stretch {
    curves: Vec<(EntityUid, bool)>,
    closed: bool,
}

impl SketchEdit<'_> {
    /// Fit to Lines and Arcs (see the module documentation).
    pub fn fit_lines_and_arcs(
        &mut self,
        only: Option<&[EntityUid]>,
        options: &LineArcOptions,
    ) -> Result<LinesAndArcs, String> {
        options.check()?;
        let scope = self.repair_scope(only)?;
        self.fit_in(&scope, options)
    }

    pub(crate) fn fit_in(
        &mut self,
        scope: &BTreeSet<EntityUid>,
        options: &LineArcOptions,
    ) -> Result<LinesAndArcs, String> {
        let solved = self.solved()?;
        solved.store(&mut self.def.entities);
        let net = network(&self.def, scope);
        let stretches = self.stretches(scope, &net, &solved.curves, options.max_angle);
        let fit = FitOptions {
            tolerance: options.tolerance,
            corner_angle: options.max_angle,
            splines: false,
            pixel: 0.0,
            constraints: false,
        };
        let mut out = LinesAndArcs::default();
        let mut replaced: BTreeSet<EntityUid> = BTreeSet::new();
        // The end points of the open stretches fitted that have two.
        let mut two_ends: Vec<(EntityUid, EntityUid)> = Vec::new();
        for stretch in stretches {
            let kinds: Vec<EntityKind> = stretch
                .curves
                .iter()
                .filter_map(|(id, _)| self.def.entity(*id).map(|e| e.kind.clone()))
                .collect();
            let free_form = kinds.iter().any(|k| {
                matches!(
                    k,
                    EntityKind::Spline { .. }
                        | EntityKind::FittedSpline { .. }
                        | EntityKind::Conic { .. }
                        | EntityKind::Ellipse { .. }
                        | EntityKind::EllipticalArc { .. }
                )
            });
            let lines = kinds
                .iter()
                .filter(|k| matches!(k, EntityKind::Line { .. }))
                .count();
            if !free_form && lines < 3 {
                continue;
            }
            let points = path_points(&stretch, &solved.curves, options.tolerance);
            if points.len() < 2 {
                continue;
            }
            let plan = trace_fit::plan(&[(points, stretch.closed)], &fit);
            let pieces: usize = plan.paths.iter().map(|p| p.pieces.len()).sum();
            if pieces == 0 || (!free_form && pieces >= stretch.curves.len()) {
                continue;
            }
            // The old ends of an open stretch, where the new curves end.
            let ends = (!stretch.closed).then(|| self.stretch_ends(&stretch));
            let made = trace_fit::insert(self, &plan)?;
            if let Some(Some((start, end))) = ends {
                self.reconnect(&made, start, end);
                if start != end {
                    two_ends.push((start, end));
                }
            }
            let [l, a, c, _] = plan.counts();
            out.lines += l;
            out.arcs += a;
            out.circles += c;
            out.deviation = out.deviation.max(plan.deviation);
            out.made.extend(made.curves.iter().copied());
            replaced.extend(stretch.curves.iter().map(|(id, _)| *id));
        }
        out.replaced = replaced.iter().copied().collect();
        if options.keep_originals {
            for id in &replaced {
                if let Some(e) = self.def.entity_mut(*id) {
                    e.construction = true;
                }
            }
        } else {
            self.drop_curves(&replaced);
            for (start, end) in two_ends {
                self.unite_held_ends(start, end);
            }
        }
        Ok(out)
    }

    /// The stretches of `scope` (see the module documentation).
    fn stretches(
        &self,
        scope: &BTreeSet<EntityUid>,
        net: &Network,
        curves: &BTreeMap<EntityUid, Curve2>,
        max_angle: f64,
    ) -> Vec<Stretch> {
        let index = EntityIndex::new(&self.def.entities);
        // The curves at each place, and whether they start there.
        let mut at_place: BTreeMap<EntityUid, Vec<(EntityUid, bool)>> = BTreeMap::new();
        let mut ends: BTreeMap<EntityUid, (EntityUid, EntityUid)> = BTreeMap::new();
        for id in scope {
            let Some((s, t)) = index.get(*id).and_then(|e| e.kind.ends()) else {
                continue;
            };
            let (ps, pt) = (net.place[&s], net.place[&t]);
            ends.insert(*id, (ps, pt));
            at_place.entry(ps).or_default().push((*id, true));
            at_place.entry(pt).or_default().push((*id, false));
        }
        let cos_max = max_angle.to_radians().cos();
        // Whether running along `a` (forward or not) into the place and on
        // along `b` turns by no more than Max Angle.
        let smooth = |a: (EntityUid, bool), b: (EntityUid, bool)| -> bool {
            let (Some(ca), Some(cb)) = (curves.get(&a.0), curves.get(&b.0)) else {
                return false;
            };
            // `a` arrives at its end when run forward, else at its start;
            // `b` leaves from its start when run forward, else its end.
            let arriving = direction(ca, a.1, a.1);
            let leaving = direction(cb, !b.1, b.1);
            match (arriving, leaving) {
                (Some(u), Some(v)) => dot(u, v) >= cos_max,
                _ => false,
            }
        };
        // The place a curve run `forward` ends at, and starts at.
        let head = |c: (EntityUid, bool)| ends.get(&c.0).map(|(s, t)| if c.1 { *t } else { *s });
        let tail = |c: (EntityUid, bool)| ends.get(&c.0).map(|(s, t)| if c.1 { *s } else { *t });
        // The other curve at a place where exactly two meet, run away from
        // it.
        let next = |place: EntityUid, from: EntityUid| -> Option<(EntityUid, bool)> {
            let list = at_place.get(&place)?;
            if list.len() != 2 {
                return None;
            }
            let other = list
                .iter()
                .find(|(id, _)| *id != from)
                .copied()
                .or_else(|| {
                    // One curve meeting itself: its other end.
                    (list[0].0 == list[1].0).then_some(list[1])
                })?;
            Some(other)
        };
        let mut seen: BTreeSet<EntityUid> = BTreeSet::new();
        let mut out = Vec::new();
        for id in scope {
            if seen.contains(id) {
                continue;
            }
            let Some(e) = index.get(*id) else { continue };
            if e.kind.ends().is_none() {
                // An ellipse or a closed spline on its own.
                seen.insert(*id);
                if !matches!(e.kind, EntityKind::Circle { .. }) && curves.contains_key(id) {
                    out.push(Stretch {
                        curves: vec![(*id, true)],
                        closed: true,
                    });
                }
                continue;
            }
            seen.insert(*id);
            let first = (*id, true);
            let mut run: std::collections::VecDeque<(EntityUid, bool)> =
                std::collections::VecDeque::from([first]);
            let mut closed = false;
            // Onwards from its end.
            loop {
                let last = *run.back().expect("not empty");
                let Some(place) = head(last) else { break };
                let Some(other) = next(place, last.0) else {
                    break;
                };
                let onward = (other.0, other.1);
                if onward.0 == first.0 {
                    closed = smooth(last, first);
                    break;
                }
                if seen.contains(&onward.0) || !smooth(last, onward) {
                    break;
                }
                seen.insert(onward.0);
                run.push_back(onward);
            }
            // Back from its start.
            if !closed {
                loop {
                    let front = *run.front().expect("not empty");
                    let Some(place) = tail(front) else { break };
                    let Some(other) = next(place, front.0) else {
                        break;
                    };
                    // Run towards the place: forward when it ends there.
                    let backward = (other.0, !other.1);
                    if seen.contains(&backward.0) || !smooth(backward, front) {
                        break;
                    }
                    seen.insert(backward.0);
                    run.push_front(backward);
                }
            }
            out.push(Stretch {
                curves: run.into_iter().collect(),
                closed,
            });
        }
        out
    }

    /// The start point of an open stretch's first curve and the end point
    /// of its last, as run.
    fn stretch_ends(&self, stretch: &Stretch) -> Option<(EntityUid, EntityUid)> {
        let ends_of = |c: &(EntityUid, bool)| -> Option<(EntityUid, EntityUid)> {
            let (s, t) = self.def.entity(c.0)?.kind.ends()?;
            Some(if c.1 { (s, t) } else { (t, s) })
        };
        let (start, _) = ends_of(stretch.curves.first()?)?;
        let (_, end) = ends_of(stretch.curves.last()?)?;
        Some((start, end))
    }

    /// The new curves of an open stretch (`made`, one path) end at the old
    /// stretch's end points: the first starts at `start`, the last ends at
    /// `end`. Where the stretch starts and ends at one place the new curves
    /// share a point of their own there (`trace_fit::insert`), which goes
    /// as well (mitcad#6872).
    fn reconnect(&mut self, made: &TraceInsert, start: EntityUid, end: EntityUid) {
        let (Some(&first), Some(&last), Some(&Some((new_start, new_end)))) =
            (made.curves.first(), made.curves.last(), made.ends.first())
        else {
            return;
        };
        for (curve, new, old) in [(first, new_start, start), (last, new_end, end)] {
            if let Some(e) = self.def.entity_mut(curve) {
                e.kind.replace_point(new, old);
            }
        }
        let unused: BTreeSet<EntityUid> = [new_start, new_end]
            .into_iter()
            .filter(|p| !self.referred_to(*p, *p))
            .collect();
        self.drop_entities(&unused);
    }

    /// Makes the two points a stretch started and ended at one, when a
    /// Coincident holds them together and the stretch's curves are gone: a
    /// spline's two ends are two points for their own tangents
    /// (`repair.rs`, mitcad#6586), which lines and arcs do not have. The
    /// point that stays is the one the constraint's own merge keeps
    /// ([`SketchEdit::coincident_merge`]: a fixed one, else the one more
    /// constraints and dimensions name), and what named the other names it.
    fn unite_held_ends(&mut self, start: EntityUid, end: EntityUid) {
        let merge = self
            .def
            .constraints
            .iter()
            .filter(|c| c.active)
            .find(|c| {
                matches!(c.kind, ConstraintKind::Coincident {
                    point: Ref::Point(p),
                    entity: Ref::Point(q),
                } if (p, q) == (start, end) || (p, q) == (end, start))
            })
            .and_then(|c| self.coincident_merge(&c.kind));
        if let Some((keep, gone)) = merge {
            self.merge_into(keep, gone);
        }
    }
}

/// The unit direction a curve runs at its start (`at_end` false) or end,
/// reversed when it is run backwards (`forward` false); `at_end` and
/// `forward` as the caller runs it.
fn direction(c: &Curve2, at_end: bool, forward: bool) -> Option<P2> {
    let (lo, hi) = c.domain();
    let d = c.eval(if at_end { hi } else { lo })[1];
    let n = norm(d);
    if n <= 0.0 {
        return None;
    }
    let u = [d[0] / n, d[1] / n];
    Some(if forward { u } else { [-u[0], -u[1]] })
}

/// Points along a stretch in its direction, close enough that their
/// distance from the fitted curves is the curves'.
fn path_points(stretch: &Stretch, curves: &BTreeMap<EntityUid, Curve2>, tolerance: f64) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    for (id, forward) in &stretch.curves {
        let Some(c) = curves.get(id) else {
            return Vec::new();
        };
        let (lo, hi) = c.domain();
        let mut points: Vec<P2> = match c {
            Curve2::Line { a, b } => vec![*a, *b],
            _ => {
                let params = c.sample_params(lo, hi);
                // Each span cut until its chord stays within a tenth of the
                // tolerance of the curve, at most 64 times.
                let mut list = Vec::new();
                for w in params.windows(2) {
                    let (p, q) = (c.point(w[0]), c.point(w[1]));
                    let mid = c.point(0.5 * (w[0] + w[1]));
                    let sag = dist(mid, [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]);
                    let cuts = ((sag / (0.1 * tolerance)).sqrt().ceil() as usize).clamp(1, 64);
                    for k in 0..cuts {
                        list.push(c.point(w[0] + (w[1] - w[0]) * k as f64 / cuts as f64));
                    }
                }
                list.push(c.point(hi));
                list
            }
        };
        if !forward {
            points.reverse();
        }
        if !out.is_empty() {
            points.remove(0);
        }
        out.extend(points);
    }
    if stretch.closed && out.len() > 2 && dist(out[0], out[out.len() - 1]) <= 1e-9 {
        out.pop();
    }
    out
}
