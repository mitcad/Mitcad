// SPDX-License-Identifier: MIT
//! A sketch's geometry and placement from its part of the feature stream
//! (mitcad#2930): from its node's name to the next node of the tree.
//!
//! Every sketch entity is a record that starts with a u32 (a number that
//! runs on through the part's sketches; -1 on a sketch's own helper
//! entities), after the u32 that is a segment's id, by which the features'
//! chosen contours name it (`super::contours`, mitcad#5199), and the 17
//! bytes `ff ff <u16 colour> <v> ff×4 <u16 line style> ff ff 00 00 80 bf`; after
//! them a u32, a u16 and three kind words, the third 2 on construction
//! geometry; 31 bytes on, the double 1.0, in newer files 8 zero bytes,
//! then the entity *(seen on the private corpus and NIST's models)*:
//!
//! - a point: a u16 (`1e 00`, `1f 00`, or `12 00`, `16 00`, `1a 00` on
//!   other points: a sketch fillet's corner, helper points), then x and y
//!   (doubles, metres, in the sketch's plane); the points are numbered in
//!   the order of their records, from 0 *(the owner's assemblies of
//!   7.12.2026: three profile parts whose filleted corners keep such
//!   points and a cap; on the corpus 3 such kinds in some 200 parts, the
//!   records counted in each sketch checked giving exactly the points its
//!   segments use; read as no point, the later points' numbers ran
//!   short)*;
//! - a segment: the u16 numbers of its start and end points, a u32 (0 or
//!   1), the double -1.0, then a u32: 0 on a line; on an arc its sense (1
//!   counter-clockwise from start to end, -1 clockwise), the u16 number of
//!   its centre point and `fe ff ff ff`. A circle is an arc whose start
//!   and end are one point (where it starts).
//!
//! A point record of an external reference (the origin projected) holds
//! the reference's objects before its coordinates: its point is found by
//! the double 1.0 and the kind word after them.
//!
//! The placement is the last block before the sketch's end of a u16 kind,
//! two zero bytes, a byte (1: a rotation follows), the rotation (9 doubles,
//! row by row, the sketch's x, y and normal as its columns), the
//! translation t (3 doubles, metres; the plane's origin is −R·t) and the
//! scale 1.0, then `04 00 00 00 ff
//! ff ff ff 00 00 00 00` after up to 4 zero bytes. A sketch on the front
//! plane keeps no rotation.

use super::archive::{f64_at, find, i32_at, u16_at, u32_at};

/// A point of the sketch (metres, sketch coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A curve of the sketch; points by their numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Line {
        start: usize,
        end: usize,
    },
    /// Counter-clockwise from `start` to `end`.
    Arc {
        start: usize,
        end: usize,
        center: usize,
    },
    Circle {
        center: usize,
        /// The point it starts at.
        seam: usize,
    },
    /// A B-spline from `start` to `end`; its curve is the sketch's
    /// `splines[index]`.
    Spline {
        start: usize,
        end: usize,
        index: usize,
    },
}

/// A spline's curve (sketch coordinates, metres): a non-rational B-spline
/// of its degree, knot vector and control points.
#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub poles: Vec<Point>,
}

impl Spline {
    /// Its point at `s` of the way along its parameter range (de Boor).
    pub fn point(&self, s: f64) -> Point {
        let (d, k, p) = (self.degree, &self.knots, &self.poles);
        let (lo, hi) = (k[d], k[p.len()]);
        let t = lo + (hi - lo) * s.clamp(0.0, 1.0);
        // The span: k[i] <= t < k[i + 1], d <= i < poles.
        let mut i = d;
        while i + 1 < p.len() && k[i + 1] <= t {
            i += 1;
        }
        let mut v: Vec<Point> = (0..=d).map(|j| p[i - d + j]).collect();
        for r in 1..=d {
            for j in (r..=d).rev() {
                let a = i - d + j;
                let den = k[a + d + 1 - r] - k[a];
                let w = if den.abs() < 1e-300 {
                    0.0
                } else {
                    (t - k[a]) / den
                };
                v[j] = Point {
                    x: (1.0 - w) * v[j - 1].x + w * v[j].x,
                    y: (1.0 - w) * v[j - 1].y + w * v[j].y,
                };
            }
        }
        v[d]
    }
}

/// The sketch's plane: model = rotation · sketch + origin (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Row by row; its columns are the sketch's x, y and normal.
    pub rotation: [[f64; 3]; 3],
    pub origin: [f64; 3],
}

impl Frame {
    pub fn axis(&self, column: usize) -> [f64; 3] {
        [
            self.rotation[0][column],
            self.rotation[1][column],
            self.rotation[2][column],
        ]
    }
}

/// A sketch as read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sketch {
    pub points: Vec<Point>,
    pub curves: Vec<Curve>,
    pub frame: Option<Frame>,
    /// A sketch on a face whose axes are turned in its plane: the face's
    /// frame without the turn ([`turned_on_face`]), which the stored bodies
    /// may show the sketch lies in instead (mitcad#2930).
    pub unturned: Option<Frame>,
    /// Entity records not read (splines, ellipses, texts, slots' parts
    /// laid out otherwise).
    pub unread: usize,
    /// Segments left out: a point number past the points, or an arc whose
    /// ends are not at one distance from its centre.
    pub inconsistent: usize,
    /// Per curve: whether it is construction geometry (a centre line).
    pub construction: Vec<bool>,
    /// Per curve: a line's place among the sketch's line records, from 1,
    /// by which features refer to it (a handle holds it minus one).
    pub line_ids: Vec<Option<u32>>,
    /// Per curve: the segment ids of the records it was read from (a curve
    /// written twice has two), by which a feature's chosen contours name
    /// it ([`super::contours`], mitcad#5199): the u32 before a record's
    /// number. May be shorter than `curves` (a sketch made by the reader).
    pub segment_ids: Vec<Vec<u32>>,
    /// The splines' curves ([`Curve::Spline`]).
    pub splines: Vec<Spline>,
    /// Its texts ([`super::text`]).
    pub texts: Vec<super::text::Text>,
    /// Per line record in the order the sketch keeps them, from 0: the
    /// curve it was read as; None for a record not read as one (the
    /// sketch's own helper segment, a line projected from a model edge or
    /// another sketch, whose segment follows the reference's objects). A
    /// dimension's or
    /// relation's line handle in a feature stream holds this place
    /// ([`super::dims`], mitcad#5443). Splines count as line records, as
    /// in [`Sketch::line_ids`].
    pub line_places: Vec<Option<usize>>,
    /// The same for the records of circles and arcs: a circle handle in a
    /// feature stream holds this place.
    pub round_places: Vec<Option<usize>>,
    /// Per curve: whether it is a line projected from a reference plane or
    /// axis ([`read_with`], mitcad#5448): construction geometry that stays
    /// where the reference is. May be shorter than `curves`.
    pub projected: Vec<bool>,
}

const ONE: [u8; 8] = [0, 0, 0, 0, 0, 0, 0xf0, 0x3f];

/// The length of an entity record's header: 17 bytes, 13 in a model
/// stream's tree (`older`, [`super::archive::model_stream`]).
fn header_len(older: bool) -> usize {
    if older { 13 } else { 17 }
}

/// Where the entity records' 17-byte headers start in `d[start..end]`:
/// `ff ff <u16 colour> <v> ff×4 <u16 line style> ff ff 00 00 80 bf` (the style
/// `ff ff`, or `04 00` on centre lines). In a model stream's tree (`older`)
/// the header ends before the float -1.0: 13 bytes *(the reported part of
/// 2006, mitcad#5441: every point, line and circle record of its two
/// sketches)*.
fn headers(d: &[u8], start: usize, end: usize, older: bool) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = start;
    let len = header_len(older);
    // The word after `ff ff` is the entity's colour or layer (`1f 00` on
    // most, `07 00` in some parts).
    while let Some(p) = find(&d[..end], &[0xff, 0xff], at) {
        let tail = if older {
            d.get(p + 11..p + 13) == Some(&[0xff, 0xff][..])
        } else {
            d.get(p + 11..p + 17) == Some(&[0xff, 0xff, 0x00, 0x00, 0x80, 0xbf][..])
        };
        if d.get(p + 2).is_some_and(|&b| b != 0xff)
            && d.get(p + 3) == Some(&0x00)
            && d.get(p + 5..p + 9) == Some(&[0xff; 4][..])
            && tail
        {
            out.push(p);
            at = p + len;
        } else {
            at = p + 1;
        }
    }
    out
}

/// Where a point or segment starts in a record of a model stream's tree
/// (after its 13-byte header): 29 bytes on, after `04 00 00 00` and seven
/// zero bytes, without the double 1.0 newer files keep there. Parts saved
/// before 2006 (`_MO_VERSION_1950`) keep one zero byte less there: 28
/// bytes on ([`EARLIER_ENTITY`]).
const OLDER_ENTITY: usize = 29;

/// [`OLDER_ENTITY`] in the records of parts saved before 2006: 28 bytes
/// on, after `04 00 00 00` and six zero bytes *(the corpus's part of
/// `_MO_VERSION_1950`: every point and line record of its sketches,
/// mitcad#5458)*.
const EARLIER_ENTITY: usize = 28;

/// A point of a record in a model stream's tree: the first kind word
/// (`1e 00`, `1f 00`, `12 00`, `16 00`, `1a 00`) after `04 00 00 00` and
/// seven zero bytes (six in parts saved before 2006, [`EARLIER_ENTITY`]),
/// then x and y. The point of an external reference (the origin or a
/// vertex projected) keeps the reference's objects before them, the marker
/// after those *(the reported part of 2006, mitcad#5441; the corpus's part
/// of `_MO_VERSION_1950`, mitcad#5458)*. In parts saved before 2006 the
/// marker is `05 00 00 00` on some points: every point record counts in
/// the numbers the lines and dimensions give their points *(the corpus's
/// part of `_MO_VERSION_1950`: 11 of its 33 points, among them a point
/// between a trapezoid's corners, its lines' ends numbered past it)*.
fn older_point_in(rec: &[u8]) -> Option<Point> {
    const MARK: usize = 4;
    for p in 0..rec.len() {
        if !matches!(rec.get(p..p + MARK), Some([4 | 5, 0, 0, 0])) {
            continue;
        }
        for zeros in [7, 6] {
            let k = p + MARK + zeros;
            if rec
                .get(p + MARK..k)
                .is_some_and(|z| z.iter().all(|&b| b == 0))
                && matches!(
                    rec.get(k..k + 2),
                    Some([0x12 | 0x16 | 0x1a | 0x1e | 0x1f, 0x00])
                )
            {
                let x = f64_at(rec, k + 2)?;
                let y = f64_at(rec, k + 10)?;
                if x.is_finite() && y.is_finite() {
                    return Some(Point { x, y });
                }
            }
        }
    }
    None
}

/// A record's point: after its double 1.0 (and 8 zero bytes in newer
/// files) the kind word `1e 00`, `1f 00`, `12 00`, `16 00` or `1a 00`,
/// then x and y.
fn point_in(rec: &[u8]) -> Option<Point> {
    let mut from = 0;
    while let Some(p) = find(rec, &ONE, from) {
        from = p + 1;
        for gap in [0, 8] {
            let k = p + 8 + gap;
            if gap == 8 && rec.get(p + 8..p + 16) != Some(&[0u8; 8][..]) {
                continue;
            }
            if matches!(
                rec.get(k..k + 2),
                Some([0x12 | 0x16 | 0x1a | 0x1e | 0x1f, 0x00])
            ) {
                let x = f64_at(rec, k + 2)?;
                let y = f64_at(rec, k + 10)?;
                if x.is_finite() && y.is_finite() {
                    return Some(Point { x, y });
                }
            }
        }
    }
    None
}

/// A 3D sketch's points (model coordinates, metres): its entity records
/// are laid out as a sketch's, a point's kind word `0e 00` (or `0f 00`)
/// followed by x, y and z *(the private corpus: the placement points of
/// a part's counterbores and holes on 3D sketches, each on a stored hole's
/// axis)*.
pub fn points_3d(d: &[u8], start: usize, end: usize) -> Vec<[f64; 3]> {
    let heads = headers(d, start, end, false);
    let mut out: Vec<[f64; 3]> = Vec::new();
    for (i, &h) in heads.iter().enumerate() {
        let rec = &d[h..heads.get(i + 1).copied().unwrap_or(end)];
        let mut from = 0;
        while let Some(p) = find(rec, &ONE, from) {
            from = p + 1;
            let point = [0, 8].iter().find_map(|&gap| {
                let k = p + 8 + gap;
                if gap == 8 && rec.get(p + 8..p + 16) != Some(&[0u8; 8][..]) {
                    return None;
                }
                if !matches!(rec.get(k..k + 2), Some([0x0e | 0x0f, 0x00])) {
                    return None;
                }
                let v = [
                    f64_at(rec, k + 2)?,
                    f64_at(rec, k + 10)?,
                    f64_at(rec, k + 18)?,
                ];
                v.iter()
                    .all(|x| x.is_finite() && x.abs() < 1e3)
                    .then_some(v)
            });
            if let Some(v) = point {
                out.push(v);
                break;
            }
        }
    }
    out
}

enum Entity {
    Point(Point),
    Segment {
        start: usize,
        end: usize,
        arc: Option<(i32, usize)>,
        spline: Option<Spline>,
        helper: bool,
    },
    /// A line projected from a reference plane or axis ([`projected`]).
    Projected {
        start: usize,
        end: usize,
    },
    Unread,
}

/// A spline segment's curve: after the segment's -1.0 its kind u32 2, a
/// u16, the list of its fit points' handles, then (after other values) the
/// knot vector as a u32 count and that many non-decreasing doubles, the
/// control points as a u32 count and that many x, y, 0 (metres), the
/// degree being the knots less the control points less one *(the private
/// corpus: the bar outlines' splines, degree 3, 23 knots for 19 control
/// points from 0 to 1, clamped)*.
fn spline_in(rec: &[u8]) -> Option<Spline> {
    for q in 0..rec.len().saturating_sub(8) {
        let Some(k) = u32_at(rec, q).map(|v| v as usize) else {
            continue;
        };
        if !(4..=100_000).contains(&k) || q + 8 + 8 * k > rec.len() {
            continue;
        }
        let Some(knots) = (0..k)
            .map(|i| f64_at(rec, q + 4 + 8 * i).filter(|v| v.is_finite()))
            .collect::<Option<Vec<f64>>>()
        else {
            continue;
        };
        if !knots.windows(2).all(|w| w[1] >= w[0]) || knots[k - 1] <= knots[0] {
            continue;
        }
        let at = q + 4 + 8 * k;
        let Some(p) = u32_at(rec, at).map(|v| v as usize) else {
            continue;
        };
        if p < 2 || p >= k || !(1..=9).contains(&(k - p - 1)) || at + 4 + 24 * p > rec.len() {
            continue;
        }
        let Some(poles) = (0..p)
            .map(|i| {
                let b = at + 4 + 24 * i;
                let (x, y, z) = (f64_at(rec, b)?, f64_at(rec, b + 8)?, f64_at(rec, b + 16)?);
                (x.is_finite() && y.is_finite() && z.abs() < 1e-9).then_some(Point { x, y })
            })
            .collect::<Option<Vec<Point>>>()
        else {
            continue;
        };
        return Some(Spline {
            degree: k - p - 1,
            knots,
            poles,
        });
    }
    None
}

/// A segment at `k` of a record: the u16 numbers of its start and end
/// points, a u32 0 or 1, the double -1.0, then its kind.
fn segment_at(rec: &[u8], k: usize, helper: bool) -> Option<Entity> {
    let flag = u32_at(rec, k + 4);
    if !(matches!(flag, Some(0 | 1)) && f64_at(rec, k + 8) == Some(-1.0)) {
        return None;
    }
    let (a, b) = (u16_at(rec, k)?, u16_at(rec, k + 2)?);
    let arc = (rec.get(k + 22..k + 26) == Some(&[0xfe, 0xff, 0xff, 0xff][..]))
        .then(|| Some((i32_at(rec, k + 16)?, usize::from(u16_at(rec, k + 20)?))))
        .flatten();
    // A spline: its kind 2 where a line keeps 0.
    let spline = (arc.is_none() && u32_at(rec, k + 16) == Some(2))
        .then(|| spline_in(&rec[k + 16..]))
        .flatten();
    Some(Entity::Segment {
        start: usize::from(a),
        end: usize::from(b),
        arc,
        spline,
        helper,
    })
}

/// The segment of a record not read as a point or segment, further on
/// than [`entity`] looks: right after a double 1.0, or after it and 8 zero
/// bytes *(a feature stream's line projected from a plane: its segment
/// after the reference's objects and the plane's name; a construction
/// circle whose 1.0 is 32 bytes on, not 31: NIST's public test models and
/// the private corpus, mitcad#5443)*.
fn segment_further(rec: &[u8]) -> Option<Entity> {
    let mut from = 0;
    while let Some(p) = find(rec, &ONE, from) {
        from = p + 1;
        if let Some(segment) = segment_at(rec, p + 8, false) {
            return Some(segment);
        }
        if rec.get(p + 8..p + 16) == Some(&[0u8; 8][..])
            && let Some(segment) = segment_at(rec, p + 16, false)
        {
            return Some(segment);
        }
    }
    None
}

/// The 11 bytes between a projected record's reference name and its double
/// 1.0: `04 00 00 00` and seven zero bytes, as in every record before its
/// 1.0.
const REFERENCE_TAIL: [u8; 11] = [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// The UTF-16 string (`ff fe ff`, a u8 count of units, the units) that ends
/// at `end` of `rec`.
fn name_ending(rec: &[u8], end: usize) -> Option<String> {
    (1..=255usize).find_map(|len| {
        let q = end.checked_sub(4 + 2 * len)?;
        if rec.get(q..q + 3) != Some(&[0xff, 0xfe, 0xff][..]) || usize::from(rec[q + 3]) != len {
            return None;
        }
        let units: Vec<u16> = rec[q + 4..end]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16(&units).ok()
    })
}

/// A line projected into a feature stream's sketch from a reference: the
/// record keeps the reference's objects, then its name (a plane's or an
/// axis's as the tree names it; `Edge<n>` for a model edge,
/// `Line<n>@<sketch>` for another sketch's line), [`REFERENCE_TAIL`], the
/// double 1.0, in newer files 8 zero bytes, and the segment between the
/// line's two points, which the sketch keeps as points of their own
/// *(NIST's public test model CTC 2: its first sketch's lines from its
/// right and top planes, between (0, -55) and (0, 55) mm and (55, 0) and
/// (-55, 0) mm; on the first 400 parts of the private corpus and NIST's
/// models 58 lines from planes by their default names and the users'
/// (`Plane1`), 2 from reference axes, and some 1,440 lines and arcs from
/// model edges and other sketches' curves; mitcad#5448)*. The reference's
/// name and the segment.
fn projected(rec: &[u8]) -> Option<(String, Entity)> {
    // The reference's objects before the 1.0 take a few hundred bytes (on
    // the records counted below at most 236 for a plane, 1,284 for a
    // silhouette edge): a sketch's last record runs on over the objects
    // after the sketch, which are not looked at.
    const WITHIN: usize = 1024;
    let mut from = 0;
    while let Some(p) = find(&rec[..rec.len().min(WITHIN)], &ONE, from) {
        from = p + 1;
        let Some(mark) = p.checked_sub(REFERENCE_TAIL.len()) else {
            continue;
        };
        if rec[mark..p] != REFERENCE_TAIL {
            continue;
        }
        let Some(name) = name_ending(rec, mark) else {
            continue;
        };
        let segment = segment_at(rec, p + 8, false).or_else(|| {
            (rec.get(p + 8..p + 16) == Some(&[0u8; 8][..]))
                .then(|| segment_at(rec, p + 16, false))
                .flatten()
        });
        if let Some(segment) = segment {
            return Some((name, segment));
        }
    }
    None
}

#[cfg(test)]
fn entity(rec: &[u8], helper: bool) -> Entity {
    entity_in(rec, helper, false)
}

/// [`entity`] of a record of a model stream's tree (`older`): its point
/// or segment 29 bytes on ([`OLDER_ENTITY`]; 28 in parts saved before
/// 2006, [`EARLIER_ENTITY`]), a segment laid out as in newer files (the
/// start and end points' numbers, a u32 0 or 1, -1.0, and an arc's sense
/// and centre), a point by [`older_point_in`].
fn entity_in(rec: &[u8], helper: bool, older: bool) -> Entity {
    if older {
        if let Some(segment) = segment_at(rec, OLDER_ENTITY, helper)
            .or_else(|| segment_at(rec, EARLIER_ENTITY, helper))
        {
            return segment;
        }
        return match older_point_in(rec) {
            Some(p) => Entity::Point(p),
            None => Entity::Unread,
        };
    }
    if rec.get(31..39) == Some(&ONE[..]) {
        let gap = if rec.get(39..47) == Some(&[0u8; 8][..]) {
            8
        } else {
            0
        };
        if let Some(segment) = segment_at(rec, 39 + gap, helper) {
            return segment;
        }
        // Eight zero bytes after the 1.0 are also a segment's own start
        // and end point 0 and its u32 0: a circle about its seam at the
        // sketch's first point, its segment right after the 1.0 (a
        // construction circle, bit 3 of its u32 20 bytes on set) *(the
        // private corpus: such records with the -1.0 at 47, read as not
        // read before; mitcad#5448)*. A segment 8 bytes on keeps no -1.0
        // at 47, so the two never both fit.
        if gap == 8
            && let Some(segment) = segment_at(rec, 39, helper)
        {
            return segment;
        }
    }
    match point_in(rec) {
        Some(p) => Entity::Point(p),
        None => Entity::Unread,
    }
}

/// Whether a record that is no point nor segment holds no geometry: its
/// header's colour word 0 (`ff ff 00 00`) and neither the double 1.0 nor
/// -1.0 in it.
fn no_geometry(header: &[u8], rec: &[u8]) -> bool {
    const MINUS_ONE: [u8; 8] = [0, 0, 0, 0, 0, 0, 0xf0, 0xbf];
    header == [0xff, 0xff, 0x00, 0x00]
        && find(rec, &ONE, 0).is_none()
        && find(rec, &MINUS_ONE, 0).is_none()
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The sketch between its node's name (`start`) and the next node
/// (`end`).
pub fn read(d: &[u8], start: usize, end: usize) -> Sketch {
    read_with(d, start, end, &[])
}

/// [`read`], with the lines projected into a feature stream's sketch from
/// the references named in `references` (the tree's planes and axes) read
/// as construction lines ([`projected`], [`Sketch::projected`]). They take
/// their places among the line records, not among the lines features name
/// by number ([`Sketch::line_ids`]). Lines projected from other references
/// (model edges, other sketches' curves) stay not read (mitcad#5448).
pub fn read_with(d: &[u8], start: usize, end: usize, references: &[String]) -> Sketch {
    let end = end.min(d.len());
    let placed = frame_and_unturned(d, start, end);
    let mut sketch = Sketch {
        frame: placed.map(|(f, _)| f),
        unturned: placed.and_then(|(_, u)| u),
        ..Sketch::default()
    };
    sketch.texts = super::text::texts(d, start, end);
    // A text that reads against its pens (its reading direction, in the
    // sketch's axes, opposite to them) is mirrored *(the private corpus: a
    // branding iron's and a mould insert's lettering)*.
    if let Some(frame) = sketch.frame {
        for t in &mut sketch.texts {
            if let Some(r) = t.reading {
                let along = |c: usize| (0..3).map(|i| r[i] * frame.rotation[i][c]).sum::<f64>();
                let dir = t.direction();
                t.mirrored = along(0) * dir[0] + along(1) * dir[1] < -0.5;
            }
        }
    }
    // A model stream's tree keeps the records of older saves (mitcad#5441).
    let older = super::archive::model_stream(d);
    let len = header_len(older);
    let heads = headers(d, start, end, older);
    let mut segments = Vec::new();
    let mut lines = 0u32;
    for (i, &h) in heads.iter().enumerate() {
        let rec_end = heads.get(i + 1).map_or(end, |&n| n.saturating_sub(4));
        let rec = &d[h + len..rec_end.max(h + len)];
        let helper = h >= 4 && d[h - 4..h] == [0xff; 4];
        // The third kind word 2 marks construction geometry (centre lines)
        // *(seen: the centre lines that revolutions turn about)*; so does
        // bit 3 of the u32 20 bytes on, also on construction lines of
        // other styles (a centre rectangle's diagonals) *(the 151 parts of
        // the lab set: set on all 527 records with the word 2, and on 107
        // others; mitcad#2930)*.
        let construction =
            u16_at(rec, 10) == Some(2) || u32_at(rec, 20).is_some_and(|f| f & 0x8 != 0);
        let mut entity = entity_in(rec, helper, older);
        if !older
            && matches!(entity, Entity::Unread)
            && let Some((
                name,
                Entity::Segment {
                    start,
                    end,
                    arc: None,
                    spline: None,
                    ..
                },
            )) = projected(rec)
            && references.contains(&name)
        {
            entity = Entity::Projected { start, end };
        }
        match entity {
            Entity::Point(p) => sketch.points.push(p),
            Entity::Segment {
                start,
                end,
                arc,
                spline,
                helper,
            } => {
                // Its place among the line or the circle records
                // (`line_places`, `round_places`), filled once its curve is
                // known.
                let places = if arc.is_none() {
                    &mut sketch.line_places
                } else {
                    &mut sketch.round_places
                };
                let place = (arc.is_none(), places.len());
                places.push(None);
                // The sketch's own helper segment (-1) joins no drawn points.
                if !helper {
                    // A line's number: its place among the sketch's line
                    // records, from 1 (the numbers before the records run
                    // on from sketch to sketch).
                    let id = arc.is_none().then(|| {
                        lines += 1;
                        lines
                    });
                    // Its segment id: the u32 before the record's number.
                    let segment = h.checked_sub(8).and_then(|a| u32_at(d, a));
                    segments.push((
                        start,
                        end,
                        arc,
                        spline,
                        id,
                        construction,
                        false,
                        segment,
                        place,
                    ));
                }
            }
            // A line projected from a plane or an axis the tree keeps: a
            // construction line, numbered by none of the lines features
            // name (mitcad#5448).
            Entity::Projected { start, end } => {
                let place = (true, sketch.line_places.len());
                sketch.line_places.push(None);
                let segment = h.checked_sub(8).and_then(|a| u32_at(d, a));
                segments.push((start, end, None, None, None, true, true, segment, place));
            }
            // A record not read whose segment lies further on (a line
            // projected from a model edge or another sketch, after the
            // reference's objects) still takes its place among the line or
            // circle records (mitcad#5443).
            Entity::Unread if !older => {
                if let Some(Entity::Segment { arc, .. }) = segment_further(rec) {
                    if arc.is_none() {
                        sketch.line_places.push(None);
                    } else {
                        sketch.round_places.push(None);
                    }
                }
                if !no_geometry(&d[h..h + 4], rec) {
                    sketch.unread += 1;
                }
            }
            // A record of colour 0 without the doubles every point and
            // segment holds (the 1.0 before a point's place, the -1.0 after
            // a segment's ends) carries no geometry: a handle, two ids and a
            // class tag *(mitcad#2929: 396 such records in 25 parts, their
            // sketches' points numbered right without them)*; no entity. In
            // a model stream's tree a record of colour 0 is none either,
            // whatever it holds: the sketch's own head after its name, and
            // look-alikes among the objects after its records, whose span
            // runs on over its dimensions and plane *(the reported part of
            // 2006, mitcad#5441)*.
            Entity::Unread if older && d[h + 2..h + 4] == [0, 0] => {}
            Entity::Unread if !no_geometry(&d[h..h + 4], rec) => sketch.unread += 1,
            Entity::Unread => {}
        }
    }
    let n = sketch.points.len();
    for (start, end, arc, spline, id, construction, projected, segment, (line, place)) in segments {
        let curve = match (arc, &spline) {
            (None, Some(_)) => Curve::Spline {
                start,
                end,
                index: sketch.splines.len(),
            },
            (None, None) => Curve::Line { start, end },
            (Some((_, center)), _) if start == end => Curve::Circle {
                center,
                seam: start,
            },
            (Some((sense, center)), _) if sense < 0 => Curve::Arc {
                start: end,
                end: start,
                center,
            },
            (Some((_, center)), _) => Curve::Arc { start, end, center },
        };
        let (ok, key) = match curve {
            Curve::Line { start, end } => (start < n && end < n && start != end, curve),
            // Its ends at its curve's ends.
            Curve::Spline { start, end, .. } => (
                start < n
                    && end < n
                    && spline.as_ref().is_some_and(|sp| {
                        let (a, b) = (sp.poles[0], sp.poles[sp.poles.len() - 1]);
                        distance(a, sketch.points[start]) < 1e-7
                            && distance(b, sketch.points[end]) < 1e-7
                    }),
                curve,
            ),
            Curve::Arc { start, end, center } => {
                let ok = start < n && end < n && center < n && {
                    let ra = distance(sketch.points[start], sketch.points[center]);
                    let rb = distance(sketch.points[end], sketch.points[center]);
                    ra > 1e-9 && (ra - rb).abs() <= 1e-7 * ra.max(1.0)
                };
                (ok, curve)
            }
            Curve::Circle { center, seam } => (
                center < n
                    && seam < n
                    && distance(sketch.points[seam], sketch.points[center]) > 1e-9,
                curve,
            ),
        };
        if !ok {
            sketch.inconsistent += 1;
            continue;
        }
        // The same curve written twice (an arc kept in both senses). A
        // drawn curve on a construction one's points bounds profiles all
        // the same: the kept one is drawn *(the private corpus: a bar's
        // outline closed by a line between the ends of a construction line
        // drawn before it; mitcad#2930)*.
        let places = if line {
            &mut sketch.line_places
        } else {
            &mut sketch.round_places
        };
        if let Some(k) = sketch.curves.iter().position(|c| same(c, &key)) {
            places[place] = Some(k);
            if !construction {
                sketch.construction[k] = false;
            }
            // A line drawn on a projected one's points is the sketch's own.
            if !projected {
                sketch.projected[k] = false;
                if sketch.line_ids[k].is_none() {
                    sketch.line_ids[k] = id.filter(|_| matches!(key, Curve::Line { .. }));
                }
            }
            if let (Some(ids), Some(s)) = (sketch.segment_ids.get_mut(k), segment) {
                ids.push(s);
            }
        } else {
            places[place] = Some(sketch.curves.len());
            if let Some(sp) = spline {
                sketch.splines.push(sp);
            }
            sketch.curves.push(key);
            sketch.construction.push(construction);
            sketch.projected.push(projected);
            sketch
                .line_ids
                .push(id.filter(|_| matches!(key, Curve::Line { .. })));
            sketch.segment_ids.push(segment.into_iter().collect());
        }
    }
    sketch
}

fn same(a: &Curve, b: &Curve) -> bool {
    match (a, b) {
        (Curve::Line { start: s, end: e }, Curve::Line { start, end }) => {
            (s, e) == (start, end) || (s, e) == (end, start)
        }
        _ => a == b,
    }
}

/// After the u32's low byte: its other bytes, `ff×4` and `00×4`.
const TRAILER: [u8; 11] = [
    0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00,
];

/// The sketch's placement (see the module docs).
pub fn frame(d: &[u8], start: usize, end: usize) -> Option<Frame> {
    frame_and_unturned(d, start, end).map(|(f, _)| f)
}

/// [`frame`], with the face's frame without the turn for a sketch on a
/// face whose axes are turned ([`turned_on_face`]).
fn frame_and_unturned(d: &[u8], start: usize, end: usize) -> Option<(Frame, Option<Frame>)> {
    let mut found = None;
    let mut at = start;
    // The scale 1.0, up to 4 zero bytes, a u32 1..15, ff×4, 0×4.
    while let Some(p) = find(&d[..end], &ONE, at) {
        at = p + 1;
        let ok = (p + 8..=p + 12).any(|k| {
            d.get(p + 8..k).is_some_and(|z| z.iter().all(|&b| b == 0))
                && d.get(k).is_some_and(|b| (1..=15).contains(b))
                && d.get(k + 1..k + 4) == Some(&TRAILER[..3])
                && d.get(k + 4..k + 12) == Some(&TRAILER[3..11])
        });
        if ok {
            found = Some(p);
        }
    }
    let mut scale = found?;
    if let Some((frame, unturned)) = turned_on_face(d, start, scale) {
        return Some((frame, Some(unturned)));
    }
    // A sketch on a face keeps the face's frame, then `00 01`, up to 4
    // zero bytes, an empty translation and the scale 1.0: the face's frame
    // is the plane *(seen on parts with sketches on their faces)*.
    for extra in 0..=4 {
        let Some(before) = scale.checked_sub(34 + extra) else {
            break;
        };
        if d.get(before + 8..before + 10) == Some(&[0x00, 0x01][..])
            && d.get(before + 10..scale)
                .is_some_and(|z| z.iter().all(|&b| b == 0))
            && d.get(before..before + 8) == Some(&ONE[..])
        {
            scale = before;
            break;
        }
    }
    let t0 = scale.checked_sub(24)?;
    let t = [f64_at(d, t0)?, f64_at(d, t0 + 8)?, f64_at(d, t0 + 16)?];
    if !t.iter().all(|v| v.is_finite()) {
        return None;
    }
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut rotation = None;
    if let Some(r0) = t0.checked_sub(72).filter(|&r| r > start && d[r - 1] == 1) {
        let mut m = [[0.0; 3]; 3];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = f64_at(d, r0 + 8 * (3 * i + j))?;
            }
        }
        if orthonormal(&m) {
            rotation = Some(m);
        }
    }
    let rotation = match rotation {
        Some(m) => m,
        None if d.get(t0.checked_sub(1)?) == Some(&0) => identity,
        None => return None,
    };
    // The plane's origin is -rotation · translation *(the private corpus:
    // every first extrusion on a translated plane whose stored box centre
    // tells, 12 of 12, with and without a rotation)*.
    let origin: [f64; 3] = std::array::from_fn(|i| {
        let v = -(0..3).map(|j| rotation[i][j] * t[j]).sum::<f64>();
        if v == 0.0 { 0.0 } else { v }
    });
    Some((Frame { rotation, origin }, None))
}

/// A 3×3 of doubles row by row at `at`.
fn matrix_at(d: &[u8], at: usize) -> Option<[[f64; 3]; 3]> {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = f64_at(d, at + 8 * (3 * i + j))?;
        }
    }
    Some(m)
}

/// A sketch on a face whose axes are turned in its plane: the face's frame
/// (a rotation and a translation, its scale 1.0), `00 01`, a zero byte, a
/// rotation flag 1, the turn, an empty translation and the last scale
/// (`scale`). The plane is the face's; the sketch's axes are the face's
/// turned (the face's rotation times the turn) *(the private corpus: 112
/// sketches of 241 parts with patterns, the turn half a turn about the
/// normal on 106, a flip on 5, a quarter turn on 1; a counterbore's
/// placement sketch whose centres lie on the stored holes' axes with
/// it)*. With the face's own frame (without the turn).
fn turned_on_face(d: &[u8], start: usize, scale: usize) -> Option<(Frame, Frame)> {
    let before = scale.checked_sub(108)?;
    if before <= start
        || d.get(before..before + 8) != Some(&ONE[..])
        || d.get(before + 8..before + 12) != Some(&[0, 1, 0, 1][..])
        || d.get(before + 84..before + 108)?.iter().any(|&b| b != 0)
    {
        return None;
    }
    let turn = matrix_at(d, before + 12).filter(orthonormal)?;
    let t0 = before.checked_sub(24)?;
    let t = [f64_at(d, t0)?, f64_at(d, t0 + 8)?, f64_at(d, t0 + 16)?];
    if !t.iter().all(|v| v.is_finite()) {
        return None;
    }
    let face = match t0.checked_sub(72).filter(|&r| r > start && d[r - 1] == 1) {
        Some(r0) => matrix_at(d, r0).filter(orthonormal)?,
        None if d.get(t0.checked_sub(1)?) == Some(&0) => {
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        }
        None => return None,
    };
    let rotation: [[f64; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| (0..3).map(|k| face[i][k] * turn[k][j]).sum())
    });
    let origin: [f64; 3] = std::array::from_fn(|i| {
        let v = -(0..3).map(|j| face[i][j] * t[j]).sum::<f64>();
        if v == 0.0 { 0.0 } else { v }
    });
    Some((
        Frame { rotation, origin },
        Frame {
            rotation: face,
            origin,
        },
    ))
}

fn orthonormal(m: &[[f64; 3]; 3]) -> bool {
    let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    (0..3).all(|i| (dot(&m[i], &m[i]) - 1.0).abs() < 1e-9)
        && (0..3).all(|i| (i + 1..3).all(|j| dot(&m[i], &m[j]).abs() < 1e-9))
}

#[cfg(test)]
mod point_tests {
    use super::*;

    /// A point record's tail: the double 1.0, the kind word, x and y.
    fn record(kind: u8, x: f64, y: f64) -> Vec<u8> {
        let mut r = vec![2, 0, 0, 0, 0, 0, 4, 0, 2, 0, 1, 0];
        r.extend([0u8; 19]);
        r.extend(ONE);
        r.extend([kind, 0]);
        r.extend(x.to_le_bytes());
        r.extend(y.to_le_bytes());
        r.extend([0x0b, 0, 0, 0]);
        r
    }

    /// A point record in its place whose later bytes hold a 1.0, two
    /// small numbers, a zero and -1.0 is a point, not a segment.
    #[test]
    fn a_point_record_with_a_later_one_and_minus_one() {
        let mut r = record(0x1e, 0.003, 0.004);
        r.extend([0u8; 40]);
        r.extend(ONE);
        r.extend([0, 0, 1, 0, 0, 0, 0, 0]);
        r.extend((-1.0f64).to_le_bytes());
        r.extend([0u8; 12]);
        assert!(matches!(entity(&r, false), Entity::Point(_)));
    }

    /// The corner point a sketch fillet keeps (kind word `16 00`) is a
    /// point as the others are (mitcad#2930); another kind word is not.
    #[test]
    fn a_fillet_s_corner_point() {
        assert_eq!(
            point_in(&record(0x16, -0.0085, 0.0)),
            Some(Point { x: -0.0085, y: 0.0 })
        );
        assert_eq!(
            point_in(&record(0x1e, 0.001, 0.002)),
            Some(Point { x: 0.001, y: 0.002 })
        );
        assert_eq!(
            point_in(&record(0x1a, 0.002, 0.0064)),
            Some(Point {
                x: 0.002,
                y: 0.0064
            })
        );
        assert_eq!(point_in(&record(0x15, 0.001, 0.002)), None);
    }
}

#[cfg(test)]
mod older_tests {
    use super::*;

    /// A model stream's start (the part's class declared first), so that
    /// the sketch reads its records as a 2006 part lays them out.
    fn model() -> Vec<u8> {
        let mut d = vec![0xff, 0xff, 0x01, 0x00, 0x08, 0x00];
        d.extend_from_slice(b"moPart_c");
        d.extend_from_slice(&[0; 16]);
        d
    }

    /// A record: the segment id and number before it, the 13-byte header
    /// (`colour` its colour word), then its body.
    fn record(d: &mut Vec<u8>, id: u32, number: u32, colour: u8, body: &[u8]) {
        d.extend_from_slice(&id.to_le_bytes());
        d.extend_from_slice(&number.to_le_bytes());
        d.extend_from_slice(&[
            0xff, 0xff, colour, 0x00, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        ]);
        d.extend_from_slice(body);
    }

    /// The 29 bytes before a record's entity.
    fn lead() -> Vec<u8> {
        let mut b = vec![1, 0, 0, 0, 0, 0, 4, 0, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0];
        b.extend_from_slice(&[4, 0, 0, 0]);
        b.extend_from_slice(&[0; 7]);
        b
    }

    fn point(x: f64, y: f64) -> Vec<u8> {
        let mut b = lead();
        b.extend_from_slice(&[0x1e, 0x00]);
        b.extend_from_slice(&x.to_le_bytes());
        b.extend_from_slice(&y.to_le_bytes());
        b.extend_from_slice(&[0; 20]);
        b
    }

    fn segment(a: u16, b: u16, arc: Option<(i32, u16)>) -> Vec<u8> {
        let mut r = lead();
        r.extend_from_slice(&a.to_le_bytes());
        r.extend_from_slice(&b.to_le_bytes());
        r.extend_from_slice(&1u32.to_le_bytes());
        r.extend_from_slice(&(-1.0f64).to_le_bytes());
        match arc {
            Some((sense, centre)) => {
                r.extend_from_slice(&sense.to_le_bytes());
                r.extend_from_slice(&centre.to_le_bytes());
                r.extend_from_slice(&[0xfe, 0xff, 0xff, 0xff]);
            }
            None => r.extend_from_slice(&[0, 0]),
        }
        r.extend_from_slice(&[0; 12]);
        r
    }

    /// A 2006 part's sketch records (mitcad#5441): the sketch's own head
    /// of colour 0, four corner points, the projected origin (its point
    /// after the reference's objects), a helper segment and the square's
    /// four lines; then a circle about a centre.
    #[test]
    fn a_2006_part_s_sketch_records() {
        let mut d = model();
        let start = d.len();
        record(&mut d, 0, 0, 0, &[0; 40]);
        for (k, (x, y)) in [(0.0, 0.0), (0.05, 0.05), (0.0, 0.05), (0.05, 0.0)]
            .into_iter()
            .enumerate()
        {
            record(&mut d, 0, k as u32 + 1, 7, &point(x, y));
        }
        // The origin's projection: the reference's objects, then the point.
        let mut origin = vec![1, 0, 0, 0, 0, 0, 4, 0, 2, 0, 1, 0, 0, 0, 0, 0];
        origin.extend_from_slice(&[0xff, 0xff, 0x01, 0x00, 0x0a, 0x00]);
        origin.extend_from_slice(b"sgExtEnt_c");
        origin.extend_from_slice(&[0x20; 9]);
        origin.extend_from_slice(&[4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x1e, 0]);
        origin.extend_from_slice(&0.0f64.to_le_bytes());
        origin.extend_from_slice(&0.0f64.to_le_bytes());
        origin.extend_from_slice(&[0; 12]);
        record(&mut d, 0, 5, 7, &origin);
        // The sketch's own helper segment (-1 before it).
        record(&mut d, 0, u32::MAX, 7, &segment(0, 1, None));
        for (k, (a, b)) in [(0, 3), (0, 2), (2, 1), (3, 1)].into_iter().enumerate() {
            record(&mut d, k as u32 + 1, k as u32 + 1, 7, &segment(a, b, None));
        }
        let end = d.len();
        let s = read(&d, start, end);
        assert_eq!(s.points.len(), 5, "{s:?}");
        assert_eq!(s.points[1], Point { x: 0.05, y: 0.05 });
        assert_eq!(s.points[4], Point { x: 0.0, y: 0.0 });
        assert_eq!(
            s.curves,
            [
                Curve::Line { start: 0, end: 3 },
                Curve::Line { start: 0, end: 2 },
                Curve::Line { start: 2, end: 1 },
                Curve::Line { start: 3, end: 1 },
            ]
        );
        assert_eq!(s.unread, 0);
        assert_eq!(s.inconsistent, 0);
        assert_eq!(s.segment_ids, [vec![1], vec![2], vec![3], vec![4]]);

        let mut d = model();
        let start = d.len();
        record(&mut d, 0, 0, 0, &[0; 40]);
        record(&mut d, 0, 2, 7, &point(0.025, 0.025));
        record(&mut d, 0, 1, 7, &point(0.035, 0.025));
        record(&mut d, 5, 1, 7, &segment(1, 1, Some((1, 0))));
        let s = read(&d, start, d.len());
        assert_eq!(s.curves, [Curve::Circle { center: 0, seam: 1 }]);
        assert_eq!(s.unread, 0);
        // In a feature stream the same bytes are no records.
        let feature = d[2..].to_vec();
        assert!(read(&feature, start - 2, feature.len()).curves.is_empty());
    }

    /// A record's body as parts saved before 2006 lay it out
    /// (`_MO_VERSION_1950`, mitcad#5458): the entity one byte earlier, 28
    /// bytes on, after six zero bytes.
    fn earlier(body: &[u8]) -> Vec<u8> {
        let mut b = body.to_vec();
        b.remove(OLDER_ENTITY - 1);
        b
    }

    /// The records of a part saved before 2006 (mitcad#5458), laid out as
    /// the corpus's part of `_MO_VERSION_1950` keeps them: a trapezoid's
    /// four corners, a helper point, a vertex projected (its point after
    /// the reference's objects and its name), then its four lines; the
    /// points and lines read as a 2006 part's are. Between its second and
    /// third corner a point no line ends at, its marker `05 00 00 00`: a
    /// point all the same, the lines' ends numbered past it.
    #[test]
    fn the_sketch_records_of_a_part_saved_before_2006() {
        let mut d = model();
        let start = d.len();
        let corners = [(0.0, 0.0), (0.1, 0.0), (0.06, 0.05), (0.03, 0.05)];
        for (k, (x, y)) in corners.into_iter().enumerate() {
            if k == 2 {
                let mut between = earlier(&point(0.05, 0.01));
                between[18] = 5;
                record(&mut d, 0, 20, 7, &between);
            }
            record(&mut d, 0, k as u32 + 1, 7, &earlier(&point(x, y)));
        }
        record(&mut d, 0, u32::MAX, 7, &earlier(&point(0.0, 0.0)));
        let mut vertex = vec![2, 0, 0, 0, 0, 0, 4, 0, 2, 0, 1, 0, 0, 0, 0, 0];
        vertex.extend_from_slice(&[0xff, 0xff, 0x01, 0x00, 0x0a, 0x00]);
        vertex.extend_from_slice(b"sgExtEnt_c");
        vertex.extend_from_slice(&[0x20; 9]);
        vertex.extend_from_slice(&[4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x1e, 0]);
        vertex.extend_from_slice(&0.02f64.to_le_bytes());
        vertex.extend_from_slice(&0.0f64.to_le_bytes());
        vertex.extend_from_slice(&[0; 12]);
        record(&mut d, 0, 6, 7, &vertex);
        for (k, (a, b)) in [(0, 1), (1, 3), (3, 4), (4, 0)].into_iter().enumerate() {
            let number = k as u32 + 7;
            record(
                &mut d,
                k as u32 + 1,
                number,
                7,
                &earlier(&segment(a, b, None)),
            );
        }
        let s = read(&d, start, d.len());
        assert_eq!(s.points.len(), 7, "{s:?}");
        assert_eq!(s.points[2], Point { x: 0.05, y: 0.01 });
        assert_eq!(s.points[3], Point { x: 0.06, y: 0.05 });
        assert_eq!(s.points[6], Point { x: 0.02, y: 0.0 });
        assert_eq!(
            s.curves,
            [
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: 1, end: 3 },
                Curve::Line { start: 3, end: 4 },
                Curve::Line { start: 4, end: 0 },
            ]
        );
        assert_eq!(s.line_ids, [Some(1), Some(2), Some(3), Some(4)]);
        assert_eq!((s.unread, s.inconsistent), (0, 0));
    }
}

#[cfg(test)]
mod spline_tests {
    use super::*;

    /// A spline record's tail: its kind 2, the fit points' list (left out
    /// here), filler, the knots and the control points.
    fn record(knots: &[f64], poles: &[(f64, f64)]) -> Vec<u8> {
        let mut r = vec![2, 0, 0, 0, 4, 0];
        r.extend([0u8; 20]);
        r.extend((knots.len() as u32).to_le_bytes());
        for k in knots {
            r.extend(k.to_le_bytes());
        }
        r.extend((poles.len() as u32).to_le_bytes());
        for &(x, y) in poles {
            for v in [x, y, 0.0] {
                r.extend(v.to_le_bytes());
            }
        }
        r.extend([0u8; 12]);
        r
    }

    #[test]
    fn a_spline_s_curve_from_its_record() {
        // A quadratic Bézier from (0, 0) through the control (1, 2) to
        // (2, 0): its middle at (1, 1).
        let rec = record(
            &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            &[(0.0, 0.0), (1.0, 2.0), (2.0, 0.0)],
        );
        let sp = spline_in(&rec).expect("the spline");
        assert_eq!(sp.degree, 2);
        assert_eq!(sp.poles.len(), 3);
        let m = sp.point(0.5);
        assert!((m.x - 1.0).abs() < 1e-12 && (m.y - 1.0).abs() < 1e-12);
        let e = sp.point(1.0);
        assert!((e.x - 2.0).abs() < 1e-12 && e.y.abs() < 1e-12);
        // A cubic of two spans: the knots tell its degree.
        let rec = record(
            &[0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0],
            &[(0.0, 0.0), (1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (4.0, 0.0)],
        );
        let sp = spline_in(&rec).expect("the cubic");
        assert_eq!(sp.degree, 3);
        let s = sp.point(0.0);
        assert!(s.x.abs() < 1e-12 && s.y.abs() < 1e-12);
    }
}

#[cfg(test)]
mod no_geometry_tests {
    use super::{ONE, no_geometry};

    /// A record of colour word 0 with neither 1.0 nor -1.0 in it holds no
    /// geometry; one with either double, or another colour, may.
    #[test]
    fn a_colour_0_record_without_coordinates() {
        let plain = [0u8, 0, 0, 0, 3, 0, 6, 0, 0, 0, 0, 0];
        assert!(no_geometry(&[0xff, 0xff, 0, 0], &plain));
        assert!(!no_geometry(&[0xff, 0xff, 1, 0], &plain));
        let mut with_one = plain.to_vec();
        with_one.extend(ONE);
        assert!(!no_geometry(&[0xff, 0xff, 0, 0], &with_one));
        let mut with_minus_one = plain.to_vec();
        with_minus_one.extend([0, 0, 0, 0, 0, 0, 0xf0, 0xbf]);
        assert!(!no_geometry(&[0xff, 0xff, 0, 0], &with_minus_one));
    }
}

#[cfg(test)]
mod place_tests {
    use super::*;

    /// A feature stream's record: the segment id and number before it,
    /// its 17-byte header, then its body.
    fn record(d: &mut Vec<u8>, id: u32, number: u32, body: &[u8]) {
        d.extend_from_slice(&id.to_le_bytes());
        d.extend_from_slice(&number.to_le_bytes());
        d.extend_from_slice(&[
            0xff, 0xff, 0x1f, 0x00, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00,
            0x00, 0x80, 0xbf,
        ]);
        d.extend_from_slice(body);
    }

    /// The 31 bytes before a record's double 1.0.
    fn lead() -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0, 0, 0, 4, 0, 2, 0, 1, 0, 0, 0, 0, 0, 0x80, 0xbf];
        b.extend_from_slice(&[0, 0, 4, 0, 0, 0]);
        b.extend_from_slice(&[0; 7]);
        b
    }

    fn point(x: f64, y: f64) -> Vec<u8> {
        let mut b = lead();
        b.extend_from_slice(&ONE);
        b.extend_from_slice(&[0; 8]);
        b.extend_from_slice(&[0x1e, 0x00]);
        b.extend_from_slice(&x.to_le_bytes());
        b.extend_from_slice(&y.to_le_bytes());
        b.extend_from_slice(&[0; 12]);
        b
    }

    /// A segment's start and end points, a u32 1, -1.0 and an arc's sense
    /// and centre.
    fn segment(a: u16, b: u16, arc: Option<(i32, u16)>) -> Vec<u8> {
        let mut r = a.to_le_bytes().to_vec();
        r.extend_from_slice(&b.to_le_bytes());
        r.extend_from_slice(&1u32.to_le_bytes());
        r.extend_from_slice(&(-1.0f64).to_le_bytes());
        match arc {
            Some((sense, centre)) => {
                r.extend_from_slice(&sense.to_le_bytes());
                r.extend_from_slice(&centre.to_le_bytes());
                r.extend_from_slice(&[0xfe, 0xff, 0xff, 0xff]);
            }
            None => r.extend_from_slice(&[0, 0, 0, 0]),
        }
        r.extend_from_slice(&[0; 12]);
        r
    }

    fn drawn(a: u16, b: u16, arc: Option<(i32, u16)>) -> Vec<u8> {
        let mut r = lead();
        r.extend_from_slice(&ONE);
        r.extend_from_slice(&[0; 8]);
        r.extend(segment(a, b, arc));
        r
    }

    /// A feature stream's sketch records (mitcad#5443, mitcad#5448): the
    /// square's corners, two points of a projected axis, a circle's centre
    /// and seam; the sketch's helper segment, the square's bottom, the axis
    /// projected from the plane `P1` (its segment after the reference's
    /// objects and the plane's name), the left side; a construction circle
    /// about the centre through the first point (its segment, points 0 and
    /// 0 and the u32 0, right after its 1.0 where other records keep 8 zero
    /// bytes), then a drawn circle.
    /// The records start at 8.
    fn feature_records() -> Vec<u8> {
        let mut d = vec![0u8; 8];
        for (k, (x, y)) in [
            (0.0, 0.0),
            (0.05, 0.05),
            (0.0, 0.05),
            (0.05, 0.0),
            (0.025, -0.01),
            (0.025, 0.06),
            (0.025, 0.025),
            (0.035, 0.025),
        ]
        .into_iter()
        .enumerate()
        {
            record(&mut d, 0, k as u32 + 1, &point(x, y));
        }
        record(&mut d, 0, u32::MAX, &drawn(0, 1, None));
        record(&mut d, 7, 1, &drawn(0, 3, None));
        let mut projected = lead()[..18].to_vec();
        projected.extend_from_slice(&[0xff, 0xff, 0x01, 0x00, 0x0a, 0x00]);
        projected.extend_from_slice(b"sgExtEnt_c");
        projected.extend_from_slice(&[0; 20]);
        projected.extend_from_slice(&[0xff, 0xfe, 0xff, 0x02, b'P', 0, b'1', 0]);
        projected.extend_from_slice(&REFERENCE_TAIL);
        projected.extend_from_slice(&ONE);
        projected.extend_from_slice(&[0; 8]);
        projected.extend(segment(4, 5, None));
        record(&mut d, 0, 5, &projected);
        record(&mut d, 10, 2, &drawn(0, 2, None));
        // The construction circle (bit 3 of the u32 20 bytes on: `0c`):
        // its 1.0 31 bytes on, then its points 0 and 0, the u32 0, -1.0,
        // its sense and its centre.
        let mut construction = lead()[..18].to_vec();
        construction.extend_from_slice(&[0, 0, 0x0c, 0, 0, 0]);
        construction.extend_from_slice(&[0; 7]);
        construction.extend_from_slice(&ONE);
        construction.extend_from_slice(&[0; 8]);
        construction.extend_from_slice(&(-1.0f64).to_le_bytes());
        construction.extend_from_slice(&1i32.to_le_bytes());
        construction.extend_from_slice(&6u16.to_le_bytes());
        construction.extend_from_slice(&[0xfe, 0xff, 0xff, 0xff]);
        construction.extend_from_slice(&[0; 12]);
        record(&mut d, 18, 4, &construction);
        record(&mut d, 5, 6, &drawn(7, 7, Some((1, 6))));
        d
    }

    /// Without the plane among the references, its projected line is not
    /// read but takes its place among the line records; the construction
    /// circle is read.
    #[test]
    fn records_not_read_take_their_places() {
        let d = feature_records();
        let s = read(&d, 8, d.len());
        assert_eq!(s.points.len(), 8, "{s:?}");
        assert_eq!(
            s.curves,
            [
                Curve::Line { start: 0, end: 3 },
                Curve::Line { start: 0, end: 2 },
                Curve::Circle { center: 6, seam: 0 },
                Curve::Circle { center: 6, seam: 7 },
            ]
        );
        assert_eq!(s.construction, [false, false, true, false]);
        assert_eq!(s.line_places, [None, Some(0), None, Some(1)]);
        assert_eq!(s.round_places, [Some(2), Some(3)]);
        assert_eq!(s.line_ids, [Some(1), Some(2), None, None]);
        assert_eq!(s.unread, 1);
    }

    /// With the plane `P1` among the references (mitcad#5448), its projected
    /// line is a construction line, projected, in its place among the line
    /// records and numbered by none of the lines features name; nothing is
    /// left not read.
    #[test]
    fn a_plane_s_projected_line_is_read() {
        let d = feature_records();
        let s = read_with(&d, 8, d.len(), &["P1".to_owned()]);
        assert_eq!(
            s.curves,
            [
                Curve::Line { start: 0, end: 3 },
                Curve::Line { start: 4, end: 5 },
                Curve::Line { start: 0, end: 2 },
                Curve::Circle { center: 6, seam: 0 },
                Curve::Circle { center: 6, seam: 7 },
            ],
            "{s:?}"
        );
        assert_eq!(s.construction, [false, true, false, true, false]);
        assert_eq!(s.projected, [false, true, false, false, false]);
        assert_eq!(s.line_places, [None, Some(0), Some(1), Some(2)]);
        assert_eq!(s.round_places, [Some(3), Some(4)]);
        assert_eq!(s.line_ids, [Some(1), None, Some(2), None, None]);
        assert_eq!(s.unread, 0);
        // Another reference's line (a model edge's, by another name) stays
        // not read.
        let s = read_with(&d, 8, d.len(), &["Edge1".to_owned()]);
        assert_eq!(s.curves.len(), 4);
        assert_eq!(s.unread, 1);
    }

    /// The reference's name before a projected record's 1.0.
    #[test]
    fn a_projected_record_s_reference_name() {
        let mut rec = vec![0u8; 6];
        rec.extend_from_slice(&[0xff, 0xfe, 0xff, 0x0b]);
        for u in "Right Plane".encode_utf16() {
            rec.extend_from_slice(&u.to_le_bytes());
        }
        rec.extend_from_slice(&REFERENCE_TAIL);
        rec.extend_from_slice(&ONE);
        rec.extend_from_slice(&[0; 8]);
        rec.extend(segment(4, 5, None));
        let (name, segment) = projected(&rec).expect("a projected line");
        assert_eq!(name, "Right Plane");
        assert!(matches!(
            segment,
            Entity::Segment {
                start: 4,
                end: 5,
                arc: None,
                ..
            }
        ));
        // Without the bytes between the name and the 1.0, none.
        let mut other = rec.clone();
        other[6 + 4 + 22] = 5;
        assert!(projected(&other).is_none());
    }
}
