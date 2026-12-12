// SPDX-License-Identifier: MIT
//! The two outlines of a round face seen from the side (mitcad#4356,
//! GitHub mitcad/Mitcad#1427): the Dimension tool's Auto, given two picks
//! that are the lines a view draws either side of a round face's axis,
//! makes the face's diameter, written with Ø, rather than the distance
//! between them.
//!
//! - A pick is a line along one of the face's outlines when it is a
//!   straight edge that runs along the face's axis at its radius and lies
//!   inside the round surface (a seam, or where a round face split in
//!   pieces goes on as another face of the same cylinder; not where a flat
//!   face meets it, a slot's side, whose line is the flat face's), a piece
//!   of the face's cut line on a section (mitcad#4047), or the face picked
//!   whole (either outline).
//! - The view sees the face from the side, and the two lines lie at its
//!   radius from its axis as the view sees it, on opposite sides of it,
//!   within the import's geometric tolerance (0.01 mm, mitcad#224).
//! - The diameter is the face's, picked whole, as the Diameter type makes
//!   it. Two lines of different round faces, or of a round face and
//!   another, stay a linear distance; so does the Linear type on any.

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{BodyGeometry, RoundFace, Seen, ViewPick};

use super::{DrawingAnnotationsLocal, DrawingAnnotationsOps, Found, ViewAt, whole};

/// How far a line may lie from where an outline is, mm: the import's
/// geometric tolerance (mitcad#224).
const TOLERANCE: f64 = 0.01;
/// How far two directions may turn apart to be parallel, as the sine of
/// the angle between them.
const PARALLEL: f64 = 1e-6;

/// The round face, picked whole, whose two outlines the two picks are,
/// with how the view sees it from the side; None when they are not.
pub(super) fn across<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    picks: &[ViewPick],
    seen: &[Found],
) -> Option<(ViewPick, Found)> {
    let ([first, second], [seen_first, seen_second]) = (picks, seen) else {
        return None;
    };
    if first.body != second.body || first.path() != second.path() {
        return None;
    }
    let shown = view
        .shown
        .iter()
        .find(|s| s.body == first.body && s.path.as_slice() == first.path())?;
    let geometry = doc.shown_geometry(shown).ok()?;
    let theirs = round_faces(&geometry, second);
    if theirs.is_empty() {
        return None;
    }
    for face in round_faces(&geometry, first) {
        if !theirs.iter().any(|other| same_cylinder(face, other)) {
            continue;
        }
        let picked = ViewPick {
            face: Some(face.face.clone()),
            edge: None,
            point: None,
            on_face: None,
            on_cut: None,
            drawn: None,
            side: None,
            outline: None,
            extreme: None,
            bend: None,
            ..first.clone()
        };
        let Ok(found) = doc.resolve_found(view, &picked) else {
            continue;
        };
        let Seen::Axis { a, b, radius } = found.seen else {
            continue;
        };
        let sides = (
            side_of(seen_first.seen, a, b, radius),
            side_of(seen_second.seen, a, b, radius),
        );
        if let (Some(one), Some(other)) = sides
            && one != other
            && one * other <= 0
        {
            return Some((picked, found));
        }
    }
    None
}

/// The round faces a pick lies along an outline of: a straight edge's
/// round faces it runs along inside of (a seam, or between two faces of
/// one cylinder), a round face's cut line's face, a round face picked
/// whole. None for a point, a centre line, a silhouette and the rest.
fn round_faces<'g>(geometry: &'g BodyGeometry, pick: &ViewPick) -> Vec<&'g RoundFace> {
    if !whole(pick)
        || pick.drawn.is_some()
        || pick.bend.is_some()
        || pick.on_face.is_some()
        || pick.side.is_some()
        || pick.outline.is_some()
    {
        return Vec::new();
    }
    match (&pick.edge, &pick.face) {
        (Some(edge), _) if pick.on_cut.is_none() => {
            let Some(CurveGeometry::Line { start, end }) = geometry
                .edges
                .iter()
                .find(|(name, _)| name == edge)
                .map(|(_, curve)| curve)
            else {
                return Vec::new();
            };
            let [a, b] = edge.faces();
            let (Some(one), Some(other)) = (geometry.cylinder(a), geometry.cylinder(b)) else {
                return Vec::new();
            };
            if !same_cylinder(one, other) || !on_surface(one, *start, *end) {
                return Vec::new();
            }
            vec![one, other]
        }
        (None, Some(face)) => geometry.cylinder(face).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Whether two round faces are one cylinder: the same face, or faces on
/// one axis with one radius (a round face split in pieces).
fn same_cylinder(one: &RoundFace, other: &RoundFace) -> bool {
    one.face == other.face
        || (mitcad_vec3::norm(mitcad_vec3::cross(one.axis, other.axis)) <= PARALLEL
            && from_axis(one, other.origin) <= TOLERANCE
            && (one.radius - other.radius).abs() <= TOLERANCE)
}

/// Whether a straight line from `start` to `end` runs along a round face's
/// axis at its radius.
fn on_surface(face: &RoundFace, start: Vec3, end: Vec3) -> bool {
    let Some(along) = mitcad_vec3::unit(mitcad_vec3::sub(end, start)) else {
        return false;
    };
    mitcad_vec3::norm(mitcad_vec3::cross(along, face.axis)) <= PARALLEL
        && [start, end]
            .into_iter()
            .all(|p| (from_axis(face, p) - face.radius).abs() <= TOLERANCE)
}

/// How far a point lies from a round face's axis.
fn from_axis(face: &RoundFace, p: Vec3) -> f64 {
    mitcad_vec3::norm(mitcad_vec3::cross(
        mitcad_vec3::sub(p, face.origin),
        face.axis,
    ))
}

/// Which outline of a round face seen from the side (its axis from `a` to
/// `b` and its radius, in the view) a pick seen so lies along: 1 left of
/// the axis, -1 right of it, 0 for the face itself (either); None for a
/// line along neither and for anything else.
fn side_of(seen: Seen, a: P2, b: P2, radius: f64) -> Option<i8> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0].hypot(d[1]);
    if length < 1e-12 {
        return None;
    }
    match seen {
        Seen::Axis { .. } => Some(0),
        Seen::Line(p, q) => {
            let off = |p: P2| (d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0])) / length;
            let (one, other) = (off(p), off(q));
            let at_radius = |o: f64| (o.abs() - radius).abs() <= TOLERANCE;
            (at_radius(one) && at_radius(other) && (one > 0.0) == (other > 0.0))
                .then_some(if one > 0.0 { 1 } else { -1 })
        }
        _ => None,
    }
}
