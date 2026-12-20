// SPDX-License-Identifier: MIT
//! The drafting adapter of the solver (mitcad#4753), modelled on the
//! sketch's (`core/sketch/src/solve.rs`): a group's entities become solver
//! points and curves, its constraints solver constraints, and the solved
//! points are read back into the entities.
//!
//! - A line is two points and a line; a circle a center and a radius; an
//!   arc its center, start and end (counter-clockwise, as DXF's); a point
//!   its point; an ellipse its center, its major axis' end and its minor
//!   radius, an elliptical arc with its ends on it.
//! - A polyline's vertices and segments are mapped one by one: each vertex
//!   a point, each straight segment a line between its vertices, each
//!   bulged one an arc through them about a center of its own (a clockwise
//!   one, a negative bulge, as the arc from its end to its start), so that
//!   the segments stay joined at their vertices. Its widths are kept.
//! - The system is built from the geometry given every time, as the
//!   sketch's is, so the same geometry and constraints always give the same
//!   result; its orientation choices (the side of a distance, which of the
//!   two angles) are taken from that geometry.

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_geom2d::geometry::P2;
use mitcad_solver::{
    Constraint as S, ConstraintId, DragGoal, EntityId, PointId, SolveResult, System,
};

use super::{Constraint, GroupStatus, Kind, Part, Ref};
use crate::entity::{
    Arc as ArcEntity, Circle as CircleEntity, DimKind, Dimension, Ellipse as EllipseEntity,
    EntityKind, Line as LineEntity, LinkAt, Point as PointEntity,
};
use crate::handle::Handle;

// --- Plane geometry -------------------------------------------------------------

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

fn norm(a: P2) -> f64 {
    a[0].hypot(a[1])
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// The left normal of a direction.
fn perp(a: P2) -> P2 {
    [-a[1], a[0]]
}

fn polar(center: P2, radius: f64, angle: f64) -> P2 {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

fn angle_of(center: P2, p: P2) -> f64 {
    (p[1] - center[1]).atan2(p[0] - center[0])
}

fn mid(a: P2, b: P2) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

/// The center of the arc of a polyline's segment from `p` to `q` with
/// this bulge (the tangent of a quarter of its sweep, positive
/// counter-clockwise).
pub(crate) fn bulge_center(p: P2, q: P2, bulge: f64) -> P2 {
    let chord = sub(q, p);
    let length = norm(chord);
    let sweep = 4.0 * bulge.atan();
    let half = (sweep / 2.0).tan();
    if length == 0.0 || !half.is_finite() || half == 0.0 {
        return mid(p, q);
    }
    let h = (length / 2.0) / half;
    add(mid(p, q), scale(perp(chord), h / length))
}

/// The sweep of an arc counter-clockwise from `s` to `e` about `c`, in
/// (0, 2π].
fn sweep(c: P2, s: P2, e: P2) -> f64 {
    let t = (angle_of(c, e) - angle_of(c, s)).rem_euclid(TAU);
    if t == 0.0 { TAU } else { t }
}

/// An ellipse's point at its parameter.
fn ellipse_point(e: &EllipseEntity, t: f64) -> P2 {
    let minor = scale(perp(e.major_axis), e.ratio);
    add(
        e.center,
        add(scale(e.major_axis, t.cos()), scale(minor, t.sin())),
    )
}

/// The parameter of a point on an ellipse.
fn ellipse_parameter(center: P2, major_axis: P2, ratio: f64, p: P2) -> f64 {
    let d = sub(p, center);
    let major = norm(major_axis);
    if major == 0.0 || ratio == 0.0 {
        return 0.0;
    }
    let u = scale(major_axis, 1.0 / major);
    let along = dot(d, u) / major;
    let across = dot(d, perp(u)) / (major * ratio);
    across.atan2(along).rem_euclid(TAU)
}

fn is_whole_ellipse(e: &EllipseEntity) -> bool {
    (e.end - e.start).abs() >= TAU - 1e-12 || (e.start == 0.0 && e.end == TAU)
}

/// How many segments a polyline has.
fn segment_count(n: usize, closed: bool) -> usize {
    match (n, closed) {
        (0 | 1, _) => 0,
        (n, true) => n,
        (n, false) => n - 1,
    }
}

// --- What an entity offers ------------------------------------------------------

/// What the messages call an entity's kind.
pub fn kind_words(kind: &EntityKind) -> &'static str {
    match kind {
        EntityKind::Line(_) => "line",
        EntityKind::Polyline(_) => "polyline",
        EntityKind::Circle(_) => "circle",
        EntityKind::Arc(_) => "arc",
        EntityKind::Ellipse(_) => "ellipse",
        EntityKind::Spline(_) => "spline",
        EntityKind::Point(_) => "point",
        EntityKind::XLine(_) | EntityKind::Ray(_) => "construction line",
        EntityKind::Text(_) | EntityKind::MText(_) => "text",
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_) => "dimension",
        EntityKind::Insert(_) => "block reference",
        EntityKind::Hatch(_) => "hatch",
        _ => "object",
    }
}

/// Whether an entity has the part (and can take constraints at all).
pub fn has_part(kind: &EntityKind, part: Part) -> bool {
    match kind {
        EntityKind::Line(_) => matches!(part, Part::Whole | Part::Start | Part::End | Part::Middle),
        EntityKind::Arc(_) => matches!(
            part,
            Part::Whole | Part::Start | Part::End | Part::Middle | Part::Center
        ),
        EntityKind::Circle(_) => matches!(part, Part::Whole | Part::Center),
        EntityKind::Ellipse(e) => match part {
            Part::Whole | Part::Center => true,
            Part::Start | Part::End => !is_whole_ellipse(e),
            _ => false,
        },
        EntityKind::Point(_) => part == Part::Whole,
        EntityKind::Polyline(p) => {
            let n = p.vertices.len();
            match part {
                Part::Whole => n >= 2,
                Part::Start | Part::End => n >= 2 && !p.closed,
                Part::Vertex(i) => (i as usize) < n,
                Part::Segment(i) => (i as usize) < segment_count(n, p.closed),
                _ => false,
            }
        }
        _ => false,
    }
}

/// Whether a part is a point.
fn is_position(kind: &EntityKind, part: Part) -> bool {
    match kind {
        EntityKind::Point(_) => part == Part::Whole,
        _ => part.is_position(),
    }
}

/// Where a part that is a point is.
pub fn part_position(kind: &EntityKind, part: Part) -> Option<P2> {
    match (kind, part) {
        (EntityKind::Line(l), Part::Start) => Some(l.start),
        (EntityKind::Line(l), Part::End) => Some(l.end),
        (EntityKind::Line(l), Part::Middle) => Some(mid(l.start, l.end)),
        (EntityKind::Arc(a), Part::Start) => Some(polar(a.center, a.radius, a.start_angle)),
        (EntityKind::Arc(a), Part::End) => Some(polar(a.center, a.radius, a.end_angle)),
        (EntityKind::Arc(a), Part::Center) => Some(a.center),
        (EntityKind::Arc(a), Part::Middle) => {
            let s = polar(a.center, a.radius, a.start_angle);
            let e = polar(a.center, a.radius, a.end_angle);
            Some(polar(
                a.center,
                a.radius,
                a.start_angle + sweep(a.center, s, e) / 2.0,
            ))
        }
        (EntityKind::Circle(c), Part::Center) => Some(c.center),
        (EntityKind::Ellipse(e), Part::Center) => Some(e.center),
        (EntityKind::Ellipse(e), Part::Start) => Some(ellipse_point(e, e.start)),
        (EntityKind::Ellipse(e), Part::End) => Some(ellipse_point(e, e.end)),
        (EntityKind::Point(p), Part::Whole) => Some(p.at),
        (EntityKind::Polyline(p), Part::Vertex(i)) => p.vertices.get(i as usize).map(|v| v.at),
        (EntityKind::Polyline(p), Part::Start) => p.vertices.first().map(|v| v.at),
        (EntityKind::Polyline(p), Part::End) => p.vertices.last().map(|v| v.at),
        _ => None,
    }
}

/// The parts of an entity that are points, with where they are: a line's
/// start, end and middle, an arc's and those and its center, a circle's
/// or an ellipse's center (an elliptical arc's ends too), a point's own,
/// a polyline's vertices.
pub fn point_parts(kind: &EntityKind) -> Vec<(Part, P2)> {
    let parts: Vec<Part> = match kind {
        EntityKind::Line(_) => vec![Part::Start, Part::End, Part::Middle],
        EntityKind::Arc(_) => vec![Part::Start, Part::End, Part::Middle, Part::Center],
        EntityKind::Circle(_) => vec![Part::Center],
        EntityKind::Ellipse(e) if is_whole_ellipse(e) => vec![Part::Center],
        EntityKind::Ellipse(_) => vec![Part::Center, Part::Start, Part::End],
        EntityKind::Point(_) => vec![Part::Whole],
        EntityKind::Polyline(p) => (0..p.vertices.len() as u32).map(Part::Vertex).collect(),
        _ => Vec::new(),
    };
    parts
        .into_iter()
        .filter_map(|part| part_position(kind, part).map(|at| (part, at)))
        .collect()
}

/// The part that is a point nearest to where an entity was picked; None
/// for an entity without such parts.
pub fn nearest_point_part(kind: &EntityKind, at: P2) -> Option<Part> {
    point_parts(kind)
        .into_iter()
        .min_by(|a, b| norm(sub(a.1, at)).total_cmp(&norm(sub(b.1, at))))
        .map(|(part, _)| part)
}

/// The distance of a point from the segment from `p` to `q`.
fn segment_distance(at: P2, p: P2, q: P2) -> f64 {
    let d = sub(q, p);
    let length = dot(d, d);
    let t = if length == 0.0 {
        0.0
    } else {
        (dot(sub(at, p), d) / length).clamp(0.0, 1.0)
    };
    norm(sub(at, add(p, scale(d, t))))
}

/// The part that is a curve where an entity was picked: a line, circle,
/// arc or ellipse itself, a polyline's segment nearest to the point; None
/// for an entity that is no curve the constraints take.
pub fn nearest_curve_part(kind: &EntityKind, at: P2) -> Option<Part> {
    match kind {
        EntityKind::Line(_)
        | EntityKind::Circle(_)
        | EntityKind::Arc(_)
        | EntityKind::Ellipse(_) => Some(Part::Whole),
        EntityKind::Polyline(p) => {
            let n = p.vertices.len();
            (0..segment_count(n, p.closed))
                .map(|i| {
                    let v = &p.vertices[i];
                    let q = p.vertices[(i + 1) % n].at;
                    let distance = if v.bulge == 0.0 {
                        segment_distance(at, v.at, q)
                    } else {
                        // The arc by sixteen chords.
                        let c = bulge_center(v.at, q, v.bulge);
                        let r = norm(sub(v.at, c));
                        let start = angle_of(c, v.at);
                        let turn = 4.0 * v.bulge.atan();
                        (0..16)
                            .map(|k| {
                                let a = polar(c, r, start + turn * k as f64 / 16.0);
                                let b = polar(c, r, start + turn * (k + 1) as f64 / 16.0);
                                segment_distance(at, a, b)
                            })
                            .fold(f64::INFINITY, f64::min)
                    };
                    (i, distance)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| Part::Segment(i as u32))
        }
        _ => None,
    }
}

/// Whether a part is an arc (an arc, a polyline's bulged segment): one
/// pick gives an angular constraint its sweep.
pub fn is_arc_part(kind: &EntityKind, part: Part) -> bool {
    part_circle(kind, part).is_some_and(|(_, _, sweep)| sweep.is_some())
}

/// A part that is a straight line: its ends.
pub(crate) fn part_line(kind: &EntityKind, part: Part) -> Option<(P2, P2)> {
    match (kind, part) {
        (EntityKind::Line(l), Part::Whole) => Some((l.start, l.end)),
        (EntityKind::Polyline(p), Part::Segment(i)) => {
            let i = i as usize;
            let n = p.vertices.len();
            let v = p.vertices.get(i)?;
            (v.bulge == 0.0).then(|| (v.at, p.vertices[(i + 1) % n].at))
        }
        _ => None,
    }
}

/// A part that is a circle or an arc: its center and radius, and an arc's
/// sweep.
pub(crate) fn part_circle(kind: &EntityKind, part: Part) -> Option<(P2, f64, Option<f64>)> {
    match (kind, part) {
        (EntityKind::Circle(c), Part::Whole) => Some((c.center, c.radius, None)),
        (EntityKind::Arc(a), Part::Whole) => {
            let s = polar(a.center, a.radius, a.start_angle);
            let e = polar(a.center, a.radius, a.end_angle);
            Some((a.center, a.radius, Some(sweep(a.center, s, e))))
        }
        (EntityKind::Polyline(p), Part::Segment(i)) => {
            let i = i as usize;
            let n = p.vertices.len();
            let v = p.vertices.get(i)?;
            if v.bulge == 0.0 {
                return None;
            }
            let q = p.vertices[(i + 1) % n].at;
            let c = bulge_center(v.at, q, v.bulge);
            Some((c, norm(sub(v.at, c)), Some(4.0 * v.bulge.atan().abs())))
        }
        _ => None,
    }
}

/// Whether two geometries of an entity map onto the same solver points
/// and curves (the same kind, a polyline's vertices, closing and arcs).
pub fn same_shape(a: &EntityKind, b: &EntityKind) -> bool {
    match (a, b) {
        (EntityKind::Line(_), EntityKind::Line(_))
        | (EntityKind::Circle(_), EntityKind::Circle(_))
        | (EntityKind::Arc(_), EntityKind::Arc(_))
        | (EntityKind::Point(_), EntityKind::Point(_)) => true,
        (EntityKind::Ellipse(x), EntityKind::Ellipse(y)) => {
            is_whole_ellipse(x) == is_whole_ellipse(y)
        }
        (EntityKind::Polyline(x), EntityKind::Polyline(y)) => {
            x.closed == y.closed
                && x.vertices.len() == y.vertices.len()
                && x.vertices
                    .iter()
                    .zip(&y.vertices)
                    .all(|(u, v)| (u.bulge == 0.0) == (v.bulge == 0.0))
        }
        _ => false,
    }
}

/// The numbers of an entity's geometry, to tell whether a solve moved it
/// (and, written with a constraint, whether another program changed it,
/// `dxf::constraints`).
pub(crate) fn numbers(kind: &EntityKind) -> Vec<f64> {
    match kind {
        EntityKind::Line(l) => vec![l.start[0], l.start[1], l.end[0], l.end[1]],
        EntityKind::Circle(c) => vec![c.center[0], c.center[1], c.radius],
        EntityKind::Arc(a) => {
            let s = polar(a.center, a.radius, a.start_angle);
            let e = polar(a.center, a.radius, a.end_angle);
            vec![a.center[0], a.center[1], s[0], s[1], e[0], e[1]]
        }
        EntityKind::Point(p) => vec![p.at[0], p.at[1]],
        EntityKind::Ellipse(e) => {
            let s = ellipse_point(e, e.start);
            let t = ellipse_point(e, e.end);
            vec![
                e.center[0],
                e.center[1],
                e.major_axis[0],
                e.major_axis[1],
                e.ratio * norm(e.major_axis),
                s[0],
                s[1],
                t[0],
                t[1],
            ]
        }
        EntityKind::Polyline(p) => p
            .vertices
            .iter()
            .flat_map(|v| [v.at[0], v.at[1], v.bulge])
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether a solve moved an entity's geometry by more than rounding.
pub fn moved(was: &EntityKind, now: &EntityKind) -> bool {
    moved_beyond(was, now, 1e-9)
}

/// Whether a solve moved an entity's geometry by more than `relative`
/// of its size (mitcad#4753: whether a group holds as drawn allows the
/// solver's own tolerance).
pub(crate) fn moved_beyond(was: &EntityKind, now: &EntityKind, relative: f64) -> bool {
    let (a, b) = (numbers(was), numbers(now));
    if a.len() != b.len() {
        return true;
    }
    let size = a.iter().chain(&b).fold(1.0f64, |m, v| m.max(v.abs()));
    a.iter()
        .zip(&b)
        .any(|(x, y)| (x - y).abs() > relative * size)
}

/// The constraint an associative dimension becomes: its kind and the parts
/// its points are tied to; None when it is not tied so that a constraint
/// can hold it.
pub fn dimension_refs(dim: &Dimension) -> Option<(Kind, Vec<Ref>)> {
    let part = |at: LinkAt| -> Option<Part> {
        Some(match at {
            LinkAt::Start => Part::Start,
            LinkAt::End => Part::End,
            LinkAt::Middle => Part::Middle,
            LinkAt::Center => Part::Center,
            LinkAt::Vertex(i) => Part::Vertex(i),
            LinkAt::Insertion => Part::Whole,
            LinkAt::OnCurve(_)
            | LinkAt::SegmentMiddle(_)
            | LinkAt::SegmentCenter(_)
            | LinkAt::SegmentOnCurve(..) => return None,
        })
    };
    // What a radius or a diameter measures: the arc or circle its first
    // tie is on, or a polyline's arc segment (mitcad#5350).
    let round = || {
        let l = dim.links.first()?;
        Some(match l.at {
            LinkAt::SegmentCenter(i) | LinkAt::SegmentOnCurve(i, _) => {
                Ref::new(l.entity, Part::Segment(i))
            }
            _ => Ref::whole(l.entity),
        })
    };
    let tied = |code: u8| {
        dim.links
            .iter()
            .find(|l| l.point == code)
            .and_then(|l| part(l.at).map(|p| Ref::new(l.entity, p)))
    };
    let mut entities: Vec<Handle> = Vec::new();
    for l in &dim.links {
        if !entities.contains(&l.entity) {
            entities.push(l.entity);
        }
    }
    match dim.kind {
        DimKind::Aligned => Some((Kind::Aligned, vec![tied(13)?, tied(14)?])),
        DimKind::Linear => {
            let turn = dim.rotation.rem_euclid(std::f64::consts::PI);
            let kind = if turn.abs() < 1e-9 || (turn - std::f64::consts::PI).abs() < 1e-9 {
                Kind::HorizontalDistance
            } else if (turn - FRAC_PI_2).abs() < 1e-9 {
                Kind::VerticalDistance
            } else {
                return None;
            };
            Some((kind, vec![tied(13)?, tied(14)?]))
        }
        DimKind::Radius => Some((Kind::Radius, vec![round()?])),
        DimKind::Diameter => Some((Kind::Diameter, vec![round()?])),
        DimKind::Angular if entities.len() == 2 => Some((
            Kind::Angular,
            vec![Ref::whole(entities[0]), Ref::whole(entities[1])],
        )),
        _ => None,
    }
}

// --- The system -----------------------------------------------------------------

/// A polyline's segment in the system.
#[derive(Clone, Copy, Debug)]
enum Seg {
    Line(EntityId),
    /// An arc about its own center; `reversed`: a clockwise segment, the
    /// solver's arc running from its end vertex to its start vertex.
    Arc {
        c: PointId,
        arc: EntityId,
        reversed: bool,
    },
}

/// An entity in the system.
#[derive(Clone, Debug)]
enum Mapped {
    Line {
        a: PointId,
        b: PointId,
        line: EntityId,
    },
    Circle {
        c: PointId,
        circle: EntityId,
    },
    Arc {
        c: PointId,
        s: PointId,
        e: PointId,
        arc: EntityId,
    },
    Point {
        p: PointId,
    },
    Ellipse {
        c: PointId,
        major: PointId,
        ellipse: EntityId,
        ends: Option<(PointId, PointId)>,
    },
    Polyline {
        vertices: Vec<PointId>,
        segments: Vec<Seg>,
    },
}

impl Mapped {
    /// Its points and curves in the system.
    fn ids(&self) -> (Vec<PointId>, Vec<EntityId>) {
        match self {
            Mapped::Line { a, b, line } => (vec![*a, *b], vec![*line]),
            Mapped::Circle { c, circle } => (vec![*c], vec![*circle]),
            Mapped::Arc { c, s, e, arc } => (vec![*c, *s, *e], vec![*arc]),
            Mapped::Point { p } => (vec![*p], Vec::new()),
            Mapped::Ellipse {
                c,
                major,
                ellipse,
                ends,
            } => {
                let mut points = vec![*c, *major];
                if let Some((s, e)) = ends {
                    points.extend([*s, *e]);
                }
                (points, vec![*ellipse])
            }
            Mapped::Polyline { vertices, segments } => {
                let mut points = vertices.clone();
                let mut curves = Vec::new();
                for s in segments {
                    match s {
                        Seg::Line(l) => curves.push(*l),
                        Seg::Arc { c, arc, .. } => {
                            points.push(*c);
                            curves.push(*arc);
                        }
                    }
                }
                (points, curves)
            }
        }
    }
}

/// A group in the solver: its entities mapped, its constraints added, each
/// solver constraint's own constraint known.
pub struct Built {
    pub system: System,
    mapped: HashMap<Handle, Mapped>,
    kinds: HashMap<Handle, EntityKind>,
    owners: HashMap<ConstraintId, Handle>,
}

impl Built {
    /// The system of these entities (as their geometry here has them) and
    /// constraints, added in the order given. Refused in words when an
    /// entity or a constraint cannot be mapped.
    pub fn new(
        entities: &[(Handle, EntityKind)],
        constraints: &[&Constraint],
    ) -> Result<Built, String> {
        let mut built = Built {
            system: System::new(),
            mapped: HashMap::new(),
            kinds: HashMap::new(),
            owners: HashMap::new(),
        };
        for (h, kind) in entities {
            let mapped = built.map_entity(kind)?;
            built.mapped.insert(*h, mapped);
            built.kinds.insert(*h, kind.clone());
        }
        for c in constraints {
            built.add_constraint(c)?;
        }
        Ok(built)
    }

    fn map_entity(&mut self, kind: &EntityKind) -> Result<Mapped, String> {
        let s = &mut self.system;
        let cannot = || format!("This {} cannot take constraints.", kind_words(kind));
        let words = |_e: mitcad_solver::Error| cannot();
        Ok(match kind {
            EntityKind::Line(l) => {
                let a = s.add_point(l.start[0], l.start[1]);
                let b = s.add_point(l.end[0], l.end[1]);
                let line = s.add_line(a, b).map_err(words)?;
                Mapped::Line { a, b, line }
            }
            EntityKind::Circle(c) => {
                let p = s.add_point(c.center[0], c.center[1]);
                let circle = s.add_circle(p, c.radius).map_err(words)?;
                Mapped::Circle { c: p, circle }
            }
            EntityKind::Arc(a) => {
                let c = s.add_point(a.center[0], a.center[1]);
                let sp = polar(a.center, a.radius, a.start_angle);
                let ep = polar(a.center, a.radius, a.end_angle);
                let sp = s.add_point(sp[0], sp[1]);
                let ep = s.add_point(ep[0], ep[1]);
                let arc = s.add_arc(c, sp, ep).map_err(words)?;
                Mapped::Arc {
                    c,
                    s: sp,
                    e: ep,
                    arc,
                }
            }
            EntityKind::Point(p) => Mapped::Point {
                p: s.add_point(p.at[0], p.at[1]),
            },
            EntityKind::Ellipse(e) => {
                let c = s.add_point(e.center[0], e.center[1]);
                let tip = add(e.center, e.major_axis);
                let major = s.add_point(tip[0], tip[1]);
                let minor = e.ratio * norm(e.major_axis);
                if is_whole_ellipse(e) {
                    let ellipse = s.add_ellipse(c, major, minor).map_err(words)?;
                    Mapped::Ellipse {
                        c,
                        major,
                        ellipse,
                        ends: None,
                    }
                } else {
                    let sp = ellipse_point(e, e.start);
                    let ep = ellipse_point(e, e.end);
                    let sp = s.add_point(sp[0], sp[1]);
                    let ep = s.add_point(ep[0], ep[1]);
                    let ellipse = s
                        .add_elliptical_arc(c, major, minor, sp, ep)
                        .map_err(words)?;
                    Mapped::Ellipse {
                        c,
                        major,
                        ellipse,
                        ends: Some((sp, ep)),
                    }
                }
            }
            EntityKind::Polyline(p) => {
                let n = p.vertices.len();
                if n < 2 {
                    return Err(cannot());
                }
                let vertices: Vec<PointId> = p
                    .vertices
                    .iter()
                    .map(|v| s.add_point(v.at[0], v.at[1]))
                    .collect();
                let mut segments = Vec::new();
                let count = segment_count(n, p.closed);
                for (i, v) in p.vertices.iter().enumerate().take(count) {
                    let j = (i + 1) % n;
                    let bulge = v.bulge;
                    if bulge == 0.0 {
                        segments.push(Seg::Line(
                            s.add_line(vertices[i], vertices[j]).map_err(words)?,
                        ));
                    } else {
                        let center = bulge_center(v.at, p.vertices[j].at, bulge);
                        let c = s.add_point(center[0], center[1]);
                        let (from, to) = if bulge > 0.0 {
                            (vertices[i], vertices[j])
                        } else {
                            (vertices[j], vertices[i])
                        };
                        let arc = s.add_arc(c, from, to).map_err(words)?;
                        segments.push(Seg::Arc {
                            c,
                            arc,
                            reversed: bulge < 0.0,
                        });
                    }
                }
                Mapped::Polyline { vertices, segments }
            }
            _ => return Err(cannot()),
        })
    }

    fn mapped(&self, r: &Ref) -> Result<&Mapped, String> {
        self.mapped
            .get(&r.entity)
            .ok_or_else(|| "An object the constraint holds is not in the drawing.".to_owned())
    }

    fn kind(&self, r: &Ref) -> Option<&EntityKind> {
        self.kinds.get(&r.entity)
    }

    /// Whether a part is a point.
    fn is_point(&self, r: &Ref) -> bool {
        self.kind(r).is_some_and(|k| is_position(k, r.part))
    }

    /// The solver point of a part that is a point; a middle is a point of
    /// its own held at the middle by a constraint of `owner`.
    fn point(&mut self, r: &Ref, owner: Handle) -> Result<PointId, String> {
        let none = || "The constraint holds a point the object does not have.".to_owned();
        let mapped = self.mapped(r)?.clone();
        let middle_of = match (&mapped, r.part) {
            (Mapped::Line { line, .. }, Part::Middle) => Some(*line),
            (Mapped::Arc { arc, .. }, Part::Middle) => Some(*arc),
            _ => None,
        };
        if let Some(curve) = middle_of {
            let at = self
                .kind(r)
                .and_then(|k| part_position(k, Part::Middle))
                .ok_or_else(none)?;
            let p = self.system.add_point(at[0], at[1]);
            let id = self
                .system
                .add_constraint(S::Midpoint(p, curve))
                .map_err(|_| none())?;
            self.owners.insert(id, owner);
            return Ok(p);
        }
        Ok(match (&mapped, r.part) {
            (Mapped::Line { a, .. }, Part::Start) => *a,
            (Mapped::Line { b, .. }, Part::End) => *b,
            (Mapped::Arc { s, .. }, Part::Start) => *s,
            (Mapped::Arc { e, .. }, Part::End) => *e,
            (Mapped::Arc { c, .. }, Part::Center) => *c,
            (Mapped::Circle { c, .. }, Part::Center) => *c,
            (Mapped::Ellipse { c, .. }, Part::Center) => *c,
            (
                Mapped::Ellipse {
                    ends: Some((s, _)), ..
                },
                Part::Start,
            ) => *s,
            (
                Mapped::Ellipse {
                    ends: Some((_, e)), ..
                },
                Part::End,
            ) => *e,
            (Mapped::Point { p }, Part::Whole) => *p,
            (Mapped::Polyline { vertices, .. }, Part::Vertex(i)) => {
                *vertices.get(i as usize).ok_or_else(none)?
            }
            (Mapped::Polyline { vertices, .. }, Part::Start) => {
                *vertices.first().ok_or_else(none)?
            }
            (Mapped::Polyline { vertices, .. }, Part::End) => *vertices.last().ok_or_else(none)?,
            _ => return Err(none()),
        })
    }

    /// The solver curve of a part: a line, circle, arc or ellipse whole, a
    /// polyline's segment, or the curve of a center.
    fn curve(&self, r: &Ref) -> Result<EntityId, String> {
        let none = || "The constraint holds a curve the object does not have.".to_owned();
        Ok(match (self.mapped(r)?, r.part) {
            (Mapped::Line { line, .. }, Part::Whole) => *line,
            (Mapped::Circle { circle, .. }, Part::Whole | Part::Center) => *circle,
            (Mapped::Arc { arc, .. }, Part::Whole | Part::Center) => *arc,
            (Mapped::Ellipse { ellipse, .. }, Part::Whole | Part::Center) => *ellipse,
            (Mapped::Polyline { segments, .. }, Part::Segment(i)) => {
                match segments.get(i as usize).ok_or_else(none)? {
                    Seg::Line(l) => *l,
                    Seg::Arc { arc, .. } => *arc,
                }
            }
            _ => return Err(none()),
        })
    }

    /// A part's two ends as points (a line's, a straight segment's).
    fn ends(&self, r: &Ref) -> Result<(PointId, PointId), String> {
        let none = || "The constraint holds a line the object does not have.".to_owned();
        match (self.mapped(r)?, r.part) {
            (Mapped::Line { a, b, .. }, Part::Whole) => Ok((*a, *b)),
            (Mapped::Polyline { vertices, segments }, Part::Segment(i)) => {
                let i = i as usize;
                match segments.get(i) {
                    Some(Seg::Line(_)) => Ok((vertices[i], vertices[(i + 1) % vertices.len()])),
                    _ => Err(none()),
                }
            }
            _ => Err(none()),
        }
    }

    /// Adds a constraint, its solver constraints owned by it.
    pub fn add_constraint(&mut self, c: &Constraint) -> Result<(), String> {
        for r in &c.refs {
            self.mapped(r)?;
        }
        let owner = c.handle;
        let kind = c.kind;
        let value = c.dimensional.as_ref().map_or(0.0, |d| d.value);
        let refs = c.refs.clone();
        let wrong = || match kind.arity() {
            (1, 1) => format!("{} cannot hold this object.", kind.name()),
            _ => format!("{} cannot hold these objects.", kind.name()),
        };
        let mut list: Vec<S> = Vec::new();
        match (kind, refs.as_slice()) {
            (Kind::Coincident, [a, b]) => match (self.is_point(a), self.is_point(b)) {
                (true, true) => {
                    let (p, q) = (self.point(a, owner)?, self.point(b, owner)?);
                    list.push(S::Coincident(p, q));
                }
                (true, false) => {
                    let p = self.point(a, owner)?;
                    list.push(S::PointOnCurve(p, self.curve(b)?));
                }
                (false, true) => {
                    let p = self.point(b, owner)?;
                    list.push(S::PointOnCurve(p, self.curve(a)?));
                }
                (false, false) => return Err(wrong()),
            },
            (Kind::Collinear, [a, b]) => list.push(S::Collinear(self.curve(a)?, self.curve(b)?)),
            (Kind::Concentric, [a, b]) => list.push(S::Concentric(self.curve(a)?, self.curve(b)?)),
            (Kind::Parallel, [a, b]) => list.push(S::Parallel(self.curve(a)?, self.curve(b)?)),
            (Kind::Perpendicular, [a, b]) => {
                list.push(S::Perpendicular(self.curve(a)?, self.curve(b)?))
            }
            (Kind::Tangent, [a, b]) => list.push(S::Tangent(self.curve(a)?, self.curve(b)?)),
            (Kind::Equal, [a, b]) => list.push(S::Equal(self.curve(a)?, self.curve(b)?)),
            (Kind::Fix, [a]) => {
                if self.is_point(a) {
                    list.push(S::FixPoint(self.point(a, owner)?));
                } else if let Mapped::Polyline { vertices, segments } = self.mapped(a)?.clone() {
                    list.extend(vertices.into_iter().map(S::FixPoint));
                    for s in segments {
                        if let Seg::Arc { arc, .. } = s {
                            list.push(S::FixEntity(arc));
                        }
                    }
                } else {
                    list.push(S::FixEntity(self.curve(a)?));
                }
            }
            (Kind::Horizontal | Kind::Vertical, [a]) => {
                let line = self.curve(a)?;
                list.push(if kind == Kind::Horizontal {
                    S::Horizontal(line)
                } else {
                    S::Vertical(line)
                });
            }
            (Kind::Horizontal | Kind::Vertical, [a, b]) => {
                if !(self.is_point(a) && self.is_point(b)) {
                    return Err(wrong());
                }
                let (p, q) = (self.point(a, owner)?, self.point(b, owner)?);
                list.push(if kind == Kind::Horizontal {
                    S::HorizontalPoints(p, q)
                } else {
                    S::VerticalPoints(p, q)
                });
            }
            (Kind::Symmetric, [a, b, axis]) => {
                let axis = self.curve(axis)?;
                match (self.is_point(a), self.is_point(b)) {
                    (true, true) => {
                        let (p, q) = (self.point(a, owner)?, self.point(b, owner)?);
                        list.push(S::SymmetricPoints { a: p, b: q, axis });
                    }
                    (false, false) => list.push(S::SymmetricEntities {
                        a: self.curve(a)?,
                        b: self.curve(b)?,
                        axis,
                    }),
                    _ => return Err(wrong()),
                }
            }
            (Kind::Aligned, [a]) => list.push(S::Length {
                line: self.curve(a)?,
                value,
            }),
            (Kind::Aligned, [a, b]) => match (self.is_point(a), self.is_point(b)) {
                (true, true) => {
                    let (p, q) = (self.point(a, owner)?, self.point(b, owner)?);
                    list.push(S::Distance { a: p, b: q, value });
                }
                (true, false) => {
                    let p = self.point(a, owner)?;
                    list.push(S::PointLineDistance {
                        point: p,
                        line: self.curve(b)?,
                        value,
                    });
                }
                (false, true) => {
                    let p = self.point(b, owner)?;
                    list.push(S::PointLineDistance {
                        point: p,
                        line: self.curve(a)?,
                        value,
                    });
                }
                (false, false) => list.push(S::LineDistance {
                    a: self.curve(a)?,
                    b: self.curve(b)?,
                    value,
                }),
            },
            (Kind::HorizontalDistance | Kind::VerticalDistance, refs) => {
                let (p, q) = match refs {
                    [a] => self.ends(a)?,
                    [a, b] if self.is_point(a) && self.is_point(b) => {
                        (self.point(a, owner)?, self.point(b, owner)?)
                    }
                    _ => return Err(wrong()),
                };
                list.push(if kind == Kind::HorizontalDistance {
                    S::HorizontalDistance {
                        a: p,
                        b: q,
                        value,
                        signed: false,
                    }
                } else {
                    S::VerticalDistance {
                        a: p,
                        b: q,
                        value,
                        signed: false,
                    }
                });
            }
            (Kind::Angular, [a]) => list.push(S::ArcSweep {
                arc: self.curve(a)?,
                value,
            }),
            (Kind::Angular, [a, b]) => list.push(S::Angle {
                a: self.curve(a)?,
                b: self.curve(b)?,
                value,
                supplement: Some(false),
            }),
            (Kind::Radius, [a]) => list.push(S::Radius {
                entity: self.curve(a)?,
                value,
            }),
            (Kind::Diameter, [a]) => list.push(S::Diameter {
                entity: self.curve(a)?,
                value,
            }),
            _ => return Err(wrong()),
        }
        for s in list {
            let id = self.system.add_constraint(s).map_err(|_| wrong())?;
            self.owners.insert(id, owner);
        }
        Ok(())
    }

    /// The solver constraints of a constraint.
    pub fn solver_ids_of(&self, owner: Handle) -> Vec<ConstraintId> {
        let mut out: Vec<ConstraintId> = self
            .owners
            .iter()
            .filter(|(_, h)| **h == owner)
            .map(|(id, _)| *id)
            .collect();
        out.sort_unstable();
        out
    }

    /// The constraint a solver constraint is of.
    pub fn owner(&self, id: ConstraintId) -> Option<Handle> {
        self.owners.get(&id).copied()
    }

    /// The soft goals that pull entities to their geometry here: their
    /// points, a circle's radius, an ellipse's minor radius.
    pub fn goals(&self, entities: &[(Handle, EntityKind)]) -> Vec<DragGoal> {
        let point = |point: PointId, target: P2| DragGoal::Point { point, target };
        let mut out = Vec::new();
        for (h, kind) in entities {
            let Some(mapped) = self.mapped.get(h) else {
                continue;
            };
            match (mapped, kind) {
                (Mapped::Line { a, b, .. }, EntityKind::Line(l)) => {
                    out.extend([point(*a, l.start), point(*b, l.end)]);
                }
                (Mapped::Circle { c, circle }, EntityKind::Circle(k)) => {
                    out.push(point(*c, k.center));
                    out.push(DragGoal::Radius {
                        entity: *circle,
                        target: k.radius,
                    });
                }
                (Mapped::Arc { c, s, e, .. }, EntityKind::Arc(a)) => {
                    out.push(point(*c, a.center));
                    out.push(point(*s, polar(a.center, a.radius, a.start_angle)));
                    out.push(point(*e, polar(a.center, a.radius, a.end_angle)));
                }
                (Mapped::Point { p }, EntityKind::Point(k)) => out.push(point(*p, k.at)),
                (
                    Mapped::Ellipse {
                        c,
                        major,
                        ellipse,
                        ends,
                    },
                    EntityKind::Ellipse(k),
                ) => {
                    out.push(point(*c, k.center));
                    out.push(point(*major, add(k.center, k.major_axis)));
                    out.push(DragGoal::Radius {
                        entity: *ellipse,
                        target: k.ratio * norm(k.major_axis),
                    });
                    if let Some((s, e)) = ends {
                        out.push(point(*s, ellipse_point(k, k.start)));
                        out.push(point(*e, ellipse_point(k, k.end)));
                    }
                }
                (Mapped::Polyline { vertices, segments }, EntityKind::Polyline(p)) => {
                    for (id, v) in vertices.iter().zip(&p.vertices) {
                        out.push(point(*id, v.at));
                    }
                    let n = p.vertices.len();
                    for (i, s) in segments.iter().enumerate() {
                        if let Seg::Arc { c, .. } = s
                            && let (Some(v), Some(w)) =
                                (p.vertices.get(i), p.vertices.get((i + 1) % n))
                        {
                            out.push(point(*c, bulge_center(v.at, w.at, v.bulge)));
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn at(&self, p: PointId) -> P2 {
        self.system.point(p).unwrap_or([0.0, 0.0])
    }

    /// An entity's geometry as solved, its other fields as `original` has
    /// them; None when it is not in the system or no longer fits.
    pub fn read(&self, h: Handle, original: &EntityKind) -> Option<EntityKind> {
        let mapped = self.mapped.get(&h)?;
        Some(match (mapped, original) {
            (Mapped::Line { a, b, .. }, EntityKind::Line(_)) => EntityKind::Line(LineEntity {
                start: self.at(*a),
                end: self.at(*b),
            }),
            (Mapped::Circle { c, circle }, EntityKind::Circle(_)) => {
                EntityKind::Circle(CircleEntity {
                    center: self.at(*c),
                    radius: self.system.radius(*circle)?,
                })
            }
            (Mapped::Arc { c, s, e, .. }, EntityKind::Arc(_)) => {
                let (c, s, e) = (self.at(*c), self.at(*s), self.at(*e));
                EntityKind::Arc(ArcEntity {
                    center: c,
                    radius: norm(sub(s, c)),
                    start_angle: angle_of(c, s).rem_euclid(TAU),
                    end_angle: angle_of(c, e).rem_euclid(TAU),
                })
            }
            (Mapped::Point { p }, EntityKind::Point(k)) => EntityKind::Point(PointEntity {
                at: self.at(*p),
                ..k.clone()
            }),
            (
                Mapped::Ellipse {
                    c,
                    major,
                    ellipse,
                    ends,
                },
                EntityKind::Ellipse(k),
            ) => {
                let center = self.at(*c);
                let mut major_axis = sub(self.at(*major), center);
                let mut minor = self.system.minor_radius(*ellipse)?;
                let length = norm(major_axis);
                if length == 0.0 || minor <= 0.0 {
                    return None;
                }
                // A minor axis grown past the major one: the axes swap (DXF's
                // ratio is at most 1); an arc's ends are measured again.
                if minor > length {
                    major_axis = scale(perp(major_axis), minor / length);
                    minor = length;
                }
                let ratio = minor / norm(major_axis);
                let (start, end) = match ends {
                    Some((s, e)) => {
                        let start = ellipse_parameter(center, major_axis, ratio, self.at(*s));
                        let mut end = ellipse_parameter(center, major_axis, ratio, self.at(*e));
                        if end <= start {
                            end += TAU;
                        }
                        (start, end)
                    }
                    None => (k.start, k.end),
                };
                EntityKind::Ellipse(EllipseEntity {
                    center,
                    major_axis,
                    ratio,
                    start,
                    end,
                })
            }
            (Mapped::Polyline { vertices, segments }, EntityKind::Polyline(p)) => {
                if vertices.len() != p.vertices.len() {
                    return None;
                }
                let mut out = p.clone();
                // Solved vertices are no fit of a frame (mitcad#5221).
                if crate::pedit::fit_of(&out).is_some() {
                    out.curve = None;
                }
                for (v, id) in out.vertices.iter_mut().zip(vertices) {
                    v.at = self.at(*id);
                }
                for (i, s) in segments.iter().enumerate() {
                    if let Seg::Arc { c, arc, reversed } = s {
                        let (center, from, to) = match self.system.entity_points(*arc) {
                            Some(points) if points.len() == 3 => {
                                (self.at(*c), self.at(points[1]), self.at(points[2]))
                            }
                            _ => continue,
                        };
                        let t = sweep(center, from, to);
                        let bulge = (t / 4.0).tan();
                        out.vertices[i].bulge = if *reversed { -bulge } else { bulge };
                    } else {
                        out.vertices[i].bulge = 0.0;
                    }
                }
                EntityKind::Polyline(out)
            }
            _ => return None,
        })
    }

    /// The group's degrees of freedom, fully constrained entities and
    /// redundant and conflicting constraints, after `result`.
    pub fn analyze_into(&mut self, status: &mut GroupStatus, result: &SolveResult) {
        let analysis = self.system.analyze();
        status.dof = analysis.dof;
        let mut fully: Vec<Handle> = self
            .mapped
            .iter()
            .filter(|(_, m)| {
                let (points, curves) = m.ids();
                points
                    .iter()
                    .all(|p| analysis.is_point_fully_constrained(*p))
                    && curves
                        .iter()
                        .all(|e| analysis.is_entity_fully_constrained(*e))
            })
            .map(|(h, _)| *h)
            .collect();
        fully.sort_unstable();
        status.fully_constrained = fully;
        let owners = |ids: Vec<ConstraintId>| -> Vec<Handle> {
            ids.into_iter()
                .filter_map(|id| self.owners.get(&id).copied())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        status.redundant = owners(analysis.redundant_constraints());
        let mut conflicting = result.conflicting();
        conflicting.extend(analysis.conflicting_constraints());
        status.conflicting = owners(conflicting);
    }

    /// What a dimensional constraint of this kind on these parts measures
    /// in the geometry the system was built from: the drawing's unit, or
    /// radians.
    pub fn measure(&self, kind: Kind, refs: &[Ref]) -> Result<f64, String> {
        let wrong = || format!("{} cannot measure these objects.", kind.name());
        let kind_of = |r: &Ref| self.kinds.get(&r.entity);
        let position = |r: &Ref| kind_of(r).and_then(|k| part_position(k, r.part));
        let line = |r: &Ref| kind_of(r).and_then(|k| part_line(k, r.part));
        let circle = |r: &Ref| kind_of(r).and_then(|k| part_circle(k, r.part));
        let point_line = |p: P2, (a, b): (P2, P2)| {
            let d = sub(b, a);
            let l = norm(d);
            if l == 0.0 {
                norm(sub(p, a))
            } else {
                (cross(d, sub(p, a)) / l).abs()
            }
        };
        let value = match (kind, refs) {
            (Kind::Aligned, [a]) => line(a).map(|(p, q)| norm(sub(q, p))),
            (Kind::Aligned, [a, b]) => match (position(a), position(b)) {
                (Some(p), Some(q)) => Some(norm(sub(q, p))),
                (Some(p), None) => line(b).map(|l| point_line(p, l)),
                (None, Some(q)) => line(a).map(|l| point_line(q, l)),
                (None, None) => match (line(a), line(b)) {
                    (Some(la), Some(lb)) => Some(point_line(mid(lb.0, lb.1), la)),
                    _ => None,
                },
            },
            (Kind::HorizontalDistance | Kind::VerticalDistance, refs) => {
                let ends = match refs {
                    [a] => line(a),
                    [a, b] => position(a).zip(position(b)),
                    _ => None,
                };
                ends.map(|(p, q)| {
                    if kind == Kind::HorizontalDistance {
                        (q[0] - p[0]).abs()
                    } else {
                        (q[1] - p[1]).abs()
                    }
                })
            }
            (Kind::Angular, [a]) => circle(a).and_then(|(_, _, sweep)| sweep),
            (Kind::Angular, [a, b]) => match (line(a), line(b)) {
                (Some((p, q)), Some((r, s))) => {
                    let (u, v) = (sub(q, p), sub(s, r));
                    let lengths = norm(u) * norm(v);
                    (lengths > 0.0).then(|| (dot(u, v) / lengths).clamp(-1.0, 1.0).acos())
                }
                _ => None,
            },
            (Kind::Radius, [a]) => circle(a).map(|(_, r, _)| r),
            (Kind::Diameter, [a]) => circle(a).map(|(_, r, _)| 2.0 * r),
            _ => None,
        };
        value.ok_or_else(wrong)
    }
}
