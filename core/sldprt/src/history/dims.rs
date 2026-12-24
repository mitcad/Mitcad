// SPDX-License-Identifier: MIT
//! The driving dimensions of a sketch of a model stream's tree (a part
//! saved in 2006 or before, [`super::archive::model_stream`]), and the
//! horizontal, vertical and coincident relations its lines and points keep,
//! as the dump's sketch dimensions and constraints (`core/import/SCHEMA.md`,
//! the sketch detail; mitcad#5441). The replay makes them MitCad sketch
//! dimensions and constraints, so that a sketch's size can be edited after
//! the import and the part rebuilds.
//!
//! **Dimensions.** Each dimension of the sketch is a few nodes named alike
//! (`D1`, `D2`) after its sketch's records, each a parameter of the value
//! layout ([`super::archive::dimension_value`]). After a node's value: a
//! byte, a u32 (a number that runs on through the part), 11 zero bytes, a
//! u32 kind (1 a distance, 2 an angle, 15 a circle's or arc's size), the u16 2, a u16
//! flag, 6 bytes, then the entities it measures as handles: each a class
//! tag (`0x8000 | index`), the u16 number of the entity and `ff ff ff ff`.
//! A point's number is its place among the sketch's points (from 0, as its
//! segments name them); a line's its place among its line records (from 1,
//! [`super::sketch::Sketch::line_ids`]); a circle's or arc's its place
//! among the sketch's circles and arcs (from 0). The node whose flag is 0
//! keeps the dimension's value; the others (flag 1) keep other lengths of
//! the dimension *(the reported part of 2006: each of its square's two
//! sides and its circle's diameter keep two nodes, the first 54.3, 52.5
//! and 17.1 mm, the second 50, 50 and 20 mm, what the sketch's points
//! measure)*. A handle's class is told by its tag: the line handles' tag
//! is the one the stream's horizontal and vertical relations use (below),
//! which name lines only; a distance's handle of another tag names a point,
//! a circle size's its circle or arc. A dimension is given only where its
//! entities measure its value (within 0.01 µm): two points their distance
//! (aligned, else along the sketch's x or y axis), a point and a line the
//! point's distance from the line, two parallel lines their distance, a
//! circle or arc its diameter or radius. Other dimensions (those of
//! entities the sketch does not hold, such as an edge of the body
//! projected) are left out.
//!
//! **Angles** (mitcad#5458). An angle dimension is of kind 2, its value in
//! radians, its two handles lines; it is given where the lines meet at its
//! value or at its supplement (within 1e-8 rad), as the dump's angular
//! dimension between the two lines (`SketchAngularDimension`, the replay
//! taking the sector of the lines whose angle is the value) *(the corpus's
//! part of `_MO_VERSION_1950`: a trapezoid of a 45 and a 110 degree corner,
//! both angles between its bottom and a side; the reported part of 2006
//! keeps none)*.
//!
//! **Parts saved before 2006** (`_MO_VERSION_1950`, mitcad#5458) lay the
//! nodes out shorter ([`archive::earlier_model_node`]): the value 18 bytes
//! after the name, then three zero bytes, the running number, at once the
//! u32 kind, the u16 2, the u16 flag, 4 bytes, then the handles of 4 bytes
//! each (no `ff ff ff ff`), a line's number its place among the line
//! records from 0 *(the part's trapezoid: its sides 0 to 3; its 100 mm
//! between lines 1 and 3, its 60 mm top between points 1 and 3, its 15 mm
//! from a projected vertex, point 13, to its corner, point 0)*. Its
//! relations keep the 4-byte handles too.
//!
//! **Relations.** A relation is a record of a u32 type, the u32 2, a u32 0,
//! `fe ff 00 00`, then its handles as a dimension's: type 4 horizontal and
//! 5 vertical on a line, 9 coincident on two points *(the reported part:
//! its square's four sides, two of each, and its corner at the projected
//! origin)*. Each is given only where the sketch's geometry keeps it; the
//! other types are not read.
//!
//! **Feature streams** (`Contents/Config-<id>-ResolvedFeatures`, parts saved
//! since 2007; [`feature_sketch`], mitcad#5443). The dimension nodes are
//! laid out alike, the kind and the handles further on
//! ([`feature_value_node`]), a dimension often kept by several nodes, of
//! which the one of flag 0 keeps its value. A handle's class is told by
//! its tag, learned per stream ([`tags`]: from the horizontal and vertical
//! relations, the radii and diameters, and the dimension classes declared
//! right before a stream's first dimension of each). The numbers differ
//! from the older layout's: a point's is its place among the sketch's
//! points; a line's its record's place among the sketch's line records,
//! from 0, the sketch's helper segment and the lines not read as curves
//! (projected from a plane) counted; a circle's or arc's likewise among
//! the circle records ([`super::sketch::Sketch::line_places`]) *(NIST's
//! public test model CTC 2: its sketch's lines to the projected axes take
//! the places 0 and 3; the private corpus's 250 first compound parts: of
//! the value nodes whose handles are told, 3,083 distances between two
//! points, 479 between two lines, 347 between a point and a line, 462
//! radii and diameters, 168 diameters across an axis and 26 angles measure
//! their value so; the line numbers features use
//! ([`super::sketch::Sketch::line_ids`]) fit only 396 of those 479)*.
//! Angles (kind 2), radii (kind 3) and diameters across a revolution's axis
//! (kind 41) are read too, and a circle or arc in a distance stands for its
//! centre. The relations are read as above, with a point coincident with a
//! line besides; in the record container (parts saved since 2015) the
//! zero before `fe ff 00 00` is a u16, not a u32 ([`relation_at`]).
//!
//! Since mitcad#5462 a distance to a circle's or arc's nearest or farthest
//! point (the words after the handles, [`feature_value_node`]) comes in as a
//! distance to its rim ([`rim_distance`]); an offset of the sketch's own
//! curves (kind 47, [`offset_chains`]) or of curves converted from the
//! body's edges (kind 16, [`offset_relations`]) as an offset whose
//! dimension drives its distance; and a driven dimension as a reference
//! (`isDriving` false), never as one that drives. Since mitcad#5509 a
//! kind-47 offset whose data keeps no chains is named by the points its
//! loop data stores ([`super::offset_loop`]).
//!
//! Since mitcad#5537 a distance between two points takes its orientation
//! from its dimension's class, the object the node is the parameter of
//! ([`dimension_classes`]: `sgPntPntDist` aligned, `sgPntPntHorDist`
//! horizontal, `sgPntPntVertDist` vertical), no longer from its value
//! alone; a horizontal and a vertical distance of one value between the
//! same points both come in *(the private corpus: four sketches keep such
//! a pair at 45 degrees, both driving; the value node's bytes are the
//! same in both)*.

use serde_json::{Value, json};

use super::archive::{self, Node, u16_at, u32_at};
use super::sketch::{Curve, Point, Sketch};

/// Centimetres per metre: the dump's lengths are in centimetres.
const CM: f64 = 100.0;

/// How near a measure has to be to the value the file keeps (metres).
const SAME: f64 = 1e-8;

/// A dimension's or relation's handle: its class tag and entity number.
type Handle = (u16, u16);

/// The handle at `at`: a class tag, its entity number and `ff ff ff ff`.
fn handle_at(d: &[u8], at: usize) -> Option<Handle> {
    let (tag, number, end) = (u16_at(d, at)?, u16_at(d, at + 2)?, u32_at(d, at + 4)?);
    (tag & 0x8000 != 0 && !matches!(tag, 0xfffe | 0xffff) && end == u32::MAX)
        .then_some((tag, number))
}

/// The handles from `at` on: up to `most` of them. Newer feature streams
/// keep a u32 0 after each handle *(NIST's public test models, saved in
/// 2018, and part of the private corpus; mitcad#5443)*: it is passed over
/// where another handle follows it.
fn handles(d: &[u8], at: usize, most: usize) -> Vec<Handle> {
    handles_to(d, at, most).0
}

/// The handles from `at` on, as [`handles`], and where the last one ends
/// (before the u32 0 a newer save keeps after it).
fn handles_to(d: &[u8], mut at: usize, most: usize) -> (Vec<Handle>, usize) {
    let mut out = Vec::new();
    while out.len() < most {
        let Some(h) = handle_at(d, at) else {
            break;
        };
        out.push(h);
        at += 8;
        if u32_at(d, at) == Some(0) && handle_at(d, at + 4).is_some() {
            at += 4;
        }
    }
    (out, at)
}

/// The short handles of parts saved before 2006 from `at` on (mitcad#5458):
/// up to `most` of them, each its class tag and entity number alone (4
/// bytes, no `ff ff ff ff`).
fn short_handles(d: &[u8], mut at: usize, most: usize) -> Vec<Handle> {
    let mut out = Vec::new();
    while out.len() < most {
        let (Some(tag), Some(number)) = (u16_at(d, at), u16_at(d, at + 2)) else {
            break;
        };
        if tag & 0x8000 == 0 || matches!(tag, 0xfffe | 0xffff) {
            break;
        }
        out.push((tag, number));
        at += 4;
    }
    out
}

/// A dimension node read: its value (metres or radians), kind and handles,
/// and whether it is laid out as parts saved before 2006 lay it out
/// ([`archive::earlier_model_node`]: its handles short, its lines numbered
/// from 0); None where it is not the node that keeps the dimension's value
/// (flag 0) or not laid out so.
fn value_node(d: &[u8], node: &Node) -> Option<(f64, u32, Vec<Handle>, bool)> {
    let value = archive::dimension_value(d, node)?;
    // After the value (`archive::value_offset`): 22 bytes after the name,
    // its kind 23 bytes on; 18 and 15 in the earlier layout.
    let earlier = archive::earlier_model_node(d, node);
    let k = if earlier {
        node.end + 18 + 15
    } else {
        node.end + 22 + 23
    };
    let kind = u32_at(d, k)?;
    if u16_at(d, k + 4)? != 2 || u16_at(d, k + 6)? != 0 {
        return None;
    }
    let first = k + if earlier { 12 } else { 14 };
    let h = if earlier {
        short_handles(d, first, 3)
    } else {
        handles(d, first, 3)
    };
    Some((value, kind, h, earlier))
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The curve a line handle's number names: its place among the line
/// records from 1, from 0 in parts saved before 2006 (`earlier`).
fn line_curve(s: &Sketch, number: u16, earlier: bool) -> Option<usize> {
    let id = u32::from(number) + u32::from(earlier);
    s.line_ids.iter().position(|i| *i == Some(id))
}

/// The ends of a line curve.
fn line_ends(s: &Sketch, k: usize) -> Option<(Point, Point)> {
    match s.curves.get(k)? {
        Curve::Line { start, end } => Some((*s.points.get(*start)?, *s.points.get(*end)?)),
        _ => None,
    }
}

/// A point's distance from a line's infinite line.
fn point_line_distance(p: Point, (a, b): (Point, Point)) -> Option<f64> {
    let length = distance(a, b);
    (length > 0.0).then(|| ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)).abs() / length)
}

/// The circle or arc a circle handle's number names, and its radius.
fn round_curve(s: &Sketch, number: u16) -> Option<(usize, f64)> {
    let (k, curve) = s
        .curves
        .iter()
        .enumerate()
        .filter(|(_, c)| matches!(c, Curve::Arc { .. } | Curve::Circle { .. }))
        .nth(usize::from(number))?;
    let (center, on) = match *curve {
        Curve::Arc { start, center, .. } => (center, start),
        Curve::Circle { center, seam } => (center, seam),
        _ => return None,
    };
    Some((k, distance(*s.points.get(center)?, *s.points.get(on)?)))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME
}

/// The tag of the stream's line handles: the commonest one of the
/// horizontal and vertical relations ([`older_relation_at`]), which name lines
/// only; None without such relations. A dimension's handle of another tag
/// names a point.
fn line_tag(d: &[u8]) -> Option<u16> {
    let mut counts: Vec<(u16, usize)> = Vec::new();
    for at in 0..d.len() {
        if let Some((4 | 5, h, _)) = older_relation_at(d, at)
            && let [(tag, _)] = h[..]
        {
            match counts.iter_mut().find(|(t, _)| *t == tag) {
                Some((_, n)) => *n += 1,
                None => counts.push((tag, 1)),
            }
        }
    }
    counts.into_iter().max_by_key(|&(_, n)| n).map(|(t, _)| t)
}

/// The bytes a relation record takes before its handles, at the least
/// (the record container's form, [`relation_at`]).
const RELATION_HEAD: usize = 14;

/// A relation record at `at`: its type and handles. The record is a u32
/// type, the u32 2, a u32 0 and `fe ff 00 00` in a compound file; in the
/// record container (parts saved since 2015) the zero is a u16, so the
/// handles start 14 bytes on, not 16 *(the GitHub #1529 part: its base
/// flange sketch's three horizontal and three vertical lines, none read
/// before, so that its walls tilted when its tab was made longer;
/// mitcad#5443)*.
fn relation_at(d: &[u8], at: usize) -> Option<(u32, Vec<Handle>)> {
    relation_of(d, at, |kind| matches!(kind, 4 | 5 | 9))
}

/// A relation record at `at` of a type `wanted` takes ([`relation_at`]).
fn relation_of(d: &[u8], at: usize, wanted: fn(u32) -> bool) -> Option<(u32, Vec<Handle>)> {
    let kind = u32_at(d, at)?;
    if !wanted(kind) || u32_at(d, at + 4)? != 2 {
        return None;
    }
    let head = if u32_at(d, at + 8)? == 0 && d.get(at + 12..at + 16)? == [0xfe, 0xff, 0, 0] {
        16
    } else if d.get(at + 8..at + 14)? == [0, 0, 0xfe, 0xff, 0, 0] {
        RELATION_HEAD
    } else {
        return None;
    };
    Some((kind, handles(d, at + head, 2)))
}

/// A relation record of a model stream's tree at `at` ([`relation_at`]):
/// its type, its handles and whether they are the short ones of parts
/// saved before 2006 ([`short_handles`], after the compound file's 16-byte
/// head, where no handle with `ff ff ff ff` follows; mitcad#5458).
fn older_relation_at(d: &[u8], at: usize) -> Option<(u32, Vec<Handle>, bool)> {
    let (kind, h) = relation_at(d, at)?;
    if h.is_empty() && u32_at(d, at + 8)? == 0 && d.get(at + 12..at + 16)? == [0xfe, 0xff, 0, 0] {
        return Some((kind, short_handles(d, at + 16, 2), true));
    }
    Some((kind, h, false))
}

/// The angle between two lines' directions, from 0 to π.
fn angle_between(l: (Point, Point), m: (Point, Point)) -> f64 {
    let (u, w) = (
        (l.1.x - l.0.x, l.1.y - l.0.y),
        (m.1.x - m.0.x, m.1.y - m.0.y),
    );
    (u.0 * w.1 - u.1 * w.0).abs().atan2(u.0 * w.0 + u.1 * w.1)
}

/// A dimension's type, entities and orientation where the sketch's
/// geometry measures its value; `lines` the stream's line handle tag
/// ([`line_tag`]): a handle of that tag names a line, one of another a
/// point; `earlier` a node laid out as parts saved before 2006 lay it out
/// (its lines numbered from 0, [`line_curve`]).
fn measured(
    s: &Sketch,
    value: f64,
    kind: u32,
    h: &[Handle],
    lines: Option<u16>,
    earlier: bool,
) -> Option<(&'static str, Value)> {
    let point = |n: u16| s.points.get(usize::from(n)).copied();
    let is_line = |tag: u16| lines == Some(tag);
    let line_of = |n: u16| line_curve(s, n, earlier);
    match (kind, h) {
        // Two lines: their angle or its supplement. Without the stream's
        // line tag two handles of one tag are taken for lines (the
        // lines' angle tells).
        (2, [(ta, a), (tb, b)]) if lines.map_or(ta == tb, |t| *ta == t && *tb == t) => {
            let (i, j) = (line_of(*a)?, line_of(*b)?);
            let between = angle_between(line_ends(s, i)?, line_ends(s, j)?);
            ((between - value).abs() <= SAME_ANGLE
                || (std::f64::consts::PI - between - value).abs() <= SAME_ANGLE)
                .then(|| {
                    (
                        "SketchAngularDimension",
                        json!({"refs": {"lineOne": format!("c{i}"), "lineTwo": format!("c{j}")}}),
                    )
                })
        }
        (15, [(_, n)]) => {
            let (k, radius) = round_curve(s, *n)?;
            let c = format!("c{k}");
            if near(2.0 * radius, value) {
                Some(("SketchDiameterDimension", json!({"refs": {"entity": c}})))
            } else if near(radius, value) {
                Some(("SketchRadialDimension", json!({"refs": {"entity": c}})))
            } else {
                None
            }
        }
        (1, [(ta, a), (tb, b)]) => {
            // Two points: aligned, else along an axis.
            if !is_line(*ta)
                && !is_line(*tb)
                && let (Some(p), Some(q)) = (point(*a), point(*b))
            {
                let orientation = if near(distance(p, q), value) {
                    Some("AlignedDimensionOrientation")
                } else if near((p.x - q.x).abs(), value) {
                    Some("HorizontalDimensionOrientation")
                } else if near((p.y - q.y).abs(), value) {
                    Some("VerticalDimensionOrientation")
                } else {
                    None
                };
                if let Some(o) = orientation {
                    return Some((
                        "SketchLinearDimension",
                        json!({"refs": {"entityOne": format!("p{a}"), "entityTwo": format!("p{b}")},
                               "props": {"orientation": o}}),
                    ));
                }
            }
            // Two parallel lines.
            if is_line(*ta)
                && is_line(*tb)
                && let (Some(i), Some(j)) = (line_of(*a), line_of(*b))
                && let (Some(l), Some(m)) = (line_ends(s, i), line_ends(s, j))
            {
                let (u, w) = (
                    (l.1.x - l.0.x, l.1.y - l.0.y),
                    (m.1.x - m.0.x, m.1.y - m.0.y),
                );
                let cross = u.0 * w.1 - u.1 * w.0;
                let parallel = cross.abs() <= 1e-12 * distance(l.0, l.1) * distance(m.0, m.1);
                if parallel && point_line_distance(m.0, l).is_some_and(|g| near(g, value)) {
                    return Some((
                        "SketchOffsetDimension",
                        json!({"refs": {"line": format!("c{i}"), "entityTwo": format!("c{j}")}}),
                    ));
                }
            }
            // A point and a line, in either order.
            if is_line(*ta) != is_line(*tb) {
                let (p, l) = if is_line(*tb) { (*a, *b) } else { (*b, *a) };
                if let (Some(q), Some(k)) = (point(p), line_of(l))
                    && line_ends(s, k)
                        .and_then(|ends| point_line_distance(q, ends))
                        .is_some_and(|g| near(g, value))
                {
                    return Some((
                        "SketchLinearDimension",
                        json!({"refs": {"entityOne": format!("p{p}"),
                                        "entityTwo": format!("c{k}")}}),
                    ));
                }
            }
            None
        }
        _ => None,
    }
}

/// The relations of the sketch's span `d[from..to]` its geometry keeps:
/// horizontal and vertical lines and coincident points (two handles of a
/// tag other than the lines', `lines`). A relation of short handles (parts
/// saved before 2006) numbers its lines from 0.
fn relations(d: &[u8], from: usize, to: usize, s: &Sketch, lines: Option<u16>) -> Vec<Value> {
    let to = to.min(d.len());
    let mut out: Vec<Value> = Vec::new();
    let mut at = from;
    while at + 16 <= to {
        let Some((kind, h, short)) = older_relation_at(d, at) else {
            at += 1;
            continue;
        };
        let constraint = match (kind, &h[..]) {
            (4 | 5, [(_, n)]) => line_curve(s, *n, short).and_then(|k| {
                let (a, b) = line_ends(s, k)?;
                let (keeps, name) = if kind == 4 {
                    (near(a.y, b.y), "HorizontalConstraint")
                } else {
                    (near(a.x, b.x), "VerticalConstraint")
                };
                keeps.then(|| json!({"type": name, "refs": {"line": format!("c{k}")}}))
            }),
            (9, [(ta, a), (tb, b)]) if ta == tb && lines != Some(*ta) && a != b => {
                match (s.points.get(usize::from(*a)), s.points.get(usize::from(*b))) {
                    (Some(p), Some(q)) if distance(*p, *q) <= SAME => Some(json!({
                        "type": "CoincidentConstraint",
                        "refs": {"point": format!("p{a}"), "entity": format!("p{b}")}})),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(mut c) = constraint
            && !out
                .iter()
                .any(|o| o["type"] == c["type"] && o["refs"] == c["refs"])
        {
            c["id"] = json!(format!("k{}", out.len()));
            out.push(c);
        }
        let step = if short { 4 } else { 8 };
        at += RELATION_HEAD + step * h.len().max(1);
    }
    out
}

/// The dimensions of a sketch (`name`) of a model stream's tree, from its
/// dimension nodes (`dims`, the nodes between the sketch and its next
/// item), in the dump's form, with the relations of its span `from..to`
/// its geometry keeps: (dimensions, constraints).
pub fn older_sketch(
    d: &[u8],
    dims: &[Node],
    from: usize,
    to: usize,
    s: &Sketch,
    name: &str,
) -> (Vec<Value>, Vec<Value>) {
    let lines = line_tag(d);
    let mut out: Vec<Value> = Vec::new();
    for node in dims.iter().filter(|n| n.is_dimension_name()) {
        let Some((value, kind, h, earlier)) = value_node(d, node) else {
            continue;
        };
        let Some((kind_name, mut detail)) = measured(s, value, kind, &h, lines, earlier) else {
            continue;
        };
        // An angle in radians, a length in the dump's centimetres.
        let (v, unit) = if kind_name == "SketchAngularDimension" {
            (value, "rad")
        } else {
            (value * CM, "cm")
        };
        detail["id"] = json!(format!("d{}", out.len()));
        detail["type"] = json!(kind_name);
        detail["isDriving"] = json!(true);
        detail["value"] = json!(v);
        detail["parameter"] = json!({"kind": "parameter",
            "name": format!("{}@{name}", node.name), "value": v, "unit": unit});
        out.push(detail);
    }
    (out, relations(d, from, to, s, lines))
}

/// The classes of the handles of a feature stream's dimensions and
/// relations, by their class tags ([`tags`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HandleTags {
    pub point: Option<u16>,
    pub line: Option<u16>,
    pub round: Option<u16>,
    /// The class of each dimension node's own object, by where the node
    /// starts, sorted ([`dimension_classes`]).
    pub classes: Vec<(usize, String)>,
}

/// What a handle names.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Class {
    Point,
    Line,
    Round,
}

impl HandleTags {
    fn class(&self, tag: u16) -> Option<Class> {
        if self.line == Some(tag) {
            Some(Class::Line)
        } else if self.round == Some(tag) {
            Some(Class::Round)
        } else if self.point == Some(tag) {
            Some(Class::Point)
        } else {
            None
        }
    }

    /// The class of the dimension whose node starts at `start`
    /// ([`dimension_classes`]).
    fn dimension_class(&self, start: usize) -> Option<&str> {
        self.classes
            .binary_search_by_key(&start, |(at, _)| *at)
            .ok()
            .map(|k| self.classes[k].1.as_str())
    }
}

/// The commonest of the counted tags.
fn commonest(counts: &[(u16, usize)]) -> Option<u16> {
    counts
        .iter()
        .max_by_key(|&&(t, n)| (n, std::cmp::Reverse(t)))
        .map(|&(t, _)| t)
}

fn count(counts: &mut Vec<(u16, usize)>, tag: u16) {
    match counts.iter_mut().find(|(t, _)| *t == tag) {
        Some((_, n)) => *n += 1,
        None => counts.push((tag, 1)),
    }
}

/// A feature stream's dimension node read ([`feature_value_node`]).
#[derive(Debug, Clone, PartialEq)]
struct ValueNode {
    /// Metres or radians.
    value: f64,
    kind: u32,
    /// 0 on the node that keeps the dimension's value.
    flag: u16,
    /// A driven (reference) dimension: it shows what the geometry
    /// measures and drives nothing.
    driven: bool,
    handles: Vec<Handle>,
    /// Per handle, the point of a circle or arc a distance measures: 1 its
    /// centre, 2 its nearest point, 3 its farthest; empty where the words
    /// after the handles are not laid out so.
    ends: Vec<u16>,
    /// Where the value is.
    at: usize,
}

/// A feature stream's dimension node: its value (metres or radians), kind
/// and handles, the flag telling the node that keeps the dimension's value
/// (0) from the others. After the value: a u32 kind, a u16 schema (2 or
/// 3), the u16 flag, 29 bytes after the value in a compound file's stream,
/// 31 in the record container's (2015 on); the handles 43 bytes after the
/// value in both, a u32 0 after each in newer saves *(the private corpus's
/// compound parts and NIST's public test models of 2018: the kinds 1 a
/// distance, 2 an angle, 3 a radius, 15 a diameter, 41 a diameter across an
/// axis, 47 an offset of the sketch's own curves, 16 an offset of curves
/// converted from the body's edges; mitcad#5443, mitcad#5462)*.
///
/// After the handles (and the last one's u32 0), a u16 per handle: 1 where
/// it measures to a circle's or arc's centre (and on points and lines), 2
/// to its nearest point, 3 to its farthest *(the private corpus: 2 on both
/// handles of 35 distances between two circles, 1 and 3 on five others, 2
/// or 3 on the circle of some 20 distances from a point or a line, all
/// others 1; NIST's FTC 6: a point's
/// distance 133.35 mm to a circle's nearest and 57.15 mm to another's
/// farthest point)*.
///
/// A driven dimension is told by its mark, the u16 1 two words after the
/// flag in a compound file's stream (where the kind is 29 bytes after the
/// value), 29 bytes after the value, before the kind, in the record
/// container's (mitcad#5462); every node whose schema word, the u16 after
/// the kind, is 3 keeps the mark, and such a node is driven too
/// (mitcad#5506). Nodes of schema 2 with the mark are driven as well
/// (mitcad#5535) *(the private corpus and NIST's models: a typed value is
/// kept as the double nearest to a short decimal, 38 mm as 0.038, a driven
/// one as the geometry measures it, 0.03800000000000002 where the points'
/// coordinates are sums. Of the lengths in the record container 92 % of
/// the 4,901 nodes without the mark keep a typed value, 7 % of the 99 of
/// schema 3 and 6 % of the 34 of schema 2 with the mark; in compound files
/// 97 % of 32,464 without it, 19 % of 781 of schema 3, and of the 6 of
/// schema 2 with it 4 keep measured values (0.5192160314845926 m). One of
/// those 34 repeats a dimension without the mark: two distances of 1 m
/// between the same two points on one horizontal line, which cannot both
/// drive. NIST's FTC 6 keeps its 3 in distance from a point to a line with
/// the mark and schema 3)*. None where the node is not laid out so.
fn feature_value_node(d: &[u8], node: &Node) -> Option<ValueNode> {
    let value = archive::dimension_value(d, node)?;
    let v = archive::value_offset(d, node)?;
    let (kind_at, kind, schema, flag) = [v + 29, v + 31].into_iter().find_map(|at| {
        let kind = u32_at(d, at)?;
        let schema = u16_at(d, at + 4)?;
        let flag = u16_at(d, at + 6)?;
        ((1..256).contains(&kind) && matches!(schema, 2 | 3) && flag <= 1)
            .then_some((at, kind, schema, flag))
    })?;
    let mark = if kind_at == v + 29 { v + 39 } else { v + 29 };
    let (handles, end) = handles_to(d, v + 43, 3);
    let ends = end_words(d, end, handles.len()).unwrap_or_default();
    Some(ValueNode {
        value,
        kind,
        flag,
        driven: schema == 3 || u16_at(d, mark) == Some(1),
        handles,
        ends,
        at: v,
    })
}

/// The u16 words after `n` handles that end at `at` (after the u32 0 a
/// newer save keeps after the last one): each 1, 2 or 3
/// ([`feature_value_node`]); None where they are not.
fn end_words(d: &[u8], at: usize, n: usize) -> Option<Vec<u16>> {
    let at = if u32_at(d, at)? == 0 { at + 4 } else { at };
    let words = (0..n)
        .map(|i| u16_at(d, at + 2 * i))
        .collect::<Option<Vec<u16>>>()?;
    words.iter().all(|w| (1..=3).contains(w)).then_some(words)
}

/// The class declared right before a dimension node's parameter (the
/// dimension's own object: `sgPntPntDist`, `sgLLDist`, `sgCircleDim`),
/// which a stream declares at its first dimension of the class: the
/// declaration, a u32 0, then the parameter's class tag or declaration
/// where the node starts.
fn declared_dimension(d: &[u8], node: &Node) -> Option<String> {
    let at = node.start.checked_sub(4)?;
    (u32_at(d, at)? == 0)
        .then(|| archive::declaration_before(d, at))
        .flatten()
}

/// The class tags of a feature stream's point, line and circle handles:
/// - lines: the commonest tag of the horizontal and vertical relations
///   ([`relation_at`]), which name lines only; else the handles of the
///   first distance between two lines (`sgLLDist`) or angle (`sgAnglDim`),
///   whose class is declared right before it ([`declared_dimension`]);
/// - circles and arcs: the commonest tag of the radii and diameters (kinds
///   3 and 15, one handle each); else the first `sgCircleDim`'s;
/// - points: the handles of the first distance between two points
///   (`sgPntPntDist`, `sgPntPntHorDist`, `sgPntPntVertDist`); else the
///   tag of the first distance between a point and a line
///   (`sgPntLineDist`) that is not the lines'; else the commonest tag of
///   the coincident relations of two handles of one tag that is neither.
///
/// A handle of another tag names something else (an ellipse, a spline, an
/// edge of the body) and is not read *(the private corpus's 250 first
/// compound parts: lines told in 225, points in 218, circles in all 143
/// that dimension one; mitcad#5443)*.
///
/// With them, the class of each dimension node's own object
/// ([`dimension_classes`], mitcad#5537).
pub fn tags(d: &[u8], nodes: &[Node]) -> HandleTags {
    let mut lines: Vec<(u16, usize)> = Vec::new();
    let mut coincident: Vec<(u16, usize)> = Vec::new();
    for at in 0..d.len() {
        match relation_at(d, at) {
            Some((4 | 5, h)) if h.len() == 1 => count(&mut lines, h[0].0),
            Some((9, h)) if h.len() == 2 && h[0].0 == h[1].0 => count(&mut coincident, h[0].0),
            _ => {}
        }
    }
    let mut rounds: Vec<(u16, usize)> = Vec::new();
    let (mut declared_lines, mut declared_points, mut declared_round) = (None, None, None);
    let mut point_line: Option<(u16, u16)> = None;
    for node in nodes.iter().filter(|n| n.is_dimension_name()) {
        let Some(ValueNode {
            kind, handles: h, ..
        }) = feature_value_node(d, node)
        else {
            continue;
        };
        if matches!(kind, 3 | 15)
            && let [(tag, _)] = h[..]
        {
            count(&mut rounds, tag);
        }
        let Some(class) = declared_dimension(d, node) else {
            continue;
        };
        match (class.as_str(), &h[..]) {
            ("sgLLDist" | "sgAnglDim", [(a, _), (b, _)]) if a == b => {
                declared_lines.get_or_insert(*a);
            }
            ("sgPntPntDist" | "sgPntPntHorDist" | "sgPntPntVertDist", [(a, _), (b, _)])
                if a == b =>
            {
                declared_points.get_or_insert(*a);
            }
            ("sgCircleDim", [(a, _)]) => {
                declared_round.get_or_insert(*a);
            }
            ("sgPntLineDist", [(a, _), (b, _)]) if a != b => {
                point_line.get_or_insert((*a, *b));
            }
            _ => {}
        }
    }
    let line = commonest(&lines).or(declared_lines);
    let round = commonest(&rounds).or(declared_round);
    let point = declared_points
        .or_else(|| {
            let (a, b) = point_line?;
            match line {
                Some(l) if l == a => Some(b),
                Some(l) if l == b => Some(a),
                _ => None,
            }
        })
        .or_else(|| {
            let others: Vec<(u16, usize)> = coincident
                .into_iter()
                .filter(|&(t, _)| Some(t) != line && Some(t) != round)
                .collect();
            commonest(&others)
        });
    HandleTags {
        point,
        line,
        round,
        classes: dimension_classes(d, nodes),
    }
}

/// The kinds of the nodes of a dimension class, where the class is known
/// *(the private corpus: every node of a declared class is of these
/// kinds; mitcad#5537)*; None for another class, whose nodes may be of
/// any kind.
fn class_kinds(class: &str) -> Option<&'static [u32]> {
    Some(match class {
        "sgPntPntDist" | "sgPntPntHorDist" | "sgPntPntVertDist" | "sgSplineLengthDim" => &[1],
        "sgPntLineDist" | "sgLLDist" => &[1, 41],
        "sgCircleDim" => &[3, 15],
        "sgAnglDim" => &[2],
        "sgSkOffsetDim" => &[47],
        "sgOffsetDim" => &[16],
        _ => return None,
    })
}

/// The declarations of dimension classes in a stream (`ff ff`, a u16
/// schema, a u16 length and a name `sg…Dim` or `sg…Dist`), where each
/// starts, in the stream's order.
fn dimension_declarations(d: &[u8]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut q = 0;
    while q + 6 < d.len() {
        if d[q] == 0xff && d[q + 1] == 0xff {
            let len = usize::from(u16_at(d, q + 4).unwrap_or(0));
            if let Some(name) = d.get(q + 6..q + 6 + len)
                && name.len() > 4
                && name.starts_with(b"sg")
                && (name.ends_with(b"Dim") || name.ends_with(b"Dist"))
                && name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                out.push((q, String::from_utf8_lossy(name).into_owned()));
                q += 6 + len;
                continue;
            }
        }
        q += 1;
    }
    out
}

/// The class of each dimension node's own object, by where the node
/// starts (mitcad#5537). A dimension node is the parameter of its
/// dimension's object, which starts right before it: its class (declared,
/// or a reference to a class declared earlier, [`archive`]'s module docs),
/// then a u32 0. The class tells a distance between two points from its
/// orientation: `sgPntPntDist` aligned, `sgPntPntHorDist` horizontal,
/// `sgPntPntVertDist` vertical; the others `sgLLDist`, `sgPntLineDist`,
/// `sgCircleDim`, `sgAnglDim` and more.
///
/// A class is declared once in a stream, at its first object; later ones
/// refer to it by its index, and the archive numbers classes and objects in
/// the order it writes them. The references are tied to the stream's
/// declarations of dimension classes so that the larger index takes the
/// later declaration, each reference one declared before its first node and
/// fitting its nodes' kinds ([`class_kinds`]); a reference whose class is
/// the same in every such tie takes it ([`settled`]), the others none
/// *(the private corpus: of the 31,424 value nodes of a distance by a
/// reference, 31,166 so tied; tied by the order alone, none of the 5,257
/// references settled so takes a class that does not fit its kinds)*. A
/// reference no declaration fits is left out of the tie.
pub fn dimension_classes(d: &[u8], nodes: &[Node]) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    // Per reference: its index, where its first node starts, its nodes'
    // kinds.
    let mut refs: Vec<(u32, usize, Vec<u32>)> = Vec::new();
    // Where each node of a reference starts, and the reference.
    let mut users: Vec<(usize, u32)> = Vec::new();
    for node in nodes.iter().filter(|n| n.is_dimension_name()) {
        let Some(at) = node.start.checked_sub(4) else {
            continue;
        };
        if u32_at(d, at) != Some(0) {
            continue;
        }
        if let Some(class) = archive::declaration_before(d, at) {
            out.push((node.start, class));
            continue;
        }
        let Some(index) = archive::reference_before(d, at).filter(|&r| r != 0x7fff) else {
            continue;
        };
        let kind = feature_value_node(d, node).map(|n| n.kind);
        match refs.iter_mut().find(|r| r.0 == index) {
            Some(r) => {
                if let Some(k) = kind
                    && !r.2.contains(&k)
                {
                    r.2.push(k);
                }
            }
            None => refs.push((index, node.start, kind.into_iter().collect())),
        }
        users.push((node.start, index));
    }
    let declared = dimension_declarations(d);
    let fits = |r: &(u32, usize, Vec<u32>), (at, class): &(usize, String)| {
        *at < r.1 && class_kinds(class).is_none_or(|ks| r.2.iter().all(|k| ks.contains(k)))
    };
    refs.retain(|r| declared.iter().any(|c| fits(r, c)));
    refs.sort_unstable_by_key(|r| r.0);
    let tie = settled(refs.len(), declared.len(), |i, j| {
        fits(&refs[i], &declared[j])
    });
    for (start, index) in users {
        if let Ok(k) = refs.binary_search_by_key(&index, |r| r.0)
            && let Some(j) = tie[k]
        {
            out.push((start, declared[j].1.clone()));
        }
    }
    out.sort_unstable_by_key(|c| c.0);
    out
}

/// Which declaration each of `m` references (in the order of their
/// indices) takes in every tie of them to `n` declarations (in the
/// stream's order) that keeps their order, each reference to one
/// declaration it `fits`; None where the ties differ or there is none.
fn settled(m: usize, n: usize, fits: impl Fn(usize, usize) -> bool) -> Vec<Option<usize>> {
    // ahead[i][j]: the first i references tie within the first j
    // declarations; behind[i][j]: the references from i on within the
    // declarations from j on.
    let mut ahead = vec![vec![false; n + 1]; m + 1];
    ahead[0].fill(true);
    for i in 0..m {
        for j in 0..n {
            ahead[i + 1][j + 1] = ahead[i + 1][j] || (ahead[i][j] && fits(i, j));
        }
    }
    let mut behind = vec![vec![false; n + 1]; m + 1];
    behind[m].fill(true);
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            behind[i][j] = behind[i][j + 1] || (fits(i, j) && behind[i + 1][j + 1]);
        }
    }
    (0..m)
        .map(|i| {
            let mut options = (0..n).filter(|&j| ahead[i][j] && fits(i, j) && behind[i + 1][j + 1]);
            match (options.next(), options.next()) {
                (Some(j), None) => Some(j),
                _ => None,
            }
        })
        .collect()
}

/// A feature stream's sketch entity a handle names, as the dump names it:
/// a point by its place among the sketch's points, a line or a circle or
/// arc by its record's place among the sketch's line or circle records
/// ([`Sketch::line_places`], [`Sketch::round_places`]; the sketch's helper
/// segment and the records not read take their places too).
#[derive(Debug, Clone, Copy)]
enum Entity {
    Point(usize),
    Line(usize),
    Round(usize),
}

fn entity(s: &Sketch, tags: &HandleTags, (tag, number): Handle) -> Option<Entity> {
    let n = usize::from(number);
    match tags.class(tag)? {
        Class::Point => (n < s.points.len()).then_some(Entity::Point(n)),
        Class::Line => s
            .line_places
            .get(n)
            .copied()
            .flatten()
            .filter(|&k| matches!(s.curves.get(k), Some(Curve::Line { .. })))
            .map(Entity::Line),
        Class::Round => s
            .round_places
            .get(n)
            .copied()
            .flatten()
            .filter(|&k| {
                matches!(
                    s.curves.get(k),
                    Some(Curve::Arc { .. } | Curve::Circle { .. })
                )
            })
            .map(Entity::Round),
    }
}

/// A circle's or arc's centre and radius.
fn centre_and_radius(s: &Sketch, k: usize) -> Option<(usize, f64)> {
    let (center, on) = match *s.curves.get(k)? {
        Curve::Arc { start, center, .. } => (center, start),
        Curve::Circle { center, seam } => (center, seam),
        _ => return None,
    };
    Some((center, distance(*s.points.get(center)?, *s.points.get(on)?)))
}

/// How near an angle has to be to the value the file keeps (radians).
const SAME_ANGLE: f64 = 1e-8;

/// A feature stream's dimension (`kind`, its handles' entities) where the
/// sketch's geometry measures its value: two points their distance
/// (aligned, else along the sketch's x or y axis), a point and a line the
/// point's distance from the line, two parallel lines their distance, a
/// circle or arc in a distance its centre, a radius (kind 3) or diameter
/// (kind 15) its circle's or arc's, an angle (kind 2) between two lines
/// one of the two angles their lines make, which the replay takes on the
/// side where it is the value (`angle_side`), a diameter across an axis
/// (kind 41, a revolution's profile) twice a line's or point's distance
/// from the axis line. `ends` tells, per entity, the point of a circle or
/// arc a distance measures ([`ValueNode::ends`]): one measured to its
/// nearest or farthest point gives a distance to its rim
/// ([`rim_distance`]), in no other kind.
///
/// A distance between two points takes the orientation its dimension's
/// `class` keeps ([`dimension_classes`], mitcad#5537), and comes in only
/// where the points measure the value in it; where the class is not known,
/// the orientation in which they measure it: aligned, else horizontal,
/// else vertical.
fn feature_measured(
    s: &Sketch,
    value: f64,
    kind: u32,
    entities: &[Entity],
    ends: &[u16],
    class: Option<&str>,
) -> Option<(&'static str, Value)> {
    let end = |i: usize| ends.get(i).copied().unwrap_or(1);
    if let [a, b] = entities
        && (rim(*a, end(0)) || rim(*b, end(1)))
    {
        return if kind == 1 {
            rim_distance(s, value, (*a, end(0)), (*b, end(1)))
        } else {
            None
        };
    }
    let point = |e: Entity| match e {
        Entity::Point(n) => Some(n),
        Entity::Round(k) => centre_and_radius(s, k).map(|(c, _)| c),
        Entity::Line(_) => None,
    };
    let at = |n: usize| s.points.get(n).copied();
    match (kind, entities) {
        (3 | 15, [Entity::Round(k)]) => {
            let (_, radius) = centre_and_radius(s, *k)?;
            let c = format!("c{k}");
            if kind == 15 && near(2.0 * radius, value) {
                Some(("SketchDiameterDimension", json!({"refs": {"entity": c}})))
            } else if kind == 3 && near(radius, value) {
                Some(("SketchRadialDimension", json!({"refs": {"entity": c}})))
            } else {
                None
            }
        }
        (1, [Entity::Line(i), Entity::Line(j)]) => {
            let (l, m) = (line_ends(s, *i)?, line_ends(s, *j)?);
            let (u, w) = (
                (l.1.x - l.0.x, l.1.y - l.0.y),
                (m.1.x - m.0.x, m.1.y - m.0.y),
            );
            let cross = u.0 * w.1 - u.1 * w.0;
            let parallel = cross.abs() <= 1e-12 * distance(l.0, l.1) * distance(m.0, m.1);
            (parallel && point_line_distance(m.0, l).is_some_and(|g| near(g, value))).then(|| {
                (
                    "SketchOffsetDimension",
                    json!({"refs": {"line": format!("c{i}"), "entityTwo": format!("c{j}")}}),
                )
            })
        }
        (1, [a, b]) if matches!(a, Entity::Line(_)) || matches!(b, Entity::Line(_)) => {
            let (p, k) = match (*a, *b) {
                (Entity::Line(k), other) | (other, Entity::Line(k)) => (point(other)?, k),
                _ => return None,
            };
            let g = point_line_distance(at(p)?, line_ends(s, k)?)?;
            near(g, value).then(|| {
                (
                    "SketchLinearDimension",
                    json!({"refs": {"entityOne": format!("p{p}"), "entityTwo": format!("c{k}")}}),
                )
            })
        }
        (1, [a, b]) => {
            let (i, j) = (point(*a)?, point(*b)?);
            let (p, q) = (at(i)?, at(j)?);
            let aligned = near(distance(p, q), value);
            let horizontal = near((p.x - q.x).abs(), value);
            let vertical = near((p.y - q.y).abs(), value);
            let orientation = match class {
                Some("sgPntPntDist") => aligned.then_some("AlignedDimensionOrientation")?,
                Some("sgPntPntHorDist") => {
                    horizontal.then_some("HorizontalDimensionOrientation")?
                }
                Some("sgPntPntVertDist") => vertical.then_some("VerticalDimensionOrientation")?,
                _ if aligned => "AlignedDimensionOrientation",
                _ if horizontal => "HorizontalDimensionOrientation",
                _ if vertical => "VerticalDimensionOrientation",
                _ => return None,
            };
            Some((
                "SketchLinearDimension",
                json!({"refs": {"entityOne": format!("p{i}"), "entityTwo": format!("p{j}")},
                       "props": {"orientation": orientation}}),
            ))
        }
        // Across an axis: twice a line's or a point's distance from the
        // axis line (the construction one of two lines, else the second).
        (41, [Entity::Line(i), Entity::Line(j)]) => {
            let (l, m) = (line_ends(s, *i)?, line_ends(s, *j)?);
            let (u, w) = (
                (l.1.x - l.0.x, l.1.y - l.0.y),
                (m.1.x - m.0.x, m.1.y - m.0.y),
            );
            let cross = u.0 * w.1 - u.1 * w.0;
            let parallel = cross.abs() <= 1e-12 * distance(l.0, l.1) * distance(m.0, m.1);
            let across = point_line_distance(m.0, l).is_some_and(|g| near(2.0 * g, value));
            let construction = |k: usize| s.construction.get(k).copied().unwrap_or(false);
            let (axis, other) = if construction(*i) && !construction(*j) {
                (*i, *j)
            } else {
                (*j, *i)
            };
            (parallel && across).then(|| {
                (
                    "SketchLinearDiameterDimension",
                    json!({"refs": {"line": format!("c{axis}"), "entityTwo": format!("c{other}")}}),
                )
            })
        }
        (41, [a, b]) => {
            let (p, k) = match (*a, *b) {
                (Entity::Line(k), other) | (other, Entity::Line(k)) => (point(other)?, k),
                _ => return None,
            };
            let g = point_line_distance(at(p)?, line_ends(s, k)?)?;
            near(2.0 * g, value).then(|| {
                (
                    "SketchLinearDiameterDimension",
                    json!({"refs": {"line": format!("c{k}"), "entityTwo": format!("p{p}")}}),
                )
            })
        }
        (2, [Entity::Line(i), Entity::Line(j)]) => {
            let (l, m) = (line_ends(s, *i)?, line_ends(s, *j)?);
            let (u, w) = (
                (l.1.x - l.0.x, l.1.y - l.0.y),
                (m.1.x - m.0.x, m.1.y - m.0.y),
            );
            let angle = (u.0 * w.1 - u.1 * w.0).abs().atan2(u.0 * w.0 + u.1 * w.1);
            let keeps = (angle - value).abs() <= SAME_ANGLE
                || (std::f64::consts::PI - angle - value).abs() <= SAME_ANGLE;
            keeps.then(|| {
                (
                    "SketchAngularDimension",
                    json!({"refs": {"lineOne": format!("c{i}"), "lineTwo": format!("c{j}")}}),
                )
            })
        }
        _ => None,
    }
}

/// Whether a distance's entity is a circle or arc measured to its nearest
/// (`end` 2) or farthest (3) point.
fn rim(e: Entity, end: u16) -> bool {
    matches!(e, Entity::Round(_)) && matches!(end, 2 | 3)
}

/// A distance to a circle's or arc's nearest or farthest point
/// (mitcad#5462) from a point, a line, another circle's or arc's centre or
/// its nearest or farthest point, where the sketch's geometry measures it:
/// the nearest point a point's or line's distance from the centre less the
/// radius (or the radius less it, from inside), the farthest that distance
/// plus the radius, and between two circles the centres' distance less or
/// plus each radius as their ends say (or, both nearest, one within the
/// other). It comes in as a distance to the circle's rim
/// (`SketchTangentDistanceDimension`), which the replay takes on the side
/// where the sketch has the value.
fn rim_distance(
    s: &Sketch,
    value: f64,
    (a, ea): (Entity, u16),
    (b, eb): (Entity, u16),
) -> Option<(&'static str, Value)> {
    let ((k, ek), (other, eo)) = match (a, b) {
        (Entity::Round(k), _) if rim(a, ea) => ((k, ea), (b, eb)),
        (_, Entity::Round(k)) if rim(b, eb) => ((k, eb), (a, ea)),
        _ => return None,
    };
    let (centre, r) = centre_and_radius(s, k)?;
    let c = *s.points.get(centre)?;
    let nearest = ek == 2;
    let sides = |g: f64| {
        if nearest {
            vec![g - r, r - g]
        } else {
            vec![g + r]
        }
    };
    let (gaps, entity) = match other {
        Entity::Round(j) if j == k => return None,
        Entity::Round(j) if rim(other, eo) => {
            let (cj, rj) = centre_and_radius(s, j)?;
            let g = distance(c, *s.points.get(cj)?);
            let gaps = match (ek, eo) {
                (2, 2) => vec![g - r - rj, (r - rj).abs() - g],
                (3, 3) => vec![g + r + rj],
                (2, _) => vec![g - r + rj],
                _ => vec![g + r - rj],
            };
            (gaps, format!("c{j}"))
        }
        Entity::Round(j) => {
            let (cj, _) = centre_and_radius(s, j)?;
            (sides(distance(c, *s.points.get(cj)?)), format!("p{cj}"))
        }
        Entity::Point(n) => (sides(distance(c, *s.points.get(n)?)), format!("p{n}")),
        Entity::Line(l) => (
            sides(point_line_distance(c, line_ends(s, l)?)?),
            format!("c{l}"),
        ),
    };
    gaps.iter().any(|&g| near(g, value)).then(|| {
        (
            "SketchTangentDistanceDimension",
            json!({"refs": {"circleOrArc": format!("c{k}"), "entityOne": entity}}),
        )
    })
}

/// Whether the curve `child` lies `gap` from the curve `parent` as the
/// replay pairs an offset's curves with their sources: two lines parallel
/// (their directions within 1e-7), the child's middle `gap` from the
/// parent's line; two arcs or two circles about one centre, their radii
/// `gap` apart (within 0.01 µm).
fn offset_of(s: &Sketch, parent: usize, child: usize, gap: f64) -> bool {
    match (s.curves.get(parent), s.curves.get(child)) {
        (Some(Curve::Line { .. }), Some(Curve::Line { .. })) => {
            let (Some((a, b)), Some((p, q))) = (line_ends(s, parent), line_ends(s, child)) else {
                return false;
            };
            let (lu, lw) = (distance(a, b), distance(p, q));
            if lu <= 0.0 || lw <= 0.0 {
                return false;
            }
            let u = ((b.x - a.x) / lu, (b.y - a.y) / lu);
            let w = ((q.x - p.x) / lw, (q.y - p.y) / lw);
            let m = ((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
            (u.0 * w.1 - u.1 * w.0).abs() <= 1e-7
                && near((u.0 * (m.1 - a.y) - u.1 * (m.0 - a.x)).abs(), gap)
        }
        (Some(Curve::Arc { .. }), Some(Curve::Arc { .. }))
        | (Some(Curve::Circle { .. }), Some(Curve::Circle { .. })) => {
            let (Some((cp, rp)), Some((cc, rc))) =
                (centre_and_radius(s, parent), centre_and_radius(s, child))
            else {
                return false;
            };
            matches!((s.points.get(cp), s.points.get(cc)),
                (Some(x), Some(y)) if distance(*x, *y) <= SAME)
                && near((rp - rc).abs(), gap)
        }
        _ => false,
    }
}

/// The middle of a line's ends.
fn line_middle(s: &Sketch, k: usize) -> Option<Point> {
    let (a, b) = line_ends(s, k)?;
    Some(Point {
        x: (a.x + b.x) / 2.0,
        y: (a.y + b.y) / 2.0,
    })
}

/// What tells an offset (its chains of sources and results) from another
/// of the sketch: its sources, sorted, then its results, sorted. One chain
/// offset by the same distance to both sides is the source of two offsets
/// (mitcad#6101).
pub(super) fn offset_key(chains: &[(Vec<usize>, Vec<usize>)]) -> Vec<usize> {
    let sorted = |list: Vec<usize>| {
        let mut list = list;
        list.sort_unstable();
        list
    };
    let sources = sorted(chains.iter().flat_map(|(a, _)| a.clone()).collect());
    let results = sorted(chains.iter().flat_map(|(_, b)| b.clone()).collect());
    [sources, results].concat()
}

/// Whether an offset's results (`children`) each lie `gap` from one of its
/// sources (`parents`), each source taking one, as the replay pairs them
/// (each result in turn the nearest source left at the distance): an
/// offset the replay holds to its sources by its distance. One whose
/// curves are not all lines, arcs and circles, whose results are more or
/// fewer than its sources (round corners added, curves that vanished) or
/// that shares a curve between its sides is not.
pub(super) fn offset_pairs(s: &Sketch, parents: &[usize], children: &[usize], gap: f64) -> bool {
    if parents.is_empty()
        || parents.len() != children.len()
        || gap <= SAME
        || parents.iter().any(|p| children.contains(p))
    {
        return false;
    }
    let mut taken = vec![false; parents.len()];
    children.iter().all(|&c| {
        let mut best: Option<(f64, usize)> = None;
        for (i, &p) in parents.iter().enumerate() {
            if taken[i] || !offset_of(s, p, c, gap) {
                continue;
            }
            let apart = match (line_middle(s, p), line_middle(s, c)) {
                (Some(x), Some(y)) => distance(x, y),
                _ => 0.0,
            };
            if best.is_none_or(|(d, _)| apart < d) {
                best = Some((apart, i));
            }
        }
        match best {
            Some((_, i)) => {
                taken[i] = true;
                true
            }
            None => false,
        }
    })
}

/// The curves of an offset of the sketch's own curves (kind 47) whose
/// distance is `value` *(mitcad#5462)*: its loop's data keeps its signed
/// distance (`45 02` and the double, metres, the side its sign), then the
/// chain of its sources (`moSketchChain_c`: a u16 count and the segment
/// ids, [`super::contours`]), and in some files right after it the chain
/// of its results *(the private corpus and NIST's models: 132 of the
/// stored distances of kind-47 offsets are followed by a chain within 500
/// bytes, 51 by two, the sources first; the others keep other data, not
/// read; mitcad#5506: of the 162 kind-47 value nodes of the corpus and
/// NIST's models, 131 keep no chain after any copy of their distance: in
/// a compound file the loop data ends in a count and the offset's loop as
/// an XT wire body in a compressed block, its edges marked by an `EDGE_ID_`
/// attribute of small numbers, no segment ids; in the record container
/// the count is followed by 6-byte references (a class tag, a u16 and a
/// u16 segment id) whose curves were checked on one part to lie at the
/// distance from none of the sketch's curves. Chains further on belong to
/// other objects: a mirror copy of the source chain, a slot with its ends
/// capped, another feature's single circles)*. The first such distance in
/// the sketch's span `from..to` whose
/// two chains name the sketch's curves and pair at the distance
/// ([`offset_pairs`]), and that an offset already given (`given`) does not
/// take: (sources, results).
fn offset_chains(
    d: &[u8],
    from: usize,
    to: usize,
    s: &Sketch,
    value: f64,
    given: &[Vec<usize>],
) -> Option<(Vec<usize>, Vec<usize>)> {
    let to = to.min(d.len());
    let curve = |id: u32| s.segment_ids.iter().position(|ids| ids.contains(&id));
    let curves = |ids: &[u32]| -> Option<Vec<usize>> { ids.iter().map(|&id| curve(id)).collect() };
    for sign in [1.0, -1.0] {
        let mut key = vec![0x45, 0x02];
        key.extend_from_slice(&(sign * value).to_le_bytes());
        let mut at = from;
        while let Some(hit) = archive::find(&d[..to], &key, at) {
            at = hit + 1;
            let start = hit + key.len();
            let Some((first, end)) = (start..(start + OFFSET_CHAIN_REACH).min(to))
                .find_map(|p| super::contours::contour_at(d, p))
            else {
                continue;
            };
            let Some((second, _)) = (end..(end + OFFSET_CHAIN_GAP).min(to))
                .find_map(|p| super::contours::contour_at(d, p))
            else {
                continue;
            };
            let (Some(parents), Some(children)) = (curves(&first), curves(&second)) else {
                continue;
            };
            let chains = (parents, children);
            if !given.contains(&offset_key(std::slice::from_ref(&chains)))
                && offset_pairs(s, &chains.0, &chains.1, value)
            {
                return Some(chains);
            }
        }
    }
    None
}

/// How far after an offset's distance its sources' chain may start.
const OFFSET_CHAIN_REACH: usize = 500;
/// How far after its sources' chain its results' may start.
const OFFSET_CHAIN_GAP: usize = 120;

/// The curves of an offset of curves converted from the body's edges (kind
/// 16) *(mitcad#5462)*: the relations of type 16 after its node (from `at`
/// to `to`, the next node), each a source and its result (two lines, or
/// two circles or arcs) *(NIST's CTC 4: eight pairs of lines 55 mm apart
/// after its offset's node; the private corpus: 115 such relations, many
/// of offsets of 0 mm, which are left out)*, where they pair at the
/// distance `value` ([`offset_pairs`]): (sources, results). A relation on
/// a curve the sketch does not hold leaves the offset out.
fn offset_relations(
    d: &[u8],
    at: usize,
    to: usize,
    s: &Sketch,
    tags: &HandleTags,
    value: f64,
) -> Option<(Vec<usize>, Vec<usize>)> {
    let to = to.min(d.len());
    let (mut parents, mut children) = (Vec::new(), Vec::new());
    let mut p = at;
    while p + 16 <= to {
        let Some((_, h)) = relation_of(d, p, |kind| kind == 16) else {
            p += 1;
            continue;
        };
        match h[..] {
            [a, b] => match (entity(s, tags, a), entity(s, tags, b)) {
                (Some(Entity::Line(i)), Some(Entity::Line(j)))
                | (Some(Entity::Round(i)), Some(Entity::Round(j))) => {
                    parents.push(i);
                    children.push(j);
                }
                (Some(Entity::Point(_)), Some(Entity::Point(_))) => {}
                _ => return None,
            },
            _ => return None,
        }
        p += RELATION_HEAD + 8 * h.len().max(1);
    }
    offset_pairs(s, &parents, &children, value).then_some((parents, children))
}

/// The relations of the sketch's span `d[from..to]` in a feature stream
/// its geometry keeps, their handles told by `tags`: a horizontal (type 4)
/// or vertical (5) line, two points coincident (9), a point coincident
/// with a line other than at its ends (9) *(the private corpus's 250 first
/// compound parts: all 1,088 of type 4 on a line read are horizontal, all
/// 1,674 of type 5 vertical, all 1,270 of type 9 on two points read at one
/// place; mitcad#5443)*.
fn feature_relations(
    d: &[u8],
    from: usize,
    to: usize,
    s: &Sketch,
    tags: &HandleTags,
) -> Vec<Value> {
    let to = to.min(d.len());
    let mut out: Vec<Value> = Vec::new();
    let mut at = from;
    while at + 16 <= to {
        let Some((kind, h)) = relation_at(d, at) else {
            at += 1;
            continue;
        };
        let entities: Option<Vec<Entity>> = h.iter().map(|&x| entity(s, tags, x)).collect();
        let constraint = match (kind, entities.as_deref()) {
            (4 | 5, Some([Entity::Line(k)])) => line_ends(s, *k).and_then(|(a, b)| {
                let (keeps, name) = if kind == 4 {
                    (near(a.y, b.y), "HorizontalConstraint")
                } else {
                    (near(a.x, b.x), "VerticalConstraint")
                };
                keeps.then(|| json!({"type": name, "refs": {"line": format!("c{k}")}}))
            }),
            (9, Some([Entity::Point(a), Entity::Point(b)])) if a != b => {
                match (s.points.get(*a), s.points.get(*b)) {
                    (Some(p), Some(q)) if distance(*p, *q) <= SAME => Some(json!({
                        "type": "CoincidentConstraint",
                        "refs": {"point": format!("p{a}"), "entity": format!("p{b}")}})),
                    _ => None,
                }
            }
            (
                9,
                Some([Entity::Point(p), Entity::Line(k)] | [Entity::Line(k), Entity::Point(p)]),
            ) => {
                let ends = match s.curves.get(*k) {
                    Some(Curve::Line { start, end }) => [*start, *end],
                    _ => [usize::MAX; 2],
                };
                (!ends.contains(p)
                    && s.points
                        .get(*p)
                        .zip(line_ends(s, *k))
                        .and_then(|(q, l)| point_line_distance(*q, l))
                        .is_some_and(|g| g <= SAME))
                .then(|| {
                    json!({"type": "CoincidentConstraint",
                        "refs": {"point": format!("p{p}"), "entity": format!("c{k}")}})
                })
            }
            _ => None,
        };
        if let Some(mut c) = constraint
            && !out
                .iter()
                .any(|o| o["type"] == c["type"] && o["refs"] == c["refs"])
        {
            c["id"] = json!(format!("k{}", out.len()));
            out.push(c);
        }
        at += RELATION_HEAD + 8 * h.len().max(1);
    }
    out
}

/// The dimensions of a sketch (`name`) of a feature stream
/// (`Contents/Config-<id>-ResolvedFeatures`, versions 5000 on and the
/// record container), from its dimension nodes (`dims`, the nodes between
/// the sketch and its next item) that keep their value ([`feature_value_node`]),
/// each given where the sketch's geometry measures its value
/// ([`feature_measured`]), in the dump's form, with the relations of its
/// span `from..to` its geometry keeps ([`feature_relations`]): (dimensions,
/// constraints). `tags` tells the stream's handles ([`tags`]). A
/// dimension the file keeps twice is given once (mitcad#5443).
pub fn feature_sketch(
    d: &[u8],
    tags: &HandleTags,
    dims: &[Node],
    from: usize,
    to: usize,
    s: &Sketch,
    name: &str,
) -> (Vec<Value>, Vec<Value>) {
    let mut out: Vec<Value> = Vec::new();
    let mut offsets: Vec<Value> = Vec::new();
    // The curves of the offsets given ([`offset_key`]).
    let mut given: Vec<Vec<usize>> = Vec::new();
    for (i, node) in dims.iter().enumerate() {
        if !node.is_dimension_name() {
            continue;
        }
        let Some(n) = feature_value_node(d, node) else {
            continue;
        };
        if n.flag != 0 {
            continue;
        }
        let parameter = |v: f64, unit: &str| {
            json!({"kind": "parameter",
                "name": format!("{}@{name}", node.name), "value": v, "unit": unit})
        };
        // An offset (mitcad#5462): its curves held at the distance, which
        // its dimension drives. A driven one is left out.
        if matches!(n.kind, 16 | 47) {
            let next = dims[i + 1..]
                .iter()
                .map(|x| x.start)
                .find(|&x| x > node.start)
                .unwrap_or(to);
            let curves = if n.driven {
                None
            } else if n.kind == 47 {
                // Where no chains name its curves, the points its loop data
                // stores do (mitcad#5509); an offset of several chains
                // gives one relation per chain, all held by its dimension
                // (mitcad#5533).
                offset_chains(d, from, to, s, n.value, &given)
                    .map(|c| vec![c])
                    .or_else(|| {
                        super::offset_loop::named(d, from, to, s, n.value, &given, offset_pairs)
                    })
            } else {
                offset_relations(d, n.at, next, s, tags, n.value).map(|c| vec![c])
            };
            let Some(chains) = curves.filter(|c| !c.is_empty()) else {
                continue;
            };
            let key = offset_key(&chains);
            if given.contains(&key) {
                continue;
            }
            given.push(key);
            let id = format!("d{}", out.len());
            let v = n.value * CM;
            let names = |ks: &[usize]| ks.iter().map(|k| format!("c{k}")).collect::<Vec<_>>();
            for (parents, children) in &chains {
                offsets.push(json!({"type": "OffsetConstraint",
                    "props": {"parentCurves": names(parents), "childCurves": names(children),
                              "distance": v, "dimension": id}}));
            }
            out.push(json!({"id": id, "type": "SketchOffsetCurvesDimension",
                "isDriving": true, "value": v, "parameter": parameter(v, "cm")}));
            continue;
        }
        let Some(entities) = n
            .handles
            .iter()
            .map(|&x| entity(s, tags, x))
            .collect::<Option<Vec<Entity>>>()
        else {
            continue;
        };
        let class = tags.dimension_class(node.start);
        let Some((kind_name, mut detail)) =
            feature_measured(s, n.value, n.kind, &entities, &n.ends, class)
        else {
            continue;
        };
        let (v, unit) = if n.kind == 2 {
            (n.value, "rad")
        } else {
            (n.value * CM, "cm")
        };
        // The same measure twice: one drives, the other is a driven copy of
        // it (mitcad#5535: two distances of 1 m between the same two
        // points, the driven one first in the stream). The driving one is
        // kept. A horizontal and a vertical distance between the same
        // points are two measures; both come in (mitcad#5537).
        if let Some(o) = out.iter_mut().find(|o| {
            o["type"] == kind_name && o["refs"] == detail["refs"] && o["props"] == detail["props"]
        }) {
            if !n.driven && o["isDriving"] == false {
                o["isDriving"] = json!(true);
                o["value"] = json!(v);
                o["parameter"] = parameter(v, unit);
            }
            continue;
        }
        detail["id"] = json!(format!("d{}", out.len()));
        detail["type"] = json!(kind_name);
        // A driven dimension comes in as a reference, never as one that
        // drives (mitcad#5462).
        detail["isDriving"] = json!(!n.driven);
        detail["value"] = json!(v);
        detail["parameter"] = parameter(v, unit);
        out.push(detail);
    }
    let mut constraints = feature_relations(d, from, to, s, tags);
    for mut c in offsets {
        c["id"] = json!(format!("k{}", constraints.len()));
        constraints.push(c);
    }
    (out, constraints)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The square of the reported part of 2006 (corners 0, (50, 50),
    /// (0, 50), (50, 0) mm and the projected origin), its four sides.
    fn square() -> Sketch {
        let p = |x: f64, y: f64| Point { x, y };
        Sketch {
            points: vec![
                p(0.0, 0.0),
                p(0.05, 0.05),
                p(0.0, 0.05),
                p(0.05, 0.0),
                p(0.0, 0.0),
            ],
            curves: vec![
                Curve::Line { start: 0, end: 3 },
                Curve::Line { start: 0, end: 2 },
                Curve::Line { start: 2, end: 1 },
                Curve::Line { start: 3, end: 1 },
            ],
            line_ids: vec![Some(1), Some(2), Some(3), Some(4)],
            construction: vec![false; 4],
            ..Sketch::default()
        }
    }

    /// A model stream with a dimension node `D<n>` of `value` (m), kind
    /// and flag, its handles after it; and the node.
    fn dimension(value: f64, kind: u32, flag: u16, handles: &[Handle]) -> (Vec<u8>, Node) {
        let mut d = vec![0xff, 0xff, 0x01, 0x00, 0x08, 0x00];
        d.extend_from_slice(b"moPart_c");
        d.extend_from_slice(&[0; 10]);
        let start = d.len();
        d.extend_from_slice(&[0x41, 0x80, 0xff, 0xfe, 0xff, 0x02, b'D', 0, b'1', 0]);
        let end = d.len();
        d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
        d.extend_from_slice(&[0; 10]);
        d.extend_from_slice(&value.to_le_bytes());
        d.extend_from_slice(&[0, 0, 0, 0x11]);
        d.extend_from_slice(&[0; 11]);
        d.extend_from_slice(&kind.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&flag.to_le_bytes());
        d.extend_from_slice(&[0; 6]);
        for (tag, n) in handles {
            d.extend_from_slice(&tag.to_le_bytes());
            d.extend_from_slice(&n.to_le_bytes());
            d.extend_from_slice(&[0xff; 4]);
        }
        d.extend_from_slice(&[0; 16]);
        let node = Node {
            name: "D1".to_owned(),
            class: Some("moLengthParameter_c".to_owned()),
            reference: None,
            start,
            end,
            code: 0,
            id: u32::MAX,
        };
        (d, node)
    }

    /// The top side's length between its corner points (the value node, flag
    /// 0): an aligned distance; the node of flag 1 is no dimension; a
    /// value the points do not measure is left out.
    #[test]
    fn a_distance_between_two_points() {
        let s = square();
        let (d, node) = dimension(0.05, 1, 0, &[(0x8070, 2), (0x8070, 1)]);
        let (dims, _) = older_sketch(&d, std::slice::from_ref(&node), 0, 0, &s, "S1");
        assert_eq!(dims.len(), 1);
        assert_eq!(dims[0]["type"], "SketchLinearDimension");
        assert_eq!(dims[0]["refs"]["entityOne"], "p2");
        assert_eq!(dims[0]["refs"]["entityTwo"], "p1");
        assert_eq!(
            dims[0]["props"]["orientation"],
            "AlignedDimensionOrientation"
        );
        assert_eq!(dims[0]["isDriving"], true);
        assert!((dims[0]["value"].as_f64().expect("a value") - 5.0).abs() < 1e-12);
        assert_eq!(dims[0]["parameter"]["name"], "D1@S1");
        let (d, node) = dimension(0.0543, 1, 1, &[(0x8070, 2), (0x8070, 1)]);
        assert!(older_sketch(&d, &[node], 0, 0, &s, "S1").0.is_empty());
        let (d, node) = dimension(0.06, 1, 0, &[(0x8070, 2), (0x8070, 1)]);
        assert!(older_sketch(&d, &[node], 0, 0, &s, "S1").0.is_empty());
        // Along the x axis between the diagonal's ends.
        let (d, node) = dimension(0.05, 1, 0, &[(0x8070, 0), (0x8070, 1)]);
        let dims = older_sketch(&d, &[node], 0, 0, &s, "S1").0;
        assert_eq!(
            dims[0]["props"]["orientation"],
            "HorizontalDimensionOrientation"
        );
        // Two parallel sides (lines 1 and 3), their handles of the
        // stream's line tag; without it the same numbers are points (1 and
        // 3, 50 mm apart too).
        let lines = Some(0x807b);
        let h = [(0x807b, 1), (0x807b, 3)];
        let (kind, refs) = measured(&s, 0.05, 1, &h, lines, false).expect("two lines");
        assert_eq!(kind, "SketchOffsetDimension");
        assert_eq!(refs["refs"]["line"], "c0");
        assert_eq!(refs["refs"]["entityTwo"], "c2");
        let (_, refs) = measured(&s, 0.05, 1, &h, None, false).expect("two points");
        assert_eq!(refs["refs"]["entityOne"], "p1");
        // A point and a line: the corner (50, 50) from the left side.
        let h = [(0x8070, 1), (0x807b, 2)];
        let (kind, refs) = measured(&s, 0.05, 1, &h, lines, false).expect("a point and a line");
        assert_eq!(kind, "SketchLinearDimension");
        assert_eq!(refs["refs"]["entityOne"], "p1");
        assert_eq!(refs["refs"]["entityTwo"], "c1");
        assert!(measured(&s, 0.04, 1, &h, lines, false).is_none());
    }

    /// A circle's diameter (its kind 15, the circle's number among the
    /// circles and arcs).
    #[test]
    fn a_circle_s_diameter() {
        let p = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![p(0.025, 0.025), p(0.035, 0.025)],
            curves: vec![Curve::Circle { center: 0, seam: 1 }],
            line_ids: vec![None],
            construction: vec![false],
            ..Sketch::default()
        };
        let (d, node) = dimension(0.02, 15, 0, &[(0x80ec, 0)]);
        let dims = older_sketch(&d, &[node], 0, 0, &s, "S2").0;
        assert_eq!(dims.len(), 1);
        assert_eq!(dims[0]["type"], "SketchDiameterDimension");
        assert_eq!(dims[0]["refs"]["entity"], "c0");
        let (d, node) = dimension(0.01, 15, 0, &[(0x80ec, 0)]);
        let dims = older_sketch(&d, &[node], 0, 0, &s, "S2").0;
        assert_eq!(dims[0]["type"], "SketchRadialDimension");
    }

    /// The square's relations: its sides horizontal and vertical (types 4
    /// and 5 on lines 1 to 4), its corner at the projected origin (type 9);
    /// a horizontal relation on a vertical side is not the geometry's.
    #[test]
    fn the_square_s_relations() {
        let s = square();
        let mut d = Vec::new();
        let record = |d: &mut Vec<u8>, kind: u32, h: &[Handle]| {
            d.extend_from_slice(&kind.to_le_bytes());
            d.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 0, 0xfe, 0xff, 0, 0]);
            for (tag, n) in h {
                d.extend_from_slice(&tag.to_le_bytes());
                d.extend_from_slice(&n.to_le_bytes());
                d.extend_from_slice(&[0xff; 4]);
            }
            d.extend_from_slice(&[0; 8]);
            d.extend_from_slice(&[0xff; 4]);
            d.extend_from_slice(&[0; 8]);
        };
        record(&mut d, 5, &[(0x807b, 2)]);
        record(&mut d, 4, &[(0x807b, 1)]);
        record(&mut d, 5, &[(0x807b, 4)]);
        record(&mut d, 4, &[(0x807b, 3)]);
        record(&mut d, 9, &[(0x8070, 4), (0x8070, 0)]);
        record(&mut d, 4, &[(0x807b, 2)]);
        assert_eq!(line_tag(&d), Some(0x807b));
        let found = relations(&d, 0, d.len(), &s, line_tag(&d));
        let kinds: Vec<(&str, &str)> = found
            .iter()
            .map(|c| {
                let refs = &c["refs"];
                (
                    c["type"].as_str().unwrap_or_default(),
                    refs["line"]
                        .as_str()
                        .or_else(|| refs["point"].as_str())
                        .unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            kinds,
            [
                ("VerticalConstraint", "c1"),
                ("HorizontalConstraint", "c0"),
                ("VerticalConstraint", "c3"),
                ("HorizontalConstraint", "c2"),
                ("CoincidentConstraint", "p4"),
            ]
        );
        assert_eq!(found[4]["refs"]["entity"], "p0");
        assert_eq!(found[0]["id"], "k0");
    }

    /// The trapezoid of the corpus's part of `_MO_VERSION_1950`
    /// (mitcad#5458), moved to the sketch's origin: its right side c0 at
    /// 70 degrees, its 60 mm top c1, its left side c2 at 45 degrees and its
    /// bottom c3, 100 mm below the top.
    fn trapezoid() -> Sketch {
        let p = |x: f64, y: f64| Point { x, y };
        let run = 0.1 / 70f64.to_radians().tan();
        let right = 0.15;
        Sketch {
            points: vec![
                p(right, 0.0),
                p(right + run, 0.1),
                p(right + run - 0.06, 0.1),
                p(right + run - 0.16, 0.0),
            ],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: 1, end: 2 },
                Curve::Line { start: 2, end: 3 },
                Curve::Line { start: 3, end: 0 },
            ],
            line_ids: vec![Some(1), Some(2), Some(3), Some(4)],
            construction: vec![false; 4],
            ..Sketch::default()
        }
    }

    /// A model stream with a dimension node laid out as parts saved before
    /// 2006 lay it out (mitcad#5458): its value 18 bytes after the name,
    /// three zero bytes, the running number, the kind, the u16 2, the flag,
    /// 4 bytes, then its handles of 4 bytes each.
    fn earlier_dimension(value: f64, kind: u32, flag: u16, handles: &[Handle]) -> (Vec<u8>, Node) {
        let mut d = vec![0xff, 0xff, 0x01, 0x00, 0x08, 0x00];
        d.extend_from_slice(b"moPart_c");
        d.extend_from_slice(&[0; 10]);
        let start = d.len();
        d.extend_from_slice(&[0x48, 0x80, 0xff, 0xfe, 0xff, 0x02, b'D', 0, b'2', 0]);
        let end = d.len();
        d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
        d.extend_from_slice(&[0; 6]);
        d.extend_from_slice(&value.to_le_bytes());
        d.extend_from_slice(&[0, 0, 0, 0x40, 0, 0, 0]);
        d.extend_from_slice(&kind.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&flag.to_le_bytes());
        d.extend_from_slice(&[0; 4]);
        for (tag, n) in handles {
            d.extend_from_slice(&tag.to_le_bytes());
            d.extend_from_slice(&n.to_le_bytes());
        }
        d.extend_from_slice(&[1, 0, 1, 0, 3, 0, 0, 0]);
        d.extend_from_slice(&[0; 16]);
        let node = Node {
            name: "D2".to_owned(),
            class: Some("moAngleParameter_c".to_owned()),
            reference: None,
            start,
            end,
            code: 0,
            id: u32::MAX,
        };
        (d, node)
    }

    /// The trapezoid's angles as the part of `_MO_VERSION_1950` keeps them
    /// (kind 2, its lines numbered from 0): 45 degrees between its left
    /// side and its bottom (lines 2 and 3, whose directions make 135
    /// degrees), 110 degrees between its bottom and its right side (lines
    /// 3 and 0); a driving angle in radians each. The node of flag 1 and an
    /// angle the lines do not make are left out.
    #[test]
    fn the_angles_of_a_part_saved_before_2006() {
        let s = trapezoid();
        let quarter = std::f64::consts::FRAC_PI_4;
        let (d, node) = earlier_dimension(quarter, 2, 0, &[(0x8071, 2), (0x8071, 3)]);
        assert!(archive::earlier_model_node(&d, &node));
        let dims = older_sketch(&d, std::slice::from_ref(&node), 0, 0, &s, "Sketch3").0;
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchAngularDimension");
        assert_eq!(dims[0]["refs"]["lineOne"], "c2");
        assert_eq!(dims[0]["refs"]["lineTwo"], "c3");
        assert_eq!(dims[0]["isDriving"], true);
        assert_eq!(dims[0]["value"], quarter);
        assert_eq!(dims[0]["parameter"]["name"], "D2@Sketch3");
        assert_eq!(dims[0]["parameter"]["unit"], "rad");
        let obtuse = 110f64.to_radians();
        let (d, node) = earlier_dimension(obtuse, 2, 0, &[(0x8071, 3), (0x8071, 0)]);
        let dims = older_sketch(&d, &[node], 0, 0, &s, "Sketch3").0;
        assert_eq!(dims[0]["refs"]["lineOne"], "c3");
        assert_eq!(dims[0]["refs"]["lineTwo"], "c0");
        let (d, node) = earlier_dimension(0.8266, 2, 1, &[(0x8071, 2), (0x8071, 3)]);
        assert!(older_sketch(&d, &[node], 0, 0, &s, "Sketch3").0.is_empty());
        let (d, node) = earlier_dimension(50f64.to_radians(), 2, 0, &[(0x8071, 2), (0x8071, 3)]);
        assert!(older_sketch(&d, &[node], 0, 0, &s, "Sketch3").0.is_empty());
        // Its lengths in the same layout: the 100 mm between the top and
        // the bottom (lines 1 and 3), the 60 mm top between points 1 and 2.
        let lines = Some(0x8071);
        let h = [(0x8071, 1), (0x8071, 3)];
        let (kind, refs) = measured(&s, 0.1, 1, &h, lines, true).expect("two lines");
        assert_eq!(kind, "SketchOffsetDimension");
        assert_eq!(
            (&refs["refs"]["line"], &refs["refs"]["entityTwo"]),
            (&json!("c1"), &json!("c3"))
        );
        let (d, node) = earlier_dimension(0.06, 1, 0, &[(0x8066, 1), (0x8066, 2)]);
        let dims = older_sketch(&d, &[node], 0, 0, &s, "Sketch3").0;
        assert_eq!(dims[0]["type"], "SketchLinearDimension");
        assert!((dims[0]["value"].as_f64().expect("a value") - 6.0).abs() < 1e-12);
        assert_eq!(dims[0]["parameter"]["unit"], "cm");
    }

    /// An angle in the 2006 layout (its handles followed by `ff ff ff ff`,
    /// its lines numbered from 1), and the short relations of parts saved
    /// before 2006: a horizontal relation on line 1 (from 0) is the top's.
    #[test]
    fn an_angle_in_the_2006_layout_and_the_earlier_relations() {
        let s = trapezoid();
        let (d, node) = dimension(
            std::f64::consts::FRAC_PI_4,
            2,
            0,
            &[(0x807b, 3), (0x807b, 4)],
        );
        assert!(!archive::earlier_model_node(&d, &node));
        let dims = older_sketch(&d, &[node], 0, 0, &s, "S1").0;
        assert_eq!(dims[0]["type"], "SketchAngularDimension");
        assert_eq!(dims[0]["refs"]["lineOne"], "c2");
        assert_eq!(dims[0]["refs"]["lineTwo"], "c3");
        let mut d = Vec::new();
        for (kind, h) in [
            (4u32, (0x8071u16, 1u16)),
            (4, (0x8071, 3)),
            (5, (0x8071, 0)),
        ] {
            d.extend_from_slice(&kind.to_le_bytes());
            d.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 0, 0xfe, 0xff, 0, 0]);
            d.extend_from_slice(&h.0.to_le_bytes());
            d.extend_from_slice(&h.1.to_le_bytes());
            d.extend_from_slice(&[0; 8]);
            d.extend_from_slice(&[0xff; 4]);
            d.extend_from_slice(&[0; 8]);
        }
        assert_eq!(line_tag(&d), Some(0x8071));
        let found = relations(&d, 0, d.len(), &s, line_tag(&d));
        let lines: Vec<(&Value, &Value)> = found
            .iter()
            .map(|c| (&c["type"], &c["refs"]["line"]))
            .collect();
        // The right side is not vertical: no relation of it.
        assert_eq!(
            lines,
            [
                (&json!("HorizontalConstraint"), &json!("c1")),
                (&json!("HorizontalConstraint"), &json!("c3")),
            ]
        );
    }

    const POINT: u16 = 0x8421;
    const LINE: u16 = 0x842a;
    const ROUND: u16 = 0x8701;

    fn feature_tags() -> HandleTags {
        HandleTags {
            point: Some(POINT),
            line: Some(LINE),
            round: Some(ROUND),
            classes: Vec::new(),
        }
    }

    /// A feature stream's sketch (mitcad#5443): the square of 50 mm (its
    /// corners 0, (50, 50), (0, 50), (50, 0)), a diagonal from 0 to
    /// (50, 50), a circle of 20 mm about (25, 25) and a point on the
    /// bottom side at (20, 0). Its line records: the helper segment, the
    /// bottom, the left side, a line projected from a model edge (not
    /// read), the top, the right side, the diagonal; its circle records: a
    /// circle projected from a model edge (not read), then the circle.
    fn feature_square() -> Sketch {
        let p = |x: f64, y: f64| Point { x, y };
        Sketch {
            points: vec![
                p(0.0, 0.0),
                p(0.05, 0.05),
                p(0.0, 0.05),
                p(0.05, 0.0),
                p(0.025, 0.025),
                p(0.035, 0.025),
                p(0.02, 0.0),
                p(0.0, 0.0),
            ],
            curves: vec![
                Curve::Line { start: 0, end: 3 },
                Curve::Line { start: 0, end: 2 },
                Curve::Line { start: 2, end: 1 },
                Curve::Line { start: 3, end: 1 },
                Curve::Line { start: 0, end: 1 },
                Curve::Circle { center: 4, seam: 5 },
            ],
            line_ids: vec![Some(1), Some(2), Some(3), Some(4), Some(5), None],
            construction: vec![false; 6],
            line_places: vec![None, Some(0), Some(1), None, Some(2), Some(3), Some(4)],
            round_places: vec![None, Some(5)],
            ..Sketch::default()
        }
    }

    /// A feature stream with a dimension node `D<n>` of `value` (m), kind
    /// and flag, its handles after it (each with the u32 0 of newer saves
    /// after it); its kind 2 bytes further on in the record container's
    /// streams (`container`); its dimension's class declared before it
    /// (`declared`); and the node.
    fn feature_dimension(
        value: f64,
        kind: u32,
        flag: u16,
        handles: &[Handle],
        container: bool,
        declared: Option<&str>,
    ) -> (Vec<u8>, Node) {
        let mut d = vec![0u8; 8];
        if let Some(class) = declared {
            d.extend_from_slice(&[0xff, 0xff, 0x01, 0x00, class.len() as u8, 0x00]);
            d.extend_from_slice(class.as_bytes());
        } else {
            d.extend_from_slice(&[0xcb, 0x81]);
        }
        d.extend_from_slice(&[0; 4]);
        let start = d.len();
        d.extend_from_slice(&[
            0x08, 0x81, 0xbf, 0x80, 0xff, 0xfe, 0xff, 0x02, b'D', 0, b'1', 0,
        ]);
        let end = d.len();
        d.extend_from_slice(&[
            0, 0, 0, 0, 0, 0, 0, 0x40, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0,
        ]);
        d.extend_from_slice(&[0xff, 0xfe, 0xff, 0x00, 0x00, 0x00]);
        d.extend_from_slice(&value.to_le_bytes());
        d.extend_from_slice(&[0, 0, 0, 0x25]);
        d.extend_from_slice(&[0; 17]);
        if container {
            d.extend_from_slice(&[0, 0]);
        }
        d.extend_from_slice(&kind.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&flag.to_le_bytes());
        d.extend_from_slice(&[0; 6][..if container { 4 } else { 6 }]);
        for (tag, n) in handles {
            d.extend_from_slice(&tag.to_le_bytes());
            d.extend_from_slice(&n.to_le_bytes());
            d.extend_from_slice(&[0xff; 4]);
            d.extend_from_slice(&[0; 4]);
        }
        d.extend_from_slice(&[0x01, 0x00, 0x01, 0x00]);
        d.extend_from_slice(&[0; 16]);
        let node = Node {
            name: "D1".to_owned(),
            class: None,
            reference: Some(0x108),
            start,
            end,
            code: 0,
            id: u32::MAX,
        };
        (d, node)
    }

    /// The dimension a feature stream's node gives on the square.
    fn one(value: f64, kind: u32, flag: u16, handles: &[Handle], container: bool) -> Vec<Value> {
        let (d, node) = feature_dimension(value, kind, flag, handles, container, None);
        let s = feature_square();
        feature_sketch(&d, &feature_tags(), &[node], 0, 0, &s, "Sketch1").0
    }

    /// The newer layout's dimensions (mitcad#5443): two parallel sides by
    /// their line records' places (the helper and the projected axis
    /// counted), a corner from a side, two points, a circle's diameter and
    /// radius by its record's place, an angle between a side and the
    /// diagonal in either of its senses; in both layouts. A node of flag 1,
    /// a value the entities do not measure, a projected line and a handle
    /// of a tag not told are left out.
    #[test]
    fn a_feature_stream_s_dimensions() {
        for container in [false, true] {
            let dims = one(0.05, 1, 0, &[(LINE, 1), (LINE, 4)], container);
            assert_eq!(dims.len(), 1, "{dims:?}");
            assert_eq!(dims[0]["type"], "SketchOffsetDimension");
            assert_eq!(dims[0]["refs"]["line"], "c0");
            assert_eq!(dims[0]["refs"]["entityTwo"], "c2");
            assert!((dims[0]["value"].as_f64().expect("a value") - 5.0).abs() < 1e-12);
            assert_eq!(dims[0]["parameter"]["name"], "D1@Sketch1");
            assert_eq!(dims[0]["parameter"]["unit"], "cm");
            assert_eq!(dims[0]["isDriving"], true);
        }
        // The corner (50, 50) from the left side.
        let dims = one(0.05, 1, 0, &[(POINT, 1), (LINE, 2)], false);
        assert_eq!(dims[0]["type"], "SketchLinearDimension");
        assert_eq!(dims[0]["refs"]["entityOne"], "p1");
        assert_eq!(dims[0]["refs"]["entityTwo"], "c1");
        // Two corners, along the x axis.
        let dims = one(0.05, 1, 0, &[(POINT, 2), (POINT, 1)], false);
        assert_eq!(
            dims[0]["props"]["orientation"],
            "AlignedDimensionOrientation"
        );
        let dims = one(0.05, 1, 0, &[(POINT, 0), (POINT, 1)], true);
        assert_eq!(
            dims[0]["props"]["orientation"],
            "HorizontalDimensionOrientation"
        );
        // The circle's centre from the left side (a circle in a distance).
        let dims = one(0.025, 1, 0, &[(ROUND, 1), (LINE, 2)], false);
        assert_eq!(dims[0]["refs"]["entityOne"], "p4");
        assert_eq!(dims[0]["refs"]["entityTwo"], "c1");
        let dims = one(0.02, 15, 0, &[(ROUND, 1)], false);
        assert_eq!(dims[0]["type"], "SketchDiameterDimension");
        assert_eq!(dims[0]["refs"]["entity"], "c5");
        let dims = one(0.01, 3, 0, &[(ROUND, 1)], true);
        assert_eq!(dims[0]["type"], "SketchRadialDimension");
        assert!(one(0.02, 3, 0, &[(ROUND, 1)], false).is_empty());
        // The angle between the bottom and the diagonal, in radians.
        for value in [
            std::f64::consts::FRAC_PI_4,
            3.0 * std::f64::consts::FRAC_PI_4,
        ] {
            let dims = one(value, 2, 0, &[(LINE, 1), (LINE, 6)], false);
            assert_eq!(dims[0]["type"], "SketchAngularDimension");
            assert_eq!(dims[0]["refs"]["lineOne"], "c0");
            assert_eq!(dims[0]["refs"]["lineTwo"], "c4");
            assert_eq!(dims[0]["parameter"]["unit"], "rad");
            assert!((dims[0]["value"].as_f64().expect("a value") - value).abs() < 1e-12);
        }
        assert!(one(0.5, 2, 0, &[(LINE, 1), (LINE, 6)], false).is_empty());
        // Across the left side as an axis: the right side 100 mm, the
        // circle's centre 50 mm.
        let dims = one(0.1, 41, 0, &[(LINE, 5), (LINE, 2)], false);
        assert_eq!(dims[0]["type"], "SketchLinearDiameterDimension");
        assert_eq!(dims[0]["refs"]["line"], "c1");
        assert_eq!(dims[0]["refs"]["entityTwo"], "c3");
        let dims = one(0.05, 41, 0, &[(ROUND, 1), (LINE, 2)], true);
        assert_eq!(dims[0]["refs"]["line"], "c1");
        assert_eq!(dims[0]["refs"]["entityTwo"], "p4");
        assert!(one(0.05, 41, 0, &[(LINE, 5), (LINE, 2)], false).is_empty());
        assert!(one(0.05, 1, 1, &[(LINE, 1), (LINE, 4)], false).is_empty());
        assert!(one(0.04, 1, 0, &[(LINE, 1), (LINE, 4)], false).is_empty());
        assert!(one(0.05, 1, 0, &[(LINE, 3), (LINE, 4)], false).is_empty());
        assert!(one(0.05, 1, 0, &[(0x8555, 2), (POINT, 1)], false).is_empty());
        assert!(one(0.02, 15, 0, &[(ROUND, 0)], false).is_empty());
    }

    /// A stream's handle classes (mitcad#5443): the lines' tag from a
    /// horizontal relation, the points' from the distance between two
    /// points declared before its node, the circles' from a diameter.
    #[test]
    fn a_feature_stream_s_handle_tags() {
        let (mut d, mut node) = feature_dimension(
            0.05,
            1,
            1,
            &[(POINT, 0), (POINT, 1)],
            false,
            Some("sgPntPntDist"),
        );
        let (more, mut circle) = feature_dimension(0.02, 15, 0, &[(ROUND, 1)], false, None);
        circle.start += d.len();
        circle.end += d.len();
        d.extend_from_slice(&more);
        d.extend_from_slice(&4u32.to_le_bytes());
        d.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 0, 0xfe, 0xff, 0, 0]);
        d.extend_from_slice(&LINE.to_le_bytes());
        d.extend_from_slice(&[1, 0, 0xff, 0xff, 0xff, 0xff]);
        d.extend_from_slice(&[0; 16]);
        // The distance's class declared before its node (mitcad#5537); the
        // circle's reference fits no declared class and has none.
        let with_classes = |classes: Vec<(usize, &str)>| HandleTags {
            classes: classes
                .into_iter()
                .map(|(at, c)| (at, c.to_owned()))
                .collect(),
            ..feature_tags()
        };
        assert_eq!(
            tags(&d, &[node.clone(), circle.clone()]),
            with_classes(vec![(node.start, "sgPntPntDist")])
        );
        // Without the relation, the lines' tag from a distance between two
        // lines declared before its node.
        let (lines, mut ll) =
            feature_dimension(0.05, 1, 0, &[(LINE, 1), (LINE, 4)], false, Some("sgLLDist"));
        node.start += lines.len();
        node.end += lines.len();
        circle.start += lines.len();
        circle.end += lines.len();
        // The stream without the relation's 40 bytes.
        let mut e = lines.clone();
        e.extend_from_slice(&d[..d.len() - 40]);
        ll.name = "D2".to_owned();
        let expected = with_classes(vec![(ll.start, "sgLLDist"), (node.start, "sgPntPntDist")]);
        assert_eq!(tags(&e, &[ll, node, circle]), expected);
    }

    /// A feature stream's relations by the line records' places
    /// (mitcad#5443): the bottom horizontal, the left side vertical, the
    /// last corner coincident with the origin's point, a point on the
    /// bottom; a vertical relation the bottom does not keep and a point
    /// coincident with a line it ends are left out.
    #[test]
    fn a_feature_stream_s_relations() {
        let s = feature_square();
        // A compound file's records (a u32 0 before `fe ff 00 00`), and the
        // record container's (a u16 0, the handles two bytes sooner).
        for short in [false, true] {
            let mut d = Vec::new();
            let record = |d: &mut Vec<u8>, kind: u32, h: &[Handle]| {
                d.extend_from_slice(&kind.to_le_bytes());
                if short {
                    d.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0xfe, 0xff, 0, 0]);
                } else {
                    d.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 0, 0xfe, 0xff, 0, 0]);
                }
                for (tag, n) in h {
                    d.extend_from_slice(&tag.to_le_bytes());
                    d.extend_from_slice(&n.to_le_bytes());
                    d.extend_from_slice(&[0xff; 4]);
                    if !short {
                        d.extend_from_slice(&[0; 4]);
                    }
                }
                d.extend_from_slice(&[0; 12]);
            };
            record(&mut d, 4, &[(LINE, 1)]);
            record(&mut d, 5, &[(LINE, 2)]);
            record(&mut d, 9, &[(POINT, 7), (POINT, 0)]);
            record(&mut d, 9, &[(POINT, 6), (LINE, 1)]);
            record(&mut d, 5, &[(LINE, 1)]);
            record(&mut d, 9, &[(POINT, 3), (LINE, 1)]);
            let found = feature_relations(&d, 0, d.len(), &s, &feature_tags());
            let kinds: Vec<(&str, &str, &str)> = found
                .iter()
                .map(|c| {
                    let refs = &c["refs"];
                    (
                        c["type"].as_str().unwrap_or_default(),
                        refs["line"]
                            .as_str()
                            .or_else(|| refs["point"].as_str())
                            .unwrap_or_default(),
                        refs["entity"].as_str().unwrap_or_default(),
                    )
                })
                .collect();
            assert_eq!(
                kinds,
                [
                    ("HorizontalConstraint", "c0", ""),
                    ("VerticalConstraint", "c1", ""),
                    ("CoincidentConstraint", "p7", "p0"),
                    ("CoincidentConstraint", "p6", "c0"),
                ],
                "short form: {short}"
            );
        }
    }

    /// Bytes from their hex digits.
    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex digits"))
            .collect()
    }

    /// A node `name` whose class tag starts 8 bytes into `d` and whose
    /// name ends 12 bytes on (the excerpts below).
    fn excerpt_node(name: &str) -> Node {
        Node {
            name: name.to_owned(),
            class: None,
            reference: None,
            start: 8,
            end: 20,
            code: 0,
            id: u32::MAX,
        }
    }

    /// A line from `a` to `b` in a sketch being made: its two points.
    fn add_line(s: &mut Sketch, a: (f64, f64), b: (f64, f64)) -> usize {
        let n = s.points.len();
        s.points.push(Point { x: a.0, y: a.1 });
        s.points.push(Point { x: b.0, y: b.1 });
        s.curves.push(Curve::Line {
            start: n,
            end: n + 1,
        });
        s.construction.push(false);
        s.curves.len() - 1
    }

    /// NIST's public CTC 2 (saved in 2018, the record container): the node
    /// of its sketch offset `D3` (kind 47, 8 mm), from 8 bytes before its
    /// class tag to 60 bytes past its value.
    const CTC_2_OFFSET_NODE: &str = "010020b10000000047840480fffeff02440033000000000000000040ffffffff00000000fffeff000000fca9f1d24d62803f00000071020000000000000000000000000000000000002f00000002000000000000000100010000003c000000000000000000ff";

    /// The same part's loop offset data, from its stored distance (-8 mm)
    /// through the chains of its twelve sources and its twelve results.
    const CTC_2_OFFSET_DATA: &str = "4502fca9f1d24d6280bf000000000000000000000000020001004600000057020000e5000000610000000100000001000000010000000100000001000000010000000100000001000000010000000100000000000000010000000000000001000000fffeff00ffff000080bfffffffff01000000ffffffff000000000000000000000000000000000000000000000000290600000100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000040000000200000003850c002f000000340000002e00000035000000330000003600000032000000370000003100000038000000300000003900000001000200000006000000ffffffff00000000000000000500000005000000fffeff000000ffffffff000000000000000000000000000000000000000003850c0044000000430000004200000041000000400000003f0000003e0000003d0000003c0000003b0000003a0000004500000001000300000006000000ffffffff00000000";

    /// An offset of the sketch's own curves (kind 47, mitcad#5462) on NIST
    /// CTC 2's bytes: its node keeps no handles; the chains after its
    /// stored distance name its sources and results by segment id, each
    /// result 8 mm from one source. It comes in as an offset held by its
    /// dimension; where the results lie 7 mm off, or the node is driven,
    /// it is left out.
    #[test]
    fn a_sketch_offset_s_curves() {
        let sources = [47, 52, 46, 53, 51, 54, 50, 55, 49, 56, 48, 57];
        let results = [68, 67, 66, 65, 64, 63, 62, 61, 60, 59, 58, 69];
        let sketch = |gap: f64| {
            let mut s = Sketch::default();
            for (k, id) in sources.iter().enumerate() {
                let y = 0.1 * k as f64;
                add_line(&mut s, (0.0, y), (0.05, y));
                s.segment_ids.push(vec![*id]);
            }
            for (k, id) in results.iter().enumerate() {
                let y = 0.1 * k as f64 + gap;
                add_line(&mut s, (0.0, y), (0.05, y));
                s.segment_ids.push(vec![*id]);
            }
            s
        };
        let mut d = hex(CTC_2_OFFSET_NODE);
        d.extend_from_slice(&hex(CTC_2_OFFSET_DATA));
        let node = excerpt_node("D3");
        let n = feature_value_node(&d, &node).expect("a value node");
        assert_eq!((n.kind, n.flag, n.driven), (47, 0, false));
        assert!(n.handles.is_empty());
        let s = sketch(0.008);
        let (dims, constraints) = feature_sketch(
            &d,
            &HandleTags::default(),
            std::slice::from_ref(&node),
            0,
            d.len(),
            &s,
            "Sketch5",
        );
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchOffsetCurvesDimension");
        assert_eq!(dims[0]["isDriving"], true);
        assert!((dims[0]["value"].as_f64().expect("a value") - 0.8).abs() < 1e-12);
        assert_eq!(dims[0]["parameter"]["name"], "D3@Sketch5");
        assert_eq!(constraints.len(), 1, "{constraints:?}");
        let c = &constraints[0];
        assert_eq!(c["type"], "OffsetConstraint");
        assert_eq!(c["id"], "k0");
        assert_eq!(c["props"]["dimension"], "d0");
        let names = |from: usize| {
            (from..from + 12)
                .map(|k| format!("c{k}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(c["props"]["parentCurves"], json!(names(0)));
        assert_eq!(c["props"]["childCurves"], json!(names(12)));
        // Results 7 mm off: no offset of 8 mm.
        let s = sketch(0.007);
        let (dims, constraints) = feature_sketch(
            &d,
            &HandleTags::default(),
            std::slice::from_ref(&node),
            0,
            d.len(),
            &s,
            "S",
        );
        assert!(dims.is_empty() && constraints.is_empty());
        // Driven (its schema word 3, after the kind): left out.
        let mut driven = d.clone();
        driven[42 + 35] = 3;
        let s = sketch(0.008);
        let (dims, _) = feature_sketch(
            &driven,
            &HandleTags::default(),
            &[node],
            0,
            d.len(),
            &s,
            "S",
        );
        assert!(dims.is_empty());
    }

    /// NIST's public CTC 4 (2018): the node of its offset `D1` of curves
    /// converted from the body's edges (kind 16, 55 mm), its first three
    /// relations of type 16 after it (lines 44 to 46 and their results 52
    /// to 54).
    const CTC_4_OFFSET: &str = "7444696d000000009e810480fffeff02440031000000000000000040ffffffff00000000fffeff000000295c8fc2f528ac3f000000990000000000000000000000000000000000000010000000020000000000000000000100000008000000000000000000ffffffff0000000000000000000000000000000010000000020000000000feff000083812c00ffffffff0000000083813400ffffffff000000000000000000000000ffffffffffffffff0000000000000000000000000000000000000000000000000000000000000000ffffffff0000000000000000000000000000000010000000020000000000feff000083812d00ffffffff0000000083813500ffffffff000000000000000000000000ffffffffffffffff0000000000000000000000000000000000000000000000000000000000000000ffffffff0000000000000000000000000000000010000000020000000000feff000083812e00ffffffff0000000083813600ffffffff00000000000000000000";

    /// An offset of converted edges (kind 16, mitcad#5462) on NIST CTC 4's
    /// bytes: its relations of type 16 pair each source line with its
    /// result; the results 55 mm from their sources come in as an offset,
    /// 50 mm off they are left out.
    #[test]
    fn an_offset_of_converted_edges() {
        let d = hex(CTC_4_OFFSET);
        let node = excerpt_node("D1");
        let n = feature_value_node(&d, &node).expect("a value node");
        assert_eq!((n.kind, n.flag, n.driven), (16, 0, false));
        let tags = HandleTags {
            line: Some(0x8183),
            ..HandleTags::default()
        };
        let sketch = |gap: f64| {
            let mut s = Sketch::default();
            for k in 0..3 {
                add_line(&mut s, (0.0, 0.2 * k as f64), (0.1, 0.2 * k as f64));
            }
            for k in 0..3 {
                let y = 0.2 * k as f64 + gap;
                add_line(&mut s, (0.0, y), (0.1, y));
            }
            s.line_places = vec![None; 55];
            for k in 0..3 {
                s.line_places[44 + k] = Some(k);
                s.line_places[52 + k] = Some(3 + k);
            }
            s
        };
        let s = sketch(0.055);
        let (dims, constraints) =
            feature_sketch(&d, &tags, std::slice::from_ref(&node), 0, d.len(), &s, "S2");
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchOffsetCurvesDimension");
        assert!((dims[0]["value"].as_f64().expect("a value") - 5.5).abs() < 1e-12);
        let offset = constraints
            .iter()
            .find(|c| c["type"] == "OffsetConstraint")
            .expect("an offset");
        assert_eq!(offset["props"]["parentCurves"], json!(["c0", "c1", "c2"]));
        assert_eq!(offset["props"]["childCurves"], json!(["c3", "c4", "c5"]));
        assert_eq!(offset["props"]["dimension"], dims[0]["id"]);
        let s = sketch(0.05);
        let (dims, constraints) = feature_sketch(&d, &tags, &[node], 0, d.len(), &s, "S2");
        assert!(dims.is_empty());
        assert!(constraints.iter().all(|c| c["type"] != "OffsetConstraint"));
    }

    /// NIST's public FTC 6 (2018): its 3 in distance `D3` from a point to a
    /// line, kept driven (its schema word 3 after the kind, and the u16 1
    /// before the kind).
    const FTC_6_DRIVEN: &str = "0000438700000000db840480fffeff02440033000000000000000040ffffffff00000000fffeff000000fd87f4dbd781b33f000000710000000000000000000000000000000000010001000000030000000000000091840000ffffffff0000000026840000ffffffff000000000100010001";

    /// A driven dimension (mitcad#5462, mitcad#5506, mitcad#5535) on NIST
    /// FTC 6's bytes: it comes in as a reference (not driving) where the
    /// sketch measures it; of schema 2 with the mark before its kind it is
    /// still driven; of schema 2 without the mark the same node drives.
    #[test]
    fn a_driven_dimension() {
        let mut d = hex(FTC_6_DRIVEN);
        let node = excerpt_node("D3");
        let n = feature_value_node(&d, &node).expect("a value node");
        assert_eq!((n.kind, n.flag, n.driven), (1, 0, true));
        assert_eq!(n.handles, [(0x8491, 0), (0x8426, 0)]);
        let tags = HandleTags {
            point: Some(0x8491),
            line: Some(0x8426),
            round: None,
            classes: Vec::new(),
        };
        let mut s = Sketch {
            points: vec![Point { x: 0.0762, y: 0.01 }],
            ..Sketch::default()
        };
        add_line(&mut s, (0.0, 0.0), (0.0, 0.1));
        s.line_places = vec![Some(0)];
        let dims = feature_sketch(&d, &tags, std::slice::from_ref(&node), 0, 0, &s, "S").0;
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchLinearDimension");
        assert_eq!(dims[0]["refs"]["entityOne"], "p0");
        assert_eq!(dims[0]["refs"]["entityTwo"], "c0");
        assert_eq!(dims[0]["isDriving"], false);
        assert_eq!(u16_at(&d, 42 + 29), Some(1));
        d[42 + 35] = 2;
        let dims = feature_sketch(&d, &tags, std::slice::from_ref(&node), 0, 0, &s, "S").0;
        assert_eq!(dims[0]["isDriving"], false);
        d[42 + 29] = 0;
        let dims = feature_sketch(&d, &tags, &[node], 0, 0, &s, "S").0;
        assert_eq!(dims[0]["isDriving"], true);
    }

    /// A part of the private corpus saved in the record container: its
    /// distance `D1` between two points, of schema 2 (the u16 after its
    /// kind) with the mark, the u16 1 29 bytes after its value, before its
    /// kind. Its value is 0.0011800000000000005 m, not 1.18 mm's double
    /// 0.00118 that a typed value keeps: the geometry's measure
    /// *(34 such nodes in the corpus, 2 of them with a typed value)*.
    const MEASURED_WITH_THE_MARK: &str = "0000ce810000000024810480fffeff02440031000000000000000040ffffffff00000000fffeff000000c0a4315a4755533f000000f200000000000000000000000000000000000100010000000200000000000000f2800100ffffffff00000000fc800100ffffffff00000000010001000100";

    /// The mark tells a driven dimension of schema 2 (mitcad#5535): the
    /// corpus's measured 1.18 mm distance comes in driven; without the
    /// mark it drives; of schema 3 without the mark it is driven again.
    #[test]
    fn the_mark_tells_a_driven_dimension_of_schema_2() {
        let mut d = hex(MEASURED_WITH_THE_MARK);
        let node = excerpt_node("D1");
        assert_eq!(u16_at(&d, 42 + 29), Some(1));
        assert_eq!(u16_at(&d, 42 + 35), Some(2));
        let n = feature_value_node(&d, &node).expect("a value node");
        assert_eq!((n.kind, n.flag, n.driven), (1, 0, true));
        assert!((n.value - 0.00118).abs() < 1e-12);
        assert_ne!(n.value, 0.00118);
        assert_eq!(n.handles, [(0x80f2, 1), (0x80fc, 1)]);
        assert_eq!(n.ends, [1, 1]);
        let tags = HandleTags {
            point: Some(0x80f2),
            line: None,
            round: None,
            classes: Vec::new(),
        };
        let s = Sketch {
            points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 0.00118, y: 0.0 }],
            ..Sketch::default()
        };
        // Both handles name points of one tag here, 0 and 1 (the file's
        // second handle is of another class; its value is what counts).
        d[42 + 43 + 12] = 0xf2;
        d[42 + 43 + 14] = 0;
        let dims = feature_sketch(&d, &tags, std::slice::from_ref(&node), 0, 0, &s, "S").0;
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchLinearDimension");
        assert_eq!(dims[0]["isDriving"], false);
        d[42 + 29] = 0;
        let dims = feature_sketch(&d, &tags, std::slice::from_ref(&node), 0, 0, &s, "S").0;
        assert_eq!(dims[0]["isDriving"], true);
        d[42 + 35] = 3;
        let dims = feature_sketch(&d, &tags, &[node], 0, 0, &s, "S").0;
        assert_eq!(dims[0]["isDriving"], false);
    }

    /// A part of the private corpus saved in the record container: two
    /// distances of 1 m between the same two points (its sketch's points 8
    /// and 13, at x -1.35 and -0.35 m on one horizontal line), `D4` first in
    /// the stream with the mark before its kind, `D6` without it; both of
    /// schema 2 *(the one such repeat among the 34 nodes of schema 2 with
    /// the mark)*. Two distances of one measure cannot both drive.
    const REPEATED_WITH_THE_MARK: &str = "000084810000000086810480fffeff02440034000000000000000040ffffffff00000000fffeff000000000000000000f03f0000006b0000000000000000000000000000000000010001000000020000000000000044810800ffffffff0000000044810d00ffffffff000000000100010001";
    const REPEATED_WITHOUT_IT: &str = "000084810000000086810480fffeff02440036000000000000000040ffffffff00000000fffeff000000000000000000f03f000000e70000000000000000000000000000000000000001000000020000000000000044810800ffffffff0000000044810d00ffffffff000000000100010001";

    /// A dimension known to be driven (mitcad#5535): of the corpus part's
    /// two distances of 1 m between the same two points, the one with the
    /// mark is driven, the other drives; the sketch keeps one distance
    /// between them, the driving one, though the driven one comes first.
    #[test]
    fn a_repeated_distance_is_driven_by_its_mark() {
        let mut d = hex(REPEATED_WITH_THE_MARK);
        let other = d.len();
        d.extend_from_slice(&hex(REPEATED_WITHOUT_IT));
        let first = excerpt_node("D4");
        let second = Node {
            name: "D6".to_owned(),
            start: other + first.start,
            end: other + first.end,
            ..first.clone()
        };
        let a = feature_value_node(&d, &first).expect("a value node");
        let b = feature_value_node(&d, &second).expect("a value node");
        assert_eq!((a.kind, a.flag, a.value), (1, 0, 1.0));
        assert_eq!((b.kind, b.flag, b.value), (1, 0, 1.0));
        assert_eq!(a.handles, [(0x8144, 8), (0x8144, 13)]);
        assert_eq!(b.handles, a.handles);
        assert_eq!(u16_at(&d, 42 + 35), Some(2));
        assert_eq!(u16_at(&d, other + 42 + 35), Some(2));
        assert_eq!(u16_at(&d, 42 + 29), Some(1));
        assert_eq!(u16_at(&d, other + 42 + 29), Some(0));
        assert!(a.driven);
        assert!(!b.driven);
        let tags = HandleTags {
            point: Some(0x8144),
            line: None,
            round: None,
            classes: Vec::new(),
        };
        let mut s = Sketch {
            points: (0..14)
                .map(|k| Point {
                    x: k as f64,
                    y: 1.0,
                })
                .collect(),
            ..Sketch::default()
        };
        s.points[8] = Point {
            x: -1.35,
            y: -1.3875000000000006,
        };
        s.points[13] = Point {
            x: -0.3500000000000001,
            y: -1.3875000000000006,
        };
        let dims = feature_sketch(&d, &tags, &[first, second], 0, 0, &s, "S").0;
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchLinearDimension");
        assert_eq!(dims[0]["refs"]["entityOne"], "p8");
        assert_eq!(dims[0]["refs"]["entityTwo"], "p13");
        assert_eq!(dims[0]["isDriving"], true);
        assert_eq!(dims[0]["parameter"]["name"], "D6@S");
    }

    /// NIST's public FTC 6: a point's distance `D1` to a circle's nearest
    /// point (133.35 mm; its handles' words 1 and 2) and `D2` to another
    /// circle's farthest point (57.15 mm; 1 and 3).
    const FTC_6_NEAREST: &str = "0000d68c00000000db840480fffeff02440031000000000000000040ffffffff00000000fffeff000000fdf675e09c11c13f000000a70000000000000000000000000000000000000001000000020000000000000026850000ffffffff00000000db8c0100ffffffff000000000100020001";
    const FTC_6_FARTHEST: &str = "0000d68c00000000db840480fffeff02440032000000000000000040ffffffff00000000fffeff000000fbcbeec9c342ad3f000000aa0000000000000000000000000000000000000001000000020000000000000026850000ffffffff00000000db8c0200ffffffff000000000100030001";

    /// Distances to a circle's nearest and farthest points (mitcad#5462) on
    /// NIST FTC 6's bytes: each comes in as a distance to the circle's rim
    /// where the sketch measures it so; read as to the centre (the word 1)
    /// the same node measures nothing and is left out.
    #[test]
    fn distances_to_a_circle_s_nearest_and_farthest_points() {
        let tags = HandleTags {
            point: Some(0x8526),
            line: None,
            round: Some(0x8cdb),
            classes: Vec::new(),
        };
        let p = |x: f64| Point { x, y: 0.0 };
        let s = Sketch {
            points: vec![p(0.0), p(0.14335), p(0.15335), p(0.05), p(0.05715)],
            curves: vec![
                Curve::Circle { center: 1, seam: 2 },
                Curve::Circle { center: 3, seam: 4 },
            ],
            construction: vec![false; 2],
            round_places: vec![None, Some(0), Some(1)],
            ..Sketch::default()
        };
        let node = excerpt_node("D1");
        let mut d = hex(FTC_6_NEAREST);
        let n = feature_value_node(&d, &node).expect("a value node");
        assert_eq!(n.ends, [1, 2]);
        assert!(!n.driven);
        let dims = feature_sketch(&d, &tags, std::slice::from_ref(&node), 0, 0, &s, "S").0;
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchTangentDistanceDimension");
        assert_eq!(dims[0]["refs"]["circleOrArc"], "c0");
        assert_eq!(dims[0]["refs"]["entityOne"], "p0");
        assert!((dims[0]["value"].as_f64().expect("a value") - 13.335).abs() < 1e-9);
        d[42 + 69] = 1;
        assert!(
            feature_sketch(&d, &tags, &[node], 0, 0, &s, "S")
                .0
                .is_empty()
        );
        let node = excerpt_node("D2");
        let d = hex(FTC_6_FARTHEST);
        assert_eq!(feature_value_node(&d, &node).expect("a node").ends, [1, 3]);
        let dims = feature_sketch(&d, &tags, &[node], 0, 0, &s, "S").0;
        assert_eq!(dims[0]["type"], "SketchTangentDistanceDimension");
        assert_eq!(dims[0]["refs"]["circleOrArc"], "c1");
        assert_eq!(dims[0]["refs"]["entityOne"], "p0");
        // A line to a circle's farthest point, two circles' nearest points.
        let mut l = s.clone();
        let k = add_line(&mut l, (-0.01, -1.0), (-0.01, 1.0));
        let found = rim_distance(&l, 0.06715, (Entity::Line(k), 1), (Entity::Round(1), 3))
            .expect("a line to a far side");
        assert_eq!(found.1["refs"]["entityOne"], format!("c{k}"));
        assert!(
            rim_distance(
                &s,
                0.14335 - 0.01 - 0.05 - 0.00715,
                (Entity::Round(0), 2),
                (Entity::Round(1), 2)
            )
            .is_some()
        );
        assert!(rim_distance(&s, 0.1, (Entity::Round(0), 2), (Entity::Round(1), 2)).is_none());
    }

    /// A part of the private corpus (a compound file): a sketch's vertical
    /// distance `D1` and horizontal distance `D2`, both 31.75 mm between
    /// the same two points, which lie at 45 degrees, both driving (schema
    /// 2): each node from 8 bytes before its dimension's class, declared
    /// there (`sgPntPntVertDist`, `sgPntPntHorDist`), to 80 bytes past its
    /// value. Its handles: points 3 and 0, and 0 and 3, of the tag 0x8124.
    const VERTICAL_AT_45: &str = "0100010000000000ffff010010007367506e74506e7456657274446973740000000041816980fffeff02440031000000000000000040ffffffff000000000000a8c64b378941a03f0000003e0000000000000000000000000000000000010000000200000000000000000024810300ffffffff0000000024810000ffffffff00000000010001000100000000003f8100";
    const HORIZONTAL_AT_45: &str = "0100010000000000ffff01000f007367506e74506e74486f72446973740000000041816980fffeff02440032000000000000000040ffffffff000000000000a8c64b378941a03f000000400000000000000000000000000000000000010000000200000000000000000024810000ffffffff0000000024810300ffffffff0000000001000100010000000000000000";

    /// The excerpt's points: 0 at the origin, 3 at (31.75, 31.75) mm.
    fn points_at_45() -> Sketch {
        let p = |x: f64, y: f64| Point { x, y };
        Sketch {
            points: vec![p(0.0, 0.0), p(0.1, 0.0), p(0.0, 0.1), p(0.03175, 0.03175)],
            ..Sketch::default()
        }
    }

    /// The excerpt's node whose dimension's class is instead a reference
    /// to `index`: 8 bytes, the class tag, a u32 0, then the node.
    fn referring(excerpt: &str, index: u16) -> Vec<u8> {
        let d = hex(excerpt);
        let start = archive::nodes(&d)[0].start;
        let mut out = vec![0u8; 8];
        out.extend_from_slice(&(0x8000 | index).to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&d[start..]);
        out
    }

    /// A distance's orientation is its dimension's class (mitcad#5537), on
    /// the corpus's bytes: of the two distances of one value between the
    /// same points at 45 degrees, `D1` comes in vertical and `D2`
    /// horizontal, both driving; before, both were taken for horizontal
    /// distances from the value.
    #[test]
    fn a_horizontal_and_a_vertical_distance_at_45_degrees() {
        let d = [hex(VERTICAL_AT_45), hex(HORIZONTAL_AT_45)].concat();
        let nodes = archive::nodes(&d);
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["D1", "D2"]);
        for node in &nodes {
            let n = feature_value_node(&d, node).expect("a value node");
            assert_eq!((n.kind, n.flag, n.driven), (1, 0, false));
            assert!((n.value - 0.03175).abs() < 1e-12);
        }
        let tags = tags(&d, &nodes);
        assert_eq!(tags.point, Some(0x8124));
        assert_eq!(
            tags.dimension_class(nodes[0].start),
            Some("sgPntPntVertDist")
        );
        assert_eq!(
            tags.dimension_class(nodes[1].start),
            Some("sgPntPntHorDist")
        );
        let s = points_at_45();
        let (dims, _) = feature_sketch(&d, &tags, &nodes, 0, d.len(), &s, "S");
        assert_eq!(dims.len(), 2, "{dims:?}");
        for (dim, (one, two, orientation)) in dims.iter().zip([
            ("p3", "p0", "VerticalDimensionOrientation"),
            ("p0", "p3", "HorizontalDimensionOrientation"),
        ]) {
            assert_eq!(dim["type"], "SketchLinearDimension");
            assert_eq!(dim["refs"]["entityOne"], one);
            assert_eq!(dim["refs"]["entityTwo"], two);
            assert_eq!(dim["props"]["orientation"], orientation);
            assert_eq!(dim["isDriving"], true);
            assert!((dim["value"].as_f64().expect("a value") - 3.175).abs() < 1e-12);
        }
        // Where the points do not measure the value in the class's
        // orientation, the distance is left out.
        let mut off = s.clone();
        off.points[3].y = 0.04;
        let (dims, _) = feature_sketch(&d, &tags, &nodes, 0, d.len(), &off, "S");
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(
            dims[0]["props"]["orientation"],
            "HorizontalDimensionOrientation"
        );
    }

    /// Later dimensions of a class refer to it by its index (mitcad#5537):
    /// the larger index takes the later declaration. One reference after
    /// two declarations it fits is not settled: its orientation is taken
    /// from the value.
    #[test]
    fn a_distance_s_class_by_its_reference() {
        let declared = [hex(VERTICAL_AT_45), hex(HORIZONTAL_AT_45)].concat();
        let d = [
            declared.clone(),
            referring(HORIZONTAL_AT_45, 0x150),
            referring(VERTICAL_AT_45, 0x160),
        ]
        .concat();
        let nodes = archive::nodes(&d);
        assert_eq!(nodes.len(), 4);
        let tags = super::tags(&d, &nodes);
        assert_eq!(
            tags.dimension_class(nodes[2].start),
            Some("sgPntPntVertDist")
        );
        assert_eq!(
            tags.dimension_class(nodes[3].start),
            Some("sgPntPntHorDist")
        );
        let (dims, _) = feature_sketch(&d, &tags, &nodes, 0, d.len(), &points_at_45(), "S");
        let read: Vec<(&str, &str)> = dims
            .iter()
            .map(|x| {
                (
                    x["refs"]["entityOne"].as_str().unwrap_or(""),
                    x["props"]["orientation"].as_str().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                ("p3", "VerticalDimensionOrientation"),
                ("p0", "HorizontalDimensionOrientation"),
                ("p0", "VerticalDimensionOrientation"),
                ("p3", "HorizontalDimensionOrientation"),
            ]
        );
        let d = [declared, referring(HORIZONTAL_AT_45, 0x150)].concat();
        let nodes = archive::nodes(&d);
        let tags = super::tags(&d, &nodes);
        assert_eq!(tags.dimension_class(nodes[2].start), None);
        let (dims, _) = feature_sketch(&d, &tags, &nodes, 0, d.len(), &points_at_45(), "S");
        // Taken for horizontal, a repeat of `D2`.
        assert_eq!(dims.len(), 2, "{dims:?}");
        // The tie: each reference in order, to a declaration it fits.
        assert_eq!(settled(2, 2, |_, _| true), [Some(0), Some(1)]);
        assert_eq!(settled(1, 2, |_, _| true), [None]);
        assert_eq!(settled(1, 2, |_, j| j == 1), [Some(1)]);
        assert_eq!(settled(2, 3, |i, j| i != 0 || j == 1), [Some(1), Some(2)]);
        assert_eq!(settled(1, 1, |_, _| false), [None]);
    }
}
