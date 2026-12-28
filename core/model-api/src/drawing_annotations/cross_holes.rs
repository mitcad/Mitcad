// SPDX-License-Identifier: MIT
//! Round faces whose ends are no circles, and where a section's plane cuts
//! a round face along its axis (mitcad#4047): a cross hole of a turned part
//! in a section and its detail view.
//!
//! - A round face seen from the side reaches along its axis between its
//!   bounding edges. Where they are circles on its axis that is as before
//!   (mitcad#717); a cross hole meeting the part's round outside or a bore
//!   ends in curves that are no circles, and then the points along every
//!   edge bounding it give its reach along its axis and round it
//!   ([`curved_ends`], the points sampled once with the body's geometry,
//!   [`round_end_points`]). So the face is offered as a hole with circular
//!   ends is: for a Diameter, a Center Mark's side view, a Centerline, and
//!   by the view's automatic centre lines.
//! - A section's plane along a round face's axis cuts it along two straight
//!   lines, the edges of the cut faces at the hole. Each is the face's cut
//!   line, in pieces where a gap breaks it, as a planar face's is
//!   (mitcad#1361): `{"body", "face", "on_cut": [t, angle]}`, the piece's
//!   middle in the face's own coordinates (mm along its axis from its axis
//!   point and the angle round its axis, radians, from the first of
//!   `face_axes(axis)` towards the second), found again on every draw as
//!   the piece that point lies on ([`round_cut_lines`], [`round_cut_point`]).
//!   A dimension on one of them, or on both, is the face's diameter.

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::transform::Transform;
use mitcad_model_drawing::annotate::{
    self, AnnotationType, BodyGeometry, RoundFace, Seen, ViewPick,
};
use mitcad_model_drawing::{CutFace, P2};

use super::{
    ANOTHER_LEG, CUT_JOIN, CutAt, CutLine, DrawingAnnotationsLocal, DrawingAnnotationsOps, Found,
    OnLeg, PLANE_TOLERANCE, ViewAt, body_point, side, sub3,
};

/// How far apart the points sampled along a curved end may lie from it,
/// mm: the import's geometric tolerance (mitcad#224).
const END_DEFLECTION: f64 = 0.01;
/// How far the sampled points' direction may turn from one to the next,
/// radians.
const END_ANGLE: f64 = 0.1;

/// Why a dimension on a round face's cut line has no diameter to show: the
/// face is not seen from the side as a whole.
pub(super) const NOT_SEEN_FROM_THE_SIDE: &str = "the round face the section cuts is not seen \
     from the side: the section's plane leaves too little of it behind to show its diameter; \
     dimension it in a view that sees it whole";

/// Whether an edge bounds a round face (its own edges, mitcad#717: not
/// another face's on the same axis).
fn bounds(face: &RoundFace, edge: &EdgeName) -> bool {
    edge.faces()
        .iter()
        .any(|f| *f == face.face || face.names.contains(f))
}

/// Whether an edge is a seam of a round face: between the face and itself,
/// where it closes all the way round its axis.
fn seam_of(face: &RoundFace, edge: &EdgeName) -> bool {
    let [a, b] = edge.faces();
    a == b && bounds(face, edge)
}

/// For each round face bounded by a curve that is no line and no circle,
/// the points along those curves as the kernel samples them, in the body's
/// coordinates (kept with the body's geometry, [`BodyGeometry::round_ends`]).
/// A face whose curves the kernel does not sample keeps their ends.
pub(super) fn round_end_points<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    geometry: &BodyGeometry,
) -> Vec<(FaceName, Vec<Vec3>)> {
    let mut out = Vec::new();
    for face in &geometry.cylinders {
        let curved: Vec<EdgeName> = geometry
            .edges
            .iter()
            .filter(|(name, curve)| {
                matches!(curve, CurveGeometry::Other { .. }) && bounds(face, name)
            })
            .map(|(name, _)| name.clone())
            .collect();
        if curved.is_empty() {
            continue;
        }
        let points: Vec<Vec3> = kernel
            .edge_polylines(shape, &curved, &[], END_DEFLECTION, END_ANGLE)
            .map(|lines| lines.into_iter().flatten().collect())
            .unwrap_or_default();
        out.push((face.face.clone(), points));
    }
    out
}

/// The points along the edges bounding a round face when one of them is a
/// curve that is no line and no circle (a cross hole meeting a round
/// outside or a bore), in its body's coordinates: lines' ends, circles'
/// points along them, the curves' ends and their sampled points; and
/// whether a seam closes the face all the way round. None when every edge
/// bounding it is a line or a circle: then its circles give its reach as
/// before.
pub(super) fn curved_ends(geometry: &BodyGeometry, face: &RoundFace) -> Option<(Vec<Vec3>, bool)> {
    let mut points: Vec<Vec3> = Vec::new();
    let mut curved = false;
    let mut seam = false;
    for (name, curve) in &geometry.edges {
        if !bounds(face, name) {
            continue;
        }
        seam |= seam_of(face, name);
        match curve {
            CurveGeometry::Line { start, end } => points.extend([*start, *end]),
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => points.extend(annotate::arc_points3(
                *center, *normal, *radius, *start, *end,
            )),
            CurveGeometry::Other { start, end, .. } => {
                curved = true;
                points.extend([*start, *end]);
            }
        }
    }
    if !curved {
        return None;
    }
    if let Some((_, sampled)) = geometry
        .round_ends
        .iter()
        .find(|(f, _)| *f == face.face || face.names.contains(f))
    {
        points.extend(sampled.iter().copied());
    }
    Some((points, seam))
}

/// How far a round face reaches along its axis (from its axis point) by
/// points along its bounding edges, the lowest and the highest; none
/// without points.
pub(super) fn reach_along(face: &RoundFace, points: &[Vec3]) -> Option<(f64, f64)> {
    points
        .iter()
        .map(|p| mitcad_vec3::dot(sub3(*p, face.origin), face.axis))
        .fold(None, |out, t| match out {
            None => Some((t, t)),
            Some((lo, hi)) => Some((f64::min(lo, t), f64::max(hi, t))),
        })
}

/// How far a round face turns round its axis by points along its bounding
/// edges: all the way (2 pi) with a seam, else all but the widest gap
/// between the points' angles.
pub(super) fn turn_round(face: &RoundFace, points: &[Vec3], seam: bool) -> f64 {
    use std::f64::consts::TAU;
    if seam {
        return TAU;
    }
    let (x, y) = annotate::face_axes(face.axis);
    let mut angles: Vec<f64> = points
        .iter()
        .filter_map(|p| {
            let d = sub3(*p, face.origin);
            let (u, v) = (mitcad_vec3::dot(d, x), mitcad_vec3::dot(d, y));
            (u.hypot(v) > 1e-9).then(|| v.atan2(u))
        })
        .collect();
    if angles.len() < 2 {
        return 0.0;
    }
    angles.sort_by(f64::total_cmp);
    let first = angles[0];
    let last = angles[angles.len() - 1];
    let gap = angles
        .windows(2)
        .map(|w| w[1] - w[0])
        .fold(first + TAU - last, f64::max);
    (TAU - gap).max(0.0)
}

/// Where a section's plane cuts a round face along its axis, as the view
/// draws it: on each side of the axis the edges of the cut faces that lie
/// on the face, along its axis, joined end to end into pieces as a planar
/// face's cut line is ([`CutLine`]). `cuts`: the cut faces of the face's
/// own body as the view shows them. Empty off a section, for a face whose
/// axis crosses the plane, and for one the plane does not cut. Of a
/// section of more than one leg, by each plane that cuts the face where the
/// view draws it (mitcad#6999).
pub(super) fn round_cut_lines(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    face: &RoundFace,
    placing: &OnLeg<'_>,
) -> Vec<CutLine> {
    placing
        .cuts(view)
        .iter()
        .flat_map(|at| lines_of(view, cuts, face, &placing.transform, at))
        .collect()
}

/// [`round_cut_lines`] of the plane `at`.
fn lines_of(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    face: &RoundFace,
    transform: &Transform,
    at: &CutAt,
) -> Vec<CutLine> {
    let cut = &at.plane;
    let spec = &view.placed.spec;
    let Some(axis) = mitcad_vec3::unit(transform.apply_vector(face.axis)) else {
        return Vec::new();
    };
    if mitcad_vec3::dot(axis, cut.normal).abs() > 1e-6 {
        return Vec::new();
    }
    let origin = transform.apply_point(face.origin);
    let off = side(cut, origin);
    if off.abs() >= face.radius - PLANE_TOLERANCE {
        return Vec::new();
    }
    let Some(across) = mitcad_vec3::unit(mitcad_vec3::cross(axis, cut.normal)) else {
        return Vec::new();
    };
    let along = spec.project(axis);
    let length = along[0].hypot(along[1]);
    if length < 1e-12 {
        return Vec::new();
    }
    let along = [along[0] / length, along[1] / length];
    let half = (face.radius * face.radius - off * off).sqrt();
    let foot = mitcad_vec3::add_scaled(origin, cut.normal, -off);
    let depth = mitcad_vec3::dot(cut.origin, spec.toward_eye);
    let mut lines = Vec::new();
    for sign in [1.0, -1.0] {
        let first = spec.project(mitcad_vec3::add_scaled(foot, across, sign * half));
        let on = |p: P2| {
            ((p[0] - first[0]) * along[1] - (p[1] - first[1]) * along[0]).abs() <= PLANE_TOLERANCE
        };
        let mut line = CutLine {
            first,
            along,
            pieces: Vec::new(),
            depth,
        };
        let mut ranges: Vec<(f64, f64)> = Vec::new();
        for lp in cuts.iter().flatten() {
            for i in 0..lp.len() {
                let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
                if (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9 && at.holds(a, b) && on(a) && on(b) {
                    let (ta, tb) = (line.t(a), line.t(b));
                    ranges.push((ta.min(tb), ta.max(tb)));
                }
            }
        }
        if ranges.is_empty() {
            continue;
        }
        ranges.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (low, high) in ranges {
            match line.pieces.last_mut() {
                Some(last) if low <= last.1 + CUT_JOIN => last.1 = last.1.max(high),
                _ => line.pieces.push((low, high)),
            }
        }
        lines.push(line);
    }
    lines
}

/// A point of a round face in the drawing's coordinates kept in the face's
/// own (`on_cut`): mm along its axis from its axis point and its angle
/// round the axis from the first of `face_axes(axis)` towards the second.
pub(super) fn on_round(face: &RoundFace, transform: &Transform, at: Vec3) -> [f64; 2] {
    let d = sub3(body_point(transform, at), face.origin);
    let (x, y) = annotate::face_axes(face.axis);
    [
        mitcad_vec3::dot(d, face.axis),
        mitcad_vec3::dot(d, y).atan2(mitcad_vec3::dot(d, x)),
    ]
}

/// The point (its body's coordinates) of a point of a round face kept in
/// its own coordinates ([`on_round`]).
fn round_point(face: &RoundFace, on: [f64; 2]) -> Vec3 {
    let (x, y) = annotate::face_axes(face.axis);
    let (s, c) = on[1].sin_cos();
    let radial = mitcad_vec3::add(mitcad_vec3::scale(x, c), mitcad_vec3::scale(y, s));
    mitcad_vec3::add_scaled(
        mitcad_vec3::add_scaled(face.origin, face.axis, on[0]),
        radial,
        face.radius,
    )
}

/// A piece of a round face's cut line as picked, with how the view sees
/// it, and its ends likewise.
type RoundPiece = (ViewPick, Found, Vec<(ViewPick, Found)>);

/// Each piece of a round face's cut lines on a section, picked at its
/// middle as `on_cut` keeps it, with how the view sees it; and its ends
/// (`start`, `end`), which a click takes where no edge's end is seen.
pub(super) fn round_cut_candidates(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    face: &RoundFace,
    placing: &OnLeg<'_>,
    base: &ViewPick,
) -> Vec<RoundPiece> {
    let spec = &view.placed.spec;
    let transform = &placing.transform;
    let mut out = Vec::new();
    for line in round_cut_lines(view, cuts, face, placing) {
        for &(low, high) in &line.pieces {
            let found = line.found(spec, low, high);
            let piece = ViewPick {
                face: Some(face.face.clone()),
                on_cut: Some(on_round(face, transform, found.at)),
                ..base.clone()
            };
            let ends = [
                (annotate::PickPoint::Start, low),
                (annotate::PickPoint::End, high),
            ]
            .into_iter()
            .map(|(point, t)| {
                (
                    ViewPick {
                        point: Some(point),
                        ..piece.clone()
                    },
                    line.point(spec, t),
                )
            })
            .collect();
            out.push((piece, found, ends));
        }
    }
    out
}

/// The piece of a round face's cut line a pick names (`on_cut`, its
/// `point` an end or the middle), as the view sees it now where it draws
/// the face at `placing` (`lying`: where the face's body lies).
pub(super) fn round_cut_found(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    face: &RoundFace,
    placing: &OnLeg<'_>,
    lying: &Transform,
    pick: &ViewPick,
) -> Result<Found, String> {
    let on = pick
        .on_cut
        .ok_or_else(|| "a cut line's piece is picked by a point on it".to_owned())?;
    let point = round_point(face, on);
    // On an angled section the leg that shows the point (mitcad#6999).
    if view.placed.spec.leg_showing(lying.apply_point(point)) != placing.number() {
        return Err(ANOTHER_LEG.to_owned());
    }
    let lines = round_cut_lines(view, cuts, face, placing);
    let p = view
        .placed
        .spec
        .project(placing.transform.apply_point(point));
    let nearest = lines
        .iter()
        .map(|line| line.off(p))
        .min_by(f64::total_cmp)
        .ok_or_else(|| {
            "the section's plane no longer cuts the round face along its axis".to_owned()
        })?;
    // Of the lines as near (two legs of an offset section cut a face along
    // their line as one), the one with a piece there.
    let (line, (low, high)) = lines
        .iter()
        .filter(|line| line.off(p) <= nearest + 1e-9)
        .find_map(|line| Some((line, line.piece_at(p)?)))
        .ok_or_else(|| {
            "the point picked on the cut of the round face lies on no piece of it".to_owned()
        })?;
    let spec = &view.placed.spec;
    Ok(match pick.point {
        Some(annotate::PickPoint::Start) => line.point(spec, low),
        Some(annotate::PickPoint::End) => line.point(spec, high),
        Some(annotate::PickPoint::Center) => {
            let found = line.found(spec, low, high);
            Found {
                seen: Seen::Point(found.seen.point()),
                at: found.at,
            }
        }
        Some(annotate::PickPoint::DetailStart | annotate::PickPoint::DetailEnd) => {
            return Err(
                "where a detail's circle cuts an edge is picked by the edge alone".to_owned(),
            );
        }
        None => line.found(spec, low, high),
    })
}

/// The round face that one or two picks name when at least one of them is
/// a piece of its cut line on a section and the other the same or the
/// face itself (mitcad#4047), picked whole: a dimension on them is its
/// diameter. `round`: whether a face picked whole is a round face of its
/// body. None for anything else.
pub(super) fn round_cut_face(
    round: impl Fn(&ViewPick) -> bool,
    picks: &[ViewPick],
) -> Option<ViewPick> {
    let first = picks.first()?;
    if picks.len() > 2 || first.face.is_none() {
        return None;
    }
    let whole = ViewPick {
        on_cut: None,
        point: None,
        ..first.clone()
    };
    let piece = |p: &ViewPick| {
        p.on_cut.is_some() && p.point.is_none() && p.drawn.is_none() && p.edge.is_none()
    };
    let same = picks.iter().all(|p| {
        let plain = ViewPick {
            on_cut: None,
            point: None,
            ..p.clone()
        };
        plain == whole && (piece(p) || *p == whole)
    });
    (same && picks.iter().any(piece) && round(&whole)).then_some(whole)
}

/// [`round_cut_face`] of a view's picks: the round face picked whole that
/// they name by its cut lines, with how the view sees it from the side
/// (its diameter's). An error in words when the view does not see it so.
pub(super) fn round_cut_whole<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    picks: &[ViewPick],
) -> Option<Result<(ViewPick, Found), String>> {
    let round = |p: &ViewPick| {
        let (Some(face), Some(s)) = (
            p.face.as_ref(),
            view.shown
                .iter()
                .find(|s| s.body == p.body && s.path.as_slice() == p.path()),
        ) else {
            return false;
        };
        doc.shown_geometry(s)
            .is_ok_and(|geometry| geometry.cylinder(face).is_some())
    };
    let whole = round_cut_face(round, picks)?;
    Some(
        doc.resolve_found(view, &whole)
            .map(|found| (whole, found))
            .map_err(|_| NOT_SEEN_FROM_THE_SIDE.to_owned()),
    )
}

/// The picks of a Diameter or a Radius as they are kept: a round face's
/// cut line, or both, is the face picked whole (mitcad#4047); others as
/// they are.
pub(super) fn round_cut_picks<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    kind: AnnotationType,
    picks: Vec<ViewPick>,
) -> Result<Vec<ViewPick>, String> {
    if !matches!(kind, AnnotationType::Diameter | AnnotationType::Radius) {
        return Ok(picks);
    }
    match round_cut_whole(doc, view, &picks) {
        Some(whole) => Ok(vec![whole?.0]),
        None => Ok(picks),
    }
}
