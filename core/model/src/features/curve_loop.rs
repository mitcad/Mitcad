// SPDX-License-Identifier: MIT
//! Curves of one sketch or several cut at the joins that close them
//! (mitcad#3212), for Boundary Surface's loop and for profiles of curves.
//!
//! Where an end of a curve meets no other curve's end but lies on another
//! curve, the curves join there: that curve is cut at the point into
//! portions. The portions that lead nowhere (a tail beyond the join, with
//! a free end) are left out, again and again until none is left, so a loop
//! keeps the portion of each curve between the joins that close it. The
//! source curves stay as they are; only the curves read for the feature
//! are cut. Where the curves can still close more than one way at a cut (a
//! chord across a circle closes with either arc), each cut curve's chosen
//! portion is the one nearest a point of it (`portions`, where the user
//! clicked the curve); without a choice the loop is refused in words.
//!
//! A profile of curves ([`ProfileCurves`]): curves of one sketch or
//! several, cut so, joined end to end into closed loops lying in one plane,
//! the plane of the first entry's sketch. The loops bound the areas a
//! solid extrusion, revolution or sweep takes, as a sketch's profile
//! regions do: a loop inside another is a hole of it. Their segments are
//! named as a sketch's are, a curve of another sketch than the first
//! entry's `s<sketch>.c<curve>` ([`CurveId::SketchCurve`]).
//!
//! Curves of a sketch that the feature's `datum_links` link from another
//! component (mitcad#7079: a sweep or a loft whose path runs along the same
//! sketch) are read where the design shows them, as the path is; the points
//! of their `portions` stay in the sketch's component's coordinates, so
//! that they follow its occurrence with the curves.
//!
//! A 3D sketch's curves (the first entry's sketch a 3D sketch,
//! mitcad#4223) may lie in one plane other than its sketch plane: a closed
//! loop of its lines rising out of the plane, such as a side of a pyramid.
//! Their areas then lie in that plane ([`loops_frame`]): its normal is the
//! one nearer the sketch's normal (where it is square to the sketch's
//! normal, the one nearer its x axis, then its y axis), its x axis the
//! sketch's x axis put into the plane (its y axis where the x axis is
//! square to the plane), its origin the sketch origin's foot on the plane.
//! An extrusion goes along that normal. The segments keep their curves'
//! names, so the areas keep theirs when the sketch is edited.

use std::sync::Arc;

use mitcad_vec3::{distance, dot, sub};
use serde::{Deserialize, Serialize};

use super::path::{self, SketchCurves};
use super::{CheckContext, EvalContext, References, SketchOutput, is_false};
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::sweeps::PathCurve;
use crate::topo::{CurveId, RegionKey, SegmentKey};
use mitcad_model_base::curves::{
    bspline_point, conic_point, curve_ends, helix_point, join_tolerance_of, reversed,
};

const TAU: f64 = std::f64::consts::TAU;

/// The portion of a curve that a loop keeps where the curve is cut into
/// several and the loop could close with more than one (mitcad#3212): the
/// portion nearest `at` (mm, where the curve was clicked, in the
/// coordinates of the sketch's component: through a link it moves with the
/// curves, mitcad#7076).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurvePortion {
    #[serde(with = "one_curve")]
    pub curve: EntityUid,
    pub at: [f64; 3],
}

/// One curve id in files and commands: `"c3"`.
mod one_curve {
    use serde::Deserialize;

    use crate::ids::EntityUid;

    pub fn serialize<S: serde::Serializer>(id: &EntityUid, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&id.curve_name())
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<EntityUid, D::Error> {
        let text = String::deserialize(d)?;
        EntityUid::parse_curve(&text).map_err(serde::de::Error::custom)
    }
}

/// Checks the portions of an entry's curves: points that are finite, of
/// curves the entry has (listed, or any with `chain`), each curve once.
pub(crate) fn check_portions(
    portions: &[CurvePortion],
    curves: &[EntityUid],
    chain: bool,
) -> Result<(), String> {
    for (i, portion) in portions.iter().enumerate() {
        if !portion.at.iter().all(|v| v.is_finite()) {
            return Err(format!(
                "the point of the portion of {} to keep is not finite",
                portion.curve.curve_name()
            ));
        }
        if !chain && !curves.contains(&portion.curve) {
            return Err(format!(
                "a portion to keep is of {}, which is not among the curves",
                portion.curve.curve_name()
            ));
        }
        if portions[..i].iter().any(|p| p.curve == portion.curve) {
            return Err(format!(
                "{} has more than one portion to keep",
                portion.curve.curve_name()
            ));
        }
    }
    Ok(())
}

/// Curves of a sketch in a profile of curves (mitcad#3212): `{"sketch":
/// "F1", "curves": ["c1"], "chain": true, "portions": [{"curve": "c1",
/// "at": [x, y, z]}]}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileCurves {
    pub sketch: FeatureUid,
    #[serde(with = "super::path::curves_serde")]
    pub curves: Vec<EntityUid>,
    /// Adds the curves joined to them end to end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub chain: bool,
    /// The portion each cut curve keeps where the loop could close more
    /// than one way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub portions: Vec<CurvePortion>,
}

impl ProfileCurves {
    fn sketch_curves(&self) -> SketchCurves {
        SketchCurves {
            sketch: self.sketch,
            curves: self.curves.clone(),
            chain: self.chain,
            reversed: false,
        }
    }
}

/// The references of a profile of curves: their sketches.
pub(crate) fn add_references(entries: &[ProfileCurves], references: &mut References) {
    for entry in entries {
        references.feature(entry.sketch);
    }
}

/// Checks a profile of curves: entries of planar sketches or 3D sketches
/// (their curves in the sketch plane), each sketch once; those of sketches a
/// replacement does not have ([`FeatureUid::MISSING`]) name no sketch.
pub(crate) fn check_profile_curves(
    ctx: &CheckContext<'_>,
    entries: &[ProfileCurves],
) -> Result<(), String> {
    if entries.is_empty() {
        return Err("a profile of curves needs its curves".to_owned());
    }
    for (i, entry) in entries.iter().enumerate() {
        if !entry.sketch.is_missing() && entries[..i].iter().any(|e| e.sketch == entry.sketch) {
            return Err(format!(
                "the curves of {} go in one entry of the profile",
                entry.sketch
            ));
        }
        entry.sketch_curves().check_in_plane(ctx)?;
        check_portions(&entry.portions, &entry.curves, entry.chain)?;
    }
    Ok(())
}

// --- Points, parameters and pieces of curves

/// The parameter range of a curve; none for a point.
pub(crate) fn range(curve: &Curve3) -> Option<(f64, f64)> {
    match curve {
        Curve3::Point(_) => None,
        Curve3::Line { .. } => Some((0.0, 1.0)),
        Curve3::Conic { start, end, .. } | Curve3::Helix { start, end, .. } => Some((*start, *end)),
        Curve3::BSpline {
            degree,
            poles,
            knots,
            ..
        } => {
            let p = *degree as usize;
            (p > 0 && poles.len() > p && knots.len() == poles.len() + p + 1)
                .then(|| (knots[p], knots[poles.len()]))
        }
    }
}

/// The point of a curve at parameter `t`.
pub(crate) fn point_at(curve: &Curve3, t: f64) -> [f64; 3] {
    match curve {
        Curve3::Point(p) => *p,
        Curve3::Line { start, end } => std::array::from_fn(|i| start[i] + t * (end[i] - start[i])),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            ..
        } => conic_point(*center, *normal, *x_axis, (*major, *minor), t),
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => bspline_point(*degree as usize, poles, weights, knots, t),
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            ..
        } => helix_point(*center, *axis, *x_axis, (*radius, *pitch), t),
    }
}

/// The parameter of the curve's point nearest `q`, and its distance.
pub(crate) fn closest(curve: &Curve3, q: [f64; 3]) -> Option<(f64, f64)> {
    if let Curve3::Line { start, end } = curve {
        let d = sub(*end, *start);
        let length = dot(d, d);
        if length == 0.0 {
            return Some((0.0, distance(*start, q)));
        }
        let t = (dot(sub(q, *start), d) / length).clamp(0.0, 1.0);
        return Some((t, distance(point_at(curve, t), q)));
    }
    let (t0, t1) = range(curve)?;
    let samples = match curve {
        Curve3::BSpline { poles, .. } => (poles.len() * 16).max(256),
        _ => 256,
    };
    let at = |k: usize| t0 + (t1 - t0) * k as f64 / samples as f64;
    let gap = |t: f64| distance(point_at(curve, t), q);
    let best = (0..=samples)
        .min_by(|a, b| gap(at(*a)).total_cmp(&gap(at(*b))))
        .unwrap_or(0);
    // Golden-section search between the samples beside the nearest.
    let (mut a, mut b) = (at(best.saturating_sub(1)), at((best + 1).min(samples)));
    let ratio = (5f64.sqrt() - 1.0) / 2.0;
    for _ in 0..100 {
        let c = b - ratio * (b - a);
        let d = a + ratio * (b - a);
        if gap(c) < gap(d) {
            b = d;
        } else {
            a = c;
        }
    }
    let t = (a + b) / 2.0;
    Some((t, gap(t)))
}

/// The curve's parameter at `q` where `q` lies on it within `tolerance`
/// and not at one of its ends.
fn interior_parameter(curve: &Curve3, q: [f64; 3], tolerance: f64) -> Option<f64> {
    let (t, gap) = closest(curve, q)?;
    if gap > tolerance {
        return None;
    }
    if let Some((a, b)) = curve_ends(curve)
        && (distance(a, q) <= tolerance || distance(b, q) <= tolerance)
    {
        return None;
    }
    Some(t)
}

/// A B-spline cut at the interior parameter `t` (knot insertion, rational
/// in homogeneous coordinates): the curve before and after it.
fn split_bspline(
    degree: usize,
    poles: &[[f64; 3]],
    weights: &[f64],
    knots: &[f64],
    t: f64,
) -> Option<(Curve3, Curve3)> {
    let p = degree;
    let rational = !weights.is_empty();
    let mut points: Vec<[f64; 4]> = poles
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let w = if rational { weights[i] } else { 1.0 };
            [q[0] * w, q[1] * w, q[2] * w, w]
        })
        .collect();
    let mut u = knots.to_vec();
    if p == 0 || points.len() <= p || u.len() != points.len() + p + 1 {
        return None;
    }
    if t <= u[p] || t >= u[points.len()] {
        return None;
    }
    loop {
        let s = u.iter().filter(|k| **k == t).count();
        if s >= p {
            break;
        }
        let n = points.len();
        // The span: the last knot at or before t.
        let k = (p..n).rev().find(|k| u[*k] <= t)?;
        let mut inserted = Vec::with_capacity(n + 1);
        for i in 0..=n {
            if i + p <= k {
                inserted.push(points[i]);
            } else if i + s > k {
                inserted.push(points[i - 1]);
            } else {
                let a = (t - u[i]) / (u[i + p] - u[i]);
                inserted.push(std::array::from_fn(|c| {
                    (1.0 - a) * points[i - 1][c] + a * points[i][c]
                }));
            }
        }
        u.insert(k + 1, t);
        points = inserted;
    }
    let k = u.iter().rposition(|x| *x == t)?;
    let curve = |points: &[[f64; 4]], knots: Vec<f64>| Curve3::BSpline {
        degree: degree as u32,
        poles: points
            .iter()
            .map(|h| [h[0] / h[3], h[1] / h[3], h[2] / h[3]])
            .collect(),
        weights: if rational {
            points.iter().map(|h| h[3]).collect()
        } else {
            Vec::new()
        },
        knots,
    };
    let mut before_knots = u[..=k].to_vec();
    before_knots.push(t);
    let mut after_knots = vec![t];
    after_knots.extend_from_slice(&u[k + 1 - p..]);
    Some((
        curve(&points[..=k - p], before_knots),
        curve(&points[k - p..], after_knots),
    ))
}

/// A curve cut at the parameters `cuts` (increasing, interior), each piece
/// with the number of its portion: an open curve's pieces in order, each
/// its own portion; a closed conic's arcs between the cuts, the last
/// round past its start; a closed B-spline's pieces with its first and
/// last (which meet at its seam) one portion. None where the curve cannot
/// be cut so.
fn cut_curve(curve: &Curve3, cuts: &[f64]) -> Option<Vec<(Curve3, usize)>> {
    let closed = curve_ends(curve).is_none();
    match curve {
        Curve3::Point(_) => None,
        Curve3::Line { start, end } => {
            let mut points = vec![*start];
            points.extend(cuts.iter().map(|t| point_at(curve, *t)));
            points.push(*end);
            Some(
                points
                    .windows(2)
                    .enumerate()
                    .map(|(i, w)| {
                        (
                            Curve3::Line {
                                start: w[0],
                                end: w[1],
                            },
                            i,
                        )
                    })
                    .collect(),
            )
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => {
            let arc = |a: f64, b: f64| Curve3::Conic {
                center: *center,
                normal: *normal,
                x_axis: *x_axis,
                major: *major,
                minor: *minor,
                start: a,
                end: b,
                closed: false,
            };
            let mut bounds: Vec<f64> = Vec::new();
            if closed {
                bounds.extend_from_slice(cuts);
                bounds.push(cuts[0] + TAU);
            } else {
                bounds.push(*start);
                bounds.extend_from_slice(cuts);
                bounds.push(*end);
            }
            Some(
                bounds
                    .windows(2)
                    .enumerate()
                    .map(|(i, w)| (arc(w[0], w[1]), i))
                    .collect(),
            )
        }
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => {
            let mut bounds = vec![*start];
            bounds.extend_from_slice(cuts);
            bounds.push(*end);
            Some(
                bounds
                    .windows(2)
                    .enumerate()
                    .map(|(i, w)| {
                        (
                            Curve3::Helix {
                                center: *center,
                                axis: *axis,
                                x_axis: *x_axis,
                                radius: *radius,
                                pitch: *pitch,
                                start: w[0],
                                end: w[1],
                            },
                            i,
                        )
                    })
                    .collect(),
            )
        }
        Curve3::BSpline { degree, .. } => {
            let mut pieces = Vec::new();
            let mut rest = curve.clone();
            for t in cuts {
                let Curve3::BSpline {
                    poles: rest_poles,
                    weights: rest_weights,
                    knots: rest_knots,
                    ..
                } = &rest
                else {
                    return None;
                };
                let (before, after) =
                    split_bspline(*degree as usize, rest_poles, rest_weights, rest_knots, *t)?;
                pieces.push(before);
                rest = after;
            }
            pieces.push(rest);
            let count = pieces.len();
            Some(
                pieces
                    .into_iter()
                    .enumerate()
                    .map(|(i, c)| (c, if closed && i + 1 == count { 0 } else { i }))
                    .collect(),
            )
        }
    }
}

/// A curve read for a loop: the entry it is of and the curve, perhaps a
/// portion of a sketch curve cut at a join.
#[derive(Debug, Clone)]
pub(crate) struct Piece {
    pub entry: usize,
    pub curve: PathCurve,
}

/// Ends closer than this join, and an end this near a curve lies on it:
/// `curves::join_tolerance` of the pieces' ends, as [`path::chain`]'s (by
/// the pieces' size wherever they lie, mitcad#3581). A share of the
/// largest coordinate was 200 mm 200 km from the origin, where the ends of
/// 10 mm curves became one point and the loop "branched".
fn tolerance_of(pieces: &[Piece]) -> f64 {
    join_tolerance_of(
        pieces
            .iter()
            .filter_map(|p| curve_ends(&p.curve.curve))
            .flat_map(|(a, b)| [a, b]),
    )
}

/// How far a point of a profile's curves may lie off the first sketch's
/// plane: ten times [`join_tolerance_of`] the points, by their size
/// wherever they lie (mitcad#3581), and within 10 m of the origin never
/// less than the 1e-5 of the largest coordinate it was (that share alone
/// let a curve 2 m off the plane pass 200 km from the origin).
fn plane_tolerance(points: &[Vec<[f64; 3]>]) -> f64 {
    10.0 * join_tolerance_of(points.iter().flatten().copied())
}

/// The ends of pieces grouped into the points where they meet.
struct Nodes {
    /// Each piece's two points; none for a closed piece or one left out.
    links: Vec<Option<(usize, usize)>>,
    /// How many ends meet at each point.
    degree: Vec<usize>,
    points: Vec<[f64; 3]>,
}

/// The [`Nodes`] of the open pieces among `alive`.
fn nodes(pieces: &[Piece], alive: &[bool], tolerance: f64) -> Nodes {
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut degree: Vec<usize> = Vec::new();
    let mut node_of = |p: [f64; 3]| {
        let n = match points.iter().position(|q| distance(*q, p) <= tolerance) {
            Some(n) => n,
            None => {
                points.push(p);
                degree.push(0);
                points.len() - 1
            }
        };
        degree[n] += 1;
        n
    };
    let mut links = Vec::with_capacity(pieces.len());
    for (piece, alive) in pieces.iter().zip(alive) {
        let ends = if *alive {
            curve_ends(&piece.curve.curve)
        } else {
            None
        };
        links.push(ends.map(|(a, b)| (node_of(a), node_of(b))));
    }
    Nodes {
        links,
        degree,
        points,
    }
}

fn point_text(p: [f64; 3]) -> String {
    format!("({:.6}, {:.6}, {:.6})", p[0], p[1], p[2])
}

/// The pieces cut at the joins that close them (see the module
/// documentation): `portions` and `names` are each entry's (its portions
/// to keep, its sketch's name for messages). None when no curve's free end
/// lies on another curve: nothing to cut, the curves are read as they are.
pub(crate) fn cut_at_joins(
    pieces: Vec<Piece>,
    portions: &[Vec<CurvePortion>],
    names: &[String],
) -> Result<Option<Vec<Piece>>, String> {
    let tolerance = tolerance_of(&pieces);
    let alive = vec![true; pieces.len()];
    let Nodes {
        links,
        degree,
        points,
    } = nodes(&pieces, &alive, tolerance);
    // The free ends: points where one curve ends and no other.
    let mut free: Vec<(usize, [f64; 3])> = Vec::new();
    for (i, link) in links.iter().enumerate() {
        if let Some((a, b)) = link {
            for n in [*a, *b] {
                if degree[n] == 1 {
                    free.push((i, points[n]));
                }
            }
        }
    }
    let mut cuts: Vec<Vec<f64>> = vec![Vec::new(); pieces.len()];
    for (owner, q) in &free {
        for (j, piece) in pieces.iter().enumerate() {
            if j != *owner
                && let Some(t) = interior_parameter(&piece.curve.curve, *q, tolerance)
            {
                cuts[j].push(t);
            }
        }
    }
    if cuts.iter().all(Vec::is_empty) {
        return Ok(None);
    }
    // Each piece cut into its portions: (piece, source, portion, cut).
    let mut cut_pieces: Vec<(Piece, usize, usize, bool)> = Vec::new();
    for (j, (piece, mut ts)) in pieces.into_iter().zip(cuts).enumerate() {
        ts.sort_by(f64::total_cmp);
        let mut distinct: Vec<f64> = Vec::new();
        for t in ts {
            let p = point_at(&piece.curve.curve, t);
            if !distinct
                .iter()
                .any(|s| distance(point_at(&piece.curve.curve, *s), p) <= tolerance)
            {
                distinct.push(t);
            }
        }
        // A closed curve cut once is still one loop.
        let closed = curve_ends(&piece.curve.curve).is_none();
        let parts = if distinct.is_empty() || (closed && distinct.len() < 2) {
            None
        } else {
            cut_curve(&piece.curve.curve, &distinct)
        };
        match parts {
            Some(parts) => {
                for (curve, portion) in parts {
                    cut_pieces.push((
                        Piece {
                            entry: piece.entry,
                            curve: PathCurve {
                                name: piece.curve.name.clone(),
                                curve,
                            },
                        },
                        j,
                        portion,
                        true,
                    ));
                }
            }
            None => cut_pieces.push((piece, j, 0, false)),
        }
    }
    let all: Vec<Piece> = cut_pieces.iter().map(|(p, ..)| p.clone()).collect();
    let mut alive = vec![true; all.len()];
    let prune = |alive: &mut [bool]| loop {
        let Nodes { links, degree, .. } = nodes(&all, alive, tolerance);
        let mut changed = false;
        for (i, link) in links.iter().enumerate() {
            if let Some((a, b)) = link
                && cut_pieces[i].3
                && (degree[*a] == 1 || degree[*b] == 1)
            {
                alive[i] = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    };
    prune(&mut alive);
    // The portions chosen: of each cut curve with a point, the portion
    // nearest it, the others left out.
    let mut chosen = false;
    let sources: Vec<usize> = {
        let mut s: Vec<usize> = cut_pieces
            .iter()
            .filter(|(_, _, _, cut)| *cut)
            .map(|(_, source, _, _)| *source)
            .collect();
        s.dedup();
        s
    };
    for source in sources {
        let first = cut_pieces
            .iter()
            .position(|(_, s, _, _)| *s == source)
            .expect("a cut source has pieces");
        let piece = &cut_pieces[first].0;
        let Some(portion) = portions
            .get(piece.entry)
            .and_then(|ps| ps.iter().find(|p| p.curve.curve_name() == piece.curve.name))
        else {
            continue;
        };
        let nearest = cut_pieces
            .iter()
            .filter(|(_, s, _, _)| *s == source)
            .filter_map(|(p, _, k, _)| closest(&p.curve.curve, portion.at).map(|(_, d)| (*k, d)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k);
        for (i, (_, s, k, _)) in cut_pieces.iter().enumerate() {
            if *s == source && Some(*k) != nearest {
                alive[i] = false;
            }
        }
        chosen = true;
    }
    if chosen {
        prune(&mut alive);
    }
    // A point where more than two of the curves meet beside a cut: the
    // loop closes more than one way there.
    let Nodes {
        links,
        degree,
        points,
    } = nodes(&all, &alive, tolerance);
    let branch = links.iter().enumerate().find_map(|(i, link)| {
        let (a, b) = (*link)?;
        if !cut_pieces[i].3 {
            return None;
        }
        [a, b].into_iter().find(|n| degree[*n] > 2)
    });
    if let Some(n) = branch {
        let cut: Vec<String> = cut_pieces
            .iter()
            .zip(&alive)
            .filter(|((_, _, _, cut), alive)| *cut && **alive)
            .map(|((p, ..), _)| {
                format!(
                    "{} {}",
                    names.get(p.entry).map(String::as_str).unwrap_or_default(),
                    p.curve.name
                )
            })
            .fold(Vec::new(), |mut v, s| {
                if !v.contains(&s) {
                    v.push(s);
                }
                v
            });
        return Err(crate::notice::said(
            "the curves close into a loop more than one way where one curve cuts another: \
             choose the portion of each cut curve to keep",
            format!(
                "the curves close into a loop more than one way at {}: choose the portion of \
                 each cut curve to keep (the cut curves: {})",
                point_text(points[n]),
                cut.join(", ")
            ),
        ));
    }
    Ok(Some(
        cut_pieces
            .into_iter()
            .zip(alive)
            .filter(|(_, alive)| *alive)
            .map(|((piece, ..), _)| piece)
            .collect(),
    ))
}

// --- Profiles of curves

/// A profile of curves read: the sketch whose plane it lies in (the first
/// entry's), its pieces, and the loops and open chains they make (each
/// piece's index and whether it runs its own way along the loop).
pub(crate) struct Assembled {
    pub sketch: FeatureUid,
    pub output: Arc<SketchOutput>,
    /// Whether the first entry's sketch is a 3D sketch, whose curves may
    /// lie in a plane of their own (mitcad#4223).
    spatial: bool,
    pieces: Vec<Piece>,
    sketches: Vec<FeatureUid>,
    names: Vec<String>,
    loops: Vec<Vec<(usize, bool)>>,
    open: Vec<Vec<(usize, bool)>>,
}

/// Reads the entries' curves, cuts them at their joins and joins them into
/// loops and open chains. A point where more than two of them meet is
/// refused in words. The curves of a sketch the feature's `datum_links`
/// link lie where the link shows them (mitcad#7076).
pub(crate) fn assemble<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    entries: &[ProfileCurves],
) -> Result<Assembled, String> {
    let first = entries
        .first()
        .ok_or("a profile of curves needs its curves")?;
    let output = ctx.sketch_in_place(first.sketch)?;
    if output.developed.is_some() {
        return Err(format!(
            "{} lies on a curved face: its curves lie in no plane",
            ctx.feature_name(first.sketch)
        ));
    }
    let spatial = matches!(
        ctx.env.feature(first.sketch).map(|f| &f.def),
        Some(super::FeatureDef::SpatialSketch(_))
    );
    let mut pieces = Vec::new();
    let mut names = Vec::new();
    let mut portions: Vec<Vec<CurvePortion>> = Vec::with_capacity(entries.len());
    for (i, entry) in entries.iter().enumerate() {
        names.push(ctx.feature_name(entry.sketch));
        let (_, curves) = entry.sketch_curves().curves_in_place(ctx)?;
        pieces.extend(curves.into_iter().map(|curve| Piece { entry: i, curve }));
        let mut kept = entry.portions.clone();
        if let Some(transform) = ctx.datum_placement(entry.sketch)? {
            for portion in &mut kept {
                portion.at = transform.apply_point(portion.at);
            }
        }
        portions.push(kept);
    }
    if let Some(cut) = cut_at_joins(pieces.clone(), &portions, &names)? {
        pieces = cut;
    }
    let (loops, open) = link_pieces(&pieces)?;
    Ok(Assembled {
        sketch: first.sketch,
        output,
        spatial,
        sketches: entries.iter().map(|e| e.sketch).collect(),
        pieces,
        names,
        loops,
        open,
    })
}

/// The loops and the open chains of [`link_pieces`], each piece's index
/// and whether it runs its own way along it.
type Linked = (Vec<Vec<(usize, bool)>>, Vec<Vec<(usize, bool)>>);

/// The pieces joined end to end into closed loops and open chains (a
/// closed piece a loop by itself; open chains walked from their free
/// ends). A point where more than two of them meet is refused in words.
fn link_pieces(pieces: &[Piece]) -> Result<Linked, String> {
    let tolerance = tolerance_of(pieces);
    let alive = vec![true; pieces.len()];
    let Nodes {
        links,
        degree,
        points,
    } = nodes(pieces, &alive, tolerance);
    if let Some(n) = degree.iter().position(|d| *d > 2) {
        return Err(crate::notice::said(
            "the profile's curves do not make loops: more than two of them meet at one point",
            format!(
                "the profile's curves do not make loops: more than two of them meet at {}",
                point_text(points[n])
            ),
        ));
    }
    let mut loops: Vec<Vec<(usize, bool)>> = Vec::new();
    let mut open: Vec<Vec<(usize, bool)>> = Vec::new();
    let mut used = vec![false; pieces.len()];
    for (i, link) in links.iter().enumerate() {
        if link.is_none() {
            // A closed curve is a loop by itself.
            used[i] = true;
            loops.push(vec![(i, true)]);
        }
    }
    // Walks from `node` along unused pieces.
    let walk = |start: usize, used: &mut Vec<bool>| {
        let mut node = start;
        let mut chain = Vec::new();
        while let Some(i) = (0..links.len())
            .find(|i| !used[*i] && links[*i].is_some_and(|(a, b)| a == node || b == node))
        {
            used[i] = true;
            let (a, b) = links[i].expect("open");
            let forward = a == node;
            node = if forward { b } else { a };
            chain.push((i, forward));
        }
        chain
    };
    // Open chains from their free ends first, then the loops.
    for (n, d) in degree.iter().enumerate() {
        if *d == 1 {
            let chain = walk(n, &mut used);
            if !chain.is_empty() {
                open.push(chain);
            }
        }
    }
    while let Some(i) = (0..pieces.len()).find(|i| !used[*i]) {
        let (a, _) = links[i].expect("open");
        loops.push(walk(a, &mut used));
    }
    Ok((loops, open))
}

/// The area a planar face's boundary bounds (mitcad#3535: Thin Extrude of
/// a body face), as profile regions in `frame`, the face's plane: the
/// boundary curves (model space) joined into loops, the outer loop
/// bounding the region and the loops inside it its holes, as a sketch
/// region's. The segments are named `c1`, `c2`, … in the order the curves
/// come. Refused in words where the boundary does not close.
pub(crate) fn boundary_regions(
    frame: &SketchFrame,
    boundary: Vec<Curve3>,
) -> Result<Vec<ProfileRegion>, String> {
    if boundary.is_empty() {
        return Err("the face has no boundary edges to follow".to_owned());
    }
    let pieces: Vec<Piece> = boundary
        .into_iter()
        .enumerate()
        .map(|(i, curve)| Piece {
            entry: 0,
            curve: PathCurve {
                name: boundary_curve(i).curve_name(),
                curve,
            },
        })
        .collect();
    let (loops, open) = link_pieces(&pieces)
        .map_err(|_| "the face's boundary edges do not make loops".to_owned())?;
    if !open.is_empty() {
        return Err("the face's boundary edges do not close".to_owned());
    }
    let ids: Vec<CurveId> = (0..pieces.len())
        .map(|i| CurveId::Curve(boundary_curve(i)))
        .collect();
    let samples: Vec<Vec<[f64; 3]>> = pieces
        .iter()
        .map(|p| path::samples(&p.curve.curve))
        .collect();
    loop_regions(frame, &pieces, &ids, &samples, &loops)
}

/// The areas closed loops of body edges bound (mitcad#5020: a profile of
/// body edges for Extrude and Revolve), as profile regions in `frame`, the
/// edges' plane: the curves (model space, named `c1`, `c2`, … as
/// [`boundary_curve`] names them) joined end to end into loops, each loop
/// inside an even number of others bounding a region and those directly
/// inside it its holes, as a sketch region's. None when they make an open
/// chain (a surface's only); refused in words where more than two of them
/// meet at one point.
pub(crate) fn edge_regions(
    frame: &SketchFrame,
    curves: &[PathCurve],
) -> Result<Option<Vec<ProfileRegion>>, String> {
    if curves.is_empty() {
        return Err("no edges selected".to_owned());
    }
    let pieces: Vec<Piece> = curves
        .iter()
        .map(|curve| Piece {
            entry: 0,
            curve: curve.clone(),
        })
        .collect();
    let (loops, open) = link_pieces(&pieces).map_err(|_| {
        "the selected edges do not make loops: more than two of them meet at one point".to_owned()
    })?;
    if !open.is_empty() {
        return Ok(None);
    }
    let ids: Vec<CurveId> = (0..pieces.len())
        .map(|i| CurveId::Curve(boundary_curve(i)))
        .collect();
    let samples: Vec<Vec<[f64; 3]>> = pieces
        .iter()
        .map(|p| path::samples(&p.curve.curve))
        .collect();
    loop_regions(frame, &pieces, &ids, &samples, &loops).map(Some)
}

/// The id [`boundary_regions`] names the `i`-th boundary curve by: `c1`
/// for the first.
pub(crate) fn boundary_curve(i: usize) -> EntityUid {
    EntityUid(u32::try_from(i + 1).unwrap_or(u32::MAX))
}

impl Assembled {
    /// The id a segment of a piece names its curve by: the first entry's
    /// sketch's curves `c<n>`, another sketch's `s<sketch>.c<n>`.
    fn curve_id(&self, piece: &Piece) -> Result<CurveId, String> {
        let uid = EntityUid::parse_curve(&piece.curve.name).map_err(|e| e.to_string())?;
        let sketch = self.sketches[piece.entry];
        Ok(if sketch == self.sketch {
            CurveId::Curve(uid)
        } else {
            CurveId::SketchCurve { sketch, curve: uid }
        })
    }

    /// The pieces in chains along them (the loops and the open chains),
    /// each running along its chain, named as segments name their curves:
    /// what a surface sweeps.
    pub fn chains(&self) -> Result<Vec<Vec<PathCurve>>, String> {
        self.loops
            .iter()
            .chain(&self.open)
            .map(|chain| {
                chain
                    .iter()
                    .map(|(i, forward)| {
                        let piece = &self.pieces[*i];
                        let curve = if *forward {
                            piece.curve.curve.clone()
                        } else {
                            reversed(piece.curve.curve.clone())
                        };
                        Ok(PathCurve {
                            name: self.curve_id(piece)?.to_string(),
                            curve,
                        })
                    })
                    .collect()
            })
            .collect()
    }

    /// The pieces as they were drawn, in the order listed, named as
    /// [`Self::chains`] names them.
    pub fn drawn(&self) -> Result<Vec<PathCurve>, String> {
        self.pieces
            .iter()
            .map(|piece| {
                Ok(PathCurve {
                    name: self.curve_id(piece)?.to_string(),
                    curve: piece.curve.curve.clone(),
                })
            })
            .collect()
    }

    /// Whether every chain is a closed loop; refused in words otherwise,
    /// naming for agents where a curve ends with nothing going on.
    pub fn closed(&self) -> Result<(), String> {
        let Some(chain) = self.open.first() else {
            return Ok(());
        };
        let (i, forward) = chain[0];
        let piece = &self.pieces[i];
        let (a, b) = curve_ends(&piece.curve.curve).expect("an open chain's piece is open");
        let end = if forward { a } else { b };
        Err(crate::notice::said(
            "the profile's curves do not close: a curve ends with no curve going on",
            format!(
                "the profile's curves do not close: {} {} ends at {} with no curve going on",
                self.names[piece.entry],
                piece.curve.name,
                point_text(end)
            ),
        ))
    }

    /// The areas the loops bound, as profile regions, with the frame of the
    /// plane they lie in: the first entry's sketch's, or for a 3D sketch's
    /// curves that leave its sketch plane, the plane they all lie in
    /// ([`loops_frame`], mitcad#4223). Each loop that lies inside an even
    /// number of others bounds a region, those directly inside it its
    /// holes. Refused in words where a loop is open or a curve leaves the
    /// plane.
    pub fn regions_in_plane(&self) -> Result<(SketchFrame, Vec<ProfileRegion>), String> {
        self.closed()?;
        let ids = self
            .pieces
            .iter()
            .map(|p| self.curve_id(p))
            .collect::<Result<Vec<_>, _>>()?;
        plane_regions(
            &self.output.frame,
            self.spatial,
            &self.pieces,
            &self.names,
            &ids,
            &self.loops,
        )
    }
}

/// The areas closed `loops` of `pieces` bound, with the frame of the plane
/// they lie in ([`Assembled::regions_in_plane`]): `sketch_frame`, or with
/// `spatial` (a 3D sketch's curves) the plane they all lie in. `names` are
/// the entries' sketches for messages, `ids` each piece's curve.
fn plane_regions(
    sketch_frame: &SketchFrame,
    spatial: bool,
    pieces: &[Piece],
    names: &[String],
    ids: &[CurveId],
    loops: &[Vec<(usize, bool)>],
) -> Result<(SketchFrame, Vec<ProfileRegion>), String> {
    // Each piece's sampled points.
    let samples: Vec<Vec<[f64; 3]>> = pieces
        .iter()
        .map(|p| path::samples(&p.curve.curve))
        .collect();
    let tolerance = plane_tolerance(&samples);
    let off = |frame: &SketchFrame| {
        let normal = frame.normal();
        samples.iter().any(|points| {
            points
                .iter()
                .any(|p| dot(sub(*p, frame.origin), normal).abs() > tolerance)
        })
    };
    let frame = if spatial && off(sketch_frame) {
        loops_frame(sketch_frame, &samples, loops)
            .filter(|frame| !off(frame))
            .unwrap_or(*sketch_frame)
    } else {
        *sketch_frame
    };
    let normal = frame.normal();
    for (piece, points) in pieces.iter().zip(&samples) {
        if points
            .iter()
            .any(|p| dot(sub(*p, frame.origin), normal).abs() > tolerance)
        {
            return Err(crate::notice::said(
                "the profile's curves do not lie in one plane",
                format!(
                    "the profile's curves do not lie in one plane: {} {} leaves the plane of {}",
                    names[piece.entry], piece.curve.name, names[0]
                ),
            ));
        }
    }
    let regions = loop_regions(&frame, pieces, ids, &samples, loops)?;
    Ok((frame, regions))
}

/// The frame of the plane closed `loops` of pieces (each piece's sampled
/// points in `samples`) lie in, made from the sketch's `frame`
/// (mitcad#4223, see the module documentation): None where the loops span
/// no plane (their points on one line). Whether they all lie in it is the
/// caller's to check.
fn loops_frame(
    frame: &SketchFrame,
    samples: &[Vec<[f64; 3]>],
    loops: &[Vec<(usize, bool)>],
) -> Option<SketchFrame> {
    // Each loop's outline in order; Newell's normal of each, added up, is
    // the normal of the plane closed polygons in one plane span.
    let mut sum = [0.0; 3];
    let mut points: Vec<[f64; 3]> = Vec::new();
    for chain in loops {
        let mut outline: Vec<[f64; 3]> = Vec::new();
        for (i, forward) in chain {
            let mut piece = samples[*i].clone();
            if !forward {
                piece.reverse();
            }
            outline.extend(piece);
        }
        for (k, p) in outline.iter().enumerate() {
            let q = outline[(k + 1) % outline.len()];
            sum[0] += (p[1] - q[1]) * (p[2] + q[2]);
            sum[1] += (p[2] - q[2]) * (p[0] + q[0]);
            sum[2] += (p[0] - q[0]) * (p[1] + q[1]);
        }
        points.extend(outline);
    }
    // A point of the plane: the points' centre.
    let n = points.len().max(1) as f64;
    let centre: [f64; 3] = std::array::from_fn(|k| points.iter().map(|p| p[k]).sum::<f64>() / n);
    frame_in_plane(frame, sum, centre)
}

/// The frame of the plane through `point` with a normal along `normal` (of
/// any length and sense), made from the sketch's `frame` as the module
/// documentation says (mitcad#4223); None for a normal of no length.
fn frame_in_plane(frame: &SketchFrame, normal: [f64; 3], point: [f64; 3]) -> Option<SketchFrame> {
    let mut normal = mitcad_vec3::unit(normal)?;
    // The sense nearer the sketch's normal, then its x and y axes.
    let toward = [frame.normal(), frame.x_axis, frame.y_axis]
        .into_iter()
        .map(|axis| dot(normal, axis))
        .find(|d| d.abs() > 1e-9)
        .unwrap_or(1.0);
    if toward < 0.0 {
        normal = mitcad_vec3::scale(normal, -1.0);
    }
    let along = |axis: [f64; 3]| {
        mitcad_vec3::unit_above(
            mitcad_vec3::add_scaled(axis, normal, -dot(axis, normal)),
            1e-6,
        )
    };
    let x_axis = along(frame.x_axis).or_else(|| along(frame.y_axis))?;
    let y_axis = mitcad_vec3::cross(normal, x_axis);
    let origin =
        mitcad_vec3::add_scaled(frame.origin, normal, -dot(sub(frame.origin, point), normal));
    Some(SketchFrame {
        origin,
        x_axis,
        y_axis,
    })
}

/// The areas closed `loops` of `pieces` bound, as profile regions in the
/// plane of `frame`: each loop that lies inside an even number of others
/// bounds a region, those directly inside it its holes. `ids` names each
/// piece's curve in the segments' keys; `samples` are each piece's points
/// (model space).
fn loop_regions(
    frame: &SketchFrame,
    pieces: &[Piece],
    ids: &[CurveId],
    samples: &[Vec<[f64; 3]>],
    loops: &[Vec<(usize, bool)>],
) -> Result<Vec<ProfileRegion>, String> {
    let uv = |p: [f64; 3]| {
        let d = sub(p, frame.origin);
        [dot(d, frame.x_axis), dot(d, frame.y_axis)]
    };
    // Each loop: its segments in order and its outline.
    let mut built: Vec<(Vec<ProfileSegment>, Vec<[f64; 2]>)> = Vec::new();
    for chain in loops {
        let mut segments = Vec::new();
        let mut outline = Vec::new();
        let m = chain.len();
        for (k, (i, forward)) in chain.iter().enumerate() {
            let piece = &pieces[*i];
            let (geometry, turned) = segment_geometry(&piece.curve.curve, frame)?;
            let own = ids[*i].clone();
            let key = if m == 1 {
                SegmentKey::closed(own)
            } else {
                let before = ids[chain[(k + m - 1) % m].0].clone();
                let after = ids[chain[(k + 1) % m].0].clone();
                // In the segment's own direction.
                if *forward != turned {
                    SegmentKey::with_ends(own, vec![before], vec![after])
                } else {
                    SegmentKey::with_ends(own, vec![after], vec![before])
                }
            };
            segments.push(ProfileSegment { key, geometry });
            let mut points: Vec<[f64; 2]> = samples[*i].iter().map(|p| uv(*p)).collect();
            if !forward {
                points.reverse();
            }
            outline.extend(points);
        }
        built.push((segments, outline));
    }
    // Pieces of one curve between the same curves are numbered.
    let mut seen: Vec<SegmentKey> = Vec::new();
    for (segments, _) in &mut built {
        for segment in segments {
            let count = seen.iter().filter(|k| **k == segment.key).count();
            seen.push(segment.key.clone());
            if count > 0 {
                segment.key.occurrence = Some(count as u32);
            }
        }
    }
    let areas: Vec<f64> = built.iter().map(|(_, o)| signed_area(o)).collect();
    // How many loops each lies inside (a loop meets no other).
    let inside = |i: usize, j: usize| {
        i != j
            && areas[j].abs() > areas[i].abs()
            && built[i]
                .1
                .first()
                .is_some_and(|p| contains(&built[j].1, *p))
    };
    let depth: Vec<usize> = (0..built.len())
        .map(|i| (0..built.len()).filter(|j| inside(i, *j)).count())
        .collect();
    let mut regions = Vec::new();
    for outer in (0..built.len()).filter(|i| depth[*i].is_multiple_of(2)) {
        let as_loop = |i: usize, counter_clockwise: bool| {
            let mut segments = built[i].0.clone();
            if (areas[i] > 0.0) != counter_clockwise {
                segments.reverse();
            }
            ProfileLoop { segments }
        };
        let mut loops = vec![as_loop(outer, true)];
        for hole in (0..built.len()).filter(|h| depth[*h] == depth[outer] + 1 && inside(*h, outer))
        {
            loops.push(as_loop(hole, false));
        }
        let key = RegionKey::new(loops[0].segments.iter().map(|s| s.key.clone()))
            .ok_or("a loop of the profile has no curves")?;
        regions.push(ProfileRegion { key, loops });
    }
    Ok(regions)
}

/// The area of an outline, positive counter-clockwise.
fn signed_area(outline: &[[f64; 2]]) -> f64 {
    let n = outline.len();
    (0..n)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// Whether the point lies inside the outline (even-odd).
fn contains(outline: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = outline.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            inside = !inside;
        }
    }
    inside
}

/// A curve in the plane of `frame` as a segment's geometry, and whether it
/// runs the other way from the curve (a conic turned round so that it runs
/// counter-clockwise about the frame's normal, as segments' arcs do).
fn segment_geometry(
    curve: &Curve3,
    frame: &SketchFrame,
) -> Result<(SegmentGeometry, bool), String> {
    let uv = |p: [f64; 3]| {
        let d = sub(p, frame.origin);
        [dot(d, frame.x_axis), dot(d, frame.y_axis)]
    };
    let angle = |v: [f64; 3]| dot(v, frame.y_axis).atan2(dot(v, frame.x_axis));
    match curve {
        Curve3::Line { start, end } => Ok((
            SegmentGeometry::Line {
                start: uv(*start),
                end: uv(*end),
            },
            false,
        )),
        Curve3::Conic { normal, .. } => {
            let turned = dot(*normal, frame.normal()) < 0.0;
            let conic = if turned {
                reversed(curve.clone())
            } else {
                curve.clone()
            };
            let Curve3::Conic {
                center,
                x_axis,
                major,
                minor,
                start,
                end,
                closed,
                ..
            } = conic
            else {
                unreachable!("a conic turned round is a conic");
            };
            let rotation = angle(x_axis);
            let center = uv(center);
            let circle = (major - minor).abs() <= 1e-12 * major.max(1.0);
            let geometry = match (closed, circle) {
                (true, true) => SegmentGeometry::Circle {
                    center,
                    radius: major,
                    start: start + rotation,
                },
                (true, false) => SegmentGeometry::Ellipse {
                    center,
                    major_radius: major,
                    minor_radius: minor,
                    rotation,
                },
                (false, true) => SegmentGeometry::Arc {
                    center,
                    radius: major,
                    start_angle: start + rotation,
                    end_angle: end + rotation,
                },
                (false, false) => SegmentGeometry::EllipseArc {
                    center,
                    major_radius: major,
                    minor_radius: minor,
                    rotation,
                    start_angle: start,
                    end_angle: end,
                },
            };
            Ok((geometry, turned))
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let span = knots.last().copied().unwrap_or(0.0) - knots.first().copied().unwrap_or(0.0);
            let mut distinct: Vec<f64> = Vec::new();
            let mut multiplicities: Vec<u32> = Vec::new();
            for k in knots {
                match distinct.last() {
                    Some(last) if (k - last).abs() <= 1e-12 * span.abs().max(1.0) => {
                        *multiplicities.last_mut().expect("with its knot") += 1;
                    }
                    _ => {
                        distinct.push(*k);
                        multiplicities.push(1);
                    }
                }
            }
            Ok((
                SegmentGeometry::BSpline {
                    degree: *degree,
                    poles: poles.iter().map(|p| uv(*p)).collect(),
                    weights: weights.clone(),
                    knots: distinct,
                    multiplicities,
                    periodic: false,
                },
                false,
            ))
        }
        Curve3::Helix { .. } | Curve3::Point(_) => {
            Err("a helix or a point cannot bound a profile".to_owned())
        }
    }
}

/// The profile regions of a profile of curves (a solid extrusion's,
/// revolution's or sweep's) and the evaluated sketch whose frame they are
/// in: what [`super::extrude::profile_regions`] gives for a sketch's
/// profiles.
pub(crate) fn profile_regions<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    entries: &[ProfileCurves],
) -> Result<(Arc<SketchOutput>, Vec<ProfileRegion>), String> {
    let assembled = assemble(ctx, entries)?;
    let (frame, regions) = assembled.regions_in_plane()?;
    if frame == assembled.output.frame {
        return Ok((assembled.output.clone(), regions));
    }
    // A 3D sketch's loops in a plane of their own (mitcad#4223): the
    // sketch in that plane, so that what takes them goes along its normal.
    let output = SketchOutput {
        frame,
        plane: frame,
        base: frame,
        ..(*assembled.output).clone()
    };
    Ok((Arc::new(output), regions))
}

// The closed flat profiles a 3D sketch's curves bound out of its sketch
// plane (mitcad#7383).
pub mod spatial_loops;

#[cfg(test)]
#[path = "curve_loop_tests.rs"]
mod tests;
