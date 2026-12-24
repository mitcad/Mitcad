// SPDX-License-Identifier: MIT
//! Where the edge of a blend of a chain ends (mitcad#2930): at the corner
//! the edge met the chain's other edges in before they were rounded.
//!
//! The stored blend face ends on the chain's next blend, not on the face
//! that ended the edge. That face is the next blend's other side: the face
//! the next blend is tangent to that is no side of this one (over a ball in
//! a corner of three rounded edges, the side of the blends round the ball;
//! over a blend that runs round another blend of the feature, a side of
//! that one, [`round_own_blend`]).
//! The corner is where this blend's two sides and that face meet. The
//! blends of one feature are told by the stored faces' ids, so nothing is
//! found here in a body that does not name its faces.
//!
//! Lengths are in mm here, except the [`BlendEdge`]s taken and given.

use super::*;
use crate::history::faces::{project_on, surface_normal};

/// A surface as a point's signed distance from it and the unit normal
/// there.
type Gap<'a> = Box<dyn Fn(V) -> Option<(f64, V)> + 'a>;

/// How far (the sine of the angle) two faces' normals at their shared edge
/// may differ for the faces to be tangent there.
const TANGENT: f64 = 5e-3;

/// How far (mm) a rolling ball's centre may lie off its true place: the
/// file keeps the centre line by a few points, microns off between them,
/// which turns a small ball's normal by more than [`TANGENT`] (NIST's
/// FTC 10: a ball of 1 mm by up to 0.008).
const CENTRE_LINE: f64 = 0.01;

/// The least volume three unit normals span where their surfaces cross in
/// a point that can be computed.
const CROSSING: f64 = 1e-3;

/// How many steps a curved edge is followed in from corner to corner.
const STEPS: usize = 256;

fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}

fn along(p: V, d: V, t: f64) -> V {
    [0, 1, 2].map(|i| p[i] + t * d[i])
}

fn surface_of(body: &Body, face: usize) -> Option<&Surface> {
    body.surfaces.get(body.faces.get(face)?.surface)
}

/// A plane, cylinder, cone, sphere or torus as a [`Gap`].
fn gap(surface: &Surface) -> Option<Gap<'_>> {
    match surface {
        Surface::Plane { .. }
        | Surface::Cone { .. }
        | Surface::Sphere { .. }
        | Surface::Torus { .. } => Some(Box::new(move |p: V| {
            let n = surface_normal(surface, p)?;
            Some((dot(sub(p, project_on(surface, p)?), n), n))
        })),
        _ => None,
    }
}

fn plane_through(origin: V, normal: V) -> Surface {
    Surface::Plane {
        origin,
        normal,
        u_dir: [1.0, 0.0, 0.0],
    }
}

/// The point where three surfaces meet, found from `guess` by Newton's
/// method; None where they do not cross in a point within `reach` of it.
fn meeting(gaps: [&Gap; 3], guess: V, reach: f64) -> Option<V> {
    let mut p = guess;
    for _ in 0..50 {
        let ((da, a), (db, b), (dc, c)) = (gaps[0](p)?, gaps[1](p)?, gaps[2](p)?);
        let (bc, ca, ab) = (cross(b, c), cross(c, a), cross(a, b));
        let volume = dot(a, bc);
        if volume.abs() < CROSSING {
            return None;
        }
        let step = [0, 1, 2].map(|i| (da * bc[i] + db * ca[i] + dc * ab[i]) / volume);
        p = sub(p, step);
        let off = length(sub(p, guess));
        if off.is_nan() || off > reach {
            return None;
        }
        if length(step) < 1e-9 {
            return Some(p);
        }
    }
    None
}

/// Where the curve two surfaces meet in ends at a third: `guess` itself
/// where it lies on the third already (a chain running on tangent to it),
/// else where the three meet.
fn ending(sides: [&Gap; 2], limit: &Gap, guess: V, reach: f64) -> Option<V> {
    let on = |g: &Gap| g(guess).is_some_and(|(d, _)| d.abs() < 10.0 * TOL);
    if on(sides[0]) && on(sides[1]) && on(limit) {
        return Some(guess);
    }
    meeting([sides[0], sides[1], limit], guess, reach)
}

/// Whether one feature named both faces.
fn same_feature(ids: &[Vec<Vec<i64>>], a: usize, b: usize) -> bool {
    let of = |f: usize| {
        ids.get(f)
            .into_iter()
            .flatten()
            .filter_map(|n| n.get(1).copied())
    };
    of(a).any(|x| of(b).any(|y| x == y))
}

/// Whether features before every one that named face `blend` made face
/// `other` (each of `other`'s names before all of `blend`'s; no names, no):
/// the face stood when the blend was made.
fn made_earlier(ids: &[Vec<Vec<i64>>], other: usize, blend: usize) -> bool {
    made_later(ids, blend, other)
}

/// The point of an edge half way through its parameters.
fn edge_middle(body: &Body, edge: usize) -> Option<V> {
    let e = body.edges.get(edge)?;
    let p = v3(body.curves.get(e.curve)?.eval((e.t[0] + e.t[1]) / 2.0));
    p.iter().all(|x| x.is_finite()).then_some(p)
}

/// The point of a rolling ball's centre line nearest to `p`.
fn ball_centre(spine: &Curve, [a, b]: [f64; 2], p: V) -> Option<V> {
    let at = |k: usize| v3(spine.eval(a + (b - a) * k as f64 / STEPS as f64));
    let mut best: Option<(f64, V)> = None;
    let mut from = at(0);
    for k in 1..=STEPS {
        let to = at(k);
        let d = sub(to, from);
        let len2 = dot(d, d);
        let t = if len2 > 0.0 {
            (dot(sub(p, from), d) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = along(from, d, t);
        let off = length(sub(p, q));
        if off.is_finite() && best.is_none_or(|(b, _)| off < b) {
            best = Some((off, q));
        }
        from = to;
    }
    best.map(|(_, q)| q)
}

/// A face's normal at a point on it, either way.
fn normal_at(body: &Body, face: usize, p: V) -> Option<V> {
    match surface_of(body, face)? {
        Surface::RollingBall { spine, needed, .. } => unit(sub(p, ball_centre(spine, *needed, p)?)),
        surface => surface_normal(surface, p),
    }
}

/// The faces a blend face is tangent to across its edges and no feature of
/// its own made: the sides it runs between.
fn tangent_sides(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    face: usize,
) -> Vec<usize> {
    let tangent = match surface_of(body, face) {
        Some(Surface::RollingBall { radius, .. }) => (CENTRE_LINE / radius).clamp(TANGENT, 0.1),
        _ => TANGENT,
    };
    let mut out: Vec<usize> = neighbours(body, faces_of, face)
        .into_iter()
        .filter(|&(e, g)| {
            !same_feature(ids, face, g)
                && edge_middle(body, e).is_some_and(|p| {
                    matches!(
                        (normal_at(body, face, p), normal_at(body, g, p)),
                        (Some(m), Some(n)) if length(cross(m, n)) < tangent
                    )
                })
        })
        .map(|(_, g)| g)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The blend a toroidal blend of the same feature runs round: a cylinder
/// about the torus's axis of the blends' one radius. A fillet of upright
/// edges and of the loop round their ends (NIST's FTC 10's Fillet1) rounds
/// the uprights and runs the loop's blend round them where the uprights fill
/// a corner: that piece rounded no edge of the body before, whose loop had
/// the corner there.
pub(super) fn round_own_blend(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    face: usize,
) -> Option<usize> {
    let Surface::Torus {
        center,
        axis,
        minor,
        ..
    } = surface_of(body, face)?
    else {
        return None;
    };
    let (centre, axis) = (v3(*center), unit(v3(*axis))?);
    let about = |p: V, d: V| dot(d, axis).abs() > 1.0 - 1e-9 && off_axis(p, centre, axis) < TOL;
    neighbours(body, faces_of, face)
        .into_iter()
        .filter(|&(_, g)| same_feature(ids, face, g))
        .find_map(|(e, g)| {
            let (origin, along, radius) = cylinder_of(body, g)?;
            let (c, n, _) = circle_of(body, e)?;
            (about(origin, along) && about(c, n) && (radius - minor).abs() < TOL).then_some(g)
        })
}

/// The faces that ended the edge of `blend` (between `sides`) at the face
/// `end` its blend face ends on: `end` itself, or beyond a blend of the
/// same feature that blend's other sides (one that runs round another blend
/// of the feature, [`round_own_blend`], that other blend's).
fn limits(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    sides: [usize; 2],
    end: usize,
) -> Vec<usize> {
    if !same_feature(ids, blend, end) {
        return vec![end];
    }
    let mut out = match surface_of(body, end) {
        // The ball in a corner of three rounded edges.
        Some(Surface::Sphere { center, radius, .. }) => {
            let c = v3(*center);
            let touches = |g: usize| {
                surface_of(body, g)
                    .and_then(gap)
                    .and_then(|g| g(c))
                    .is_some_and(|(d, _)| (d.abs() - radius).abs() < 10.0 * TOL)
            };
            let mut out: Vec<usize> = neighbours(body, faces_of, end)
                .into_iter()
                .filter(|&(_, g)| g != blend && same_feature(ids, blend, g))
                .flat_map(|(_, g)| tangent_sides(body, faces_of, ids, g))
                .filter(|&g| touches(g))
                .collect();
            out.sort_unstable();
            out.dedup();
            out
        }
        _ => {
            let round = round_own_blend(body, faces_of, ids, end).filter(|&g| g != blend);
            tangent_sides(body, faces_of, ids, round.unwrap_or(end))
        }
    };
    out.retain(|g| *g != blend && !sides.contains(g));
    out
}

/// The faces that ended a blend's edge at its first and last end
/// ([`limits`]), each with a point of the blend face's own end there:
/// `place` tells how far along the edge a point lies. None where one end
/// has none, or a later feature cut the blend back.
#[allow(clippy::type_complexity)]
fn both_ends(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    sides: [usize; 2],
    place: impl Fn(V) -> f64,
) -> Option<[Vec<(usize, V)>; 2]> {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in body.faces.get(blend)?.loops.iter().flatten() {
        for &v in &body.edges.get(c.edge)?.vertices {
            let t = place(v3(body.vertices.get(v)?.point));
            (lo, hi) = (lo.min(t), hi.max(t));
        }
    }
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let mut out = [Vec::new(), Vec::new()];
    for (e, end) in neighbours(body, faces_of, blend) {
        if sides.contains(&end) {
            continue;
        }
        if made_later(ids, end, blend) {
            return None;
        }
        let near = edge_middle(body, e)?;
        let t = place(near);
        let last = usize::from(t - lo > hi - t);
        for l in limits(body, faces_of, ids, blend, sides, end) {
            out[last].push((l, near));
        }
    }
    out.iter().all(|x| !x.is_empty()).then_some(out)
}

/// The one point the faces that ended an edge's end give (`at` where one of
/// them does; one that does not cross the edge there gives none): None
/// where two give different points.
fn agreed(limits: &[(usize, V)], at: impl Fn(usize, V) -> Option<V>) -> Option<V> {
    let mut found: Option<V> = None;
    for &(face, near) in limits {
        let Some(p) = at(face, near) else {
            continue;
        };
        match found {
            Some(q) if length(sub(p, q)) > 10.0 * TOL => return None,
            Some(_) => {}
            None => found = Some(p),
        }
    }
    found
}

/// Where a line meets a cylinder nearest `t_near` along it; a line tangent
/// to it (within the tolerance), where it touches it.
fn line_on_cylinder(line: (V, V), (o, a, r): (V, V, f64), t_near: f64) -> Option<V> {
    let flat = |v: V| along(v, a, -dot(v, a));
    let (p, d) = (flat(sub(line.0, o)), flat(line.1));
    let dd = dot(d, d);
    if dd < 1e-18 {
        return None;
    }
    let t = -dot(p, d) / dd;
    if (length(along(p, d, t)) - r).abs() < TOL {
        return Some(along(line.0, line.1, t));
    }
    line_cylinder(line, o, a, r, t_near)
}

/// Where the edge along `line` ends on the face `end` when that is a
/// cylinder that stood before the blend was made (a rounded corner of the
/// sketch, a fillet made earlier): on the cylinder, not at the corner its
/// own sides met in.
pub(super) fn on_earlier_cylinder(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    end: usize,
    line: (V, V),
) -> Option<V> {
    if !made_earlier(ids, end, blend) {
        return None;
    }
    let cylinder = cylinder_of(body, end)?;
    let near = blend_end_near(body, faces_of, blend, end)?;
    line_on_cylinder(line, cylinder, dot(sub(near, line.0), line.1))
}

/// The straight edge along `line` (a point and its unit direction) a blend
/// of a chain rounded, from corner to corner.
pub(super) fn straight(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    sides: [usize; 2],
    line: (V, V),
) -> Option<(V, V)> {
    let place = |p: V| dot(sub(p, line.0), line.1);
    let ends = both_ends(body, faces_of, ids, blend, sides, place)?;
    let across = if line.1[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = unit(cross(line.1, across))?;
    let planes = [
        plane_through(line.0, u),
        plane_through(line.0, cross(line.1, u)),
    ];
    let (a, b) = (gap(&planes[0])?, gap(&planes[1])?);
    let at = |face: usize, near: V| {
        let t = place(near);
        let guess = along(line.0, line.1, t);
        let reach = 20.0 * length(sub(near, guess));
        let p = match cylinder_of(body, face) {
            Some(c) => line_on_cylinder(line, c, t)?,
            None => ending([&a, &b], &gap(surface_of(body, face)?)?, guess, reach)?,
        };
        (length(sub(p, guess)) <= reach).then_some(p)
    };
    let (start, end) = (agreed(&ends[0], at)?, agreed(&ends[1], at)?);
    (place(end) - place(start) > 1e-6).then_some((start, end))
}

/// The circular edge (`edge`, as read from the blend face's own circles) of
/// a toroidal blend in a chain, from corner to corner: the face's circles
/// end where the next blends begin, the edge ran on to their other sides.
pub(super) fn circular(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    edge: &BlendEdge,
) -> Option<BlendEdge> {
    let arc = edge.arc?;
    let (centre, radius, axis) = (
        arc.centre.map(|x| x * 1000.0),
        arc.radius * 1000.0,
        unit(arc.normal)?,
    );
    let round = neighbours(body, faces_of, blend);
    if !round.iter().any(|&(_, g)| same_feature(ids, blend, g)) {
        return None;
    }
    let sides: [usize; 2] = tangent_sides(body, faces_of, ids, blend).try_into().ok()?;
    // Angles from the middle of the blend's longest circle on a side.
    let (_, middle) = round
        .iter()
        .filter(|(_, g)| sides.contains(g))
        .filter_map(|&(e, _)| {
            let (c, n, _) = circle_of(body, e)?;
            let own = dot(n, axis).abs() > 1.0 - 1e-9 && off_axis(c, centre, axis) < TOL;
            let t = body.edges.get(e)?.t;
            Some(((t[1] - t[0]).abs(), edge_middle(body, e).filter(|_| own)?))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|(sweep, _)| *sweep < std::f64::consts::TAU - 1e-6)?;
    let w = sub(middle, centre);
    let x = unit(along(w, axis, -dot(w, axis)))?;
    let y = cross(axis, x);
    let place = |p: V| dot(sub(p, centre), y).atan2(dot(sub(p, centre), x));
    let point = |t: f64| [0, 1, 2].map(|i| centre[i] + radius * (t.cos() * x[i] + t.sin() * y[i]));
    let ends = both_ends(body, faces_of, ids, blend, sides, place)?;
    let own = [
        plane_through(centre, axis),
        Surface::Cone {
            origin: centre,
            axis,
            ref_dir: x,
            radius,
            half_angle: 0.0,
        },
    ];
    let (a, b) = (gap(&own[0])?, gap(&own[1])?);
    let at = |face: usize, near: V| {
        let limit = gap(surface_of(body, face)?)?;
        let reach = 20_000.0 * edge.size;
        ending([&a, &b], &limit, point(place(near)), reach)
    };
    let (start, end) = (agreed(&ends[0], at)?, agreed(&ends[1], at)?);
    let (t0, t1) = (place(start), place(end));
    if t1 - t0 < 1e-9 {
        return None;
    }
    let mid = (t0 + t1) / 2.0;
    let m = |p: V| p.map(|x| x / 1000.0);
    Some(BlendEdge {
        start: m(start),
        end: m(end),
        arc: Some(Arc {
            normal: axis,
            mid: m(point(mid)),
            length: arc.radius * (t1 - t0),
            direction: [0, 1, 2].map(|i| mid.cos() * y[i] - mid.sin() * x[i]),
            ..arc
        }),
        ..*edge
    })
}

/// The curved edge a rolling-ball blend rounded, from corner to corner: the
/// curve its two sides' own surfaces meet in (`edge`, read from where the
/// ball touches them, is within hundredths of a millimetre of it on sides
/// of a small radius).
pub(super) fn curved(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    edge: &BlendEdge,
) -> Option<BlendEdge> {
    let sides: [usize; 2] = tangent_sides(body, faces_of, ids, blend).try_into().ok()?;
    let a = gap(surface_of(body, sides[0])?)?;
    let b = gap(surface_of(body, sides[1])?)?;
    let from = edge.start.map(|x| x * 1000.0);
    let chord = unit(sub(edge.end.map(|x| x * 1000.0), from))?;
    let place = |p: V| dot(sub(p, from), chord);
    let ends = both_ends(body, faces_of, ids, blend, sides, place)?;
    let at = |face: usize, near: V| {
        let limit = gap(surface_of(body, face)?)?;
        ending([&a, &b], &limit, near, 20_000.0 * edge.size)
    };
    let (start, end) = (agreed(&ends[0], at)?, agreed(&ends[1], at)?);
    // Along the curve in steps, each put back on both surfaces.
    let step = length(sub(end, start)) / STEPS as f64;
    if step.is_nan() || step < 1e-6 {
        return None;
    }
    let mut points = vec![start];
    // Off towards the blend's own middle: the sides may meet in a closed
    // curve (two crossing cylinders), which leaves the corner square to the
    // way to its other end, so that does not tell which way round.
    let middle = edge.along?.mid.map(|x| x * 1000.0);
    let (mut p, mut way) = (start, unit(sub(middle, start))?);
    while length(sub(end, p)) > 1.5 * step {
        if points.len() > 16 * STEPS {
            return None;
        }
        let mut d = unit(cross(a(p)?.1, b(p)?.1))?;
        if dot(d, way) < 0.0 {
            d = d.map(|x| -x);
        }
        let guess = along(p, d, step);
        let across = plane_through(guess, d);
        p = meeting([&a, &b, &gap(&across)?], guess, step)?;
        way = d;
        points.push(p);
    }
    points.push(end);
    let m = |p: V| p.map(|x| x / 1000.0);
    Some(BlendEdge {
        start: m(start),
        end: m(end),
        along: Some(middle_along(
            &points.into_iter().map(m).collect::<Vec<V>>(),
        )?),
        ..*edge
    })
}

#[cfg(test)]
mod tests;
