// SPDX-License-Identifier: MIT
//! Edges that are no line, no circle and on no circle in a view, picked and
//! marked along the curve the view draws (mitcad#6952: Edit Line and Hide
//! Edge on any edge of a view).
//!
//! A dimension sees such an edge as its chord ([`Seen`]), and a closed one
//! (a hole's edge on a round, seen at an angle) as the one point it starts
//! at, which no click finds. What changes an edge's lines asks for the edge
//! where its lines are: by the points along it that the body's geometry
//! keeps ([`BodyGeometry::curve_points`]), taken only where the view draws
//! a line there. An edge that is straight in the view, and one it sees on a
//! circle (`curved_edges.rs`), are picked as they were. An angled section's
//! are looked at on each leg, where it draws them (mitcad#6999).
//!
//! On a section each is looked at where the view draws its body
//! ([`ViewAt::drawn_placings`]): on every leg of an angled one, and on both
//! sides of the plane for a body the section leaves whole (mitcad#7007).
//!
//! [`BodyGeometry::curve_points`]: mitcad_model_drawing::annotate::BodyGeometry::curve_points

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::OccurrencePath;
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::transform::Transform;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{self, BodyGeometry, Seen, ViewPick};

use super::{
    Candidate, DrawingAnnotationsOps, Found, OnLeg, VISIBLE_NEAR, ViewAt, curved_edges, seam, whole,
};

/// The points along an edge of a body where the view draws its body
/// (`transform`), when it is one of these edges: sampled at three points or
/// more, on no circle and no straight line in the view.
fn points_of(
    view: &ViewAt<'_>,
    transform: &Transform,
    geometry: &BodyGeometry,
    edge: &EdgeName,
    points: &[Vec3],
) -> Option<Vec<Vec3>> {
    if points.len() < 3 {
        return None;
    }
    let spec = &view.placed.spec;
    let placed: Vec<Vec3> = points.iter().map(|p| transform.apply_point(*p)).collect();
    let (a, b) = (
        spec.project(placed[0]),
        spec.project(placed[placed.len() - 1]),
    );
    let straight = placed.iter().all(|p| {
        annotate::segment_distance(spec.project(*p), a, b) <= annotate::ON_CIRCLE_TOLERANCE
    });
    let round =
        || curved_edges::on_circle_with(geometry, edge, points, transform).seen(spec.toward_eye);
    (!straight && !round()).then_some(placed)
}

/// Its points on the curve that a view shows where it draws the body
/// (`on`): not taken away by a section, outside a detail's circle or in a
/// break.
fn shown_at(view: &ViewAt<'_>, on: &OnLeg<'_>, p: Vec3) -> bool {
    on.shows(view, p) && view.sees(view.placed.spec.project(p))
}

/// The curve of an edge picked whole as the view shows it, when it is one
/// of these edges: its pieces, each its points (view mm), and whether it is
/// one closed curve.
pub(super) fn outline<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Option<(Vec<Vec<P2>>, bool)> {
    let edge = pick.edge.as_ref()?;
    if !whole(pick) || pick.drawn.is_some() || pick.outline.is_some() {
        return None;
    }
    let s = view
        .shown
        .iter()
        .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())?;
    let geometry = doc.shown_geometry(s).ok()?;
    let (name, points) = geometry.curve_points.iter().find(|(e, _)| e == edge)?;
    // Nothing of a body its section takes all away (mitcad#7007).
    let taken = view.takes_whole(doc, s);
    // On the leg the pick names, else on the first other one that shows it.
    let mut unseen = None;
    for on_leg in view.placings_for(s, pick) {
        let placed = points_of(view, &on_leg.transform, &geometry, name, points)?;
        let mut pieces: Vec<Vec<P2>> = Vec::new();
        let mut on = false;
        for p in &placed {
            let shown = !taken && shown_at(view, &on_leg, *p);
            if shown {
                if !on {
                    pieces.push(Vec::new());
                }
                if let Some(piece) = pieces.last_mut() {
                    piece.push(view.placed.spec.project(*p));
                }
            }
            on = shown;
        }
        pieces.retain(|piece| piece.len() >= 2);
        if pieces.is_empty() {
            unseen = Some((pieces, false));
            continue;
        }
        let closed = pieces.len() == 1
            && pieces[0].len() == placed.len()
            && mitcad_vec3::distance(placed[0], placed[placed.len() - 1])
                <= annotate::ON_CIRCLE_TOLERANCE;
        return Some((pieces, closed));
    }
    unseen
}

/// The nearest of these edges within `reach` of a view point (view mm)
/// where the view draws a line, with how far it is.
pub(super) fn nearest<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    q: P2,
    reach: f64,
) -> Option<(f64, Candidate)> {
    let spec = &view.placed.spec;
    // How far the line drawn may lie from the points' chords: as far as the
    // points are sampled from the edge and the view's lines lie from it.
    let near = VISIBLE_NEAR / view.placed.map.scale
        + curved_edges::DEFLECTION
        + view.placed.pens.tolerance;
    let mut best: Option<(f64, Candidate)> = None;
    for s in &view.shown {
        let Ok(geometry) = doc.shown_geometry(s) else {
            continue;
        };
        let placings = view.drawn_placings(doc, s);
        for ((edge, points), on) in geometry
            .curve_points
            .iter()
            .flat_map(|curve| placings.iter().map(move |on| (curve, on)))
        {
            // The point of its chords nearest the click.
            let placed: Vec<Vec3> = points
                .iter()
                .map(|p| on.transform.apply_point(*p))
                .collect();
            let foot = placed
                .windows(2)
                .filter_map(|w| {
                    let (a, b) = (spec.project(w[0]), spec.project(w[1]));
                    let foot = Seen::Line(a, b).nearest(q);
                    let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                    let t = if long > 0.0 {
                        (foot[0] - a[0]).hypot(foot[1] - a[1]) / long
                    } else {
                        0.0
                    };
                    let at = std::array::from_fn(|k| w[0][k] + (w[1][k] - w[0][k]) * t);
                    let distance = (foot[0] - q[0]).hypot(foot[1] - q[1]);
                    (distance <= reach && shown_at(view, on, at)).then_some((distance, foot, at))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((distance, foot, at)) = foot else {
                continue;
            };
            if best.as_ref().is_some_and(|(d, _)| *d <= distance)
                || !view.on_drawn_within(foot, near)
                || points_of(view, &on.transform, &geometry, edge, points).is_none()
            {
                continue;
            }
            let pick = ViewPick {
                body: s.body,
                occurrence: (!s.path.is_empty()).then(|| OccurrencePath(s.path.clone())),
                edge: Some(edge.clone()),
                face: None,
                point: None,
                on_face: None,
                on_cut: None,
                drawn: None,
                side: None,
                outline: None,
                extreme: None,
                bend: None,
                crossing: None,
                along: None,
                leg: on.pick_leg(),
                tangent: None,
            };
            // A seam on a line is another edge's or an outline there.
            if seam(&pick) {
                continue;
            }
            best = Some((
                distance,
                Candidate {
                    pick,
                    found: Found {
                        seen: Seen::Point(foot),
                        at,
                    },
                    line: None,
                },
            ));
        }
    }
    best
}
