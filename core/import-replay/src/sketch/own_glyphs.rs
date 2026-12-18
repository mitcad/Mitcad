// SPDX-License-Identifier: MIT
//! The letters a `.f3d` file's texts were drawn with (mitcad#3875).
//!
//! A `.f3d` text keeps its string, font and placement, not its glyph
//! outlines: the import lays it out with the installed font. Where the
//! installed font is another version of the file's (a reported spring
//! generator's digits 3 and 8: the same heights, but up to 0.015 mm off at
//! the shoulders), the letters the replay extrudes lie beyond the import's
//! geometric tolerance from the file's, and the bodies after them take the
//! file's stored bodies. The file's letters are in its history: the state
//! after the item that extrudes the text holds them as edges in planes
//! parallel to the sketch's: where the extrusion starts (the letters'
//! footprint on the face they stand on or are cut into: the sketch's
//! plane, the start offset's or the face the extrusion starts from) and
//! where it ends (their tops). When the extrusion is replayed, so that the
//! face it starts from is there, those edges, the state's edges that lie
//! in such a plane ([`letter_planes`]), are taken as the text's own
//! outlines ([`StoredGlyphs::own`]): each one in its character's glyph
//! frame, so the text laid out from them puts the file's letters where the
//! file has them, whatever font the computer has; each of the file's edges,
//! a B-spline of several spans, stays one curve of the text
//! ([`StoredGlyph::runs`](mitcad_model::sketch::StoredGlyph::runs)), so the
//! extrusion has the file's faces. The sketch is edited so
//! before the extrusion's definitions are evaluated.
//!
//! A text is left as it is unless every contour of its letters has exactly
//! one of the file's outlines near it, all of them lines and polynomial
//! B-splines of degree three at most (exact Bézier pieces), and at least
//! one lies beyond the geometric tolerance from the installed font's.
//!
//! A text whose font is not installed (mitcad#5030: a font of another
//! system) is laid out with the substitute font, whose letters stand
//! elsewhere and are shaped otherwise: no file outline lies near them. Its
//! contours take the file's outlines about the text by their order along
//! it instead ([`in_order_counterparts`]): the glyphs in turn, each with as
//! many letters' pieces (an outline with its counters) as its own contours
//! make. In the substitute glyphs' frames the file's letters are laid out
//! where the file has them, as above, so the text is drawn with the file's
//! letters whatever fonts the computer has.

use mitcad_model::kernel::FontGlyphs;
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::sketch::text::{self, PlacedContour};
use mitcad_model::sketch::{SketchText, StoredGlyphs};
use mitcad_model::{Curve3, SketchFrame};

/// A Bézier piece in the sketch's plane: two control points for a line,
/// three or four for a quadratic or cubic curve.
pub(crate) type Piece = Vec<[f64; 2]>;

/// A closed outline of the file's letters: its pieces end to end, and
/// how many pieces in a row make each of the file's edges (`runs`, in
/// order), which the text keeps as one curve each
/// ([`StoredGlyph::runs`](mitcad_model::sketch::StoredGlyph::runs)).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outline {
    pub pieces: Vec<Piece>,
    pub runs: Vec<u32>,
}

impl Outline {
    /// The outline run the other way round.
    pub(crate) fn reversed(&self) -> Outline {
        Outline {
            pieces: self
                .pieces
                .iter()
                .rev()
                .map(|p| p.iter().rev().copied().collect())
                .collect(),
            runs: self.runs.iter().rev().copied().collect(),
        }
    }
}

/// How far apart two pieces' ends may be and still meet (mm): the file's
/// edges share their vertices within the modelling tolerance.
const MEET: f64 = 1e-4;

/// How near the file's outline must be to an installed glyph contour to be
/// its counterpart, as a share of the text's height (another version of a
/// font moves its outlines by a fraction of a percent of the height).
const NEAR: f64 = 0.02;

/// Samples along a piece for the distances between outlines.
const SAMPLES: usize = 24;

/// How far the text laid out from its own outlines may lie from the
/// file's, as a share of the import's geometric tolerance: the layout's
/// alignment by the letters' extent places them a little otherwise than
/// the file where the file's letters' extent is not centred as the layout
/// centres it ([`own_outlines`]).
const LAID_OUT: f64 = 0.1;

/// How far from the plane of the letters an edge may lie and still be in
/// it (mm): the file's edges on a face lie on its plane.
const IN_PLANE: f64 = 1e-6;

/// A model-space curve as Bézier pieces in the sketch's plane (its
/// coordinates along the frame's axes): a line, or a polynomial B-spline
/// of degree one to three split at its knots. None for any other curve.
pub(crate) fn bezier_pieces(curve: &Curve3, frame: &SketchFrame) -> Option<Vec<Piece>> {
    let at = |p: &[f64; 3]| {
        let d = [
            p[0] - frame.origin[0],
            p[1] - frame.origin[1],
            p[2] - frame.origin[2],
        ];
        [
            d[0] * frame.x_axis[0] + d[1] * frame.x_axis[1] + d[2] * frame.x_axis[2],
            d[0] * frame.y_axis[0] + d[1] * frame.y_axis[1] + d[2] * frame.y_axis[2],
        ]
    };
    match curve {
        Curve3::Line { start, end } => Some(vec![vec![at(start), at(end)]]),
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let rational = weights
                .first()
                .is_some_and(|w0| weights.iter().any(|w| (w - w0).abs() > 1e-12 * w0.abs()));
            if rational {
                return None;
            }
            let poles: Vec<[f64; 2]> = poles.iter().map(at).collect();
            bspline_beziers(usize::try_from(*degree).ok()?, &poles, knots)
        }
        _ => None,
    }
}

/// A clamped polynomial B-spline of degree one to three as its Bézier
/// pieces: every inner knot inserted until it is `degree` times there
/// (Boehm's knot insertion, exact). None for another degree, a knot vector
/// that does not fit the poles or is not clamped.
pub(crate) fn bspline_beziers(
    degree: usize,
    poles: &[[f64; 2]],
    knots: &[f64],
) -> Option<Vec<Piece>> {
    let p = degree;
    if !(1..=3).contains(&p) || poles.len() < p + 1 || knots.len() != poles.len() + p + 1 {
        return None;
    }
    let last = knots.len() - 1;
    let clamped = knots[..=p].iter().all(|k| *k == knots[0])
        && knots[last - p..].iter().all(|k| *k == knots[last]);
    if !clamped || knots.windows(2).any(|w| w[1] < w[0]) {
        return None;
    }
    let mut knots = knots.to_vec();
    let mut ctrl = poles.to_vec();
    // The inner knots' distinct values and how often each is there.
    let mut inner: Vec<(f64, usize)> = Vec::new();
    for &k in &knots[p + 1..knots.len() - p - 1] {
        match inner.last_mut() {
            Some((v, m)) if *v == k => *m += 1,
            _ => inner.push((k, 1)),
        }
    }
    for (u, m) in inner {
        for _ in m..p {
            insert_knot(p, &mut knots, &mut ctrl, u);
        }
    }
    let pieces: Vec<Piece> = ctrl
        .windows(p + 1)
        .step_by(p)
        .map(<[[f64; 2]]>::to_vec)
        .filter(|piece| piece.iter().any(|q| dist(*q, piece[0]) > 1e-12))
        .collect();
    (!pieces.is_empty()).then_some(pieces)
}

/// Inserts the knot `u` (inside the knot vector) once.
fn insert_knot(p: usize, knots: &mut Vec<f64>, ctrl: &mut Vec<[f64; 2]>, u: f64) {
    let Some(k) = knots.iter().rposition(|&t| t <= u) else {
        return;
    };
    let mut q = Vec::with_capacity(ctrl.len() + 1);
    for i in 0..=ctrl.len() {
        if i + p <= k {
            q.push(ctrl[i]);
        } else if i > k {
            q.push(ctrl[i - 1]);
        } else {
            let a = (u - knots[i]) / (knots[i + p] - knots[i]);
            let (s, e) = (ctrl[i - 1], ctrl[i]);
            q.push([s[0] + a * (e[0] - s[0]), s[1] + a * (e[1] - s[1])]);
        }
    }
    knots.insert(k + 1, u);
    *ctrl = q;
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The closed outlines the file's edges make end to end (each edge its
/// Bézier pieces; the ends of two edges within [`MEET`] put on one point).
/// Edges that close no outline are left out.
pub(crate) fn outlines(mut edges: Vec<Vec<Piece>>) -> Vec<Outline> {
    edges.retain(|e| e.iter().all(|p| !p.is_empty()) && !e.is_empty());
    let first = |e: &[Piece]| e[0][0];
    let last = |e: &[Piece]| *e[e.len() - 1].last().expect("a piece");
    let mut out = Vec::new();
    while let Some(edge) = edges.pop() {
        let start = first(&edge);
        let mut chain = vec![edge];
        loop {
            let end = last(chain.last().expect("an edge"));
            if dist(end, start) <= MEET {
                break;
            }
            let next = edges.iter().enumerate().find_map(|(i, e)| {
                if dist(first(e), end) <= MEET {
                    Some((i, false))
                } else if dist(last(e), end) <= MEET {
                    Some((i, true))
                } else {
                    None
                }
            });
            let Some((i, reversed)) = next else {
                break;
            };
            let mut e = edges.swap_remove(i);
            if reversed {
                e.reverse();
                for p in &mut e {
                    p.reverse();
                }
            }
            chain.push(e);
        }
        if dist(last(chain.last().expect("an edge")), start) > MEET {
            continue;
        }
        // The ends that meet on one point.
        let n = chain.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let m = {
                let (a, b) = (last(&chain[i]), first(&chain[j]));
                [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
            };
            let tail = chain[i].len() - 1;
            *chain[i][tail].last_mut().expect("a piece") = m;
            chain[j][0][0] = m;
        }
        out.push(Outline {
            runs: chain.iter().map(|e| e.len() as u32).collect(),
            pieces: chain.into_iter().flatten().collect(),
        });
    }
    out
}

/// A point of a Bézier piece (de Casteljau).
fn bezier_at(piece: &[[f64; 2]], t: f64) -> [f64; 2] {
    let mut v = piece.to_vec();
    for n in (1..v.len()).rev() {
        for i in 0..n {
            v[i] = [
                v[i][0] + t * (v[i + 1][0] - v[i][0]),
                v[i][1] + t * (v[i + 1][1] - v[i][1]),
            ];
        }
    }
    v[0]
}

/// Points along an outline.
fn outline_points(outline: &Outline) -> Vec<[f64; 2]> {
    outline
        .pieces
        .iter()
        .flat_map(|piece| (0..SAMPLES).map(move |i| bezier_at(piece, i as f64 / SAMPLES as f64)))
        .collect()
}

/// Points along a placed contour's pieces.
fn contour_points(parts: &[Curve2]) -> Vec<[f64; 2]> {
    parts
        .iter()
        .flat_map(|c| {
            let (t0, t1) = c.domain();
            (0..SAMPLES).map(move |i| c.point(t0 + (t1 - t0) * i as f64 / SAMPLES as f64))
        })
        .collect()
}

/// The distance of a point from a closed polyline.
fn from_polyline(p: [f64; 2], line: &[[f64; 2]]) -> f64 {
    let n = line.len();
    (0..n)
        .map(|i| {
            let (a, b) = (line[i], line[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let t = if len2 > 0.0 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            dist(p, [a[0] + t * d[0], a[1] + t * d[1]])
        })
        .fold(f64::INFINITY, f64::min)
}

/// The largest distance between two closed outlines given by points along
/// them, both ways.
fn apart(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
    let one = |from: &[[f64; 2]], to: &[[f64; 2]]| {
        from.iter()
            .map(|p| from_polyline(*p, to))
            .fold(0.0, f64::max)
    };
    one(a, b).max(one(b, a))
}

/// The lowest and the highest x and y of points.
type Bounds = ([f64; 2], [f64; 2]);

fn bounds(points: &[[f64; 2]]) -> Bounds {
    points.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    )
}

/// The file's outline of each placed contour (by index into `outlines`)
/// and how far it lies from the contour (mm): the one outline within
/// `near` of it. None when a contour has none or several, or two contours
/// would share one.
pub(crate) fn counterparts(
    contours: &[PlacedContour],
    outlines: &[Outline],
    near: f64,
) -> Option<Vec<(usize, f64)>> {
    let theirs: Vec<(Vec<[f64; 2]>, Bounds)> = outlines
        .iter()
        .map(|o| {
            let points = outline_points(o);
            let b = bounds(&points);
            (points, b)
        })
        .collect();
    let mut found: Vec<(usize, f64)> = Vec::with_capacity(contours.len());
    for contour in contours {
        let ours = contour_points(&contour.parts);
        let (lo, hi) = bounds(&ours);
        let mut near_ones = theirs
            .iter()
            .enumerate()
            .filter_map(|(i, (points, (l, h)))| {
                let boxes =
                    (0..2).all(|a| (l[a] - lo[a]).abs() <= near && (h[a] - hi[a]).abs() <= near);
                if !boxes {
                    return None;
                }
                let d = apart(&ours, points);
                (d <= near).then_some((i, d))
            });
        let one = near_ones.next()?;
        if near_ones.next().is_some() || found.iter().any(|(i, _)| *i == one.0) {
            return None;
        }
        found.push(one);
    }
    Some(found)
}

/// How far beyond the substitute font's letters (mitcad#5030) the file's
/// may lie and still be the text's: this share of the text's height, plus
/// [`SUBSTITUTE_STRETCH`] of the substitute text's extent (another font's
/// advances lay the letters out shorter or longer).
const SUBSTITUTE_REACH: f64 = 2.0;

/// See [`SUBSTITUTE_REACH`].
const SUBSTITUTE_STRETCH: f64 = 0.25;

/// The largest ratio of the areas of a file's letter contour and the
/// substitute font's contour it stands for: another font's letters, the
/// same characters at the same height.
const AREA_RATIO: f64 = 3.0;

/// The most contours of one glyph matched by their places (all their
/// orders are tried).
const MAX_PERMUTED: usize = 6;

/// A closed outline as points along it, with its signed area and the
/// middle of its bounds.
struct Ring {
    points: Vec<[f64; 2]>,
    area: f64,
    centre: [f64; 2],
}

fn ring(points: Vec<[f64; 2]>) -> Ring {
    let n = points.len();
    let area = (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0;
    let (lo, hi) = bounds(&points);
    Ring {
        centre: [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0],
        points,
        area,
    }
}

/// Whether a point lies inside a closed polygon (even-odd).
fn inside(p: [f64; 2], polygon: &[[f64; 2]]) -> bool {
    let n = polygon.len();
    (0..n)
        .filter(|&i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % n]);
            (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        })
        .count()
        % 2
        == 1
}

/// Letters' pieces: each outer outline's index with the indices of the
/// counters directly inside it.
type LetterParts = Vec<(usize, Vec<usize>)>;

/// The letters' pieces of a set of closed outlines: each outline that is
/// no counter (inside an even number of the others) with the counters
/// directly inside it, as indices into `rings`. None where an outline lies
/// in another oddly (outlines that cross).
fn letter_parts(rings: &[&Ring]) -> Option<LetterParts> {
    // Each ring's innermost container (the smallest one around its first
    // point) and how many contain it.
    let mut parent: Vec<Option<usize>> = Vec::with_capacity(rings.len());
    let mut depth: Vec<usize> = Vec::with_capacity(rings.len());
    for (i, r) in rings.iter().enumerate() {
        let probe = *r.points.first()?;
        let around: Vec<usize> = (0..rings.len())
            .filter(|&j| j != i && inside(probe, &rings[j].points))
            .collect();
        depth.push(around.len());
        parent.push(around.into_iter().min_by(|&a, &b| {
            rings[a]
                .area
                .abs()
                .partial_cmp(&rings[b].area.abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        }));
    }
    let mut parts: LetterParts = depth
        .iter()
        .enumerate()
        .filter(|(_, d)| *d % 2 == 0)
        .map(|(i, _)| (i, Vec::new()))
        .collect();
    for (i, (d, p)) in depth.iter().zip(&parent).enumerate() {
        if d % 2 == 1 {
            let p = (*p)?;
            if depth[p] + 1 != *d {
                return None;
            }
            parts.iter_mut().find(|(o, _)| *o == p)?.1.push(i);
        }
    }
    Some(parts)
}

/// Where a point lies along a polyline: the length along it to the point's
/// foot, before its start and past its end along its first and last
/// segments.
fn along(p: [f64; 2], line: &[[f64; 2]]) -> f64 {
    if line.len() < 2 {
        return 0.0;
    }
    let last = line.len() - 2;
    let mut best = (f64::INFINITY, 0.0);
    let mut run = 0.0;
    for (i, w) in line.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]);
        let mut t = if len > 0.0 {
            ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (len * len)
        } else {
            0.0
        };
        if i > 0 {
            t = t.max(0.0);
        }
        if i < last {
            t = t.min(1.0);
        }
        let foot = [a[0] + t * d[0], a[1] + t * d[1]];
        let off = dist(p, foot);
        if off < best.0 {
            best = (off, run + t * len);
        }
        run += len;
    }
    best.1
}

/// The order of `theirs` that puts each next to the one of `ours` at the
/// same index, by their places relative to their own groups' middles
/// (`our_middle`, `their_middle`): the order of the least sum of
/// distances, all of them tried. None for more than [`MAX_PERMUTED`] or
/// lists of other lengths.
fn by_places(
    ours: &[[f64; 2]],
    our_middle: [f64; 2],
    theirs: &[[f64; 2]],
    their_middle: [f64; 2],
) -> Option<Vec<usize>> {
    let n = ours.len();
    if n != theirs.len() || n > MAX_PERMUTED {
        return None;
    }
    let rel = |p: [f64; 2], m: [f64; 2]| [p[0] - m[0], p[1] - m[1]];
    let mut order: Vec<usize> = (0..n).collect();
    let mut best: Option<(f64, Vec<usize>)> = None;
    // Every order (Heap's algorithm).
    let mut c = vec![0usize; n];
    let mut consider = |order: &[usize]| {
        let sum: f64 = (0..n)
            .map(|i| {
                dist(
                    rel(ours[i], our_middle),
                    rel(theirs[order[i]], their_middle),
                )
            })
            .sum();
        if best.as_ref().is_none_or(|(s, _)| sum < *s) {
            best = Some((sum, order.to_vec()));
        }
    };
    consider(&order);
    let mut i = 1;
    while i < n {
        if c[i] < i {
            if i % 2 == 0 {
                order.swap(0, i);
            } else {
                order.swap(c[i], i);
            }
            consider(&order);
            c[i] += 1;
            i = 1;
        } else {
            c[i] = 0;
            i += 1;
        }
    }
    best.map(|(_, o)| o)
}

/// The middle of the bounds of points.
fn middle(points: &[[f64; 2]]) -> [f64; 2] {
    let (lo, hi) = bounds(points);
    [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
}

/// Whether two areas are near enough in size ([`AREA_RATIO`]).
fn alike(a: f64, b: f64) -> bool {
    let (a, b) = (a.abs(), b.abs());
    a > 0.0 && b > 0.0 && a <= AREA_RATIO * b && b <= AREA_RATIO * a
}

/// The file's outline of each placed contour, as [`counterparts`] gives
/// them, for a text whose font is not installed (mitcad#5030): the
/// substitute font's letters stand elsewhere and are shaped otherwise, so
/// no outline lies near its contour. The file's letters are those of the
/// outlines about the substitute text (within [`SUBSTITUTE_REACH`]), taken
/// in their order along the text (along the line through the substitute
/// glyphs' middles): each glyph takes as many letters' pieces as its own
/// contours make (an outline with its counters), in that order, each piece
/// its own by its place in the glyph and each counter by its place in the
/// piece. None where the counts differ anywhere, or a piece's area is not
/// near its counterpart's ([`AREA_RATIO`]); the trace says which, with the
/// places and areas of both sides' contours (mitcad#5104).
pub(crate) fn in_order_counterparts(
    contours: &[PlacedContour],
    outlines: &[Outline],
    height: f64,
) -> Option<Vec<(usize, f64)>> {
    match in_order(contours, outlines, height) {
        Ok(found) => Some(found),
        Err(why) => {
            if crate::tracing() {
                eprintln!("import:   the file's letters not matched in order: {why}");
            }
            None
        }
    }
}

/// A ring's place and size for the trace: the middle of its bounds, its
/// signed area and its bounds (mm).
fn ring_text(r: &Ring) -> String {
    let (lo, hi) = bounds(&r.points);
    format!(
        "[{:.4}, {:.4}] area {:.5} within [{:.4}, {:.4}]..[{:.4}, {:.4}]",
        r.centre[0], r.centre[1], r.area, lo[0], lo[1], hi[0], hi[1]
    )
}

/// [`in_order_counterparts`], with why it finds none.
fn in_order(
    contours: &[PlacedContour],
    outlines: &[Outline],
    height: f64,
) -> Result<Vec<(usize, f64)>, String> {
    let ours: Vec<Ring> = contours
        .iter()
        .map(|c| ring(contour_points(&c.parts)))
        .collect();
    // The glyphs' contours, in the text's order.
    let mut glyphs: std::collections::BTreeMap<u32, Vec<usize>> = std::collections::BTreeMap::new();
    for (i, c) in contours.iter().enumerate() {
        let mitcad_model::topo::CurveId::Glyph { glyph, .. } = c.id else {
            return Err(format!("contour {i} is no glyph's"));
        };
        glyphs.entry(glyph).or_default().push(i);
    }
    let everything: Vec<[f64; 2]> = ours.iter().flat_map(|r| r.points.clone()).collect();
    if everything.is_empty() {
        return Err("the text has no contour".to_owned());
    }
    let (lo, hi) = bounds(&everything);
    let reach = SUBSTITUTE_REACH * height + SUBSTITUTE_STRETCH * dist(lo, hi);
    let all: Vec<Ring> = outlines.iter().map(|o| ring(outline_points(o))).collect();
    // Both sides' contours, for a trace of why they do not match.
    let sides = || {
        let mut text = format!(
            "the text within [{:.4}, {:.4}]..[{:.4}, {:.4}], reach {reach:.4}; its contours:",
            lo[0], lo[1], hi[0], hi[1]
        );
        for (i, c) in contours.iter().enumerate() {
            let glyph = match c.id {
                mitcad_model::topo::CurveId::Glyph { glyph, .. } => glyph.to_string(),
                _ => "-".to_owned(),
            };
            text.push_str(&format!(" #{i} glyph {glyph} {};", ring_text(&ours[i])));
        }
        text.push_str(" the file's outlines:");
        for (i, r) in all.iter().enumerate() {
            text.push_str(&format!(" #{i} {};", ring_text(r)));
        }
        text
    };
    let theirs: Vec<(usize, &Ring)> = all
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            let (l, h) = bounds(&r.points);
            (0..2).all(|a| l[a] >= lo[a] - reach && h[a] <= hi[a] + reach)
        })
        .collect();
    let their_rings: Vec<&Ring> = theirs.iter().map(|(_, r)| *r).collect();
    let Some(mut their_parts) = letter_parts(&their_rings) else {
        return Err(format!(
            "the file's outlines about the text cross ({})",
            sides()
        ));
    };
    // Each glyph's pieces (indices into `ours`) and its middle.
    let mut our_glyphs: Vec<(LetterParts, [f64; 2])> = Vec::new();
    for (glyph, list) in &glyphs {
        let rings: Vec<&Ring> = list.iter().map(|&i| &ours[i]).collect();
        let Some(parts) = letter_parts(&rings) else {
            return Err(format!("the contours of glyph {glyph} cross ({})", sides()));
        };
        let parts: LetterParts = parts
            .into_iter()
            .map(|(o, holes)| (list[o], holes.into_iter().map(|h| list[h]).collect()))
            .collect();
        let points: Vec<[f64; 2]> = list.iter().flat_map(|&i| ours[i].points.clone()).collect();
        our_glyphs.push((parts, middle(&points)));
    }
    let count: usize = our_glyphs.iter().map(|(parts, _)| parts.len()).sum();
    if count != their_parts.len() {
        return Err(format!(
            "the text's glyphs make {count} letters' pieces, the file's {} outlines within \
             reach of {} make {} ({})",
            theirs.len(),
            all.len(),
            their_parts.len(),
            sides()
        ));
    }
    let path: Vec<[f64; 2]> = our_glyphs.iter().map(|(_, m)| *m).collect();
    their_parts.sort_by(|a, b| {
        along(their_rings[a.0].centre, &path)
            .partial_cmp(&along(their_rings[b.0].centre, &path))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut found: Vec<Option<(usize, f64)>> = vec![None; contours.len()];
    let mut pair = |our: usize, their: usize| -> Result<(), String> {
        let (o, t) = (&ours[our], their_rings[their]);
        if found[our].is_some() {
            return Err(format!("contour {our} paired twice"));
        }
        if !alike(o.area, t.area) {
            return Err(format!(
                "contour {our}'s area {:.5} and the file's outline {}'s {:.5} differ more than \
                 {AREA_RATIO} times",
                o.area, theirs[their].0, t.area
            ));
        }
        found[our] = Some((theirs[their].0, apart(&o.points, &t.points)));
        Ok(())
    };
    let mut next = 0;
    for (g, (parts, _)) in our_glyphs.iter().enumerate() {
        let run = &their_parts[next..next + parts.len()];
        next += parts.len();
        let our_centres: Vec<[f64; 2]> = parts.iter().map(|(o, _)| ours[*o].centre).collect();
        let their_centres: Vec<[f64; 2]> =
            run.iter().map(|(o, _)| their_rings[*o].centre).collect();
        let Some(order) = by_places(
            &our_centres,
            middle(&our_centres),
            &their_centres,
            middle(&their_centres),
        ) else {
            return Err(format!(
                "glyph {g} (counted from 0) has {} pieces, which have no order among the \
                 file's ({})",
                parts.len(),
                sides()
            ));
        };
        for (k, (our_outer, our_holes)) in parts.iter().enumerate() {
            let (their_outer, their_holes) = &run[order[k]];
            pair(*our_outer, *their_outer).map_err(|e| format!("{e} ({})", sides()))?;
            let a: Vec<[f64; 2]> = our_holes.iter().map(|h| ours[*h].centre).collect();
            let b: Vec<[f64; 2]> = their_holes.iter().map(|h| their_rings[*h].centre).collect();
            let Some(holes) = by_places(
                &a,
                ours[*our_outer].centre,
                &b,
                their_rings[*their_outer].centre,
            ) else {
                return Err(format!(
                    "contour {our_outer} has {} counters, the file's outline {} has {} ({})",
                    a.len(),
                    theirs[*their_outer].0,
                    b.len(),
                    sides()
                ));
            };
            for (j, h) in our_holes.iter().enumerate() {
                pair(*h, their_holes[holes[j]]).map_err(|e| format!("{e} ({})", sides()))?;
            }
        }
    }
    found
        .into_iter()
        .enumerate()
        .map(|(i, f)| f.ok_or_else(|| format!("contour {i} has no counterpart")))
        .collect()
}

/// The signed area of an outline's control polygon (positive
/// counter-clockwise): its direction.
fn turning(outline: &[Piece]) -> f64 {
    let points: Vec<[f64; 2]> = outline.iter().flat_map(|p| p.iter().copied()).collect();
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// The inverse of a glyph frame of [`text::glyph_frames`]: the sketch's
/// point in the glyph's units.
fn into_glyph(m: &[f64; 6], q: [f64; 2]) -> Option<[f64; 2]> {
    let det = m[0] * m[4] - m[1] * m[3];
    if det.abs() < 1e-300 {
        return None;
    }
    let (x, y) = (q[0] - m[2], q[1] - m[5]);
    Some([(m[4] * x - m[1] * y) / det, (m[0] * y - m[3] * x) / det])
}

/// The file's outlines of a text, matched to its contours as the installed
/// font gives them ([`counterparts`]).
pub(crate) struct Matched<'a> {
    /// The installed font's contours where the text lays them out.
    pub contours: &'a [PlacedContour],
    /// The file's outline of each, in the same order.
    pub outlines: Vec<&'a Outline>,
}

/// The text's own outlines ([`StoredGlyphs::own`]) from the file's
/// outlines of its letters: each in the glyph frame its character has
/// where the installed font lays the text out, with the installed font's
/// advances and vertical metrics (`installed`, as the text is laid out
/// with it). The result is laid out again and must give the file's
/// outlines within `limit` (mm): a text aligned by its letters' extent
/// (the `.f3d` import's) moves with the letters, by how far the file's
/// letters' extent lies from where the layout centres it, which no glyph
/// frame takes back. `points` and `curves` are the solved sketch.
pub(crate) fn own_outlines(
    text_def: &SketchText,
    installed: &FontGlyphs,
    matched: &Matched<'_>,
    points: &std::collections::BTreeMap<mitcad_model::EntityUid, [f64; 2]>,
    curves: &std::collections::BTreeMap<mitcad_model::EntityUid, Curve2>,
    limit: f64,
) -> Result<StoredGlyphs, String> {
    let mut own = text::to_stored(text_def, installed);
    own.own = true;
    // Each contour's glyph and its place among the glyph's contours.
    type Slot<'o> = (usize, &'o Outline, bool);
    let mut by_glyph: Vec<Vec<Slot<'_>>> = vec![Vec::new(); own.glyphs.len()];
    for (contour, outline) in matched.contours.iter().zip(&matched.outlines) {
        let mitcad_model::topo::CurveId::Glyph {
            glyph, contour: j, ..
        } = contour.id
        else {
            return Err("a contour that is no glyph's".to_owned());
        };
        let k = glyph as usize;
        let slot = by_glyph
            .get_mut(k)
            .ok_or_else(|| "a contour of a glyph the text does not have".to_owned())?;
        // The installed contour's direction, which the file's takes.
        let along = turning(&[contour.parts.iter().flat_map(curve_points).collect()]);
        slot.push((j as usize, *outline, along >= 0.0));
    }
    for (k, glyph) in own.glyphs.iter().enumerate() {
        if by_glyph[k].len() != glyph.contours.len() {
            return Err(format!(
                "character {k}: {} of its {} contours have the file's outline",
                by_glyph[k].len(),
                glyph.contours.len()
            ));
        }
    }
    let frames = text::glyph_frames(text_def, &text::stored_font(&own), points, curves)?;
    for (k, m) in &frames {
        let Some(list) = by_glyph.get(*k) else {
            continue;
        };
        let mut contours = vec![Vec::new(); list.len()];
        let mut runs = vec![Vec::new(); list.len()];
        for (j, outline, ccw) in list {
            let mut local = Outline {
                pieces: Vec::with_capacity(outline.pieces.len()),
                runs: outline.runs.clone(),
            };
            for piece in &outline.pieces {
                local.pieces.push(
                    piece
                        .iter()
                        .map(|q| into_glyph(m, *q))
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(|| format!("character {k} has no size"))?,
                );
            }
            if (turning(&local.pieces) >= 0.0) != *ccw {
                local = local.reversed();
            }
            if *j >= list.len() {
                return Err(format!("character {k}: contour {j} out of order"));
            }
            contours[*j] = local.pieces;
            runs[*j] = local.runs;
        }
        own.glyphs[*k].contours = contours;
        own.glyphs[*k].runs = runs;
    }
    // The text laid out from them: the file's outlines.
    let laid = text::layout(text_def, &text::stored_font(&own), points, curves)?;
    let placed = laid.before_merge().unwrap_or(laid);
    let mut worst = 0.0f64;
    for (contour, outline) in matched.contours.iter().zip(&matched.outlines) {
        let Some(again) = placed.contours.iter().find(|c| c.id == contour.id) else {
            return Err(format!("contour {} is not laid out again", contour.id));
        };
        // Control point by control point, in either direction.
        let laid: Vec<[f64; 2]> = again.parts.iter().flat_map(curve_points).collect();
        let off = |o: &Outline| -> f64 {
            let file: Vec<[f64; 2]> = o.pieces.iter().flat_map(|p| p.iter().copied()).collect();
            if file.len() != laid.len() {
                return f64::INFINITY;
            }
            file.iter()
                .zip(&laid)
                .map(|(a, b)| dist(*a, *b))
                .fold(0.0, f64::max)
        };
        worst = worst.max(off(outline).min(off(&outline.reversed())));
    }
    if worst > limit {
        return Err(format!(
            "laid out from the file's outlines the text lies {worst:.2e} mm from them"
        ));
    }
    Ok(own)
}

/// A placed piece's control points (a line's ends).
fn curve_points(c: &Curve2) -> Vec<[f64; 2]> {
    match c {
        Curve2::Line { a, b } => vec![*a, *b],
        Curve2::Nurbs(n) => n.control.clone(),
        other => {
            let (t0, t1) = other.domain();
            (0..=SAMPLES)
                .map(|i| other.point(t0 + (t1 - t0) * i as f64 / SAMPLES as f64))
                .collect()
        }
    }
}

/// How near the file's outlines must be to the installed font's contours
/// of a text of this height to be their counterparts (mm).
pub(crate) fn near(height: f64) -> f64 {
    NEAR * height
}

/// The contours of a text laid out from the installed font, as the font
/// gives them (before overlapping strokes are merged).
pub(crate) fn installed_contours(
    text_def: &SketchText,
    installed: &FontGlyphs,
    points: &std::collections::BTreeMap<mitcad_model::EntityUid, [f64; 2]>,
    curves: &std::collections::BTreeMap<mitcad_model::EntityUid, Curve2>,
) -> Result<Vec<PlacedContour>, String> {
    let laid = text::layout(text_def, installed, points, curves)?;
    Ok(laid.before_merge().unwrap_or(laid).contours)
}

/// The offsets from a text extrusion's sketch plane (mm, along the
/// sketch's normal) of the planes where its letters may stand as edges:
/// the sketch's plane, the plane the extrusion starts in (`face_start`,
/// the offset of the face it starts from where it starts from one, else
/// its start offset) and where each of its distance extents ends from
/// there (on either side: which way the file's side runs is not read
/// here). The plane that cuts the file's letters exactly is the one whose
/// section finds them.
pub(crate) fn letter_planes(d: &mitcad_dump::ExtrudeDetail, face_start: Option<f64>) -> Vec<f64> {
    let start = face_start.unwrap_or_else(|| {
        d.start_extent
            .as_ref()
            .filter(|s| s.definition_type.as_deref() == Some("OffsetStartDefinition"))
            .and_then(|s| parameter_mm(&s.offset))
            .unwrap_or(0.0)
    });
    let mut out = vec![0.0, start];
    for side in [&d.extent_one, &d.extent_two].into_iter().flatten() {
        if side.definition_type.as_deref() != Some("DistanceExtentDefinition") {
            continue;
        }
        if let Some(v) = parameter_mm(&side.distance) {
            out.extend([start + v, start - v]);
        }
    }
    let mut distinct: Vec<f64> = Vec::new();
    for o in out {
        if !distinct.iter().any(|d| (d - o).abs() < 1e-9) {
            distinct.push(o);
        }
    }
    distinct
}

/// A length parameter's value of the dump in millimetres.
fn parameter_mm(r: &Option<mitcad_dump::Reference>) -> Option<f64> {
    r.as_ref()
        .and_then(mitcad_dump::Reference::parameter)
        .and_then(|p| p.value)
        .filter(|v| v.is_finite())
        .map(mitcad_import_base::geom::mm)
}

/// The unit normal of a sketch's frame.
fn frame_normal(frame: &SketchFrame) -> [f64; 3] {
    let (x, y) = (frame.x_axis, frame.y_axis);
    [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ]
}

impl<K: crate::ImportKernel> crate::Importer<'_, K> {
    /// Before the extrusion of timeline item `index` (`d`) is replayed: the
    /// texts its text profiles name (`_f3d_text_profiles`) take the file's
    /// own outlines of their letters ([`own_outlines`]) where the installed
    /// font draws them beyond the geometric tolerance from the file's, read
    /// from the history's state after the item in the planes of
    /// [`letter_planes`] (the face the extrusion starts from is in the
    /// replay by now). A text whose font is not installed takes them
    /// always, matched by their order along it (mitcad#5030). The sketch
    /// is edited so; the note for the item's report when a text changed.
    pub(crate) fn file_letters(
        &mut self,
        index: i64,
        d: &mitcad_dump::ExtrudeDetail,
    ) -> Option<String> {
        if !self.oracle.enabled {
            return None;
        }
        let (uid, numbers, texts) = self.extruded_texts(d)?;
        let output = self.doc.sketch_output(uid)?;
        let (frame, solved) = (output.frame, output.solved.clone());
        let planes = letter_planes(d, self.start_face_offset(d, &frame));
        if crate::tracing() {
            eprintln!(
                "import: item {index}: the letters of texts {numbers:?} looked for {planes:?} mm off the sketch's plane"
            );
        }
        let mut own: Vec<(mitcad_model::EntityUid, StoredGlyphs)> = Vec::new();
        let mut cut: Vec<(f64, Vec<Outline>)> = Vec::new();
        let mut edges: Option<Vec<Curve3>> = None;
        // Texts whose font is not installed that took the file's letters.
        let mut substituted = 0;
        for t in &texts {
            let n = t.id.0;
            // A font that is not installed lays the text out with the
            // substitute font (mitcad#5030): its letters are matched with
            // the file's by their order along the text.
            let installed = match mitcad_model::sketch::def::installed_glyphs(t, self.doc.kernel())
            {
                Ok(Some(g)) => g,
                _ => continue,
            };
            let substitute = installed.fallback;
            let Ok(contours) = installed_contours(t, &installed, &solved.points, &solved.curves)
            else {
                continue;
            };
            if contours.is_empty() {
                continue;
            }
            // The first plane whose section has the text's letters.
            let mut found = None;
            for offset in &planes {
                let k = match cut.iter().position(|(o, _)| o == offset) {
                    Some(k) => k,
                    None => {
                        let all = edges.get_or_insert_with(|| self.state_edges(index));
                        let outlines = plane_outlines(all, &frame, *offset);
                        if crate::tracing() {
                            eprintln!(
                                "import:   letters' plane {offset:.4} mm: {} outlines",
                                outlines.len()
                            );
                        }
                        cut.push((*offset, outlines));
                        cut.len() - 1
                    }
                };
                let pairs = if substitute {
                    in_order_counterparts(&contours, &cut[k].1, t.height)
                } else {
                    counterparts(&contours, &cut[k].1, near(t.height))
                };
                if let Some(f) = pairs {
                    found = Some((k, f));
                    break;
                }
            }
            let Some((k, found)) = found else {
                if crate::tracing() {
                    eprintln!("import: text t{n}: the file's letters not found in those planes");
                }
                continue;
            };
            let (offset, outlines) = (&cut[k].0, &cut[k].1);
            let worst = found.iter().map(|(_, d)| *d).fold(0.0, f64::max);
            if crate::tracing() {
                eprintln!(
                    "import: text t{n}: the file's letters, {offset:.4} mm off the sketch's plane, lie up to {worst:.4} mm from the {} font's",
                    if substitute {
                        "substitute"
                    } else {
                        "installed"
                    }
                );
            }
            if !substitute && worst <= crate::refs::geometric_tolerance() {
                continue;
            }
            let matched = Matched {
                contours: &contours,
                outlines: found.iter().map(|(i, _)| &outlines[*i]).collect(),
            };
            let limit = LAID_OUT * crate::refs::geometric_tolerance();
            match own_outlines(
                t,
                &installed,
                &matched,
                &solved.points,
                &solved.curves,
                limit,
            ) {
                Ok(g) => {
                    substituted += usize::from(substitute);
                    own.push((t.id, g));
                }
                Err(e) => {
                    if crate::tracing() {
                        eprintln!("import: text t{n}: the file's letters not taken: {e}");
                    }
                }
            }
        }
        if own.is_empty() {
            return None;
        }
        let count = own.len();
        let edited = self.interruptible(|doc| {
            doc.edit_sketch(uid, "Letters of the file", |edit| {
                for (id, glyphs) in own {
                    if let Some(t) = edit.def.texts.iter_mut().find(|t| t.id == id) {
                        t.glyphs = Some(glyphs);
                    }
                }
                Ok(())
            })
        });
        match edited {
            Ok(_) if substituted == count => Some(format!(
                "texts drawn with the file's own letters ({count}), their font not installed"
            )),
            Ok(_) => Some(format!(
                "texts drawn with the file's own letters ({count}), which the installed font \
                 draws otherwise"
            )),
            Err(e) => {
                if crate::tracing() {
                    eprintln!("import: item {index}: the file's letters not taken: {e}");
                }
                None
            }
        }
    }

    /// The texts the extrusion `d` names in its profiles
    /// (`_f3d_text_profiles`) that the installed fonts draw (no letters,
    /// code or font file of their own): their sketch, their numbers and
    /// them; None when there are none.
    fn extruded_texts(
        &self,
        d: &mitcad_dump::ExtrudeDetail,
    ) -> Option<(mitcad_model::FeatureUid, Vec<u32>, Vec<SketchText>)> {
        let named = d.other.get("_f3d_text_profiles")?;
        let sketch = d.profile.iter().flatten().find_map(|r| match r {
            mitcad_dump::Reference::Profile(p) => p.sketch_timeline_index.flatten(),
            _ => None,
        })?;
        let info = self.sketches.get(&sketch)?;
        let uid = info.uid;
        let numbers: Vec<u32> = named["texts"]
            .as_array()?
            .iter()
            .filter_map(|t| info.ids.get(t.as_str()?))
            .filter_map(|n| n.strip_prefix('t')?.parse::<u32>().ok())
            .collect();
        let mitcad_model::FeatureDef::Sketch(def) = &self.doc.feature(uid)?.def else {
            return None;
        };
        let texts: Vec<SketchText> = def
            .texts
            .iter()
            .filter(|t| numbers.contains(&t.id.0))
            .filter(|t| t.glyphs.is_none() && t.code.is_none() && t.font_file.is_none())
            .cloned()
            .collect();
        (!texts.is_empty()).then_some((uid, numbers, texts))
    }

    /// The fonts the texts of the extrusion `d` ask for that are not
    /// installed, so that a substitute font's letters stand in for theirs
    /// (mitcad#4196): their names, each once, in the order of the texts.
    pub(crate) fn fonts_not_installed(&self, d: &mitcad_dump::ExtrudeDetail) -> Vec<String> {
        let Some((_, _, texts)) = self.extruded_texts(d) else {
            return Vec::new();
        };
        let mut fonts: Vec<String> = Vec::new();
        for t in texts.iter().filter(|t| !t.font.trim().is_empty()) {
            let substituted = matches!(
                mitcad_model::sketch::def::installed_glyphs(t, self.doc.kernel()),
                Ok(Some(g)) if g.fallback
            );
            if substituted && !fonts.contains(&t.font) {
                fonts.push(t.font.clone());
            }
        }
        fonts
    }

    /// The offset along the sketch's normal (`frame`) of the plane of the
    /// face the extrusion `d` starts from, where it starts from a planar
    /// face parallel to the sketch: the face as the replay has it now, and
    /// the start's offset from it.
    fn start_face_offset(
        &self,
        d: &mitcad_dump::ExtrudeDetail,
        frame: &SketchFrame,
    ) -> Option<f64> {
        let start = self.extrude_start(d).ok()??;
        let object = &start["object"];
        let body: mitcad_model::BodyUid = object["body"].as_str()?.parse().ok()?;
        let face: mitcad_model::FaceName = object["face"].as_str()?.parse().ok()?;
        let shape = self.doc.body_shape(body)?;
        let mitcad_model::datum::SurfaceGeometry::Plane { origin, normal } =
            self.doc.kernel().face_geometry(shape, &face).ok()?
        else {
            return None;
        };
        let n = frame_normal(frame);
        let across = [
            normal[1] * n[2] - normal[2] * n[1],
            normal[2] * n[0] - normal[0] * n[2],
            normal[0] * n[1] - normal[1] * n[0],
        ];
        if across.iter().map(|v| v * v).sum::<f64>() > 1e-18 {
            return None;
        }
        let along = (0..3)
            .map(|i| (origin[i] - frame.origin[i]) * n[i])
            .sum::<f64>();
        let offset = d
            .start_extent
            .as_ref()
            .and_then(|s| parameter_mm(&s.offset))
            .unwrap_or(0.0);
        Some(along + offset)
    }

    /// The curves of the edges of the bodies of the history's state after
    /// timeline item `item` (of the components the item changed, when the
    /// history names them), each as the file has it.
    fn state_edges(&mut self, item: i64) -> Vec<Curve3> {
        let Some(state) = self.oracle.state_of_item(item) else {
            return Vec::new();
        };
        let components = self.oracle.item_components(item);
        let kernel = self.doc.kernel();
        let Ok(bodies) = self.oracle.state(kernel, state) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (body, _) in bodies {
            if let (Some(list), Some(c)) = (&components, body.component)
                && !list.contains(&c)
            {
                continue;
            }
            let mut index = 0;
            loop {
                match kernel.indexed_element(
                    &body.shape,
                    mitcad_model::kernel::ElementKind::Edge,
                    index,
                ) {
                    Ok(Some(e)) => out.extend(e.curves),
                    Ok(None) => break,
                    Err(e) => {
                        if crate::tracing() {
                            eprintln!("import:   letters' edges of {}: {e}", body.source);
                        }
                        break;
                    }
                }
                index += 1;
            }
        }
        out
    }
}

/// The closed outlines the edges `curves` make in a plane parallel to the
/// sketch's (`frame`), `offset` mm along its normal, as Bézier pieces in
/// the sketch's coordinates: of the curves, those that lie in the plane
/// within [`IN_PLANE`] (a line's ends, a B-spline's poles, a circle's
/// centre and axis) and are lines or polynomial B-splines of degree three
/// at most ([`bezier_pieces`]), joined end to end ([`outlines`]).
pub(crate) fn plane_outlines(curves: &[Curve3], frame: &SketchFrame, offset: f64) -> Vec<Outline> {
    let normal = frame_normal(frame);
    let off_plane = |p: &[f64; 3]| {
        ((0..3)
            .map(|i| (p[i] - frame.origin[i]) * normal[i])
            .sum::<f64>()
            - offset)
            .abs()
    };
    let in_plane = |curve: &Curve3| match curve {
        Curve3::Line { start, end } => off_plane(start) <= IN_PLANE && off_plane(end) <= IN_PLANE,
        Curve3::BSpline { poles, .. } => poles.iter().all(|p| off_plane(p) <= IN_PLANE),
        Curve3::Conic {
            center, normal: n, ..
        } => {
            off_plane(center) <= IN_PLANE
                && (n[0] * normal[0] + n[1] * normal[1] + n[2] * normal[2]).abs() > 1.0 - 1e-9
        }
        _ => false,
    };
    // A curve in the plane that is no Bézier pieces (a circle) is kept as
    // a gap: the outline it is part of does not close.
    let edges: Vec<Vec<Piece>> = curves
        .iter()
        .filter(|c| in_plane(c))
        .filter_map(|c| bezier_pieces(c, frame))
        .collect();
    outlines(edges)
}

#[cfg(test)]
#[path = "own_glyphs_tests.rs"]
mod tests;
