// SPDX-License-Identifier: MIT
//! Circles and arcs drawn in a view as a dimension's picks (mitcad#6705,
//! GitHub mitcad/Mitcad#1929): [`Drawn::ViewArc`], a Circle or an Arc of
//! the Geometry group drawn in the view, on the body and the edge or face
//! of one of its points' references to the model, as a line drawn in the
//! view is picked ([`Drawn::ViewLine`], mitcad#4500).
//!
//! - Whole, seen end on: a diameter or a radius measures it (Auto on it
//!   alone a circle's diameter, an arc's radius), and a linear or an
//!   ordinate dimension measures from its centre, as from a model circle's.
//! - Its centre (`point` `center`) and its near and far tangent points
//!   (`extreme`, taken as a model circle's by `tangents`) are points a
//!   linear or an ordinate dimension measures from.
//! - Only a dimension's clicks take them ([`ViewAt::crossings`]); a model
//!   pick as near comes first. One none of whose points refers to the model
//!   is not offered.
//! - Found again on every draw where its references take it, so that the
//!   dimension follows the model as the circle does (a pitch circle from a
//!   pattern's centre to a hole's centre).

use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{
    AnnotationType, Drawn, PickPoint, Seen, SketchItem, ViewPick, Want, is_view_arc,
};
use mitcad_vec3::vec2::{add as add2, scale as mul2, sub as sub2, unit as unit2};

use super::{
    AXES, Candidate, DrawingAnnotationsLocal, Found, ViewAt, in_view_plane, ref_pick, silhouettes,
    tangents, whole,
};

const GONE: &str = "the circle or arc drawn in the view is gone";

/// Whether an arc's angles make a whole circle.
fn is_circle(start: f64, end: f64) -> bool {
    end - start >= std::f64::consts::TAU - 1e-9
}

/// The pick of a circle or an arc drawn in a view, whole: on the first of
/// its points' references (its centre's, then its start's and its end's);
/// None for one none of whose points refers to an edge or a face.
fn pick_of(item: &SketchItem) -> Option<ViewPick> {
    match item {
        SketchItem::Arc { id, refs, .. } => ref_pick(refs, Drawn::ViewArc { arc: *id }),
        _ => None,
    }
}

/// A pick of a circle or an arc drawn in the view found again, where its
/// references take it now (else where it was placed, as the sheet draws
/// it): whole, its centre, or its tangent point. Why not, in words, when it
/// is deleted or nothing of it refers to the model any more.
pub(super) fn resolve<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
    arc: u32,
) -> Result<Found, String> {
    pick.check_drawn_point()?;
    let item = view
        .view_arcs
        .iter()
        .find(|i| i.id() == arc)
        .ok_or_else(|| GONE.to_owned())?;
    if !item.refers() {
        return Err(
            "no point of the circle or arc drawn in the view refers to the model any more"
                .to_owned(),
        );
    }
    let drawn = doc
        .drawn_followed(view, item)
        .unwrap_or_else(|_| item.clone());
    let SketchItem::Arc {
        center,
        radius,
        start,
        end,
        ..
    } = drawn
    else {
        return Err(GONE.to_owned());
    };
    // In the model: in the view's plane through the first point of it that
    // refers to one the view sees (its centre's own, when that refers).
    let through = item
        .refs()
        .iter()
        .flatten()
        .find_map(|r| doc.resolve_found(view, r).ok())
        .map(|f| f.at)
        .ok_or_else(|| {
            "the points the circle or arc drawn in the view refers to are no longer in the view"
                .to_owned()
        })?;
    let seen = Seen::Circle {
        center,
        radius,
        end_on: true,
        across: [1.0, 0.0],
        arc: (!is_circle(start, end)).then_some((start, end)),
    };
    let point = |p: P2| Found {
        seen: Seen::Point(p),
        at: in_view_plane(view, through, p),
    };
    if let Some(toward) = pick.extreme {
        let s = view.placement(pick.body, pick.path()).ok_or_else(|| {
            "the view does not show the body the circle or arc drawn in the view refers to"
                .to_owned()
        })?;
        let transform = view.placing_of(s, pick).transform;
        let d = silhouettes::view_direction(&view.placed.spec, transform.apply_vector(toward))
            .ok_or_else(|| {
                "an extreme point's direction is the view's own: nothing lies furthest that way"
                    .to_owned()
            })?;
        return Ok(point(seen.extreme(d)));
    }
    if pick.point.is_some() {
        return Ok(point(center));
    }
    Ok(Found {
        seen,
        at: in_view_plane(view, through, center),
    })
}

/// The circles and arcs drawn in the view that refer to the model, whole,
/// as they are drawn now.
pub(super) fn candidates<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>) -> Vec<Candidate> {
    view.view_arcs
        .iter()
        .filter_map(pick_of)
        .filter_map(|pick| {
            let found = doc.resolve_found(view, &pick).ok()?;
            Some(Candidate {
                pick,
                found,
                line: None,
            })
        })
        .collect()
}

/// Those of [`candidates`] within `reach` of a view point where the view
/// shows them, each with how far it is; none but for a dimension's clicks.
pub(super) fn within<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    q: P2,
    reach: f64,
) -> Vec<(f64, Candidate)> {
    if !view.crossings {
        return Vec::new();
    }
    candidates(doc, view)
        .into_iter()
        .filter_map(|c| {
            let d = c.found.seen.distance(q);
            (d <= reach && view.sees(c.found.seen.nearest(q))).then_some((d, c))
        })
        .collect()
}

/// The nearest of [`within`].
pub(super) fn nearest<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    q: P2,
    reach: f64,
) -> Option<(f64, Candidate)> {
    within(doc, view, q, reach)
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// A circle or an arc picked whole as its centre, which a point's click on
/// its rim takes.
pub(super) fn centre_of(mut c: Candidate) -> Candidate {
    c.pick.point = Some(PickPoint::Center);
    c.found.seen = Seen::Point(c.found.seen.point());
    c
}

/// A pick's `candidates` with the points of the circles and arcs drawn in
/// the view, for the clicks of a dimension that take points: each one's
/// centre and, after a first pick, its near and far tangent points (square
/// to the first pick's straight edge, else along the line from its point
/// `from`, view mm). A whole circle's tangent points are listed by a press
/// held still (`held`) only, as a model circle's; that press also lists a
/// circle's and an arc's points along the view's x and y (mitcad#7829).
/// Where a point of the model lies there, that point.
pub(super) fn with_points<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    mut candidates: Vec<Candidate>,
    want: Want,
    from: Option<P2>,
    held: bool,
) -> Vec<Candidate> {
    if !view.crossings || !matches!(want, Want::Any | Want::Dimension | Want::Point) {
        return candidates;
    }
    let normals = tangents::edge_normals(view);
    for c in self::candidates(doc, view) {
        let mut points = vec![centre_of(c.clone())];
        if held || matches!(c.found.seen, Seen::Circle { arc: Some(_), .. }) {
            let mut directions = normals.clone();
            if directions.is_empty()
                && let Some(u) = from.and_then(|f| unit2(sub2(c.found.seen.point(), f)))
            {
                directions = vec![u, [-u[0], -u[1]]];
            }
            points.extend(
                directions
                    .into_iter()
                    .filter_map(|d| tangents::extreme_pick(doc, view, &c, d)),
            );
        }
        // And in the list its quadrants along the view's x and y
        // (mitcad#7829), an arc's where its sweep reaches them.
        if held && let Seen::Circle { center, radius, .. } = c.found.seen {
            points.extend(AXES.iter().filter_map(|&d| {
                let quadrant = add2(center, mul2(d, radius));
                tangents::extreme_pick(doc, view, &c, d).filter(|point| {
                    let off = sub2(point.found.seen.point(), quadrant);
                    off[0].hypot(off[1]) <= 1e-6
                })
            }));
        }
        for point in points {
            let p = point.found.seen.point();
            let taken = candidates.iter().any(|o| {
                let Seen::Point(q) = o.found.seen else {
                    return false;
                };
                !whole(&o.pick) && (q[0] - p[0]).hypot(q[1] - p[1]) <= 1e-6
            });
            if view.sees(p) && !taken {
                candidates.push(point);
            }
        }
    }
    candidates
}

/// Why a radius or a diameter of a circle or an arc drawn in the view
/// cannot be measured there, if it cannot: on a view that looks at the
/// model from an angle its size is no size of the model's.
pub(super) fn sized(
    view: &ViewAt<'_>,
    kind: AnnotationType,
    picks: &[ViewPick],
) -> Result<(), String> {
    if matches!(kind, AnnotationType::Radius | AnnotationType::Diameter)
        && picks.iter().any(is_view_arc)
        && view.pictorial_for(picks)
    {
        return Err(
            "the view looks at the model from an angle: the size of a circle or an arc drawn in \
             it would be foreshortened"
                .to_owned(),
        );
    }
    Ok(())
}

/// What a pick of a circle or an arc drawn in the view is, for the words of
/// `drawing_pick`'s answer (`drawn_line`): the circle or the arc, its
/// centre, or a tangent point of it; None for any other pick.
pub(super) fn word(view: &ViewAt<'_>, pick: &ViewPick) -> Option<&'static str> {
    let Some(Drawn::ViewArc { arc }) = pick.drawn else {
        return None;
    };
    let circle = view.view_arcs.iter().any(|i| {
        matches!(i, SketchItem::Arc { id, start, end, .. } if *id == arc && is_circle(*start, *end))
    });
    // A side it keeps (mitcad#7829) is a tangent point too.
    let tangent = pick.extreme.is_some() || pick.tangent.is_some();
    Some(match (circle, pick.point.is_some(), tangent) {
        (true, true, _) => "circle_center",
        (true, _, true) => "circle_point",
        (true, ..) => "circle",
        (false, true, _) => "arc_center",
        (false, _, true) => "arc_point",
        (false, ..) => "arc",
    })
}
