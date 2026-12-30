// SPDX-License-Identifier: MIT
//! Tangent Near and Tangent Far of circles, arcs and round faces on a
//! drawing's view (mitcad#4285, GitHub #1402): a dimension from a straight
//! edge to the near or the far side of a radius, measured square to the
//! edge, as a sketch's Dimension offers (mitcad#1540, mitcad#2451).
//!
//! - With a straight edge as a dimension's first pick (`drawing_pick`'s
//!   `from_edge`, [`ViewAt::from_edge`]) a circle's, an arc's, a round
//!   face's and a silhouette's extreme points along the edge's normal, both
//!   ways, are points a second pick finds (`extreme_candidates`): centre ±
//!   radius square to the edge; an arc that does not reach that point gives
//!   its end nearest it ([`Seen::extreme`]). A whole circle's, as its other
//!   rim points, only a press held still lists (mitcad#3175). They are kept
//!   as the pick's `extreme` direction, so the dimension follows the model.
//! - The right-click menu over a circle or an arc (`drawing_pick`'s
//!   `tangent`, [`tangent_pick`]) takes its centre, or its near or far
//!   tangent point against the other pick: a straight edge along its
//!   normal, a point along the line from it.
//! - A round picked first takes its tangent point against the pick after it
//!   (mitcad#5674, `drawing_pick`'s `tangent` with `pick`,
//!   [`stored_tangent_pick`]): the Dimension tool's Type Tangent Near and
//!   Tangent Far and Re-attach's, whichever of the two picks is the round.
//! - An extreme point that is a near or a far tangent point of the other
//!   pick is named so ([`tangent_of`]: the pick list's words).
//! - The Dimension tool measures a tangent point square to the straight edge
//!   ([`tangent_along`]).
//! - Between two rounds, and before there is another pick, the side alone
//!   is kept ([`tangent_sides`], mitcad#7829).

use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{PickPoint, Seen, TangentSide, ViewPick, Want};
use mitcad_vec3::vec2::{dot as dot2, perp, sub as sub2, unit as unit2};
use serde::Deserialize;

use super::{
    Along, Candidate, DrawingAnnotationsLocal, Found, ViewAt, body_direction, silhouettes,
    tangent_sides,
};

/// What the right-click menu over a circle, an arc or a round face picks
/// (mitcad#4285): its centre, or its tangent point nearest or furthest from
/// the other pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Tangent {
    Center,
    Near,
    Far,
}

impl Tangent {
    /// The word an answer gives it.
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Center => "center",
            Self::Near => "near",
            Self::Far => "far",
        }
    }
}

/// What Near and Far are taken against: the other pick's straight edge (a
/// point of its line and its unit normal), else its point (view mm).
#[derive(Debug, Clone, Copy)]
pub(super) enum Reference {
    Edge(P2, P2),
    Point(P2),
}

impl Reference {
    /// The other pick as its view sees it.
    pub(super) fn of(seen: &Seen) -> Self {
        if let Seen::Line(a, b) = *seen
            && let Some(u) = unit2(sub2(b, a))
        {
            return Self::Edge(a, perp(u));
        }
        Self::Point(seen.point())
    }
}

pub(super) fn reference(view: &ViewAt<'_>, from: Option<P2>) -> Option<Reference> {
    if let Some([a, b]) = view.from_edge
        && let Some(u) = unit2(sub2(b, a))
    {
        return Some(Reference::Edge(a, perp(u)));
    }
    from.map(Reference::Point)
}

/// The directions (unit, view) square to the first pick's straight edge,
/// both ways: along them a second pick finds the near and the far tangent
/// points of circles, arcs and round faces (mitcad#4285). None without one.
pub(super) fn edge_normals(view: &ViewAt<'_>) -> Vec<P2> {
    match reference(view, None) {
        Some(Reference::Edge(_, n)) => vec![n, [-n[0], -n[1]]],
        _ => Vec::new(),
    }
}

pub(super) fn negated(d: P2) -> P2 {
    [-d[0], -d[1]]
}

/// The direction (unit, view) along which a round seen as `seen` has its far
/// tangent point from the reference (its near one the other way): the edge's
/// normal toward the round's centre; from a point, the line from it through
/// the centre (square to a round face's axis seen from the side). None for a
/// point at the centre.
fn far_direction(reference: &Reference, seen: &Seen) -> Option<P2> {
    let c = seen.point();
    match (reference, *seen) {
        (Reference::Edge(a, n), _) => Some(if dot2(*n, sub2(c, *a)) < 0.0 {
            negated(*n)
        } else {
            *n
        }),
        (Reference::Point(f), Seen::Axis { a, b, .. }) => {
            let n = perp(unit2(sub2(b, a))?);
            Some(if dot2(n, sub2(c, *f)) < 0.0 {
                negated(n)
            } else {
                n
            })
        }
        (Reference::Point(f), _) => unit2(sub2(c, *f)),
    }
}

/// A round picked whole (an edge's circle or arc, a round face, a
/// silhouette) as its extreme point along `d` (a direction of the view), the
/// pick keeping that direction in its body's coordinates, as
/// `extreme_candidates` makes them. A circle or an arc drawn in the view
/// (mitcad#6705) too, on the body its pick is on.
pub(super) fn extreme_pick<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    c: &Candidate,
    d: P2,
) -> Option<Candidate> {
    let spec = &view.placed.spec;
    let s = view
        .shown
        .iter()
        .find(|s| s.body == c.pick.body && s.path.as_slice() == c.pick.path())?;
    let found = extreme_found(doc, view, &c.pick, &c.found, d).ok()?;
    let transform = view.placing_of(s, &c.pick).transform;
    let toward = mitcad_vec3::unit(body_direction(&transform, silhouettes::in_plane(spec, d)))?;
    Some(Candidate {
        pick: ViewPick {
            extreme: Some(toward),
            ..c.pick.clone()
        },
        found,
        line: None,
    })
}

/// The point furthest along `d` (a direction of the view) of a round picked
/// whole (`pick`), which the view sees as `whole`.
pub(super) fn extreme_found<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
    whole: &Found,
    d: P2,
) -> Result<Found, String> {
    let spec = &view.placed.spec;
    if pick.outline.is_some() {
        let (p, depth) = doc.resolve_outline(view, pick)?.extreme(d);
        return Ok(Found {
            seen: Seen::Point(p),
            at: silhouettes::lift(spec, p, depth),
        });
    }
    let p = whole.seen.extreme(d);
    let shift = silhouettes::in_plane(spec, sub2(p, whole.seen.point()));
    Ok(Found {
        seen: Seen::Point(p),
        at: mitcad_vec3::add(whole.at, shift),
    })
}

/// What the right-click menu's choice picks at a sheet point (mitcad#4285):
/// the circle, arc or round face a click there finds, as its centre (as a
/// point is picked on it) or as its near or far tangent point against the
/// other pick (`against`; its side kept without one, mitcad#7829). None
/// with no round there.
pub(super) fn tangent_pick<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    at: P2,
    side: Tangent,
    against: Option<&Reference>,
) -> Result<Option<Candidate>, String> {
    let Some(c) = doc.pick_at(view, at, Want::Circle) else {
        return Ok(None);
    };
    let clicked = view.placed.map.view_point(at);
    tangent_side(doc, view, c, side, against, Some(clicked)).map(Some)
}

/// A round picked already (mitcad#5674: the Dimension tool's Type Tangent
/// Near or Tangent Far, and Re-attach's, when the round is the first pick
/// and the straight edge or the point it is taken against comes second):
/// the stored pick `c` as [`tangent_pick`] takes the round a click finds.
/// None for a pick that is no whole circle, arc or round face (an edge, a
/// point, a tangent point taken already). `clicked`: the view point it was
/// clicked at, where that is known.
pub(super) fn stored_tangent_pick<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    c: Candidate,
    side: Tangent,
    against: Option<&Reference>,
    clicked: Option<P2>,
) -> Result<Option<Candidate>, String> {
    if !super::whole(&c.pick.without_side()) || !c.found.seen.is_round() {
        return Ok(None);
    }
    tangent_side(doc, view, c, side, against, clicked).map(Some)
}

/// A round `c` as its centre, or as its tangent point nearest or furthest
/// from the other pick (`against`); without one, or with another round, the
/// round with its side kept ([`tangent_sides::kept`], mitcad#7829).
pub(super) fn tangent_side<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    mut c: Candidate,
    side: Tangent,
    against: Option<&Reference>,
    clicked: Option<P2>,
) -> Result<Candidate, String> {
    let near_or_far = match side {
        Tangent::Center => {
            c.pick.tangent = None;
            c.pick.point = Some(PickPoint::Center);
            c.found.seen = Seen::Point(c.found.seen.point());
            return Ok(c);
        }
        Tangent::Near => TangentSide::Near,
        Tangent::Far => TangentSide::Far,
    };
    let Some(reference) = against else {
        return tangent_sides::kept(view, c, near_or_far, clicked);
    };
    c.pick.tangent = None;
    let far = far_direction(reference, &c.found.seen).ok_or_else(|| {
        "the other pick lies at the center: the circle has no near or far side from it".to_owned()
    })?;
    let d = match near_or_far {
        TangentSide::Far => far,
        TangentSide::Near => negated(far),
    };
    extreme_pick(doc, view, &c, d)
        .ok_or_else(|| "the view sees no tangent point of the circle that way".to_owned())
}

/// The view direction (unit) of an extreme point's pick.
fn extreme_direction(view: &ViewAt<'_>, pick: &ViewPick) -> Option<P2> {
    let toward = pick.extreme?;
    let s = view.placement(pick.body, pick.path())?;
    let transform = view.placing_of(s, pick).transform;
    silhouettes::view_direction(&view.placed.spec, transform.apply_vector(toward))
}

/// Whether an extreme point's pick is the near or the far tangent point of
/// its round from the other pick (mitcad#4285: "Tangent near point of …" in
/// the pick list): its direction along the far direction one way or the
/// other. None for any other pick and without another pick.
pub(super) fn tangent_of<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
    from: Option<P2>,
) -> Option<Tangent> {
    let d = extreme_direction(view, pick)?;
    let reference = reference(view, from)?;
    let base = ViewPick {
        extreme: None,
        ..pick.clone()
    };
    let found = doc.resolve_found(view, &base).ok()?;
    if !found.seen.is_round() {
        return None;
    }
    let far = far_direction(&reference, &found.seen)?;
    let k = dot2(d, far);
    if k >= 1.0 - 1e-9 {
        Some(Tangent::Far)
    } else if k <= -1.0 + 1e-9 {
        Some(Tangent::Near)
    } else {
        None
    }
}

/// The direction for the distance from a straight edge to its tangent
/// point (mitcad#4285), independent of where the dimension is placed.
pub(super) fn tangent_along(
    view: &ViewAt<'_>,
    picks: &[ViewPick],
    found: &[Found],
) -> Option<Along> {
    if picks.len() != 2 || found.len() != 2 {
        return None;
    }
    [(0, 1), (1, 0)].into_iter().find_map(|(line, point)| {
        let Seen::Line(a, b) = found[line].seen else {
            return None;
        };
        let u = unit2(sub2(b, a))?;
        let d = extreme_direction(view, &picks[point])?;
        if dot2(d, u).abs() > 1e-6 {
            return None;
        }
        Some(if u[0].abs() <= 1e-9 {
            Along::Horizontal
        } else if u[1].abs() <= 1e-9 {
            Along::Vertical
        } else {
            Along::Aligned
        })
    })
}
