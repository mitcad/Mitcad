// SPDX-License-Identifier: MIT
//! Sketch offsets (mitcad#3980): a SolidCraft offset of lines and arcs, or
//! of a lone circle (`OffsetChain`, its `offset_distance` constraint
//! driving), as the MitCad sketch's offset record (`SketchDef::offsets`,
//! `core/sketch/src/offset.rs`), built as MitCad's own Offset builds one
//! (`SketchEdit::offset_with`): each line of the offset parallel to its
//! source at a `line_distance`, each arc or circle round its source's centre
//! with a construction line across the gap (a helper of the record) whose
//! `length` is the distance; every one of them the offset's parameter, the
//! file's (`d3 = 10 mm`), so that its curves follow their sources and the
//! distance. The side is the file's: where the offset lies of the first
//! source curve, the way MitCad walks the chain. The file pins an offset's
//! curve ends (`fixed`); the record holds them now, so they are not fixed.
//!
//! A driven offset distance (format 80, `driven-sketch-offset-distance`):
//! MitCad's offset record has no distance that other relations set: its
//! `distance` is a parameter that places its curves (`SketchOffset::
//! distance`, held by driving dimensions). An offset of one curve (a line,
//! an arc or a circle) is held by the sketch's own relations instead, as
//! exactly: parallel to its source, or round its centre, and the distance a
//! driven dimension that reads it (the file's parameter its reference). Of
//! a driven offset of several curves each curve follows its source the same
//! way, and the one distance they share is left out, named in the record.
//!
//! Left out, named in the sketch's record (their curves stay where the file
//! solved them): offsets whose outline lost a corner arc at the distance (a
//! retired role of its `topology`), offsets of splines, ellipses and conics
//! (`freeform_offsets` and the trimmed `freeform_chain_offsets` of format
//! 63): MitCad offsets such a curve by a spline it computes itself, of its
//! own pieces and points (a derived offset), not the file's curve. An
//! outline's corner roles with none retired are read as its curves
//! (mitcad#3985), and a sketch refused with its offset records is tried
//! again with them left out ([`NOT_SOLVED`]).

use std::collections::HashSet;

use mitcad_model::Kernel;
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::sketch::{
    Constraint, ConstraintKind, CurveKind, FreeformChainOffset, FreeformOffset, OffsetChain, Sketch,
};
use serde_json::{Value, json};

use super::sketch::Translated;
use super::{Importer, NotMapped};

/// How far (mm) an offset's curve may lie from where its distance puts it
/// in the file's solved sketch (the import's geometric tolerance,
/// mitcad#224).
const TOLERANCE: f64 = 0.01;

/// The sketch's numbering and the MitCad ids of the file's points and
/// curves, by index, as the translation made them.
pub(super) struct Numbering<'a> {
    /// The next entity number (points and curves share them).
    pub next: &'a mut usize,
    /// The next constraint number (constraints, dimensions and offsets).
    pub next_k: &'a mut usize,
    pub points: &'a [Option<String>],
    pub curves: &'a [Option<String>],
    /// Points a `fix` constraint holds.
    pub fixed_by_constraint: &'a [bool],
}

impl Numbering<'_> {
    fn point(&self, i: usize) -> Result<String, String> {
        self.points
            .get(i)
            .cloned()
            .flatten()
            .ok_or_else(|| format!("a curve uses point {i}, which the sketch does not have"))
    }

    fn curve(&self, i: usize) -> Result<String, Left> {
        self.curves
            .get(i)
            .cloned()
            .flatten()
            .ok_or(Left::Out(NOT_READ))
    }

    fn entity(&mut self, prefix: char) -> String {
        let id = format!("{prefix}{}", *self.next);
        *self.next += 1;
        id
    }

    fn constraint(&mut self) -> String {
        let id = format!("k{}", *self.next_k);
        *self.next_k += 1;
        id
    }
}

/// One source curve of an offset and the curve it made, as the file solved
/// them.
#[derive(Debug, Clone, Copy)]
enum Pair {
    /// Source `a` to `b`, the offset's line `p` to `q` (point indices).
    Line {
        a: usize,
        b: usize,
        p: usize,
        q: usize,
    },
    /// Counter-clockwise from `a` to `b` about `c`; the offset's arc about
    /// `oc` from `p` to `q`.
    Arc {
        c: usize,
        a: usize,
        b: usize,
        oc: usize,
        p: usize,
        q: usize,
    },
    /// A circle about `c` of radius `r`, the offset's about `oc` of `or`.
    Circle {
        c: usize,
        r: f64,
        oc: usize,
        or: f64,
    },
}

impl Pair {
    /// The source's ends (none for a circle).
    fn ends(&self) -> Option<(usize, usize)> {
        match *self {
            Pair::Line { a, b, .. } | Pair::Arc { a, b, .. } => Some((a, b)),
            Pair::Circle { .. } => None,
        }
    }

    /// The made curve's ends, which the file pins (none for a circle).
    fn made_ends(&self) -> Option<(usize, usize)> {
        match *self {
            Pair::Line { p, q, .. } | Pair::Arc { p, q, .. } => Some((p, q)),
            Pair::Circle { .. } => None,
        }
    }
}

/// Why an offset was left out: words for a person, no ids.
const NOT_READ: &str = "an offset that does not read";
const CORNERS_COME_AND_GO: &str = "an offset whose corner arcs come and go with its distance";
const NOT_LINES_AND_ARCS: &str =
    "an offset of curves other than lines and arcs, or of a circle with other curves";
const NOT_END_TO_END: &str = "an offset whose curves do not run end to end";
const NOT_AT_DISTANCE: &str =
    "an offset whose curves do not lie at its distance from their sources";
const FREEFORM: &str = "an offset of a spline, an ellipse or a conic (MitCad offsets such a curve by a spline it computes itself, not the curve the design has)";
const DRIVEN_SEVERAL: &str = "the one distance that other relations give an offset of several curves (each curve follows its source on its own: MitCad's offset sets its curves by a distance of its own)";
/// The sketch tried again without its offsets (mitcad#3985).
pub(super) const NOT_SOLVED: &str =
    "an offset with which the sketch's relations do not solve as MitCad's offset";

impl<K: Kernel> Importer<'_, '_, K> {
    /// The sketch's offsets into `t` (records, their relations, dimensions
    /// and helpers); what is left out counted and named. The file's
    /// `offset_distance` constraints are mapped with their offsets, or
    /// listed as left out. With `without`, every offset of lines, arcs and
    /// circles is left out for that reason (the sketch was refused with
    /// them, mitcad#3985).
    pub(super) fn sketch_offsets(
        &mut self,
        s: &Sketch,
        t: &mut Translated,
        n: &mut Numbering<'_>,
        without: Option<&'static str>,
    ) -> Result<(), NotMapped> {
        let mut handled: HashSet<String> = HashSet::new();
        let mut left_out = 0usize;
        let mut reasons: Vec<&'static str> = Vec::new();
        for v in &s.offsets {
            let chain = match OffsetChain::read(v) {
                Ok(chain) => chain,
                Err(_) => {
                    left_out += 1;
                    reasons.push(NOT_READ);
                    continue;
                }
            };
            if let Some(why) = without {
                left_out += 1;
                reasons.push(why);
                continue;
            }
            let distance = distance_of(s, |o| chain.owns_output(o));
            match self.offset(s, &chain, distance, t, n) {
                Ok(()) => {
                    if let Some(c) = distance {
                        handled.insert(c.id.clone());
                        t.dimensions_mapped += 1;
                    }
                }
                Err(Left::Out(why)) => {
                    left_out += 1;
                    reasons.push(why);
                }
                Err(Left::Failed(e)) => return Err(NotMapped::Failed(e)),
            }
        }
        for v in &s.freeform_offsets {
            left_out += 1;
            reasons.push(match FreeformOffset::read(v) {
                Ok(_) => FREEFORM,
                Err(_) => NOT_READ,
            });
        }
        for v in &s.freeform_chain_offsets {
            left_out += 1;
            reasons.push(match FreeformChainOffset::read(v) {
                Ok(_) => FREEFORM,
                Err(_) => NOT_READ,
            });
        }
        // The distances of the offsets left out (or of none).
        for c in &s.constraints {
            if matches!(c.kind, ConstraintKind::OffsetDistance { .. }) && !handled.contains(&c.id) {
                t.dropped.push(format!("{} ({})", c.id, c.kind.name()));
            }
        }
        for why in reasons {
            let why = why.to_owned();
            if !t.dropped.contains(&why) {
                t.dropped.push(why);
            }
        }
        // Counted, each a whole message for one and for several, the count
        // a plural template's (mitcad#3077): no English plural ending.
        let plural_count = left_out;
        match plural_count {
            0 => {}
            1 => t
                .counted_out
                .push("an offset is left out of the sketch".to_owned()),
            _ => t
                .counted_out
                .push(format!("{plural_count} offsets are left out of the sketch")),
        }
        Ok(())
    }

    /// One offset of lines, arcs or a circle into `t`, or why it is left
    /// out.
    fn offset(
        &mut self,
        s: &Sketch,
        chain: &OffsetChain,
        distance: Option<&Constraint>,
        t: &mut Translated,
        n: &mut Numbering<'_>,
    ) -> Result<(), Left> {
        // An outline's corner roles (a newer format's `topology`, mitcad#
        // 3985): with none retired, its curves are the roles' in the chain's
        // order, as MitCad's offset keeps them; a retired one (a corner arc
        // that vanished at the distance, its neighbours meeting past it on
        // points of their own) is not.
        let outputs: Vec<String> = match &chain.topology {
            None => chain.outputs.clone(),
            Some(topology) => {
                let roles = topology
                    .get("roles")
                    .and_then(Value::as_array)
                    .ok_or(Left::Out(NOT_READ))?;
                if roles
                    .iter()
                    .any(|r| r.get("retired").and_then(Value::as_bool) == Some(true))
                {
                    return Err(Left::Out(CORNERS_COME_AND_GO));
                }
                roles
                    .iter()
                    .map(|r| r.get("output").and_then(Value::as_str).map(str::to_owned))
                    .collect::<Option<_>>()
                    .ok_or(Left::Out(NOT_READ))?
            }
        };
        if chain.sources.is_empty() || chain.sources.len() != outputs.len() {
            return Err(Left::Out(NOT_READ));
        }
        let mut pairs = Vec::with_capacity(chain.sources.len());
        for ((source, _), output) in chain.sources.iter().zip(&outputs) {
            let (Some(si), Some(oi)) = (s.curve_index(source), s.curve_index(output)) else {
                return Err(Left::Out(NOT_READ));
            };
            let pair = match (&s.curves[si].kind, &s.curves[oi].kind) {
                (CurveKind::Line { a, b }, CurveKind::Line { a: p, b: q }) => Pair::Line {
                    a: *a,
                    b: *b,
                    p: *p,
                    q: *q,
                },
                (CurveKind::Arc { c, a, b }, CurveKind::Arc { c: oc, a: p, b: q }) => Pair::Arc {
                    c: *c,
                    a: *a,
                    b: *b,
                    oc: *oc,
                    p: *p,
                    q: *q,
                },
                (CurveKind::Circle { c, r }, CurveKind::Circle { c: oc, r: or })
                    if chain.sources.len() == 1 =>
                {
                    Pair::Circle {
                        c: *c,
                        r: *r,
                        oc: *oc,
                        or: *or,
                    }
                }
                _ => return Err(Left::Out(NOT_LINES_AND_ARCS)),
            };
            pairs.push((si, oi, pair));
        }
        let at = |i: usize| -> Result<[f64; 2], Left> {
            s.points.get(i).map(|p| p.pos).ok_or(Left::Out(NOT_READ))
        };
        let d = chain.distance.abs();
        if !(d.is_finite() && d > 1e-9) {
            return Err(Left::Out(NOT_AT_DISTANCE));
        }
        // Each curve at the distance from its source, as the file solved
        // them.
        for (_, _, pair) in &pairs {
            let off = match *pair {
                Pair::Line { a, b, p, q } => {
                    let (a, b, p, q) = (at(a)?, at(b)?, at(p)?, at(q)?);
                    let (Some(u), Some(v)) = (unit(sub(b, a)), unit(sub(q, p))) else {
                        return Err(Left::Out(NOT_AT_DISTANCE));
                    };
                    let m = mid(p, q);
                    cross(u, v).abs() > 1e-6 || (cross(u, sub(m, a)).abs() - d).abs() > TOLERANCE
                }
                Pair::Arc { c, a, oc, p, .. } => {
                    let (c, a, oc, p) = (at(c)?, at(a)?, at(oc)?, at(p)?);
                    dist(c, oc) > TOLERANCE
                        || ((dist(p, oc) - dist(a, c)).abs() - d).abs() > TOLERANCE
                }
                Pair::Circle { c, r, oc, or } => {
                    dist(at(c)?, at(oc)?) > TOLERANCE || ((or - r).abs() - d).abs() > TOLERANCE
                }
            };
            if off {
                return Err(Left::Out(NOT_AT_DISTANCE));
            }
        }
        // The way MitCad walks the chain (`offset::chain_directions`): the
        // first curve toward the second, each next one on from where the
        // one before ends. The file's chain must run so, end to end.
        let forward = match pairs.as_slice() {
            [_] => true,
            [(_, _, first), (_, _, second), ..] => {
                let ((_, b0), (a1, b1)) = (
                    first.ends().ok_or(Left::Out(NOT_LINES_AND_ARCS))?,
                    second.ends().ok_or(Left::Out(NOT_LINES_AND_ARCS))?,
                );
                b0 == a1 || b0 == b1
            }
            [] => return Err(Left::Out(NOT_READ)),
        };
        if pairs.len() > 1 {
            let (a0, b0) = pairs[0].2.ends().ok_or(Left::Out(NOT_LINES_AND_ARCS))?;
            let mut end = if forward { b0 } else { a0 };
            for (_, _, pair) in &pairs[1..] {
                let (a, b) = pair.ends().ok_or(Left::Out(NOT_LINES_AND_ARCS))?;
                end = if a == end {
                    b
                } else if b == end {
                    a
                } else {
                    return Err(Left::Out(NOT_END_TO_END));
                };
            }
        }
        // The side: to the left of the first curve the way it runs.
        let left = match pairs[0].2 {
            Pair::Line { a, b, p, q } => {
                let (a, b) = (at(a)?, at(b)?);
                let dir = if forward { sub(b, a) } else { sub(a, b) };
                cross(dir, sub(mid(at(p)?, at(q)?), mid(a, b))) > 0.0
            }
            // Counter-clockwise travel has the centre on the left.
            Pair::Arc { c, a, oc, p, .. } => {
                (dist(at(p)?, at(oc)?) < dist(at(a)?, at(c)?)) == forward
            }
            Pair::Circle { r, or, .. } => or < r,
        };
        let driven = distance.is_some_and(|c| c.driven);
        // The distance: a driving offset's parameter, its first use the
        // slot that makes it (`d3 = 10 mm`), the others its name.
        let (first_value, name) = if driven {
            (None, None)
        } else {
            let slot = self.offset_slot(distance, d).map_err(Left::Failed)?;
            let name = slot.split(" = ").next().unwrap_or(&slot).trim().to_owned();
            (Some(slot), Some(name))
        };
        let mut curves = Vec::new();
        let mut results = Vec::new();
        let mut helpers = Vec::new();
        for (k, (si, oi, pair)) in pairs.iter().enumerate() {
            let (source, made) = (n.curve(*si)?, n.curve(*oi)?);
            curves.push(json!(source));
            results.push(json!(made));
            // Driving: every curve's distance the parameter; driven: the
            // first one's read by a driven dimension.
            let value = if driven {
                (k == 0).then(|| {
                    Distance::Driven(distance.and_then(|c| c.reference().map(str::to_owned)))
                })
            } else if k == 0 {
                first_value.clone().map(Distance::Value)
            } else {
                name.clone().map(Distance::Value)
            };
            match *pair {
                Pair::Line { .. } => {
                    if !related(t, "parallel", &source, &made) {
                        let k = n.constraint();
                        t.constraints
                            .push(json!({"id": k, "type": "parallel", "a": source, "b": made}));
                    }
                    if let Some(value) = value {
                        let k = n.constraint();
                        let mut dim =
                            json!({"id": k, "type": "line_distance", "a": source, "b": made});
                        self.distance_into(&mut dim, value);
                        t.dimensions.push(dim);
                    }
                }
                Pair::Arc { c, oc, .. } | Pair::Circle { c, oc, .. } => {
                    let center = n.point(c).map_err(Left::Failed)?;
                    let made_center = n.point(oc).map_err(Left::Failed)?;
                    if center != made_center && !related(t, "concentric", &source, &made) {
                        let k = n.constraint();
                        t.constraints
                            .push(json!({"id": k, "type": "concentric", "a": source, "b": made}));
                    }
                    let Some(value) = value else { continue };
                    // A construction line across the gap along a radius
                    // (an arc's middle, a circle's angle 0), from the
                    // source to the offset's curve through the centre.
                    let o = at(c)?;
                    let (r, angle, r_made) = match *pair {
                        Pair::Arc { a, b, p, oc, .. } => {
                            let (va, vb) = (sub(at(a)?, o), sub(at(b)?, o));
                            let (a0, a1) = (va[1].atan2(va[0]), vb[1].atan2(vb[0]));
                            let sweep = (a1 - a0).rem_euclid(std::f64::consts::TAU);
                            (norm(va), a0 + sweep / 2.0, dist(at(p)?, at(oc)?))
                        }
                        Pair::Circle { r, or, .. } => (r, 0.0, or),
                        Pair::Line { .. } => continue,
                    };
                    let along = [angle.cos(), angle.sin()];
                    let (p0, p1, line) = (n.entity('p'), n.entity('p'), n.entity('c'));
                    t.entities.extend([
                        json!({"id": p0, "type": "point", "at": add(o, scale(along, r))}),
                        json!({"id": p1, "type": "point", "at": add(o, scale(along, r_made))}),
                        json!({"id": line, "type": "line", "start": p0, "end": p1, "construction": true}),
                    ]);
                    for (point, entity) in [(&p0, &source), (&p1, &made), (&center, &line)] {
                        let k = n.constraint();
                        t.constraints.push(
                            json!({"id": k, "type": "coincident", "point": point, "entity": entity}),
                        );
                    }
                    let k = n.constraint();
                    let mut dim = json!({"id": k, "type": "length", "line": line});
                    self.distance_into(&mut dim, value);
                    t.dimensions.push(dim);
                    helpers.push(json!(line));
                }
            }
        }
        if driven {
            if pairs.len() > 1 {
                t.dropped.push(DRIVEN_SEVERAL.to_owned());
            }
            return Ok(());
        }
        // The record holds the curves' ends now: the file pins them.
        for (_, _, pair) in &pairs {
            let Some((p, q)) = pair.made_ends() else {
                continue;
            };
            for i in [p, q] {
                let linked = s.points.get(i).is_some_and(|p| p.link.is_some());
                if linked || n.fixed_by_constraint.get(i).copied().unwrap_or(false) {
                    continue;
                }
                let point = n.point(i).map_err(Left::Failed)?;
                if let Some(e) = t.entities.iter_mut().find(|e| e["id"] == json!(point))
                    && let Some(o) = e.as_object_mut()
                {
                    o.remove("fixed");
                }
            }
        }
        let k = n.constraint();
        let mut record = json!({
            "id": k,
            "curves": curves,
            "distance": name,
            "results": results,
            "helpers": helpers,
        });
        if left {
            record["left"] = json!(true);
        }
        t.offsets.push(record);
        Ok(())
    }

    /// The slot of a driving offset's distance: its constraint's parameter
    /// and expression (the size of a negative one), else the file's number.
    fn offset_slot(&mut self, distance: Option<&Constraint>, d: f64) -> Result<String, String> {
        let Some(c) = distance else {
            return Ok(self.params.unnamed(self.doc, &format!("{d}")));
        };
        let value = c.kind.value().unwrap_or(d);
        let expr = c
            .param
            .as_ref()
            .and_then(|n| self.design.params.iter().find(|p| &p.name == n))
            .map(|p| p.expr.clone())
            .unwrap_or_else(|| format!("{}", value.abs()));
        if value < 0.0 {
            self.params
                .slot_of(self.doc, c.param.as_deref(), &expr, Kind::Length, |n| {
                    format!("abs({n})")
                })
        } else {
            self.params
                .slot(self.doc, c.param.as_deref(), &expr, Kind::Length)
        }
    }

    /// A distance dimension's value: the offset's parameter, or driven with
    /// the file's parameter its reference.
    fn distance_into(&mut self, dim: &mut Value, value: Distance) {
        match value {
            Distance::Value(v) => dim["value"] = json!(v),
            Distance::Driven(param) => {
                dim["driven"] = json!(true);
                if let Some(n) = param {
                    dim["reference"] = json!(self.params.reference(self.doc, &n));
                }
            }
        }
    }
}

/// A distance dimension's value.
enum Distance {
    /// A slot or a parameter's name.
    Value(String),
    /// Driven, with the file's parameter.
    Driven(Option<String>),
}

/// Why an offset did not come in: left out with a reason a person reads,
/// or a failure of the whole sketch.
enum Left {
    Out(&'static str),
    Failed(String),
}

/// The file's `offset_distance` constraint of the offset that owns an
/// output.
fn distance_of(s: &Sketch, owns: impl Fn(&str) -> bool) -> Option<&Constraint> {
    s.constraints.iter().find(|c| match &c.kind {
        ConstraintKind::OffsetDistance { output, .. } => owns(output),
        _ => false,
    })
}

/// The curves of the offset outline `association` (a newer format's
/// `topology` id, which a profile of offset boundaries names), its retired
/// corner roles left out (mitcad#3985).
pub(super) fn boundary_outputs(s: &Sketch, association: &str) -> Option<Vec<String>> {
    let v = s
        .offsets
        .iter()
        .find(|o| o.pointer("/topology/id").and_then(Value::as_str) == Some(association))?;
    let roles = v.pointer("/topology/roles")?.as_array()?;
    Some(
        roles
            .iter()
            .filter(|r| r.get("retired").and_then(Value::as_bool) != Some(true))
            .filter_map(|r| r.get("output").and_then(Value::as_str).map(str::to_owned))
            .collect(),
    )
}

/// Whether the translation holds curves `a` and `b` by a constraint of
/// `kind` already (the file's own parallel between an offset's line and its
/// source, say).
fn related(t: &Translated, kind: &str, a: &str, b: &str) -> bool {
    t.constraints.iter().any(|c| {
        c["type"] == kind && ((c["a"] == a && c["b"] == b) || (c["a"] == b && c["b"] == a))
    })
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: [f64; 2], k: f64) -> [f64; 2] {
    [a[0] * k, a[1] * k]
}

fn mid(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    scale(add(a, b), 0.5)
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn norm(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    norm(sub(a, b))
}

fn unit(a: [f64; 2]) -> Option<[f64; 2]> {
    let l = norm(a);
    (l > 1e-12).then(|| scale(a, 1.0 / l))
}
