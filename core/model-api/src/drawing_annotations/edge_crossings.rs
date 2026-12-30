// SPDX-License-Identifier: MIT
//! Where two edges a drawing's view draws cross, as a point a dimension
//! measures from (mitcad#4626, cloud report #1827): a rectangle's side
//! where it meets a pipe's rim, two straight edges, a straight edge and a
//! circle or an arc, two circles or arcs.
//!
//! - The edges are as the view draws them: a straight edge as its line, a
//!   circle or an arc seen end on as itself and seen from the side as its
//!   line across; each over the extent the view shows of it (a section's
//!   what lies behind its plane, a detail's what lies in its circle). A
//!   circle seen at a slant (an ellipse) and a free-form edge take no
//!   crossing. A round face seen from the side takes them on its outlines
//!   (mitcad#7745), the lines the view draws at its radius either side of
//!   its axis: such a line is named by the face and its `side`.
//! - Each point where two of them meet is a crossing, or a touch where
//!   one only touches the other (a straight edge on a circle's tangent);
//!   lines that run along each other (parallel, overlapping, one circle
//!   on another) meet at no point of their own. A pick names its first
//!   edge whole and the second in its [`EdgeCrossing`], with which way the
//!   second crosses the first there and which of those points it is
//!   ([`numbered`]): two crossings of one pair are told apart, and when
//!   the picked one is gone the pick is broken in words, never taken for
//!   the other.
//! - Only a held press lists them (the pick list, `drawing_pick`'s
//!   `choices`), for a dimension's points ([`near`]): where both edges are
//!   drawn as visible lines there, the view sees the point, and no edge
//!   ends there (an ordinary corner stays the corner it is, so does one
//!   where a circle seen edge on or an outline ends). A plain click
//!   picks as before.
//! - The answer names it (`intersection`: what each edge is, the second's
//!   body) and shows both edges with the point ([`answer`]).

use std::f64::consts::TAU;

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{EdgeCrossing, PickPoint, Seen, ViewPick};
use mitcad_vec3::vec2::{
    add as add2, cross as cross2, distance as dist2, dot as dot2, norm as len2, perp,
    scale as mul2, sub as sub2, unit as unit2,
};
use serde_json::{Value, json};

use super::{
    Candidate, DrawingAnnotationsLocal, Found, ViewAt, line_ends, placed_curve, seam, silhouettes,
    whole,
};
use crate::prelude::DrawingFlatOps;

/// How near two curves pass to touch, and how far past its ends a point
/// of a curve may lie (view mm).
const TOUCH: f64 = 1e-6;

/// How near a crossing an edge's end is the corner it is (view mm): no
/// crossing of its own there.
const CORNER: f64 = 1e-6;

/// How far beside a crossing each edge is looked at for its visible line
/// (sheet mm).
const SHOWN_STEP: f64 = 0.5;

/// The most edges within a held press's reach whose crossings it lists.
const MOST_EDGES: usize = 16;

/// The most outlines of round faces within its reach that cross those.
const MOST_OUTLINES: usize = 8;

/// An edge as the view draws it (view mm).
#[derive(Debug, Clone, Copy)]
enum Curve2 {
    /// From its start to its end.
    Segment(P2, P2),
    /// Counter-clockwise from `start` by `sweep` (radians; a whole circle's
    /// a full turn).
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

impl Curve2 {
    /// Which way it runs at a point of it (unit), from its start.
    fn tangent(&self, p: P2) -> P2 {
        match *self {
            Self::Segment(a, b) => unit2(sub2(b, a)).unwrap_or([1.0, 0.0]),
            Self::Arc { center, .. } => unit2(perp(sub2(p, center))).unwrap_or([1.0, 0.0]),
        }
    }

    /// How far along it a point of it lies: a segment's fraction, an arc's
    /// angle from its start.
    fn along(&self, p: P2) -> f64 {
        match *self {
            Self::Segment(a, b) => {
                let d = sub2(b, a);
                dot2(sub2(p, a), d) / dot2(d, d).max(1e-24)
            }
            Self::Arc { center, start, .. } => {
                let d = sub2(p, center);
                (d[1].atan2(d[0]) - start).rem_euclid(TAU)
            }
        }
    }

    /// Whether a point of its line or circle lies on it, within `TOUCH`
    /// past its ends.
    fn spans(&self, p: P2) -> bool {
        match *self {
            Self::Segment(a, b) => {
                let length = len2(sub2(b, a));
                let t = self.along(p);
                length > 0.0 && t >= -TOUCH / length && t <= 1.0 + TOUCH / length
            }
            Self::Arc { radius, sweep, .. } => {
                if sweep >= TAU - 1e-9 {
                    return true;
                }
                let slack = TOUCH / radius.max(TOUCH);
                let t = self.along(p);
                t <= sweep + slack || t >= TAU - slack
            }
        }
    }

    /// The points `step` along it from a point of it either way, as far as
    /// it runs (none that way when the point is at its end there).
    fn beside(&self, p: P2, step: f64) -> [Option<P2>; 2] {
        match *self {
            Self::Segment(a, b) => {
                let length = len2(sub2(b, a));
                if length <= 0.0 {
                    return [None, None];
                }
                let t = self.along(p).clamp(0.0, 1.0);
                let dt = step / length;
                let at = |s: f64| add2(a, mul2(sub2(b, a), s));
                let back = (t - dt).max(0.0);
                let on = (t + dt).min(1.0);
                [
                    (t - back > dt / 4.0).then(|| at(back)),
                    (on - t > dt / 4.0).then(|| at(on)),
                ]
            }
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let whole = sweep >= TAU - 1e-9;
                let t = self.along(p);
                // Just past an end (within `TOUCH`): at that end.
                let t = if whole || t <= sweep {
                    t
                } else if t - sweep < TAU - t {
                    sweep
                } else {
                    0.0
                };
                let dt = step / radius.max(TOUCH);
                let (back, on) = if whole {
                    (t - dt, t + dt)
                } else {
                    ((t - dt).max(0.0), (t + dt).min(sweep))
                };
                let at = |s: f64| {
                    let angle = start + s;
                    add2(center, mul2([angle.cos(), angle.sin()], radius))
                };
                [
                    (t - back > dt / 4.0).then(|| at(back)),
                    (on - t > dt / 4.0).then(|| at(on)),
                ]
            }
        }
    }

    /// The hover's mark of it (sheet mm), as `drawing_pick` gives a line's,
    /// an arc's or a circle's.
    fn mark(&self, view: &ViewAt<'_>) -> Value {
        let map = &view.placed.map;
        match *self {
            Self::Segment(a, b) => json!({"line": [map.at(a), map.at(b)]}),
            Self::Arc {
                center,
                radius,
                sweep,
                ..
            } if sweep >= TAU - 1e-9 => {
                json!({"circle": {"center": map.at(center), "radius": radius * map.scale}})
            }
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => json!({"arc": {"center": map.at(center), "radius": radius * map.scale,
                                "start": start, "end": start + sweep}}),
        }
    }
}

/// A pick's edge or round face's outline as the view draws it: its curve,
/// what it is, and how the view sees it whole.
struct DrawnEdge {
    curve: Curve2,
    kind: Kind,
    found: Found,
}

/// What a line of a crossing is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A straight edge.
    Straight,
    /// A circle or an arc.
    Circle,
    /// A round face's outline seen from the side (mitcad#7745).
    Outline,
}

impl Kind {
    /// The word an answer gives it: an outline is a straight line of the
    /// view as an edge is.
    fn word(self) -> &'static str {
        match self {
            Self::Straight | Self::Outline => "edge",
            Self::Circle => "circle",
        }
    }
}

/// A point where two edges meet: where (view mm), which way the second
/// crosses the first ([`EdgeCrossing::sense`]) and how far along the first
/// it lies.
#[derive(Debug, Clone, Copy)]
struct Meeting {
    at: P2,
    sense: i8,
    along: f64,
}

/// Whether a pick is an edge picked whole: what a crossing is of. Not a
/// seam, which a view never draws.
fn edge_whole(pick: &ViewPick) -> bool {
    whole(pick)
        && !seam(pick)
        && pick.edge.is_some()
        && pick.face.is_none()
        && pick.on_face.is_none()
        && pick.on_cut.is_none()
        && pick.drawn.is_none()
        && pick.side.is_none()
        && pick.outline.is_none()
        && pick.bend.is_none()
        && pick.crossing.is_none()
}

/// The pick of a crossing's second edge, whole, or of its round face with
/// the side of its outline.
fn second_pick(first: &ViewPick, crossing: &EdgeCrossing) -> ViewPick {
    ViewPick {
        body: crossing.body,
        occurrence: crossing.occurrence.clone(),
        edge: crossing.edge.clone(),
        face: crossing.face.clone(),
        side: crossing.side,
        crossing: None,
        ..plain(first)
    }
}

/// A pick's edge whole (a round face with its side): no point, no crossing.
fn plain(pick: &ViewPick) -> ViewPick {
    ViewPick {
        point: None,
        crossing: None,
        ..pick.clone()
    }
}

/// An edge picked whole, or a round face's outline, as the view draws it;
/// why it takes no crossing in words.
fn drawn_edge<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Result<DrawnEdge, String> {
    if pick.face.is_some() {
        let ([a, b], found) = line_ends::outline(doc, view, pick)?;
        return Ok(DrawnEdge {
            curve: Curve2::Segment(a, b),
            kind: Kind::Outline,
            found,
        });
    }
    let edge = pick
        .edge
        .as_ref()
        .ok_or_else(|| "where two edges cross is picked by two edges".to_owned())?;
    let s = view
        .placement(pick.body, pick.path())
        .ok_or_else(|| "the view no longer shows the body of one of its edges".to_owned())?;
    let shape = doc.shown_shape(s)?;
    let curve = doc
        .kernel()
        .edge_geometry(&shape, edge)
        .map_err(|_| "one of its edges is gone".to_owned())?;
    let curve = placed_curve(&curve, &s.transform);
    let found = doc.resolve_found(view, pick)?;
    let curve2 = match (&curve, found.seen) {
        (CurveGeometry::Line { .. }, Seen::Line(a, b)) => Curve2::Segment(a, b),
        (
            CurveGeometry::Circle { .. },
            Seen::Circle {
                center,
                radius,
                end_on: true,
                arc,
                ..
            },
        ) => Curve2::Arc {
            center,
            radius,
            start: arc.map_or(0.0, |(start, _)| start),
            sweep: arc.map_or(TAU, |(start, end)| end - start),
        },
        (
            CurveGeometry::Circle { .. },
            Seen::Circle {
                center,
                radius,
                end_on: false,
                across,
                arc,
            },
        ) => {
            // Seen from the side: a line across.
            let (low, high) = arc.unwrap_or((-radius, radius));
            Curve2::Segment(
                add2(center, mul2(across, low)),
                add2(center, mul2(across, high)),
            )
        }
        (CurveGeometry::Circle { .. }, Seen::Ellipse(_)) => {
            return Err(
                "a circle or an arc seen at a slant is drawn as an ellipse: no point where \
                 it crosses another edge is measured to"
                    .to_owned(),
            );
        }
        (CurveGeometry::Line { .. } | CurveGeometry::Circle { .. }, _) => {
            return Err("one of its edges is seen end on, as a point".to_owned());
        }
        (CurveGeometry::Other { .. }, _) => {
            return Err(
                "only straight edges, circles and arcs are measured to where they cross".to_owned(),
            );
        }
    };
    Ok(DrawnEdge {
        curve: curve2,
        kind: if matches!(curve, CurveGeometry::Line { .. }) {
            Kind::Straight
        } else {
            Kind::Circle
        },
        found,
    })
}

/// The points of two lines or circles (each whole) where they meet, each
/// with whether it is a touch; none where they run along each other.
fn line_meetings(a: Curve2, b: Curve2) -> Vec<(P2, bool)> {
    match (a, b) {
        (Curve2::Segment(a1, b1), Curve2::Segment(a2, b2)) => {
            let (d1, d2) = (sub2(b1, a1), sub2(b2, a2));
            let denominator = cross2(d1, d2);
            if denominator.abs() <= 1e-12 * len2(d1) * len2(d2) {
                return Vec::new();
            }
            let t = cross2(sub2(a2, a1), d2) / denominator;
            vec![(add2(a1, mul2(d1, t)), false)]
        }
        (Curve2::Segment(a, b), Curve2::Arc { center, radius, .. })
        | (Curve2::Arc { center, radius, .. }, Curve2::Segment(a, b)) => {
            let Some(u) = unit2(sub2(b, a)) else {
                return Vec::new();
            };
            let foot = add2(a, mul2(u, dot2(sub2(center, a), u)));
            let off = dist2(foot, center);
            if off > radius + TOUCH {
                Vec::new()
            } else if (off - radius).abs() <= TOUCH {
                vec![(foot, true)]
            } else {
                let half = (radius * radius - off * off).max(0.0).sqrt();
                vec![
                    (add2(foot, mul2(u, -half)), false),
                    (add2(foot, mul2(u, half)), false),
                ]
            }
        }
        (
            Curve2::Arc {
                center: c1,
                radius: r1,
                ..
            },
            Curve2::Arc {
                center: c2,
                radius: r2,
                ..
            },
        ) => {
            let d = dist2(c1, c2);
            // One circle about the other's centre: on it, or apart.
            if d <= TOUCH {
                return Vec::new();
            }
            let e = mul2(sub2(c2, c1), 1.0 / d);
            if d > r1 + r2 + TOUCH || d < (r1 - r2).abs() - TOUCH {
                Vec::new()
            } else if (d - (r1 + r2)).abs() <= TOUCH {
                vec![(add2(c1, mul2(e, r1)), true)]
            } else if (d - (r1 - r2).abs()).abs() <= TOUCH {
                let way = if r1 > r2 { 1.0 } else { -1.0 };
                vec![(add2(c1, mul2(e, way * r1)), true)]
            } else {
                let along = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
                let height = (r1 * r1 - along * along).max(0.0).sqrt();
                let middle = add2(c1, mul2(e, along));
                vec![
                    (add2(middle, mul2(perp(e), height)), false),
                    (add2(middle, mul2(perp(e), -height)), false),
                ]
            }
        }
    }
}

/// The points where two edges as the view draws them meet, on both, in
/// order along the first; one point where both meet at it twice (lines
/// joined at their ends).
fn meetings(first: Curve2, second: Curve2) -> Vec<Meeting> {
    let mut out: Vec<Meeting> = Vec::new();
    for (at, touch) in line_meetings(first, second) {
        if !first.spans(at) || !second.spans(at) {
            continue;
        }
        if out.iter().any(|m| dist2(m.at, at) <= 10.0 * TOUCH) {
            continue;
        }
        let turn = cross2(first.tangent(at), second.tangent(at));
        let sense = if touch || turn.abs() <= 1e-12 {
            0
        } else if turn > 0.0 {
            1
        } else {
            -1
        };
        out.push(Meeting {
            at,
            sense,
            along: first.along(at),
        });
    }
    out.sort_by(|a, b| a.along.total_cmp(&b.along));
    out
}

/// Each meeting with its place among those of its sense along the first
/// edge ([`EdgeCrossing::index`]).
fn numbered(meetings: Vec<Meeting>) -> Vec<(Meeting, u32)> {
    let mut counts = [0u32; 3];
    meetings
        .into_iter()
        .map(|m| {
            let slot = usize::try_from(m.sense + 1).unwrap_or(1);
            let index = counts[slot];
            counts[slot] += 1;
            (m, index)
        })
        .collect()
}

/// The model point that stands for a crossing on the first edge: on a
/// straight edge between its ends' points (a view from an angle sees its
/// depth there), else in the view's plane through the edge's own point.
fn model_point<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    first: &ViewPick,
    edge: &DrawnEdge,
    p: P2,
) -> Vec3 {
    let spec = &view.placed.spec;
    if edge.kind == Kind::Straight {
        let end = |point: PickPoint| {
            doc.resolve_found(
                view,
                &ViewPick {
                    point: Some(point),
                    ..plain(first)
                },
            )
        };
        if let (Ok(s), Ok(e)) = (end(PickPoint::Start), end(PickPoint::End)) {
            let (s2, e2) = (s.seen.point(), e.seen.point());
            let d = sub2(e2, s2);
            if dot2(d, d) > 1e-24 {
                let t = dot2(sub2(p, s2), d) / dot2(d, d);
                return mitcad_vec3::add(s.at, mitcad_vec3::scale(super::sub3(e.at, s.at), t));
            }
        }
    }
    let seen = edge.found.seen.point();
    mitcad_vec3::add(edge.found.at, silhouettes::in_plane(spec, sub2(p, seen)))
}

/// Whether the view draws an edge as a visible line beside a point of it:
/// a step along it either way lies on one.
fn shown_at(view: &ViewAt<'_>, curve: &Curve2, p: P2) -> bool {
    let step = SHOWN_STEP / view.placed.map.scale;
    curve
        .beside(p, step)
        .into_iter()
        .flatten()
        .any(|q| view.on_visible(q))
}

/// The crossings within `within` (view mm) of a held press at `q` that its
/// pick list offers for a dimension's point: of the edges picked whole
/// among `candidates` and the round faces' outlines among `lines`
/// (mitcad#7745) within that reach, two at a time, where both are drawn as
/// visible lines, the view sees the point and no edge ends there.
pub(super) fn near<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    candidates: &[Candidate],
    lines: &line_ends::LinePoints,
    q: P2,
    within: f64,
) -> Vec<Candidate> {
    let mut edges: Vec<(ViewPick, DrawnEdge)> = Vec::new();
    for c in candidates {
        if edges.len() >= MOST_EDGES {
            break;
        }
        if !edge_whole(&c.pick) || c.found.seen.distance(q) > within {
            continue;
        }
        let pick = plain(&c.pick);
        if edges.iter().any(|(p, _)| *p == pick) {
            continue;
        }
        if let Ok(edge) = drawn_edge(doc, view, &pick) {
            edges.push((pick, edge));
        }
    }
    for c in lines.outlines_near(q, within).take(MOST_OUTLINES) {
        if let Ok(line) = drawn_edge(doc, view, &c.pick) {
            edges.push((c.pick.clone(), line));
        }
    }
    // The ends of edges: corners, which a click picks as they are.
    let mut corners: Vec<P2> = candidates
        .iter()
        .filter(|c| {
            matches!(c.pick.point, Some(PickPoint::Start | PickPoint::End))
                && c.pick.drawn.is_none()
        })
        .map(|c| c.found.seen.point())
        .collect();
    // So are those where a circle seen edge on or an outline ends.
    corners.extend(lines.corners(view, Some((q, within + CORNER))));
    // Two edges first: where an outline crosses one in the same place (an
    // edge along the outline), the edges' crossing is the one listed.
    let outlined =
        |a: &DrawnEdge, b: &DrawnEdge| a.kind == Kind::Outline || b.kind == Kind::Outline;
    let edges = edges.as_slice();
    let pairs = || {
        edges
            .iter()
            .enumerate()
            .flat_map(move |(i, first)| edges[i + 1..].iter().map(move |second| (first, second)))
    };
    let of_edges = pairs().filter(|((_, a), (_, b))| !outlined(a, b));
    let of_outlines = pairs().filter(|((_, a), (_, b))| outlined(a, b));
    let mut out: Vec<Candidate> = Vec::new();
    for ((first, a), (second, b)) in of_edges.chain(of_outlines) {
        for (m, index) in numbered(meetings(a.curve, b.curve)) {
            if dist2(m.at, q) > within
                || !view.sees(m.at)
                || corners.iter().any(|c| dist2(*c, m.at) <= CORNER)
                || !shown_at(view, &a.curve, m.at)
                || !shown_at(view, &b.curve, m.at)
                || (outlined(a, b)
                    && out
                        .iter()
                        .any(|c| dist2(c.found.seen.point(), m.at) <= CORNER))
            {
                continue;
            }
            let pick = ViewPick {
                crossing: Some(Box::new(EdgeCrossing {
                    body: second.body,
                    occurrence: second.occurrence.clone(),
                    edge: second.edge.clone(),
                    face: second.face.clone(),
                    side: second.side,
                    sense: m.sense,
                    index,
                })),
                ..first.clone()
            };
            out.push(Candidate {
                found: Found {
                    seen: Seen::Point(m.at),
                    at: model_point(doc, view, first, a, m.at),
                },
                pick,
                line: None,
            });
        }
    }
    out
}

/// Where a pick's two edges cross now (mitcad#4626): the point of its
/// sense and index among their meetings as the view draws them; broken in
/// words when they no longer meet so.
pub(super) fn resolve<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Result<Found, String> {
    let crossing = pick
        .crossing
        .as_deref()
        .ok_or_else(|| "the pick is not where two edges cross".to_owned())?;
    pick.check_crossing()?;
    let first = plain(pick);
    let second = second_pick(pick, crossing);
    let a = drawn_edge(doc, view, &first)?;
    let b = drawn_edge(doc, view, &second)?;
    let (m, _) = numbered(meetings(a.curve, b.curve))
        .into_iter()
        .find(|(m, index)| m.sense == crossing.sense && *index == crossing.index)
        .ok_or_else(|| {
            if crossing.sense == 0 {
                "the two edges no longer touch where it was picked".to_owned()
            } else {
                "the two edges no longer cross where it was picked".to_owned()
            }
        })?;
    Ok(Found {
        seen: Seen::Point(m.at),
        at: model_point(doc, view, &first, &a, m.at),
    })
}

/// What `drawing_pick`'s answer tells of a crossing for its words
/// (`intersection`: `first` and `second`, each `edge` for a straight edge
/// or a round face's outline and `circle` for a circle or an arc;
/// `one_body` when both are of one body in one occurrence; `second_name`,
/// the second's body as the view shows it), and the marks of its two edges
/// for the hover. None for a pick of no crossing.
pub(super) fn answer<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Option<(Value, Vec<Value>)> {
    let crossing = pick.crossing.as_deref()?;
    let first = plain(pick);
    let second = second_pick(pick, crossing);
    let a = drawn_edge(doc, view, &first).ok()?;
    let b = drawn_edge(doc, view, &second).ok()?;
    let mut words = json!({
        "first": a.kind.word(),
        "second": b.kind.word(),
        "one_body": crossing.body == pick.body && crossing.path() == pick.path(),
    });
    if let Some(s) = view
        .shown
        .iter()
        .find(|s| s.body == crossing.body && s.path.as_slice() == crossing.path())
    {
        words["second_name"] = json!(s.name);
    }
    Some((words, vec![a.curve.mark(view), b.curve.mark(view)]))
}

#[cfg(test)]
mod tests {
    use super::{Curve2, meetings, numbered};
    use std::f64::consts::{FRAC_PI_2, PI, TAU};

    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    fn circle(center: [f64; 2], radius: f64) -> Curve2 {
        Curve2::Arc {
            center,
            radius,
            start: 0.0,
            sweep: TAU,
        }
    }

    /// Two straight lines cross once; parallel ones and ones that overlap
    /// along each other never; one that stops short does not reach.
    #[test]
    fn straight_lines_cross_once_and_overlaps_never() {
        let across = Curve2::Segment([0.0, 0.0], [10.0, 0.0]);
        let up = Curve2::Segment([4.0, -3.0], [4.0, 3.0]);
        let found = meetings(across, up);
        assert_eq!(found.len(), 1);
        assert!(near(found[0].at, [4.0, 0.0]));
        assert_eq!(found[0].sense, 1);
        // The other way up: the other sense.
        let down = Curve2::Segment([4.0, 3.0], [4.0, -3.0]);
        assert_eq!(meetings(across, down)[0].sense, -1);
        let parallel = Curve2::Segment([0.0, 1.0], [10.0, 1.0]);
        assert!(meetings(across, parallel).is_empty());
        let overlap = Curve2::Segment([5.0, 0.0], [15.0, 0.0]);
        assert!(meetings(across, overlap).is_empty());
        let short = Curve2::Segment([4.0, 1.0], [4.0, 3.0]);
        assert!(meetings(across, short).is_empty());
    }

    /// A line through a circle crosses it twice, the two told apart by
    /// their senses; a tangent line touches it once; a line that ends inside
    /// crosses once.
    #[test]
    fn a_line_crosses_a_circle_twice_or_touches_it() {
        let rim = circle([0.0, 0.0], 5.0);
        let line = Curve2::Segment([-10.0, 3.0], [10.0, 3.0]);
        let found = numbered(meetings(line, rim));
        assert_eq!(found.len(), 2);
        assert!(near(found[0].0.at, [-4.0, 3.0]));
        assert!(near(found[1].0.at, [4.0, 3.0]));
        assert_ne!(found[0].0.sense, found[1].0.sense);
        assert!(found.iter().all(|(m, index)| m.sense != 0 && *index == 0));
        let tangent = Curve2::Segment([-10.0, 5.0], [10.0, 5.0]);
        let touch = meetings(tangent, rim);
        assert_eq!(touch.len(), 1);
        assert!(near(touch[0].at, [0.0, 5.0]));
        assert_eq!(touch[0].sense, 0);
        let half = Curve2::Segment([0.0, 3.0], [10.0, 3.0]);
        assert_eq!(meetings(half, rim).len(), 1);
        // On an arc of its upper half only: the line below misses it.
        let upper = Curve2::Arc {
            center: [0.0, 0.0],
            radius: 5.0,
            start: 0.0,
            sweep: PI,
        };
        let below = Curve2::Segment([-10.0, -3.0], [10.0, -3.0]);
        assert!(meetings(below, upper).is_empty());
        assert_eq!(meetings(line, upper).len(), 2);
    }

    /// Two circles cross twice or touch once; one on the other, or one
    /// about the other's centre, never.
    #[test]
    fn two_circles_cross_twice_or_touch_once() {
        let a = circle([0.0, 0.0], 5.0);
        let b = circle([8.0, 0.0], 5.0);
        let found = numbered(meetings(a, b));
        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|(m, _)| near(m.at, [4.0, 3.0])));
        assert!(found.iter().any(|(m, _)| near(m.at, [4.0, -3.0])));
        assert_ne!(found[0].0.sense, found[1].0.sense);
        let outside = circle([10.0, 0.0], 5.0);
        let touch = meetings(a, outside);
        assert_eq!(touch.len(), 1);
        assert!(near(touch[0].at, [5.0, 0.0]));
        assert_eq!(touch[0].sense, 0);
        let inside = circle([2.0, 0.0], 3.0);
        let inner = meetings(a, inside);
        assert_eq!(inner.len(), 1);
        assert!(near(inner[0].at, [5.0, 0.0]));
        assert!(meetings(a, a).is_empty());
        assert!(meetings(a, circle([0.0, 0.0], 3.0)).is_empty());
        // Arcs of them over a quarter each that do not reach the crossing.
        let quarter = Curve2::Arc {
            center: [0.0, 0.0],
            radius: 5.0,
            start: FRAC_PI_2,
            sweep: FRAC_PI_2,
        };
        assert!(meetings(quarter, b).is_empty());
    }

    /// The points beside a crossing stay on the edge: a step either way
    /// in its middle, one way at its end.
    #[test]
    fn beside_a_point_stays_on_the_edge() {
        let line = Curve2::Segment([0.0, 0.0], [10.0, 0.0]);
        let [back, on] = line.beside([5.0, 0.0], 1.0);
        assert!(near(back.unwrap(), [4.0, 0.0]) && near(on.unwrap(), [6.0, 0.0]));
        let [back, on] = line.beside([10.0, 0.0], 1.0);
        assert!(near(back.unwrap(), [9.0, 0.0]) && on.is_none());
        let rim = circle([0.0, 0.0], 5.0);
        let [back, on] = rim.beside([5.0, 0.0], 5.0 * 0.1);
        let (back, on) = (back.unwrap(), on.unwrap());
        assert!((back[0].hypot(back[1]) - 5.0).abs() < 1e-9 && back[1] < 0.0);
        assert!((on[0].hypot(on[1]) - 5.0).abs() < 1e-9 && on[1] > 0.0);
    }
}
