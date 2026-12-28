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

/// An ellipse of the sketch, or an arc of one. The reader's loops, areas
/// and walls take it as the spline `spline` of the sketch, which follows it
/// to about a thousand-millionth of its size; the sketch itself comes in
/// with the exact ellipse ([`super::design`]).
///
/// Its record is a segment's (its start and end points, one point for a
/// whole ellipse), after the -1.0 the sense (an i32) and the centre's point
/// number (u16) as an arc has them, then the numbers (u16) of the four
/// points at its axes' ends, one after the other round it, where an arc
/// keeps `fe ff ff ff` *(NIST's CTC 2, its 180 x 240 mm ellipse, and all 14
/// ellipse records of three parts of the private corpus)*.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipse {
    /// Its place in [`Sketch::splines`].
    pub spline: usize,
    /// Its centre's point number.
    pub center: usize,
    /// The unit direction of its longer axis.
    pub major: [f64; 2],
    /// Half its longer and its shorter axis (metres).
    pub radii: [f64; 2],
    /// Whether it is the whole ellipse.
    pub whole: bool,
}

/// What an ellipse's record names: its sense, its centre and the ends of
/// its axes, by their point numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
struct EllipseRecord {
    sense: i32,
    center: usize,
    axes: [usize; 4],
}

impl EllipseRecord {
    /// The record after a segment's -1.0 (`at`, see [`Ellipse`]). Four
    /// different points and a centre that is none of them.
    fn at(rec: &[u8], at: usize) -> Option<Self> {
        let sense = i32_at(rec, at).filter(|v| matches!(v, 1 | -1))?;
        let number = |k: usize| u16_at(rec, at + 4 + 2 * k).map(usize::from);
        let numbers = [number(0)?, number(1)?, number(2)?, number(3)?, number(4)?];
        let distinct = (0..5).all(|i| (0..i).all(|j| numbers[i] != numbers[j]));
        distinct.then_some(EllipseRecord {
            sense,
            center: numbers[0],
            axes: [numbers[1], numbers[2], numbers[3], numbers[4]],
        })
    }

    /// The ellipse between the points `start` and `end` (one point: the
    /// whole of it), counter-clockwise, and the spline that follows it.
    /// None where the points are not an ellipse's: the centre in the middle
    /// of both axes, the axes square to each other, the ends on it.
    fn read(&self, points: &[Point], start: usize, end: usize) -> Option<(Ellipse, Spline)> {
        const TOLERANCE: f64 = 1e-7;
        let at = |i: usize| points.get(i).copied();
        let c = at(self.center)?;
        let ends = [
            at(self.axes[0])?,
            at(self.axes[1])?,
            at(self.axes[2])?,
            at(self.axes[3])?,
        ];
        let half = |i: usize| {
            let (p, q) = (ends[i], ends[i + 2]);
            let middle = Point {
                x: (p.x + q.x) / 2.0,
                y: (p.y + q.y) / 2.0,
            };
            (distance(middle, c) < TOLERANCE).then_some([p.x - c.x, p.y - c.y])
        };
        let (a, b) = (half(0)?, half(1)?);
        let (la, lb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
        if la < TOLERANCE
            || lb < TOLERANCE
            || (a[0] * b[0] + a[1] * b[1]).abs() > TOLERANCE * la.max(lb)
        {
            return None;
        }
        let (long, major, minor) = if la >= lb { (a, la, lb) } else { (b, lb, la) };
        let axis = [long[0] / major, long[1] / major];
        // The angle along the ellipse of a point on it.
        let angle = |p: Point| {
            let (x, y) = (p.x - c.x, p.y - c.y);
            let u = (x * axis[0] + y * axis[1]) / major;
            let v = (y * axis[0] - x * axis[1]) / minor;
            ((u.hypot(v) - 1.0).abs() * minor < TOLERANCE).then(|| v.atan2(u))
        };
        let (from, to) = (at(start)?, at(end)?);
        let first = angle(from)?;
        let whole = start == end;
        let sweep = if whole {
            std::f64::consts::TAU
        } else {
            (angle(to)? - first).rem_euclid(std::f64::consts::TAU)
        };
        if sweep < 1e-9 {
            return None;
        }
        // Cubic pieces of at most 1/32 of a turn, each touching the ellipse
        // at its ends.
        let pieces = (sweep / std::f64::consts::TAU * 32.0)
            .ceil()
            .clamp(1.0, 32.0) as usize;
        let step = sweep / pieces as f64;
        let pull = 4.0 / 3.0 * (step / 4.0).tan();
        let on = |u: f64, v: f64| Point {
            x: c.x + u * major * axis[0] - v * minor * axis[1],
            y: c.y + u * major * axis[1] + v * minor * axis[0],
        };
        let mut poles = vec![from];
        let mut knots = vec![0.0; 4];
        for i in 0..pieces {
            let (t0, t1) = (first + step * i as f64, first + step * (i + 1) as f64);
            let ((s0, c0), (s1, c1)) = (t0.sin_cos(), t1.sin_cos());
            poles.push(on(c0 - pull * s0, s0 + pull * c0));
            poles.push(on(c1 + pull * s1, s1 - pull * c1));
            poles.push(if i + 1 == pieces { to } else { on(c1, s1) });
            knots.extend([(i + 1) as f64 / pieces as f64; 3]);
        }
        knots.push(1.0);
        Some((
            Ellipse {
                spline: 0,
                center: self.center,
                major: axis,
                radii: [major, minor],
                whole,
            },
            Spline {
                degree: 3,
                knots,
                poles,
            },
        ))
    }
}

impl Spline {
    /// Its point at `s` of the way along its parameter range (de Boor).
    pub fn point(&self, s: f64) -> Point {
        let (lo, hi) = self.range();
        self.point_at(lo + (hi - lo) * s.clamp(0.0, 1.0))
    }

    /// Its parameter range: from the knot at its degree to the knot at its
    /// control points' count.
    pub fn range(&self) -> (f64, f64) {
        (self.knots[self.degree], self.knots[self.poles.len()])
    }

    /// Whether its knots and control points make a curve ([`Spline::point`]
    /// is defined on it).
    pub fn valid(&self) -> bool {
        self.poles.len() > self.degree
            && self.degree >= 1
            && self.knots.len() == self.poles.len() + self.degree + 1
    }

    /// Whether it keeps only its two ends: a straight curve of degree 1
    /// between two control points. The copies a sketch keeps of an offset's
    /// splines are so *(the private corpus: 496 construction spline records
    /// of segment id 0 with the knots 0, 0, 1, 1 and their two end points;
    /// mitcad#5539)*.
    pub fn ends_only(&self) -> bool {
        self.degree == 1 && self.poles.len() == 2
    }

    /// Whether it starts and ends at its end control points: its first and
    /// last knots each repeated its degree plus one times.
    fn clamped(&self) -> bool {
        let (d, k) = (self.degree, &self.knots);
        k.len() > 2 * d + 1
            && k[..=d].iter().all(|&u| u == k[0])
            && k[k.len() - 1 - d..].iter().all(|&u| u == k[k.len() - 1])
    }

    /// Its point at the parameter `t` (de Boor).
    pub fn point_at(&self, t: f64) -> Point {
        let (d, k, p) = (self.degree, &self.knots, &self.poles);
        let i = self.span(t);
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

    /// The knot span that holds the parameter `t`: `i` with
    /// `knots[i] <= t < knots[i + 1]`, `degree <= i < poles` (the last span
    /// at the range's end).
    fn span(&self, t: f64) -> usize {
        let (d, k, n) = (self.degree, &self.knots, self.poles.len());
        let mut i = d;
        while i + 1 < n && k[i + 1] <= t {
            i += 1;
        }
        i
    }

    /// The parameter of the point of the curve nearest to `p`, and how far
    /// `p` lies from it: the nearest of its points at even parameter steps,
    /// then a search between that point's neighbours.
    fn nearest(&self, p: Point) -> (f64, f64) {
        const STEPS: usize = 400;
        let (lo, hi) = self.range();
        let at = |t: f64| distance(self.point_at(t), p);
        let t_of = |i: usize| lo + (hi - lo) * i as f64 / STEPS as f64;
        let best = (0..=STEPS)
            .min_by(|&i, &j| at(t_of(i)).total_cmp(&at(t_of(j))))
            .unwrap_or(0);
        let (mut a, mut b) = (t_of(best.saturating_sub(1)), t_of((best + 1).min(STEPS)));
        for _ in 0..100 {
            let (m1, m2) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if at(m1) < at(m2) {
                b = m2;
            } else {
                a = m1;
            }
        }
        let t = (a + b) / 2.0;
        (t, at(t))
    }

    /// The same curve with the knot `t` inserted once (Boehm's insertion:
    /// one control point more, the curve unchanged).
    fn inserted(&self, t: f64) -> Spline {
        let (d, u, old) = (self.degree, &self.knots, &self.poles);
        let k = self.span(t);
        let s = u.iter().filter(|&&x| x == t).count();
        let poles = (0..=old.len())
            .map(|i| {
                if i + d <= k {
                    old[i]
                } else if i + s > k {
                    old[i - 1]
                } else {
                    let a = (t - u[i]) / (u[i + d] - u[i]);
                    Point {
                        x: (1.0 - a) * old[i - 1].x + a * old[i].x,
                        y: (1.0 - a) * old[i - 1].y + a * old[i].y,
                    }
                }
            })
            .collect();
        let mut knots = u.clone();
        knots.insert(k + 1, t);
        Spline {
            degree: d,
            knots,
            poles,
        }
    }

    /// The part of a clamped curve between the parameters `a < b` of its
    /// range, as a curve of its own (exactly the same points): each of the
    /// two knots inserted until it is repeated the degree plus one times,
    /// then the knots from `a`'s first to `b`'s last and the control points
    /// between them.
    fn between(&self, a: f64, b: f64) -> Option<Spline> {
        let d = self.degree;
        let mut sp = self.clone();
        for t in [a, b] {
            for _ in 0..=d {
                if sp.knots.iter().filter(|&&x| x == t).count() > d {
                    break;
                }
                sp = sp.inserted(t);
            }
        }
        let first = sp.knots.iter().position(|&x| x == a)?;
        let last = sp.knots.iter().rposition(|&x| x == b)?;
        let poles = sp.poles.get(first..last.checked_sub(d)?)?.to_vec();
        let piece = Spline {
            degree: d,
            knots: sp.knots[first..=last].to_vec(),
            poles,
        };
        piece.valid().then_some(piece)
    }

    /// The same curve run the other way.
    pub(super) fn reversed(&self) -> Spline {
        let (first, last) = (self.knots[0], self.knots[self.knots.len() - 1]);
        Spline {
            degree: self.degree,
            knots: self.knots.iter().rev().map(|&u| first + last - u).collect(),
            poles: self.poles.iter().rev().copied().collect(),
        }
    }

    /// The curve of a spline segment from `from` to `to` whose record keeps
    /// the curve `self`: the curve itself where they are its ends (within
    /// 0.1 µm, as before); else, where both lie on it within the import's
    /// geometric tolerance ([`ON_CURVE`]) at two places, the part of it
    /// between them, run from `from` to `to`, its end control points put on
    /// them. A spline the sketch trims keeps its whole curve, its segment
    /// between two points along it *(the private corpus: of the 1,090
    /// shaped spline records of the sketches of offsets with loop data, 216
    /// keep their segment's ends off their curve's; in 172 both ends lie on
    /// the curve within 0.01 mm, most within 1 µm, each spline where it
    /// meets the next curve; mitcad#5539)*. None otherwise: 30 splines of
    /// 15 parts whose curve the file computed anew after the trim, their
    /// ends left where they were (mitcad#6101, the README).
    pub fn between_ends(&self, from: Point, to: Point) -> Option<Spline> {
        if !self.valid() {
            return None;
        }
        let (a, b) = (self.poles[0], self.poles[self.poles.len() - 1]);
        if distance(a, from) < 1e-7 && distance(b, to) < 1e-7 {
            return Some(self.clone());
        }
        if self.ends_only() || !self.clamped() {
            return None;
        }
        let (ta, da) = self.nearest(from);
        let (tb, db) = self.nearest(to);
        if da > ON_CURVE || db > ON_CURVE {
            return None;
        }
        // A parameter within a hair of a knot is that knot: no span of no
        // length.
        let (lo, hi) = self.range();
        let snap = |t: f64| {
            self.knots
                .iter()
                .copied()
                .find(|&u| (u - t).abs() <= 1e-12 * (hi - lo))
                .unwrap_or(t)
        };
        let (ta, tb) = (snap(ta), snap(tb));
        if (ta - tb).abs() <= 1e-9 * (hi - lo) {
            return None;
        }
        let mut piece = if ta < tb {
            self.between(ta, tb)?
        } else {
            self.between(tb, ta)?.reversed()
        };
        let n = piece.poles.len();
        piece.poles[0] = from;
        piece.poles[n - 1] = to;
        Some(piece)
    }
}

/// How near a spline segment's end points lie to its record's curve to be
/// read as the part of it between them ([`Spline::between_ends`]), metres:
/// the import's geometric tolerance, 0.01 mm (mitcad#224).
const ON_CURVE: f64 = 1e-5;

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
    /// Entity records not read (texts, slots' parts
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
    /// Its ellipses and elliptical arcs, each kept among the curves as a
    /// spline ([`Ellipse`], mitcad#6526).
    pub ellipses: Vec<Ellipse>,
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
    /// axis ([`read_with`], mitcad#5448), or a curve converted from a
    /// model edge or another sketch's curve (mitcad#5533): construction
    /// geometry that stays where the reference is. May be shorter than
    /// `curves`.
    pub projected: Vec<bool>,
    /// Per curve: whether it is converted from a model edge or another
    /// sketch's curve ([`read_with`], mitcad#5533), one of the
    /// [`Sketch::projected`]. May be shorter than `curves`.
    pub converted: Vec<bool>,
    /// Per curve: the lowest number of the records it was read from (the
    /// u32 before a record's header), None on one without. The records of
    /// lines, of splines and of circles and arcs are each numbered in the
    /// order the sketch made them, so an offset's results have higher
    /// numbers than most sources ([`super::offset_loop`], mitcad#6101).
    /// May be shorter than `curves`.
    pub numbers: Vec<Option<u32>>,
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
    records_3d(d, start, end)
        .into_iter()
        .filter_map(point_3d)
        .collect()
}

/// The entity records of a 3D sketch, each from its header on.
fn records_3d(d: &[u8], start: usize, end: usize) -> Vec<&[u8]> {
    let heads = headers(d, start, end, false);
    (0..heads.len())
        .map(|i| &d[heads[i]..heads.get(i + 1).copied().unwrap_or(end)])
        .collect()
}

/// The point of a 3D sketch's record.
fn point_3d(rec: &[u8]) -> Option<[f64; 3]> {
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
        if point.is_some() {
            return point;
        }
    }
    None
}

/// A curve of a 3D sketch between two of its points (metres, the part's
/// coordinates; [`super::sketch3d`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Segment3d {
    pub start: [f64; 3],
    pub end: [f64; 3],
    pub shape: Shape3d,
    pub construction: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape3d {
    Line,
    /// Its axis runs from its centre through the point `axis`.
    Arc {
        sense: i32,
        centre: [f64; 3],
        axis: [f64; 3],
    },
    Spline {
        degree: usize,
        knots: Vec<f64>,
        poles: Vec<[f64; 3]>,
    },
    /// A curve whose record is none of these (a spline without its curve).
    Unread,
}

/// A 3D sketch's curves.
pub fn segments_3d(d: &[u8], start: usize, end: usize) -> Vec<Segment3d> {
    let len = header_len(false);
    let mut points = Vec::new();
    let mut found = Vec::new();
    for rec in records_3d(d, start, end) {
        let body = rec.get(len..).unwrap_or_default();
        let at = [47, 39].into_iter().find(|&k| {
            body.get(31..39) == Some(&ONE[..])
                && (k == 39 || body.get(39..47) == Some(&[0u8; 8][..]))
                && matches!(u32_at(body, k + 4), Some(0 | 1))
                && f64_at(body, k + 8) == Some(-1.0)
        });
        match at {
            Some(k) => found.push((body, k)),
            None => points.extend(point_3d(rec)),
        }
    }
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
    let gap = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
    found
        .into_iter()
        .filter_map(|(body, k)| {
            let point = |at: usize| points.get(usize::from(u16_at(body, at)?)).copied();
            let (start, end) = (point(k)?, point(k + 2)?);
            let construction =
                u16_at(body, 10) == Some(2) || u32_at(body, 20).is_some_and(|f| f & 0x8 != 0);
            let shape = match i32_at(body, k + 16)? {
                // (Newer files: a u16 1 after a line's kind.)
                0 | 0x1_0000 => Shape3d::Line,
                sense @ (1 | -1) => match (point(k + 20), point(k + 22)) {
                    (Some(centre), Some(axis))
                        if (gap(start, centre) - gap(end, centre)).abs() < 1e-6
                            && !near(centre, axis)
                            && !near(centre, start) =>
                    {
                        Shape3d::Arc {
                            sense,
                            centre,
                            axis,
                        }
                    }
                    _ => Shape3d::Unread,
                },
                2 => match spline_3d(&body[k + 16..], |_| true) {
                    Some((degree, knots, poles))
                        if near(poles[0], start) && near(poles[poles.len() - 1], end) =>
                    {
                        Shape3d::Spline {
                            degree,
                            knots,
                            poles,
                        }
                    }
                    _ => Shape3d::Unread,
                },
                _ => Shape3d::Unread,
            };
            Some(Segment3d {
                start,
                end,
                shape,
                construction,
            })
        })
        .collect()
}

enum Entity {
    Point(Point),
    Segment {
        start: usize,
        end: usize,
        arc: Option<(i32, usize)>,
        ellipse: Option<EllipseRecord>,
        spline: Option<Spline>,
        /// A spline's kind word without the knots and control points
        /// [`spline_in`] reads: a spline whose record keeps no curve
        /// (mitcad#5539).
        knotless: bool,
        helper: bool,
    },
    /// A line projected from a reference plane or axis ([`projected`]);
    /// or a line, arc or circle converted from a model edge or another
    /// sketch's curve (`converted`, mitcad#5533), its arc's sense and
    /// centre as a segment's.
    Projected {
        start: usize,
        end: usize,
        arc: Option<(i32, usize)>,
        converted: bool,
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
    let (degree, knots, poles) = spline_3d(rec, |z| z.abs() < 1e-9)?;
    Some(Spline {
        degree,
        knots,
        poles: poles.iter().map(|&[x, y, _]| Point { x, y }).collect(),
    })
}

/// [`spline_in`]'s degree, knots and control points with their z, the
/// first whose every z is `flat`.
fn spline_3d(rec: &[u8], flat: impl Fn(f64) -> bool) -> Option<(usize, Vec<f64>, Vec<[f64; 3]>)> {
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
                (x.is_finite() && y.is_finite() && z.is_finite() && flat(z)).then_some([x, y, z])
            })
            .collect::<Option<Vec<[f64; 3]>>>()
        else {
            continue;
        };
        return Some((k - p - 1, knots, poles));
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
    let kind_2 = arc.is_none() && u32_at(rec, k + 16) == Some(2);
    let spline = kind_2.then(|| spline_in(&rec[k + 16..])).flatten();
    // An ellipse: the points of its axes where an arc keeps -2.
    let ellipse = if arc.is_none() {
        EllipseRecord::at(rec, k + 16)
    } else {
        None
    };
    Some(Entity::Segment {
        start: usize::from(a),
        end: usize::from(b),
        arc,
        ellipse,
        knotless: kind_2 && spline.is_none(),
        spline,
        helper,
    })
}

/// The segment of a record not read as a point or segment, further on
/// than [`entity_in`] looks: right after a double 1.0, or after it and 8 zero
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
/// model edges and other sketches' curves; mitcad#5448)*. The arcs and
/// circles converted from model edges keep the same layout, their segment
/// an arc's *(NIST's CTC 5: a model edge's line `Edge` from (-25.4, -92.84)
/// to (-25.4, 92.84) mm in the sketch of its 29.21 mm offset; mitcad#5533)*.
/// The reference's name and the segment.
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

/// The entity of a record of a model stream's tree (`older`): its point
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
/// by number ([`Sketch::line_ids`]) (mitcad#5448). The lines, arcs and
/// circles converted from other references (model edges, other sketches'
/// curves) are read so too, between the points the sketch keeps for them
/// (the reference's curve as the file projected it), and marked
/// [`Sketch::converted`]; they keep no segment ids, so no chosen contour
/// takes them (mitcad#5533). Converted splines stay not read.
///
/// A spline the sketch trims is read as the part of its record's curve
/// between its segment's ends ([`Spline::between_ends`]); a copy kept by its
/// two ends, and a spline record without knots, as the curve of the
/// sketch's spline records that runs between its ends, a spline written
/// twice where it is one of theirs (mitcad#5539).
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
                    arc,
                    ellipse: None,
                    spline: None,
                    ..
                },
            )) = projected(rec)
        {
            // A plane's or an axis's line; any other reference's line, arc
            // or circle is converted from it (mitcad#5533).
            let plane = references.contains(&name);
            if !plane || arc.is_none() {
                entity = Entity::Projected {
                    start,
                    end,
                    arc,
                    converted: !plane,
                };
            }
        }
        match entity {
            Entity::Point(p) => sketch.points.push(p),
            Entity::Segment {
                start,
                end,
                arc,
                ellipse,
                spline,
                knotless,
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
                    // A thin line without a segment id: perhaps an aid the
                    // sketch was drawn with ([`without_drawing_aids`]).
                    let aid = !older
                        && !construction
                        && arc.is_none()
                        && spline.is_none()
                        && ellipse.is_none()
                        && segment == Some(0)
                        && [6, 8, 10].map(|at| u16_at(rec, at)) == [Some(5), Some(1), Some(1)];
                    let number = h.checked_sub(4).and_then(|a| u32_at(d, a));
                    segments.push((
                        start,
                        end,
                        arc,
                        (spline, knotless, ellipse),
                        id,
                        (construction, aid),
                        (false, false),
                        (segment, number),
                        place,
                    ));
                }
            }
            // A line projected from a plane or an axis the tree keeps: a
            // construction line, numbered by none of the lines features
            // name (mitcad#5448). A curve converted from a model edge or
            // another sketch's curve likewise, in its place among the line
            // or circle records, without a segment id (mitcad#5533).
            Entity::Projected {
                start,
                end,
                arc,
                converted,
            } => {
                let places = if arc.is_none() {
                    &mut sketch.line_places
                } else {
                    &mut sketch.round_places
                };
                let place = (arc.is_none(), places.len());
                places.push(None);
                let segment = h
                    .checked_sub(8)
                    .and_then(|a| u32_at(d, a))
                    .filter(|_| !converted);
                let number = h.checked_sub(4).and_then(|a| u32_at(d, a));
                segments.push((
                    start,
                    end,
                    arc,
                    (None, false, None),
                    None,
                    (true, false),
                    (true, converted),
                    (segment, number),
                    place,
                ));
            }
            // A record not read whose segment lies further on (a spline
            // converted from another sketch, after the reference's objects)
            // still takes its place among the line or circle records
            // (mitcad#5443).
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
    // The splines' curves between their segments' ends (mitcad#5539): a
    // spline the sketch trims, the part of its record's curve between them
    // ([`Spline::between_ends`]); one whose ends are not on its curve keeps
    // it and is left out below, as before.
    let ends: Vec<Option<(Point, Point)>> = segments
        .iter()
        .map(|s| Some((*sketch.points.get(s.0)?, *sketch.points.get(s.1)?)))
        .collect();
    let mut curves: Vec<Option<Spline>> = segments
        .iter()
        .zip(&ends)
        .map(|(s, e)| match (&s.3.0, e) {
            (Some(sp), Some((a, b))) if !sp.ends_only() => {
                sp.between_ends(*a, *b).or_else(|| Some(sp.clone()))
            }
            (sp, _) => sp.clone(),
        })
        .collect();
    // A copy kept by its two ends, and a spline record that keeps no curve
    // (its kind word without knots, read as a line before), is the curve
    // of the sketch's spline records that runs between its ends: a record's
    // whole curve or the part a segment takes ([`curve_between`]), else a
    // straight one between them ([`ends_only`]). *(The private corpus: of
    // the 501 copies of the sketches' spline records, 496 construction ones
    // of segment id 0, 291 lie between the ends of another spline record of
    // their sketch, 188 between the ends of a record's whole curve that the
    // sketch trims (the offset's source as it was offset), 5 between none;
    // of the 626 records without knots, 154 lie between another spline
    // record's ends, 4 between a record's curve's.)*
    let known: Vec<Spline> = segments
        .iter()
        .filter_map(|s| s.3.0.clone())
        .chain(curves.iter().flatten().cloned())
        .filter(|sp| sp.valid() && !sp.ends_only())
        .collect();
    for ((s, e), curve) in segments.iter().zip(&ends).zip(&mut curves) {
        let Some((a, b)) = *e else {
            continue;
        };
        let copy = curve.as_ref().is_some_and(Spline::ends_only)
            || (curve.is_none() && s.3.1 && s.2.is_none() && s.0 != s.1);
        if copy {
            let old = curve.take();
            *curve = Some(
                curve_between(&known, a, b)
                    .or(old)
                    .unwrap_or_else(|| ends_only(a, b)),
            );
        }
    }
    // The ellipses and the splines that follow them (mitcad#6526).
    let ellipses: Vec<Option<Ellipse>> = segments
        .iter()
        .zip(&mut curves)
        .map(|(s, curve)| {
            let record = s.3.2?;
            let (a, b) = if record.sense < 0 {
                (s.1, s.0)
            } else {
                (s.0, s.1)
            };
            let (ellipse, spline) = record.read(&sketch.points, a, b)?;
            *curve = Some(spline);
            Some(ellipse)
        })
        .collect();
    // Of each kept curve, whether every record that draws it is an aid's.
    let mut aids: Vec<bool> = Vec::new();
    for (
        (
            start,
            end,
            arc,
            (_, _, record),
            id,
            (construction, aid),
            (projected, converted),
            (segment, number),
            (line, place),
        ),
        (spline, ellipse),
    ) in segments.into_iter().zip(curves.into_iter().zip(ellipses))
    {
        // An elliptical arc runs counter-clockwise, as an arc.
        let (start, end) = match record {
            Some(r) if r.sense < 0 => (end, start),
            _ => (start, end),
        };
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
        if !ok || (record.is_some() && ellipse.is_none()) {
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
        // A spline is written twice where a copy of it took its curve
        // (mitcad#5539): the same points and the same curve.
        let twin = |c: &Curve| match (c, &key, &spline) {
            (
                Curve::Spline {
                    start: s,
                    end: e,
                    index,
                },
                Curve::Spline { start, end, .. },
                Some(sp),
            ) => (s, e) == (start, end) && sketch.splines.get(*index) == Some(sp),
            _ => same(c, &key),
        };
        if let Some(k) = sketch.curves.iter().position(twin) {
            places[place] = Some(k);
            if !construction {
                aids[k] = aid && (aids[k] || sketch.construction[k]);
                sketch.construction[k] = false;
            }
            // A line drawn on a projected one's points is the sketch's own.
            if !projected {
                sketch.projected[k] = false;
                sketch.converted[k] = false;
                if sketch.line_ids[k].is_none() {
                    sketch.line_ids[k] = id.filter(|_| matches!(key, Curve::Line { .. }));
                }
            }
            if let (Some(ids), Some(s)) = (sketch.segment_ids.get_mut(k), segment) {
                ids.push(s);
            }
            if let Some(first) = sketch.numbers.get_mut(k) {
                *first = [*first, number].into_iter().flatten().min();
            }
        } else {
            places[place] = Some(sketch.curves.len());
            if let Some(sp) = spline {
                if let Some(e) = ellipse {
                    sketch.ellipses.push(Ellipse {
                        spline: sketch.splines.len(),
                        ..e
                    });
                }
                sketch.splines.push(sp);
            }
            sketch.curves.push(key);
            aids.push(aid);
            sketch.construction.push(construction);
            sketch.projected.push(projected);
            sketch.converted.push(converted);
            sketch
                .line_ids
                .push(id.filter(|_| matches!(key, Curve::Line { .. })));
            sketch.segment_ids.push(segment.into_iter().collect());
            sketch.numbers.push(number);
        }
    }
    without_drawing_aids(&mut sketch, &aids);
    sketch
}

/// Thin lines without a segment id (`aids`, one flag per curve) are
/// construction geometry where the drawn curves that have one close on
/// their own: lines the sketch was laid out with, which bound no profile.
/// Taken as drawn they cut slivers off the outline beside them, and the
/// feature kept or lost a sliver of its wall and with it an edge a fillet
/// was made on *(NIST's FTC 9: a line 2.7 mm past a corner of the base's
/// outline; mitcad#2930)*. *(1575 parts' sketches that have both: 415
/// outlines close without the lines of no id, 304 of them with thin ones;
/// 22 need such lines, 18 of them thick ones, which stay drawn in any
/// case.)*
fn without_drawing_aids(sketch: &mut Sketch, aids: &[bool]) {
    if !aids.contains(&true) {
        return;
    }
    // The ends of the drawn curves that have an id, by their place, each
    // with whether an odd number of curves ends there.
    let mut ends: Vec<(Point, bool)> = Vec::new();
    let mut outline = false;
    for (k, curve) in sketch.curves.iter().enumerate() {
        let named = sketch.segment_ids[k].iter().any(|&id| id != 0);
        if sketch.construction[k] || !named {
            continue;
        }
        outline = true;
        let (Curve::Line { start, end }
        | Curve::Arc { start, end, .. }
        | Curve::Spline { start, end, .. }) = *curve
        else {
            continue;
        };
        for p in [start, end].map(|p| sketch.points[p]) {
            match ends.iter_mut().find(|(q, _)| distance(*q, p) < 1e-7) {
                Some((_, odd)) => *odd = !*odd,
                None => ends.push((p, true)),
            }
        }
    }
    if outline && !ends.iter().any(|(_, odd)| *odd) {
        for (construction, aid) in sketch.construction.iter_mut().zip(aids) {
            *construction |= aid;
        }
    }
}

/// A spline that keeps only its ends ([`Spline::ends_only`]): straight
/// from `a` to `b`.
fn ends_only(a: Point, b: Point) -> Spline {
    Spline {
        degree: 1,
        knots: vec![0.0, 0.0, 1.0, 1.0],
        poles: vec![a, b],
    }
}

/// The first of the curves `known` that runs between `a` and `b` (its ends
/// within 0.1 µm of them, as a segment's ends are checked), run from `a`
/// to `b`.
fn curve_between(known: &[Spline], a: Point, b: Point) -> Option<Spline> {
    known.iter().find_map(|sp| {
        let (p, q) = (*sp.poles.first()?, *sp.poles.last()?);
        if distance(p, a) < 1e-7 && distance(q, b) < 1e-7 {
            Some(sp.clone())
        } else if distance(p, b) < 1e-7 && distance(q, a) < 1e-7 {
            Some(sp.reversed())
        } else {
            None
        }
    })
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
        records_with(Some("P1"), None)
    }

    /// [`feature_records`] with the projected record naming `reference`
    /// (none: the record keeps no name before its 1.0, and is no projected
    /// one), its segment from point 4 to point 5 an arc where `arc` (its
    /// sense and centre) is given (mitcad#5533).
    fn records_with(reference: Option<&str>, arc: Option<(i32, u16)>) -> Vec<u8> {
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
        if let Some(name) = reference {
            let units: Vec<u16> = name.encode_utf16().collect();
            projected.extend_from_slice(&[0xff, 0xfe, 0xff]);
            projected.push(u8::try_from(units.len()).expect("a short name"));
            for u in units {
                projected.extend_from_slice(&u.to_le_bytes());
            }
        }
        projected.extend_from_slice(&REFERENCE_TAIL);
        projected.extend_from_slice(&ONE);
        projected.extend_from_slice(&[0; 8]);
        projected.extend(segment(4, 5, arc));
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

    /// A record whose segment lies after objects that name no reference is
    /// not read but takes its place among the line records; the
    /// construction circle is read.
    #[test]
    fn records_not_read_take_their_places() {
        let d = records_with(None, None);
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
        assert_eq!(s.converted, [false; 5]);
        assert_eq!(s.segment_ids[1], [0]);
        assert_eq!(s.unread, 0);
        // A reference the tree does not name a plane or axis (a model
        // edge's, here by the plane's name): converted from it, the same
        // curve, without a segment id (mitcad#5533).
        let s = read_with(&d, 8, d.len(), &["Edge1".to_owned()]);
        assert_eq!(s.curves.len(), 5, "{s:?}");
        assert_eq!(s.curves[1], Curve::Line { start: 4, end: 5 });
        assert_eq!(s.projected, [false, true, false, false, false]);
        assert_eq!(s.converted, [false, true, false, false, false]);
        assert!(s.segment_ids[1].is_empty());
        assert_eq!(s.unread, 0);
    }

    /// An arc converted from a model edge (mitcad#5533): read as a
    /// construction arc that stays where the edge is, in its place among
    /// the circle records (a dimension's circle handle names it), without
    /// a segment id. With its reference a plane of the tree, an arc is no
    /// plane's projection and stays not read.
    #[test]
    fn an_arc_converted_from_a_model_edge_is_read() {
        let d = records_with(Some("Edge3"), Some((1, 6)));
        let s = read_with(&d, 8, d.len(), &["P1".to_owned()]);
        assert_eq!(
            s.curves,
            [
                Curve::Line { start: 0, end: 3 },
                Curve::Arc {
                    start: 4,
                    end: 5,
                    center: 6
                },
                Curve::Line { start: 0, end: 2 },
                Curve::Circle { center: 6, seam: 0 },
                Curve::Circle { center: 6, seam: 7 },
            ],
            "{s:?}"
        );
        assert_eq!(s.construction, [false, true, false, true, false]);
        assert_eq!(s.projected, [false, true, false, false, false]);
        assert_eq!(s.converted, [false, true, false, false, false]);
        assert_eq!(s.line_places, [None, Some(0), Some(2)]);
        assert_eq!(s.round_places, [Some(1), Some(3), Some(4)]);
        assert_eq!(s.line_ids, [Some(1), None, Some(2), None, None]);
        assert!(s.segment_ids[1].is_empty());
        assert_eq!(s.unread, 0);
        let d = records_with(Some("P1"), Some((1, 6)));
        let s = read_with(&d, 8, d.len(), &["P1".to_owned()]);
        assert_eq!(s.curves.len(), 4, "{s:?}");
        assert_eq!(s.round_places, [None, Some(2), Some(3)]);
        assert_eq!(s.unread, 1);
    }
}

/// Spline records of the private corpus (mitcad#5539): a spline the sketch
/// trims, the copy an offset keeps of it, a record without knots.
#[cfg(test)]
pub(super) mod trim_tests {
    use super::*;

    pub(in crate::history) fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex digits"))
            .collect()
    }

    /// A feature stream's record: the segment id and number before it, its
    /// 17-byte header, then its body.
    fn record(d: &mut Vec<u8>, id: u32, number: u32, body: &[u8]) {
        d.extend_from_slice(&id.to_le_bytes());
        d.extend_from_slice(&number.to_le_bytes());
        d.extend_from_slice(&[
            0xff, 0xff, 0x1f, 0x00, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00,
            0x00, 0x80, 0xbf,
        ]);
        d.extend_from_slice(body);
    }

    /// A point record: the 31 bytes before its double 1.0, 8 zero bytes,
    /// its kind word, x and y.
    fn point(x: f64, y: f64) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0, 0, 0, 4, 0, 2, 0, 1, 0, 0, 0, 0, 0, 0x80, 0xbf];
        b.extend_from_slice(&[0, 0, 4, 0, 0, 0]);
        b.extend_from_slice(&[0; 7]);
        b.extend_from_slice(&ONE);
        b.extend_from_slice(&[0; 8]);
        b.extend_from_slice(&[0x1e, 0x00]);
        b.extend_from_slice(&x.to_le_bytes());
        b.extend_from_slice(&y.to_le_bytes());
        b.extend_from_slice(&[0; 12]);
        b
    }

    /// The first 12 points of a corpus part's sketch of a bar's outline
    /// (metres): its outer splines from 0 to 1 and 2 to 3, the inner ones
    /// from 4 and 6, the points 5 and 7 where the inner ones' curves end,
    /// 9 mm from 1 and 3, and 11 where the sketch trims the one from 4.
    pub(in crate::history) const POINTS: [(f64, f64); 12] = [
        (-1.5407439555097887e-33, -0.0325),
        (-0.6095651277750394, -0.018179660019938145),
        (-7.960204194457798e-18, 0.0325),
        (-0.6095651277750394, 0.01817966001993806),
        (-0.000188503060065033, 0.023501974294527377),
        (-0.6066639879642076, 0.009660071544077872),
        (-0.00018850306006502988, -0.023501974294527377),
        (-0.6066639879642078, -0.009660071544077992),
        (-0.6121694662275438, 0.009),
        (-0.5754290739137246, 0.018699999999999998),
        (-0.6121694662275438, -0.009),
        (-0.5468084228327915, 0.02157057432674192),
    ];

    /// The same sketch's outer spline from 2 to 3 (segment id 24): 22
    /// control points, its record's bytes up to 12 after them.
    const RESULT: &str = concat!(
        "0200000000000400020001000100000080bf00000400000000000000000000000000000000f03f0200030001000000000000",
        "000000f0bf020000000400f292020019810200ffffffff0000000019810300ffffffff000000000100010000000000000000",
        "0000408fc00000000000408fc000000000000000000900000000000000000000000000000000000000000000000000000000",
        "000000000000000000000000000000000000000000000001001a000000000000000000000000000000000000000000000000",
        "00000000000000000000009ea3212ddd9eba3f76b156d5618cc33f6a58cf1c27c9c93f3728b83cdb02d03fa879077d1821d3",
        "3feaa64e43523fd63f2dc70fad8c5dd93f93f73d01c97bdc3fd23be5df099adf3fbbf44f46265ce13f815bb4ee4aebe23f36",
        "d74150737ae43ffb2df5639e09e63fb857d3b5cf98e73fc0b3c81f0328e93faa2b7aef3fb7ea3f942ff93391e9eb3fa03641",
        "4de200ee3f44f5b14879c1ef3f44f5b14879c1ef3f44f5b14879c1ef3f44f5b14879c1ef3f1600000063a7290ce05a62bca4",
        "703d0ad7a3a03f0000000000000000bd9707d129da95bf8a508de76fdea03f0000000000000000463395a64af6aabf714953",
        "8c1090a13f00000000000000001eb195274d10b8bf0def0b83460da23f0000000000000000a7755a2651bebfbfcf8f3d8d31",
        "62a23f0000000000000000c2dbc04d40b6c3bfecbaeaa2838ba23f00000000000000009dfafa894d8dc7bf0bd8060595a4a2",
        "3f00000000000000000de638c35a64cbbf015e01da9ea0a23f0000000000000000560ae146653bcfbf601a17586697a23f00",
        "00000000000000d7a1c1ef3889d1bf44f5b9f24285a23f00000000000000002398e0adbc74d3bf71fc00c31161a23f000000",
        "0000000000ad921dbb4360d5bf8667ae4f5e3fa23f00000000000000005e83870dc94bd7bfb8b29b37290ea23f0000000000",
        "0000004d3c4b294d37d9bf9e50d1b8b5d1a13f0000000000000000f03064cbd422dbbf07551ccfd392a13f00000000000000",
        "00a1f567f0580eddbf1320fc3b9641a13f00000000000000001192e8fad7f9debfac325f4f93eda03f0000000000000000d6",
        "56b92fb05fe0bff8efc20077a5a03f00000000000000001dbebbc8fd5de1bf53f5960289d69f3f0000000000000000a21990",
        "b2e966e2bf11ae1012db179d3f000000000000000012991b74652ae3bfa1a0bc307853963f0000000000000000686d12ba8e",
        "81e3bfcfbef354b09d923f0000000000000000000000000000000002000000",
    );

    /// The copy the sketch keeps of the inner spline from 4 (segment id 0,
    /// construction): the knots 0, 0, 1, 1 and the points 4 and 5, its
    /// record's bytes up to 12 after them.
    const COPY: &str = concat!(
        "0100000000000400020001000000000080bf00000800180000000000000000000000000000f03f0400050000000000000000",
        "000000f0bf020000000200f292020019810400ffffffff0000000019810500ffffffff000000000000000000000000000000",
        "0000408fc00000000000408fc000000000000000000900000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000010004000000000000000000000000000000000000000000000000",
        "00f03f000000000000f03f020000009662d3f41cb528bf1e1af2cbe610983f0000000000000000e0f37e98ca69e3bf23dade",
        "daa8c8833f0000000000000000000000000000000002000000",
    );

    /// The inner spline from 4 to 11 (segment id 30): its record's curve, 32
    /// control points, runs from 4 to 5; 11 lies 0.8 µm off it, 61 mm before
    /// its end. Its record's bytes up to 12 after the control points.
    const TRIMMED: &str = concat!(
        "0000000000000400020001000100000080bf00000400800000000000000000000000000000f03f04000b0001000000000000",
        "000000f0bf020000000400f292020019810400ffffffff0000000019810b00ffffffff000000000000000000000000000000",
        "0000408fc00000000000408fc000000000000000000900000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000010024000000000000000000000000000000000000000000000000",
        "000000000000000000000044f5b14879c19f3f44f5b14879c1af3ff37785f61ad1b73f44f5b14879c1bf3f4a396fcdebd8c3",
        "3ff37785f61ad1c73f9cb69b1f4ac9cb3f44f5b14879c1cf3ff619e438d4dcd13f4a396fcdebd8d33ff37785f61ad1d73f9c",
        "b69b1f4ac9db3f44f5b14879c1df3ff619e438d4dce13f4a396fcdebd8e33ff4c8b497f7d6e43f9e58fa6103d5e53f48e83f",
        "2c0fd3e63ff37785f61ad1e73f9e07cbc026cfe83f4897108b32cde93ff22656553ecbea3f9cb69b1f4ac9eb3f4646e1e955",
        "c7ec3ff0d526b461c5ed3fc59d49996744ee3f9a656c7e6dc3ee3f6f2d8f637342ef3f44f5b14879c1ef3f44f5b14879c1ef",
        "3f44f5b14879c1ef3f44f5b14879c1ef3f200000009662d3f41cb528bf1e1af2cbe610983f0000000000000000af960aab76",
        "f67abf343ede540434983f000000000000000080e398023ed993bfcacf9266b390983f0000000000000000befdaf64abb5a3",
        "bf338139f1533d993f0000000000000000ab739d221778adbfde180e0b27ed993f0000000000000000ede88de08e99b3bf5b",
        "2ba23d417a9a3f0000000000000000450cf48ad97bb8bfb1a2e73fd7ea9a3f0000000000000000faa05ed58f5dbdbf3b9f0f",
        "0709589b3f0000000000000000c6e2652d231ec1bf823346c931a89b3f00000000000000004cf0d7a7bc8ec3bf58ce766596",
        "d99b3f00000000000000008c1f49e0b2ffc5bf589fb9e3acfe9b3f000000000000000096c358f4ef3fc9bf1382661fe8139c",
        "3f0000000000000000083696e09952cdbf099ea27ba1019c3f0000000000000000349db027651ad1bf36825ff85ee29b3f00",
        "00000000000000856d0961b48bd3bfed0a06c112889b3f0000000000000000201ebad00dfdd5bfe26abda03f2f9b3f000000",
        "0000000000ee79a4e5d505d8bf1c517dceb3b79a3f00000000000000003c4e2832eaa6d9bfc113999a674f9a3f0000000000",
        "000000148148e173dfdabf2273bf57bffd993f00000000000000001481ee7cd217dcbfb40fee45699d993f00000000000000",
        "005a65b9548550ddbf3cd1867e8834993f0000000000000000b6e9f6555189debf1265ff033ec9983f0000000000000000e5",
        "249bac5ac2dfbff6de86599366983f0000000000000000c064274d697ce0bf760039fe27e5973f00000000000000007fa160",
        "933217e1bfb897b0f8e501973f000000000000000088964cfb56b1e1bfc6a7d74ba3ba953f00000000000000004c92089a85",
        "2ee2bf08b9b6c444dd933f0000000000000000e9be2ef23990e2bf5a355440e890913f0000000000000000f02a8b1c44d9e2",
        "bf2636b34d0bcc8e3f0000000000000000241b9be9d221e3bfe09988f8c7b0893f00000000000000008ce8f93dea51e3bf32",
        "f5f45c03d1853f0000000000000000e0f37e98ca69e3bf23dadedaa8c8833f00000000000000000000000000000000020000",
        "00",
    );

    /// The sketch's records as the reader sees them: the 12 points, the
    /// outer spline from 2 to 3, the copy, the inner spline from 4 to 11.
    pub(in crate::history) fn offset_sketch_bytes() -> Vec<u8> {
        let mut d = Vec::new();
        for (k, &(x, y)) in POINTS.iter().enumerate() {
            record(&mut d, 0, k as u32 + 1, &point(x, y));
        }
        record(&mut d, 24, 4, &hex(RESULT));
        record(&mut d, 0, 5, &hex(COPY));
        record(&mut d, 30, 6, &hex(TRIMMED));
        d
    }

    /// The trimmed spline is read as the part of its record's curve from 4
    /// to 11 (left out before: its curve does not end at 11), its last
    /// control point moved the 0.8 µm onto 11; the copy kept by its ends
    /// is the record's whole curve from 4 to 5 (straight before).
    #[test]
    fn a_trimmed_spline_and_its_copy() {
        let d = offset_sketch_bytes();
        let s = read(&d, 0, d.len());
        assert_eq!(s.points.len(), 12, "{s:?}");
        assert_eq!(s.inconsistent, 0);
        assert_eq!(
            s.curves,
            [
                Curve::Spline {
                    start: 2,
                    end: 3,
                    index: 0
                },
                Curve::Spline {
                    start: 4,
                    end: 5,
                    index: 1
                },
                Curve::Spline {
                    start: 4,
                    end: 11,
                    index: 2
                },
            ]
        );
        assert_eq!(s.construction, [false, true, false]);
        assert_eq!(s.segment_ids, [vec![24], vec![0], vec![30]]);
        let (copy, piece) = (&s.splines[1], &s.splines[2]);
        // The record's whole curve: 32 control points from 4 to 5.
        assert_eq!((copy.degree, copy.poles.len()), (3, 32));
        assert!(distance(copy.poles[0], s.points[4]) < 1e-12);
        assert!(distance(copy.poles[31], s.points[5]) < 1e-12);
        // The part from 4 to 11: 27 control points of the same degree, on
        // the record's curve within the 0.8 µm its end moved.
        assert_eq!((piece.degree, piece.poles.len()), (3, 27));
        assert_eq!(piece.knots.len(), 31);
        assert_eq!(piece.poles[0], s.points[4]);
        assert_eq!(piece.poles[26], s.points[11]);
        for i in 0..=16 {
            let p = piece.point(i as f64 / 16.0);
            assert!(copy.nearest(p).1 < 1e-6, "{i}: {p:?}");
        }
        // Its middle is the curve's own: the part is cut, not drawn anew.
        assert!(copy.nearest(piece.point(0.5)).1 < 1e-11);
        // Past 11 the record's curve runs on 61 mm: the part stops there.
        assert!(piece.nearest(s.points[5]).1 > 0.05);
    }

    /// A spline record that keeps its kind word but no knots (segment id 0)
    /// between the ends of another spline record of its sketch (segment id
    /// 25, 34 control points) is that spline written twice: one curve with
    /// both records' segment ids (read as a straight line over it before).
    /// Alone it is a spline kept by its ends.
    const KNOTLESS: &str = concat!(
        "0000000000000500010001000000000080bf00000500000000000000000000000000000000f03f0000010000000000000000",
        "000000f0bf020000000400000000000000000000000000000000408fc00000000000408fc000000000000000000900000000",
        "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000010000",
        "0000000000000000000000ffffffff0000000001000000000000000000000000000000000000000000000000000000000000",
        "000000",
    );

    /// The spline between the same ends, its record's bytes up to 12 after
    /// its control points.
    const TWIN: &str = concat!(
        "0200000000000400020001000100000080bf00000400000000000000000000000000000000f03f0000010001000000000000",
        "000000f0bf020000000400089702003c810000ffffffff000000003c810100ffffffff000000000100010000000000000000",
        "0000408fc00000000000408fc000000000000000000900000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000010026000000000000000000000000000000000000000000000000",
        "0000000000000000000000451f3ef45301b13f34b50fb9cc81b93fc917f827fa00c13f76bc4ef70141c53f2dab2a35f880c9",
        "3f1fce3968e6c0cd3fc7476df15e00d13f762352024720d33fd9214be32840d53f0a6747200660d73f9e1e2372e27fd93f7d",
        "e5fa0ebc9fdb3f6b4ef0a794bfdd3fda35650f6ddfdf3f1e046e1ea3ffe03f7a752bde900fe23facf4a7ce811fe33fe6da60",
        "32742fe43f420b09116a3fe53fb7538d30644fe63f809fb5ba605fe73f10150bde686fe83fcf334b63747fe93f8d66e57b83",
        "8fea3f805216779e9feb3f3b919a99b8afec3f639db74becbfed3f6bd0d0fda575ee3fea9db0245fd1ee3fea2b361d2e2eef",
        "3f0597d76c07d7ef3f0597d76c07d7ef3f0597d76c07d7ef3f0597d76c07d7ef3f2200000065a7290ce05a62bca4703d0ad7",
        "a3a03f0000000000000000088a3801e87894bf1fa1d677ab1aa13f00000000000000007f3577439499a9bffabcbfba3680a1",
        "3f000000000000000045ba84670e0ab7bf1ac6e2720233a23f000000000000000055877d264db8bebf85d150275695a23f00",
        "00000000000000ed2adc792933c3bf5ea47ee21bfba23f00000000000000000aa9a8a63b0ac7bf7567b773844fa33f000000",
        "0000000000da4740783be1cabfdd96aecf06a7a33f00000000000000001d0c7d0250b8cebfa45f782207e4a33f0000000000",
        "00000009e55af9aa47d1bf46f7ae1fbd21a43f0000000000000000787926073133d3bf182c60bcc94fa43f00000000000000",
        "00f8b01c30b81ed5bfcecf2f5d226da43f0000000000000000d83a6ffd3b0ad7bf3c2735914f8ea43f0000000000000000d9",
        "017033c2f5d8bfe38e6390349da43f00000000000000004c833b8d47e1dabf2ad24f6fc1a2a43f00000000000000009d8614",
        "31cdccdcbf6e104559fba4a43f0000000000000000eaf8d9c052b8debfc2036ec98696a43f0000000000000000fa9c872eed",
        "51e0bf2918fb377a7fa43f00000000000000005b5ec987ae47e1bf7ab317e3d64ca43f00000000000000005a7d6f3e723de2",
        "bf4ee27292301ba43f000000000000000037c1f6633533e3bf24673d6ad9d9a33f0000000000000000ea146e23f628e4bf36",
        "645dfea387a33f000000000000000065c0507cbe1ee5bfdec5bce7f439a33f00000000000000007baf74097c14e6bf9c1823",
        "1eb1c3a23f00000000000000005a1d8a583e0ae7bfe0d7df99fc4da23f00000000000000004691a75a0700e8bf9e4cfd4c48",
        "d7a13f0000000000000000d4e09b1bbef5e8bf32e5fc4ea93ca13f000000000000000088b8d91099ebe9bf49a8e462cfbca0",
        "3f0000000000000000287e6809fbc5eabffe597022b512a03f000000000000000071891112646aebbf7e30b7d761369f3f00",
        "000000000000005ea5451b91d7ebbfdc265b4af2179d3f000000000000000027247714543fecbf28ae65513e1d9a3f000000",
        "0000000000b177f0e6d48becbf9ebc0627a9ad973f00000000000000009999757b23bbecbf6c6ce4832052953f0000000000",
        "000000000000000000000002000000",
    );

    #[test]
    fn a_spline_record_without_knots() {
        let (a, b) = (
            (-7.960204194457795e-18, 0.0325),
            (-0.897844067699043, 0.02082110219008053),
        );
        let mut d = Vec::new();
        record(&mut d, 0, 1, &point(a.0, a.1));
        record(&mut d, 0, 2, &point(b.0, b.1));
        record(&mut d, 0, 5, &hex(KNOTLESS));
        let alone = d.clone();
        record(&mut d, 25, 10, &hex(TWIN));
        let s = read(&d, 0, d.len());
        assert_eq!(s.inconsistent, 0);
        assert_eq!(
            s.curves,
            [Curve::Spline {
                start: 0,
                end: 1,
                index: 0
            }]
        );
        assert_eq!(s.splines[0].poles.len(), 34);
        assert_eq!(s.segment_ids, [vec![0, 25]]);
        assert_eq!(s.line_places, [Some(0), Some(0)]);
        assert_eq!(s.construction, [false]);
        let s = read(&alone, 0, alone.len());
        assert_eq!(
            s.curves,
            [Curve::Spline {
                start: 0,
                end: 1,
                index: 0
            }]
        );
        assert!(s.splines[0].ends_only());
        assert_eq!(s.splines[0].poles, [s.points[0], s.points[1]]);
        assert_eq!(s.line_ids, [None]);
    }

    /// The knot insertion keeps the curve: a cubic of two spans cut between
    /// two parameters runs through the same points, and run back the other
    /// way.
    #[test]
    fn a_part_of_a_curve() {
        let sp = Spline {
            degree: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0],
            poles: [(0.0, 0.0), (1.0, 2.0), (2.0, -1.0), (3.0, 2.0), (4.0, 0.0)]
                .map(|(x, y)| Point { x, y })
                .to_vec(),
        };
        let part = sp.between(0.2, 0.7).expect("the part");
        assert!(part.valid());
        for i in 0..=10 {
            let t = 0.2 + 0.05 * i as f64;
            let (p, q) = (sp.point_at(t), part.point_at(t));
            assert!(distance(p, q) < 1e-12, "{t}: {p:?} {q:?}");
        }
        let back = part.reversed();
        let (lo, hi) = back.range();
        assert!(distance(back.point_at(lo), sp.point_at(0.7)) < 1e-12);
        assert!(distance(back.point_at(hi), sp.point_at(0.2)) < 1e-12);
        // Ends on the curve: the part between them, from the first.
        let (from, to) = (sp.point_at(0.7), sp.point_at(0.2));
        let cut = sp.between_ends(from, to).expect("between the ends");
        assert_eq!(cut.poles[0], from);
        assert_eq!(cut.poles[cut.poles.len() - 1], to);
        assert!(distance(cut.point(0.5), sp.point_at(0.45)) < 1e-9);
        // An end 0.02 mm off the curve: none.
        let off = Point {
            x: to.x,
            y: to.y + 2e-5,
        };
        assert!(sp.between_ends(from, off).is_none());
    }
}

#[cfg(test)]
mod aid_tests {
    use super::*;

    /// The square (0, 0) to (40, 20) mm, its sides with segment ids 1 to 4
    /// (or without the last), and a line from its corner (0, 0) out to
    /// (-8, 30): of segment id `aid.0`, drawn with the kind word `aid.1`.
    fn read_with_aid(sides: usize, aid: (u32, [u8; 4])) -> Sketch {
        let mut d = Vec::new();
        let mut number = 0;
        let mut record = |id: u32, kind: [u8; 4], rest: &[u8]| {
            number += 1;
            d.extend_from_slice(&id.to_le_bytes());
            d.extend_from_slice(&i32::to_le_bytes(number));
            d.extend_from_slice(&[
                0xff, 0xff, 0x1f, 0x00, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00,
                0x00, 0x80, 0xbf,
            ]);
            // The 31 bytes before a record's 1.0, its kind words 6 on.
            d.extend_from_slice(&[0; 6]);
            d.extend_from_slice(&kind);
            d.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0x80, 0xbf, 0, 0, 4, 0, 0, 0]);
            d.extend_from_slice(&[0; 7]);
            d.extend_from_slice(&ONE);
            d.extend_from_slice(&[0; 8]);
            d.extend_from_slice(rest);
        };
        let thick = [4, 0, 2, 0];
        for (x, y) in [
            (0.0, 0.0),
            (0.04, 0.0),
            (0.04, 0.02),
            (0.0, 0.02),
            (-0.008, 0.03),
        ] {
            let mut p = vec![0x1e, 0x00];
            p.extend_from_slice(&f64::to_le_bytes(x));
            p.extend_from_slice(&f64::to_le_bytes(y));
            p.extend_from_slice(&[0; 12]);
            record(0, thick, &p);
        }
        let line = |a: u16, b: u16| {
            let mut r = a.to_le_bytes().to_vec();
            r.extend_from_slice(&b.to_le_bytes());
            r.extend_from_slice(&1u32.to_le_bytes());
            r.extend_from_slice(&(-1.0f64).to_le_bytes());
            r.extend_from_slice(&[0; 16]);
            r
        };
        for (k, (a, b)) in [(0, 1), (1, 2), (2, 3), (3, 0)]
            .into_iter()
            .take(sides)
            .enumerate()
        {
            record(k as u32 + 1, thick, &line(a, b));
        }
        record(aid.0, aid.1, &line(0, 4));
        read(&d, 0, d.len())
    }

    /// A thin line without a segment id beside an outline that closes
    /// without it is construction geometry (it cut a sliver off the
    /// profile); a thick one, one with an id, and one beside an open
    /// outline stay drawn.
    #[test]
    fn a_thin_line_without_an_id_beside_a_closed_outline_is_an_aid() {
        let (thin, thick) = ([5, 0, 1, 0], [4, 0, 2, 0]);
        let s = read_with_aid(4, (0, thin));
        assert_eq!(s.curves.len(), 5, "{s:?}");
        assert_eq!(s.construction, [false, false, false, false, true]);
        for (sides, aid) in [(4, (0, thick)), (4, (7, thin)), (3, (0, thin))] {
            let s = read_with_aid(sides, aid);
            assert_eq!(s.curves.len(), sides + 1, "{s:?}");
            assert!(s.construction.iter().all(|c| !c), "{sides} {aid:?}: {s:?}");
        }
    }
}

/// Ellipses (mitcad#6526).
#[cfg(test)]
mod ellipse_tests {
    use super::*;

    fn points(at: &[[f64; 2]]) -> Vec<Point> {
        at.iter().map(|p| Point { x: p[0], y: p[1] }).collect()
    }

    /// NIST's CTC 2: the bytes after the -1.0 of its ellipse's record, 180 x
    /// 240 mm about (185, 200) mm.
    const RECORD: [u8; 14] = [1, 0, 0, 0, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0];

    /// An elliptical arc runs counter-clockwise between its ends.
    #[test]
    fn an_elliptical_arc() {
        let p = points(&[
            [0.0, 0.0],
            [0.0, 0.02],
            [-0.05, 0.0],
            [0.0, -0.02],
            [0.05, 0.0],
        ]);
        let record = EllipseRecord::at(&RECORD, 0).expect("an ellipse's record");
        let (e, sp) = record.read(&p, 4, 1).expect("a quarter");
        assert!(!e.whole);
        let half = 0.5f64.sqrt();
        let middle = sp.point(0.5);
        assert!((middle.x - 0.05 * half).abs() < 1e-8 && (middle.y - 0.02 * half).abs() < 1e-8);
        let (_, sp) = record.read(&p, 1, 4).expect("the rest");
        let middle = sp.point(0.5);
        assert!((middle.x + 0.05 * half).abs() < 1e-8 && (middle.y + 0.02 * half).abs() < 1e-8);
    }
}
