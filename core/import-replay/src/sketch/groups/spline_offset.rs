// SPDX-License-Identifier: MIT
//! Offsets of chains with a spline (mitcad#3977), an ellipse or an
//! elliptical arc (mitcad#4014). MitCad computes the offset of such a
//! chain itself, a *derived* offset (`sketch.offset`): its curves follow
//! the source after every solve, a spline's or an ellipse's offset as a
//! cubic B-spline of its own within 1e-4 mm of the exact offset. The file's
//! offset curves are those of another program's construction, so they are
//! not kept as they are: the import computes MitCad's offset of the file's
//! source chain, at the file's distance, with sharp outer corners (where
//! the chain turns away from the offset the curves run on to where they
//! cross, a spline's offset straight along its end tangent) or round ones
//! (an arc about the corner), on either side, and keeps the first that
//! makes the file's offset curves within the import's geometric tolerance.
//! Each of the file's curves is then that offset's result: lines and arcs
//! as they are (a line turned to run along the chain), a spline with the
//! knots and control points MitCad's offset gives it (the stored curve's
//! own control points are left out). An elliptical arc's offset runs on
//! straight along its end tangent at a sharp outer corner as a spline's
//! does; a whole ellipse is a chain of its own, its offset one closed
//! spline that starts and ends at one point.

use std::collections::HashSet;

use mitcad_model::sketch::geometry::{Curve2, Nurbs, angle_after};
use mitcad_model::sketch::offset::{Computed, Made, compute_derived, spline_nurbs};
use mitcad_vec3::vec2::distance as dist;
use mitcad_vec3::vec2::{dot, norm, sub};
use serde_json::{Value, json};

use super::{Group, Kind, P2, Sketch, TOL};
use crate::refs::geometric_tolerance;

/// How many points of one curve are checked to lie on the other.
const SAMPLES: usize = 200;

/// The kinds of curves whose offset MitCad computes itself (a derived
/// offset): splines, ellipses and elliptical arcs.
const DERIVED_KINDS: [&str; 3] = ["spline", "ellipse", "elliptical_arc"];

/// Whether an offset's source chain or its offset curves hold a spline, an
/// ellipse or an elliptical arc (mitcad#4014), whose offset MitCad
/// computes itself.
pub(super) fn is_derived(
    s: &Sketch<'_>,
    parents: &[(String, Kind)],
    children: &[(String, Kind)],
) -> bool {
    parents.iter().chain(children).any(|(n, _)| {
        s.entity(n).is_ok_and(|e| {
            e["type"]
                .as_str()
                .is_some_and(|t| DERIVED_KINDS.contains(&t))
        })
    })
}

/// Whether an offset of lines and arcs with round corner arcs runs on at
/// another outer corner (mitcad#4016: the offsets on either side run on to
/// where they cross, and an arc closes only a corner whose offsets do not
/// cross): MitCad's derived offset with round outer corners does not make
/// the file's offset curves, the one with sharp corners does. Such an
/// offset is then made as [`derived`] makes one.
pub(super) fn runs_on(
    s: &Sketch<'_>,
    parents: &[(String, Kind)],
    children: &[(String, Kind)],
    distance: f64,
) -> bool {
    !makes(s, parents, children, distance, false) && makes(s, parents, children, distance, true)
}

/// Whether MitCad's derived offset of the source chain at `distance`, on
/// either side, with sharp or round outer corners, makes the file's offset
/// curves within the import's geometric tolerance.
fn makes(
    s: &Sketch<'_>,
    parents: &[(String, Kind)],
    children: &[(String, Kind)],
    distance: f64,
    sharp: bool,
) -> bool {
    let names: Vec<String> = parents.iter().map(|(n, _)| n.clone()).collect();
    let Ok((chain, closed, _)) = chain_of(s, &names) else {
        return false;
    };
    let Ok(sources) = chain
        .iter()
        .map(|(n, forward)| Ok((curve_of(s, n)?, *forward)))
        .collect::<Result<Vec<_>, String>>()
    else {
        return false;
    };
    let name = |i: usize| chain[i].0.clone();
    let tol = geometric_tolerance();
    [-distance, distance].into_iter().any(|d| {
        compute_derived(&sources, d, closed, None, sharp, &name)
            .is_ok_and(|computed| matched(s, &computed, children, tol).is_some())
    })
}

/// The offset of a chain with a spline, an ellipse or an elliptical arc as
/// MitCad's derived offset: its record, the file's spline results made
/// anew, the points those leave. `distance` in millimetres; `value` the
/// record's distance (a parameter).
pub(super) fn derived(
    s: &mut Sketch<'_>,
    parents: &[(String, Kind)],
    children: &[(String, Kind)],
    distance: f64,
    value: Value,
    g: &mut Group,
) -> Result<(), String> {
    let names: Vec<String> = parents.iter().map(|(n, _)| n.clone()).collect();
    let (chain, closed, joins) = match chain_of(s, &names) {
        Ok(c) => c,
        Err(e) => {
            if crate::tracing() {
                let ends = |n: &String| {
                    ends_of(s, n).ok().flatten().map(|(a, b)| {
                        let at = |p: &String| s.point(p).ok();
                        (at(&a), a, at(&b), b)
                    })
                };
                let kinds = |list: &[(String, Kind)]| {
                    list.iter()
                        .map(|(n, _)| {
                            let kind = s.entity(n).ok().map(|e| e["type"].to_string());
                            (n.clone(), kind, ends(n))
                        })
                        .collect::<Vec<_>>()
                };
                eprintln!(
                    "import:   offset sources {:?}; results {:?}",
                    kinds(parents),
                    kinds(children)
                );
            }
            return Err(e);
        }
    };
    let sources = chain
        .iter()
        .map(|(n, forward)| Ok((curve_of(s, n)?, *forward)))
        .collect::<Result<Vec<_>, String>>()?;
    // A whole ellipse alone: its offset is one closed spline, whose start
    // and end are one point.
    let single_closed = sources.len() == 1 && sources[0].0.is_closed();
    let name = |i: usize| chain[i].0.clone();
    let tol = geometric_tolerance();
    let mut found = None;
    let mut reason = None;
    'tries: for sharp in [true, false] {
        for d in [-distance, distance] {
            match compute_derived(&sources, d, closed, None, sharp, &name) {
                Ok(computed) => {
                    if let Some(m) = matched(s, &computed, children, tol) {
                        found = Some((computed, m, sharp, d));
                        break 'tries;
                    }
                }
                Err(e) => reason = Some(e),
            }
        }
    }
    let Some((computed, (results, corners), sharp, d)) = found else {
        if crate::tracing() {
            eprintln!("import:   spline offset of {names:?}: no match ({reason:?})");
        }
        return Err(
            "the offset MitCad computes of its source curves is not where the file has its \
             offset curves"
                .to_owned(),
        );
    };
    let m = computed.made.len();
    let simple = computed.next.iter().enumerate().all(|(k, next)| {
        *next
            == if k + 1 < m {
                Some(k + 1)
            } else if closed && m > 1 {
                Some(0)
            } else {
                None
            }
    });
    if !simple || !computed.left.is_empty() {
        return Err("the offset falls into several outlines".to_owned());
    }
    // The file's own points (those of its point list) stay; the points
    // made for a stored curve's control points go with the curve.
    let file_points: HashSet<String> = s
        .ids
        .map
        .values()
        .filter(|(_, k)| *k == Kind::Point)
        .map(|(n, _)| format!("p{n}"))
        .collect();
    for (made, child) in computed.made.iter().zip(&results) {
        let e = s.entity(child)?.clone();
        match made {
            // A line runs along the chain, as the offset writes it.
            Made::Line(a, _) => {
                let start = e["start"].as_str().ok_or("no start")?;
                if dist(s.point(start)?, *a) > tol {
                    let mut r = e.clone();
                    r["start"] = e["end"].clone();
                    r["end"] = e["start"].clone();
                    g.replaced.push(r);
                }
            }
            Made::Spline { knots, control } => {
                let old: Vec<String> = e["control"]
                    .as_array()
                    .ok_or("no control points")?
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                let (Some(first), Some(last)) = (old.first(), old.last()) else {
                    return Err("no control points".to_owned());
                };
                let (from, to) = if dist(s.point(first)?, control[0]) <= tol {
                    (first.clone(), last.clone())
                } else {
                    (last.clone(), first.clone())
                };
                // Its ends: the file's points, else points of its own (not
                // fixed: the offset moves them). A closed spline (the
                // offset of a whole ellipse) starts and ends at one point,
                // the file's where it starts the curve at the same place.
                let n = control.len();
                let mut ids: Vec<String> = Vec::with_capacity(n);
                for (k, at) in control.iter().enumerate() {
                    let end = match k {
                        0 => Some(&from),
                        k if k + 1 == n => Some(&to),
                        _ => None,
                    };
                    if single_closed && k > 0 && k + 1 == n {
                        ids.push(ids[0].clone());
                        continue;
                    }
                    let own = match end {
                        Some(p) if single_closed => {
                            file_points.contains(p) && dist(s.point(p)?, *at) <= tol
                        }
                        Some(p) => file_points.contains(p),
                        None => false,
                    };
                    match end {
                        Some(p) if own => ids.push(p.clone()),
                        _ => {
                            let id = format!("p{}", s.fresh());
                            g.entities
                                .push(json!({"id": id, "type": "point", "at": at}));
                            ids.push(id);
                        }
                    }
                }
                let mut r = json!({"id": child, "type": "spline", "degree": 3,
                                   "control": ids,
                                   "knots": spline_nurbs(knots, control).knots});
                if e["construction"] == true {
                    r["construction"] = json!(true);
                }
                g.replaced.push(r);
                g.removed.extend(
                    old.into_iter()
                        .filter(|p| !file_points.contains(p) && !ids.contains(p)),
                );
            }
            _ => {}
        }
    }
    let curves: Vec<String> = chain.iter().map(|(n, _)| n.clone()).collect();
    let mut record = json!({"curves": curves, "distance": value, "left": d < 0.0,
                            "results": results, "derived": true});
    if !computed.dropped.is_empty() {
        record["dropped"] = json!(
            computed
                .dropped
                .iter()
                .map(|&i| curves[i].clone())
                .collect::<Vec<_>>()
        );
    }
    if !computed.merged.is_empty() {
        record["merged"] = json!(
            computed
                .merged
                .iter()
                .map(|&(c, into)| json!({"curve": curves[c], "into": curves[into]}))
                .collect::<Vec<_>>()
        );
    }
    if !corners.is_empty() {
        record["corners"] = json!(
            corners
                .iter()
                .map(|(j, arc)| json!({"join": j, "arc": arc}))
                .collect::<Vec<_>>()
        );
    }
    // A whole ellipse has no corners to be sharp.
    if sharp && !single_closed {
        record["sharp"] = json!(true);
    }
    if crate::tracing() {
        eprintln!(
            "import:   spline offset: sources {curves:?}, results {results:?}, dropped {:?}, \
             sharp {sharp}, left {}",
            computed.dropped,
            d < 0.0
        );
    }
    // Ends of the chain at one place with a point each: one end for the
    // model's offset through a Coincident (mitcad#4134).
    for (kept, joined) in joins {
        g.constraints
            .push(json!({"type": "coincident", "point": kept, "entity": joined}));
    }
    g.offsets.push(record);
    Ok(())
}

/// The ends of a source curve by point name: a line's, an arc's or an
/// elliptical arc's start and end, a spline's first and last control
/// points; None for a whole ellipse, which has no ends.
fn ends_of(s: &Sketch<'_>, name: &str) -> Result<Option<(String, String)>, String> {
    let e = s.entity(name)?;
    let pair = match e["type"].as_str() {
        Some("line" | "arc" | "elliptical_arc") => (e["start"].as_str(), e["end"].as_str()),
        Some("ellipse") => return Ok(None),
        Some("spline") => {
            let control = e["control"].as_array().ok_or("no control points")?;
            (
                control.first().and_then(Value::as_str),
                control.last().and_then(Value::as_str),
            )
        }
        Some(other) => return Err(format!("offsets of the kind {other} are not supported")),
        None => return Err("a curve of no kind".to_owned()),
    };
    match pair {
        (Some(a), Some(b)) => Ok(Some((a.to_owned(), b.to_owned()))),
        _ => Err("a curve without its end points".to_owned()),
    }
}

/// An offset's source chain ([`chain_of`]): the curves in chain order with
/// their directions, whether it is closed, and the joins of ends that lie
/// at one place with a point each.
type Chain = (Vec<(String, bool)>, bool, Vec<PointPair>);

/// Two points of a sketch by name: a curve's ends, or two ends joined.
type PointPair = (String, String);

/// The source curves in chain order with their directions (forward when a
/// curve runs from its start to its end along the chain), joined by shared
/// points as the model follows them: from a curve with a free end, else
/// from the first; and whether the chain is closed. A whole ellipse is a
/// chain of its own (mitcad#4014), not closed as a chain is.
///
/// Two ends of different curves that lie at one place with a point each,
/// no other end of the chain there, are one join too (mitcad#4134: linked
/// curves of two projections, an elliptical arc ending at a point of its
/// own where the next starts at another, 2e-12 mm apart, which the file's
/// offset follows as one chain). They are returned as (point, point) for
/// a Coincident each, through which the model follows the chain
/// (the sketch's `offset_joins`, mitcad#3832); the points keep
/// their ids, as linked curves' and fixed points are not merged.
fn chain_of(s: &Sketch<'_>, names: &[String]) -> Result<Chain, String> {
    let ends: Vec<Option<(String, String)>> = names
        .iter()
        .map(|n| ends_of(s, n))
        .collect::<Result<_, _>>()?;
    if let [None] = ends.as_slice() {
        return Ok((vec![(names[0].clone(), true)], false, Vec::new()));
    }
    let ends: Vec<(String, String)> = ends
        .into_iter()
        .collect::<Option<_>>()
        .ok_or("its source curves do not join into one chain")?;
    let (ends, joins) = joined_at_one_place(s, ends);
    let n = ends.len();
    let degree = |q: &str| ends.iter().filter(|(a, b)| a == q || b == q).count();
    let free = (0..n).find(|&i| degree(&ends[i].0) == 1 || degree(&ends[i].1) == 1);
    let closed = n > 1 && free.is_none();
    let first = free.unwrap_or(0);
    let forward = free.is_none() || degree(&ends[first].0) == 1;
    let mut used = vec![false; n];
    used[first] = true;
    let mut order = vec![(names[first].clone(), forward)];
    let mut at = if forward {
        ends[first].1.clone()
    } else {
        ends[first].0.clone()
    };
    while order.len() < n {
        let Some(i) = (0..n).find(|&i| !used[i] && (ends[i].0 == at || ends[i].1 == at)) else {
            return Err("its source curves do not join into one chain".to_owned());
        };
        used[i] = true;
        let forward = ends[i].0 == at;
        order.push((names[i].clone(), forward));
        at = if forward {
            ends[i].1.clone()
        } else {
            ends[i].0.clone()
        };
    }
    Ok((order, closed, joins))
}

/// The curves' `ends` with each end that lies at one place with exactly
/// one end of another curve, each with a point of its own that no other
/// curve ends at, named by that other end's point; and those joins as
/// (kept point, joined point). Places closer than [`TOL`] are one.
fn joined_at_one_place(
    s: &Sketch<'_>,
    mut ends: Vec<PointPair>,
) -> (Vec<PointPair>, Vec<PointPair>) {
    // Every end: its curve and its point.
    let all: Vec<(usize, String)> = ends
        .iter()
        .enumerate()
        .flat_map(|(i, (a, b))| [(i, a.clone()), (i, b.clone())])
        .collect();
    let alone = |p: &str| all.iter().filter(|(_, q)| q == p).count() == 1;
    let mut joins: Vec<(String, String)> = Vec::new();
    for (x, (i, p)) in all.iter().enumerate() {
        let Ok(at) = s.point(p) else { continue };
        if !alone(p) {
            continue;
        }
        // The other ends at this place.
        let near: Vec<usize> = (0..all.len())
            .filter(|&y| y != x)
            .filter(|&y| s.point(&all[y].1).is_ok_and(|b| dist(at, b) <= TOL))
            .collect();
        let [y] = near[..] else { continue };
        let (j, q) = &all[y];
        // Once per pair, between two curves, each end a point of its own.
        if y < x || j == i || q == p || !alone(q) {
            continue;
        }
        joins.push((p.clone(), q.clone()));
    }
    for (kept, joined) in &joins {
        for (a, b) in &mut ends {
            for e in [a, b] {
                if e == joined {
                    *e = kept.clone();
                }
            }
        }
    }
    (ends, joins)
}

/// A translated curve's geometry (sketch millimetres).
fn curve_of(s: &Sketch<'_>, name: &str) -> Result<Curve2, String> {
    let e = s.entity(name)?;
    let point = |k: &str| s.point(e[k].as_str().ok_or("a point is missing")?);
    Ok(match e["type"].as_str() {
        Some("line") => Curve2::Line {
            a: point("start")?,
            b: point("end")?,
        },
        Some("arc") => {
            let (c, a, b) = (point("center")?, point("start")?, point("end")?);
            let a0 = (a[1] - c[1]).atan2(a[0] - c[0]);
            Curve2::Arc {
                center: c,
                radius: dist(a, c),
                start: a0,
                end: angle_after(a0, (b[1] - c[1]).atan2(b[0] - c[0])),
            }
        }
        // As the sketch's solve makes them (mitcad#4014): the axis from
        // the centre to the major point, the minor radius as stored, an
        // arc's ends at the parameters of its end points, counter-clockwise.
        Some(kind @ ("ellipse" | "elliptical_arc")) => {
            let (c, m) = (point("center")?, point("major")?);
            let minor = e["minor_radius"].as_f64().ok_or("no minor radius")?;
            let axis = sub(m, c);
            let major = norm(axis);
            if !(major > 0.0 && minor > 0.0) {
                return Err("a curve without geometry".to_owned());
            }
            let rotation = axis[1].atan2(axis[0]);
            if kind == "ellipse" {
                Curve2::Ellipse {
                    center: c,
                    major,
                    minor,
                    rotation,
                }
            } else {
                let u = [axis[0] / major, axis[1] / major];
                let param = |p: P2| {
                    let d = sub(p, c);
                    (dot(d, [-u[1], u[0]]) / minor).atan2(dot(d, u) / major)
                };
                let t0 = param(point("start")?);
                Curve2::EllipticalArc {
                    center: c,
                    major,
                    minor,
                    rotation,
                    start: t0,
                    end: angle_after(t0, param(point("end")?)),
                }
            }
        }
        Some("spline") => {
            let control = e["control"]
                .as_array()
                .ok_or("no control points")?
                .iter()
                .map(|p| s.point(p.as_str().ok_or("a control point is missing")?))
                .collect::<Result<Vec<P2>, String>>()?;
            let numbers = |k: &str| -> Vec<f64> {
                e[k].as_array()
                    .map(|l| l.iter().filter_map(Value::as_f64).collect())
                    .unwrap_or_default()
            };
            Curve2::Nurbs(Nurbs {
                degree: e["degree"].as_u64().ok_or("no degree")? as usize,
                control,
                weights: numbers("weights"),
                knots: numbers("knots"),
            })
        }
        Some(other) => return Err(format!("offsets of the kind {other} are not supported")),
        None => return Err("a curve of no kind".to_owned()),
    })
}

/// The file's offset curve for each curve MitCad's offset makes, in chain
/// order, and for each round corner arc, by its join.
type Matched = (Vec<String>, Vec<(usize, String)>);

/// [`Matched`] when every curve the offset makes is one of the file's
/// within `tol` and every file curve is one of them.
fn matched(
    s: &Sketch<'_>,
    computed: &Computed,
    children: &[(String, Kind)],
    tol: f64,
) -> Option<Matched> {
    let mut used = vec![false; children.len()];
    let mut take = |made: &Made| -> Option<String> {
        let k = (0..children.len()).find(|&i| !used[i] && fits(s, made, &children[i].0, tol))?;
        used[k] = true;
        Some(children[k].0.clone())
    };
    let results: Vec<String> = computed.made.iter().map(&mut take).collect::<Option<_>>()?;
    let corners: Vec<(usize, String)> = computed
        .corners
        .iter()
        .map(|(j, made)| Some((*j, take(made)?)))
        .collect::<Option<_>>()?;
    used.iter().all(|u| *u).then_some((results, corners))
}

/// Whether the file's curve `child` is the curve `made` within `tol`.
fn fits(s: &Sketch<'_>, made: &Made, child: &str, tol: f64) -> bool {
    let Ok(e) = s.entity(child) else {
        return false;
    };
    let at = |k: &str| e[k].as_str().and_then(|n| s.point(n).ok());
    let near = |a: P2, b: Option<P2>| b.is_some_and(|b| dist(a, b) <= tol);
    let ends = |a: P2, b: P2, x: Option<P2>, y: Option<P2>| {
        (near(a, x) && near(b, y)) || (near(a, y) && near(b, x))
    };
    match (made, e["type"].as_str()) {
        (Made::Line(a, b), Some("line")) => ends(*a, *b, at("start"), at("end")),
        (Made::Arc { center, start, end }, Some("arc")) => {
            near(*center, at("center")) && ends(*start, *end, at("start"), at("end"))
        }
        (Made::Circle { center, radius }, Some("circle")) => {
            near(*center, at("center"))
                && e["radius"]
                    .as_f64()
                    .is_some_and(|r| (r - radius).abs() <= tol)
        }
        (Made::Spline { knots, control }, Some("spline")) => {
            let Ok(file) = curve_of(s, child) else {
                return false;
            };
            let ours = Curve2::Nurbs(spline_nurbs(knots, control));
            let (lo, hi) = file.domain();
            let (Some(first), Some(last)) = (control.first(), control.last()) else {
                return false;
            };
            // A closed one (the offset of a whole ellipse, mitcad#4014)
            // may start anywhere round: the file's must be closed too.
            let closed = first == last;
            let joined = if closed {
                near(file.point(lo), Some(file.point(hi)))
            } else {
                ends(*first, *last, Some(file.point(lo)), Some(file.point(hi)))
            };
            joined && on(&ours, &file, tol) && on(&file, &ours, tol)
        }
        _ => false,
    }
}

/// Whether every point of `a` (sampled) lies within `tol` of `b`.
fn on(a: &Curve2, b: &Curve2, tol: f64) -> bool {
    let (lo, hi) = a.domain();
    (0..=SAMPLES).all(|k| {
        let t = lo + (hi - lo) * k as f64 / SAMPLES as f64;
        b.closest(a.point(t)).1 <= tol
    })
}
