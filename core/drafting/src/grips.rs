// SPDX-License-Identifier: MIT
//! Grips (mitcad#4739): the points of a selected entity a click takes hold
//! of ([`grips`]) and what dragging one does to its entity ([`stretch`]).
//! The move, rotation, scaling and mirroring a hot grip's other modes give
//! the selected entities are the modify commands' own
//! ([`crate::transform::Similarity`], [`crate::modify::transform`]).
//!
//! - A line has its ends and its middle (the middle moves the line); a
//!   polyline its vertices and the middle of each segment (mitcad#5221: a
//!   straight segment's moves it, an arc's gives the arc through it; a
//!   fitted polyline its frame's vertices alone, fitted again when one
//!   moves), a leader, a solid and a wipeout their vertices; a circle its
//!   center (moves it) and four quadrants (its radius); an arc its ends and
//!   its middle (the arc through the other two points and the one dragged)
//!   and its center; an ellipse its center and the ends of its axes; a
//!   spline its fit points when it has them (dragging one fits the spline
//!   through it again, mitcad#5220), else its control points (a closed
//!   spline's shared ones once); a point, a construction line, a ray, a
//!   text, a multiline text and a block reference their insertion point
//!   (they move by it); a dimension its extension lines' origins, its
//!   line or arc and its text (mitcad#4745). Other kinds have none.
//! - Grips are shown and edited for at most [`GRIP_LIMIT`] selected
//!   entities, so that a large selection never asks for them all.
//! - Mirroring keeps texts readable as Mirror does (the drawing's
//!   `$MIRRTEXT`).

use std::f64::consts::{PI, TAU};

use serde::Serialize;

use mitcad_geom2d::geometry::P2;

use crate::entity::{Entity, EntityKind, Polyline};

/// The most selected entities whose grips are shown and edited (the
/// classic drafting default).
pub const GRIP_LIMIT: usize = 100;

/// What a grip is of its entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GripKind {
    /// An end of a line or an arc.
    End,
    /// The middle of a line or an arc.
    Mid,
    /// The center of a circle, an arc or an ellipse.
    Center,
    /// A quadrant of a circle, an end of an ellipse's axis.
    Quadrant,
    /// A vertex of a polyline, a leader, a solid or a wipeout.
    Vertex,
    /// A spline's control point.
    Control,
    /// The point an entity is placed by.
    Insertion,
    /// A dimension's line or arc (mitcad#4745): where it lies, or an
    /// ordinate's leader end.
    Definition,
    /// A dimension's text (mitcad#4745).
    Text,
    /// A spline's fit point (mitcad#5220).
    Fit,
}

/// A grip of an entity: where it is and what it is; its index is its place
/// in [`grips`]' list.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Grip {
    pub at: P2,
    pub kind: GripKind,
}

fn grip(at: P2, kind: GripKind) -> Grip {
    Grip { at, kind }
}

fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn polar(center: P2, radius: f64, angle: f64) -> P2 {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

/// An angle's sweep counter-clockwise from `from` to `to`, in [0, 2π).
fn sweep(from: f64, to: f64) -> f64 {
    (to - from).rem_euclid(TAU)
}

/// The grips of an entity, in a fixed order per kind.
pub fn grips(entity: &Entity) -> Vec<Grip> {
    use GripKind::*;
    match &entity.kind {
        EntityKind::Line(l) => vec![
            grip(l.start, End),
            grip(
                [(l.start[0] + l.end[0]) / 2.0, (l.start[1] + l.end[1]) / 2.0],
                Mid,
            ),
            grip(l.end, End),
        ],
        EntityKind::Polyline(p) => {
            let mut out: Vec<Grip> = crate::pedit::frame(p)
                .iter()
                .map(|v| grip(v.at, Vertex))
                .collect();
            if crate::pedit::fit_of(p).is_none() {
                let segments = if p.closed {
                    p.vertices.len()
                } else {
                    p.vertices.len().saturating_sub(1)
                };
                for s in 0..segments {
                    if let Some(at) = crate::pedit::segment_middle(p, s) {
                        out.push(grip(at, Mid));
                    }
                }
            }
            out
        }
        EntityKind::Circle(c) => {
            let mut out = vec![grip(c.center, Center)];
            for k in 0..4 {
                out.push(grip(
                    polar(c.center, c.radius, f64::from(k) * PI / 2.0),
                    Quadrant,
                ));
            }
            out
        }
        EntityKind::Arc(a) => {
            let s = sweep(a.start_angle, a.end_angle);
            let s = if s == 0.0 { TAU } else { s };
            vec![
                grip(polar(a.center, a.radius, a.start_angle), End),
                grip(polar(a.center, a.radius, a.start_angle + s / 2.0), Mid),
                grip(polar(a.center, a.radius, a.start_angle + s), End),
                grip(a.center, Center),
            ]
        }
        EntityKind::Ellipse(e) => {
            let minor = [-e.major_axis[1] * e.ratio, e.major_axis[0] * e.ratio];
            vec![
                grip(e.center, Center),
                grip(add(e.center, e.major_axis), Quadrant),
                grip(sub(e.center, e.major_axis), Quadrant),
                grip(add(e.center, minor), Quadrant),
                grip(sub(e.center, minor), Quadrant),
            ]
        }
        EntityKind::Spline(s) if !s.fit.is_empty() => s.fit.iter().map(|p| grip(*p, Fit)).collect(),
        EntityKind::Spline(s) => {
            let shown = crate::spline_edit::visible_control(s);
            s.control[..shown]
                .iter()
                .map(|p| grip(*p, Control))
                .collect()
        }
        EntityKind::Point(p) => vec![grip(p.at, Insertion)],
        EntityKind::XLine(l) | EntityKind::Ray(l) => vec![grip(l.base, Insertion)],
        EntityKind::Text(t) => vec![grip(t.at, Insertion)],
        EntityKind::MText(m) => vec![grip(m.at, Insertion)],
        EntityKind::Insert(i) => vec![grip(i.at, Insertion)],
        EntityKind::Leader(l) => l.vertices.iter().map(|p| grip(*p, Vertex)).collect(),
        EntityKind::Solid(s) | EntityKind::Trace(s) => {
            s.corners.iter().map(|p| grip(*p, Vertex)).collect()
        }
        EntityKind::Wipeout(w) => w.boundary.iter().map(|p| grip(*p, Vertex)).collect(),
        // Dimensions (mitcad#4745): their extension lines' origins (or
        // their points on the curve, their vertex, their center), their
        // line or arc and their text.
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_) => {
            crate::dimension::points(&entity.kind)
                .into_iter()
                .map(|(_, at, kind)| grip(at, kind))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The index of the entity's grip at `at` (within `tolerance`), the
/// nearest of several.
pub fn grip_at(entity: &Entity, at: P2, tolerance: f64) -> Option<usize> {
    grips(entity)
        .iter()
        .enumerate()
        .map(|(i, g)| (i, dist(g.at, at)))
        .filter(|(_, d)| *d <= tolerance)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The circle through three points: its center and radius; None when they
/// are on one line.
fn circle_through(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    let scale = dist(a, b).max(dist(b, c)).max(dist(a, c));
    if !(d.is_finite() && d.abs() > 1e-12 * scale * scale) {
        return None;
    }
    let sq = |p: P2| p[0] * p[0] + p[1] * p[1];
    let x = (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d;
    let y = (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d;
    let center = [x, y];
    Some((center, dist(center, a)))
}

/// The arc from `from` through `via` to `to`: center, radius and its
/// counter-clockwise start and end angles.
fn arc_through(from: P2, via: P2, to: P2) -> Result<(P2, f64, f64, f64), String> {
    let Some((center, radius)) = circle_through(from, via, to) else {
        return Err("The arc's three points are on one line: drag the grip off it.".to_string());
    };
    let angle = |p: P2| (p[1] - center[1]).atan2(p[0] - center[0]);
    let (a, m, b) = (angle(from), angle(via), angle(to));
    // Counter-clockwise from `from` the middle comes before `to`: the arc
    // runs from `from`; else it runs from `to`.
    if sweep(a, m) < sweep(a, b) {
        Ok((center, radius, a, a + sweep(a, b)))
    } else {
        Ok((center, radius, b, b + sweep(b, a)))
    }
}

/// The entity with its grip `index` dragged to `to`: an end, a vertex or a
/// control point moves; a middle, a center or an insertion point moves the
/// whole entity; a quadrant sets a circle's radius or an ellipse's axis;
/// an arc's end or middle gives the arc through the other two points.
pub fn stretch(entity: &Entity, index: usize, to: P2) -> Result<Entity, String> {
    let Some(g) = grips(entity).get(index).copied() else {
        return Err("The entity has no such grip.".to_string());
    };
    let by = sub(to, g.at);
    let mut out = entity.clone();
    // A dimension's point moved: drawn again by the layout, measured
    // again, untied from what it was tied to (mitcad#4745).
    if let Some((code, ..)) = crate::dimension::points(&entity.kind).get(index).copied() {
        crate::dimension::set_point(&mut out.kind, code, to);
        return Ok(out);
    }
    match &mut out.kind {
        EntityKind::Line(l) => match index {
            0 => l.start = to,
            2 => l.end = to,
            _ => {
                l.start = add(l.start, by);
                l.end = add(l.end, by);
            }
        },
        EntityKind::Polyline(p) => match polyline_grip(p, index) {
            Some(PolylineGrip::Vertex(i)) => crate::pedit::move_vertex(p, i, to)?,
            Some(PolylineGrip::Segment(s)) => crate::pedit::stretch_segment(p, s, to)?,
            None => return Err("The entity has no such grip.".to_string()),
        },
        EntityKind::Circle(c) => {
            if index == 0 {
                c.center = to;
            } else {
                let r = dist(c.center, to);
                if !(r.is_finite() && r > 0.0) {
                    return Err(
                        "A circle's radius is above 0: drag the grip off its center.".to_string(),
                    );
                }
                c.radius = r;
            }
        }
        EntityKind::Arc(a) => {
            let points: Vec<P2> = grips(entity).iter().map(|g| g.at).collect();
            let (start, mid, end) = (points[0], points[1], points[2]);
            let (center, radius, s, e) = match index {
                0 => arc_through(to, mid, end)?,
                1 => arc_through(start, to, end)?,
                2 => arc_through(start, mid, to)?,
                _ => (to, a.radius, a.start_angle, a.end_angle),
            };
            a.center = center;
            a.radius = radius;
            a.start_angle = s;
            a.end_angle = e;
        }
        EntityKind::Ellipse(e) => match index {
            0 => e.center = to,
            1 | 2 => {
                let axis = if index == 1 {
                    sub(to, e.center)
                } else {
                    sub(e.center, to)
                };
                let old = e.major_axis[0].hypot(e.major_axis[1]);
                let new = axis[0].hypot(axis[1]);
                let minor = old * e.ratio;
                if !(new.is_finite() && new > 0.0) || minor > new {
                    return Err(
                        "The major axis cannot be shorter than the minor one: drag the grip further out."
                            .to_string(),
                    );
                }
                e.ratio = minor / new;
                e.major_axis = axis;
            }
            _ => {
                let major = e.major_axis[0].hypot(e.major_axis[1]);
                let minor = dist(e.center, to);
                if !(minor.is_finite() && minor > 0.0) || minor > major {
                    return Err(
                        "The minor axis cannot be longer than the major one or of no length."
                            .to_string(),
                    );
                }
                e.ratio = minor / major;
            }
        },
        EntityKind::Spline(s) => {
            use crate::spline_edit::{SplineEdit, apply};
            // A fit point fits the spline through it again; a control
            // point drops the fit data, which no longer gives it.
            let edit = if g.kind == GripKind::Fit {
                SplineEdit::MoveFit { index, to }
            } else {
                SplineEdit::MoveControl { index, to }
            };
            *s = apply(s, &edit)?;
        }
        EntityKind::Point(p) => p.at = to,
        EntityKind::XLine(l) | EntityKind::Ray(l) => l.base = to,
        EntityKind::Text(t) => {
            t.at = to;
            if let Some(align) = t.align_at.as_mut() {
                *align = add(*align, by);
            }
        }
        EntityKind::MText(m) => m.at = to,
        EntityKind::Insert(i) => {
            i.at = to;
            for a in &mut i.attributes {
                a.at = add(a.at, by);
            }
            // Worked out again where it is placed (`Drafting::place`).
            i.extent = None;
        }
        EntityKind::Leader(l) => l.vertices[index] = to,
        EntityKind::Solid(s) | EntityKind::Trace(s) => s.corners[index] = to,
        EntityKind::Wipeout(w) => {
            w.boundary[index] = to;
            w.refit_frame();
        }
        _ => return Err("The entity has no such grip.".to_string()),
    }
    Ok(out)
}

#[cfg(test)]
mod tests;

/// What a polyline's grip is of it (mitcad#5221).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolylineGrip {
    /// The vertex of this index (of a fitted polyline's frame).
    Vertex(usize),
    /// The middle of the segment of this index.
    Segment(usize),
}

/// What a polyline's grip of this index ([`grips`]' list) is; None for
/// none.
pub fn polyline_grip(p: &Polyline, index: usize) -> Option<PolylineGrip> {
    let n = crate::pedit::frame(p).len();
    if index < n {
        return Some(PolylineGrip::Vertex(index));
    }
    if crate::pedit::fit_of(p).is_some() {
        return None;
    }
    let segments = if p.closed {
        p.vertices.len()
    } else {
        p.vertices.len().saturating_sub(1)
    };
    (index - n < segments).then_some(PolylineGrip::Segment(index - n))
}
