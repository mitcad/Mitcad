// SPDX-License-Identifier: MIT
//! The ends and the middles of the straight lines a view draws for round
//! geometry (mitcad#7745, GitHub mitcad/Mitcad#2067): a circle or an arc
//! seen edge on, and a round face's outlines seen from the side. No vertex
//! of the model lies at such an end (the top of a rounded plate seen from
//! its side, a turned part's corners), and yet the sheet shows a corner
//! there as sharp as any other.
//!
//! - Each end is a point a click picks as a corner, for whatever takes the
//!   corners of straight edges ([`LinePoints::offered`]), and each middle a
//!   point a drawn item snaps to, as a straight edge's middle is. Both are
//!   kept as the pick's `extreme` direction, so they follow the model: the
//!   end furthest along the line, its middle square to it
//!   ([`Seen::extreme`]). An end that is the arc's own start or end stays
//!   that; where an edge's line and a face's outline end in one place, the
//!   edge's is the pick; where another point of the model lies, that point.
//! - A round face draws an outline only on a side it reaches round to
//!   ([`reached`]): a plate's rounded top has none below its axis.
//! - A click takes an end only where the view draws the corner
//!   ([`drawn_end`]): its line drawn up to it, and there either ending or
//!   met by another line. A hidden hole's rim lies on the plate's own edge
//!   and shows no corner on it.
//! - Close to the corner the corner comes first, farther along the line the
//!   circle or the round face ([`LinePoints::offered`]), as beside a corner
//!   on a circle seen edge on (mitcad#7653).
//! - A round face's outlines cross other lines as edges do
//!   ([`LinePoints::outlines_near`], [`outline`]): `edge_crossings` lists
//!   those points.

use std::f64::consts::TAU;

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::drawing::ViewEdge;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::annotate::{self, BodyGeometry, RoundFace, Seen, ViewPick, Want};
use mitcad_model_drawing::{P2, ViewCurve, ViewSpline};
use mitcad_vec3::vec2::{
    add as add2, cross as cross2, distance as dist2, dot as dot2, perp, scale as mul2, sub as sub2,
    unit as unit2,
};

use super::{
    CORNER_SHARE, Candidate, DrawingAnnotationsOps, Found, OnLeg, PICK_TIE, VISIBLE_NEAR, ViewAt,
    body_direction, cross_holes, pick_cache, placed_curve, seen_round, silhouettes, whole,
};

/// How near two points of a view are one place (view mm).
const SAME: f64 = 1e-6;

/// How far beside an end its line is looked at (sheet mm).
const STEP: f64 = 0.5;

/// How far a drawn line turns from another to run across it, as the sine of
/// the angle between them.
const ACROSS: f64 = 0.02;

/// An end of a line a view draws for round geometry.
#[derive(Debug, Clone)]
struct LineEnd {
    /// The end as a pick.
    end: Candidate,
    /// The line's other end (view mm).
    other: P2,
    /// The axis of the round face whose outline ends there.
    axis: Option<[P2; 2]>,
}

/// The ends and the middles of the straight lines a view draws for circles,
/// arcs and round faces, and the round faces' outlines.
#[derive(Debug, Clone, Default)]
pub(super) struct LinePoints {
    ends: Vec<LineEnd>,
    /// Each middle, with the axis of the round face it is of.
    middles: Vec<(Candidate, Option<[P2; 2]>)>,
    /// Each outline as the first pick of a crossing names it (the face with
    /// its `side`), seen as its line.
    outlines: Vec<Candidate>,
}

/// The point of `base` (picked whole) furthest along `d` (a unit direction
/// of the view) as a pick of its own; None where the view does not show it.
fn extreme_of(
    view: &ViewAt<'_>,
    placing: &OnLeg<'_>,
    base: &Candidate,
    d: P2,
) -> Option<Candidate> {
    let spec = &view.placed.spec;
    let p = base.found.seen.extreme(d);
    let shift = silhouettes::in_plane(spec, sub2(p, base.found.seen.point()));
    let at = mitcad_vec3::add(base.found.at, shift);
    if !view.sees(p) || !placing.shows(view, at) {
        return None;
    }
    let direction = body_direction(&placing.transform, silhouettes::in_plane(spec, d));
    Some(Candidate {
        pick: ViewPick {
            extreme: Some(mitcad_vec3::unit(direction)?),
            ..base.pick.clone()
        },
        found: Found {
            seen: Seen::Point(p),
            at,
        },
        line: None,
    })
}

/// A round face's two outlines as the view sees it from the side, each with
/// its side of the axis (unit); None for anything else.
fn outlines_of(seen: &Seen) -> Option<[(P2, [P2; 2]); 2]> {
    let Seen::Axis { a, b, radius } = *seen else {
        return None;
    };
    let n = perp(unit2(sub2(b, a))?);
    Some([1.0, -1.0].map(|k| {
        let side = mul2(n, k);
        let off = mul2(side, radius);
        (side, [add2(a, off), add2(b, off)])
    }))
}

/// The straight lines a view draws for round geometry picked whole: a
/// circle's or an arc's seen edge on, a round face's outlines.
fn lines_of(seen: &Seen) -> Vec<[P2; 2]> {
    match (seen.edge_on_line(), outlines_of(seen)) {
        (Some(line), _) => vec![line],
        (None, Some(sides)) => sides.map(|(_, line)| line).to_vec(),
        (None, None) => Vec::new(),
    }
}

/// On which of `sides` (unit directions of the view square to its axis) a
/// round face reaches round to its outline: by the circles and arcs that
/// bound it as the view sees them edge on, and where a curve that is no
/// circle bounds it (a cross hole) by the turn its edges' points cover.
fn reached(
    view: &ViewAt<'_>,
    geometry: &BodyGeometry,
    face: &RoundFace,
    placing: &OnLeg<'_>,
    sides: [P2; 2],
) -> [bool; 2] {
    let spec = &view.placed.spec;
    let mut out = [false; 2];
    let tolerance = 1e-6 * face.radius.max(1.0);
    for (name, curve) in &geometry.edges {
        let CurveGeometry::Circle { radius, .. } = curve else {
            continue;
        };
        let bounds = name
            .faces()
            .iter()
            .any(|f| *f == face.face || face.names.contains(f));
        if !bounds || (radius - face.radius).abs() > tolerance {
            continue;
        }
        let seen = annotate::seen_curve(
            &placed_curve(curve, &placing.transform),
            None,
            |p| spec.project(p),
            spec.toward_eye,
        );
        let Ok(seen) = seen else {
            continue;
        };
        for p in seen.edge_on_line().into_iter().flatten() {
            for (side, on) in sides.iter().zip(&mut out) {
                *on |= dot2(sub2(p, seen.point()), *side) >= face.radius - tolerance;
            }
        }
    }
    if let Some((points, seam)) = cross_holes::curved_ends(geometry, face) {
        if seam {
            return [true; 2];
        }
        for (side, on) in sides.iter().zip(&mut out) {
            let toward = body_direction(&placing.transform, silhouettes::in_plane(spec, *side));
            *on |= turns_past(face, &points, toward);
        }
    }
    out
}

/// Whether a round face passes the direction `toward` from its axis (its
/// body's coordinates), by points along its edges: one lies there, or the
/// gap between the points either side is not the widest, which the face
/// leaves open (as `cross_holes::turn_round` takes it).
fn turns_past(face: &RoundFace, points: &[Vec3], toward: Vec3) -> bool {
    const THERE: f64 = 1e-6;
    let square = mitcad_vec3::cross(face.axis, toward);
    // Each point's angle from the direction, from 0 to a whole turn.
    let mut angles: Vec<f64> = points
        .iter()
        .map(|p| {
            let d = mitcad_vec3::sub(*p, face.origin);
            mitcad_vec3::dot(d, square)
                .atan2(mitcad_vec3::dot(d, toward))
                .rem_euclid(TAU)
        })
        .collect();
    angles.sort_by(f64::total_cmp);
    let (Some(first), Some(last)) = (angles.first(), angles.last()) else {
        return false;
    };
    // The gap the direction lies in, over the turn's end.
    let here = first + TAU - last;
    let widest = angles.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    *first <= THERE || TAU - last <= THERE || here < widest - THERE
}

impl LinePoints {
    /// Adds those of an edge: `made` its candidates in one place the view
    /// draws it, whole and by its points.
    pub(super) fn add_edge(&mut self, view: &ViewAt<'_>, placing: &OnLeg<'_>, made: &[Candidate]) {
        let Some(base) = made.iter().find(|c| whole(&c.pick)) else {
            return;
        };
        let Some([low, high]) = base.found.seen.edge_on_line() else {
            return;
        };
        let along = sub2(high, low);
        let Some(u) = unit2(along).filter(|_| dist2(low, high) > SAME) else {
            return;
        };
        // The edge's own points there stay what they are.
        let own = |p: P2| {
            made.iter()
                .any(|c| !whole(&c.pick) && dist2(c.found.seen.point(), p) <= SAME)
        };
        for (d, p, other) in [(u, high, low), (mul2(u, -1.0), low, high)] {
            if !own(p)
                && let Some(end) = extreme_of(view, placing, base, d)
            {
                self.ends.push(LineEnd {
                    end,
                    other,
                    axis: None,
                });
            }
        }
        if !own(mul2(add2(low, high), 0.5))
            && let Some(middle) = extreme_of(view, placing, base, perp(u))
        {
            self.middles.push((middle, None));
        }
    }

    /// How many ends are made so far: where a body's start.
    pub(super) fn count(&self) -> usize {
        self.ends.len()
    }

    /// The places of the ends from `from` on, its edges' lines'.
    pub(super) fn places(&self, from: usize) -> pick_cache::PointCells {
        let mut cells = pick_cache::PointCells::default();
        for (i, e) in self.ends.iter().enumerate().skip(from) {
            cells.add(i, e.end.found.seen.point());
        }
        cells
    }

    /// Adds those of a round face `base` (picked whole, seen from the side)
    /// on each side it reaches round to; no end where one of its body's
    /// edges' lines (`edges`) ends.
    pub(super) fn add_round(
        &mut self,
        view: &ViewAt<'_>,
        geometry: &BodyGeometry,
        face: &RoundFace,
        placing: &OnLeg<'_>,
        base: &Candidate,
        edges: &pick_cache::PointCells,
    ) {
        let (Seen::Axis { a, b, .. }, Some(sides)) =
            (base.found.seen, outlines_of(&base.found.seen))
        else {
            return;
        };
        let Some(u) = unit2(sub2(b, a)) else {
            return;
        };
        let spec = &view.placed.spec;
        let on = reached(view, geometry, face, placing, sides.map(|(side, _)| side));
        for ((side, [from, to]), _) in sides.into_iter().zip(on).filter(|(_, on)| *on) {
            for (way, p, other) in [(u, to, from), (mul2(u, -1.0), from, to)] {
                let taken = edges
                    .near(p)
                    .any(|i| dist2(self.ends[i].end.found.seen.point(), p) <= SAME);
                if !taken
                    && let Some(d) = unit2(add2(side, way))
                    && let Some(end) = extreme_of(view, placing, base, d)
                {
                    self.ends.push(LineEnd {
                        end,
                        other,
                        axis: Some([a, b]),
                    });
                }
            }
            if let Some(middle) = extreme_of(view, placing, base, side) {
                self.middles.push((middle, Some([a, b])));
            }
            let toward = body_direction(&placing.transform, silhouettes::in_plane(spec, side));
            if let Some(toward) = mitcad_vec3::unit(toward) {
                let shift = silhouettes::in_plane(spec, sub2(from, a));
                self.outlines.push(Candidate {
                    pick: ViewPick {
                        side: Some(toward),
                        ..base.pick.clone()
                    },
                    found: Found {
                        seen: Seen::Line(from, to),
                        at: mitcad_vec3::add(base.found.at, shift),
                    },
                    line: None,
                });
            }
        }
    }

    /// The points a click (`held`: a press held still, for its list) at the
    /// view point `q` may take for `want`, besides `candidates`: the ends
    /// within reach that the view draws as corners, and for a snap every end
    /// and middle within reach. None where one of `candidates` is a point
    /// already (for a list, one of the same body), but for a round face's
    /// extreme point, which an edge's end stands for ([`gives_way`]).
    pub(super) fn offered(
        &self,
        view: &ViewAt<'_>,
        candidates: &[Candidate],
        want: Want,
        q: P2,
        held: bool,
    ) -> Vec<Candidate> {
        let snap = want == Want::Snap;
        if !snap
            && !matches!(
                want,
                Want::Any | Want::Dimension | Want::Datum | Want::Point
            )
        {
            return Vec::new();
        }
        let scale = view.placed.map.scale;
        let within = if snap || want == Want::Point {
            annotate::POINT_REACH.max(annotate::PICK_REACH) / scale
        } else {
            annotate::POINT_REACH / scale
        };
        let taken = |c: &Candidate| {
            let p = c.found.seen.point();
            candidates.iter().any(|o| {
                !whole(&o.pick)
                    && matches!(o.found.seen, Seen::Point(_))
                    && dist2(o.found.seen.point(), p) <= SAME
                    && (!held || same_body(o, c))
                    && !gives_way(o, c)
            })
        };
        // A snap nearer a round face's axis goes onto that centre line, not
        // to a small hole's outline beside it.
        let on_axis = |axis: &Option<[P2; 2]>, p: P2| {
            axis.is_some_and(|[a, b]| annotate::segment_distance(q, a, b) < dist2(q, p))
        };
        let mut out: Vec<Candidate> = Vec::new();
        for e in &self.ends {
            let p = e.end.found.seen.point();
            if dist2(p, q) > within {
                continue;
            }
            let takes = if snap {
                !on_axis(&e.axis, p)
            } else {
                drawn_end(view, e) && (held || comes_first(candidates, p, q, scale, within))
            };
            if takes && !taken(&e.end) {
                out.push(e.end.clone());
            }
        }
        if snap {
            for (middle, axis) in &self.middles {
                let p = middle.found.seen.point();
                if dist2(p, q) <= within && !on_axis(axis, p) && !taken(middle) {
                    out.push(middle.clone());
                }
            }
        }
        out
    }

    /// The round faces' outlines within `within` (view mm) of `q`.
    pub(super) fn outlines_near(&self, q: P2, within: f64) -> impl Iterator<Item = &Candidate> {
        self.outlines
            .iter()
            .filter(move |c| c.found.seen.distance(q) <= within)
    }

    /// The ends the view draws as corners within `within` (view mm) of `q`;
    /// all of them without it.
    pub(super) fn corners(&self, view: &ViewAt<'_>, near: Option<(P2, f64)>) -> Vec<P2> {
        self.ends
            .iter()
            .filter(|e| {
                near.is_none_or(|(q, within)| dist2(e.end.found.seen.point(), q) <= within)
                    && drawn_end(view, e)
            })
            .map(|e| e.end.found.seen.point())
            .collect()
    }
}

/// Whether two picks are of one body in one occurrence.
fn same_body(a: &Candidate, b: &Candidate) -> bool {
    a.pick.body == b.pick.body && a.pick.path() == b.pick.path()
}

/// Whether `c` is a round face's extreme point (the corner of its outline
/// furthest from a dimension's first pick) where the line of an edge of its
/// body ends (`end`): one place is one pick, the edge's.
pub(super) fn gives_way(c: &Candidate, end: &Candidate) -> bool {
    c.pick.extreme.is_some()
        && c.pick.face.is_some()
        && c.pick.outline.is_none()
        && c.pick.drawn.is_none()
        && end.pick.edge.is_some()
        && same_body(c, end)
        && dist2(c.found.seen.point(), end.found.seen.point()) <= SAME
}

/// Whether a click at `q` takes the end `p` of a line drawn for round
/// geometry rather than the circle or the round face whose line it is: as
/// near as that line (within a click's tie), or within
/// [`CORNER_SHARE`] of the shortest such line from the end past the click,
/// so that the rest of the line picks the circle or the face (mitcad#7653).
/// `most`: how far the end reaches (view mm).
fn comes_first(candidates: &[Candidate], p: P2, q: P2, scale: f64, most: f64) -> bool {
    let near = VISIBLE_NEAR / scale;
    let away = dist2(p, q);
    let mut reach = most;
    let mut nearest = f64::INFINITY;
    for [a, b] in candidates
        .iter()
        .filter(|c| whole(&c.pick))
        .flat_map(|c| lines_of(&c.found.seen))
    {
        if annotate::segment_distance(p, a, b) > near {
            continue;
        }
        let foot = Seen::Line(a, b).nearest(q);
        nearest = nearest.min(dist2(foot, q));
        let toward = sub2(foot, p);
        // It ends there, on the click's other side.
        if dist2(foot, p) <= near {
            continue;
        }
        let end = if dot2(sub2(b, p), toward) > 0.0 { b } else { a };
        reach = reach.min(dist2(end, p) * CORNER_SHARE);
    }
    away <= nearest + PICK_TIE / scale || away <= reach
}

/// Whether the view draws an end of a line as a corner: the line itself
/// drawn up to it, and there either no line runs on or another one crosses.
fn drawn_end(view: &ViewAt<'_>, e: &LineEnd) -> bool {
    let p = e.end.found.seen.point();
    let Some(u) = unit2(sub2(p, e.other)) else {
        return false;
    };
    let near = VISIBLE_NEAR / view.placed.map.scale;
    let step = STEP / view.placed.map.scale;
    let back = step.min(dist2(p, e.other) / 2.0);
    view.on_drawn_within(sub2(p, mul2(u, back)), near)
        && (!view.on_drawn_within(add2(p, mul2(u, step)), near) || view.draws_across(p, near, u))
}

/// Whether a drawn line within `near` of `p` runs there across `u` (unit).
pub(super) fn runs_across(edge: &ViewEdge, p: P2, near: f64, u: P2) -> bool {
    match &edge.curve {
        ViewCurve::Line(a, b) => segment_across(*a, *b, u),
        ViewCurve::Arc { center, .. } => {
            unit2(sub2(p, *center)).is_some_and(|r| dot2(r, u).abs() > ACROSS)
        }
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            points.windows(2).any(|w| {
                annotate::segment_distance(p, w[0], w[1]) <= near && segment_across(w[0], w[1], u)
            })
        }
    }
}

/// Whether the line from `a` to `b` runs across `u` (unit).
pub(super) fn segment_across(a: P2, b: P2, u: P2) -> bool {
    unit2(sub2(b, a)).is_some_and(|d| cross2(d, u).abs() > ACROSS)
}

/// What an extreme point `p` of `seen` (picked whole) is on a line the view
/// draws for round geometry, as `drawing_pick` names it: `corner` at an end
/// of the line, `middle` in its middle.
pub(super) fn point_name(seen: &Seen, p: P2) -> Option<&'static str> {
    let lines = lines_of(seen);
    if lines.iter().flatten().any(|end| dist2(*end, p) <= SAME) {
        Some("corner")
    } else if lines
        .iter()
        .any(|[a, b]| dist2(mul2(add2(*a, *b), 0.5), p) <= SAME)
    {
        Some("middle")
    } else {
        None
    }
}

/// A round face's outline on the side of its axis a crossing's pick names
/// (`face` and `side`), as the view sees it now: its line's ends and how it
/// is found. An error in words when the view no longer draws it.
pub(super) fn outline<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Result<([P2; 2], Found), String> {
    let (Some(face), Some(side)) = (&pick.face, pick.side) else {
        return Err("a round face's outline is picked by the face and its side".to_owned());
    };
    let s = view
        .placement(pick.body, pick.path())
        .ok_or_else(|| "the view no longer shows the body of one of its edges".to_owned())?;
    let geometry = doc.shown_geometry(s)?;
    let round = geometry
        .cylinder(face)
        .ok_or_else(|| "one of its round faces is gone".to_owned())?;
    let spec = &view.placed.spec;
    for placing in view.placings_for(s, pick) {
        let Some((found, _)) = seen_round(view, &geometry, round, &placing) else {
            continue;
        };
        let (Seen::Axis { a, .. }, Some(sides)) = (found.seen, outlines_of(&found.seen)) else {
            continue;
        };
        let Some(toward) = silhouettes::view_direction(spec, placing.transform.apply_vector(side))
        else {
            continue;
        };
        let on = reached(
            view,
            &geometry,
            round,
            &placing,
            sides.map(|(side, _)| side),
        );
        if let Some(((_, [from, to]), _)) = sides
            .into_iter()
            .zip(on)
            .find(|((side, _), on)| *on && dot2(*side, toward) > SAME)
        {
            let shift = silhouettes::in_plane(spec, sub2(from, a));
            return Ok((
                [from, to],
                Found {
                    seen: Seen::Line(from, to),
                    at: mitcad_vec3::add(found.at, shift),
                },
            ));
        }
    }
    Err("the view no longer draws the outline of the round face it was picked on".to_owned())
}
