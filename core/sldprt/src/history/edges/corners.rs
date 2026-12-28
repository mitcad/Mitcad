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
use crate::history::faces::{nearest_uv, project_on, surface_normal};
use mitcad_asm::brep::BSplineSurface;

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

/// Where a cylinder and a plane touch along a line: the plane through the
/// cylinder's axis and that line. None for surfaces of other kinds, or that
/// do not touch.
fn touching(a: &Surface, b: &Surface) -> Option<Surface> {
    let (cylinder, flat) = match (a, b) {
        (Surface::Cone { .. }, Surface::Plane { .. }) => (a, b),
        (Surface::Plane { .. }, Surface::Cone { .. }) => (b, a),
        _ => return None,
    };
    let (
        Surface::Cone {
            origin,
            axis,
            radius,
            half_angle,
            ..
        },
        Surface::Plane {
            origin: on, normal, ..
        },
    ) = (cylinder, flat)
    else {
        return None;
    };
    let (o, axis, n) = (v3(*origin), unit(v3(*axis))?, unit(v3(*normal))?);
    let off = dot(sub(o, v3(*on)), n).abs() - radius;
    (*half_angle == 0.0 && dot(axis, n).abs() < 1e-6 && off.abs() < 10.0 * TOL)
        .then(|| unit(cross(axis, n)).map(|across| plane_through(o, across)))
        .flatten()
}

/// Whether one feature named both faces.
pub(super) fn same_feature(ids: &[Vec<Vec<i64>>], a: usize, b: usize) -> bool {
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
/// the corner there. Round a blend that is not square to the face it runs
/// along (an upright edge between drafted walls, NIST's CTC 2) it is a
/// rolling ball's: it touches one face of another feature, and the blend it
/// runs round, of its own radius, along a curve that is no circle (as the
/// ball's own cross sections at the blends before and after it are;
/// mitcad#6526).
pub(super) fn round_own_blend(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    face: usize,
) -> Option<usize> {
    if let Surface::RollingBall { radius, .. } = surface_of(body, face)? {
        let mut own: Vec<usize> = neighbours(body, faces_of, face)
            .into_iter()
            .filter(|&(e, g)| {
                same_feature(ids, face, g)
                    && circle_of(body, e).is_none()
                    && cylinder_of(body, g).is_some_and(|(_, _, r)| (r - radius.abs()).abs() < TOL)
            })
            .map(|(_, g)| g)
            .collect();
        own.sort_unstable();
        own.dedup();
        let [round] = own[..] else {
            return None;
        };
        return (tangent_sides(body, faces_of, ids, face).len() == 1).then_some(round);
    }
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
/// has none, or a later feature cut the blend back; with `cut_back`, the
/// edge ran on there to the earlier planes round that feature's face.
#[allow(clippy::type_complexity)]
fn both_ends(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    sides: [usize; 2],
    place: impl Fn(V) -> f64,
    cut_back: bool,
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
    // Past a later feature's cut: only where the end has no face of its own
    // (a cut through the middle of the edge leaves both).
    let mut beyond = [Vec::new(), Vec::new()];
    for (e, end) in neighbours(body, faces_of, blend) {
        if sides.contains(&end) {
            continue;
        }
        let later = made_later(ids, end, blend);
        if later && !cut_back {
            return None;
        }
        let near = edge_middle(body, e)?;
        let t = place(near);
        let last = usize::from(t - lo > hi - t);
        if later {
            for (_, g) in neighbours(body, faces_of, end) {
                if g != blend
                    && !sides.contains(&g)
                    && !made_later(ids, g, blend)
                    && plane_of(body, g).is_some()
                {
                    beyond[last].push((g, near));
                }
            }
            continue;
        }
        for l in limits(body, faces_of, ids, blend, sides, end) {
            out[last].push((l, near));
        }
    }
    for (own, past) in out.iter_mut().zip(beyond) {
        if own.is_empty() {
            *own = past;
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

/// Where the straight edge along `line` of a blend a later feature's face
/// (`later`) cut back met the edge of another blend of its own feature that
/// the same face cut back: the corner, where the line crosses the planes that
/// blend runs along and this one (between `sides`) does not. None where
/// `later` reaches no such blend, or its planes give no one point. *(NIST's
/// FTC 7: a pad's upright edges stand on the plate's, both rounded by
/// Fillet1; Fillet2 rounds the seam between pad and plate and runs round the
/// two blends' joint, no flat face beside it there; mitcad#6526.)*
pub(super) fn past_later_blend(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    sides: [usize; 2],
    later: usize,
    line: (V, V),
) -> Option<V> {
    let met: Vec<(usize, V)> = neighbours(body, faces_of, later)
        .into_iter()
        .filter(|&(_, g)| {
            g != blend && same_feature(ids, blend, g) && cylinder_of(body, g).is_some()
        })
        .flat_map(|(_, g)| tangent_sides(body, faces_of, ids, g))
        .filter(|g| !sides.contains(g) && !made_later(ids, *g, blend))
        .map(|g| (g, line.0))
        .collect();
    agreed(&met, |g, _| through(line, plane_of(body, g)?))
}

/// How far (mm) the border of a rounding's surface may lie off the line of
/// an edge that ran into the rounding.
const BORDER: f64 = 2e-3;

/// Where the straight edge along `line` ran into a rounding made before, of
/// a radius that runs along its own edge (`b`, a B-spline surface; NIST's
/// FTC 7's VarFillet1 and VarFillet3, mitcad#6526): where a border of the
/// surface crosses the line, the one along which the rounding touches the
/// edge's side. The surface reaches on past the face the blend left of it.
/// A border that sets off along the line (the rounding's own end) does not
/// tell where; of two that cross it the nearest to `t_near` along it. None
/// where no border meets the line.
fn line_on_border(line: (V, V), b: &BSplineSurface, t_near: f64) -> Option<V> {
    if !b.is_valid() {
        return None;
    }
    let ((u0, u1), (v0, v1)) = (b.u_range(), b.v_range());
    let on = |side: usize, s: f64| match side {
        0 => b.eval(u0, v0 + (v1 - v0) * s),
        1 => b.eval(u1, v0 + (v1 - v0) * s),
        2 => b.eval(u0 + (u1 - u0) * s, v0),
        _ => b.eval(u0 + (u1 - u0) * s, v1),
    };
    let t_of = |p: V| dot(sub(p, line.0), line.1);
    let off = |p: V| length(sub(p, along(line.0, line.1, t_of(p))));
    let mut best: Option<f64> = None;
    for side in 0..4 {
        let nearest = (0..=STEPS)
            .map(|k| (off(on(side, k as f64 / STEPS as f64)), k))
            .filter(|(d, _)| d.is_finite())
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, k)) = nearest else {
            continue;
        };
        let from = k.saturating_sub(1) as f64 / STEPS as f64;
        let to = (k + 1).min(STEPS) as f64 / STEPS as f64;
        let Some(way) = unit(sub(on(side, to), on(side, from))) else {
            continue;
        };
        if length(cross(way, line.1)) < 0.1 {
            continue;
        }
        // The nearest point between the two steps round it, by thirds.
        let (mut lo, mut hi) = (from, to);
        for _ in 0..60 {
            let third = (hi - lo) / 3.0;
            if off(on(side, lo + third)) <= off(on(side, hi - third)) {
                hi -= third;
            } else {
                lo += third;
            }
        }
        let p = on(side, (lo + hi) / 2.0);
        let t = t_of(p);
        if off(p) <= BORDER && best.is_none_or(|b| (t - t_near).abs() < (b - t_near).abs()) {
            best = Some(t);
        }
    }
    best.map(|t| along(line.0, line.1, t))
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
/// of a chain rounded, from corner to corner; an end a later feature cut
/// back ran on to the earlier plane beyond it (an upright edge rounded with
/// the loop round its top, its foot rounded by a later fillet: NIST's FTC
/// 8's Fillet7, mitcad#6526).
pub(super) fn straight(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    sides: [usize; 2],
    line: (V, V),
) -> Option<(V, V)> {
    let place = |p: V| dot(sub(p, line.0), line.1);
    let ends = both_ends(body, faces_of, ids, blend, sides, place, true)?;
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
    // (A blend of an obtuse corner lies close to its edge, its end as far
    // from the corner as in any other: NIST's CTC 2, mitcad#6526.)
    let radius = cylinder_of(body, blend).map_or(0.0, |(_, _, r)| r);
    let at = |face: usize, near: V| {
        let t = place(near);
        let guess = along(line.0, line.1, t);
        let reach = 20.0 * length(sub(near, guess)).max(radius);
        let p = match (cylinder_of(body, face), surface_of(body, face)?) {
            (Some(c), _) => line_on_cylinder(line, c, t)?,
            (None, Surface::BSpline(rounding)) => line_on_border(line, rounding, t)?,
            (None, surface) => ending([&a, &b], &gap(surface)?, guess, reach)?,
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
    let ends = both_ends(body, faces_of, ids, blend, sides, place, false)?;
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
/// of a small radius). Where the face that ended it touches one of the sides
/// (the seam at the foot of an edge rounded before: that rounding touches the
/// wall the seam runs along), the edge ends where the line they touch along
/// meets the other side (mitcad#6526: NIST's FTC 7's Fillet2, whose pieces of
/// 0.10 mm came out 0.15 mm long).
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
    let ends = both_ends(body, faces_of, ids, blend, sides, place, false)?;
    let at = |face: usize, near: V| {
        let limit = surface_of(body, face)?;
        let line = sides
            .iter()
            .find_map(|&s| touching(surface_of(body, s)?, limit));
        let limit = gap(line.as_ref().unwrap_or(limit))?;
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

/// The closed edge a rolling-ball blend rounded where it runs all the way
/// round between two faces of other features (a drafted boss's foot, an
/// ellipse's: NIST's CTC 2, mitcad#6526): the curve the two faces' own
/// surfaces meet in, by points round it ([`Along::round`]), each in the
/// plane across the ball's centre line there. None where the blend has an
/// end, or the surfaces are not of the kinds read here.
pub(super) fn closed(
    body: &Body,
    faces_of: &[Vec<usize>],
    ids: &[Vec<Vec<i64>>],
    blend: usize,
    (spine, [from, to]): (&Curve, [f64; 2]),
    radius: f64,
) -> Option<BlendEdge> {
    let &[(e1, s1), (e2, s2)] = &neighbours(body, faces_of, blend)[..] else {
        return None;
    };
    if s1 == s2 || same_feature(ids, blend, s1) || same_feature(ids, blend, s2) {
        return None;
    }
    let radius = radius.abs();
    let centre = |k: usize| v3(spine.eval(from + (to - from) * (k % ROUND) as f64 / ROUND as f64));
    let last = v3(spine.eval(to));
    if to.partial_cmp(&from) != Some(std::cmp::Ordering::Greater)
        || length(sub(last, centre(0))).partial_cmp(&CENTRE_LINE) != Some(std::cmp::Ordering::Less)
    {
        return None;
    }
    // Where the ball touches each face: the nearest point of the blend's
    // closed edge on it.
    let contact = |edge: usize| -> Option<Vec<V>> {
        let e = body.edges.get(edge)?;
        let curve = body.curves.get(e.curve)?;
        let at = |k: usize| v3(curve.eval(e.t[0] + (e.t[1] - e.t[0]) * k as f64 / STEPS as f64));
        let points: Vec<V> = (0..=STEPS).map(at).collect();
        (points.iter().flatten().all(|x| x.is_finite())
            && length(sub(points[0], points[STEPS])) < CENTRE_LINE)
            .then_some(points)
    };
    let touched = [contact(e1)?, contact(e2)?];
    let nearest = |points: &[V], p: V| {
        points
            .iter()
            .copied()
            .min_by(|a, b| length(sub(*a, p)).total_cmp(&length(sub(*b, p))))
    };
    let (one, two) = (surface_of(body, s1)?, surface_of(body, s2)?);
    // The parameters on a B-spline side found for the point before.
    let mut uv: Option<(f64, f64)> = None;
    let mut points: Round = [[0.0; 3]; ROUND];
    for (k, point) in points.iter_mut().enumerate() {
        let c = centre(k);
        let way = unit(sub(centre(k + 1), centre(k + ROUND - 1)))?;
        let (a1, a2) = (
            unit(sub(nearest(&touched[0], c)?, c))?,
            unit(sub(nearest(&touched[1], c)?, c))?,
        );
        let denominator = 1.0 + dot(a1, a2);
        if denominator.is_nan() || denominator < 1e-3 {
            return None;
        }
        let guess = along(c, [0, 1, 2].map(|i| (a1[i] + a2[i]) / denominator), radius);
        // (Through the ball's centre: the points it touches are the nearest of
        // a polyline's, a little before or past the plane, and points set
        // through them would not lie evenly round the edge.)
        let across = plane_through(c, way);
        let reach = 20.0 * radius;
        *point = match (one, two) {
            (Surface::BSpline(b), other) | (other, Surface::BSpline(b)) => {
                let (p, at) = on_spline(b, &gap(other)?, &gap(&across)?, uv, guess)?;
                uv = Some(at);
                (length(sub(p, guess)) <= reach).then_some(p)?
            }
            _ => meeting([&gap(one)?, &gap(two)?, &gap(&across)?], guess, reach)?,
        };
    }
    let m = |p: V| p.map(|x| x / 1000.0);
    let points = points.map(m);
    let (_, around) = round_curve(&points)?;
    Some(BlendEdge {
        size: radius / 1000.0,
        size2: radius / 1000.0,
        start: points[0],
        end: points[0],
        axis: None,
        arc: None,
        features: [None; 4],
        step: None,
        size_on_left: false,
        foot: None,
        along: Some(Along {
            mid: points[ROUND / 2],
            length: around,
            round: Some(points),
        }),
    })
}

/// The point of a B-spline surface that lies on two others (`gaps`), by
/// Newton's method on its parameters from `start` (else, or where that leads
/// nowhere, from its point nearest to `guess`), with those parameters.
fn on_spline(
    b: &BSplineSurface,
    first: &Gap,
    second: &Gap,
    start: Option<(f64, f64)>,
    guess: V,
) -> Option<(V, (f64, f64))> {
    let ((u0, u1), (v0, v1)) = (b.u_range(), b.v_range());
    let (hu, hv) = (1e-6 * (u1 - u0), 1e-6 * (v1 - v0));
    let off = |u: f64, v: f64| -> Option<[f64; 2]> {
        let p = b.eval(u, v);
        Some([first(p)?.0, second(p)?.0])
    };
    // Past an end: round where the surface closes there, else at the end.
    let within = |t: f64, lo: f64, hi: f64, closed: bool| {
        if closed {
            lo + (t - lo).rem_euclid(hi - lo)
        } else {
            t.clamp(lo, hi)
        }
    };
    let meets = |p: V, q: V| length(sub(p, q)) < TOL;
    let closed_u = meets(b.eval(u0, v0), b.eval(u1, v0)) && meets(b.eval(u0, v1), b.eval(u1, v1));
    let closed_v = meets(b.eval(u0, v0), b.eval(u0, v1)) && meets(b.eval(u1, v0), b.eval(u1, v1));
    let solve = |(mut u, mut v): (f64, f64)| -> Option<(V, (f64, f64))> {
        for _ in 0..40 {
            let f = off(u, v)?;
            if f[0].abs().max(f[1].abs()) < 1e-7 {
                return Some((b.eval(u, v), (u, v)));
            }
            // (Differences taken inwards at the range's end.)
            let du = if u + hu > u1 { -hu } else { hu };
            let dv = if v + hv > v1 { -hv } else { hv };
            let (fu, fv) = (off(u + du, v)?, off(u, v + dv)?);
            let (a, c) = ((fu[0] - f[0]) / du, (fu[1] - f[1]) / du);
            let (d, e) = ((fv[0] - f[0]) / dv, (fv[1] - f[1]) / dv);
            let determinant = a * e - d * c;
            if determinant.is_nan() || determinant.abs() < 1e-12 * (a.hypot(c) * d.hypot(e)) {
                return None;
            }
            u -= (f[0] * e - d * f[1]) / determinant;
            v -= (a * f[1] - f[0] * c) / determinant;
            if !(u.is_finite() && v.is_finite()) {
                return None;
            }
            (u, v) = (within(u, u0, u1, closed_u), within(v, v0, v1, closed_v));
        }
        None
    };
    start
        .and_then(solve)
        .or_else(|| nearest_uv(b, guess).and_then(solve))
}

#[cfg(test)]
mod tests;
