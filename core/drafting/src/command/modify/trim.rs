// SPDX-License-Identifier: MIT
//! Trim and Extend (mitcad#4742): cutting or boundary edges picked first
//! (Enter: every entity), then the objects to trim or extend, one pick
//! each, until Enter.
//!
//! Trim takes away the piece around the pick between the nearest cuts, as
//! the sketch's Trim does: an open object with no cut is erased when every
//! entity cuts (refused when the edges were picked), a closed one needs
//! two cuts and keeps the piece from the cut after the pick round to the
//! cut before it. Extend moves the end nearest the pick of a line, an arc
//! or an open polyline along its line or circle to the nearest edge ahead.

use std::f64::consts::TAU;

use mitcad_geom2d::bulge::{arc_center, is_arc, sweep_of};
use mitcad_geom2d::geometry::{Curve2, P2, add, dist, scale, sub, unit};

use super::super::pick::{Picked, picked};
use super::super::{Ask, Command, Context, Request, Step, Value};
use super::{
    Edges, Shape, curves_bounds, edges_near, entity, path_of, polyline_of, replace_with, set_kind,
    tolerance,
};
use crate::entity::EntityKind;
use crate::handle::Handle;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};

/// The commands `trim` and `extend`.
#[derive(Default)]
pub struct TrimCommand {
    /// Extend rather than trim.
    extend: bool,
    /// The edges picked; none: every entity.
    edges: Vec<Handle>,
    /// Whether the edges are given and the objects are asked for.
    objects: bool,
}

/// A new run of Trim.
pub fn make_trim() -> Box<dyn Command> {
    Box::<TrimCommand>::default()
}

/// A new run of Extend.
pub fn make_extend() -> Box<dyn Command> {
    Box::new(TrimCommand {
        extend: true,
        ..TrimCommand::default()
    })
}

impl Command for TrimCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if !self.objects {
            let what = if self.extend {
                "Boundary edges"
            } else {
                "Cutting edges"
            };
            return Request::new(Ask::Selection, &format!("{what}, or Enter for all"));
        }
        let prompt = if self.extend {
            "Object to extend"
        } else {
            "Object to trim"
        };
        Request::new(Ask::Entity, prompt)
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if !self.objects {
            return match value {
                Value::Selection(handles) => {
                    // Edges on a locked layer cut all the same.
                    for h in handles {
                        if !self.edges.contains(&h) {
                            self.edges.push(h);
                        }
                    }
                    self.objects = true;
                    Ok(Step::Next)
                }
                Value::Enter => {
                    self.objects = true;
                    Ok(Step::Next)
                }
                _ => Err("Select the edges in the view, or press Enter for all.".to_string()),
            };
        }
        let Some(pick) = picked(&value, cx.drafting, cx.space)? else {
            return Ok(Step::Done);
        };
        let edges = if self.edges.is_empty() {
            Edges::All
        } else {
            Edges::Picked(self.edges.clone())
        };
        if self.extend {
            extend(cx, pick, &edges)?;
        } else {
            trim(cx, pick, &edges)?;
        }
        Ok(Step::Next)
    }
}

/// Trims the picked object at the edges.
pub(crate) fn trim(cx: &mut Context<'_>, pick: Picked, edges: &Edges) -> Result<(), String> {
    let e = entity(cx, pick.handle)?;
    let shape = Shape::of(&e.kind)
        .ok_or("Trim takes lines, arcs, circles, ellipses, splines and polylines.")?;
    let bounds = shape.bounds().ok_or("The object has no extent to trim.")?;
    let tol = tolerance(&bounds);
    let near = bounds.inflate(tol);
    let curves = edges_near(cx.drafting, cx.space, edges, &near, pick.handle);
    let mut cuts: Vec<f64> = curves.iter().flat_map(|c| shape.hits(c, tol)).collect();
    let (lo, hi) = shape.domain();
    let eps = 1e-9 * (hi - lo).abs().max(1.0);
    let u = shape.closest(pick.at).0;
    let kinds = if shape.closed() {
        let period = hi - lo;
        for t in &mut cuts {
            *t = shape.wrap(*t);
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() <= eps);
        if cuts.len() >= 2 && cuts[0] + period - cuts[cuts.len() - 1] <= eps {
            cuts.pop();
        }
        if cuts.len() < 2 {
            None
        } else {
            let u = shape.wrap(u);
            let after = cuts
                .iter()
                .copied()
                .find(|t| *t > u)
                .unwrap_or(cuts[0] + period);
            let before = cuts
                .iter()
                .copied()
                .rev()
                .find(|t| *t < u)
                .unwrap_or(cuts[cuts.len() - 1] - period);
            let (mut a, mut b) = (after, before + period);
            if a >= hi {
                a -= period;
                b -= period;
            }
            Some(shape.piece(a, b).into_iter().collect::<Vec<_>>())
        }
    } else {
        cuts.retain(|t| *t > lo + eps && *t < hi - eps);
        let before = cuts.iter().copied().filter(|t| *t < u).reduce(f64::max);
        let after = cuts.iter().copied().filter(|t| *t > u).reduce(f64::min);
        if before.is_none() && after.is_none() {
            None
        } else {
            let mut kinds = Vec::new();
            if let Some(b) = before {
                kinds.extend(shape.piece(lo, b));
            }
            if let Some(a) = after {
                kinds.extend(shape.piece(a, hi));
            }
            Some(kinds)
        }
    };
    match (kinds, edges) {
        (Some(kinds), _) => replace_with(cx, pick.handle, kinds),
        // Nothing cuts it: with every entity as an edge, the sketch's rule
        // erases it.
        (None, Edges::All) => replace_with(cx, pick.handle, Vec::new()),
        (None, Edges::Picked(_)) => {
            Err("No cutting edge crosses the object where it was picked.".to_string())
        }
    }
}

/// How an end goes on beyond itself: along its line or round its circle.
#[derive(Clone, Copy, Debug)]
enum Onward {
    Line { dir: P2 },
    Circle { center: P2, ccw: bool, gap: f64 },
}

/// An end to extend: where it is and how it goes on.
#[derive(Clone, Copy, Debug)]
struct End {
    at: P2,
    onward: Onward,
}

/// The end of a polyline's path (its last segment's, else its first's)
/// and how it goes on.
fn path_end(path: &mitcad_geom2d::bulge::BulgePath, at_end: bool) -> Option<End> {
    let n = path.vertices.len();
    if path.closed || n < 2 {
        return None;
    }
    let (i, p, q) = if at_end {
        (n - 2, path.vertices[n - 2].at, path.vertices[n - 1].at)
    } else {
        (0, path.vertices[1].at, path.vertices[0].at)
    };
    // `p` to `q` is the end segment in the direction it goes on.
    let bulge = path.vertices[i].bulge;
    let bulge = if at_end { bulge } else { -bulge };
    if !is_arc(bulge) {
        return (dist(p, q) > 0.0).then(|| End {
            at: q,
            onward: Onward::Line {
                dir: unit(sub(q, p)),
            },
        });
    }
    let (center, _) = arc_center(p, q, bulge);
    Some(End {
        at: q,
        onward: Onward::Circle {
            center,
            ccw: bulge > 0.0,
            gap: TAU - sweep_of(bulge).abs(),
        },
    })
}

/// The end of a line, an arc or an open polyline nearest to a parameter.
fn end_of(shape: &Shape, u: f64) -> Option<(End, bool)> {
    let (lo, hi) = shape.domain();
    let at_end = u > (lo + hi) / 2.0;
    match shape {
        Shape::Curve(Curve2::Line { a, b }) => {
            let (from, to) = if at_end { (*a, *b) } else { (*b, *a) };
            (dist(from, to) > 0.0).then(|| {
                (
                    End {
                        at: to,
                        onward: Onward::Line {
                            dir: unit(sub(to, from)),
                        },
                    },
                    at_end,
                )
            })
        }
        Shape::Curve(Curve2::Arc {
            center,
            radius,
            start,
            end,
        }) => {
            let angle = if at_end { *end } else { *start };
            Some((
                End {
                    at: add(*center, scale([angle.cos(), angle.sin()], *radius)),
                    onward: Onward::Circle {
                        center: *center,
                        ccw: at_end,
                        gap: TAU - (end - start),
                    },
                },
                at_end,
            ))
        }
        Shape::Path { path, .. } => path_end(path, at_end).map(|e| (e, at_end)),
        _ => None,
    }
}

/// The curve an end runs over when extended (up to `reach` along a line,
/// round the gap of a circle) and how far along it a parameter of it
/// lies.
fn onward_curve(end: &End, reach: f64) -> (Curve2, Box<dyn Fn(f64) -> f64>) {
    match end.onward {
        Onward::Line { dir } => {
            let along: Box<dyn Fn(f64) -> f64> = Box::new(move |t: f64| t * reach);
            let curve = Curve2::Line {
                a: end.at,
                b: add(end.at, scale(dir, reach)),
            };
            (curve, along)
        }
        Onward::Circle { center, ccw, gap } => {
            let radius = dist(center, end.at);
            let a0 = (end.at[1] - center[1]).atan2(end.at[0] - center[0]);
            let (start, stop) = if ccw { (a0, a0 + gap) } else { (a0 - gap, a0) };
            let along: Box<dyn Fn(f64) -> f64> = Box::new(move |t: f64| {
                let t = t.clamp(start, stop);
                radius * if ccw { t - start } else { stop - t }
            });
            let curve = Curve2::Arc {
                center,
                radius,
                start,
                end: stop,
            };
            (curve, along)
        }
    }
}

/// Extends the picked object to the nearest edge ahead of its end.
pub(crate) fn extend(cx: &mut Context<'_>, pick: Picked, edges: &Edges) -> Result<(), String> {
    let e = entity(cx, pick.handle)?;
    let shape = Shape::of(&e.kind).ok_or("Extend takes lines, arcs and open polylines.")?;
    let (end, at_end) = end_of(&shape, shape.closest(pick.at).0)
        .ok_or("Extend takes lines, arcs and open polylines.")?;
    let bounds = shape
        .bounds()
        .ok_or("The object has no extent to extend.")?;
    let space_bounds = cx
        .drafting
        .space(cx.space)
        .and_then(|s| s.bounds())
        .map_or(bounds, |b| b.union(&bounds));
    let reach = space_bounds.size() * 2.0 + 1.0;
    let tol = tolerance(&space_bounds);
    let (path, along) = onward_curve(&end, reach);
    let target = nearest_ahead(cx, &path, along.as_ref(), edges, pick.handle, tol)
        .ok_or("No boundary edge lies ahead of the end.")?;
    let kind = match (&e.kind, shape) {
        (EntityKind::Line(l), _) => {
            let mut l = l.clone();
            if at_end {
                l.end = target;
            } else {
                l.start = target;
            }
            EntityKind::Line(l)
        }
        (EntityKind::Arc(a), Shape::Curve(Curve2::Arc { center, .. })) => {
            let mut a = a.clone();
            let angle = (target[1] - center[1]).atan2(target[0] - center[0]);
            if at_end {
                a.end_angle = angle.rem_euclid(TAU);
            } else {
                a.start_angle = angle.rem_euclid(TAU);
            }
            EntityKind::Arc(a)
        }
        (EntityKind::Polyline(p), _) => {
            let mut path = path_of(p);
            path.move_end(at_end, target);
            polyline_of(&path, p.width, p.linetype_gen)
        }
        _ => return Err("Extend takes lines, arcs and open polylines.".to_string()),
    };
    set_kind(cx, pick.handle, kind)
}

/// The nearest point along `path` (beyond its start) where an edge meets
/// it. Every entity: looked for piece by piece along the path through the
/// space's index, stopping at the first piece that has one.
fn nearest_ahead(
    cx: &Context<'_>,
    path: &Curve2,
    along: &dyn Fn(f64) -> f64,
    edges: &Edges,
    except: Handle,
    tol: f64,
) -> Option<P2> {
    let min_along = tol * 10.0;
    let best_of = |curves: &[Curve2], best: &mut Option<(f64, P2)>| {
        for c in curves {
            for hit in mitcad_geom2d::intersect::intersections(path, c, tol) {
                let s = along(hit.ta);
                if s > min_along && best.is_none_or(|b| s < b.0) {
                    *best = Some((s, hit.point));
                }
            }
        }
    };
    let mut best: Option<(f64, P2)> = None;
    match edges {
        Edges::Picked(_) => {
            let near = curves_bounds(std::slice::from_ref(path))?.inflate(tol);
            let curves = edges_near(cx.drafting, cx.space, edges, &near, except);
            best_of(&curves, &mut best);
        }
        Edges::All => {
            const PIECES: usize = 32;
            let store = cx.drafting.space(cx.space)?;
            let (t0, t1) = path.domain();
            let mut seen: Vec<Handle> = vec![except];
            for k in 0..PIECES {
                let (a, b) = (
                    t0 + (t1 - t0) * k as f64 / PIECES as f64,
                    t0 + (t1 - t0) * (k + 1) as f64 / PIECES as f64,
                );
                let Some(piece) = Rect::of_points(path.sample(a, b)) else {
                    continue;
                };
                let near = piece.inflate(tol + sagitta(path, b - a));
                let fresh: Vec<Handle> = store
                    .crossing(&near)
                    .into_iter()
                    .filter(|h| !seen.contains(h))
                    .collect();
                seen.extend(fresh.iter().copied());
                let curves =
                    edges_near(cx.drafting, cx.space, &Edges::Picked(fresh), &near, except);
                best_of(&curves, &mut best);
                if best.is_some_and(|(s, _)| s <= along(b)) {
                    break;
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// How far an arc's piece of this angle bows out of its chord's box.
fn sagitta(path: &Curve2, span: f64) -> f64 {
    match path {
        Curve2::Arc { radius, .. } => radius * (1.0 - (span / 2.0).cos()),
        _ => 0.0,
    }
}
