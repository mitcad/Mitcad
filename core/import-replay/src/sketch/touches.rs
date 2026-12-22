// SPDX-License-Identifier: MIT
//! Touches of an imported sketch's curves that the file's numbers hold and
//! none of its constraints does (mitcad#4168).
//!
//! A sketch's sizes can put a circle on a line, or a curve's end on another
//! curve, without a constraint that says so: the file's numbers keep the
//! touch to their last digits, and the sketch's regions part there (a
//! circle touching a line from one side parts the area beside it into the
//! part above the touch and the part below). A solve that moves the points
//! by micrometres, within the import's geometric tolerance (mitcad#224;
//! a line tangent to an arc by a double root, which the solver meets only
//! to a few micrometres), lifts the circle off the line, and the two
//! regions become one: the bodies made of them have other faces. A line
//! that ends where it touches an arc's circle, at the arc's end, without a
//! tangency that says so (its sizes hold it 2 mm off a line tangent to a
//! concentric circle), is the double root itself: a solve leaves it
//! crossing the arc, closing a region the file's sketch has not. Where
//! such a solve changes the file's regions, the import solves the sketch
//! again with the touches it lost held: a tangency for a circle or an arc
//! that touches a line or another circle or arc where both are (their ends
//! included), a coincidence for a curve's end on another curve between its
//! ends. The smooth joins among them (a line or arc running on into an arc
//! or circle at its end) are held from the first solve on: a solve meets them
//! only as double roots and moves the rest of the sketch on the way
//! (mitcad#4391).
//!
//! Two curves can also end at one place without a constraint that joins
//! their ends: two lines of one side drawn apart, the second starting where
//! the first ends. A solve that moves one of them by micrometres (its sizes
//! follow a projection of a converted round that lies a few micrometres off
//! the file's) leaves the other where it was: the sketch's regions stay, but
//! the side's two faces come apart by the move and no longer join into one
//! (mitcad#5072: a backplate's side of 22 mm as two faces 5e-6 mm apart).
//! Such ends are held together by a coincidence: the import solves the
//! sketch again with those the solve parted held, and keeps the first solve
//! where that one does not solve or moves the sketch farther than the first
//! by more than [`ENDS_MOVE`] (a hook's sketch whose six such ends held
//! moved a point by 4.0e-3 mm, and a later extrusion's profile passed
//! beside its target).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mitcad_model::EntityUid;
use mitcad_model::sketch::geometry::Curve2;
use serde_json::{Value, json};

use crate::snap;
use crate::snap::grid::Grid;

/// How much (mm) wider than the distances they stand for the boxes are
/// taken that [`implied`] looks for touches within (mitcad#5880): a
/// curve's box is its exact bounds up to rounding.
const BOX_SLACK: f64 = 1e-3;

/// How near (mm) two curves of the file's numbers lie for them to touch:
/// the smallest tolerance of the sketch's regions (`sketch/src/regions.rs`,
/// `FLOOR`), so that a touch held here is one the file's regions have.
pub(crate) const TOUCH: f64 = 1e-6;

/// How much farther (mm) than the first solve a solve with curve ends held
/// together may move the sketch for it to be kept (mitcad#5072): holding
/// two ends the first solve parted by micrometres moves them by as much.
pub(crate) const ENDS_MOVE: f64 = 1e-5;

/// How far (mm) from a curve's end a touch must lie to be between its
/// ends: a touch at an end is a join, which the file holds with its own
/// constraints where it means one.
const FROM_END: f64 = 1e-4;

/// The constraints that hold the touches of `entities` (the file's
/// numbers) that no constraint of `constraints` holds, numbered from
/// `first` (`k<first>`, `k<first + 1>`…): tangencies of circles and arcs
/// with lines and with each other where both curves are, then
/// coincidences of the curves' ends with other curves between theirs, then
/// coincidences of curves' ends that lie at one place ([`is_ends`]).
/// Construction curves bound no region and are left out.
pub(crate) fn implied(entities: &[Value], constraints: &[Value], first: usize) -> Vec<Value> {
    let at: HashMap<&str, [f64; 2]> = entities
        .iter()
        .filter(|e| e["type"] == "point")
        .filter_map(|e| {
            let a = e["at"].as_array()?;
            Some((
                e["id"].as_str()?,
                [a.first()?.as_f64()?, a.get(1)?.as_f64()?],
            ))
        })
        .collect();
    let point = |id: &Value| id.as_str().and_then(|id| at.get(id).copied());
    let curves: Vec<(&str, &Value, Curve2)> = entities
        .iter()
        .filter(|e| e["type"] != "point" && e["construction"] != json!(true))
        .filter_map(|e| {
            let curve = snap::curve_of(e, &point, None)?;
            matches!(
                curve,
                Curve2::Line { .. } | Curve2::Circle { .. } | Curve2::Arc { .. }
            )
            .then_some((e["id"].as_str()?, e, curve))
        })
        .collect();
    // The pairs of entities a constraint already names together.
    let mut tied: BTreeSet<(String, String)> = BTreeSet::new();
    for c in constraints {
        let mut names = Vec::new();
        names_in(c, &mut names);
        for a in &names {
            for b in &names {
                if a != b {
                    tied.insert((a.clone(), b.clone()));
                }
            }
        }
    }
    let is_tied = |a: &str, b: &str| tied.contains(&(a.to_owned(), b.to_owned()));
    // The curves by their boxes: only those whose boxes come near can
    // touch (mitcad#5880: a sketch of about 4900 curves tried every pair,
    // and every curve's end against every curve). A touch lies within the
    // geometric tolerance of both curves, an end within [`TOUCH`] of the
    // curve it is on; the pads are wider by [`BOX_SLACK`].
    let boxes: Vec<_> = curves
        .iter()
        .enumerate()
        .map(|(i, (_, _, c))| (i, c.bounds()))
        .collect();
    let grid = Grid::new(curves.len(), &boxes);
    let touch_pad = 2.0 * crate::refs::geometric_tolerance() + BOX_SLACK;
    let mut out = Vec::new();
    for (i, (a, _, ca)) in curves.iter().enumerate() {
        let (lo, hi) = boxes[i].1;
        for j in grid.near(lo, hi, touch_pad) {
            if j <= i {
                continue;
            }
            let (b, _, cb) = &curves[j];
            if is_tied(a, b) {
                continue;
            }
            // Anywhere on both, ends included: a line that ends where it
            // touches an arc's circle, at the arc's end, is a smooth join
            // the file's numbers hold to a double root (mitcad#4168: the
            // line 2 mm off a line tangent to a circle of 10, ending on the
            // concentric arc of 8, which a solve left crossing that arc).
            if let Some(touch) = tangent_touch(ca, cb)
                && on_curve(ca, touch)
                && on_curve(cb, touch)
            {
                out.push(json!({"type": "tangent", "a": a, "b": b}));
            }
        }
    }
    // A point that ends several curves is held on another curve once.
    let mut on: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (a, e, ca) in &curves {
        let ends: Vec<&str> = ["start", "end"]
            .iter()
            .filter_map(|k| e[*k].as_str())
            .collect();
        for p in ends {
            let Some(q) = at.get(p).copied() else {
                continue;
            };
            for j in grid.near(q, q, TOUCH + BOX_SLACK) {
                let (b, f, cb) = &curves[j];
                if a == b
                    || on.contains(&(p, *b))
                    || is_tied(p, b)
                    || ["start", "end", "center"].iter().any(|k| f[*k] == p)
                {
                    continue;
                }
                let (_, off) = cb.closest(q);
                if off <= TOUCH && between_ends(cb, q) && !joined(ca, cb, q) {
                    on.insert((p, b));
                    out.push(json!({"type": "coincident", "point": p, "entity": b}));
                }
            }
        }
    }
    out.extend(ends_together(&curves, &at, constraints));
    for (k, c) in out.iter_mut().enumerate() {
        c["id"] = json!(format!("k{}", first + k));
    }
    out
}

/// Coincidences of the ends of `curves` that lie within [`TOUCH`] of each
/// other in the file's numbers (`at`) and that no coincidence of
/// `constraints` joins, directly or through other ends: each end with the
/// first of its group (by id).
fn ends_together(
    curves: &[(&str, &Value, Curve2)],
    at: &HashMap<&str, [f64; 2]>,
    constraints: &[Value],
) -> Vec<Value> {
    let mut ends: Vec<(&str, [f64; 2])> = curves
        .iter()
        .flat_map(|(_, e, _)| ["start", "end"].map(|k| e[k].as_str()))
        .flatten()
        .filter_map(|p| Some((p, *at.get(p)?)))
        .collect();
    ends.sort_by(|a, b| a.0.cmp(b.0));
    ends.dedup_by(|a, b| a.0 == b.0);
    // Groups of the points the constraints join (point on point).
    let mut group: BTreeMap<String, String> = BTreeMap::new();
    fn root(group: &BTreeMap<String, String>, p: &str) -> String {
        let mut p = p.to_owned();
        while let Some(q) = group.get(&p) {
            if *q == p {
                break;
            }
            p = q.clone();
        }
        p
    }
    for c in constraints {
        if c["type"] != "coincident" {
            continue;
        }
        let mut names = Vec::new();
        names_in(c, &mut names);
        let points: Vec<&String> = names.iter().filter(|n| n.starts_with('p')).collect();
        if let Some((first, rest)) = points.split_first() {
            for p in rest {
                let (a, b) = (root(&group, first), root(&group, p));
                if a != b {
                    group.insert(b, a);
                }
            }
        }
    }
    // The ends by x, to pair each only with those within [`TOUCH`] across
    // (mitcad#5880: every pair of a sketch's some 9800 ends was measured),
    // in the order of `ends` as before.
    let mut by_x: Vec<usize> = (0..ends.len()).collect();
    by_x.sort_by(|i, j| ends[*i].1[0].total_cmp(&ends[*j].1[0]).then(i.cmp(j)));
    let mut out = Vec::new();
    for (i, (p, a)) in ends.iter().enumerate() {
        let from = by_x.partition_point(|k| ends[*k].1[0] < a[0] - TOUCH - BOX_SLACK);
        let to = by_x.partition_point(|k| ends[*k].1[0] <= a[0] + TOUCH + BOX_SLACK);
        let mut near: Vec<usize> = by_x[from..to].iter().copied().filter(|k| *k > i).collect();
        // (The positions are the file's numbers, finite.)
        near.sort_unstable();
        for (q, b) in near.into_iter().map(|k| &ends[k]) {
            if (a[0] - b[0]).hypot(a[1] - b[1]) > TOUCH {
                continue;
            }
            let (rp, rq) = (root(&group, p), root(&group, q));
            if rp == rq {
                continue;
            }
            group.insert(rq, rp);
            out.push(json!({"type": "coincident", "point": q, "entity": p}));
        }
    }
    out
}

/// Whether a touch of [`implied`] holds two curves' ends together (a
/// coincidence of two points) rather than a curve on another.
pub(crate) fn is_ends(touch: &Value) -> bool {
    touch["type"] == "coincident" && touch["entity"].as_str().is_some_and(|e| e.starts_with('p'))
}

/// How far apart (mm) the curves or the point and curve a touch of
/// [`implied`] names lie in a solved sketch (`curves` and `points` by
/// entity number): the distance between a line and a circle's nearest
/// point, between two circles where they come nearest, or of the point
/// from the curve. None where the solve lacks one of them.
pub(crate) fn gap(
    touch: &Value,
    curves: &BTreeMap<EntityUid, Curve2>,
    points: &BTreeMap<EntityUid, [f64; 2]>,
) -> Option<f64> {
    let number = |key: &str, prefix: char| -> Option<EntityUid> {
        Some(EntityUid(
            touch[key].as_str()?.strip_prefix(prefix)?.parse().ok()?,
        ))
    };
    if touch["type"] == "coincident" {
        let p = points.get(&number("point", 'p')?)?;
        if let Some(q) = number("entity", 'p') {
            let q = points.get(&q)?;
            return Some((p[0] - q[0]).hypot(p[1] - q[1]));
        }
        return Some(curves.get(&number("entity", 'c')?)?.closest(*p).1);
    }
    let (a, b) = (
        curves.get(&number("a", 'c')?)?,
        curves.get(&number("b", 'c')?)?,
    );
    tangent_gap(a, b)
}

/// The touches of `touches` that a solve no longer holds: farther apart
/// than [`TOUCH`] in its `curves` and `points` (those it lacks too).
pub(crate) fn lost(
    touches: &[Value],
    curves: &BTreeMap<EntityUid, Curve2>,
    points: &BTreeMap<EntityUid, [f64; 2]>,
) -> Vec<Value> {
    touches
        .iter()
        .filter(|t| gap(t, curves, points).is_none_or(|g| g > TOUCH))
        .cloned()
        .collect()
}

/// The tangent touches of `touches` whose two curves share an end point
/// in `entities`, or where an end of one is held on the other by a
/// coincidence of `constraints`: a line or arc ending where it runs on
/// smoothly into an arc or circle, which the file's numbers hold and no
/// constraint does (mitcad#4391).
/// A solve keeps such a join only as a double root (the line's distance
/// from the arc's centre at a minimum where it meets the arc): nearly
/// singular there, it moved the sketch's other points by up to 4e-4 mm
/// while it put the join's point on the touch, and a cut whose tool lies on
/// a face of the sketch's extrusion in the file left slivers of it. Held as
/// a tangency at the shared point, the join is a plain root. Curves that
/// `derived` (the sketch's offsets and patterns) name are left out: they
/// are computed from other curves, and a tangency to an offset of a spline
/// is none the solver holds. A projection of a model edge (a fixed
/// reference curve) is no such curve: a join to it is held like any other.
pub(crate) fn joins(
    touches: &[Value],
    entities: &[Value],
    constraints: &[Value],
    derived: &[Value],
) -> Vec<Value> {
    let mut computed = Vec::new();
    for d in derived {
        names_in(d, &mut computed);
    }
    let own = |id: &Value| {
        id.as_str()
            .is_some_and(|id| !computed.iter().any(|c| c == id))
    };
    let held_on = |p: &str, curve: &Value| {
        constraints
            .iter()
            .any(|c| c["type"] == "coincident" && c["point"] == p && c["entity"] == *curve)
    };
    let ends = |id: &Value| -> Vec<&str> {
        entities
            .iter()
            .find(|e| e["id"] == *id)
            .map(|e| {
                ["start", "end"]
                    .iter()
                    .filter_map(|k| e[*k].as_str())
                    .collect()
            })
            .unwrap_or_default()
    };
    touches
        .iter()
        .filter(|t| t["type"] == "tangent" && own(&t["a"]) && own(&t["b"]))
        .filter(|t| {
            let (a, b) = (ends(&t["a"]), ends(&t["b"]));
            a.iter().any(|p| b.contains(p))
                || a.iter().any(|p| held_on(p, &t["b"]))
                || b.iter().any(|p| held_on(p, &t["a"]))
        })
        .cloned()
        .collect()
}

/// How far a circle or arc lies from being tangent to a line (taken whole)
/// or to another circle or arc, outside or inside it, mm.
fn tangent_gap(a: &Curve2, b: &Curve2) -> Option<f64> {
    let round = |c: &Curve2| match c {
        Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
            Some((*center, *radius))
        }
        _ => None,
    };
    match (a, b) {
        (Curve2::Line { a: p, b: q }, other) | (other, Curve2::Line { a: p, b: q }) => {
            let (c, r) = round(other)?;
            let d = [q[0] - p[0], q[1] - p[1]];
            let len = d[0].hypot(d[1]);
            (len > 0.0).then(|| {
                let off = ((c[0] - p[0]) * d[1] - (c[1] - p[1]) * d[0]).abs() / len;
                (off - r).abs()
            })
        }
        _ => {
            let ((c1, r1), (c2, r2)) = (round(a)?, round(b)?);
            let d = (c2[0] - c1[0]).hypot(c2[1] - c1[1]);
            Some((d - (r1 + r2)).abs().min((d - (r1 - r2).abs()).abs()))
        }
    }
}

/// The entity ids (`p…`, `c…`) a constraint names.
fn names_in(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s)
            if s.len() > 1
                && (s.starts_with('p') || s.starts_with('c'))
                && s[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            out.push(s.clone())
        }
        Value::Array(a) => a.iter().for_each(|x| names_in(x, out)),
        Value::Object(m) => m
            .iter()
            .filter(|(k, _)| k.as_str() != "id" && k.as_str() != "type")
            .for_each(|(_, x)| names_in(x, out)),
        _ => {}
    }
}

/// Where two curves touch tangentially within [`TOUCH`]: a circle or arc
/// and a line (the line taken whole), or two circles or arcs, outside or
/// inside one another. None for two lines and for curves that cross or
/// lie apart.
fn tangent_touch(a: &Curve2, b: &Curve2) -> Option<[f64; 2]> {
    let round = |c: &Curve2| match c {
        Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
            Some((*center, *radius))
        }
        _ => None,
    };
    match (a, b) {
        (Curve2::Line { a: p, b: q }, other) | (other, Curve2::Line { a: p, b: q }) => {
            let (c, r) = round(other)?;
            let d = [q[0] - p[0], q[1] - p[1]];
            let len = d[0].hypot(d[1]);
            if len <= FROM_END {
                return None;
            }
            let u = [d[0] / len, d[1] / len];
            let s = (c[0] - p[0]) * u[0] + (c[1] - p[1]) * u[1];
            let foot = [p[0] + s * u[0], p[1] + s * u[1]];
            let off = (c[0] - foot[0]).hypot(c[1] - foot[1]);
            ((off - r).abs() <= TOUCH).then_some(foot)
        }
        _ => {
            let ((c1, r1), (c2, r2)) = (round(a)?, round(b)?);
            let v = [c2[0] - c1[0], c2[1] - c1[1]];
            let d = v[0].hypot(v[1]);
            if d <= FROM_END {
                return None;
            }
            let u = [v[0] / d, v[1] / d];
            if (d - (r1 + r2)).abs() <= TOUCH {
                Some([c1[0] + r1 * u[0], c1[1] + r1 * u[1]])
            } else if (d - (r1 - r2).abs()).abs() <= TOUCH {
                // Inside: the touch lies on the larger one's side away
                // from the smaller's centre (seen from the larger's).
                let (c, r, s) = if r1 >= r2 {
                    (c1, r1, 1.0)
                } else {
                    (c2, r2, -1.0)
                };
                Some([c[0] + s * r * u[0], c[1] + s * r * u[1]])
            } else {
                None
            }
        }
    }
}

/// Whether `p` lies on `curve` within the import's geometric tolerance
/// (0.01 mm, mitcad#224), its ends included (not on a line's extension
/// past its ends, nor on an arc's circle past them). A tangent point of a
/// double root moves by the square root of the numbers' error: a line
/// 2e-7 mm off tangent to a circle of 8 touches it 4 µm past its end.
fn on_curve(curve: &Curve2, p: [f64; 2]) -> bool {
    curve.closest(p).1 <= crate::refs::geometric_tolerance()
}

/// Whether `p` (on or by `curve`) lies between the curve's ends, at least
/// [`FROM_END`] from each: always on a circle.
fn between_ends(curve: &Curve2, p: [f64; 2]) -> bool {
    let Some((s, e)) = curve.ends() else {
        return true;
    };
    let (t, _) = curve.closest(p);
    let at = curve.point(t);
    (at[0] - s[0]).hypot(at[1] - s[1]) > FROM_END && (at[0] - e[0]).hypot(at[1] - e[1]) > FROM_END
}

/// Whether the end `q` of `a` is also where `b` is tangent to it, so that
/// the end already lies on `b` through a tangency between them (the
/// tangency pass holds it) — false for a curve that ends on another
/// across it.
fn joined(a: &Curve2, b: &Curve2, q: [f64; 2]) -> bool {
    tangent_touch(a, b).is_some_and(|t| (t[0] - q[0]).hypot(t[1] - q[1]) <= FROM_END)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(id: &str, at: [f64; 2]) -> Value {
        json!({"id": id, "type": "point", "at": at})
    }

    /// A circle of radius 2 whose sizes put it on the line x = 21.5 from
    /// the left (centre 19.5): a tangency is implied; a circle 1e-3 off is
    /// not touching and gets none.
    #[test]
    fn a_circle_on_a_line_is_held_tangent() {
        let entities = |cx: f64| {
            vec![
                point("p1", [21.5, 0.0]),
                point("p2", [21.5, 10.0]),
                point("p3", [cx, 5.0]),
                json!({"id": "c4", "type": "line", "start": "p1", "end": "p2"}),
                json!({"id": "c5", "type": "circle", "center": "p3", "radius": 2.0}),
            ]
        };
        let found = implied(&entities(19.5), &[], 7);
        assert_eq!(
            found,
            vec![json!({"type": "tangent", "a": "c4", "b": "c5", "id": "k7"})]
        );
        assert!(implied(&entities(19.5 - 1e-3), &[], 7).is_empty());
        // Already tangent in the file's constraints: nothing to add.
        let held = [json!({"id": "k1", "type": "tangent", "a": "c5", "b": "c4"})];
        assert!(implied(&entities(19.5), &held, 7).is_empty());
    }

    /// A circle touching the line's infinite extension past its end, and a
    /// construction circle on it: neither is a touch of the regions.
    #[test]
    fn touches_past_the_ends_and_of_construction_curves_are_left_out() {
        let entities = vec![
            point("p1", [21.5, 0.0]),
            point("p2", [21.5, 10.0]),
            point("p3", [19.5, 15.0]),
            point("p6", [19.5, 5.0]),
            json!({"id": "c4", "type": "line", "start": "p1", "end": "p2"}),
            json!({"id": "c5", "type": "circle", "center": "p3", "radius": 2.0}),
            json!({"id": "c7", "type": "circle", "center": "p6", "radius": 2.0,
                   "construction": true}),
        ];
        assert!(implied(&entities, &[], 1).is_empty());
    }

    /// A line ending on another line between its ends (a T), no constraint
    /// holding it: a coincidence is implied; the shared corner of two lines
    /// is a join and gets none.
    #[test]
    fn an_end_on_a_curve_is_held_coincident() {
        let entities = vec![
            point("p1", [0.0, 0.0]),
            point("p2", [10.0, 0.0]),
            point("p3", [4.0, 0.0]),
            point("p4", [4.0, 6.0]),
            json!({"id": "c5", "type": "line", "start": "p1", "end": "p2"}),
            json!({"id": "c6", "type": "line", "start": "p3", "end": "p4"}),
            json!({"id": "c7", "type": "line", "start": "p2", "end": "p4"}),
        ];
        assert_eq!(
            implied(&entities, &[], 3),
            vec![json!({"type": "coincident", "point": "p3", "entity": "c5", "id": "k3"})]
        );
        let held = [json!({"id": "k1", "type": "coincident", "point": "p3", "entity": "c5"})];
        assert!(implied(&entities, &held, 3).is_empty());
    }

    /// Two circles touching from outside and an arc inside a circle,
    /// touching it between the arc's ends.
    #[test]
    fn circles_and_arcs_touching_are_held_tangent() {
        let entities = vec![
            point("p1", [0.0, 0.0]),
            point("p2", [5.0, 0.0]),
            point("p3", [0.0, 1.0]),
            point("p4", [-3.0, 1.0]),
            point("p5", [3.0, 1.0]),
            json!({"id": "c6", "type": "circle", "center": "p1", "radius": 4.0}),
            json!({"id": "c7", "type": "circle", "center": "p2", "radius": 1.0}),
            // Centre (0, 1), radius 3, the upper half: it touches the
            // circle of radius 4 at (0, 4).
            json!({"id": "c8", "type": "arc", "center": "p3", "start": "p5", "end": "p4"}),
        ];
        let found = implied(&entities, &[], 1);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.contains(&json!({"type": "tangent", "a": "c6", "b": "c7", "id": "k1"})));
        assert!(found.contains(&json!({"type": "tangent", "a": "c6", "b": "c8", "id": "k2"})));
    }

    /// mitcad#4168: a line that ends on an arc's end where it touches the
    /// arc's circle (a smooth join no constraint holds, 2e-7 mm off in the
    /// file's numbers) is held tangent; a line that meets an arc's end at
    /// a corner, or whose touch lies past the arc's end, is not.
    #[test]
    fn a_smooth_join_without_a_constraint_is_held_tangent() {
        let entities = |y: f64| {
            vec![
                point("p1", [0.0, 0.0]),
                point("p2", [8.0, 0.0]),
                point("p3", [0.0, 8.0]),
                point("p4", [-10.0, y]),
                // The quarter arc of radius 8 from (8, 0) to (0, 8).
                json!({"id": "c5", "type": "arc", "center": "p1", "start": "p2", "end": "p3"}),
                json!({"id": "c6", "type": "line", "start": "p4", "end": "p3"}),
            ]
        };
        assert_eq!(
            implied(&entities(8.0 + 2e-7), &[], 4),
            vec![json!({"type": "tangent", "a": "c5", "b": "c6", "id": "k4"})]
        );
        // A corner: the line comes in from below.
        assert!(implied(&entities(2.0), &[], 4).is_empty());
        // Touching the circle past the arc's end (at (0, -8)).
        let past = vec![
            point("p1", [0.0, 0.0]),
            point("p2", [8.0, 0.0]),
            point("p3", [0.0, 8.0]),
            point("p4", [-10.0, -8.0]),
            point("p7", [10.0, -8.0]),
            json!({"id": "c5", "type": "arc", "center": "p1", "start": "p2", "end": "p3"}),
            json!({"id": "c6", "type": "line", "start": "p4", "end": "p7"}),
        ];
        assert!(implied(&past, &[], 4).is_empty());
    }

    /// mitcad#4391: of the touches, the smooth joins (the two curves share
    /// an end point, or a coincidence holds an end of one on the other)
    /// are the double roots held from the first solve on; a circle
    /// touching a line between its ends is not one.
    #[test]
    fn the_smooth_joins_are_the_tangent_touches_at_a_shared_end() {
        let entities = vec![
            point("p1", [0.0, 0.0]),
            point("p2", [8.0, 0.0]),
            point("p3", [0.0, 8.0]),
            point("p4", [-10.0, 8.0 + 2e-7]),
            json!({"id": "c5", "type": "arc", "center": "p1", "start": "p2", "end": "p3"}),
            json!({"id": "c6", "type": "line", "start": "p4", "end": "p3"}),
            point("p7", [30.0, 0.0]),
            point("p8", [30.0, 10.0]),
            point("p9", [28.0, 5.0]),
            json!({"id": "c10", "type": "line", "start": "p7", "end": "p8"}),
            json!({"id": "c11", "type": "circle", "center": "p9", "radius": 2.0}),
        ];
        let touches = implied(&entities, &[], 12);
        assert_eq!(touches.len(), 2, "{touches:?}");
        assert_eq!(
            joins(&touches, &entities, &[], &[]),
            vec![json!({"type": "tangent", "a": "c5", "b": "c6", "id": "k12"})]
        );
        // A line tangent to a circle of 5 at its top, its start held on the
        // circle 2.9e-5 mm before the touch.
        let held = vec![
            point("p1", [0.0, 0.0]),
            point("p2", [-2.9e-5, 5.0 - 8.41e-11]),
            point("p3", [1.0, 5.0]),
            json!({"id": "c4", "type": "circle", "center": "p1", "radius": 5.0}),
            json!({"id": "c5", "type": "line", "start": "p2", "end": "p3"}),
        ];
        let on = [json!({"id": "k6", "type": "coincident", "point": "p2", "entity": "c4"})];
        let touches = implied(&held, &on, 7);
        assert_eq!(
            touches,
            vec![json!({"type": "tangent", "a": "c4", "b": "c5", "id": "k7"})]
        );
        assert_eq!(joins(&touches, &held, &on, &[]), touches);
        assert!(joins(&touches, &held, &[], &[]).is_empty());
        // The line computed by an offset of the sketch: not held.
        let offset = [json!({"id": "k8", "type": "offset", "source": ["c9"], "entities": ["c5"]})];
        assert!(joins(&touches, &held, &on, &offset).is_empty());
        // The circle a projection of a model edge (fixed, reference): held.
        let mut projected = held.clone();
        projected[3]["reference"] = json!(true);
        projected[3]["fixed"] = json!(true);
        assert_eq!(joins(&touches, &projected, &on, &[]), touches);
    }

    /// mitcad#5072: a side drawn as two lines, the second starting where the
    /// first ends at a point of its own (1.4e-14 mm away), no constraint
    /// joining them: their ends are held together, and a solve that parts
    /// them by 5e-6 mm loses the touch. Ends a coincidence already joins
    /// (directly or through a third end) and ends 1e-3 mm apart get none;
    /// the touch is no smooth join.
    #[test]
    fn ends_at_one_place_are_held_together() {
        let entities = |q: [f64; 2]| {
            vec![
                point("p1", [-98.25000190734866, -2.75]),
                point("p2", [-98.25000190734866, -8.75]),
                point("p3", q),
                point("p4", [-98.25000190734868, -13.75]),
                json!({"id": "c5", "type": "line", "start": "p1", "end": "p2"}),
                json!({"id": "c6", "type": "line", "start": "p3", "end": "p4"}),
            ]
        };
        let file = entities([-98.25000190734868, -8.75]);
        let touches = implied(&file, &[], 9);
        assert_eq!(
            touches,
            vec![json!({"type": "coincident", "point": "p3", "entity": "p2", "id": "k9"})]
        );
        assert!(is_ends(&touches[0]));
        assert!(joins(&touches, &file, &[], &[]).is_empty());
        let joined = [json!({"id": "k1", "type": "coincident", "point": "p2", "entity": "p3"})];
        assert!(implied(&file, &joined, 9).is_empty());
        assert!(implied(&entities([-98.25 + 1e-3, -8.75]), &[], 9).is_empty());
        // Joined through a third end (a lone line's): nothing to add.
        let mut three = file.clone();
        three.push(point("p7", [-98.25000190734866, -8.75]));
        three.push(point("p8", [-90.0, -8.75]));
        three.push(json!({"id": "c9", "type": "line", "start": "p7", "end": "p8"}));
        let through = [
            json!({"id": "k1", "type": "coincident", "point": "p2", "entity": "p7"}),
            json!({"id": "k2", "type": "coincident", "point": "p7", "entity": "p3"}),
        ];
        assert!(implied(&three, &through, 10).is_empty());
        // The solve: held where both ends are, lost 5e-6 mm apart.
        let curves = BTreeMap::new();
        let mut points = BTreeMap::new();
        points.insert(EntityUid(2), [-98.2499968, -8.75]);
        points.insert(EntityUid(3), [-98.2499968, -8.75]);
        assert!(lost(&touches, &curves, &points).is_empty());
        points.insert(EntityUid(3), [-98.2500019, -8.75]);
        assert_eq!(lost(&touches, &curves, &points), touches);
        assert!((gap(&touches[0], &curves, &points).unwrap() - 5.1e-6).abs() < 1e-9);
    }

    /// The touches of a sketch of many curves, looked for only among the
    /// curves whose boxes come near (mitcad#5880): 900 cells over 600 mm,
    /// each a line with a circle on it and a second line ending on it
    /// between its ends, and two lines ending at one place without a
    /// constraint. Each cell's touches are found, in the order of the
    /// curves, and nothing across cells.
    #[test]
    fn the_touches_of_many_cells_are_found_cell_by_cell() {
        let mut entities = Vec::new();
        let mut n = 0;
        let mut id = |prefix: &str| {
            n += 1;
            format!("{prefix}{n}")
        };
        let mut firsts = Vec::new();
        for k in 0..900u32 {
            let (x, y) = (f64::from(k % 30) * 20.0, f64::from(k / 30) * 20.0);
            let (pa, pb, line) = (id("p"), id("p"), id("c"));
            entities.push(point(&pa, [x, y]));
            entities.push(point(&pb, [x + 10.0, y]));
            entities.push(json!({"id": line, "type": "line", "start": pa, "end": pb}));
            let (pc, circle) = (id("p"), id("c"));
            entities.push(point(&pc, [x + 5.0, y + 2.0]));
            entities.push(json!({"id": circle, "type": "circle", "center": pc, "radius": 2.0}));
            let (pd, pe, upright) = (id("p"), id("p"), id("c"));
            entities.push(point(&pd, [x + 2.0, y - 3.0]));
            entities.push(point(&pe, [x + 2.0, y]));
            entities.push(json!({"id": upright, "type": "line", "start": pd, "end": pe}));
            let (pf, pg, ph, pi, l1, l2) = (id("p"), id("p"), id("p"), id("p"), id("c"), id("c"));
            entities.push(point(&pf, [x, y + 8.0]));
            entities.push(point(&pg, [x + 4.0, y + 8.0]));
            entities.push(json!({"id": l1, "type": "line", "start": pf, "end": pg}));
            entities.push(point(&ph, [x + 4.0, y + 8.0]));
            entities.push(point(&pi, [x + 8.0, y + 9.0]));
            entities.push(json!({"id": l2, "type": "line", "start": ph, "end": pi}));
            firsts.push((line, circle, pe, pg, ph));
        }
        let found = implied(&entities, &[], 1);
        assert_eq!(found.len(), 2700);
        // The ends at one place come in the order of their ids (as text),
        // each pair once.
        let mut pairs: BTreeSet<(String, String)> = BTreeSet::new();
        for (k, (line, circle, pe, pg, ph)) in firsts.iter().enumerate() {
            assert_eq!(found[k]["type"], "tangent");
            assert_eq!(
                (&found[k]["a"], &found[k]["b"]),
                (&json!(line), &json!(circle))
            );
            let on = &found[900 + k];
            assert_eq!((&on["point"], &on["entity"]), (&json!(pe), &json!(line)));
            pairs.insert((pg.min(ph).clone(), pg.max(ph).clone()));
        }
        let ends: BTreeSet<(String, String)> = found[1800..]
            .iter()
            .map(|t| {
                assert!(is_ends(t));
                let (a, b) = (
                    t["point"].as_str().unwrap().to_owned(),
                    t["entity"].as_str().unwrap().to_owned(),
                );
                (a.clone().min(b.clone()), a.max(b))
            })
            .collect();
        assert_eq!(ends, pairs);
        assert_eq!(found[2699]["id"], "k2700");
    }
}
