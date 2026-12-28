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
//! contours; every count of contours followed by itself plus one)*. The
//! contours are numbered: M is the last number given (each contour ends with
//! its own), M + 1 the next one, so an array may hold fewer. The contours
//! picked before follow in arrays of their own; the first array is the
//! choice *(NIST's FTC 7: a cut whose arrays list segment 8, then 7, its one
//! wall on the stored bodies named after segment 8; a corpus part's circle
//! before the outline picked first; mitcad#6526)*.
//!
//! **The sketch's own regions.** Before the chooser a sketch keeps a table
//! of its regions, each a region object behind its number, a u32 from
//! 100000 on, and a u16 1 before the number *(3,789 of them in the 1,313
//! parts of the private corpus looked at, 100000 to 100022)*. Its bytes
//! (`a0 86 01 00`) look like a class tag and a count of 1: read as a
//! chooser of one region, the first region of the table was taken for the
//! extrusion's list, whose own chooser comes after it (mitcad#6490). No
//! chooser of the corpus has a u16 1 before its class tag (`region_number`).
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
//! sprocket parts)*. An edge's body holds 20 bytes (a u32,
//! 1 unless a point was picked on the edge, a second u32, a u32 count of
//! pointers, 5 or 4, a u16 and zeros), an 8-byte id written twice, two zero
//! bytes or the object of a picked point, that many pointers and a tail of 4
//! zero bytes, 8 in newer files *(NIST's FTC 7 and FTC 10; mitcad#2930)* or,
//! in the newest seen, `00 00 00 00`, `00 00 00 00`, a u32 7000 and four
//! zero bytes *(one part's six edges, mitcad#7130)*. A pointer is null (two
//! zero bytes) or a reference to a segment of the sketch: a class tag,
//! `00 00`, a class tag, an object reference, the sketch's feature id, a
//! stamp and the segment's id (the u32 before its record's number,
//! `Sketch::segment_ids`), which a zero u32 follows unless it is 0. Four
//! references: the first names segment 0, a null after it where the count is
//! 5; then the segment before the edge along the region's boundary, the one
//! after it and the edge's own. Segment 0 is no curve of the sketch but an
//! edge of the face the sketch lies on, by which the file closes its
//! regions too, so an edge whose own is 0 ends four bytes sooner, and the
//! curve beside it names 0 before or after it *(mitcad#7130: 185 lists of 168
//! parts were not read, most of them for those four bytes; all 1,225 lists
//! of the corpus' parts are now, copies of a part counted once)*. A region
//! leaves such edges out and tells that it had one ([`Region::on_face`]), or
//! a curve that ends on one. A point picked
//! on a closed curve cuts it into pieces, each an edge of its own: the
//! point's object is a class tag, eight `ff`, a u32 count, eight bytes, two
//! doubles, two zero bytes, that many references or object numbers and two
//! u32, the second 0 *(mitcad#7117: a ring's rims)*. The first edge of a
//! stream may write the objects its references refer to in full (a feature
//! with its configuration's name and the file's path among its strings), so
//! there the references are found by the sketch's id and stamp they all
//! share *(the 1044-face sign's three cuts of one sketch, their listed edges
//! all running end to end along the sketch's curves; a mounting plate's cut
//! whose region is trimmed by a circle)*. The edges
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
//! edit of the sketch need not match. Otherwise each region is read by a
//! point inside it (`_profile_region_points`, sketch space, cm;
//! mitcad#5499): an edge is the piece of its curve between where the curve
//! before it and the one after it meet it (crossing it, or ending on it),
//! where no other curve meets it between them and the pair tells the piece
//! and its way alone (a line across a circle that names the circle before
//! and after it does not: either side of it may be the region's); the
//! point lies beside that piece's middle on its left, halfway to the
//! nearest curve there. An edge that names a segment the sketch no longer
//! has (drawn again since the regions were chosen) tells no piece; the
//! region's other edges still may (mitcad#7117). Where no edge of any region
//! tells its piece, their boxes are read (`_profile_region_boxes`: per region
//! its box's centre in the part's space and its diagonal, cm); where only
//! some regions have such an edge, those by their points and the others by
//! their boxes (`_profile_region_points_and_boxes`, mitcad#7117: a bracket
//! whose listed block was drawn longer since, its box the old one's, while
//! its edges are all there). A box the sketch's later edit left stale fits
//! none of its regions, and the replay does not use it. A region that edges
//! of the face the sketch lies on close too is one piece of a region of the
//! sketch: it is given by its point and its box both, the point for the
//! region and the box for the piece of it (mitcad#7130). Where all its curves
//! are closed ones, or two that close each other, nothing tells which side of
//! them it lies on, and its box alone is given.
//!
//! **Contours.** A contour (`moSketchChain_c`) is a u16 count n and n
//! segment ids, a chain of whole curves end to end, then `01 00`, a u16,
//! `00 00`, a u32 1 or 6 and `ff ff ff ff`. They are read as the regions
//! they bound, even-odd: a contour inside another is a hole of it, one
//! inside that an island (a contour that does not close is not read). (A
//! sketch also keeps a list of its own closed chains, headed by two u32
//! counts and no array: no choice.)
//!
//! **What is taken.** The design takes the regions a later use of a
//! shared sketch lists whose edges read as faces of its loops as they are
//! (mitcad#5199). Everything else it reads (a first use's regions and
//! contours, a later use's contours, regions read by points or boxes) goes
//! to the replay to be checked against the stored bodies' material first
//! (`_profile_listed_check`, mitcad#5499; the replay's
//! `features/listed_regions.rs`): taken unchecked, they lost 16 of 41
//! parts that replayed to their stored bodies (mitcad#5200: stale boxes,
//! contours whose regions the stored bodies do not show emptied, and the
//! stored bodies' own choices they turned off). A chooser that lists
//! contours besides regions goes to the replay with both
//! (`regions_and_contours`, mitcad#5733); before, its contours were read
//! and dropped.
//!
//! **The start.** An extrusion's start condition (`moFromEndSpec_c`) is
//! its last object: 28 zero bytes when it starts on its sketch's plane,
//! then a u32 1 or -1 *(the private corpus: 1,180 of about 1,220 declared
//! start conditions begin with the zeros, -1 after them on 972, 1 on 186;
//! the sign's three cuts so, with 1)*. One that starts off its sketch
//! keeps the offset's dimension there and which way it goes
//! ([`super::extents`], mitcad#6526). Other starts keep other bytes, not
//! decoded: the double 1e-5 at offset 20 and a u32 0 at 28 (30 parts' first
//! declared one), a u32 1 at offset 20 (6 parts), `fe ff ff ff` at offset
//! 4 (13 parts) and three others; none of their parts names a start face by
//! which their layout could be told.

use std::collections::{HashMap, HashSet};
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

/// A region a chooser lists: its edges along curves of the sketch, and its
/// box where it keeps one.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub edges: Vec<Edge>,
    pub bounds: Option<Bounds>,
    /// Edges of the face the sketch lies on close it too (left out of
    /// `edges`; mitcad#7130).
    pub on_face: bool,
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
/// The segment id that names no curve of the sketch, but an edge of the face
/// the sketch lies on.
const FACE_EDGE: u32 = 0;
/// The most box objects a region keeps.
const MAX_BOXES: usize = 16;
/// The most references a picked point's object keeps.
const MAX_PICKED: u32 = 64;
/// The number of the first region of a sketch's own table of regions.
const FIRST_REGION_NUMBER: u32 = 100_000;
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

/// What an edge keeps where one of its pointers stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pointer {
    /// None (a zero u16).
    Null,
    /// An object written before, by its number.
    Object,
    /// A reference to a segment of the sketch.
    Segment(u32),
}

/// The pointer at `p` of an edge on the sketch whose feature id is `key`, and
/// where it ends (see the module docs); None where an object is written there
/// in full or otherwise.
fn pointer_at(d: &[u8], p: usize, key: &[u8; 4]) -> Option<(Pointer, usize)> {
    let tag = u16_at(d, p)?;
    if tag == 0 {
        return Some((Pointer::Null, p + 2));
    }
    if tag & 0x8000 == 0 {
        return Some((Pointer::Object, p + 2));
    }
    if tag == 0xffff || u16_at(d, p + 2)? != 0 || d.get(p + 8..p + 12)? != key {
        return None;
    }
    let segment = u32_at(d, p + 16)?;
    // A zero u32 follows a segment's id, nothing the 0 of a face's edge.
    match segment {
        FACE_EDGE => Some((Pointer::Segment(segment), p + 20)),
        _ if u32_at(d, p + 20)? == 0 => Some((Pointer::Segment(segment), p + 24)),
        _ => None,
    }
}

/// Where the object of a point picked on an edge ends that starts at `p` (see
/// the module docs).
fn picked_point_end(d: &[u8], p: usize, key: &[u8; 4]) -> Option<usize> {
    let q = p + head_at(d, p, None)?;
    if d.get(q..q + 8)? != [0xff; 8] {
        return None;
    }
    let count = u32_at(d, q + 8)?;
    if count == 0 || count > MAX_PICKED {
        return None;
    }
    let mut at = q + 38;
    for _ in 0..count {
        match pointer_at(d, at, key)? {
            (Pointer::Null, _) => return None,
            (_, end) => at = end,
        }
    }
    (u32_at(d, at + 4)? == 0).then_some(at + 8)
}

/// An edge whose body starts at `p`, none of its objects written in full: the
/// segments it names and where its last pointer ends.
fn plain_edge_at(d: &[u8], p: usize, key: &[u8; 4]) -> Option<(Edge, usize)> {
    let mut at = match u16_at(d, p + 36)? {
        0 => p + 38,
        _ => picked_point_end(d, p + 36, key)?,
    };
    let count = u32_at(d, p + 8)?;
    if !matches!(count, 4 | 5) {
        return None;
    }
    let mut segments = Vec::with_capacity(4);
    for _ in 0..count {
        let (pointer, end) = pointer_at(d, at, key)?;
        match pointer {
            Pointer::Null => {}
            Pointer::Object => return None,
            Pointer::Segment(id) => segments.push(id),
        }
        at = end;
    }
    let [0, prev, next, own] = segments[..] else {
        return None;
    };
    Some((Edge { prev, next, own }, at))
}

/// An edge whose body starts at `p` on the sketch whose feature id is
/// `key`: the segments it names and where its last pointer ends. Where one of
/// its objects is written in full, its references are the first one naming
/// segment 0 and the next three with the same sketch id and stamp; after a
/// picked point's object (see the module docs) the last such one.
fn edge_at(d: &[u8], p: usize, key: &[u8; 4]) -> Option<(Edge, usize)> {
    if d.get(p + 20..p + 28)? != d.get(p + 28..p + 36)? {
        return None;
    }
    if let Some(plain) = plain_edge_at(d, p, key) {
        return Some(plain);
    }
    let within = |from: usize| &d[..from.saturating_add(EDGE_REACH).min(d.len())];
    // An edge with a point picked on it: an object where others keep two zero
    // bytes, and a group of references of its own before the edge's.
    let pointed = d.get(p + 36..p + 38)? != [0, 0];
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
            if pointed && edge.prev == 0 && (edge.next != 0 || edge.own != 0) {
                // The zeros that end the point's group.
                continue;
            }
            let end = at[3] + if edge.own == FACE_EDGE { 12 } else { 16 };
            return Some((edge, end));
        }
    }
    None
}

/// Where the edge of a region ends whose last pointer ends at `p` (see the
/// module docs): the first of the tails the files keep that the region's next
/// edge or, after its `last` one, its boxes follow.
fn edge_end(d: &[u8], p: usize, last: bool) -> Option<usize> {
    let follows = |q: usize| {
        if last {
            u16_at(d, q).is_some_and(|n| (1..=MAX_BOXES).contains(&usize::from(n)))
                && head_at(d, q + 2, None).is_some()
        } else {
            head_at(d, q, Some(EDGE_CLASS)).is_some()
        }
    };
    let zero = |q: usize| u32_at(d, q) == Some(0);
    if !zero(p) {
        return None;
    }
    if follows(p + 4) {
        Some(p + 4)
    } else if zero(p + 4) && follows(p + 8) {
        Some(p + 8)
    } else if zero(p + 4) && zero(p + 12) && follows(p + 16) {
        Some(p + 16)
    } else if last && u16_at(d, p + 4) == Some(0) {
        // A region that keeps no box.
        Some(p + 4)
    } else {
        None
    }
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
        let mut on_face = false;
        for k in 0..n {
            p += head_at(d, p, Some(EDGE_CLASS))?;
            let (edge, end) = edge_at(d, p, key)?;
            // An edge of the face the sketch lies on is no curve of the
            // sketch (see the module docs).
            on_face |= [edge.prev, edge.next, edge.own].contains(&FACE_EDGE);
            if edge.own != FACE_EDGE {
                edges.push(edge);
            }
            p = edge_end(d, end, k + 1 == n)?;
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
        regions.push(Region {
            edges,
            bounds,
            on_face,
        });
    }
    // Its contours after them; regions read keep their reading where the
    // rest is laid out otherwise (as mitcad#5199 read them).
    match contours_at(d, p, regions.is_empty()) {
        Some(contours) => Some(Chooser { regions, contours }),
        None if !regions.is_empty() => Some(Chooser {
            regions,
            contours: Vec::new(),
        }),
        None => None,
    }
}

/// A chooser's contours, its tail after its regions starting at `p`: a u32
/// 0 or 1, a reference, the last contour's number M, M + 1, a u16 and, where
/// M is not 0, the array of the contours chosen. One of fewer than M is read
/// where the chooser lists contours only (`alone`).
fn contours_at(d: &[u8], mut p: usize, alone: bool) -> Option<Vec<Vec<u32>>> {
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
        let listed = u32::from(u16_at(d, p)?);
        if listed == 0 || listed > contours_count || (listed < contours_count && !alone) {
            return None;
        }
        p += 2;
        for k in 0..listed {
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

/// Whether what looks like a class tag before `c` and a count of 1 at `c`
/// is the number of a region of the sketch's own table of regions (see the
/// module docs): a u16 1, then the number.
fn region_number(d: &[u8], c: usize) -> bool {
    c.checked_sub(4).and_then(|p| u16_at(d, p)) == Some(1)
        && c.checked_sub(2)
            .and_then(|p| u32_at(d, p))
            .and_then(|n| n.checked_sub(FIRST_REGION_NUMBER))
            .is_some_and(|k| (k as usize) < MAX_COUNT)
}

/// The first chooser in `d[from..to]` that lists something, its regions'
/// edges naming the sketch of feature id `sketch`: after a declaration of
/// its class or behind a class tag. None where none is laid out so.
pub fn chooser(d: &[u8], from: usize, to: usize, sketch: u32) -> Option<Chooser> {
    chooser_from(d, from, to, sketch).map(|(_, found)| found)
}

/// Every chooser in `d[from..to]` that lists something for the sketch of
/// feature id `sketch` (see [`chooser`], which takes the first), each with
/// where it starts, a chooser read again from inside itself left out: for
/// the import trace (mitcad#5733), which names what each lists.
pub fn choosers(d: &[u8], from: usize, to: usize, sketch: u32) -> Vec<(usize, Chooser)> {
    let mut found: Vec<(usize, Chooser)> = Vec::new();
    let mut at = from;
    while let Some(c) = (at < to).then(|| chooser_from(d, at, to, sketch)).flatten() {
        at = c.0 + 1;
        if !found.iter().any(|(_, f)| *f == c.1) {
            found.push(c);
        }
    }
    found
}

/// How the last list of a first use's span goes on from its first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Last {
    /// It holds the first's regions, by their edges' own segments, and more.
    Fuller,
    /// It lists other regions, neither holding the other's.
    Other,
}

/// The last chooser in `d[from..to]` (see [`choosers`]) where it lists other
/// regions than the first, and how *(a first use's span can keep more than
/// one list. Of 397 first uses with a list of regions in a sample of 482 of
/// the private corpus' parts 101 kept one list, in 231 the last held the
/// first, in 64 neither held the other and in one both were the same,
/// mitcad#6526; most of those first lists were entries of the sketch's own
/// table of regions, which are no longer read as lists, mitcad#6490)*.
pub fn last_list(d: &[u8], from: usize, to: usize, sketch: u32) -> Option<(Chooser, Last)> {
    let mut all = choosers(d, from, to, sketch);
    let last = all.pop()?.1;
    let first = &all.first()?.1;
    if !(first.contours.is_empty() && last.contours.is_empty()) {
        return None;
    }
    let regions = |c: &Chooser| -> HashSet<Vec<u32>> {
        c.regions
            .iter()
            .map(|r| {
                let mut own: Vec<u32> = r.edges.iter().map(|e| e.own).collect();
                own.sort_unstable();
                own
            })
            .collect()
    };
    let (few, more) = (regions(first), regions(&last));
    if few.len() < more.len() && few.is_subset(&more) {
        Some((last, Last::Fuller))
    } else if !few.is_subset(&more) && !more.is_subset(&few) {
        Some((last, Last::Other))
    } else {
        None
    }
}

/// The first chooser in `d[from..to]` (see [`chooser`]) and where its
/// count of regions lies.
fn chooser_from(d: &[u8], from: usize, to: usize, sketch: u32) -> Option<(usize, Chooser)> {
    let to = to.min(d.len());
    let key = sketch.to_le_bytes();
    for c in from.saturating_add(2)..to {
        let declared = c >= CHOOSER_CLASS.len() + 6
            && d[c - CHOOSER_CLASS.len()..c] == *CHOOSER_CLASS
            && d[c - CHOOSER_CLASS.len() - 6..c - CHOOSER_CLASS.len() - 4] == [0xff, 0xff];
        if !declared {
            let tagged = u16_at(d, c - 2).is_some_and(|t| t & 0x8000 != 0 && t != 0xffff);
            if !tagged || region_number(d, c) || !may_start(d, c) {
                continue;
            }
        }
        if let Some(found) = chooser_at(d, c, &key)
            && !(found.regions.is_empty() && found.contours.is_empty())
        {
            return Some((c, found));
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
        if id == FACE_EDGE {
            return Err("an edge of the face under the sketch bounds a region".to_owned());
        }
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

/// The outlines an extrusion fills of its sketch as polygons: those of the
/// regions it lists where they read as loops of the sketch (`taken`), else,
/// where it lists none, all of the sketch's (mitcad#6526). None at all where
/// its regions read otherwise.
pub fn outlines(s: &Sketch, taken: Option<&Taken>) -> Vec<Vec<Point>> {
    let (all, _) = loops(s);
    let Some(taken) = taken else {
        return all.into_iter().map(|l| l.polygon).collect();
    };
    if taken.key != "_f3d_profile_loops" {
        return Vec::new();
    }
    let listed = taken
        .value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|profile| profile["loops"].as_array())
        .flatten();
    let mut out = Vec::new();
    for l in listed {
        let mut curves: Vec<u64> = l["curves"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["primary"].as_u64())
            .collect();
        curves.sort_unstable();
        let found = all.iter().find(|a| {
            let mut own: Vec<u64> = a.curves.iter().map(|&(k, _)| k as u64).collect();
            own.sort_unstable();
            own == curves
        });
        let Some(found) = found else {
            return Vec::new();
        };
        out.push(found.polygon.clone());
    }
    out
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

/// How near a point lies to a curve (metres) to meet it, in
/// [`region_points`]: beyond the reader's sampling of arcs at one degree
/// (a chord strays 4e-5 of the radius from its arc).
const TOUCH: f64 = 2e-5;

/// A drawn curve as a polyline (metres, from its start to its end; a
/// circle closed back to its seam), with the length along it at each point
/// and its box.
struct Path {
    points: Vec<Point>,
    along: Vec<f64>,
    closed: bool,
    lo: Point,
    hi: Point,
}

impl Path {
    fn new(s: &Sketch, k: usize) -> Option<Path> {
        let at = |i: usize| s.points.get(i).copied();
        let arc = |m: Point, from: Point, sweep: f64| -> Vec<Point> {
            let r = (from.x - m.x).hypot(from.y - m.y);
            let a0 = (from.y - m.y).atan2(from.x - m.x);
            let n = ((sweep / (PI / 180.0)).ceil() as usize).max(4);
            (0..=n)
                .map(|i| {
                    let a = a0 + sweep * i as f64 / n as f64;
                    Point {
                        x: m.x + r * a.cos(),
                        y: m.y + r * a.sin(),
                    }
                })
                .collect()
        };
        let (points, closed) = match *s.curves.get(k)? {
            Curve::Line { start, end } => (vec![at(start)?, at(end)?], false),
            Curve::Arc { start, end, center } => {
                let (a, b, m) = (at(start)?, at(end)?, at(center)?);
                let sweep =
                    ((b.y - m.y).atan2(b.x - m.x) - (a.y - m.y).atan2(a.x - m.x)).rem_euclid(TAU);
                let mut p = arc(m, a, if sweep > 1e-12 { sweep } else { TAU });
                *p.last_mut()? = b;
                (p, false)
            }
            Curve::Circle { center, seam } => {
                let mut p = arc(at(center)?, at(seam)?, TAU);
                *p.last_mut()? = p[0];
                (p, true)
            }
            Curve::Spline { end, index, .. } => {
                let sp = s.splines.get(index)?;
                let n = (16 * sp.poles.len()).clamp(16, 1024);
                let mut p: Vec<Point> = (0..=n).map(|i| sp.point(i as f64 / n as f64)).collect();
                *p.last_mut()? = at(end)?;
                (p, false)
            }
        };
        let mut along = vec![0.0];
        for w in points.windows(2) {
            along.push(along.last()? + (w[1].x - w[0].x).hypot(w[1].y - w[0].y));
        }
        let (mut lo, mut hi) = (points[0], points[0]);
        for p in &points {
            lo = Point {
                x: lo.x.min(p.x),
                y: lo.y.min(p.y),
            };
            hi = Point {
                x: hi.x.max(p.x),
                y: hi.y.max(p.y),
            };
        }
        Some(Path {
            points,
            along,
            closed,
            lo,
            hi,
        })
    }

    fn length(&self) -> f64 {
        self.along.last().copied().unwrap_or(0.0)
    }

    /// Whether the boxes of the two paths, grown by [`TOUCH`], meet.
    fn near(&self, other: &Path) -> bool {
        other.lo.x <= self.hi.x + TOUCH
            && other.hi.x >= self.lo.x - TOUCH
            && other.lo.y <= self.hi.y + TOUCH
            && other.hi.y >= self.lo.y - TOUCH
    }

    /// The length along the path to the point of it nearest to `p`, and how
    /// far `p` lies from it.
    fn nearest(&self, p: Point) -> (f64, f64) {
        let mut best = (0.0, f64::INFINITY);
        for (i, w) in self.points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len2 = dx * dx + dy * dy;
            let u = if len2 > 0.0 {
                (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (a.x + u * dx - p.x).hypot(a.y + u * dy - p.y);
            if d < best.1 {
                best = (self.along[i] + u * (self.along[i + 1] - self.along[i]), d);
            }
        }
        best
    }

    /// The point and the unit direction of the path at length `t` along it.
    fn at(&self, t: f64) -> Option<(Point, Point)> {
        let i = self
            .along
            .windows(2)
            .position(|w| t <= w[1])
            .unwrap_or(self.points.len().checked_sub(2)?);
        let (a, b) = (self.points[i], self.points[i + 1]);
        let len = self.along[i + 1] - self.along[i];
        if len <= 0.0 {
            return None;
        }
        let u = ((t - self.along[i]) / len).clamp(0.0, 1.0);
        Some((
            Point {
                x: a.x + u * (b.x - a.x),
                y: a.y + u * (b.y - a.y),
            },
            Point {
                x: (b.x - a.x) / len,
                y: (b.y - a.y) / len,
            },
        ))
    }

    /// The lengths along this path where `other` meets it: where they
    /// cross, where an end of `other` lies on it and where an end of this
    /// path lies on `other`.
    fn meets(&self, other: &Path) -> Vec<f64> {
        let mut out = Vec::new();
        let side =
            |a: Point, b: Point, p: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        for (i, w) in self.points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let (lo_x, hi_x) = (a.x.min(b.x), a.x.max(b.x));
            let (lo_y, hi_y) = (a.y.min(b.y), a.y.max(b.y));
            for v in other.points.windows(2) {
                let (c, e) = (v[0], v[1]);
                if c.x.max(e.x) < lo_x
                    || c.x.min(e.x) > hi_x
                    || c.y.max(e.y) < lo_y
                    || c.y.min(e.y) > hi_y
                {
                    continue;
                }
                let (s1, s2) = (side(a, b, c), side(a, b, e));
                let (s3, s4) = (side(c, e, a), side(c, e, b));
                // (Through a point of either polyline too: a line through a
                // circle's centre meets it where the circle is sampled. The
                // two segments either side find it once each, one group.)
                if s1 * s2 <= 0.0 && s3 * s4 <= 0.0 && s1 != s2 && s3 != s4 {
                    let u = s3 / (s3 - s4);
                    out.push(self.along[i] + u * (self.along[i + 1] - self.along[i]));
                }
            }
        }
        if !other.closed {
            for p in [
                other.points[0],
                *other.points.last().unwrap_or(&other.points[0]),
            ] {
                let (t, d) = self.nearest(p);
                if d < TOUCH {
                    out.push(t);
                }
            }
        }
        if !self.closed {
            let last = *self.points.last().unwrap_or(&self.points[0]);
            for (p, t) in [(self.points[0], 0.0), (last, self.length())] {
                if other.nearest(p).1 < TOUCH {
                    out.push(t);
                }
            }
        }
        out
    }

    /// The length along the path at which a ray from `from` along `dir`
    /// first crosses it beyond `skip` (how near to `from` a crossing does
    /// not count), and how far along the ray.
    fn ray_hit(&self, from: Point, dir: Point, skip: f64) -> Option<f64> {
        let mut best: Option<f64> = None;
        for w in self.points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let e = Point {
                x: b.x - a.x,
                y: b.y - a.y,
            };
            let det = dir.x * (-e.y) - dir.y * (-e.x);
            if det.abs() < 1e-18 {
                continue;
            }
            let (rx, ry) = (a.x - from.x, a.y - from.y);
            let s = (rx * (-e.y) - ry * (-e.x)) / det;
            let u = (dir.x * ry - dir.y * rx) / det;
            if s > skip && (0.0..=1.0).contains(&u) && best.is_none_or(|b| s < b) {
                best = Some(s);
            }
        }
        best
    }
}

/// A point inside each region `chosen` names, from the first of its edges
/// that tells one (see the module docs): the edge as the piece of its curve
/// between where the curve before it and the one after it meet it, no
/// other curve meeting it between them; the point beside that piece's
/// middle on the region's side (its left), halfway to the nearest curve
/// that side. None for a region none of whose edges tells its piece alone;
/// one that names a curve the sketch no longer has tells none.
pub fn region_points(s: &Sketch, chosen: &[Vec<Edge>]) -> Vec<Option<Point>> {
    let curve_of = curves_by_segment(s);
    let drawn: Vec<usize> = (0..s.curves.len())
        .filter(|&k| s.construction.get(k) != Some(&true))
        .collect();
    let paths: HashMap<usize, Path> = drawn
        .iter()
        .filter_map(|&k| Some((k, Path::new(s, k)?)))
        .collect();
    chosen
        .iter()
        .map(|edges| {
            // (A curve that ends on an edge of the face under the sketch: where
            // on it is not told.)
            let whole = |e: &&Edge| e.prev != FACE_EDGE && e.next != FACE_EDGE;
            edges.iter().filter(whole).find_map(|e| {
                piece_point(
                    &paths,
                    *curve_of.get(&e.own)?,
                    *curve_of.get(&e.prev)?,
                    *curve_of.get(&e.next)?,
                )
            })
        })
        .collect()
}

/// The point beside the piece of curve `k` between where `prev` and `next`
/// meet it ([`region_points`]).
fn piece_point(paths: &HashMap<usize, Path>, k: usize, prev: usize, next: usize) -> Option<Point> {
    if prev == k || next == k {
        return None;
    }
    let own = paths.get(&k)?;
    let length = own.length();
    // Where every other curve meets it, grouped where they meet at one
    // point (a closed curve's end at its start).
    let mut cuts: Vec<(f64, usize)> = paths
        .iter()
        .filter(|&(&c, p)| c != k && own.near(p))
        .flat_map(|(&c, p)| own.meets(p).into_iter().map(move |t| (t, c)))
        .map(|(t, c)| {
            if own.closed && length - t < TOUCH {
                (t - length, c)
            } else {
                (t, c)
            }
        })
        .collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut groups: Vec<(f64, Vec<usize>)> = Vec::new();
    for (t, c) in cuts {
        match groups.last_mut() {
            Some((at, curves)) if t - *at < TOUCH => {
                if !curves.contains(&c) {
                    curves.push(c);
                }
            }
            _ => groups.push((t, vec![c])),
        }
    }
    // A closed curve's groups go round: the last one runs to the first.
    if own.closed && !groups.is_empty() {
        let first = groups[0].clone();
        groups.push((first.0 + length, first.1));
    }
    // The pieces from a meeting of `prev` to one of `next` (forward) or
    // the other way round, nothing meeting the curve between them.
    let mut pieces = Vec::new();
    for w in groups.windows(2) {
        let ((a, from), (b, to)) = (&w[0], &w[1]);
        if b - a < TOUCH {
            continue;
        }
        if from.contains(&prev) && to.contains(&next) {
            pieces.push((*a, *b, true));
        }
        if from.contains(&next) && to.contains(&prev) {
            pieces.push((*a, *b, false));
        }
    }
    let [(a, b, forward)] = pieces[..] else {
        return None;
    };
    let middle = (a + b) / 2.0;
    let (m, d) = own.at(if own.closed {
        middle.rem_euclid(length)
    } else {
        middle
    })?;
    let d = if forward {
        d
    } else {
        Point { x: -d.x, y: -d.y }
    };
    // Its left, the region's side; halfway to the nearest curve there.
    let left = Point { x: -d.y, y: d.x };
    let reach = paths
        .values()
        .filter_map(|p| p.ray_hit(m, left, 1e-9))
        .min_by(f64::total_cmp)?;
    Some(Point {
        x: m.x + left.x * reach / 2.0,
        y: m.y + left.y * reach / 2.0,
    })
}

/// What an extrusion takes of its sketch, as its chooser lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    /// The item detail's key: `_f3d_profile_loops`,
    /// `_profile_region_points`, `_profile_region_boxes` or
    /// `_profile_region_points_and_boxes`.
    pub key: &'static str,
    /// What the chooser listed: `regions` (read as faces of the sketch's
    /// loops), `points` (regions read by a point inside each), `boxes`,
    /// `points_and_boxes` (each region by a `point` inside it or, where its
    /// edges tell none, its box; both where an edge of the face under the
    /// sketch closes it too, mitcad#7130), `contours`, or
    /// `regions_and_contours` (a chooser that lists both, its regions read as
    /// faces and its contours' regions after them,
    /// mitcad#5733).
    pub kind: &'static str,
    pub value: Value,
    /// Points and boxes: why the regions do not read as faces of the
    /// sketch's loops.
    pub why: Option<String>,
}

/// What an extrusion takes of its sketch `s` as the chooser `chosen` lists
/// it (the design takes a later use's `regions` as they are, and has the
/// replay check the others against the stored bodies, see the module
/// docs). Regions read as faces of the sketch's loops where they do
/// (`_f3d_profile_loops`; the segments they name are the file's own
/// reference, which a box kept since an edit of the sketch need not
/// match), else by a point inside each (`_profile_region_points`, sketch
/// space in cm: [`region_points`]; with its box where an edge of the face
/// under the sketch closes the region too), else their boxes
/// (`_profile_region_boxes`: per region its box's centre, the part's space
/// in cm, and its diagonal in cm), or each by the one of the two that it
/// has (`_profile_region_points_and_boxes`); contours as the regions they bound
/// (`_f3d_profile_loops`). Why not, where none reads.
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
    // A region that edges of the face under the sketch close too and whose
    // curves do not tell which way they run: it may lie inside them or
    // around them.
    let untold = |r: &Region| r.on_face && r.edges.iter().all(|e| e.prev == e.next);
    let read = if chosen.regions.iter().any(untold) {
        Err("which side of a closed curve a region lies on is not told".to_owned())
    } else {
        profiles(s, &edges)
    };
    let why = match read {
        // A chooser that lists contours besides its regions (mitcad#5733):
        // the regions they bound too, as one list
        // (`regions_and_contours`), which the replay checks against the stored bodies as
        // it does a first use's regions; the regions alone where the
        // contours do not read.
        Ok(Value::Array(mut regions)) if !chosen.contours.is_empty() => {
            let kind = match contour_profiles(s, &chosen.contours) {
                Ok(Value::Array(more)) => {
                    regions.extend(more);
                    "regions_and_contours"
                }
                _ => "regions",
            };
            return Ok(Taken {
                key: "_f3d_profile_loops",
                kind,
                value: Value::Array(regions),
                why: None,
            });
        }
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
    // Each region by a point inside it, from an edge read as the piece of
    // its curve between where the curves before and after it meet it
    // (mitcad#5499): sketch space, cm.
    let inside: Vec<Option<Value>> = region_points(s, &edges)
        .iter()
        .map(|p| p.map(|p| json!([p.x * 100.0, p.y * 100.0])))
        .collect();
    // A region that edges of the face under the sketch close too is a piece of
    // the sketch's region: its box tells which.
    let piece = |r: &Region| r.on_face && r.bounds.is_some();
    if inside.iter().all(Option::is_some) && !chosen.regions.iter().any(piece) {
        return Ok(Taken {
            key: "_profile_region_points",
            kind: "points",
            value: Value::Array(inside.into_iter().flatten().collect()),
            why: Some(why),
        });
    }
    // Those without such a point by their boxes; all of them where none has
    // one.
    let some_inside = inside.iter().any(Option::is_some);
    let each: Option<Vec<Value>> = chosen
        .regions
        .iter()
        .zip(inside)
        .map(|(r, point)| {
            let boxed = r.bounds.map(
                |b| json!({"centre": b.centre.map(|v| v * 100.0), "diagonal": b.diagonal * 100.0}),
            );
            match (point, boxed) {
                (Some(point), Some(mut both)) if r.on_face => {
                    both["point"] = point;
                    Some(both)
                }
                (Some(point), _) => Some(json!({"point": point})),
                (None, boxed) => boxed,
            }
        })
        .collect();
    match each {
        Some(each) if some_inside => Ok(Taken {
            key: "_profile_region_points_and_boxes",
            kind: "points_and_boxes",
            value: Value::Array(each),
            why: Some(why),
        }),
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

    /// An edge's body as the files keep it: its head of 20 bytes, its id
    /// twice, two zero bytes, `count` pointers (its four references, a null
    /// after the first where there are 5) and four zero bytes. A zero u32
    /// follows a reference to a segment, nothing one to an edge of the face
    /// (0).
    fn counted_edge(count: u8, (prev, next, own): (u32, u32, u32)) -> Vec<u8> {
        let mut e = vec![1, 0, 0, 0, 0, 0, 0, 0];
        e.extend([count, 0, 0, 0, 4, 3, 0, 0, 0, 0, 0, 0]);
        let id = [0x7d, 0xc3, 0x94, 0x25, 0xad, 0x49, 0xb2, 0x54];
        e.extend(id);
        e.extend(id);
        e.extend([0, 0]);
        e.extend(reference(0x88b0, 0, if count == 5 { 2 } else { 0 }));
        for (tag, segment) in [(0x88b5, prev), (0x88be, next), (0x88b5, own)] {
            e.extend(reference(tag, segment, if segment == 0 { 0 } else { 4 }));
        }
        e.extend([0; 4]);
        e
    }

    /// An edge along a curve of the sketch as the sign's cuts keep it.
    fn edge(prev: u32, next: u32, own: u32) -> Vec<u8> {
        let e = counted_edge(5, (prev, next, own));
        assert_eq!(e.len(), 136);
        e
    }

    /// An edge cut out of a closed curve at a point picked on it: the
    /// point's object after its ids and a group of references before its own
    /// (mitcad#7117).
    fn pointed_edge(prev: u32, next: u32, own: u32) -> Vec<u8> {
        let plain = edge(prev, next, own);
        let mut e = plain[..36].to_vec();
        e[0] = 2;
        e.extend(0x8323u16.to_le_bytes());
        e.extend([0xff; 8]);
        e.extend(4u32.to_le_bytes());
        e.extend(12u32.to_le_bytes());
        e.extend([0; 4]);
        e.extend(85.02f64.to_le_bytes());
        e.extend(49.05f64.to_le_bytes());
        e.extend([0, 0]);
        e.extend(reference(0x88b5, own, 4));
        e.extend(reference(0x88b5, own, 4));
        e.extend(reference(0x88b0, 0, 0));
        e.extend(reference(0x88b0, 0, 0));
        e.extend(2u32.to_le_bytes());
        e.extend([0; 4]);
        e.extend_from_slice(&plain[38..]);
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

    /// A ring whose outer rim is cut at two points picked on it
    /// (mitcad#7117): the pieces' own references are read, not those of
    /// their points' groups, and the region's other edges after them.
    #[test]
    fn a_chooser_reads_edges_with_a_picked_point() {
        let mut d = vec![0u8; 16];
        d.extend(declaration(CHOOSER_CLASS));
        d.extend(1u16.to_le_bytes());
        d.extend(declaration(CONTOUR_CLASS));
        d.extend(4u16.to_le_bytes());
        d.extend(declaration(EDGE_CLASS));
        d.extend(edge(10, 10, 10));
        for _ in 0..2 {
            d.extend(0x96cfu16.to_le_bytes());
            d.extend(pointed_edge(15, 15, 15));
        }
        d.extend(0x96cfu16.to_le_bytes());
        d.extend(edge(12, 13, 9));
        d.extend(1u16.to_le_bytes());
        d.extend(0x96b1u16.to_le_bytes());
        d.extend(box_body(([0.0; 3], 0.155)));
        d.extend(1u32.to_le_bytes());
        d.extend(0x0104u16.to_le_bytes());
        d.extend(0u32.to_le_bytes());
        d.extend(1u32.to_le_bytes());
        d.extend(2u16.to_le_bytes());
        d.extend([0u8; 16]);
        let read = chooser(&d, 0, d.len(), 22).expect("the chooser reads");
        assert_eq!(read.regions.len(), 1);
        assert_eq!(
            read.regions[0].edges,
            [e(10, 10, 10), e(15, 15, 15), e(15, 15, 15), e(12, 13, 9)]
        );
        assert!(read.regions[0].bounds.is_some());
    }

    /// The body of a chooser of two regions and no contour after its class:
    /// the first of the edges `first` (bodies without their tails), the
    /// second a triangle of the curves 21 to 23, each edge with `tail` after
    /// it and each region with its box.
    fn listed_with(first: &[Vec<u8>], tail: &[u8]) -> Vec<u8> {
        let triangle: Vec<Vec<u8>> = [(23, 22, 21), (21, 23, 22), (22, 21, 23)]
            .iter()
            .map(|&named| bare(counted_edge(5, named)))
            .collect();
        let mut d = vec![0u8; 16];
        d.extend(declaration(CHOOSER_CLASS));
        d.extend(2u16.to_le_bytes());
        for (c, edges) in [first, &triangle[..]].into_iter().enumerate() {
            if c == 0 {
                d.extend(declaration(CONTOUR_CLASS));
            } else {
                d.extend(0x96cdu16.to_le_bytes());
            }
            d.extend((edges.len() as u16).to_le_bytes());
            for (i, body) in edges.iter().enumerate() {
                if c == 0 && i == 0 {
                    d.extend(declaration(EDGE_CLASS));
                } else {
                    d.extend(0x96cfu16.to_le_bytes());
                }
                d.extend(body);
                d.extend(tail);
            }
            d.extend(1u16.to_le_bytes());
            d.extend(0x96b1u16.to_le_bytes());
            d.extend(box_body(([0.01, 0.02, c as f64], 0.05)));
        }
        d.extend(1u32.to_le_bytes());
        d.extend(0x0104u16.to_le_bytes());
        d.extend(0u32.to_le_bytes());
        d.extend(1u32.to_le_bytes());
        d.extend(2u16.to_le_bytes());
        d.extend([0u8; 16]);
        d
    }

    /// An edge's body without the four zero bytes that end it.
    fn bare(mut e: Vec<u8>) -> Vec<u8> {
        e.truncate(e.len() - 4);
        e
    }

    /// The tails an edge ends with: older files', newer ones' and the
    /// newest seen (mitcad#7130).
    fn tails() -> [Vec<u8>; 3] {
        let mut newest = vec![0; 8];
        newest.extend(7000u32.to_le_bytes());
        newest.extend([0; 4]);
        [vec![0; 4], vec![0; 8], newest]
    }

    /// An edge of the face cut at a point picked on it, the point's object
    /// keeping a reference of its own or the numbers of objects written
    /// before it (mitcad#7130): the edge's own references are read.
    #[test]
    fn a_chooser_reads_edges_of_the_face_with_a_picked_point() {
        let picked = |objects: &[Vec<u8>], count: u8, named: (u32, u32, u32)| {
            let plain = counted_edge(count, named);
            let mut e = plain[..36].to_vec();
            e[0] = 2;
            e.extend(0x8315u16.to_le_bytes());
            e.extend([0xff; 8]);
            e.extend((objects.len() as u32).to_le_bytes());
            e.extend([4, 0, 0, 0, 0, 0, 0, 0]);
            e.extend(12.94f64.to_le_bytes());
            e.extend(50.0f64.to_le_bytes());
            e.extend([0, 0]);
            e.extend(objects.concat());
            e.extend([0; 8]);
            e.extend_from_slice(&plain[38..]);
            bare(e)
        };
        let numbers = |n: u16| -> Vec<Vec<u8>> {
            (0..n)
                .map(|k| (0x01fa + 2 * k).to_le_bytes().to_vec())
                .collect()
        };
        let edges = [
            picked(&[reference(0x82e3, 0, 0)], 4, (0, 0, 0)),
            picked(&numbers(1), 4, (0, 0, 8)),
            picked(&numbers(5), 5, (0, 0, 8)),
            picked(&numbers(5), 4, (0, 8, 0)),
            bare(counted_edge(5, (6, 6, 6))),
        ];
        for tail in tails() {
            let d = listed_with(&edges, &tail);
            let read = chooser(&d, 0, d.len(), 22).expect("the chooser reads");
            assert_eq!(read.regions.len(), 2, "{read:?}");
            assert_eq!(read.regions[0].edges, [e(0, 0, 8), e(0, 0, 8), e(6, 6, 6)]);
            assert!(read.regions[0].on_face);
            assert_eq!(read.regions[1].edges.len(), 3);
        }
    }

    /// A newer file's list (mitcad#2930): eight zero bytes end an edge, and
    /// two entries that name no segment come before the region's curves.
    #[test]
    fn a_newer_file_s_chooser_reads_its_regions() {
        let square = [(4, 2, 1), (1, 3, 2), (2, 4, 3), (3, 1, 4)];
        let bounds = ([0.01, 0.02, 0.0], 0.05);
        let mut d = vec![0u8; 16];
        d.extend(declaration(CHOOSER_CLASS));
        d.extend(2u16.to_le_bytes());
        for c in 0..2 {
            if c == 0 {
                d.extend(declaration(CONTOUR_CLASS));
            } else {
                d.extend(0x96cdu16.to_le_bytes());
            }
            d.extend((square.len() as u16 + 2).to_le_bytes());
            for i in 0..2 {
                if c == 0 && i == 0 {
                    d.extend(declaration(EDGE_CLASS));
                } else {
                    d.extend(0x96cfu16.to_le_bytes());
                }
                let mut none = counted_edge(4, (0, 0, 0));
                none[0] = 2;
                d.extend(none);
                d.extend([0; 4]);
            }
            for &(p, n, o) in &square {
                d.extend(0x96cfu16.to_le_bytes());
                d.extend(edge(p, n, o));
                d.extend([0; 4]);
            }
            d.extend(1u16.to_le_bytes());
            d.extend(0x96b1u16.to_le_bytes());
            d.extend(box_body(bounds));
        }
        d.extend(1u32.to_le_bytes());
        d.extend(0x0104u16.to_le_bytes());
        d.extend(0u32.to_le_bytes());
        d.extend(1u32.to_le_bytes());
        d.extend(2u16.to_le_bytes());
        d.extend([0u8; 16]);
        let read = chooser(&d, 0, d.len(), 22).expect("the chooser reads");
        assert_eq!(read.regions.len(), 2);
        for r in &read.regions {
            assert!(r.on_face);
            assert_eq!(r.edges, square.map(|(p, n, o)| e(p, n, o)));
            assert_eq!(
                r.bounds,
                Some(Bounds {
                    centre: bounds.0,
                    diagonal: bounds.1
                })
            );
        }
        assert!(read.contours.is_empty());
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

    /// A first use's list as it grew (mitcad#2930).
    #[test]
    fn a_last_list_that_holds_the_first_s_regions_and_more_is_the_fuller_one() {
        /// A region's curves, each with its two points.
        type Outline = [(u32, u32, u32)];
        let one = [(4, 2, 1), (1, 3, 2), (2, 4, 3), (3, 1, 4)];
        let two = [(8, 6, 5), (5, 7, 6), (6, 8, 7), (7, 5, 8)];
        let after = |lists: &[&[&Outline]]| {
            let mut d = Vec::new();
            for regions in lists {
                let regions: Vec<_> = regions.iter().map(|r| (*r, None)).collect();
                d.extend(chooser_bytes(&regions, &[], false));
            }
            last_list(&d, 0, d.len(), 22).map(|(c, how)| (c.regions.len(), how))
        };
        assert_eq!(after(&[&[&one], &[&two, &one]]), Some((2, Last::Fuller)));
        // One of other regions (mitcad#6526).
        assert_eq!(after(&[&[&one], &[&two]]), Some((1, Last::Other)));
        // One list or a shorter last one: none.
        assert_eq!(after(&[&[&one]]), None);
        assert_eq!(after(&[&[&two, &one], &[&one]]), None);
    }

    #[test]
    fn a_sketch_s_own_table_of_regions_is_no_chooser() {
        // A bar tip's pocket sketch (mitcad#6490): the sketch's table of its
        // regions, each behind its number, then the cut's chooser of both.
        let square = [(4, 2, 1), (1, 3, 2), (2, 4, 3), (3, 1, 4)];
        let hole = [(8, 6, 5), (5, 7, 6)];
        let numbered = |number: u32, edges: &[(u32, u32, u32)]| {
            let one = chooser_bytes(&[(edges, None)], &[], false);
            let at = one
                .windows(CHOOSER_CLASS.len())
                .position(|w| w == CHOOSER_CLASS)
                .unwrap();
            let mut d = vec![0u8; 20];
            d.extend(1u16.to_le_bytes());
            d.extend(number.to_le_bytes());
            // The region object after the chooser's u16 count.
            d.extend_from_slice(&one[at + CHOOSER_CLASS.len() + 2..]);
            d
        };
        let mut d = numbered(100_000, &square);
        d.extend(numbered(100_001, &hole));
        assert_eq!(chooser(&d, 0, d.len(), 22), None);
        let from = d.len();
        d.extend(chooser_bytes(
            &[(&square[..], None), (&hole[..], None)],
            &[],
            false,
        ));
        let read = chooser(&d, 0, d.len(), 22).expect("the cut's chooser reads");
        assert_eq!(read.regions.len(), 2);
        let all = choosers(&d, 0, d.len(), 22);
        assert_eq!(all.len(), 1, "{all:?}");
        assert!(all[0].0 > from);
        // A chooser of one region behind a class tag that would be such a
        // number, another u16 before it, still reads.
        let mut tagged = numbered(101_841, &square);
        tagged[20..22].copy_from_slice(&11u16.to_le_bytes());
        let read = chooser(&tagged, 0, tagged.len(), 22).expect("the tagged chooser reads");
        assert_eq!(read.regions.len(), 1);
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

    fn region(edges: &[Edge], bounds: Option<([f64; 3], f64)>) -> Region {
        Region {
            edges: edges.to_vec(),
            bounds: bounds.map(|(centre, diagonal)| Bounds { centre, diagonal }),
            on_face: false,
        }
    }

    /// A region that an edge of the face under the sketch closes too.
    fn on_face(region: Region) -> Region {
        Region {
            on_face: true,
            ..region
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

    /// A 100 mm square (curves 0 to 3, segments 1 to 4, counter-clockwise)
    /// split by a line across it at x = 50 mm from below to above it
    /// (curve 4, segment 5), and a circle of 30 mm about (50, 250) mm
    /// (curve 5, segment 6) with a line through its centre (curve 6,
    /// segment 7).
    fn split() -> Sketch {
        let p = |x: f64, y: f64| Point {
            x: x / 1000.0,
            y: y / 1000.0,
        };
        let points = vec![
            p(0.0, 0.0),
            p(100.0, 0.0),
            p(100.0, 100.0),
            p(0.0, 100.0),
            p(50.0, -20.0),
            p(50.0, 120.0),
            p(50.0, 250.0),
            p(80.0, 250.0),
            p(0.0, 250.0),
            p(100.0, 250.0),
        ];
        let line = |start, end| Curve::Line { start, end };
        let curves = vec![
            line(0, 1),
            line(1, 2),
            line(2, 3),
            line(3, 0),
            line(4, 5),
            Curve::Circle { center: 6, seam: 7 },
            line(8, 9),
        ];
        Sketch {
            points,
            construction: vec![false; curves.len()],
            segment_ids: (1..=7).map(|i| vec![i]).collect(),
            curves,
            ..Sketch::default()
        }
    }

    fn near(p: Point, x: f64, y: f64) -> bool {
        (p.x * 1000.0 - x).abs() < 1e-6 && (p.y * 1000.0 - y).abs() < 1e-6
    }

    #[test]
    fn a_region_whose_edges_are_pieces_of_curves_is_read_by_a_point_inside_it() {
        let s = split();
        // The square's left half by the bottom's piece from the left side
        // to the line across: beside its middle, halfway to the top.
        let left = region_points(&s, &[vec![e(4, 5, 1)]])[0].expect("the piece reads");
        assert!(near(left, 25.0, 50.0), "{left:?}");
        // By the line's piece from the bottom up to the top: its left is
        // the left half too, halfway to the left side.
        let up = region_points(&s, &[vec![e(1, 3, 5)]])[0].expect("the piece reads");
        assert!(near(up, 25.0, 50.0), "{up:?}");
        // Down from the top to the bottom: the right half.
        let down = region_points(&s, &[vec![e(3, 1, 5)]])[0].expect("the piece reads");
        assert!(near(down, 75.0, 50.0), "{down:?}");
        // The right side whole, between the bottom and the top: the right
        // half, halfway to the line across.
        let right = region_points(&s, &[vec![e(1, 3, 2)]])[0].expect("the side reads");
        assert!(near(right, 75.0, 50.0), "{right:?}");
        // As the chooser's regions: by their points (cm), the edges not
        // being whole curves.
        let chosen = Chooser {
            regions: vec![region(&[e(4, 5, 1)], None), region(&[e(3, 1, 5)], None)],
            contours: Vec::new(),
        };
        let t = taken(&s, &chosen).expect("the regions read");
        assert_eq!((t.key, t.kind), ("_profile_region_points", "points"));
        let points = t.value.as_array().unwrap();
        assert_eq!(points.len(), 2);
        let cm = |p: &Value, x: f64, y: f64| {
            (p[0].as_f64().unwrap() - x).abs() < 1e-7 && (p[1].as_f64().unwrap() - y).abs() < 1e-7
        };
        assert!(cm(&points[0], 2.5, 5.0), "{points:?}");
        assert!(cm(&points[1], 7.5, 5.0), "{points:?}");
    }

    #[test]
    fn regions_are_read_by_their_points_or_their_boxes_each() {
        let s = split();
        // The left half, one of its edges naming a curve drawn again since:
        // another of its edges tells its point. A half disc, whose edges tell
        // none, by its box (mitcad#7117).
        let half_disc = ([0.05, 0.265, 0.0], 0.067);
        let chosen = Chooser {
            regions: vec![
                region(&[e(4, 5, 99), e(4, 5, 1)], Some(([0.0; 3], 1.0))),
                region(&[e(6, 6, 7), e(7, 7, 6)], Some(half_disc)),
            ],
            contours: Vec::new(),
        };
        let t = taken(&s, &chosen).expect("the regions read");
        assert_eq!(
            (t.key, t.kind),
            ("_profile_region_points_and_boxes", "points_and_boxes")
        );
        let each = t.value.as_array().unwrap();
        assert_eq!(each.len(), 2);
        let point = &each[0]["point"];
        assert!((point[0].as_f64().unwrap() - 2.5).abs() < 1e-7, "{point}");
        assert!((point[1].as_f64().unwrap() - 5.0).abs() < 1e-7, "{point}");
        assert!(each[0]["centre"].is_null() && each[1]["point"].is_null());
        assert!((each[1]["diagonal"].as_f64().unwrap() - 6.7).abs() < 1e-9);
        // One with neither: the list does not read.
        let chosen = Chooser {
            regions: vec![region(&[e(4, 5, 1)], None), region(&[e(6, 6, 7)], None)],
            contours: Vec::new(),
        };
        assert!(taken(&s, &chosen).is_err());
    }

    /// A region that edges of the face under the sketch close too is a piece
    /// of the sketch's region (mitcad#7130): given by the point its other
    /// edges tell and by its box, by the box alone where they tell none.
    #[test]
    fn a_region_the_face_closes_too_gives_its_point_and_its_box() {
        let s = split();
        let left = ([0.03, 0.05, 0.0], 0.107);
        let disc = ([0.05, 0.25, 0.0], 0.085);
        let edges = [e(5, 0, 3), e(4, 5, 1), e(0, 4, 2)];
        let read = |regions: Vec<Region>| {
            let t = taken(
                &s,
                &Chooser {
                    regions,
                    contours: Vec::new(),
                },
            )
            .expect("the regions read");
            (t.kind, t.why, t.value.as_array().unwrap().clone())
        };
        let (kind, why, each) = read(vec![
            on_face(region(&edges, Some(left))),
            region(&[e(3, 1, 5)], Some(left)),
            on_face(region(&[e(6, 6, 6)], Some(disc))),
        ]);
        assert_eq!(kind, "points_and_boxes");
        assert_eq!(
            why.as_deref(),
            Some("which side of a closed curve a region lies on is not told")
        );
        let about = |v: &Value, x: f64| (v.as_f64().unwrap() - x).abs() < 1e-7;
        assert!(about(&each[0]["point"][0], 2.5), "{each:?}");
        assert!(about(&each[0]["point"][1], 5.0), "{each:?}");
        assert!(about(&each[0]["centre"][0], 3.0), "{each:?}");
        assert!(about(&each[0]["diagonal"], 10.7), "{each:?}");
        assert!(each[1]["diagonal"].is_null() && about(&each[1]["point"][0], 7.5));
        assert!(each[2]["point"].is_null() && about(&each[2]["diagonal"], 8.5));
        // Without the disc the cause is the face's edge; a region without a
        // box by its point alone.
        let (kind, why, each) = read(vec![on_face(region(&edges, None))]);
        assert_eq!((kind, each.len()), ("points", 1));
        assert_eq!(
            why.as_deref(),
            Some("an edge of the face under the sketch bounds a region")
        );
        // Curves that tell their loop and the way round it read as before
        // (NIST's FTC 10, mitcad#2930).
        let frame = [e(4, 2, 1), e(1, 3, 2), e(2, 4, 3), e(3, 1, 4)];
        let chosen = Chooser {
            regions: vec![on_face(region(&frame, Some(left)))],
            contours: Vec::new(),
        };
        assert_eq!(taken(&nested(), &chosen).unwrap().kind, "regions");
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
