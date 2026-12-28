// SPDX-License-Identifier: MIT
//! The object snaps of the entities near the pointer (mitcad#4738): each
//! chunk's index gives the entities whose extents meet the aperture's
//! square, and only those are tested exactly and asked for their snap
//! points, crossings, feet and tangent points.
//!
//! The snaps' points come from what an entity takes on the plane
//! ([`Outline`]): the curves of lines, arcs, circles, ellipses, splines,
//! polylines (each segment) and leaders, a construction line around the
//! pointer, a point entity's point, a block reference's or a text's
//! insertion point. A hatch's area, a text's box and a dimension offer
//! none of their outline.
//!
//! The Origin snap (mitcad#5932) needs no entity: the user coordinate
//! system's origin, and the world's, are candidates of their own.

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_geom2d::geometry::{Curve2, P2, add, angle_after, dist, dot, norm, scale, sub};
use mitcad_geom2d::intersect::intersections;

use super::{GuideLine, Kinds, OnCurve, SnapAsk, SnapKind, Snapped};
use crate::blocks::{ATTRIBUTE_CONSTANT, Placement, place_kind};
use crate::entity::{Entity, EntityKind, Insert};
use crate::handle::Handle;
use crate::layers::shown_layer;
use crate::outline::Outline;
use crate::rect::Rect;
use crate::render::MAX_DEPTH;
use crate::store::Store;
use crate::tables::Tables;
use crate::xref::clip::{Region, XClip};

/// The most entities near the pointer whose snaps are worked out, the
/// nearest first: a view zoomed far out keeps its pointer moves short.
const MAX_NEAR: usize = 256;
/// The most entities under the pointer whose crossings are worked out
/// (every pair of them).
const MAX_CROSSING: usize = 32;

/// What says which entities are drawn, and so snapped to (mitcad#6468):
/// the drawing's tables, and the layers the viewport looked through
/// freezes.
#[derive(Clone, Copy)]
pub(super) struct Shown<'a> {
    pub(super) tables: &'a Tables,
    pub(super) frozen: &'a [Handle],
    /// Entities of the space passed over (mitcad#7453: those a drag moves).
    pub(super) except: &'a [Handle],
}

impl Shown<'_> {
    /// The layer an entity of the space draws on; None when it is not
    /// drawn, as the reference a block is edited in place through, or
    /// passed over.
    fn layer(&self, e: &Entity) -> Option<Handle> {
        let edit = self.tables.block_edit.as_ref();
        if edit.is_some_and(|edit| edit.reference == Some(e.handle))
            || self.except.contains(&e.handle)
        {
            return None;
        }
        shown_layer(&e.common, self.tables, None, self.frozen)
    }
}

/// What an entity near the pointer offers.
struct Near {
    handle: Handle,
    /// Its distance from the pointer.
    distance: f64,
    /// Its curves (a construction line's piece around the pointer).
    curves: Vec<Curve2>,
    /// A construction line or ray: its base, unit direction and whether
    /// it is a ray.
    infinite: Option<(P2, P2, bool)>,
    /// Its snap points with the line or arc each lies on.
    points: Vec<(SnapKind, P2, Option<OnCurve>)>,
}

/// A snap found, with its rank: the tier first, then the score.
struct Candidate {
    kind: SnapKind,
    point: P2,
    on: Option<OnCurve>,
    entities: Vec<Handle>,
    lines: Vec<GuideLine>,
    tier: u8,
    score: f64,
}

fn unit(v: P2) -> Option<P2> {
    let n = norm(v);
    (n > 0.0 && n.is_finite()).then(|| scale(v, 1.0 / n))
}

/// Whether the angle lies on an arc counter-clockwise from `start` to
/// `end` (`end` after `start`).
fn on_sweep(angle: f64, start: f64, end: f64) -> bool {
    angle_after(start - 1e-12, angle) <= end + 1e-12
}

/// The circle's points at 0°, 90°, 180° and 270°, exactly.
fn quadrants(center: P2, radius: f64) -> [(f64, P2); 4] {
    let [x, y] = center;
    [
        (0.0, [x + radius, y]),
        (FRAC_PI_2, [x, y + radius]),
        (PI, [x - radius, y]),
        (PI + FRAC_PI_2, [x, y - radius]),
    ]
}

/// The snap points of one curve.
fn curve_points(c: &Curve2, out: &mut Vec<(SnapKind, P2, Option<OnCurve>)>) {
    match c {
        Curve2::Line { a, b } => {
            let on = Some(OnCurve::Line { a: *a, b: *b });
            out.push((SnapKind::Endpoint, *a, on));
            out.push((SnapKind::Endpoint, *b, on));
            out.push((SnapKind::Midpoint, scale(add(*a, *b), 0.5), on));
        }
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let on = Some(OnCurve::Arc {
                center: *center,
                radius: *radius,
                start: *start,
                end: *end,
            });
            out.push((SnapKind::Endpoint, c.point(*start), on));
            out.push((SnapKind::Endpoint, c.point(*end), on));
            out.push((SnapKind::Midpoint, c.point((start + end) / 2.0), on));
            out.push((SnapKind::Center, *center, on));
            for (angle, p) in quadrants(*center, *radius) {
                if on_sweep(angle, *start, *end) {
                    out.push((SnapKind::Quadrant, p, on));
                }
            }
        }
        Curve2::Circle { center, radius, .. } => {
            out.push((SnapKind::Center, *center, None));
            for (_, p) in quadrants(*center, *radius) {
                out.push((SnapKind::Quadrant, p, None));
            }
        }
        Curve2::Ellipse { center, .. } => {
            out.push((SnapKind::Center, *center, None));
            for k in 0..4 {
                out.push((SnapKind::Quadrant, c.point(f64::from(k) * FRAC_PI_2), None));
            }
        }
        Curve2::EllipticalArc {
            center, start, end, ..
        } => {
            out.push((SnapKind::Endpoint, c.point(*start), None));
            out.push((SnapKind::Endpoint, c.point(*end), None));
            out.push((SnapKind::Center, *center, None));
            for k in 0..4 {
                let t = f64::from(k) * FRAC_PI_2;
                if on_sweep(t, *start, *end) {
                    out.push((SnapKind::Quadrant, c.point(t), None));
                }
            }
        }
        Curve2::Nurbs(_) => {
            if let Some((a, b)) = c.ends() {
                out.push((SnapKind::Endpoint, a, None));
                out.push((SnapKind::Endpoint, b, None));
            }
        }
    }
}

/// A piece of a construction line (or ray) around the pointer, long
/// enough for every crossing within the aperture.
fn infinite_piece(base: P2, direction: P2, ray: bool, cursor: P2, aperture: f64) -> Option<Curve2> {
    let reach = 4.0 * aperture + 1e-6 * (1.0 + norm(cursor));
    let t = dot(sub(cursor, base), direction);
    let mut t0 = t - reach;
    let t1 = t + reach;
    if ray {
        if t1 <= 0.0 {
            return None;
        }
        t0 = t0.max(0.0);
    }
    Some(Curve2::Line {
        a: add(base, scale(direction, t0)),
        b: add(base, scale(direction, t1)),
    })
}

/// What an entity offers near the pointer.
fn near_of(e: &Entity, outline: Outline, distance: f64, cursor: P2, aperture: f64) -> Near {
    let mut near = Near {
        handle: e.handle,
        distance,
        curves: Vec::new(),
        infinite: None,
        points: Vec::new(),
    };
    match outline {
        Outline::Curves { curves, .. } => {
            for c in &curves {
                curve_points(c, &mut near.points);
            }
            near.curves = curves;
        }
        Outline::Infinite {
            base,
            direction,
            ray,
        } => {
            if let Some(d) = unit(direction) {
                near.infinite = Some((base, d, ray));
                near.curves
                    .extend(infinite_piece(base, d, ray, cursor, aperture));
                if ray {
                    near.points.push((SnapKind::Endpoint, base, None));
                }
            }
        }
        Outline::Point(p) if matches!(e.kind, EntityKind::Point(_)) => {
            near.points.push((SnapKind::Node, p, None));
        }
        _ => {}
    }
    if let Some(at) = insertion_point(e) {
        near.points.push((SnapKind::Insertion, at, None));
    }
    near
}

/// A block reference's or a text's insertion point.
fn insertion_point(e: &Entity) -> Option<P2> {
    match &e.kind {
        EntityKind::Insert(i) => Some(i.at),
        EntityKind::Text(t) => Some(t.at),
        EntityKind::MText(m) => Some(m.at),
        _ => None,
    }
}

/// The entities the index finds near the pointer that are drawn and within
/// the aperture, or whose centre is (with Center snapping), the nearest
/// first.
fn gather(
    store: &Store<Entity>,
    shown: Option<Shown<'_>>,
    ask: &SnapAsk<'_>,
    kinds: Kinds,
    aperture: f64,
    near: &Rect,
    looked_at: &mut usize,
) -> Vec<Near> {
    let mut out = Vec::new();
    let tables = shown.map(|s| s.tables);
    for chunk in store.chunks() {
        for slot in chunk.candidates(near) {
            let Some(e) = chunk.items().get(slot as usize) else {
                continue;
            };
            *looked_at += 1;
            let layer = match shown {
                Some(s) => s.layer(e),
                None => e.common.visible.then_some(e.common.layer),
            };
            let Some(layer) = layer else {
                continue;
            };
            out.extend(consider(e, e.handle, ask, kinds, aperture));
            // A PDF underlay's page geometry, while `PDFOSNAP` is on
            // (mitcad#5219).
            if let (Some(tables), EntityKind::PdfUnderlay(u)) = (tables, &e.kind)
                && ask.settings.underlay_snaps
            {
                out.extend(underlay_near(
                    e.handle, u, tables, ask.cursor, aperture, near,
                ));
            }
            // The entities of a block reference's block (mitcad#4747).
            if let (Some(shown), EntityKind::Insert(insert)) = (shown, &e.kind) {
                let mut inside = Inside {
                    shown,
                    ask,
                    kinds,
                    aperture,
                    near,
                    top: e.handle,
                    looked_at: &mut *looked_at,
                    out: &mut out,
                    regions: Vec::new(),
                };
                let clip = e.common.xclip.as_deref();
                inside.reference(insert, clip, layer, &Placement::IDENTITY, 0);
            }
        }
    }
    out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    out.truncate(MAX_NEAR);
    out
}

/// What a PDF underlay's page offers the pointer (mitcad#5219): the
/// segments of its paths near it as lines (their ends, middles and the
/// nearest point), and the centres of its closed parts that are circles.
fn underlay_near(
    handle: Handle,
    u: &crate::kinds::PdfUnderlay,
    tables: &Tables,
    cursor: P2,
    aperture: f64,
    near: &Rect,
) -> Option<Near> {
    let (mut segments, centres) = crate::underlay::snap_geometry(u, tables, near);
    // Its texts (mitcad#5319): their insertion points, and the boxes of
    // those drawn in a font MitCad has.
    let (boxes, inserts) = crate::underlay::text_snaps(u, tables, near);
    segments.extend(boxes);
    let seg_distance = |a: P2, b: P2| {
        let d = sub(b, a);
        let len2 = dot(d, d);
        let t = if len2 > 0.0 {
            (dot(sub(cursor, a), d) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        dist(add(a, scale(d, t)), cursor)
    };
    let distance = segments
        .iter()
        .map(|(a, b)| seg_distance(*a, *b))
        .fold(f64::INFINITY, f64::min);
    let centre_near = centres
        .iter()
        .chain(inserts.iter())
        .any(|c| dist(*c, cursor) <= aperture);
    if distance > aperture && !centre_near {
        return None;
    }
    let mut n = Near {
        handle,
        distance: distance.min(aperture),
        curves: Vec::new(),
        infinite: None,
        points: Vec::new(),
    };
    for (a, b) in segments {
        let c = Curve2::Line { a, b };
        curve_points(&c, &mut n.points);
        n.curves.push(c);
    }
    n.points
        .extend(centres.into_iter().map(|c| (SnapKind::Center, c, None)));
    n.points
        .extend(inserts.into_iter().map(|c| (SnapKind::Insertion, c, None)));
    Some(n)
}

/// What an entity offers the pointer, as `handle`: within the aperture,
/// its insertion point near, or its centre near with Center snapping.
fn consider(
    e: &Entity,
    handle: Handle,
    ask: &SnapAsk<'_>,
    kinds: Kinds,
    aperture: f64,
) -> Option<Near> {
    let cursor = ask.cursor;
    let outline = e.outline();
    let distance = outline.distance(cursor);
    let under = distance <= aperture;
    let inserted_near = kinds.has(SnapKind::Insertion)
        && insertion_point(e).is_some_and(|at| dist(at, cursor) <= aperture);
    if !under && !inserted_near && !kinds.has(SnapKind::Center) {
        return None;
    }
    let mut n = near_of(e, outline, distance, cursor, aperture);
    n.handle = handle;
    let centre_near = n
        .points
        .iter()
        .any(|(k, p, _)| *k == SnapKind::Center && dist(*p, cursor) <= aperture);
    (under || inserted_near || centre_near).then_some(n)
}

/// A curve extended: a line on both ways (as far as the pointer could
/// need), an arc to its circle, an elliptical arc to its ellipse.
fn extended(c: &Curve2, cursor: P2, aperture: f64) -> Curve2 {
    match c {
        Curve2::Line { a, b } => match unit(sub(*b, *a)) {
            Some(d) => {
                let reach = 4.0 * aperture + dist(cursor, *a) + dist(cursor, *b);
                Curve2::Line {
                    a: sub(*a, scale(d, reach)),
                    b: add(*b, scale(d, reach)),
                }
            }
            None => c.clone(),
        },
        Curve2::Arc { center, radius, .. } => Curve2::Circle {
            center: *center,
            radius: *radius,
            start: 0.0,
        },
        Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            ..
        } => Curve2::Ellipse {
            center: *center,
            major: *major,
            minor: *minor,
            rotation: *rotation,
        },
        other => other.clone(),
    }
}

/// The crossings within the aperture of every pair of curves of two
/// lists.
fn crossings(a: &[Curve2], b: &[Curve2], cursor: P2, aperture: f64) -> Vec<P2> {
    let tol = 1e-9 * (1.0 + norm(cursor));
    let mut out: Vec<P2> = Vec::new();
    for ca in a {
        for cb in b {
            for hit in intersections(ca, cb, tol) {
                if dist(hit.point, cursor) <= aperture
                    && !out.iter().any(|p| dist(*p, hit.point) <= tol)
                {
                    out.push(hit.point);
                }
            }
        }
    }
    out
}

/// The feet of the perpendiculars from `base` on an entity: on a line
/// (extended), on a circle or an arc (both points across from the base,
/// on the arc; from the centre, the point towards the pointer), on a
/// construction line, the nearest point of another curve.
fn perpendiculars(n: &Near, base: P2, cursor: P2) -> Vec<P2> {
    let mut out = Vec::new();
    if let Some((b, d, ray)) = n.infinite {
        let t = dot(sub(base, b), d);
        if !ray || t >= 0.0 {
            out.push(add(b, scale(d, t)));
        }
        return out;
    }
    for c in &n.curves {
        match c {
            Curve2::Line { a, b } => {
                let d = sub(*b, *a);
                let len2 = dot(d, d);
                if len2 > 0.0 {
                    out.push(add(*a, scale(d, dot(sub(base, *a), d) / len2)));
                }
            }
            Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
                let towards = unit(sub(base, *center)).or_else(|| unit(sub(cursor, *center)));
                let Some(u) = towards else {
                    continue;
                };
                for p in [
                    add(*center, scale(u, *radius)),
                    sub(*center, scale(u, *radius)),
                ] {
                    let on = match c {
                        Curve2::Arc { start, end, .. } => {
                            let v = sub(p, *center);
                            on_sweep(v[1].atan2(v[0]), *start, *end)
                        }
                        _ => true,
                    };
                    if on {
                        out.push(p);
                    }
                }
            }
            other => {
                let (t, _) = other.closest(base);
                out.push(other.point(t));
            }
        }
    }
    out
}

/// The points where lines from `base` touch the entity's circles and
/// arcs (on the arc).
fn tangents(n: &Near, base: P2) -> Vec<P2> {
    let mut out = Vec::new();
    for c in &n.curves {
        let (center, radius, sweep) = match c {
            Curve2::Circle { center, radius, .. } => (*center, *radius, None),
            Curve2::Arc {
                center,
                radius,
                start,
                end,
            } => (*center, *radius, Some((*start, *end))),
            _ => continue,
        };
        let v = sub(base, center);
        let d = norm(v);
        if !(d > radius && radius > 0.0) {
            continue;
        }
        let phi = v[1].atan2(v[0]);
        let alpha = (radius / d).acos();
        for angle in [phi + alpha, phi - alpha] {
            if sweep.is_none_or(|(s, e)| on_sweep(angle, s, e)) {
                let (s, co) = angle.sin_cos();
                out.push([center[0] + radius * co, center[1] + radius * s]);
            }
        }
    }
    out
}

/// The point of an entity nearest the pointer and its distance.
fn nearest(n: &Near, cursor: P2) -> Option<(P2, f64)> {
    let mut best: Option<(P2, f64)> = None;
    if let Some((b, d, ray)) = n.infinite {
        let t = dot(sub(cursor, b), d);
        let t = if ray { t.max(0.0) } else { t };
        let p = add(b, scale(d, t));
        best = Some((p, dist(p, cursor)));
    } else {
        for c in &n.curves {
            let (t, d) = c.closest(cursor);
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((c.point(t), d));
            }
        }
    }
    if best.is_none() {
        // A point entity.
        for (_, p, _) in n.points.iter().filter(|(k, _, _)| *k == SnapKind::Node) {
            let d = dist(*p, cursor);
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((*p, d));
            }
        }
    }
    best
}

/// The object snap that holds at the pointer, if any.
pub(super) fn object_snap(
    store: &Store<Entity>,
    shown: Option<Shown<'_>>,
    ask: &SnapAsk<'_>,
    kinds: Kinds,
    aperture: f64,
    near_rect: &Rect,
    looked_at: &mut usize,
) -> Option<Snapped> {
    let cursor = ask.cursor;
    let near = gather(store, shown, ask, kinds, aperture, near_rect, looked_at);
    let mut found: Vec<Candidate> = Vec::new();
    let bonus = |kind: SnapKind| match kind {
        SnapKind::Endpoint | SnapKind::Intersection => 0.15 * aperture,
        _ => 0.0,
    };
    let mut push = |kind: SnapKind,
                    point: P2,
                    on: Option<OnCurve>,
                    entities: Vec<Handle>,
                    lines: Vec<GuideLine>,
                    tier: u8,
                    score: f64| {
        if point.iter().all(|v| v.is_finite()) {
            found.push(Candidate {
                kind,
                point,
                on,
                entities,
                lines,
                tier,
                score,
            });
        }
    };

    // The points of the entities: within the aperture; a centre also with
    // the pointer on its curve.
    for n in &near {
        for (kind, p, on) in &n.points {
            if !kinds.has(*kind) {
                continue;
            }
            let d = dist(*p, cursor);
            if d <= aperture {
                push(
                    *kind,
                    *p,
                    *on,
                    vec![n.handle],
                    Vec::new(),
                    0,
                    d - bonus(*kind),
                );
            } else if *kind == SnapKind::Center && n.distance <= aperture {
                push(*kind, *p, *on, vec![n.handle], Vec::new(), 1, n.distance);
            }
        }
    }

    // The origin (mitcad#5932), entity or none there: after the entities'
    // points, so that an entity's point on it ranks first when as near.
    if kinds.has(SnapKind::Origin) {
        for p in origins(ask) {
            let d = dist(p, cursor);
            if d <= aperture {
                push(SnapKind::Origin, p, None, Vec::new(), Vec::new(), 0, d);
            }
        }
    }

    // Where two entities under the pointer cross, or would cross extended.
    let under: Vec<&Near> = near
        .iter()
        .filter(|n| n.distance <= aperture)
        .take(MAX_CROSSING)
        .collect();
    if kinds.has(SnapKind::Intersection) || kinds.has(SnapKind::ApparentIntersection) {
        let long: Vec<Vec<Curve2>> = under
            .iter()
            .map(|n| {
                n.curves
                    .iter()
                    .map(|c| extended(c, cursor, aperture))
                    .collect()
            })
            .collect();
        for (i, first) in under.iter().enumerate() {
            for (j, second) in under.iter().enumerate().skip(i + 1) {
                let pair = vec![first.handle, second.handle];
                if kinds.has(SnapKind::Intersection) {
                    for p in crossings(&first.curves, &second.curves, cursor, aperture) {
                        let d = dist(p, cursor);
                        let score = d - bonus(SnapKind::Intersection);
                        push(
                            SnapKind::Intersection,
                            p,
                            None,
                            pair.clone(),
                            Vec::new(),
                            0,
                            score,
                        );
                    }
                }
                if kinds.has(SnapKind::ApparentIntersection) {
                    for p in crossings(&long[i], &long[j], cursor, aperture) {
                        let d = dist(p, cursor);
                        let kind = SnapKind::ApparentIntersection;
                        push(kind, p, None, pair.clone(), Vec::new(), 0, d);
                    }
                }
            }
        }
    }

    // From the base point: perpendicular feet and tangent points, near
    // the pointer or anywhere on an entity under it.
    if let Some(base) = ask.base {
        for n in &under {
            let mut from_base = Vec::new();
            if kinds.has(SnapKind::Perpendicular) {
                from_base.extend(
                    perpendiculars(n, base, cursor)
                        .into_iter()
                        .map(|p| (SnapKind::Perpendicular, p)),
                );
            }
            if kinds.has(SnapKind::Tangent) {
                from_base.extend(
                    tangents(n, base)
                        .into_iter()
                        .map(|p| (SnapKind::Tangent, p)),
                );
            }
            for (kind, p) in from_base {
                let d = dist(p, cursor);
                let line = vec![GuideLine { from: base, to: p }];
                if d <= aperture {
                    push(kind, p, None, vec![n.handle], line, 0, d);
                } else if n.distance <= aperture && on_entity(n, p) {
                    // Of several points on the entity, the one nearer the
                    // pointer.
                    let score = n.distance + d * 1e-9;
                    push(kind, p, None, vec![n.handle], line, 1, score);
                }
            }
        }
    }

    // Paths through acquired points: a line's or an arc's extension past
    // an acquired end, a path from the base point parallel to an acquired
    // line.
    for a in ask.acquired {
        if let (Some(SnapKind::Endpoint), Some(on)) = (a.snap, a.on)
            && kinds.has(SnapKind::Extension)
            && let Some(p) = extension(a.at, on, cursor, aperture)
        {
            let line = vec![GuideLine { from: a.at, to: p }];
            let d = dist(p, cursor);
            push(SnapKind::Extension, p, None, Vec::new(), line, 2, d);
        }
        if let (Some(base), Some(OnCurve::Line { a: p, b: q })) = (ask.base, a.on)
            && kinds.has(SnapKind::Parallel)
            && let Some(d) = unit(sub(q, p))
        {
            let foot = add(base, scale(d, dot(sub(cursor, base), d)));
            let off = dist(foot, cursor);
            if off <= aperture && dist(foot, base) > aperture {
                let line = vec![GuideLine {
                    from: base,
                    to: foot,
                }];
                push(SnapKind::Parallel, foot, None, Vec::new(), line, 2, off);
            }
        }
    }

    // The nearest point of an entity under the pointer; with Parallel, a
    // line under the pointer marked to be acquired.
    for n in &under {
        if kinds.has(SnapKind::Nearest)
            && let Some((p, d)) = nearest(n, cursor)
            && d <= aperture
        {
            push(SnapKind::Nearest, p, None, vec![n.handle], Vec::new(), 3, d);
        }
        if kinds.has(SnapKind::Parallel) {
            for c in &n.curves {
                if let Curve2::Line { a, b } = c {
                    let (t, d) = c.closest(cursor);
                    if d <= aperture {
                        let on = Some(OnCurve::Line { a: *a, b: *b });
                        push(
                            SnapKind::Parallel,
                            c.point(t),
                            on,
                            vec![n.handle],
                            Vec::new(),
                            4,
                            d,
                        );
                    }
                }
            }
        }
    }

    let best = found
        .into_iter()
        .min_by(|a, b| a.tier.cmp(&b.tier).then(a.score.total_cmp(&b.score)))?;
    let mut s = Snapped::free(best.point);
    s.snap = Some(best.kind);
    s.entities = best.entities;
    s.lines = best.lines;
    s.on = best.on;
    Some(s)
}

/// The points the Origin snap offers (mitcad#5932): the user coordinate
/// system's origin, and the world's when that is elsewhere.
fn origins(ask: &SnapAsk<'_>) -> Vec<P2> {
    let world = [0.0, 0.0];
    let ucs = ask.ucs.origin;
    if dist(ucs, world) <= 1e-9 * (1.0 + norm(ucs)) {
        vec![world]
    } else {
        vec![ucs, world]
    }
}

/// Whether a point found from the base point lies on the entity itself
/// (not on a line's extension).
fn on_entity(n: &Near, p: P2) -> bool {
    let tol = 1e-7 * (1.0 + norm(p));
    if let Some((b, d, ray)) = n.infinite {
        return !ray || dot(sub(p, b), d) >= -tol;
    }
    n.curves.iter().any(|c| c.closest(p).1 <= tol)
}

/// The point of a line's or an arc's extension past its end `at` nearest
/// the pointer, when it is within the aperture.
fn extension(at: P2, on: OnCurve, cursor: P2, aperture: f64) -> Option<P2> {
    let p = match on {
        OnCurve::Line { a, b } => {
            let far = if dist(a, at) >= dist(b, at) { a } else { b };
            let d = unit(sub(at, far))?;
            let t = dot(sub(cursor, at), d);
            if t <= 0.0 {
                return None;
            }
            add(at, scale(d, t))
        }
        OnCurve::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let u = unit(sub(cursor, center))?;
            let angle = u[1].atan2(u[0]);
            if on_sweep(angle, start, end) {
                return None;
            }
            add(center, scale(u, radius))
        }
    };
    (dist(p, cursor) <= aperture).then_some(p)
}

// --- Snaps into block references (mitcad#4747) ----------------------------------

/// The most copies of an arrayed reference looked into for snaps.
const MAX_SNAP_COPIES: u64 = 4096;

/// The entities of the blocks under the pointer, placed where their
/// references show them: each block's own index gives those near the
/// pointer (mapped into the block's coordinates), nested references are
/// followed up to the renderer's depth. A snap on one is on the top-level
/// reference (its handle).
struct Inside<'a, 'b> {
    shown: Shown<'a>,
    ask: &'a SnapAsk<'b>,
    kinds: Kinds,
    aperture: f64,
    near: &'a Rect,
    top: Handle,
    looked_at: &'a mut usize,
    out: &'a mut Vec<Near>,
    /// The clip boundaries of the clipped references looked into
    /// (mitcad#5215), placed in the space: a snap only where all show.
    regions: Vec<Region>,
}

impl Inside<'_, '_> {
    /// What a block's entity offers that its clipped references show: its
    /// points the boundaries show, its curves only when the pointer is
    /// where they show; None when nothing is left.
    fn visible(&self, mut near: Near) -> Option<Near> {
        if self.regions.is_empty() {
            return Some(near);
        }
        let shows = |p: P2| self.regions.iter().all(|r| r.shows(p));
        near.points.retain(|(_, p, _)| shows(*p));
        if !shows(self.ask.cursor) {
            near.curves.clear();
            near.infinite = None;
        }
        (!near.points.is_empty() || !near.curves.is_empty()).then_some(near)
    }

    /// A reference's copies, `outer` mapping its coordinates into the
    /// space's, each cut by its clip boundary (`clip`) when it has one; its
    /// block's entities on layer 0 draw on `layer`, the reference's.
    fn reference(
        &mut self,
        insert: &Insert,
        clip: Option<&XClip>,
        layer: Handle,
        outer: &Placement,
        depth: usize,
    ) {
        if depth >= MAX_DEPTH {
            return;
        }
        let Shown { tables, frozen, .. } = self.shown;
        let Some(def) = tables.blocks.get(insert.block) else {
            return;
        };
        let Some(bounds) = def.entities.bounds() else {
            return;
        };
        let columns = insert.columns.max(1);
        let rows = insert.rows.max(1);
        if u64::from(columns) * u64::from(rows) > MAX_SNAP_COPIES {
            return;
        }
        for col in 0..columns {
            for row in 0..rows {
                let m = Placement::of_insert(insert, def.base, col, row).then(outer);
                let Some(local) = m.inverse().and_then(|back| {
                    Rect::of_points(self.near.corners().iter().map(|p| back.apply(*p)))
                }) else {
                    continue;
                };
                if !local.intersects(&bounds) {
                    continue;
                }
                let region = clip
                    .filter(|c| c.cuts())
                    .and_then(|c| Region::of(c, |p| m.apply(p)));
                let cut = region.is_some();
                self.regions.extend(region);
                for chunk in def.entities.chunks() {
                    for slot in chunk.candidates(&local) {
                        let Some(be) = chunk.items().get(slot as usize) else {
                            continue;
                        };
                        *self.looked_at += 1;
                        let Some(on) = shown_layer(&be.common, tables, Some(layer), frozen) else {
                            continue;
                        };
                        match &be.kind {
                            EntityKind::Insert(inner) => {
                                let inner_clip = be.common.xclip.as_deref();
                                self.reference(inner, inner_clip, on, &m, depth + 1);
                            }
                            // A reference's attributes show its own values.
                            EntityKind::AttDef(a) if a.modes & ATTRIBUTE_CONSTANT == 0 => {}
                            kind => {
                                let Ok(placed) = place_kind(kind, &m) else {
                                    continue;
                                };
                                let shown = Entity::new(be.handle, be.common.clone(), placed);
                                let near =
                                    consider(&shown, self.top, self.ask, self.kinds, self.aperture)
                                        .and_then(|n| self.visible(n));
                                self.out.extend(near);
                            }
                        }
                    }
                }
                if cut {
                    self.regions.pop();
                }
            }
        }
    }
}
