// SPDX-License-Identifier: MIT
//! The regions and contours an extrusion takes of its sketch, as the file
//! lists them (mitcad#5199, mitcad#5200), and where an extrusion starts.
//!
//! **The chooser.** An extrusion that takes some of its sketch's regions
//! or contours keeps them in a chooser (`moContourChooser_c`): a first use
//! of a sketch inside the sketch's own span (before the extrusion's node),
//! a later use of a shared sketch after its instance node (`Sketch2<3>`).
//! The chooser holds a u16 count of regions and the regions, then a u32
//! (0 or 1), an object reference, a u32 count of contours M and M + 1, a
//! u16 kind (1 where it lists contours only), and where M is not 0 an
//! array (`suObArray`, a u16 count M) of the contours (`moSketchChain_c`)
//! *(the private corpus' 1614 parts: 1,060 choosers of regions, 560 of
//! contours; every count of contours followed by itself plus one)*.
//!
//! **Regions.** A region (`moOneContour_c`) is a u16 count of edges and
//! those edges (`moEdgeRef_c`), then a u16 count (1) of boxes and each as
//! an object: a u32 1, the centre of the region's box (three doubles,
//! metres, in the part's space), the box's diagonal (a double), a u32 1,
//! an object reference, a u32 and 16 zero bytes (62 bytes) *(the corpus:
//! one box a region in all 1,060 choosers of regions; for 929 of the
//! regions the reader's faces read and whose plane is an origin plane's,
//! within 1 % of the face's box, centre and diagonal; a band's centre lies
//! in its hole; others' boxes were kept before an edit of the sketch moved
//! the region, a part copied from another whose sketch's plane moved since
//! keeps them on the old plane, 11 mm off along its normal on three
//! sprocket parts)*. An edge's body holds 20 bytes (`01 00 00 00`, a zero u32,
//! `05 00 00 00`, a u16 and zeros), an 8-byte id written twice, two zero
//! bytes and four references to the sketch's segments: each a class tag,
//! `00 00`, a class tag, an object reference, the sketch's feature id, a
//! stamp, the segment's id (the u32 before its record's number,
//! `Sketch::segment_ids`), then a u16 0 (the first) or a u32 0 (the
//! others); four zero bytes end the edge. The first edge of a stream may
//! write the objects its references refer to in full (a feature with its
//! configuration's name and the file's path among its strings), so the
//! references are found by the sketch's id and stamp they all share. The
//! first names segment 0, the second the segment before the edge along
//! the region's boundary, the third the one after it, the fourth the
//! edge's own *(the 1044-face sign's three cuts of one sketch, their
//! listed edges all running end to end along the sketch's curves; a
//! mounting plate's cut whose region is trimmed by a circle)*. The edges
//! run with the region on their left: its outer boundary counter-clockwise,
//! its holes clockwise. A region keeps some of its edges only: the sign's
//! border band 50 of its 60 (its outer boundary whole, its hole in part),
//! its logo 45, the last of its holes cut short.
//!
//! So a region is read as a face of the sketch's loops: the loop its first
//! edge lies on is its outer boundary where the edge runs counter-clockwise
//! round it (else a hole of it, the loop directly around that its outer
//! boundary), and the loops directly inside the outer boundary are its
//! holes. Read so where every listed edge is a whole curve of the sketch
//! (the segments before and after it meet its ends), every curve of those
//! loops meets one other curve at each end, and the loops do not cross:
//! the segments are the file's own reference, which a box kept since an
//! edit of the sketch need not match. Otherwise (edges that are pieces of
//! curves, between their crossings with the curves before and after them;
//! segments the sketch no longer has, drawn again since the regions were
//! chosen) their boxes are read (`_profile_region_boxes`: per region its
//! box's centre in the part's space and its diagonal, cm). A box the
//! sketch's later edit left stale fits none of its regions.
//!
//! **Contours.** A contour (`moSketchChain_c`) is a u16 count n and n
//! segment ids, a chain of whole curves end to end, then `01 00`, a u16,
//! `00 00`, a u32 1 or 6 and `ff ff ff ff`. They are read as the regions
//! they bound, even-odd: a contour inside another is a hole of it, one
//! inside that an island (a contour that does not close is not read). (A
//! sketch also keeps a list of its own closed chains, headed by two u32
//! counts and no array: no choice.)
//!
//! **What is taken.** The design takes only the regions a later use of a
//! shared sketch lists whose edges read (mitcad#5199); a first use's
//! regions, contours and boxes are read and kept for the corpus' counts,
//! not taken (mitcad#5200: taken, they lost 16 of 41 parts that replayed
//! to their stored bodies: stale boxes, contours whose regions the stored
//! bodies do not show emptied, and the stored bodies' own choices they
//! turned off).
//!
//! **The start.** An extrusion's start condition (`moFromEndSpec_c`) is
//! its last object: 28 zero bytes when it starts on its sketch's plane,
//! then a u32 1 or -1 *(the private corpus: 1,180 of about 1,220 declared
//! start conditions begin with the zeros, -1 after them on 972, 1 on 186;
//! the sign's three cuts so, with 1)*. Other
//! starts (an offset, a face) keep other bytes there, not decoded yet:
//! the double 1e-5 at offset 20 and a u32 0 at 28 (30 parts' first
//! declared one), a u32 1 at offset 20 (6 parts), `fe ff ff ff` at offset
//! 4 (13 parts) and three others; none of their parts names an offset or a
//! start face by which their layout could be told.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use serde_json::{Value, json};

use super::archive::{f64_at, find, u16_at, u32_at};
use super::sketch::{Curve, Point, Sketch};

/// One listed edge of a region: the segment ids of the curve before it
/// along the region's boundary, of the one after it, and its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub prev: u32,
    pub next: u32,
    pub own: u32,
}

/// A region's box as its chooser keeps it (metres, the part's space).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub centre: [f64; 3],
    pub diagonal: f64,
}

/// A region a chooser lists: its edges, and its box where it keeps one.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub edges: Vec<Edge>,
    pub bounds: Option<Bounds>,
}

/// What a chooser lists: regions, or contours (each its segment ids in
/// order).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chooser {
    pub regions: Vec<Region>,
    pub contours: Vec<Vec<u32>>,
}

const CHOOSER_CLASS: &[u8] = b"moContourChooser_c";
const EDGE_CLASS: &[u8] = b"moEdgeRef_c";
const CONTOUR_CLASS: &[u8] = b"moOneContour_c";
const ARRAY_CLASS: &[u8] = b"suObArray";
const CHAIN_CLASS: &[u8] = b"moSketchChain_c";
const FROM_CLASS: &[u8] = b"moFromEndSpec_c";
/// The most regions, contours or segments of a contour read.
const MAX_COUNT: usize = 4096;
/// How far an edge's references may reach from its body (an object
/// written in full, the file's path among its strings).
const EDGE_REACH: usize = 8000;
/// A region's box object's body.
const BOX: usize = 62;
/// How far after a contour's segment ids the next contour may start.
const CHAIN_GAP: usize = 400;
/// The most box objects a region keeps.
const MAX_BOXES: usize = 16;
/// Points of a contour's curves this near (metres) meet.
const MEET: f64 = 1e-7;

/// The length of an object's head that starts at `at`: a class declared
/// there (`ff ff`, a u16 schema, the name's u16 length and the name; the
/// class `class` where given) or a reference to a declared class (a u16
/// with its high bit set).
fn head_at(d: &[u8], at: usize, class: Option<&[u8]>) -> Option<usize> {
    if d.get(at..at + 2)? == [0xff, 0xff] {
        let len = usize::from(u16_at(d, at + 4)?);
        let name = d.get(at + 6..at + 6 + len)?;
        let plain = name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_');
        return (len > 0 && len <= 64 && plain && class.is_none_or(|c| c == name))
            .then_some(6 + len);
    }
    let tag = u16_at(d, at)?;
    (tag & 0x8000 != 0 && tag != 0xffff).then_some(2)
}

/// An edge whose body starts at `p` on the sketch whose feature id is
/// `key`: the segments it names and where it ends. Its references are the
/// first one naming segment 0 and the next three with the same sketch id
/// and stamp.
fn edge_at(d: &[u8], p: usize, key: &[u8; 4]) -> Option<(Edge, usize)> {
    if d.get(p + 20..p + 28)? != d.get(p + 28..p + 36)? {
        return None;
    }
    let within = |from: usize| &d[..from.saturating_add(EDGE_REACH).min(d.len())];
    let mut from = p + 38;
    while let Some(first) = find(within(p), key, from) {
        from = first + 1;
        if u32_at(d, first + 8) != Some(0) {
            continue;
        }
        let Some(sig) = d.get(first..first + 8) else {
            break;
        };
        let mut at = [first; 4];
        let mut whole = true;
        for k in 1..4 {
            match find(within(at[k - 1] + 12), sig, at[k - 1] + 12) {
                Some(q) => at[k] = q,
                None => {
                    whole = false;
                    break;
                }
            }
        }
        if whole {
            let edge = Edge {
                prev: u32_at(d, at[1] + 8)?,
                next: u32_at(d, at[2] + 8)?,
                own: u32_at(d, at[3] + 8)?,
            };
            return Some((edge, at[3] + 20));
        }
    }
    None
}

/// A contour object at `p`: its segment ids and where they end.
pub(crate) fn contour_at(d: &[u8], p: usize) -> Option<(Vec<u32>, usize)> {
    let h = head_at(d, p, Some(CHAIN_CLASS))?;
    let n = usize::from(u16_at(d, p + h)?);
    if n == 0 || n > MAX_COUNT {
        return None;
    }
    let ids_at = p + h + 2;
    let end = ids_at + 4 * n;
    let tail = d.get(end..end + 14)?;
    if tail[..2] != [1, 0]
        || tail[3] != 0
        || tail[4..6] != [0, 0]
        || tail[10..] != [0xff; 4]
        || !matches!(u32_at(d, end + 6), Some(1 | 6))
    {
        return None;
    }
    let ids = (0..n)
        .map(|i| u32_at(d, ids_at + 4 * i))
        .collect::<Option<Vec<u32>>>()?;
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    (sorted.len() == n).then_some((ids, end))
}

/// The chooser whose u16 count of regions is at `c`, its regions' edges
/// naming the sketch of feature id `key`.
fn chooser_at(d: &[u8], c: usize, key: &[u8; 4]) -> Option<Chooser> {
    let count = usize::from(u16_at(d, c)?);
    if count > MAX_COUNT {
        return None;
    }
    let mut p = c + 2;
    let mut regions = Vec::with_capacity(count);
    for _ in 0..count {
        p += head_at(d, p, Some(CONTOUR_CLASS))?;
        let n = usize::from(u16_at(d, p)?);
        p += 2;
        if n == 0 {
            return None;
        }
        let mut edges = Vec::with_capacity(n);
        for _ in 0..n {
            p += head_at(d, p, Some(EDGE_CLASS))?;
            let (edge, end) = edge_at(d, p, key)?;
            edges.push(edge);
            p = end;
        }
        let boxes = usize::from(u16_at(d, p)?);
        p += 2;
        if boxes > MAX_BOXES {
            return None;
        }
        let mut bounds = None;
        for _ in 0..boxes {
            let h = head_at(d, p, None)?;
            let body = p + h;
            if bounds.is_none() && u32_at(d, body) == Some(1) {
                let centre = [
                    f64_at(d, body + 4)?,
                    f64_at(d, body + 12)?,
                    f64_at(d, body + 20)?,
                ];
                let diagonal = f64_at(d, body + 28)?;
                bounds = (centre.iter().all(|v| v.is_finite())
                    && diagonal.is_finite()
                    && diagonal > 0.0)
                    .then_some(Bounds { centre, diagonal });
            }
            p = body + BOX;
        }
        regions.push(Region { edges, bounds });
    }
    // Its contours after them; regions read keep their reading where the
    // rest is laid out otherwise (as mitcad#5199 read them).
    match contours_at(d, p) {
        Some(contours) => Some(Chooser { regions, contours }),
        None if !regions.is_empty() => Some(Chooser {
            regions,
            contours: Vec::new(),
        }),
        None => None,
    }
}

/// A chooser's contours, its tail after its regions starting at `p`: a u32
/// 0 or 1, a reference, the count M, M + 1, a u16 and, where M is not 0,
/// the array of M contours.
fn contours_at(d: &[u8], mut p: usize) -> Option<Vec<Vec<u32>>> {
    let contours_count = u32_at(d, p + 6)?;
    if u32_at(d, p)? > 1
        || contours_count as usize > MAX_COUNT
        || u32_at(d, p + 10)? != contours_count + 1
    {
        return None;
    }
    p += 16;
    let mut contours = Vec::new();
    if contours_count > 0 {
        p += head_at(d, p, Some(ARRAY_CLASS))?;
        if u32::from(u16_at(d, p)?) != contours_count {
            return None;
        }
        p += 2;
        for k in 0..contours_count {
            let found = if k == 0 {
                contour_at(d, p)
            } else {
                (p..(p + CHAIN_GAP).min(d.len())).find_map(|q| contour_at(d, q))
            };
            let (ids, end) = found?;
            contours.push(ids);
            p = end;
        }
    }
    Some(contours)
}

/// Whether a chooser may start at `c` behind a class tag: cheap checks
/// before [`chooser_at`].
fn may_start(d: &[u8], c: usize) -> bool {
    let Some(count) = u16_at(d, c) else {
        return false;
    };
    if count == 0 {
        return u32_at(d, c + 2).is_some_and(|v| v <= 1)
            && u32_at(d, c + 8)
                .is_some_and(|m| m as usize <= MAX_COUNT && u32_at(d, c + 12) == Some(m + 1));
    }
    let Some(h) = head_at(d, c + 2, Some(CONTOUR_CLASS)) else {
        return false;
    };
    let first = c + 4 + h;
    u16_at(d, c + 2 + h).is_some_and(|n| n > 0)
        && head_at(d, first, Some(EDGE_CLASS)).is_some_and(|e| {
            d.get(first + e + 20..first + e + 28) == d.get(first + e + 28..first + e + 36)
        })
}

/// The first chooser in `d[from..to]` that lists something, its regions'
/// edges naming the sketch of feature id `sketch`: after a declaration of
/// its class or behind a class tag. None where none is laid out so.
pub fn chooser(d: &[u8], from: usize, to: usize, sketch: u32) -> Option<Chooser> {
    let to = to.min(d.len());
    let key = sketch.to_le_bytes();
    for c in from.saturating_add(2)..to {
        let declared = c >= CHOOSER_CLASS.len() + 6
            && d[c - CHOOSER_CLASS.len()..c] == *CHOOSER_CLASS
            && d[c - CHOOSER_CLASS.len() - 6..c - CHOOSER_CLASS.len() - 4] == [0xff, 0xff];
        if !declared {
            let tagged = u16_at(d, c - 2).is_some_and(|t| t & 0x8000 != 0 && t != 0xffff);
            if !tagged || !may_start(d, c) {
                continue;
            }
        }
        if let Some(found) = chooser_at(d, c, &key)
            && !(found.regions.is_empty() && found.contours.is_empty())
        {
            return Some(found);
        }
    }
    None
}

/// A start condition's body at `q` as one that starts on the sketch's
/// plane: 28 zero bytes, then a u32 1 or -1.
fn on_plane_at(d: &[u8], q: usize) -> bool {
    d.get(q..q + 28).is_some_and(|z| z.iter().all(|&b| b == 0))
        && matches!(u32_at(d, q + 28), Some(1 | u32::MAX))
}

/// The last object of `d[from..to]` laid out as a start condition on the
/// sketch's plane behind a class tag: where it is and its tag. (It may end
/// at `to`, where the next node's class tag starts.)
fn last_on_plane(d: &[u8], from: usize, to: usize) -> Option<(usize, u16)> {
    let to = to.min(d.len());
    (from.max(2)..(to + 1).saturating_sub(32))
        .rev()
        .find_map(|q| {
            let tag = u16_at(d, q - 2)?;
            (tag & 0x8000 != 0 && tag != 0xffff && on_plane_at(d, q)).then_some((q, tag))
        })
}

/// The class tag by which a stream's extrusions refer to their start
/// condition: the commonest tag of the last objects laid out as a start
/// on the sketch's plane in the extrusions' spans, where two or more share
/// it.
pub fn start_tag(d: &[u8], spans: &[(usize, usize)]) -> Option<u16> {
    let mut counts: Vec<(u16, usize)> = Vec::new();
    for &(from, to) in spans {
        if let Some((_, t)) = last_on_plane(d, from, to) {
            match counts.iter_mut().find(|(c, _)| *c == t) {
                Some((_, n)) => *n += 1,
                None => counts.push((t, 1)),
            }
        }
    }
    counts
        .into_iter()
        .filter(|&(_, n)| n >= 2)
        .max_by_key(|&(_, n)| n)
        .map(|(t, _)| t)
}

/// Whether the extrusion of span `d[from..to]` starts on its sketch's
/// plane: its declared start condition's 28 bytes all zero (true) or not
/// (false); else true where its last object of the stream's start tag
/// (`tag`, [`start_tag`]) is laid out so. None where neither is found.
pub fn starts_on_sketch_plane(d: &[u8], from: usize, to: usize, tag: Option<u16>) -> Option<bool> {
    let to = to.min(d.len());
    let declared = (from..to.saturating_sub(FROM_CLASS.len()))
        .find(|&q| d[q..q + FROM_CLASS.len()] == *FROM_CLASS)
        .map(|q| q + FROM_CLASS.len());
    if let Some(q) = declared {
        // A model stream's tree keeps a shorter object: 12 zero bytes,
        // then the next object's tag *(the reported part of 2006's
        // extrusion, which starts on its sketch's plane, mitcad#5441)*.
        let zeros = if super::archive::model_stream(d) {
            12
        } else {
            28
        };
        return Some(d.get(q..q + zeros)?.iter().all(|&b| b == 0));
    }
    let tag = tag?;
    last_on_plane(d, from, to)
        .filter(|&(_, t)| t == tag)
        .map(|_| true)
}

/// A loop of the sketch's curves: each curve and whether it runs from its
/// start to its end along the loop, the loop as a polygon (metres) and its
/// box and signed area (counter-clockwise positive).
#[derive(Debug, Clone)]
struct Loop {
    curves: Vec<(usize, bool)>,
    polygon: Vec<Point>,
    lo: Point,
    hi: Point,
    area: f64,
}

impl Loop {
    fn new(s: &Sketch, curves: Vec<(usize, bool)>) -> Option<Loop> {
        let mut polygon = Vec::new();
        for &(k, forward) in &curves {
            polygon.extend(samples(s, &s.curves[k], forward)?);
        }
        if polygon.len() < 3 {
            return None;
        }
        let mut lo = polygon[0];
        let mut hi = polygon[0];
        for p in &polygon {
            lo = Point {
                x: lo.x.min(p.x),
                y: lo.y.min(p.y),
            };
            hi = Point {
                x: hi.x.max(p.x),
                y: hi.y.max(p.y),
            };
        }
        let n = polygon.len();
        let area = (0..n)
            .map(|i| {
                let (a, b) = (polygon[i], polygon[(i + 1) % n]);
                a.x * b.y - b.x * a.y
            })
            .sum::<f64>()
            / 2.0;
        Some(Loop {
            curves,
            polygon,
            lo,
            hi,
            area,
        })
    }

    /// Whether `p` lies inside the polygon (the even-odd rule).
    fn holds(&self, p: Point) -> bool {
        if p.x < self.lo.x || p.x > self.hi.x || p.y < self.lo.y || p.y > self.hi.y {
            return false;
        }
        let n = self.polygon.len();
        let mut inside = false;
        for i in 0..n {
            let (a, b) = (self.polygon[i], self.polygon[(i + 1) % n]);
            if (a.y > p.y) != (b.y > p.y) {
                let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if p.x < x {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Whether `other` lies inside this loop (they do not cross: one of its
    /// points tells).
    fn contains(&self, other: &Loop) -> bool {
        other.lo.x >= self.lo.x
            && other.hi.x <= self.hi.x
            && other.lo.y >= self.lo.y
            && other.hi.y <= self.hi.y
            && self.holds(other.polygon[0])
    }

    /// Whether this loop's polygon crosses `other`'s.
    fn crosses(&self, other: &Loop) -> bool {
        if other.lo.x > self.hi.x
            || other.hi.x < self.lo.x
            || other.lo.y > self.hi.y
            || other.hi.y < self.lo.y
        {
            return false;
        }
        let side =
            |a: Point, b: Point, p: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        let (n, m) = (self.polygon.len(), other.polygon.len());
        (0..n).any(|i| {
            let (a, b) = (self.polygon[i], self.polygon[(i + 1) % n]);
            (0..m).any(|j| {
                let (c, e) = (other.polygon[j], other.polygon[(j + 1) % m]);
                side(a, b, c) * side(a, b, e) < 0.0 && side(c, e, a) * side(c, e, b) < 0.0
            })
        })
    }

    /// Its curves as profile records (`_f3d_profile_loops`), each whole
    /// (piece 1 of 1), run as an outer loop (counter-clockwise) or a hole
    /// (clockwise): `reversed` where that runs against the curve.
    fn records(&self, outer: bool) -> Vec<Value> {
        self.curves
            .iter()
            .map(|&(k, forward)| {
                let reversed = if (self.area > 0.0) == outer {
                    !forward
                } else {
                    forward
                };
                json!({"id": format!("c{k}"), "primary": k, "secondary": 0,
                       "piece": 1, "pieces": 1, "reversed": reversed})
            })
            .collect()
    }
}

/// A curve's points along it (metres) from its start (or its end, not
/// `forward`), without its last: a line's start, an arc's or circle's
/// points every 5 degrees at most, a spline's at eight a pole.
fn samples(s: &Sketch, c: &Curve, forward: bool) -> Option<Vec<Point>> {
    let at = |i: usize| s.points.get(i).copied();
    let along = |center: Point, from: Point, sweep: f64| -> Vec<Point> {
        let r = (from.x - center.x).hypot(from.y - center.y);
        let a0 = (from.y - center.y).atan2(from.x - center.x);
        let n = ((sweep / (PI / 36.0)).ceil() as usize).max(2);
        (0..n)
            .map(|i| {
                let a = a0 + sweep * i as f64 / n as f64;
                Point {
                    x: center.x + r * a.cos(),
                    y: center.y + r * a.sin(),
                }
            })
            .collect()
    };
    let (mut points, end) = match *c {
        Curve::Line { start, end } => (vec![at(start)?], at(end)?),
        Curve::Arc { start, end, center } => {
            let (a, b, m) = (at(start)?, at(end)?, at(center)?);
            let sweep =
                ((b.y - m.y).atan2(b.x - m.x) - (a.y - m.y).atan2(a.x - m.x)).rem_euclid(TAU);
            (along(m, a, if sweep > 1e-12 { sweep } else { TAU }), b)
        }
        Curve::Circle { center, seam } => {
            let p = at(seam)?;
            let mut points = along(at(center)?, p, TAU);
            if !forward {
                points.push(p);
                points.reverse();
                points.pop();
            }
            return Some(points);
        }
        Curve::Spline { end, index, .. } => {
            let sp = s.splines.get(index)?;
            let n = (8 * sp.poles.len()).clamp(8, 512);
            (
                (0..n).map(|i| sp.point(i as f64 / n as f64)).collect(),
                at(end)?,
            )
        }
    };
    if !forward {
        points.push(end);
        points.reverse();
        points.pop();
    }
    Some(points)
}

/// The sketch's loops: chains of drawn curves (not construction geometry)
/// whose every end meets exactly one other curve's, back to their first
/// curve, and each closed curve alone; and per curve, its loop.
fn loops(s: &Sketch) -> (Vec<Loop>, Vec<Option<usize>>) {
    // Points within a nanometre are one node.
    let mut nodes: HashMap<(i64, i64), usize> = HashMap::new();
    let node: Vec<usize> = s
        .points
        .iter()
        .map(|p| {
            let key = ((p.x * 1e9).round() as i64, (p.y * 1e9).round() as i64);
            let n = nodes.len();
            *nodes.entry(key).or_insert(n)
        })
        .collect();
    let drawn = |k: usize| s.construction.get(k) != Some(&true);
    let ends = |k: usize| -> Option<(usize, usize)> {
        match s.curves[k] {
            Curve::Line { start, end }
            | Curve::Arc { start, end, .. }
            | Curve::Spline { start, end, .. } => Some((*node.get(start)?, *node.get(end)?)),
            Curve::Circle { .. } => None,
        }
    };
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for k in (0..s.curves.len()).filter(|&k| drawn(k)) {
        if let Some((a, b)) = ends(k).filter(|(a, b)| a != b) {
            at.entry(a).or_default().push(k);
            at.entry(b).or_default().push(k);
        }
    }
    let mut out = Vec::new();
    let mut loop_of = vec![None; s.curves.len()];
    let mut seen = vec![false; s.curves.len()];
    for k in (0..s.curves.len()).filter(|&k| drawn(k)) {
        if seen[k] {
            continue;
        }
        seen[k] = true;
        let chain = match ends(k) {
            None => Some(vec![(k, true)]),
            Some((a, b)) if a == b => Some(vec![(k, true)]),
            Some((first, b)) => {
                let mut chain = vec![(k, true)];
                let (mut cur, mut n) = (k, b);
                loop {
                    let here = at.get(&n).map_or(&[][..], Vec::as_slice);
                    let next = match here {
                        [x, y] if *x == cur => *y,
                        [x, y] if *y == cur => *x,
                        _ => break None,
                    };
                    if next == k {
                        break (n == first).then_some(chain);
                    }
                    if seen[next] {
                        break None;
                    }
                    seen[next] = true;
                    let Some((p, q)) = ends(next) else {
                        break None;
                    };
                    let forward = p == n;
                    chain.push((next, forward));
                    (cur, n) = (next, if forward { q } else { p });
                }
            }
        };
        if let Some(l) = chain.and_then(|c| Loop::new(s, c)) {
            for &(c, _) in &l.curves {
                loop_of[c] = Some(out.len());
            }
            out.push(l);
        }
    }
    (out, loop_of)
}

/// The sketch's drawn curves by the segment ids they were read from.
fn curves_by_segment(s: &Sketch) -> HashMap<u32, usize> {
    let mut curve_of: HashMap<u32, usize> = HashMap::new();
    for (k, ids) in s.segment_ids.iter().enumerate() {
        if s.construction.get(k) == Some(&true) {
            continue;
        }
        for &id in ids {
            curve_of.insert(id, k);
        }
    }
    curve_of
}

/// A curve's end points; None for a circle.
fn curve_ends(s: &Sketch, k: usize) -> Option<(Point, Point)> {
    let at = |i: usize| s.points.get(i).copied();
    match s.curves[k] {
        Curve::Line { start, end }
        | Curve::Arc { start, end, .. }
        | Curve::Spline { start, end, .. } => Some((at(start)?, at(end)?)),
        Curve::Circle { .. } => None,
    }
}

/// The regions `chosen` names, each as a face of the sketch's loops: its
/// outer loop and its holes, indices into `all` (see the module docs).
fn faces(
    s: &Sketch,
    all: &[Loop],
    loop_of: &[Option<usize>],
    chosen: &[Vec<Edge>],
) -> Result<Vec<(usize, Vec<usize>)>, String> {
    let curve_of = curves_by_segment(s);
    let curve = |id: u32| -> Result<usize, String> {
        curve_of
            .get(&id)
            .copied()
            .ok_or_else(|| "a region names a curve the sketch no longer has".to_owned())
    };
    let meet = |p: Point, k: usize| {
        curve_ends(s, k).is_some_and(|(a, b)| {
            [a, b]
                .iter()
                .any(|q| (q.x - p.x).abs() < 1e-9 && (q.y - p.y).abs() < 1e-9)
        })
    };
    let mut out = Vec::new();
    for region in chosen {
        // Each edge a whole curve: the curves before and after it meet its
        // ends; the way it runs where they tell (forward along the curve).
        let mut runs: Vec<(usize, Option<bool>)> = Vec::new();
        for e in region {
            let (k, p, n) = (curve(e.own)?, curve(e.prev)?, curve(e.next)?);
            let run = match curve_ends(s, k) {
                None => {
                    if p != k || n != k {
                        return Err("its edges are pieces of the sketch's curves".to_owned());
                    }
                    None
                }
                Some((a, b)) => match (meet(a, p) && meet(b, n), meet(b, p) && meet(a, n)) {
                    (true, false) => Some(true),
                    (false, true) => Some(false),
                    (true, true) => None,
                    (false, false) => {
                        return Err("its edges are pieces of the sketch's curves".to_owned());
                    }
                },
            };
            runs.push((k, run));
        }
        let first = runs.first().ok_or("a region lists no edge")?.0;
        let on = loop_of[first].ok_or("its curves make no loop that only they close")?;
        // The way the listed edges run round that loop: against its own
        // direction where an edge on it runs against the loop's.
        let along = runs
            .iter()
            .filter(|(k, _)| loop_of[*k] == Some(on))
            .find_map(|&(k, run)| {
                let run = run?;
                let (_, forward) = all[on].curves.iter().find(|(c, _)| *c == k)?;
                Some(run == *forward)
            })
            .unwrap_or(all[on].area > 0.0);
        let counter_clockwise = (all[on].area > 0.0) == along;
        let outer = if counter_clockwise {
            on
        } else {
            (0..all.len())
                .filter(|&m| m != on && all[m].contains(&all[on]))
                .min_by(|&a, &b| all[a].area.abs().total_cmp(&all[b].area.abs()))
                .ok_or("its region lies round the outside of the sketch")?
        };
        let inside: Vec<usize> = (0..all.len())
            .filter(|&m| m != outer && all[outer].contains(&all[m]))
            .collect();
        let holes: Vec<usize> = inside
            .iter()
            .copied()
            .filter(|&m| !inside.iter().any(|&n| n != m && all[n].contains(&all[m])))
            .collect();
        if runs
            .iter()
            .any(|(k, _)| loop_of[*k].is_none_or(|l| l != outer && !holes.contains(&l)))
        {
            return Err("its edges lie on loops that bound no one region".to_owned());
        }
        let bounds: Vec<usize> = std::iter::once(outer)
            .chain(holes.iter().copied())
            .collect();
        if bounds
            .iter()
            .enumerate()
            .any(|(i, &a)| bounds[i + 1..].iter().any(|&b| all[a].crosses(&all[b])))
        {
            return Err("its loops cross".to_owned());
        }
        out.push((outer, holes));
    }
    Ok(out)
}

/// A face's profile (`_f3d_profile_loops`): its outer loop and its holes.
fn face_profile(all: &[Loop], outer: usize, holes: &[usize]) -> Value {
    let mut listed = vec![json!({"outer": true, "curves": all[outer].records(true)})];
    listed.extend(
        holes
            .iter()
            .map(|&h| json!({"outer": false, "curves": all[h].records(false)})),
    );
    json!({"loops": listed, "children": []})
}

/// The decoded loops (`_f3d_profile_loops`, `core/import-replay`'s
/// `profiles.rs`) of the regions `chosen` names: per region one profile
/// of its outer loop and its holes, every curve whole (piece 1 of 1). Why
/// not, where a region does not read so (see the module docs).
pub fn profiles(s: &Sketch, chosen: &[Vec<Edge>]) -> Result<Value, String> {
    let (all, loop_of) = loops(s);
    let found = faces(s, &all, &loop_of, chosen)?;
    Ok(Value::Array(
        found
            .iter()
            .map(|(outer, holes)| face_profile(&all, *outer, holes))
            .collect(),
    ))
}

/// A closed chain of the curves `ks` in their order: each curve and
/// whether it runs from its start to its end; None where they do not
/// meet end to end back to the first.
fn closed_chain(s: &Sketch, ks: &[usize]) -> Option<Vec<(usize, bool)>> {
    let near = |a: Point, b: Point| (a.x - b.x).abs() < MEET && (a.y - b.y).abs() < MEET;
    let (&first, rest) = ks.split_first()?;
    let Some((a, b)) = curve_ends(s, first) else {
        // A circle, alone.
        return rest.is_empty().then(|| vec![(first, true)]);
    };
    if rest.is_empty() {
        return near(a, b).then(|| vec![(first, true)]);
    }
    let (c, e) = curve_ends(s, rest[0])?;
    let forward = near(b, c) || near(b, e);
    if !forward && !(near(a, c) || near(a, e)) {
        return None;
    }
    let (start, mut at) = if forward { (a, b) } else { (b, a) };
    let mut out = vec![(first, forward)];
    for &k in rest {
        let (p, q) = curve_ends(s, k)?;
        if near(at, p) {
            out.push((k, true));
            at = q;
        } else if near(at, q) {
            out.push((k, false));
            at = p;
        } else {
            return None;
        }
    }
    near(at, start).then_some(out)
}

/// The decoded loops of the regions the contours `contours` bound
/// (even-odd): per contour that lies inside an even number of the others,
/// one profile of it and the contours directly inside it as its holes,
/// every curve whole. Why not, where a contour names a curve the sketch no
/// longer has or does not close, or two contours cross.
pub fn contour_profiles(s: &Sketch, contours: &[Vec<u32>]) -> Result<Value, String> {
    let curve_of = curves_by_segment(s);
    let mut all = Vec::with_capacity(contours.len());
    for ids in contours {
        let ks = ids
            .iter()
            .map(|id| curve_of.get(id).copied())
            .collect::<Option<Vec<usize>>>()
            .ok_or("a contour names a curve the sketch no longer has")?;
        let curves = closed_chain(s, &ks).ok_or("a contour it lists does not close")?;
        all.push(Loop::new(s, curves).ok_or("a contour it lists does not close")?);
    }
    if all.is_empty() {
        return Err("it lists no contour".to_owned());
    }
    if (0..all.len()).any(|a| (a + 1..all.len()).any(|b| all[a].crosses(&all[b]))) {
        return Err("its contours cross".to_owned());
    }
    let depth: Vec<usize> = (0..all.len())
        .map(|l| {
            (0..all.len())
                .filter(|&m| m != l && all[m].contains(&all[l]))
                .count()
        })
        .collect();
    let profiles = (0..all.len())
        .filter(|&l| depth[l].is_multiple_of(2))
        .map(|l| {
            let holes: Vec<usize> = (0..all.len())
                .filter(|&m| depth[m] == depth[l] + 1 && all[l].contains(&all[m]))
                .collect();
            face_profile(&all, l, &holes)
        })
        .collect();
    Ok(Value::Array(profiles))
}

/// What an extrusion takes of its sketch, as its chooser lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    /// The item detail's key: `_f3d_profile_loops` or
    /// `_profile_region_boxes`.
    pub key: &'static str,
    /// What the chooser listed: `regions`, `boxes` or `contours`.
    pub kind: &'static str,
    pub value: Value,
    /// Boxes: why the regions' edges do not read.
    pub why: Option<String>,
}

/// What an extrusion takes of its sketch `s` as the chooser `chosen` lists
/// it (the design takes only a later use's `regions`, see the module
/// docs). Regions read as faces of the sketch's loops where they do
/// (`_f3d_profile_loops`; the segments they name are the file's own
/// reference, which a box kept since an edit of the sketch need not
/// match), else their boxes (`_profile_region_boxes`: per region its box's
/// centre, the part's space in cm, and its diagonal in cm); contours as
/// the regions they bound (`_f3d_profile_loops`). Why not, where neither
/// reads.
pub fn taken(s: &Sketch, chosen: &Chooser) -> Result<Taken, String> {
    if chosen.regions.is_empty() {
        return contour_profiles(s, &chosen.contours).map(|value| Taken {
            key: "_f3d_profile_loops",
            kind: "contours",
            value,
            why: None,
        });
    }
    let edges: Vec<Vec<Edge>> = chosen.regions.iter().map(|r| r.edges.clone()).collect();
    let why = match profiles(s, &edges) {
        Ok(value) => {
            return Ok(Taken {
                key: "_f3d_profile_loops",
                kind: "regions",
                value,
                why: None,
            });
        }
        Err(why) => why,
    };
    let boxes: Option<Vec<Value>> = chosen
        .regions
        .iter()
        .map(|r| {
            let b = r.bounds?;
            Some(json!({"centre": b.centre.map(|v| v * 100.0), "diagonal": b.diagonal * 100.0}))
        })
        .collect();
    match boxes {
        Some(boxes) => Ok(Taken {
            key: "_profile_region_boxes",
            kind: "boxes",
            value: Value::Array(boxes),
            why: Some(why),
        }),
        None => Err(format!("{why}, and its regions keep no box")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reference of an edge: class tags, the sketch's id 22, a stamp, the
    /// segment's id and `tail` zero bytes.
    fn reference(tag: u16, segment: u32, tail: usize) -> Vec<u8> {
        let mut r = Vec::new();
        r.extend(tag.to_le_bytes());
        r.extend([0, 0]);
        r.extend(0x88b2u16.to_le_bytes());
        r.extend(0x08b4u16.to_le_bytes());
        r.extend(22u32.to_le_bytes());
        r.extend([0x0a, 0x1e, 0x01, 0x64]);
        r.extend(segment.to_le_bytes());
        r.extend(vec![0; tail]);
        r
    }

    /// An edge's body as the sign's cuts keep it: its head of 20 bytes, its
    /// id twice, two zero bytes, its four references and four zero bytes.
    fn edge(prev: u32, next: u32, own: u32) -> Vec<u8> {
        let mut e = vec![1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 6, 3, 0, 0, 0, 0, 0, 0];
        let id = [0x7d, 0xc3, 0x94, 0x25, 0xad, 0x49, 0xb2, 0x54];
        e.extend(id);
        e.extend(id);
        e.extend([0, 0]);
        e.extend(reference(0x88b0, 0, 2));
        e.extend(reference(0x88b5, prev, 4));
        e.extend(reference(0x88be, next, 4));
        e.extend(reference(0x88b5, own, 4));
        e.extend([0; 4]);
        assert_eq!(e.len(), 136);
        e
    }

    /// The first edge of a stream, its first reference writing the object
    /// it refers to in full (a name and the sketch's id among its bytes).
    fn first_edge(prev: u32, next: u32, own: u32) -> Vec<u8> {
        let plain = edge(prev, next, own);
        let mut e = plain[..44].to_vec();
        e.extend([0x45, 0x80, 0x48, 0x00]);
        e.extend(22u32.to_le_bytes());
        e.extend([0xff, 0xfe, 0xff, 3, b'D', 0, b'e', 0, b'f', 0]);
        e.extend([0; 6]);
        e.extend_from_slice(&plain[46..]);
        e
    }

    fn declaration(name: &[u8]) -> Vec<u8> {
        let mut d = vec![0xff, 0xff, 1, 0];
        d.extend((name.len() as u16).to_le_bytes());
        d.extend(name);
        d
    }

    /// A region's box object body (62 bytes): its centre and diagonal.
    fn box_body((centre, diagonal): ([f64; 3], f64)) -> Vec<u8> {
        let mut b = 1u32.to_le_bytes().to_vec();
        for v in centre {
            b.extend(v.to_le_bytes());
        }
        b.extend(diagonal.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend(0x0104u16.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend([0; 16]);
        assert_eq!(b.len(), BOX);
        b
    }

    /// A contour's tail after its segment ids, as the corpus keeps it.
    fn contour_tail(k: u8) -> Vec<u8> {
        let mut t = vec![1, 0, k, 0, 0, 0, 6, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
        t.extend([0xa8, 0, 0, 0, 0x7f, 0, 0, 0, 5, 0, 0, 0, 5, 0, 0, 0]);
        t.extend([0xff, 0xfe, 0xff, 0, 2, 0]);
        t.extend([0; 24]);
        t
    }

    /// A chooser as the corpus keeps it behind its class's declaration:
    /// its regions (each its edges and maybe its box), the first region's
    /// and edge's classes declared, the others' referred to by tags, then
    /// its contours. `first` writes the stream's first edge with an object
    /// in full.
    #[allow(clippy::type_complexity)]
    fn chooser_bytes(
        regions: &[(&[(u32, u32, u32)], Option<([f64; 3], f64)>)],
        contours: &[&[u32]],
        first: bool,
    ) -> Vec<u8> {
        let mut d = vec![0u8; 16];
        d.extend(declaration(CHOOSER_CLASS));
        d.extend((regions.len() as u16).to_le_bytes());
        for (c, (edges, bounds)) in regions.iter().enumerate() {
            if c == 0 {
                d.extend(declaration(CONTOUR_CLASS));
            } else {
                d.extend(0x96cdu16.to_le_bytes());
            }
            d.extend((edges.len() as u16).to_le_bytes());
            for (i, &(p, n, o)) in edges.iter().enumerate() {
                if c == 0 && i == 0 {
                    d.extend(declaration(EDGE_CLASS));
                    d.extend(if first {
                        first_edge(p, n, o)
                    } else {
                        edge(p, n, o)
                    });
                } else {
                    d.extend(0x96cfu16.to_le_bytes());
                    d.extend(edge(p, n, o));
                }
            }
            match bounds {
                Some(b) => {
                    d.extend(1u16.to_le_bytes());
                    d.extend(0x96b1u16.to_le_bytes());
                    d.extend(box_body(*b));
                }
                None => d.extend(0u16.to_le_bytes()),
            }
        }
        let m = contours.len() as u32;
        d.extend(1u32.to_le_bytes());
        d.extend(0x0104u16.to_le_bytes());
        d.extend(m.to_le_bytes());
        d.extend((m + 1).to_le_bytes());
        d.extend(if regions.is_empty() { 1u16 } else { 2u16 }.to_le_bytes());
        if !contours.is_empty() {
            d.extend(declaration(ARRAY_CLASS));
            d.extend((m as u16).to_le_bytes());
            for (k, ids) in contours.iter().enumerate() {
                if k == 0 {
                    d.extend(declaration(CHAIN_CLASS));
                } else {
                    d.extend(0x88aeu16.to_le_bytes());
                }
                d.extend((ids.len() as u16).to_le_bytes());
                for id in *ids {
                    d.extend(id.to_le_bytes());
                }
                d.extend(contour_tail(k as u8));
            }
        }
        d.extend([0u8; 16]);
        d
    }

    fn e(prev: u32, next: u32, own: u32) -> Edge {
        Edge { prev, next, own }
    }

    #[test]
    fn a_chooser_reads_its_regions_their_edges_and_boxes() {
        let square = [(4, 2, 1), (1, 3, 2), (2, 4, 3), (3, 1, 4)];
        let hole = [(8, 6, 5), (5, 7, 6)];
        let other = [(9, 9, 9)];
        let first = [&square[..], &hole[..]].concat();
        for written_in_full in [false, true] {
            let d = chooser_bytes(
                &[(&first, Some(([0.01, 0.02, 0.0], 0.05))), (&other, None)],
                &[],
                written_in_full,
            );
            let read = chooser(&d, 0, d.len(), 22).expect("the chooser reads");
            assert_eq!(read.regions.len(), 2);
            assert_eq!(read.regions[0].edges.len(), 6);
            assert_eq!(read.regions[0].edges[0], e(4, 2, 1));
            assert_eq!(read.regions[0].edges[5], e(5, 7, 6));
            assert_eq!(
                read.regions[0].bounds,
                Some(Bounds {
                    centre: [0.01, 0.02, 0.0],
                    diagonal: 0.05
                })
            );
            assert_eq!(read.regions[1].edges, [e(9, 9, 9)]);
            assert_eq!(read.regions[1].bounds, None);
            assert!(read.contours.is_empty());
            // Another sketch's id names none of its edges.
            assert_eq!(chooser(&d, 0, d.len(), 23), None);
        }
    }

    #[test]
    fn regions_keep_their_reading_where_the_contours_after_them_do_not_read() {
        let square = [(4, 2, 1), (1, 3, 2), (2, 4, 3), (3, 1, 4)];
        // A contour whose tail is laid out otherwise (its last four bytes).
        let broken = |with_region: bool| {
            let regions = if with_region {
                vec![(&square[..], None)]
            } else {
                Vec::new()
            };
            let mut d = chooser_bytes(&regions, &[&[1, 2, 3, 4]], false);
            let tail = d.windows(4).rposition(|w| w == [0xff; 4]).unwrap();
            d[tail..tail + 4].fill(0);
            d
        };
        let d = broken(true);
        let read = chooser(&d, 0, d.len(), 22).expect("the regions read");
        assert_eq!(read.regions.len(), 1);
        assert_eq!(read.regions[0].edges.len(), 4);
        assert!(read.contours.is_empty());
        // Contours alone that do not read: no chooser.
        let d = broken(false);
        assert_eq!(chooser(&d, 0, d.len(), 22), None);
    }

    #[test]
    fn a_chooser_reads_its_contours() {
        let d = chooser_bytes(&[], &[&[1, 2, 3, 4], &[9], &[6, 7, 8, 5]], false);
        let read = chooser(&d, 0, d.len(), 22).expect("the chooser reads");
        assert!(read.regions.is_empty());
        assert_eq!(read.contours, [vec![1, 2, 3, 4], vec![9], vec![6, 7, 8, 5]]);
        // Behind a class tag (a later chooser of the stream) too.
        let at = d
            .windows(CHOOSER_CLASS.len())
            .position(|w| w == CHOOSER_CLASS)
            .unwrap();
        let mut tagged = vec![0u8; 16];
        tagged.extend(0x88aau16.to_le_bytes());
        tagged.extend_from_slice(&d[at + CHOOSER_CLASS.len()..]);
        let read = chooser(&tagged, 0, tagged.len(), 22).expect("the tagged chooser reads");
        assert_eq!(read.contours.len(), 3);
        // A sketch's own list of its chains (two u32 counts, no array) is
        // no chooser.
        let mut own = vec![0u8; 16];
        own.extend(2u32.to_le_bytes());
        own.extend(2u32.to_le_bytes());
        own.extend(declaration(CHAIN_CLASS));
        own.extend(4u16.to_le_bytes());
        for id in [1u32, 2, 3, 4] {
            own.extend(id.to_le_bytes());
        }
        own.extend(contour_tail(0));
        assert_eq!(chooser(&own, 0, own.len(), 22), None);
    }

    /// A sketch of a 100 mm square (curves 0 to 3, segments 1 to 4,
    /// counter-clockwise), a 40 mm square hole in it (curves 4 to 7,
    /// segments 5 to 8, counter-clockwise) and a 10 mm circle inside the
    /// hole (curve 8, segment 9).
    fn nested() -> Sketch {
        let p = |x: f64, y: f64| Point {
            x: x / 1000.0,
            y: y / 1000.0,
        };
        let points = vec![
            p(0.0, 0.0),
            p(100.0, 0.0),
            p(100.0, 100.0),
            p(0.0, 100.0),
            p(30.0, 30.0),
            p(70.0, 30.0),
            p(70.0, 70.0),
            p(30.0, 70.0),
            p(50.0, 50.0),
            p(55.0, 50.0),
        ];
        let line = |start, end| Curve::Line { start, end };
        let curves = vec![
            line(0, 1),
            line(1, 2),
            line(2, 3),
            line(3, 0),
            line(4, 5),
            line(5, 6),
            line(6, 7),
            line(7, 4),
            Curve::Circle { center: 8, seam: 9 },
        ];
        Sketch {
            points,
            construction: vec![false; curves.len()],
            segment_ids: (1..=9).map(|i| vec![i]).collect(),
            curves,
            ..Sketch::default()
        }
    }

    fn loop_curves(profile: &Value) -> Vec<(bool, Vec<u64>)> {
        profile["loops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                (
                    l["outer"].as_bool().unwrap(),
                    l["curves"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|c| c["primary"].as_u64().unwrap())
                        .collect(),
                )
            })
            .collect()
    }

    #[test]
    fn a_region_is_its_outer_loop_and_the_loops_directly_inside() {
        let s = nested();
        // The frame between the squares, its outer boundary listed
        // counter-clockwise and not its hole (a list cut short).
        let frame = [e(4, 2, 1), e(1, 3, 2), e(2, 4, 3), e(3, 1, 4)];
        let read = profiles(&s, &[frame.to_vec()]).expect("the region reads");
        assert_eq!(
            loop_curves(&read[0]),
            [(true, vec![0, 1, 2, 3]), (false, vec![4, 5, 6, 7])]
        );
        // The outer loop runs counter-clockwise along its curves, the hole
        // clockwise, against its curves.
        assert_eq!(read[0]["loops"][0]["curves"][0]["reversed"], false);
        assert_eq!(read[0]["loops"][1]["curves"][0]["reversed"], true);
        // The hole's own region (the square inside it less the circle),
        // listed by its boundary clockwise as the frame's hole: the frame
        // again. Listed counter-clockwise: the inner square and its circle.
        let as_hole = [e(8, 6, 7), e(7, 5, 6)];
        assert_eq!(
            loop_curves(&profiles(&s, &[as_hole.to_vec()]).unwrap()[0]),
            [(true, vec![0, 1, 2, 3]), (false, vec![4, 5, 6, 7])]
        );
        let inner = [e(8, 6, 5), e(5, 7, 6)];
        assert_eq!(
            loop_curves(&profiles(&s, &[inner.to_vec()]).unwrap()[0]),
            [(true, vec![4, 5, 6, 7]), (false, vec![8])]
        );
        // The circle's disc.
        assert_eq!(
            loop_curves(&profiles(&s, &[vec![e(9, 9, 9)]]).unwrap()[0]),
            [(true, vec![8])]
        );
    }

    #[test]
    fn edges_that_are_pieces_of_curves_or_unknown_segments_are_not_read() {
        let s = nested();
        // An edge of the square whose neighbours do not meet its ends.
        assert!(profiles(&s, &[vec![e(5, 7, 1)]]).is_err());
        // A segment the sketch does not have.
        assert!(profiles(&s, &[vec![e(4, 2, 99)]]).is_err());
    }

    fn region(edges: &[Edge], bounds: Option<([f64; 3], f64)>) -> Region {
        Region {
            edges: edges.to_vec(),
            bounds: bounds.map(|(centre, diagonal)| Bounds { centre, diagonal }),
        }
    }

    #[test]
    fn regions_whose_edges_do_not_read_keep_their_boxes() {
        let s = nested();
        let frame = [e(4, 2, 1), e(1, 3, 2), e(2, 4, 3), e(3, 1, 4)];
        // Read as faces where they do, whatever box it keeps (one kept
        // since an edit of the sketch).
        let chosen = Chooser {
            regions: vec![region(&frame, Some(([0.5, 0.05, 0.0], 0.01)))],
            contours: Vec::new(),
        };
        let Taken {
            key,
            kind,
            value,
            why,
        } = taken(&s, &chosen).unwrap();
        assert_eq!((key, kind, why), ("_f3d_profile_loops", "regions", None));
        assert_eq!(value.as_array().unwrap().len(), 1);
        // Edges naming segments the sketch no longer has, or pieces of
        // curves: their boxes (cm).
        let chosen = Chooser {
            regions: vec![
                region(&[e(40, 41, 42)], Some(([0.05, 0.05, 0.0], 0.04))),
                region(&[e(5, 7, 1)], Some(([0.05, 0.05, 0.0], 0.01))),
            ],
            contours: Vec::new(),
        };
        let Taken {
            key,
            kind,
            value,
            why,
        } = taken(&s, &chosen).unwrap();
        assert_eq!((key, kind), ("_profile_region_boxes", "boxes"));
        assert_eq!(
            why.as_deref(),
            Some("a region names a curve the sketch no longer has")
        );
        assert_eq!(
            value,
            json!([
                {"centre": [5.0, 5.0, 0.0], "diagonal": 4.0},
                {"centre": [5.0, 5.0, 0.0], "diagonal": 1.0},
            ])
        );
        // A region without its box: not read.
        let chosen = Chooser {
            regions: vec![region(&[e(40, 41, 42)], None)],
            contours: Vec::new(),
        };
        assert!(taken(&s, &chosen).is_err());
    }

    #[test]
    fn contours_bound_their_regions_even_odd() {
        let s = nested();
        let all = |contours: &[&[u32]]| -> Vec<Vec<(bool, Vec<u64>)>> {
            let chosen = Chooser {
                regions: Vec::new(),
                contours: contours.iter().map(|c| c.to_vec()).collect(),
            };
            let Taken {
                key, kind, value, ..
            } = taken(&s, &chosen).expect("the contours read");
            assert_eq!((key, kind), ("_f3d_profile_loops", "contours"));
            value.as_array().unwrap().iter().map(loop_curves).collect()
        };
        // The outer square alone: its whole inside.
        assert_eq!(all(&[&[1, 2, 3, 4]]), [vec![(true, vec![0, 1, 2, 3])]]);
        // Listed in another order round it, and clockwise.
        assert_eq!(all(&[&[3, 4, 1, 2]]), [vec![(true, vec![2, 3, 0, 1])]]);
        assert_eq!(all(&[&[4, 3, 2, 1]]), [vec![(true, vec![3, 2, 1, 0])]]);
        // Both squares: a frame. All three: the frame and the disc.
        assert_eq!(
            all(&[&[5, 6, 7, 8], &[1, 2, 3, 4]]),
            [vec![(true, vec![0, 1, 2, 3]), (false, vec![4, 5, 6, 7])]]
        );
        assert_eq!(
            all(&[&[1, 2, 3, 4], &[9], &[5, 6, 7, 8]]),
            [
                vec![(true, vec![0, 1, 2, 3]), (false, vec![4, 5, 6, 7])],
                vec![(true, vec![8])],
            ]
        );
        let not = |contours: &[&[u32]]| {
            taken(
                &s,
                &Chooser {
                    regions: Vec::new(),
                    contours: contours.iter().map(|c| c.to_vec()).collect(),
                },
            )
            .is_err()
        };
        // A contour that does not close, or names a segment the sketch
        // does not have.
        assert!(not(&[&[1, 2, 3]]));
        assert!(not(&[&[1, 2, 3, 40]]));
    }

    #[test]
    fn the_start_on_the_sketch_plane_is_read() {
        // Declared: 28 zero bytes, then -1.
        let mut d = vec![0u8; 8];
        d.extend(declaration(FROM_CLASS));
        d.extend([0u8; 28]);
        d.extend(u32::MAX.to_le_bytes());
        assert_eq!(starts_on_sketch_plane(&d, 0, d.len(), None), Some(true));
        // Declared with other bytes: another start.
        let mut other = d.clone();
        other[8 + 6 + FROM_CLASS.len() + 20] = 1;
        assert_eq!(
            starts_on_sketch_plane(&other, 0, other.len(), None),
            Some(false)
        );
        // By the stream's tag, the last object of each extrusion so.
        let mut span = vec![0u8; 8];
        span.extend(0x96c5u16.to_le_bytes());
        span.extend([0u8; 28]);
        span.extend(1u32.to_le_bytes());
        span.extend(0x96c7u16.to_le_bytes());
        let both = [span.clone(), span.clone()].concat();
        let tag = start_tag(&both, &[(0, span.len()), (span.len(), both.len())]);
        assert_eq!(tag, Some(0x96c5));
        assert_eq!(
            starts_on_sketch_plane(&span, 0, span.len(), tag),
            Some(true)
        );
        assert_eq!(
            starts_on_sketch_plane(&span, 0, span.len(), Some(0x96c6)),
            None
        );
    }
}
