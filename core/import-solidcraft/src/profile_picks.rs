// SPDX-License-Identifier: MIT
//! The profile selections of the formats after 63 (mitcad#7141), resolved
//! by the rules SolidCraft evaluates them with (its
//! `crates/doc/src/profile_refs.rs` and `crates/sketch/src/profiles.rs`):
//!
//! - the drawn material (`drawn_material`, `drawn_material_filled`): what a
//!   solid feature takes when nothing was picked ([`drawn_material`]);
//! - profiles by the sides of their curves (`sided_curves`, and the `sides`
//!   of a curve pick, [`sided`]);
//! - the letters of a text (`text_regions`, [`text_letters`]).
//!
//! All give indices into the sketch's regions.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mitcad_model::sketch::regions::{Region, RegionCurve, regions};
use mitcad_model::sketch::solve::Solved;
use mitcad_model::sketch::svg::interior_point;
use mitcad_solidcraft::kinds::{CurveSide, SidedCurve};
use mitcad_solidcraft::sketch::CurveKind;

use super::curve_loops::outer_curves;
use super::sketch::{SketchMade, inside, is_text_link, text_counters, text_curves};

type P = [f64; 2];

fn probe(r: &Region) -> Option<P> {
    interior_point(&r.outline, &r.holes, r.centroid)
}

fn holds(r: &Region, p: P) -> bool {
    inside(&r.outline, p) && !r.holes.iter().any(|h| inside(h, p))
}

/// Whether `p` lies inside a closed polygon the polygon winds round a
/// nonzero number of times.
pub(super) fn winds_round(poly: &[P], p: P) -> bool {
    let n = poly.len();
    let mut winding = 0i64;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let left = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
        if a[1] <= p[1] && b[1] > p[1] && left > 0.0 {
            winding += 1;
        } else if a[1] > p[1] && b[1] <= p[1] && left < 0.0 {
            winding -= 1;
        }
    }
    winding != 0
}

/// The regions the sketch's curves `want` (by MitCad's ids) bound alone.
fn alone(solved: &Solved, want: &BTreeSet<String>) -> Vec<Region> {
    let curves: Vec<RegionCurve> = solved
        .curves
        .iter()
        .filter(|(id, _)| want.contains(&id.curve_name()))
        .map(|(id, c)| RegionCurve::new(*id, c.clone()))
        .collect();
    regions(&curves)
}

/// The curves that bound profiles, by MitCad's ids: `drawn` leaves out the
/// ones a projection made (a text's outlines and an intersection's curves
/// count as drawn).
fn bounding_curves(made: &SketchMade, drawn: bool) -> BTreeSet<String> {
    let projections: Vec<&str> = made
        .sketch
        .links
        .iter()
        .filter(|l| {
            !is_text_link(l)
                && l.get("kind").and_then(serde_json::Value::as_str) != Some("intersect")
        })
        .filter_map(|l| l.get("id").and_then(serde_json::Value::as_str))
        .collect();
    made.sketch
        .curves
        .iter()
        .filter(|c| !c.is_construction())
        .filter(|c| !drawn || !c.link.as_deref().is_some_and(|l| projections.contains(&l)))
        .filter_map(|c| made.curves.get(&c.id).cloned())
        .collect()
}

/// How far apart two curve ends may lie and still be one corner (mm;
/// SolidCraft's `ENDPOINT_JOIN_TOL`).
const JOIN: f64 = 1e-6;

/// The closed drawn loops: closed curves on their own, and runs of open
/// curves end to end through corners where exactly two curve ends meet.
/// Each is its curves and its polygon.
fn drawn_loops(solved: &Solved, drawn: &BTreeSet<String>) -> Vec<(Vec<String>, Vec<P>)> {
    let mut out = Vec::new();
    let mut corners: Vec<P> = Vec::new();
    let mut corner = |p: P| {
        let at = corners
            .iter()
            .position(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= JOIN);
        at.unwrap_or_else(|| {
            corners.push(p);
            corners.len() - 1
        })
    };
    let mut open: Vec<(String, Vec<P>, usize, usize)> = Vec::new();
    for (id, curve) in &solved.curves {
        let id = id.curve_name();
        if !drawn.contains(&id) {
            continue;
        }
        let (t0, t1) = curve.domain();
        let points: Vec<P> = curve
            .sample_params(t0, t1)
            .into_iter()
            .map(|t| curve.point(t))
            .collect();
        let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
            continue;
        };
        if curve.is_closed() || (a[0] - b[0]).hypot(a[1] - b[1]) <= JOIN {
            out.push((vec![id], points));
        } else {
            let (u, v) = (corner(a), corner(b));
            open.push((id, points, u, v));
        }
    }
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, (_, _, u, v)) in open.iter().enumerate() {
        at.entry(*u).or_default().push(k);
        at.entry(*v).or_default().push(k);
    }
    let mut used = vec![false; open.len()];
    for first in 0..open.len() {
        if used[first] {
            continue;
        }
        let start = open[first].2;
        let (mut k, mut from) = (first, start);
        let mut run: Vec<(usize, bool)> = Vec::new();
        let mut closed = false;
        while !used[k] {
            used[k] = true;
            let (_, _, u, v) = &open[k];
            let reversed = from != *u;
            run.push((k, reversed));
            let far = if reversed { *u } else { *v };
            if far == start {
                closed = true;
                break;
            }
            let next = at
                .get(&far)
                .filter(|ends| ends.len() == 2)
                .and_then(|ends| ends.iter().copied().find(|e| *e != k));
            let Some(next) = next else { break };
            (k, from) = (next, far);
        }
        if !closed || at.get(&start).is_none_or(|e| e.len() != 2) {
            continue;
        }
        let mut curves = Vec::new();
        let mut polygon: Vec<P> = Vec::new();
        for (k, reversed) in run {
            let (id, points, ..) = &open[k];
            curves.push(id.clone());
            if reversed {
                polygon.extend(points.iter().rev());
            } else {
                polygon.extend(points);
            }
        }
        out.push((curves, polygon));
    }
    out
}

/// Which of `found` (regions of the drawn curves) are gaps between drawn
/// loops: regions that loops crossing each other shut off, but that lie
/// inside none of the loops of that group (the middle of four closed
/// strips laid out as a #).
fn gaps(found: &[Region], loops: &[(Vec<String>, Vec<P>)], filled: bool) -> Vec<bool> {
    fn root(group: &[usize], mut i: usize) -> usize {
        while group[i] != i {
            i = group[i];
        }
        i
    }
    let loop_of: HashMap<&str, usize> = loops
        .iter()
        .enumerate()
        .flat_map(|(l, (curves, _))| curves.iter().map(move |c| (c.as_str(), l)))
        .collect();
    // The loops round each region; None when another curve bounds it too.
    let around: Vec<Option<BTreeSet<usize>>> = found
        .iter()
        .map(|r| {
            outer_curves(r)
                .iter()
                .map(|c| loop_of.get(c.as_str()).copied())
                .collect()
        })
        .collect();
    let mut group: Vec<usize> = (0..loops.len()).collect();
    for ls in around.iter().flatten() {
        let mut ls = ls.iter();
        if let Some(&first) = ls.next() {
            for &l in ls {
                let (a, b) = (root(&group, first), root(&group, l));
                group[b] = a;
            }
        }
    }
    let group: Vec<usize> = (0..loops.len()).map(|l| root(&group, l)).collect();
    let within = |l: usize, p: P| {
        if filled {
            winds_round(&loops[l].1, p)
        } else {
            inside(&loops[l].1, p)
        }
    };
    found
        .iter()
        .zip(&around)
        .map(|(r, ls)| {
            let Some(first) = ls.as_ref().and_then(|ls| ls.first()) else {
                return false;
            };
            let Some(p) = probe(r) else { return false };
            let mine = group[*first];
            !(0..loops.len()).any(|l| group[l] == mine && within(l, p))
        })
        .collect()
}

/// What a solid feature takes when nothing was picked: every drawn profile,
/// a loop inside another its hole and a gap between crossing loops open;
/// projected references neither add to it nor cut it, unless nothing drawn
/// makes a profile. `filled`: what a loop crossing itself covers twice is
/// material (`drawn_material_filled`).
pub(super) fn drawn_material(
    made: &SketchMade,
    solved: &Solved,
    all: &[&Region],
    filled: bool,
) -> Vec<usize> {
    let mut curves = bounding_curves(made, true);
    let mut found = alone(solved, &curves);
    if found.is_empty() {
        curves = bounding_curves(made, false);
        found = all.iter().map(|r| (*r).clone()).collect();
    }
    let gap = gaps(&found, &drawn_loops(solved, &curves), filled);
    let text = text_curves(made);
    let refs: Vec<&Region> = found.iter().collect();
    let counter = text_counters(&refs, &text, &outer_curves);
    let nested = found.iter().any(|r| !r.holes.is_empty()) || gap.contains(&true);
    let taken: Vec<&Region> = found
        .iter()
        .enumerate()
        .filter(|(i, r)| {
            if !nested {
                return !counter[*i];
            }
            let Some(p) = probe(r) else { return false };
            let depth = found
                .iter()
                .filter(|other| other.holes.iter().any(|h| inside(h, p)))
                .count();
            !gap[*i] && depth % 2 == 0
        })
        .map(|(_, r)| r)
        .collect();
    // The sketch's regions inside them: a projected edge may cut a drawn
    // region in two.
    all.iter()
        .enumerate()
        .filter(|(_, r)| probe(r).is_some_and(|p| taken.iter().any(|t| holds(t, p))))
        .map(|(i, _)| i)
        .collect()
}

/// The side of each curve of `r`'s outer loop that the region lies on, by
/// MitCad's curve ids; None when a curve is not a line, an arc or a circle.
fn sides_of(made: &SketchMade, r: &Region) -> Option<BTreeMap<String, CurveSide>> {
    let round: HashMap<&str, bool> = made
        .sketch
        .curves
        .iter()
        .filter_map(|c| {
            let round = match c.kind {
                CurveKind::Line { .. } => false,
                CurveKind::Circle { .. } | CurveKind::Arc { .. } => true,
                _ => return None,
            };
            Some((made.curves.get(&c.id)?.as_str(), round))
        })
        .collect();
    let outer = r.profile.loops.first()?;
    let mut reversed = outer.reversed();
    // The loop walked counter-clockwise, with the region on its left.
    let walk: Vec<P> = outer
        .segments
        .iter()
        .zip(&reversed)
        .flat_map(|(s, back)| {
            let mut points = s.geometry.sample();
            if *back {
                points.reverse();
            }
            points
        })
        .collect();
    let twice: f64 = (0..walk.len())
        .map(|i| {
            let (a, b) = (walk[i], walk[(i + 1) % walk.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    if twice < 0.0 {
        for back in &mut reversed {
            *back = !*back;
        }
    }
    let mut sides = BTreeMap::new();
    for (segment, back) in outer.segments.iter().zip(reversed) {
        let id = segment.key.curve.to_string();
        // Arcs and circles run counter-clockwise in their own direction.
        let side = match (*round.get(id.as_str())?, back) {
            (true, false) => CurveSide::Inside,
            (true, true) => CurveSide::Outside,
            (false, false) => CurveSide::Left,
            (false, true) => CurveSide::Right,
        };
        let found = sides.entry(id).or_insert(side);
        if *found != side {
            *found = CurveSide::Both;
        }
    }
    Some(sides)
}

/// The profiles a loop of curves with their sides names: the one with the
/// same curves on the same sides; else the pieces another curve cut that
/// region into, while its curves alone still bound it; else the one that
/// shares the most of the curves on the same sides (at least half) and lies
/// on the other side of none. A tie is not guessed. `strict` leaves out the
/// last step (the sides saved beside a curve pick only tell twins apart).
pub(super) fn sided(
    made: &SketchMade,
    solved: &Solved,
    all: &[&Region],
    picked: &[SidedCurve],
    strict: bool,
) -> Result<Vec<usize>, String> {
    let lost = "no profile lies on the picked sides of its curves";
    // A curve that did not come in keeps its own id, which bounds nothing.
    let want: BTreeMap<String, CurveSide> = picked
        .iter()
        .map(|s| {
            let id = made.curves.get(&s.curve).unwrap_or(&s.curve);
            (id.clone(), s.side)
        })
        .collect();
    if want.is_empty() || want.len() != picked.len() {
        return Err("a profile picked by its sides lists no curve, or a curve twice".to_owned());
    }
    let sides: Vec<Option<BTreeMap<String, CurveSide>>> =
        all.iter().map(|r| sides_of(made, r)).collect();
    let exact: Vec<usize> = (0..all.len())
        .filter(|&i| sides[i].as_ref() == Some(&want))
        .collect();
    match exact.as_slice() {
        [i] => return Ok(vec![*i]),
        [] => {}
        _ => return Err("several profiles lie on the picked sides of its curves".to_owned()),
    }
    let curves: BTreeSet<String> = want.keys().cloned().collect();
    if curves.is_subset(&bounding_curves(made, false)) {
        let bounded: Vec<Region> = alone(solved, &curves)
            .into_iter()
            .filter(|r| sides_of(made, r).as_ref() == Some(&want))
            .collect();
        if let [region] = bounded.as_slice() {
            let pieces = joined_pieces(all, region, &curves);
            if !pieces.is_empty() {
                return Ok(pieces);
            }
        }
    }
    if strict {
        return Err(lost.to_owned());
    }
    // (index, curves on the same side, curves the pick does not have).
    let scored: Vec<(usize, usize, usize)> = sides
        .iter()
        .enumerate()
        .filter_map(|(i, found)| {
            let found = found.as_ref()?;
            let mut shared = 0;
            for (id, side) in found {
                match want.get(id) {
                    Some(saved) if saved != side => return None,
                    Some(_) => shared += 1,
                    None => {}
                }
            }
            Some((i, shared, found.len() - shared))
        })
        .collect();
    let best = scored.iter().map(|s| s.1).max().unwrap_or(0);
    if best == 0 || best * 2 < want.len() {
        return Err(lost.to_owned());
    }
    let fewest = scored.iter().filter(|s| s.1 == best).map(|s| s.2).min();
    let chosen: Vec<usize> = scored
        .iter()
        .filter(|s| s.1 == best && Some(s.2) == fewest)
        .map(|s| s.0)
        .collect();
    match chosen.as_slice() {
        [i] => Ok(vec![*i]),
        _ => Err(lost.to_owned()),
    }
}

/// The regions inside `region` that join up with the curves `saved`: taken
/// when the outer loop has one of them, or a curve of the outer loop of a
/// region taken. An island inside shares none and stays a hole.
fn joined_pieces(all: &[&Region], region: &Region, saved: &BTreeSet<String>) -> Vec<usize> {
    let candidates: Vec<(usize, Vec<String>)> = all
        .iter()
        .enumerate()
        .filter(|(_, r)| probe(r).is_some_and(|p| holds(region, p)))
        .map(|(i, r)| (i, outer_curves(r)))
        .collect();
    let mut reached = saved.clone();
    let mut taken = BTreeSet::new();
    loop {
        let before = taken.len();
        for (i, curves) in &candidates {
            if curves.iter().any(|c| reached.contains(c)) && taken.insert(*i) {
                reached.extend(curves.iter().cloned());
            }
        }
        if taken.len() == before {
            return taken.into_iter().collect();
        }
    }
}

/// The letters of the texts `links`, their counters left open. A letter
/// other curves cut into is refused: which of its pieces the text meant
/// cannot be told.
pub(super) fn text_letters(
    made: &SketchMade,
    all: &[&Region],
    links: &[String],
) -> Result<Vec<usize>, String> {
    let distinct: BTreeSet<&String> = links.iter().collect();
    if links.is_empty() || distinct.len() != links.len() {
        return Err("a text profile selection needs a list of different texts".to_owned());
    }
    let owner: HashMap<&str, &str> = made
        .sketch
        .curves
        .iter()
        .filter_map(|c| {
            let link = c.link.as_deref().filter(|l| links.iter().any(|w| w == l))?;
            Some((made.curves.get(&c.id)?.as_str(), link))
        })
        .collect();
    let counters = text_counters(all, &text_curves(made), &outer_curves);
    let mut letters = Vec::new();
    for (i, r) in all.iter().enumerate() {
        let curves = outer_curves(r);
        let Some(text) = curves.iter().find_map(|c| owner.get(c.as_str())) else {
            continue;
        };
        if !curves.iter().all(|c| owner.get(c.as_str()) == Some(text)) {
            return Err("other curves of the sketch cut into the picked text's letters".to_owned());
        }
        if !counters[i] {
            letters.push(i);
        }
    }
    if letters.is_empty() {
        return Err("the picked text has no letters in the sketch".to_owned());
    }
    Ok(letters)
}
