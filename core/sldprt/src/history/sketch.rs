// SPDX-License-Identifier: MIT
//! A sketch's geometry and placement from its part of the feature stream
//! (mitcad#2930): from its node's name to the next node of the tree.
//!
//! Every sketch entity is a record that starts with a u32 (a number that
//! runs on through the part's sketches; -1 on a sketch's own helper
//! entities) and the 17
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
    /// The splines' curves ([`Curve::Spline`]).
    pub splines: Vec<Spline>,
    /// Its texts ([`super::text`]).
    pub texts: Vec<super::text::Text>,
}

const ONE: [u8; 8] = [0, 0, 0, 0, 0, 0, 0xf0, 0x3f];

/// Where the entity records' 17-byte headers start in `d[start..end]`:
/// `ff ff <u16 colour> <v> ff×4 <u16 line style> ff ff 00 00 80 bf` (the style
/// `ff ff`, or `04 00` on centre lines).
fn headers(d: &[u8], start: usize, end: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = start;
    // The word after `ff ff` is the entity's colour or layer (`1f 00` on
    // most, `07 00` in some parts).
    while let Some(p) = find(&d[..end], &[0xff, 0xff], at) {
        if d.get(p + 2).is_some_and(|&b| b != 0xff)
            && d.get(p + 3) == Some(&0x00)
            && d.get(p + 5..p + 9) == Some(&[0xff; 4][..])
            && d.get(p + 11..p + 17) == Some(&[0xff, 0xff, 0x00, 0x00, 0x80, 0xbf][..])
        {
            out.push(p);
            at = p + 17;
        } else {
            at = p + 1;
        }
    }
    out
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
    let heads = headers(d, start, end);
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

fn entity(rec: &[u8], helper: bool) -> Entity {
    if rec.get(31..39) == Some(&ONE[..]) {
        let gap = if rec.get(39..47) == Some(&[0u8; 8][..]) {
            8
        } else {
            0
        };
        if let Some(segment) = segment_at(rec, 39 + gap, helper) {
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
    let heads = headers(d, start, end);
    let mut segments = Vec::new();
    let mut lines = 0u32;
    for (i, &h) in heads.iter().enumerate() {
        let rec_end = heads.get(i + 1).map_or(end, |&n| n.saturating_sub(4));
        let rec = &d[h + 17..rec_end.max(h + 17)];
        let helper = h >= 4 && d[h - 4..h] == [0xff; 4];
        // The third kind word 2 marks construction geometry (centre lines)
        // *(seen: the centre lines that revolutions turn about)*; so does
        // bit 3 of the u32 20 bytes on, also on construction lines of
        // other styles (a centre rectangle's diagonals) *(the 151 parts of
        // the lab set: set on all 527 records with the word 2, and on 107
        // others; mitcad#2930)*.
        let construction =
            u16_at(rec, 10) == Some(2) || u32_at(rec, 20).is_some_and(|f| f & 0x8 != 0);
        match entity(rec, helper) {
            Entity::Point(p) => sketch.points.push(p),
            Entity::Segment {
                start,
                end,
                arc,
                spline,
                helper,
            } => {
                // The sketch's own helper segment (-1) joins no drawn points.
                if !helper {
                    // A line's number: its place among the sketch's line
                    // records, from 1 (the numbers before the records run
                    // on from sketch to sketch).
                    let id = arc.is_none().then(|| {
                        lines += 1;
                        lines
                    });
                    segments.push((start, end, arc, spline, id, construction));
                }
            }
            // A record of colour 0 without the doubles every point and
            // segment holds (the 1.0 before a point's place, the -1.0 after
            // a segment's ends) carries no geometry: a handle, two ids and a
            // class tag *(mitcad#2929: 396 such records in 25 parts, their
            // sketches' points numbered right without them)*; no entity.
            Entity::Unread if !no_geometry(&d[h..h + 4], rec) => sketch.unread += 1,
            Entity::Unread => {}
        }
    }
    let n = sketch.points.len();
    for (start, end, arc, spline, id, construction) in segments {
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
        if let Some(k) = sketch.curves.iter().position(|c| same(c, &key)) {
            if !construction {
                sketch.construction[k] = false;
            }
        } else {
            if let Some(sp) = spline {
                sketch.splines.push(sp);
            }
            sketch.curves.push(key);
            sketch.construction.push(construction);
            sketch
                .line_ids
                .push(id.filter(|_| matches!(key, Curve::Line { .. })));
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
