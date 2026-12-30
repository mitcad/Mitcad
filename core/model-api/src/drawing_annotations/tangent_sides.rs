// SPDX-License-Identifier: MIT
//! The near and the far sides of two circles, arcs or round faces measured
//! along one direction (mitcad#7829, GitHub mitcad/Mitcad#2085): from the
//! top of one arc to the top of another, a wall between concentric circles,
//! the overall height over two holes.
//!
//! - A pick keeps the side chosen ([`TangentPick`]) and the round whole. The
//!   contact points are not kept: they follow from both rounds and the
//!   dimension's direction together ([`bound`]), so Horizontal, Vertical, a
//!   reference edge that turns, a radius that changes and a turned view all
//!   move them.
//! - Along that direction Near is the side toward the other pick's point (a
//!   round's centre) and Far the side away from it. Where neither lies before
//!   the other ([`TIE`]: concentric circles), Near is the side clicked. An
//!   arc that does not reach its point gives its end furthest that way
//!   ([`mitcad_model_drawing::annotate::Seen::extreme`]).
//! - The other pick may be a round's centre or an extreme point of it: it
//!   keeps its own point.
//! - Against a straight edge or a corner a side is the tangent point
//!   `tangents` finds, as it always was ([`settled`]).

use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{
    self, Along, PickPoint, Seen, TangentPick, TangentSide, ViewAnnotation, ViewPick,
};
use mitcad_vec3::vec2::{dot as dot2, norm as len2, sub as sub2, unit as unit2};

use super::tangents::{self, Reference, Tangent};
use super::{
    Candidate, DrawingAnnotationsLocal, Found, ViewAt, body_direction, shown_seen, silhouettes,
    with_reference,
};

/// How near two rounds' centres lie along a direction, view mm, for neither
/// to lie before the other.
const TIE: f64 = 1e-6;

/// How little of a clicked way (a unit vector) along a direction is none.
const SQUARE: f64 = 1e-9;

const NOT_ROUND: &str = "only a circle, an arc or a rounded face has a near and a far side";

/// Whether one of the picks is the near or the far side of a round.
pub(super) fn sided(picks: &[ViewPick]) -> bool {
    picks.iter().any(|p| p.tangent.is_some())
}

/// Whether the points that stand for two picks lie on one another: the
/// line between them has no direction.
pub(super) fn concentric(found: &[Found]) -> bool {
    matches!(found, [a, b] if len2(sub2(b.seen.point(), a.seen.point())) <= TIE)
}

/// Whether a pick is a circle, an arc or a round face as a side's other
/// pick: whole, by its side, its centre or an extreme point of it. An arc's
/// end is a corner.
fn of_round<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>, pick: &ViewPick) -> bool {
    if pick.along.is_some()
        || pick.crossing.is_some()
        || pick.point.is_some_and(|p| p != PickPoint::Center)
    {
        return false;
    }
    let whole = ViewPick {
        point: None,
        extreme: None,
        tangent: None,
        ..pick.clone()
    };
    doc.resolve_found(view, &whole)
        .is_ok_and(|f| f.seen.is_round())
}

/// What a click's Near or Far is taken against: the straight edge
/// (`from_edge`) or the point (`from`) of the other pick, or that pick
/// (`other`) as the view sees it. None while there is none yet, and when it
/// is a round too: the side is then kept.
pub(super) fn against<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    from: Option<P2>,
    other: Option<&ViewPick>,
) -> Result<Option<Reference>, String> {
    if other.is_some_and(|o| of_round(doc, view, o)) {
        return Ok(None);
    }
    match (tangents::reference(view, from), other) {
        (Some(reference), _) => Ok(Some(reference)),
        (None, Some(other)) => Ok(Some(Reference::of(&doc.resolve_found(view, other)?.seen))),
        (None, None) => Ok(None),
    }
}

/// A round `c` with its side kept and where it was clicked (`clicked`, a
/// view point; where it was before, else its top, when it was not).
pub(super) fn kept(
    view: &ViewAt<'_>,
    mut c: Candidate,
    side: TangentSide,
    clicked: Option<P2>,
) -> Result<Candidate, String> {
    let s = view
        .placement(c.pick.body, c.pick.path())
        .ok_or_else(|| "the view does not show the body this is on".to_owned())?;
    let d = clicked
        .and_then(|at| unit2(sub2(at, c.found.seen.point())))
        .unwrap_or_else(|| clicked_way(view, &c.pick));
    let transform = view.placing_of(s, &c.pick).transform;
    let toward = body_direction(&transform, silhouettes::in_plane(&view.placed.spec, d));
    c.pick.tangent = Some(TangentPick { side, toward });
    Ok(c)
}

/// The way from a round's centre to where its side was clicked, as the view
/// sees it (unit); up when it was clicked nowhere or lies along the line of
/// sight now.
fn clicked_way(view: &ViewAt<'_>, pick: &ViewPick) -> P2 {
    let way = || {
        let toward = pick.tangent?.toward;
        let s = view.placement(pick.body, pick.path())?;
        let transform = view.placing_of(s, pick).transform;
        silhouettes::view_direction(&view.placed.spec, transform.apply_vector(toward))
    };
    way().unwrap_or([0.0, 1.0])
}

/// The point of a round with its side kept that lies where it was clicked:
/// where a preview starts until the direction is known.
pub(super) fn clicked_point(view: &ViewAt<'_>, pick: &ViewPick, seen: &Seen) -> P2 {
    seen.extreme(clicked_way(view, pick))
}

/// Two picks as an annotation takes them: a side whose other pick is no
/// round becomes its tangent point against that edge or point.
pub(super) fn settled<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    picks: Vec<ViewPick>,
) -> Result<Vec<ViewPick>, String> {
    let [a, b] = picks.as_slice() else {
        return Ok(picks);
    };
    if !sided(&picks) {
        return Ok(picks);
    }
    let one = |pick: &ViewPick, other: &ViewPick| -> Result<ViewPick, String> {
        let Some(tangent) = pick.tangent else {
            return Ok(pick.clone());
        };
        let found = doc.resolve_found(view, pick)?;
        if !found.seen.is_round() {
            return Err(NOT_ROUND.to_owned());
        }
        let Some(reference) = against(doc, view, None, Some(other))? else {
            return Ok(pick.clone());
        };
        let side = match tangent.side {
            TangentSide::Near => Tangent::Near,
            TangentSide::Far => Tangent::Far,
        };
        let c = Candidate {
            pick: pick.without_side(),
            found,
            line: None,
        };
        tangents::tangent_side(doc, view, c, side, Some(&reference), None).map(|c| c.pick)
    };
    Ok(vec![one(a, b)?, one(b, a)?])
}

/// The direction of a new dimension of two picks of which one is a side,
/// from the points that stand for them (`a` and `b`, view mm) and the
/// placing click (`at`). Between concentric rounds vertical when it is
/// placed beside them and horizontal above or below them; without a click
/// the way the first side was clicked.
pub(super) fn auto_along(
    view: &ViewAt<'_>,
    picks: &[ViewPick],
    a: P2,
    b: P2,
    at: Option<P2>,
) -> Along {
    if len2(sub2(b, a)) > TIE {
        return annotate::placed_along(a, b, at);
    }
    let upright = match at {
        Some(at) => {
            let d = sub2(at, a);
            d[0].abs() >= d[1].abs()
        }
        None => picks.iter().find(|p| p.tangent.is_some()).is_none_or(|p| {
            let d = clicked_way(view, p);
            d[1].abs() >= d[0].abs()
        }),
    };
    if upright {
        Along::Vertical
    } else {
        Along::Horizontal
    }
}

/// What the view sees of an annotation's picks, each side of a round as its
/// contact point along the annotation's direction.
pub(super) fn found_of<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    annotation: &ViewAnnotation,
) -> Result<Vec<Found>, String> {
    let found = annotation
        .picks
        .iter()
        .map(|p| doc.resolve_found(view, p))
        .collect::<Result<Vec<_>, _>>()?;
    bound(doc, view, annotation, found)
}

/// [`found_of`] of picks found already, each as it is alone.
pub(super) fn bound<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    annotation: &ViewAnnotation,
    found: Vec<Found>,
) -> Result<Vec<Found>, String> {
    if !sided(&annotation.picks) {
        return Ok(found);
    }
    let ([p, q], [a, b]) = (annotation.picks.as_slice(), found.as_slice()) else {
        return Err("a near or a far side is measured between two picks".to_owned());
    };
    let points = view.true_distance(annotation.kind, annotation.along, &annotation.picks);
    let seen = with_reference(
        doc,
        view,
        annotation,
        vec![shown_seen(points, a), shown_seen(points, b)],
    )?;
    let straight = seen.iter().take(2).any(|s| matches!(s, Seen::Line(..)));
    let (from, to) = (a.seen.point(), b.seen.point());
    if annotation.along == Some(Along::Aligned) && !straight && concentric(&found) {
        return Err(
            "the centers lie on one point: choose Horizontal, Vertical or an edge for the direction"
                .to_owned(),
        );
    }
    let (_, d) = annotate::linear_axes(annotation.along, annotation.turn, &seen)?;
    Ok(vec![
        contact(doc, view, p, a, to, d)?,
        contact(doc, view, q, b, from, d)?,
    ])
}

/// The contact point of a round with its side kept (`own`, seen whole)
/// along the direction `d` with the other pick at `other`; any other pick
/// as it is.
fn contact<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
    own: &Found,
    other: P2,
    d: P2,
) -> Result<Found, String> {
    let Some(tangent) = pick.tangent else {
        return Ok(*own);
    };
    if !own.seen.is_round() {
        return Err(NOT_ROUND.to_owned());
    }
    let ahead = dot2(sub2(other, own.seen.point()), d);
    let near_ahead = if ahead.abs() > TIE {
        ahead > 0.0
    } else {
        // Clicked square to it (two clicks at the right, measured
        // vertically): the same side of both.
        dot2(clicked_way(view, pick), d) >= -SQUARE
    };
    let way = if near_ahead == (tangent.side == TangentSide::Near) {
        d
    } else {
        tangents::negated(d)
    };
    tangents::extreme_found(doc, view, &pick.without_side(), own, way)
}
