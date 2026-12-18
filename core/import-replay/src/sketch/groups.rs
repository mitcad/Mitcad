// SPDX-License-Identifier: MIT
//! Constraints over groups of entities (mitcad#36): polygons, circular
//! and rectangular sketch patterns, offsets, and the radius gap of a
//! concentric circle dimension. Each becomes what Mitcad's own tool makes
//! (`reference/sketch-geometry.md`, *sketch*):
//!
//! - a polygon: a construction circle about its centre through its
//!   corners, and equal sides (`sketch.polygon`);
//! - a pattern: a `patterns` record whose copies are the file's copies,
//!   matched to their originals by the stored geometry;
//! - an offset of lines and arcs: each offset curve parallel to (or
//!   concentric with) its source at the offset's distance, all with one
//!   parameter, and an `offsets` record (`sketch.offset`);
//! - an offset of a chain with a spline, an ellipse or an elliptical arc:
//!   MitCad's derived offset of the chain where it makes the file's curves
//!   ([`spline_offset`], mitcad#3977 and mitcad#4014);
//! - a radius gap (concentric circle dimensions, offset arcs): a
//!   construction line from one circle to the other along a radius,
//!   horizontal or vertical, whose length is the dimension;
//! - an ellipse held horizontal, vertical, parallel or perpendicular to a
//!   line (mitcad#2831): its centre and the end of its major axis level or
//!   plumb, or a construction line along the axis that MitCad's line
//!   constraints take.
//!
//! Every group is checked against the stored geometry; a group that does
//! not match is left out whole (the sketch is then `partial`).

use std::collections::{BTreeMap, HashMap, HashSet};

use mitcad_dump::{Reference, SketchConstraint, SketchDimension};
use mitcad_vec3::vec2::distance as dist;
use mitcad_vec3::vec2::{add, cross, dot, perp, scale, sub, unit_div};
use serde_json::{Value, json};

use super::{Ids, Kind, RefOf, refs, resolve};
use crate::geom::mm;
use crate::params::ParamMap;

mod spline_offset;

/// Positions closer than this are the same (sketch mm).
const TOL: f64 = 1e-5;

/// What the groups add to a sketch.
#[derive(Debug, Default)]
pub(super) struct Group {
    pub entities: Vec<Value>,
    pub constraints: Vec<Value>,
    /// Driving with a value, or driven.
    pub dimensions: Vec<Value>,
    pub patterns: Vec<Value>,
    pub offsets: Vec<Value>,
    /// Parameters to create before the sketch: (placeholder used in the
    /// values above, suggested name, expression).
    pub params: Vec<(String, String, String)>,
    /// Entities that take the place of the translated ones of the same id
    /// (mitcad#3977: an offset spline as MitCad's derived offset makes it).
    pub replaced: Vec<Value>,
    /// Points no entity uses any more (the replaced spline's own control
    /// points), left out of the sketch.
    pub removed: Vec<String>,
}

impl Group {
    pub fn append(&mut self, other: Group) {
        self.entities.extend(other.entities);
        self.constraints.extend(other.constraints);
        self.dimensions.extend(other.dimensions);
        self.patterns.extend(other.patterns);
        self.offsets.extend(other.offsets);
        self.params.extend(other.params);
        self.replaced.extend(other.replaced);
        self.removed.extend(other.removed);
    }
}

/// The translated sketch so far: entities by Mitcad name and point
/// positions.
pub(super) struct Sketch<'a> {
    pub entities: HashMap<String, &'a Value>,
    pub at: &'a HashMap<u32, [f64; 2]>,
    pub ids: &'a Ids,
    pub params: &'a ParamMap,
    /// The next free entity number.
    pub next: u32,
}

type P2 = [f64; 2];

fn number(name: &str) -> Option<u32> {
    name.get(1..)?.parse().ok()
}

impl Sketch<'_> {
    fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    fn entity(&self, name: &str) -> Result<&Value, String> {
        self.entities
            .get(name)
            .copied()
            .ok_or_else(|| format!("{name} was left out"))
    }

    fn point(&self, name: &str) -> Result<P2, String> {
        number(name)
            .and_then(|n| self.at.get(&n).copied())
            .ok_or_else(|| format!("{name} has no position"))
    }

    /// The points that define a curve, in a fixed order (a line's ends,
    /// a circle's centre, an arc's centre, start and end, ...).
    fn points_of(e: &Value) -> Vec<String> {
        let s = |k: &str| e[k].as_str().map(str::to_owned);
        let mut out: Vec<String> = match e["type"].as_str() {
            Some("point") => e["id"].as_str().map(str::to_owned).into_iter().collect(),
            Some("line") => [s("start"), s("end")].into_iter().flatten().collect(),
            Some("circle") => s("center").into_iter().collect(),
            Some("arc") => [s("center"), s("start"), s("end")]
                .into_iter()
                .flatten()
                .collect(),
            Some("ellipse") => [s("center"), s("major")].into_iter().flatten().collect(),
            Some("elliptical_arc") => [s("center"), s("major"), s("start"), s("end")]
                .into_iter()
                .flatten()
                .collect(),
            _ => Vec::new(),
        };
        if let Some(control) = e["control"].as_array() {
            out.extend(control.iter().filter_map(|p| p.as_str().map(str::to_owned)));
        }
        out
    }

    /// A circle's or an arc's centre point, centre and radius.
    fn round(&self, name: &str) -> Result<(String, P2, f64), String> {
        let e = self.entity(name)?;
        let center = e["center"].as_str().ok_or("not a circle or an arc")?;
        let c = self.point(center)?;
        let r = match e["type"].as_str() {
            Some("circle") => e["radius"].as_f64().ok_or("no radius")?,
            Some("arc") => dist(self.point(e["start"].as_str().ok_or("no start")?)?, c),
            _ => return Err(format!("{name} is not a circle or an arc")),
        };
        Ok((center.to_owned(), c, r))
    }

    /// The Mitcad names of sketch-local ids (all must be translated).
    fn names(&self, list: &[RefOf]) -> Result<Vec<(String, Kind)>, String> {
        resolve(list, self.ids)
    }

    /// The point pairs of `copy` as `f` of `original` (same type and size),
    /// or None.
    fn image(
        &self,
        original: &str,
        copy: &str,
        f: &dyn Fn(P2) -> P2,
    ) -> Option<Vec<(String, String)>> {
        let (a, b) = (self.entity(original).ok()?, self.entity(copy).ok()?);
        if a["type"] != b["type"] {
            return None;
        }
        for key in ["radius", "minor_radius"] {
            if let (Some(x), Some(y)) = (a[key].as_f64(), b[key].as_f64())
                && (x - y).abs() > TOL
            {
                return None;
            }
        }
        let (pa, pb) = (Self::points_of(a), Self::points_of(b));
        if pa.len() != pb.len() || pa.is_empty() {
            return None;
        }
        let fits = |order: &[String]| -> Option<bool> {
            let mut ok = true;
            for (p, q) in pa.iter().zip(order) {
                ok &= dist(f(self.point(p).ok()?), self.point(q).ok()?) < TOL;
            }
            Some(ok)
        };
        if fits(&pb)? {
            return Some(pa.into_iter().zip(pb).collect());
        }
        // A line may run the other way.
        if a["type"] == "line" {
            let reversed: Vec<String> = pb.iter().rev().cloned().collect();
            if fits(&reversed)? {
                return Some(pa.into_iter().zip(reversed).collect());
            }
        }
        None
    }
}

/// The ids a constraint's property lists (sketch-local ids).
fn id_list(props: Option<&serde_json::Map<String, Value>>, key: &str) -> Option<Vec<RefOf>> {
    props?.get(key)?.as_array().map(|list| {
        list.iter()
            .map(|v| {
                v.as_str()
                    .map_or(RefOf::Outside, |s| RefOf::Local(s.to_owned()))
            })
            .collect()
    })
}

/// A parameter reference in a constraint's properties: (Mitcad name if
/// the parameter was created, value in internal units).
fn param(
    props: Option<&serde_json::Map<String, Value>>,
    key: &str,
    params: &ParamMap,
) -> Option<(Option<String>, f64)> {
    let r: Reference = serde_json::from_value(props?.get(key)?.clone()).ok()?;
    let p = r.parameter()?;
    let name = p
        .name
        .as_deref()
        .and_then(|n| params.get(n))
        .map(str::to_owned);
    Some((name, p.value?))
}

/// A value: the parameter (negated when `negate`, divided by `divide`),
/// else the number.
fn value_of(name: Option<&str>, value: f64, negate: bool, divide: u32) -> Value {
    match name {
        Some(n) => {
            let mut e = if negate {
                format!("-({n})")
            } else {
                n.to_owned()
            };
            if divide > 1 {
                e = format!("({e}) / {divide}");
            }
            json!(e)
        }
        None => {
            let v = if negate { -value } else { value };
            json!(v / f64::from(divide.max(1)))
        }
    }
}

// Polygons.

/// A polygon: its corners (the file's order, around the polygon) and its
/// centre last.
pub(super) fn polygon(c: &SketchConstraint, s: &mut Sketch<'_>) -> Result<Group, String> {
    let list = refs(c.refs.as_ref(), &["entities"]);
    let names = s.names(&list)?;
    let (center, corners) = names
        .split_last()
        .filter(|(c, rest)| c.1 == Kind::Point && rest.len() >= 3)
        .ok_or("a polygon needs its corners and center")?;
    if corners.iter().any(|(_, k)| *k != Kind::Point) {
        return Err("a polygon's corners are points".to_owned());
    }
    let c0 = s.point(&center.0)?;
    let r = dist(s.point(&corners[0].0)?, c0);
    for (p, _) in corners {
        if (dist(s.point(p)?, c0) - r).abs() > TOL {
            return Err("the polygon's corners are not on one circle".to_owned());
        }
    }
    // The side from each corner to the next.
    let n = corners.len();
    let mut sides = Vec::new();
    for i in 0..n {
        let (a, b) = (&corners[i].0, &corners[(i + 1) % n].0);
        let side = s
            .entities
            .iter()
            .filter(|(_, e)| {
                e["type"] == "line"
                    && ((e["start"] == a.as_str() && e["end"] == b.as_str())
                        || (e["start"] == b.as_str() && e["end"] == a.as_str()))
            })
            .map(|(name, _)| name.clone())
            .min_by_key(|name| number(name))
            .ok_or_else(|| format!("no side from {a} to {b}"))?;
        sides.push(side);
    }
    let mut g = Group::default();
    let circle = format!("c{}", s.fresh());
    g.entities
        .push(json!({"id": circle, "type": "circle", "center": center.0,
                           "radius": r, "construction": true}));
    for (p, _) in corners {
        g.constraints
            .push(json!({"type": "coincident", "point": p, "entity": circle}));
    }
    for w in sides.windows(2) {
        g.constraints
            .push(json!({"type": "equal", "a": w[0], "b": w[1]}));
    }
    Ok(g)
}

// Patterns.

/// Copies matched to originals: per instance, original → copy (curves and
/// their points).
type Copies = Vec<([u32; 2], BTreeMap<String, String>)>;

/// How an instance moves the originals.
type Move = Box<dyn Fn(P2) -> P2>;

/// An instance's place in the pattern and its move.
type Instance = ([u32; 2], Move);

/// Matches the copies to the originals moved by each instance's `f`.
fn match_copies(
    s: &Sketch<'_>,
    originals: &[String],
    copies: &[String],
    instances: &[Instance],
) -> Option<Copies> {
    match_some_copies(s, originals, copies, instances, false).map(|(copies, _)| copies)
}

/// [`match_copies`]; with `partial`, an instance none of whose copies the
/// sketch has is left out (a pattern's suppressed instances, mitcad#3359):
/// the copies matched and the instances left out. Every copy must be
/// matched.
fn match_some_copies(
    s: &Sketch<'_>,
    originals: &[String],
    copies: &[String],
    instances: &[Instance],
    partial: bool,
) -> Option<(Copies, Vec<[u32; 2]>)> {
    let mut used: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    let mut missing = Vec::new();
    'instances: for (index, f) in instances {
        let mut map: BTreeMap<String, String> = BTreeMap::new();
        // Curves first, so that points on them map with them.
        let mut order: Vec<&String> = originals.iter().filter(|o| o.starts_with('c')).collect();
        order.extend(originals.iter().filter(|o| o.starts_with('p')));
        for o in order {
            if map.contains_key(o) {
                continue;
            }
            let found = copies.iter().find_map(|c| {
                if used.contains(c.as_str()) {
                    return None;
                }
                let pairs = s.image(o, c, f.as_ref())?;
                // Points already mapped must map the same way.
                pairs
                    .iter()
                    .all(|(a, b)| map.get(a).is_none_or(|m| m == b))
                    .then_some((c, pairs))
            });
            let Some((c, pairs)) = found else {
                if partial && map.is_empty() {
                    missing.push(*index);
                    continue 'instances;
                }
                return None;
            };
            if o.starts_with('c') {
                map.insert(o.clone(), c.clone());
                used.insert(c.as_str());
            }
            for (a, b) in pairs {
                map.insert(a, b);
            }
        }
        for b in map.values() {
            if let Some(c) = copies.iter().find(|c| *c == b) {
                used.insert(c.as_str());
            }
        }
        out.push((*index, map));
    }
    (used.len() == copies.len() && !out.is_empty()).then_some((out, missing))
}

fn copies_json(copies: &Copies) -> Value {
    copies
        .iter()
        .map(|(index, map)| json!({"index": index, "entities": map}))
        .collect()
}

/// Originals and copies of a pattern: the entities less the copies (and
/// the centre).
fn pattern_entities(
    c: &SketchConstraint,
    s: &Sketch<'_>,
    center: Option<&str>,
) -> Result<(Vec<String>, Vec<String>), String> {
    let props = c.props.as_ref();
    let all = s.names(&refs(c.refs.as_ref(), &["entities"]))?;
    if all.is_empty() {
        return Err("its entities were not recorded".to_owned());
    }
    let created: Vec<String> = s
        .names(&id_list(props, "createdEntities").ok_or("its copies were not decoded")?)?
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    let originals: Vec<String> = all
        .into_iter()
        .map(|(n, _)| n)
        .filter(|n| !created.contains(n) && Some(n.as_str()) != center)
        .collect();
    if originals.is_empty() || created.is_empty() {
        return Err("no originals or no copies".to_owned());
    }
    Ok((originals, created))
}

pub(super) fn circular_pattern(c: &SketchConstraint, s: &mut Sketch<'_>) -> Result<Group, String> {
    let props = c.props.as_ref();
    let center = props
        .and_then(|p| p.get("centerPoint"))
        .and_then(Value::as_str)
        .map(|id| RefOf::Local(id.to_owned()))
        .ok_or("no center point")?;
    let center = s.names(&[center])?.remove(0).0;
    let (originals, created) = pattern_entities(c, s, Some(&center))?;
    let (_, quantity) = param(props, "quantity", s.params).ok_or("no quantity")?;
    let (angle_name, angle) = param(props, "totalAngle", s.params).ok_or("no angle")?;
    let count = quantity.round() as u32;
    if !(2..=1000).contains(&count) || angle == 0.0 {
        return Err(format!("{count} copies over {angle} rad"));
    }
    let full = (angle.abs() - std::f64::consts::TAU).abs() < 1e-9;
    let step = if full {
        angle / f64::from(count)
    } else {
        angle / f64::from(count - 1)
    };
    // The instances the file's pattern leaves out (mitcad#3768: a dial's
    // ticks, three of six instances over a full turn): MitCad's `skipped`.
    let suppressed: Vec<u32> = props
        .and_then(|p| p.get("suppressedInstances"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_u64)
                .filter_map(|k| u32::try_from(k).ok())
                .filter(|k| (1..count).contains(k))
                .collect()
        })
        .unwrap_or_default();
    let c0 = s.point(&center)?;
    for sign in [1.0, -1.0] {
        let instances: Vec<Instance> = (1..count)
            .filter(|k| !suppressed.contains(k))
            .map(|k| {
                let a = sign * step * f64::from(k);
                let (sn, cs) = a.sin_cos();
                let f = move |p: P2| {
                    let d = sub(p, c0);
                    add(c0, [d[0] * cs - d[1] * sn, d[0] * sn + d[1] * cs])
                };
                ([k, 0], Box::new(f) as Move)
            })
            .collect();
        if let Some(copies) = match_copies(s, &originals, &created, &instances) {
            let mut pattern = json!({"type": "circular", "center": center, "count": count,
                "angle": value_of(angle_name.as_deref(), angle, sign < 0.0, 1),
                "entities": originals, "copies": copies_json(&copies)});
            if !suppressed.is_empty() {
                let mut skipped: Vec<[u32; 2]> = suppressed.iter().map(|k| [*k, 0]).collect();
                skipped.sort_unstable();
                pattern["skipped"] = json!(skipped);
            }
            let mut g = Group::default();
            g.patterns.push(pattern);
            return Ok(g);
        }
    }
    Err("the copies are not where the pattern puts them".to_owned())
}

pub(super) fn rectangular_pattern(
    c: &SketchConstraint,
    s: &mut Sketch<'_>,
) -> Result<Group, String> {
    let props = c.props.as_ref();
    let direction = |key: &str| -> Option<P2> {
        let v = props?.get(key)?.as_array()?;
        unit_div([v.first()?.as_f64()?, v.get(1)?.as_f64()?])
    };
    // Whether the pattern is symmetric in a direction (the originals are
    // the middle instance): the API's flag, or the stream's flags (the
    // distance's kind, then the two directions' symmetry).
    let symmetric = |key: &str, flag: usize| -> bool {
        props
            .and_then(|p| p.get(key))
            .and_then(Value::as_bool)
            .or_else(|| {
                let flags = props?.get("flags")?.as_array()?;
                Some(flags.get(flag)?.as_u64()? == 1)
            })
            .unwrap_or(false)
    };
    let mut dirs = Vec::new();
    for (q, d, along, sym) in [
        (
            "quantityOne",
            "distanceOne",
            "directionOne",
            symmetric("isSymmetricInDirectionOne", 1),
        ),
        (
            "quantityTwo",
            "distanceTwo",
            "directionTwo",
            symmetric("isSymmetricInDirectionTwo", 2),
        ),
    ] {
        let (_, n) = param(props, q, s.params).ok_or("no quantity")?;
        let (name, dist) = param(props, d, s.params).ok_or("no distance")?;
        let u = direction(along).ok_or("no direction")?;
        let n = n.round() as u32;
        dirs.push((n, name, mm(dist), u, sym));
    }
    // The second direction alone is the first.
    if dirs[0].0 == 1 {
        dirs.swap(0, 1);
    }
    let (n1, n2) = (dirs[0].0, dirs[1].0);
    if n1 < 2 || n2 < 1 || u64::from(n1) * u64::from(n2) > 1000 {
        return Err(format!("{n1} × {n2} copies"));
    }
    // MitCad's counts: a symmetric direction of an even count (its
    // instances one more on one side of the originals than on the other,
    // mitcad#3359) is one more, odd, with the end instance the file does
    // not have left out.
    let wide = |k: usize| {
        let (n, _, _, _, sym) = &dirs[k];
        if *sym && n.is_multiple_of(2) {
            n + 1
        } else {
            *n
        }
    };
    let (m1, m2) = (wide(0), wide(1));
    // The originals' place among the instances.
    let origin = [
        if dirs[0].4 { m1 / 2 } else { 0 },
        if dirs[1].4 { m2 / 2 } else { 0 },
    ];
    let splits = pattern_splits(c, s, n1 * n2)?;
    // Every instance with its copies first; then with instances the file's
    // pattern left out (suppressed instances, the end of an even
    // symmetric direction), MitCad's `skipped`.
    for partial in [false, true] {
        for (originals, created, inferred) in &splits {
            if !partial && (*inferred || (m1, m2) != (n1, n2)) {
                continue;
            }
            // The distance is the spacing, or the whole extent.
            for extent in [false, true] {
                let step = |k: usize| -> (u32, f64) {
                    let (n, _, d, _, _) = &dirs[k];
                    let div = if extent && *n > 1 { n - 1 } else { 1 };
                    (div, d / f64::from(div))
                };
                let (div1, s1) = step(0);
                let (div2, s2) = step(1);
                let (e1, e2) = (scale(dirs[0].3, s1), scale(dirs[1].3, s2));
                let instances: Vec<Instance> = (0..m1)
                    .flat_map(|i| (0..m2).map(move |j| [i, j]))
                    .filter(|ij| *ij != origin)
                    .map(|[i, j]| {
                        let by = add(
                            scale(e1, f64::from(i) - f64::from(origin[0])),
                            scale(e2, f64::from(j) - f64::from(origin[1])),
                        );
                        ([i, j], Box::new(move |p: P2| add(p, by)) as Move)
                    })
                    .collect();
                let Some((mut copies, mut skipped)) =
                    match_some_copies(s, originals, created, &instances, partial)
                else {
                    continue;
                };
                // Mitcad's second direction is its first turned a quarter
                // counter-clockwise unless it names another
                // (`direction2`, mitcad#1969), and its spacings are
                // positive.
                let u1 = unit_div(e1).ok_or("a zero spacing")?;
                let ok_second =
                    |a: P2, b: P2| unit_div(b).is_some_and(|b| dot(b, perp(a)) > 1.0 - 1e-9);
                let value = |k: usize, div: u32, sp: f64| {
                    let (_, name, d, _, _) = &dirs[k];
                    value_of(name.as_deref(), *d, sp < 0.0, div)
                };
                let (direction, direction2, count, spacing, sym) = if n2 == 1 {
                    let v1 = value(0, div1, s1);
                    (
                        [u1[0], u1[1]],
                        None,
                        [m1, 1],
                        [v1.clone(), v1],
                        [dirs[0].4, false],
                    )
                } else if ok_second(u1, e2) {
                    (
                        [u1[0], u1[1]],
                        None,
                        [m1, m2],
                        [value(0, div1, s1), value(1, div2, s2)],
                        [dirs[0].4, dirs[1].4],
                    )
                } else if let Some(u2) = unit_div(e2).filter(|u2| ok_second(*u2, e1)) {
                    for (index, _) in &mut copies {
                        index.swap(0, 1);
                    }
                    for index in &mut skipped {
                        index.swap(0, 1);
                    }
                    (
                        [u2[0], u2[1]],
                        None,
                        [m2, m1],
                        [value(1, div2, s2), value(0, div1, s1)],
                        [dirs[1].4, dirs[0].4],
                    )
                } else if let Some(u2) = unit_div(e2).filter(|u2| cross(u1, *u2).abs() > 1e-6) {
                    // Directions at another angle (rows of a honeycomb
                    // 60° apart, mitcad#3359).
                    (
                        [u1[0], u1[1]],
                        Some([u2[0], u2[1]]),
                        [m1, m2],
                        [value(0, div1, s1), value(1, div2, s2)],
                        [dirs[0].4, dirs[1].4],
                    )
                } else {
                    return Err("the two directions are parallel".to_owned());
                };
                let mut pattern = json!({"type": "rectangular", "direction": direction,
                    "count": count, "spacing": spacing, "entities": originals,
                    "copies": copies_json(&copies)});
                if let Some(d2) = direction2 {
                    pattern["direction2"] = json!(d2);
                }
                if sym != [false, false] {
                    pattern["symmetric"] = json!(sym);
                }
                if !skipped.is_empty() {
                    skipped.sort_unstable();
                    pattern["skipped"] = json!(skipped);
                }
                let mut g = Group::default();
                g.patterns.push(pattern);
                return Ok(g);
            }
        }
    }
    Err("the copies are not where the pattern puts them".to_owned())
}

/// A pattern's originals, its copies, and whether the split is inferred.
type Split = (Vec<String>, Vec<String>, bool);

/// The originals and copies of a rectangular pattern of `instances`
/// instances to try: as decoded; else, where the decoder could not tell
/// them apart (fewer copies than the pattern makes: instances suppressed
/// in the file, mitcad#3359), each split of its entities whose originals
/// come first and are as many as each present instance's copies (the
/// stream's order), the most instances first (`true`: inferred).
fn pattern_splits(
    c: &SketchConstraint,
    s: &Sketch<'_>,
    instances: u32,
) -> Result<Vec<Split>, String> {
    if id_list(c.props.as_ref(), "createdEntities").is_some() {
        let (originals, created) = pattern_entities(c, s, None)?;
        return Ok(vec![(originals, created, false)]);
    }
    let all: Vec<String> = s
        .names(&refs(c.refs.as_ref(), &["entities"]))?
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    let n = all.len();
    let most = usize::try_from(instances).unwrap_or(usize::MAX).min(n);
    let splits: Vec<Split> = (2..=most)
        .rev()
        .filter(|m| n.is_multiple_of(*m))
        .map(|m| (all[..n / m].to_vec(), all[n / m..].to_vec(), true))
        .collect();
    if splits.is_empty() {
        return Err("its copies were not decoded".to_owned());
    }
    Ok(splits)
}

// Offsets and radius gaps.

/// A construction line along a radius from circle or arc `a` to `b`
/// (concentric), horizontal or vertical toward `toward`, with its length
/// dimension (`value`, or driven).
fn radius_gap(
    s: &mut Sketch<'_>,
    a: &str,
    b: &str,
    value: Option<Value>,
    toward: Option<P2>,
    g: &mut Group,
) -> Result<(), String> {
    let (ca, c, ra) = s.round(a)?;
    let (cb, cb_at, rb) = s.round(b)?;
    if dist(c, cb_at) > TOL {
        return Err(format!("{a} and {b} are not concentric"));
    }
    if (ra - rb).abs() < TOL {
        return Err(format!("{a} and {b} have the same radius"));
    }
    let d = toward.map_or([1.0, 0.0], |t| sub(t, c));
    let (u, horizontal) = if d[0].abs() >= d[1].abs() {
        ([if d[0] < 0.0 { -1.0 } else { 1.0 }, 0.0], true)
    } else {
        ([0.0, if d[1] < 0.0 { -1.0 } else { 1.0 }], false)
    };
    let (p1, p2, line) = (s.fresh(), s.fresh(), s.fresh());
    let (p1, p2, line) = (format!("p{p1}"), format!("p{p2}"), format!("c{line}"));
    g.entities.extend([
        json!({"id": p1, "type": "point", "at": add(c, scale(u, ra))}),
        json!({"id": p2, "type": "point", "at": add(c, scale(u, rb))}),
        json!({"id": line, "type": "line", "start": p1, "end": p2, "construction": true}),
    ]);
    if ca != cb {
        g.constraints
            .push(json!({"type": "concentric", "a": a, "b": b}));
    }
    g.constraints.extend([
        json!({"type": "coincident", "point": p1, "entity": a}),
        json!({"type": "coincident", "point": p2, "entity": b}),
        json!({"type": if horizontal { "horizontal" } else { "vertical" }, "line": line}),
        json!({"type": "coincident", "point": ca, "entity": line}),
    ]);
    let mut length = json!({"type": "length", "line": line});
    if let Some(t) = toward {
        length["text"] = json!(t);
    }
    match value {
        Some(v) => length["value"] = v,
        None => length["driven"] = json!(true),
    }
    g.dimensions.push(length);
    Ok(())
}

/// A concentric circle dimension: the radius gap of its two curves.
pub(super) fn concentric_dimension(
    d: &SketchDimension,
    s: &mut Sketch<'_>,
    value: Option<Value>,
) -> Result<Group, String> {
    let names = s.names(&refs(d.refs.as_ref(), &["circleOne", "circleTwo"]))?;
    let [(a, Kind::Curve), (b, Kind::Curve)] = &names[..] else {
        return Err("a concentric circle dimension needs two circles".to_owned());
    };
    let toward = d.text_position.map(|t| [mm(t[0]), mm(t[1])]);
    let mut g = Group::default();
    radius_gap(s, a, b, value, toward, &mut g)?;
    Ok(g)
}

/// The side Mitcad's offset puts `child` on, seen along the chain of
/// `curves` as `sketch.offset` orders it (its first curve with a free end,
/// else the first; forward when that end is its start or, in a closed
/// chain, when it meets the next curve at its end): true for the left.
/// An offset's pairs (source, result) in the order of the chain their
/// sources make through shared end points, as the model's offset takes its
/// `curves` (the chain in order; each curve's direction along it comes
/// from its neighbours there): from a curve with a free end, else from the
/// first, toward its end. The file lists them in its own order (mitcad#2899:
/// an enclosure's outline listed out of chain order had one source run the
/// wrong way, and its result was solved 2 mm away on the other side). Pairs
/// whose sources are no single chain (a closed curve, a branch) keep the
/// file's order.
fn chain_ordered(s: &Sketch<'_>, pairs: Vec<(String, String)>) -> Vec<(String, String)> {
    let ends: Option<Vec<(String, String)>> = pairs
        .iter()
        .map(|(p, _)| {
            let e = s.entity(p).ok()?;
            Some((
                e["start"].as_str()?.to_owned(),
                e["end"].as_str()?.to_owned(),
            ))
        })
        .collect();
    let Some(ends) = ends.filter(|_| pairs.len() > 2) else {
        return pairs;
    };
    let degree = |q: &str| ends.iter().filter(|(a, b)| a == q || b == q).count();
    let first = ends
        .iter()
        .position(|(a, b)| degree(a) == 1 || degree(b) == 1)
        .unwrap_or(0);
    let mut used = vec![false; ends.len()];
    used[first] = true;
    let mut order = vec![first];
    let (s0, t0) = &ends[first];
    let mut at = if degree(t0) == 1 && degree(s0) != 1 {
        s0
    } else {
        t0
    };
    while order.len() < ends.len() {
        let Some(i) = (0..ends.len()).find(|&i| !used[i] && (ends[i].0 == *at || ends[i].1 == *at))
        else {
            return pairs;
        };
        used[i] = true;
        order.push(i);
        at = if ends[i].0 == *at {
            &ends[i].1
        } else {
            &ends[i].0
        };
    }
    order.into_iter().map(|i| pairs[i].clone()).collect()
}

fn offset_left(s: &Sketch<'_>, pairs: &[(String, String)]) -> Result<bool, String> {
    let ends: Vec<Option<(String, String)>> = pairs
        .iter()
        .map(|(p, _)| {
            let e = s.entity(p).ok()?;
            Some((
                e["start"].as_str()?.to_owned(),
                e["end"].as_str()?.to_owned(),
            ))
        })
        .collect();
    let degree = |q: &str| {
        ends.iter()
            .flatten()
            .filter(|(a, b)| a == q || b == q)
            .count()
    };
    let (first, forward) = if pairs.len() == 1 || ends.iter().any(Option::is_none) {
        (0, true)
    } else {
        let first = ends
            .iter()
            .flatten()
            .position(|(a, b)| degree(a) == 1 || degree(b) == 1)
            .unwrap_or(0);
        let (s0, t0) = ends[first].clone().expect("open");
        let (s1, t1) = ends[(first + 1) % ends.len()].clone().expect("open");
        (first, degree(&s0) == 1 || t0 == s1 || t0 == t1)
    };
    let (parent, child) = &pairs[first];
    side_left(s, parent, child, forward)
}

/// Whether `child` lies to the left of `parent` run forward (from its start
/// to its end) or backward.
fn side_left(s: &Sketch<'_>, parent: &str, child: &str, forward: bool) -> Result<bool, String> {
    let e = s.entity(parent)?;
    match e["type"].as_str() {
        Some("line") => {
            let (a, b) = (
                s.point(e["start"].as_str().ok_or("no start")?)?,
                s.point(e["end"].as_str().ok_or("no end")?)?,
            );
            let dir = if forward { sub(b, a) } else { sub(a, b) };
            let c = s.entity(child)?;
            let m = scale(
                add(
                    s.point(c["start"].as_str().ok_or("no start")?)?,
                    s.point(c["end"].as_str().ok_or("no end")?)?,
                ),
                0.5,
            );
            Ok(cross(dir, sub(m, scale(add(a, b), 0.5))) > 0.0)
        }
        _ => {
            // Counter-clockwise travel has the centre on the left.
            let (_, _, rp) = s.round(parent)?;
            let (_, _, rc) = s.round(child)?;
            Ok((rc < rp) == forward)
        }
    }
}

/// An offset: its curves at its distance from their sources. Returns the
/// group and the offset's dimension (sketch-local id), which the group
/// stands for.
pub(super) fn offset(
    c: &SketchConstraint,
    s: &mut Sketch<'_>,
    dimensions: &[SketchDimension],
) -> Result<(Group, Option<String>), String> {
    let props = c.props.as_ref();
    let parents = s.names(&id_list(props, "parentCurves").ok_or("its curves were not decoded")?)?;
    let children = s.names(&id_list(props, "childCurves").ok_or("its curves were not decoded")?)?;
    let dimension = props
        .and_then(|p| p.get("dimension"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    // An offset whose curves are gone (the stored list is empty) binds
    // nothing: there is nothing to keep of it, and its dimension, if any,
    // stands for nothing either.
    if children.is_empty() {
        return Ok((Group::default(), dimension));
    }
    // The distance: the offset dimension's parameter, else the stored one.
    let parameter = dimension
        .as_deref()
        .and_then(|id| dimensions.iter().find(|d| d.id.as_deref() == Some(id)))
        .and_then(|d| d.parameter.clone().flatten())
        .and_then(|r| r.parameter().cloned());
    let stored = props
        .and_then(|p| p.get("distance"))
        .and_then(Value::as_f64);
    let signed = parameter
        .as_ref()
        .and_then(|p| p.value)
        .or(stored)
        .ok_or("no distance")?;
    let distance = mm(signed).abs();
    if distance < TOL {
        return Err("a zero offset".to_owned());
    }
    // One parameter for all: the dimension's, negated where its sign
    // (the side) is negative.
    let mut g = Group::default();
    let name = parameter
        .as_ref()
        .and_then(|p| p.name.as_deref())
        .and_then(|n| s.params.get(n))
        .map(str::to_owned);
    let value = match name {
        Some(n) if signed < 0.0 => {
            let placeholder = format!("\u{1}offset{}", c.id.as_deref().unwrap_or("?"));
            g.params.push((
                placeholder.clone(),
                format!("{n}_offset"),
                format!("-({n})"),
            ));
            json!(placeholder)
        }
        Some(n) => json!(n),
        None => json!(distance),
    };
    // A chain with a spline (mitcad#3977), an ellipse or an elliptical arc
    // (mitcad#4014): MitCad computes its offset itself, a derived offset
    // that must make the file's curves.
    if spline_offset::is_derived(s, &parents, &children) {
        spline_offset::derived(s, &parents, &children, distance, value, &mut g)?;
        return Ok((g, dimension));
    }
    // Each offset curve with its source.
    let mut pairs: Vec<(String, String)> = Vec::new();
    // Round corners of the file's offset: arcs the offset distance from the
    // vertex of the chain they are about, with their centres.
    let mut corner_arcs: Vec<(String, P2)> = Vec::new();
    let mut taken: HashSet<String> = HashSet::new();
    for (child, _) in &children {
        let ce = s.entity(child)?;
        let kind = ce["type"].as_str().unwrap_or_default();
        let mut best: Option<(f64, &String)> = None;
        for (parent, _) in &parents {
            if taken.contains(parent) {
                continue;
            }
            let pe = s.entity(parent)?;
            if pe["type"] != kind {
                continue;
            }
            let near = match kind {
                "line" => {
                    let ends = |e: &Value| -> Result<(P2, P2), String> {
                        Ok((
                            s.point(e["start"].as_str().ok_or("no start")?)?,
                            s.point(e["end"].as_str().ok_or("no end")?)?,
                        ))
                    };
                    let ((a, b), (p, q)) = (ends(pe)?, ends(ce)?);
                    let (Some(u), Some(v)) = (unit_div(sub(b, a)), unit_div(sub(q, p))) else {
                        continue;
                    };
                    let m = scale(add(p, q), 0.5);
                    if cross(u, v).abs() > 1e-7
                        || (cross(u, sub(m, a)).abs() - distance).abs() > TOL
                    {
                        continue;
                    }
                    dist(m, scale(add(a, b), 0.5))
                }
                "arc" | "circle" => {
                    let ((_, pc, pr), (_, cc, cr)) = (s.round(parent)?, s.round(child)?);
                    if dist(pc, cc) > TOL || ((pr - cr).abs() - distance).abs() > TOL {
                        continue;
                    }
                    let mid = |e: &Value| -> P2 {
                        let pts = Sketch::points_of(e);
                        let sum = pts
                            .iter()
                            .filter_map(|p| s.point(p).ok())
                            .fold([0.0, 0.0], add);
                        scale(sum, 1.0 / pts.len().max(1) as f64)
                    };
                    dist(mid(pe), mid(ce))
                }
                other => return Err(format!("offsets of the kind {other} are not supported")),
            };
            if best.is_none_or(|(d, _)| near < d) {
                best = Some((near, parent));
            }
        }
        let Some((_, parent)) = best else {
            // An arc of the offset distance about a point is a corner's.
            if kind == "arc"
                && let Ok((_, center, radius)) = s.round(child)
                && (radius - distance).abs() <= TOL
            {
                corner_arcs.push((child.clone(), center));
                continue;
            }
            if crate::tracing() {
                let at = |e: &Value| {
                    Sketch::points_of(e)
                        .iter()
                        .map(|p| s.point(p).ok())
                        .collect::<Vec<_>>()
                };
                eprintln!(
                    "import:   offset {:?} at {distance} mm: {child} {ce} {:?} has no source among {:?}",
                    c.id,
                    at(ce),
                    parents
                        .iter()
                        .map(|(p, _)| {
                            let e = s.entity(p).ok();
                            (p, e.cloned(), e.map(at))
                        })
                        .collect::<Vec<_>>()
                );
            }
            return Err(format!("{child} has no source at the distance"));
        };
        taken.insert(parent.clone());
        pairs.push((parent.clone(), child.clone()));
    }
    // Round corners: the offset Mitcad computes from its source chain
    // (derived), as the file has it. Where the file's offset runs on at
    // other outer corners (mitcad#4016: an arc closes only a corner whose
    // offsets do not cross), its sharp corners, as an offset of a chain
    // with a spline is made.
    if !corner_arcs.is_empty() {
        if spline_offset::runs_on(s, &parents, &children, distance) {
            spline_offset::derived(s, &parents, &children, distance, value, &mut g)?;
        } else {
            derived_offset(s, &parents, &pairs, &corner_arcs, value, &mut g)?;
        }
        return Ok((g, dimension));
    }
    for (parent, child) in &pairs {
        if s.entity(parent)?["type"] == "line" {
            g.constraints
                .push(json!({"type": "parallel", "a": parent, "b": child}));
            g.dimensions.push(json!({
                "type": "line_distance", "a": parent, "b": child, "value": value.clone()
            }));
        } else {
            radius_gap(s, parent, child, Some(value.clone()), None, &mut g)?;
        }
    }
    // Sources without a curve of their own vanished at the distance (a
    // corner arc smaller than the distance, a curve between two whose
    // offsets cross before it, mitcad#4004): the chain keeps them, listed
    // as dropped, so that the curves on either side are not taken for
    // neighbours (their joins, the side each curve runs, what vanishes).
    let parent_names: Vec<String> = parents.iter().map(|(p, _)| p.clone()).collect();
    let shifts = free_end_shifts(s, &pairs);
    let whole = if parent_names.iter().all(|p| taken.contains(p)) {
        None
    } else {
        whole_chain(s, &parent_names, &pairs)?
    };
    let (curves, results, dropped, left) = match whole {
        Some(whole) => whole,
        None => {
            let pairs = chain_ordered(s, pairs);
            let left = offset_left(s, &pairs)?;
            let (curves, results): (Vec<String>, Vec<String>) = pairs.into_iter().unzip();
            (curves, results, Vec::new(), left)
        }
    };
    if crate::tracing() {
        eprintln!(
            "import:   offset {:?}: sources {curves:?}, results {results:?}, dropped \
             {dropped:?}, left {left}",
            c.id
        );
    }
    let mut record = json!({"curves": curves, "distance": value, "left": left,
                            "results": results});
    if !dropped.is_empty() {
        record["dropped"] = json!(dropped);
    }
    if !shifts.is_empty() {
        if crate::tracing() {
            eprintln!(
                "import:   offset {:?}: free ends off their sources' ends: {shifts:?}",
                c.id
            );
        }
        record["shifts"] = json!(shifts);
    }
    g.offsets.push(record);
    Ok((g, dimension))
}

/// A free end's shift this small (mm or radians) is rounding: the end is
/// on its source's end.
const SHIFT_ROUNDING: f64 = 1e-9;

/// The free ends of an offset's results that the file has off their
/// sources' ends (mitcad#4085), as the offset record's `shifts`
/// (mitcad#2277). A free end is an end of a result that no other curve of
/// the sketch goes through: an open chain's first and last result ends,
/// which the user may drag or trim along the result. MitCad's solve starts
/// such an end at the offset of its source's end and keeps it off there by
/// its shift: a line's end by a distance along its source's direction
/// (start to end), its start matched with the source's end it runs from;
/// an arc's end by an angle from its source end's angle (within half a
/// turn). Without them the solve put the ends back on their sources' ends
/// (3 mm off the file's for an open zig-zag offset 0.5 mm, its first end
/// run on 2.5 mm and its last cut back 3 mm), and the sketch did not solve
/// to the file's geometry. An end that a constraint holds lists its shift
/// too; MitCad leaves a held end to its constraints.
fn free_end_shifts(s: &Sketch<'_>, pairs: &[(String, String)]) -> Vec<Value> {
    // How many curves of the sketch go through each point.
    let mut users: HashMap<String, usize> = HashMap::new();
    for e in s.entities.values().filter(|e| e["type"] != "point") {
        for p in Sketch::points_of(e) {
            *users.entry(p).or_default() += 1;
        }
    }
    let ends = |e: &Value| -> Option<[String; 2]> {
        Some([
            e["start"].as_str()?.to_owned(),
            e["end"].as_str()?.to_owned(),
        ])
    };
    let mut shifts = Vec::new();
    for (parent, child) in pairs {
        let (Ok(pe), Ok(ce)) = (s.entity(parent), s.entity(child)) else {
            continue;
        };
        let (Some(source), Some(result)) = (ends(pe), ends(ce)) else {
            continue;
        };
        if !result.iter().any(|p| users.get(p) == Some(&1)) {
            continue;
        }
        let (Ok(a), Ok(b), Ok(p), Ok(q)) = (
            s.point(&source[0]),
            s.point(&source[1]),
            s.point(&result[0]),
            s.point(&result[1]),
        ) else {
            continue;
        };
        let by: [Option<f64>; 2] = match ce["type"].as_str() {
            Some("line") => {
                let Some(along) = unit_div(sub(b, a)) else {
                    continue;
                };
                // The result's start goes with the source's end it runs
                // from, as MitCad places it.
                let (from_start, from_end) = if dot(sub(q, p), along) < 0.0 {
                    (b, a)
                } else {
                    (a, b)
                };
                [
                    Some(dot(sub(p, from_start), along)),
                    Some(dot(sub(q, from_end), along)),
                ]
            }
            Some("arc") => {
                let Ok((_, center, _)) = s.round(parent) else {
                    continue;
                };
                let angle = |x: P2| {
                    let v = sub(x, center);
                    v[1].atan2(v[0])
                };
                let turn = |from: P2, to: P2| -> Option<f64> {
                    if dist(to, center) == 0.0 {
                        return None;
                    }
                    let whole = std::f64::consts::TAU;
                    let by = (angle(to) - angle(from)).rem_euclid(whole);
                    Some(if by > whole / 2.0 { by - whole } else { by })
                };
                [turn(a, p), turn(b, q)]
            }
            _ => continue,
        };
        for (point, by) in result.iter().zip(by) {
            if let Some(by) = by
                && by.abs() > SHIFT_ROUNDING
                && users.get(point) == Some(&1)
            {
                shifts.push(json!({"point": point, "by": by}));
            }
        }
    }
    shifts
}

/// The sources in chain order, the results, the sources without one and
/// the side ([`whole_chain`]).
type WholeChain = (Vec<String>, Vec<String>, Vec<String>, bool);

/// An offset's whole source chain where some sources have no curve of
/// their own (they vanished at the distance, mitcad#4004): the sources in
/// chain order (closed: from the first that has a result), the results of
/// those that have one in that order, those without (`dropped`) and the side
/// (left of the chain's direction). `Ok(None)` where the sources do not
/// form one chain through shared points: the caller takes the paired
/// sources alone.
fn whole_chain(
    s: &Sketch<'_>,
    parents: &[String],
    pairs: &[(String, String)],
) -> Result<Option<WholeChain>, String> {
    let ends: Option<Vec<(String, String)>> = parents
        .iter()
        .map(|p| {
            let e = s.entity(p).ok()?;
            Some((
                e["start"].as_str()?.to_owned(),
                e["end"].as_str()?.to_owned(),
            ))
        })
        .collect();
    let Some(ends) = ends else {
        return Ok(None);
    };
    let Some((mut order, mut forward)) = chain_walk(&ends) else {
        return Ok(None);
    };
    let child = |p: &String| pairs.iter().find(|(q, _)| q == p).map(|(_, c)| c.clone());
    // A closed chain starts at a source that has a result.
    let closed = order.len() > 1 && {
        let (first, last) = (order[0], order[order.len() - 1]);
        let (s0, e0) = &ends[first];
        let (s1, e1) = &ends[last];
        let start = if forward[0] { s0 } else { e0 };
        let finish = if forward[order.len() - 1] { e1 } else { s1 };
        start == finish
    };
    let shift = if closed {
        order
            .iter()
            .position(|i| child(&parents[*i]).is_some())
            .unwrap_or(0)
    } else {
        0
    };
    order.rotate_left(shift);
    forward.rotate_left(shift);
    let curves: Vec<String> = order.iter().map(|i| parents[*i].clone()).collect();
    let results: Vec<String> = curves.iter().filter_map(child).collect();
    let dropped: Vec<String> = curves
        .iter()
        .filter(|p| child(p).is_none())
        .cloned()
        .collect();
    // The side, from a source with a result (a line where there is one).
    let kept: Vec<(usize, String)> = curves
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, child(p)?)))
        .collect();
    let line = kept
        .iter()
        .find(|(i, _)| s.entity(&curves[*i]).is_ok_and(|e| e["type"] == "line"));
    let Some((i, result)) = line.or(kept.first()) else {
        return Ok(None);
    };
    let left = side_left(s, &curves[*i], result, forward[*i])?;
    Ok(Some((curves, results, dropped, left)))
}

/// The curves of `ends` (start and end points) in chain order through
/// their shared points, each with whether it runs from its start to its
/// end along the chain: an open chain from one of its free ends, a closed
/// one from the first curve. None where they do not form one chain (a
/// point shared by more than two, a curve joined to none).
fn chain_walk(ends: &[(String, String)]) -> Option<(Vec<usize>, Vec<bool>)> {
    let degree = |q: &str| ends.iter().filter(|(a, b)| a == q || b == q).count();
    if ends
        .iter()
        .any(|(a, b)| a == b || degree(a) > 2 || degree(b) > 2)
    {
        return None;
    }
    let first = ends
        .iter()
        .position(|(a, b)| degree(a) == 1 || degree(b) == 1)
        .unwrap_or(0);
    let (s0, t0) = &ends[first];
    // Leave the first curve through its end that joins another.
    let leave_by_end = !(degree(t0) == 1 && degree(s0) != 1);
    let mut order = vec![first];
    let mut forward = vec![leave_by_end];
    let mut used = vec![false; ends.len()];
    used[first] = true;
    let mut at = if leave_by_end { t0 } else { s0 };
    while order.len() < ends.len() {
        let i = (0..ends.len()).find(|&i| !used[i] && (ends[i].0 == *at || ends[i].1 == *at))?;
        used[i] = true;
        let runs = ends[i].0 == *at;
        order.push(i);
        forward.push(runs);
        at = if runs { &ends[i].1 } else { &ends[i].0 };
    }
    Some((order, forward))
}

/// A midpoint constraint of two curves (the API gives only its
/// `midPointCurve`: the other is no point): the midpoint of the first, a
/// line, lies on the second. A point at the line's middle takes the two
/// constraints.
pub(super) fn midpoint_on_curve(c: &SketchConstraint, s: &mut Sketch<'_>) -> Result<Group, String> {
    let names = s.names(&refs(c.refs.as_ref(), &["midPointCurve", "point"]))?;
    let [(a, Kind::Curve), (b, Kind::Curve)] = &names[..] else {
        return Err("a midpoint needs a point and a curve".to_owned());
    };
    let line = s.entity(a)?;
    if line["type"] != "line" {
        return Err(format!(
            "the midpoint of {a}, which is no line, is not supported"
        ));
    }
    let ends = |k: &str| s.point(line[k].as_str().ok_or("no end")?);
    let mid = scale(add(ends("start")?, ends("end")?), 0.5);
    let id = format!("p{}", s.fresh());
    let mut g = Group::default();
    g.entities
        .push(json!({"id": id, "type": "point", "at": mid}));
    g.constraints
        .push(json!({"type": "midpoint", "point": id, "curve": a}));
    g.constraints
        .push(json!({"type": "coincident", "point": id, "entity": b}));
    Ok(g)
}

/// Whether a midpoint constraint names two curves.
pub(super) fn is_curve_pair(c: &SketchConstraint, ids: &Ids) -> bool {
    resolve(&refs(c.refs.as_ref(), &["midPointCurve", "point"]), ids)
        .is_ok_and(|r| r.len() == 2 && r.iter().all(|(_, k)| *k == Kind::Curve))
}

/// An offset with round corners as a derived offset record: the source
/// chain in the file's order, each curve's offset, and the corner arcs by
/// the join (the offsets of the chain's curves `join` and `join + 1`, the
/// last and the first in a closed chain) they close. The offset curves and
/// the corner arcs are computed from the source after every solve (the
/// model's `offsets`, derived), so nothing else constrains them.
fn derived_offset(
    s: &Sketch<'_>,
    parents: &[(String, Kind)],
    pairs: &[(String, String)],
    corner_arcs: &[(String, P2)],
    distance: Value,
    g: &mut Group,
) -> Result<(), String> {
    let mut chain: Vec<(String, String)> = Vec::new();
    for (parent, _) in parents {
        let pair = pairs
            .iter()
            .find(|(p, _)| p == parent)
            .ok_or_else(|| format!("{parent} has no offset curve"))?;
        chain.push(pair.clone());
    }
    let n = chain.len();
    let ends = |name: &str| -> Result<[String; 2], String> {
        let e = s.entity(name)?;
        let end = |k: &str| e[k].as_str().map(str::to_owned).ok_or("no end");
        Ok([end("start")?, end("end")?])
    };
    let mut corners = Vec::new();
    for (arc, center) in corner_arcs {
        let mut join = None;
        for j in 0..n {
            let (a, b) = (ends(&chain[j].0)?, ends(&chain[(j + 1) % n].0)?);
            if a.iter()
                .filter(|p| b.contains(p))
                .any(|p| s.point(p).is_ok_and(|at| dist(at, *center) <= TOL))
            {
                join = Some(j);
                break;
            }
        }
        let j = join.ok_or("a round corner of the offset is not at a vertex of its chain")?;
        corners.push(json!({"join": j, "arc": arc}));
    }
    let left = offset_left(s, &chain)?;
    let (curves, results): (Vec<String>, Vec<String>) = chain.into_iter().unzip();
    g.offsets
        .push(json!({"curves": curves, "distance": distance, "left": left,
                          "results": results, "corners": corners, "derived": true}));
    Ok(())
}

/// The keys of a horizontal, vertical, parallel or perpendicular
/// constraint's entities, by its type.
fn axis_keys(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "HorizontalConstraint" | "VerticalConstraint" => Some(&["line"]),
        "ParallelConstraint" | "PerpendicularConstraint" => Some(&["lineOne", "lineTwo"]),
        _ => None,
    }
}

/// Whether a horizontal, vertical, parallel or perpendicular constraint
/// names an ellipse or an elliptical arc (its major axis, mitcad#2831).
pub(super) fn names_ellipse(c: &SketchConstraint, s: &Sketch<'_>) -> bool {
    let Some(keys) = c.constraint_type.as_deref().and_then(axis_keys) else {
        return false;
    };
    s.names(&refs(c.refs.as_ref(), keys)).is_ok_and(|names| {
        names.iter().any(|(n, k)| {
            *k == Kind::Curve
                && s.entity(n)
                    .is_ok_and(|e| matches!(e["type"].as_str(), Some("ellipse" | "elliptical_arc")))
        })
    })
}

/// A horizontal, vertical, parallel or perpendicular constraint that names
/// an ellipse or an elliptical arc holds its major axis (mitcad#2831: a
/// horizontal ellipse, a line parallel to an ellipse). Horizontal and
/// vertical hold the centre and the major axis' end; parallel and
/// perpendicular hold a construction line along the axis, from the centre
/// to that end, which MitCad's constraints of lines take.
pub(super) fn ellipse_axis(c: &SketchConstraint, s: &mut Sketch<'_>) -> Result<Group, String> {
    let kind = c.constraint_type.as_deref().unwrap_or_default();
    let keys = axis_keys(kind).ok_or("not a constraint of directions")?;
    let names = s.names(&refs(c.refs.as_ref(), keys))?;
    let axis_of = |s: &Sketch<'_>, name: &str| -> Result<Option<(String, String)>, String> {
        let e = s.entity(name)?;
        if !matches!(e["type"].as_str(), Some("ellipse" | "elliptical_arc")) {
            return Ok(None);
        }
        let end = |k: &str| e[k].as_str().map(str::to_owned).ok_or("no axis");
        Ok(Some((end("center")?, end("major")?)))
    };
    let mut g = Group::default();
    match (kind, &names[..]) {
        ("HorizontalConstraint" | "VerticalConstraint", [(e, Kind::Curve)]) => {
            let (center, major) = axis_of(s, e)?.ok_or("not an ellipse")?;
            let t = if kind == "HorizontalConstraint" {
                "horizontal_points"
            } else {
                "vertical_points"
            };
            g.constraints
                .push(json!({"type": t, "a": center, "b": major}));
        }
        (_, [(a, Kind::Curve), (b, Kind::Curve)]) => {
            let t = if kind == "ParallelConstraint" {
                "parallel"
            } else {
                "perpendicular"
            };
            let mut lines = Vec::new();
            for name in [a, b] {
                match axis_of(s, name)? {
                    Some((center, major)) => {
                        let line = format!("c{}", s.fresh());
                        g.entities
                            .push(json!({"id": line, "type": "line", "start": center,
                                               "end": major, "construction": true}));
                        lines.push(line);
                    }
                    None if s.entity(name)?["type"] == "line" => lines.push(name.clone()),
                    None => return Err(format!("{kind} of {name}, no line or ellipse")),
                }
            }
            g.constraints
                .push(json!({"type": t, "a": lines[0], "b": lines[1]}));
        }
        _ => return Err(format!("{kind}: unexpected entities")),
    }
    Ok(g)
}
