// SPDX-License-Identifier: MIT
//! A PDF page's shadings (mitcad#5319), painted by `sh` within the clip or
//! as a shading pattern's fill, as areas of one color each, cut to what
//! they paint: function-based shadings (type 1) as a grid of cells, axial
//! (2) as bands across their axis and radial (3) as the bands their
//! circles pass over (a later circle painted over an earlier one as the
//! format's specification says, so that the bands do not overlap), their
//! extensions too; triangle meshes (4 and 5) and
//! patch meshes (6 and 7) as their triangles and patches cut finer where
//! their colors change. A band or cell is one color: as many as the colors
//! differ by a step of one in 255, at most [`STEPS`] along an axis.

use mitcad_geom2d::geometry::P2;

use super::pdf_clip::{Area, ClipArea, Op, Ring, boolean, signed_area2};
use super::pdf_color::ColorSpace;
use super::pdf_file::{Dict, Obj, PdfFile};
use super::pdf_function::{Bits, Function};
use super::pdf_page::{Map, apply, concat, invert};

/// The most colors sampled along an axial or radial shading.
pub const STEPS: usize = 256;

/// The most areas a shading is painted as.
const MAX_PIECES: usize = 40_000;

/// An area of one color: its rings (even-odd) and the color.
pub(crate) type Piece = (Vec<Ring>, [u8; 3]);

struct Shading {
    space: ColorSpace,
    function: Option<Function>,
}

impl Shading {
    /// The color of a shading's value: its function's (of `t`, or of x and
    /// y) or its components themselves.
    fn rgb(&self, input: &[f64]) -> Option<[u8; 3]> {
        match &self.function {
            Some(f) => self.space.rgb(&f.eval(input)),
            None => self.space.rgb(input),
        }
    }
}

fn numbers(file: &PdfFile, d: &Dict, key: &str) -> Vec<f64> {
    match file.entry(d, key) {
        Obj::Array(items) => items.iter().filter_map(|i| file.resolve(i).num()).collect(),
        _ => Vec::new(),
    }
}

fn flags(file: &PdfFile, d: &Dict, key: &str) -> [bool; 2] {
    match file.entry(d, key) {
        Obj::Array(items) => [
            matches!(
                items.first().map(|o| file.resolve(o)),
                Some(Obj::Bool(true))
            ),
            matches!(items.get(1).map(|o| file.resolve(o)), Some(Obj::Bool(true))),
        ],
        _ => [false, false],
    }
}

/// The ring of a rectangle's corners mapped, counter-clockwise.
fn mapped_rect(m: &Map, x0: f64, y0: f64, x1: f64, y1: f64) -> Ring {
    let mut ring: Ring = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
        .iter()
        .map(|p| apply(m, *p))
        .collect();
    if signed_area2(&ring) < 0.0 {
        ring.reverse();
    }
    ring
}

/// A shading's areas on the page, `to_page` its space to the page's
/// points, cut to `area`; `tolerance` how far a flattened circle may be
/// from the circle, in the page's points. Refused in words for what is
/// not drawn.
pub(crate) fn shade(
    file: &PdfFile,
    o: &Obj,
    resources: &Dict,
    to_page: &Map,
    area: &ClipArea,
    tolerance: f64,
) -> Result<Vec<Piece>, String> {
    let resolved = file.resolve(o);
    let dict = resolved
        .dict()
        .cloned()
        .ok_or_else(|| "a shading is not one".to_string())?;
    let kind = file.entry(&dict, "ShadingType").num().unwrap_or(0.0) as i64;
    let space = dict
        .get("ColorSpace")
        .and_then(|c| ColorSpace::parse(file, c, resources))
        .ok_or_else(|| "a shading's color space is not one MitCad reads".to_string())?;
    let function = dict.get("Function").and_then(|f| Function::parse(file, f));
    let shading = Shading { space, function };
    // Its own bounds, in its space.
    let bbox = numbers(file, &dict, "BBox");
    let bounded;
    let area = if bbox.len() == 4 {
        let ring = mapped_rect(to_page, bbox[0], bbox[1], bbox[2], bbox[3]);
        let Some(boxed) = ClipArea::of(&[ring], false) else {
            return Ok(Vec::new());
        };
        let Some(within) = area.and(&boxed) else {
            return Ok(Vec::new());
        };
        bounded = within;
        &bounded
    } else {
        area
    };
    let inverse = invert(to_page).ok_or_else(|| "a shading's space is flat".to_string())?;
    // The area's corners in the shading's space.
    let b = area.bounds;
    let corners: Vec<P2> = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]
        .iter()
        .map(|p| apply(&inverse, *p))
        .collect();
    let scale = (to_page[0] * to_page[3] - to_page[1] * to_page[2])
        .abs()
        .sqrt();
    match kind {
        1 => function_based(file, &dict, &shading, to_page, area),
        2 => axial(file, &dict, &shading, to_page, area, &corners),
        3 => radial(
            file,
            &dict,
            &shading,
            to_page,
            area,
            &corners,
            tolerance / scale.max(1e-12),
        ),
        4..=7 => {
            let Obj::Stream(d, raw) = &resolved else {
                return Err("a mesh shading has no data".to_string());
            };
            let data = file.decode(d, raw)?;
            mesh(file, d, &data, kind, &shading, to_page, area)
        }
        _ => Err("a shading of a kind MitCad does not read".to_string()),
    }
}

/// The colors along `[0, 1]`: bands `(from, to, color)` of one color.
fn bands(shading: &Shading, t0: f64, t1: f64) -> Vec<(f64, f64, Option<[u8; 3]>)> {
    let colors: Vec<Option<[u8; 3]>> = (0..=STEPS)
        .map(|k| {
            let s = k as f64 / STEPS as f64;
            shading.rgb(&[t0 + s * (t1 - t0)])
        })
        .collect();
    let mut out: Vec<(f64, f64, Option<[u8; 3]>)> = Vec::new();
    let mut start = 0usize;
    for k in 1..=STEPS + 1 {
        if k == STEPS + 1 || colors[k] != colors[start] {
            let from = if start == 0 {
                0.0
            } else {
                (start as f64 - 0.5) / STEPS as f64
            };
            let to = if k == STEPS + 1 {
                1.0
            } else {
                (k as f64 - 0.5) / STEPS as f64
            };
            out.push((from, to, colors[start]));
            start = k;
        }
    }
    out
}

fn domain(file: &PdfFile, d: &Dict) -> (f64, f64) {
    let v = numbers(file, d, "Domain");
    if v.len() == 2 {
        (v[0], v[1])
    } else {
        (0.0, 1.0)
    }
}

fn cut(area: &ClipArea, ring: Ring) -> Vec<Ring> {
    area.cut_fill(vec![ring], false).0
}

fn axial(
    file: &PdfFile,
    d: &Dict,
    shading: &Shading,
    to_page: &Map,
    area: &ClipArea,
    corners: &[P2],
) -> Result<Vec<Piece>, String> {
    let c = numbers(file, d, "Coords");
    if c.len() != 4 {
        return Err("an axial shading has no axis".to_string());
    }
    let (p0, p1) = ([c[0], c[1]], [c[2], c[3]]);
    let dir = [p1[0] - p0[0], p1[1] - p0[1]];
    let len2 = dir[0] * dir[0] + dir[1] * dir[1];
    if len2.is_nan() || len2 <= 0.0 {
        return Ok(Vec::new());
    }
    let (t0, t1) = domain(file, d);
    let extend = flags(file, d, "Extend");
    let along = |p: P2| ((p[0] - p0[0]) * dir[0] + (p[1] - p0[1]) * dir[1]) / len2;
    let across = |p: P2| ((p[0] - p0[0]) * dir[1] - (p[1] - p0[1]) * dir[0]).abs() / len2.sqrt();
    let s_lo = corners
        .iter()
        .map(|p| along(*p))
        .fold(f64::INFINITY, f64::min)
        - 1.0;
    let s_hi = corners
        .iter()
        .map(|p| along(*p))
        .fold(f64::NEG_INFINITY, f64::max)
        + 1.0;
    let reach = corners.iter().map(|p| across(*p)).fold(0.0, f64::max) + 1.0;
    let mut list = bands(shading, t0, t1);
    if extend[0]
        && s_lo < 0.0
        && let Some(first) = list.first_mut()
    {
        first.0 = s_lo;
    }
    if extend[1]
        && s_hi > 1.0
        && let Some(last) = list.last_mut()
    {
        last.1 = s_hi;
    }
    let unit = len2.sqrt();
    let n = [-dir[1] / unit * reach, dir[0] / unit * reach];
    let mut out = Vec::new();
    for (a, b, color) in list {
        let (a, b) = (a.max(s_lo), b.min(s_hi));
        let Some(color) = color else {
            continue;
        };
        if b <= a {
            continue;
        }
        let at = |s: f64, k: f64| {
            apply(
                to_page,
                [p0[0] + dir[0] * s + n[0] * k, p0[1] + dir[1] * s + n[1] * k],
            )
        };
        let mut ring = vec![at(a, -1.0), at(b, -1.0), at(b, 1.0), at(a, 1.0)];
        if signed_area2(&ring) < 0.0 {
            ring.reverse();
        }
        let rings = cut(area, ring);
        if !rings.is_empty() {
            out.push((rings, color));
        }
    }
    Ok(out)
}

/// A circle's points, counter-clockwise, within `tolerance`.
fn circle(c: P2, r: f64, tolerance: f64) -> Vec<P2> {
    let n = if r > tolerance && tolerance > 0.0 {
        let step = (1.0 - tolerance / r).clamp(-1.0, 1.0).acos();
        ((std::f64::consts::PI / step).ceil() as usize).clamp(8, 256)
    } else {
        8
    };
    (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

/// The convex hull of points, counter-clockwise.
fn hull(mut points: Vec<P2>) -> Ring {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut lower: Vec<P2> = Vec::new();
    for p in &points {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<P2> = Vec::new();
    for p in points.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn radial(
    file: &PdfFile,
    d: &Dict,
    shading: &Shading,
    to_page: &Map,
    area: &ClipArea,
    corners: &[P2],
    tolerance: f64,
) -> Result<Vec<Piece>, String> {
    let c = numbers(file, d, "Coords");
    if c.len() != 6 {
        return Err("a radial shading has no circles".to_string());
    }
    let (c0, r0, c1, r1) = ([c[0], c[1]], c[2], [c[3], c[4]], c[5]);
    let centre = |s: f64| [c0[0] + s * (c1[0] - c0[0]), c0[1] + s * (c1[1] - c0[1])];
    let radius = |s: f64| r0 + s * (r1 - r0);
    let (t0, t1) = domain(file, d);
    let extend = flags(file, d, "Extend");
    // How far an extension goes: to a circle of no radius, or until the
    // circle holds the whole area or no longer meets it.
    let reach = |toward: f64| -> f64 {
        let start = if toward < 0.0 { 0.0 } else { 1.0 };
        let dr = (r1 - r0) * toward;
        if dr < 0.0 {
            // The radius shrinks that way: to where it is none.
            return start + r_zero(r0, r1, toward);
        }
        let lo = [
            corners.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
            corners.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
        ];
        let hi = [
            corners
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max),
            corners
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max),
        ];
        let mut step = 1.0;
        for _ in 0..40 {
            let s = start + toward * step;
            let (cc, r) = (centre(s), radius(s));
            let dist = |p: &P2| (p[0] - cc[0]).hypot(p[1] - cc[1]);
            let holds = corners.iter().all(|p| dist(p) <= r);
            let past =
                cc[0] + r < lo[0] || cc[0] - r > hi[0] || cc[1] + r < lo[1] || cc[1] - r > hi[1];
            if holds || past {
                return s;
            }
            step *= 2.0;
        }
        start + toward * step
    };
    let mut list = bands(shading, t0, t1);
    if extend[0]
        && let Some(first) = list.first_mut()
    {
        first.0 = reach(-1.0).min(0.0);
    }
    if extend[1]
        && let Some(last) = list.last_mut()
    {
        last.1 = reach(1.0).max(1.0);
    }
    // Each band what its circles pass over, in the page's points: the
    // hull of its first and last discs (the union of the discs between)
    // less what is inside both (a point inside both is inside every disc
    // between, the distance to a centre less the radius being convex
    // along the band). A later band is painted over an earlier one.
    let disc = |s: f64| -> Ring {
        let mut ring: Ring = circle(centre(s), radius(s).max(0.0), tolerance)
            .iter()
            .map(|p| apply(to_page, *p))
            .collect();
        if signed_area2(&ring) < 0.0 {
            ring.reverse();
        }
        ring
    };
    let mut shapes: Vec<(Vec<Ring>, [u8; 3])> = Vec::new();
    for (a, b, color) in list {
        let Some(color) = color else {
            continue;
        };
        // Circles of a negative radius are not painted.
        let (a, b) = clamp_to_positive(a, b, r0, r1);
        if a.is_nan() || b.is_nan() || b <= a {
            continue;
        }
        let (da, db) = (disc(a), disc(b));
        let ring = hull(da.iter().chain(db.iter()).copied().collect());
        if ring.len() < 3 {
            continue;
        }
        let both = boolean(
            Area::even_odd(std::slice::from_ref(&da)),
            Some(Area::even_odd(std::slice::from_ref(&db))),
            Op::Intersect,
        );
        let swept = if both.is_empty() {
            vec![ring]
        } else {
            boolean(
                Area::even_odd(&[ring]),
                Some(Area::even_odd(&both)),
                Op::Subtract,
            )
        };
        if !swept.is_empty() {
            shapes.push((swept, color));
        }
        if shapes.len() > MAX_PIECES {
            return Err("a shading has more parts than an underlay keeps".to_string());
        }
    }
    let mut covered: Vec<Ring> = Vec::new();
    let mut out = Vec::new();
    for (swept, color) in shapes.into_iter().rev() {
        let (inside, _) = area.cut_fill(swept.clone(), true);
        if !inside.is_empty() {
            let shown = if covered.is_empty() {
                inside
            } else {
                boolean(
                    Area::even_odd(&inside),
                    Some(Area::even_odd(&covered)),
                    Op::Subtract,
                )
            };
            if !shown.is_empty() {
                out.push((shown, color));
            }
        }
        covered = if covered.is_empty() {
            swept
        } else {
            boolean(
                Area::even_odd(&covered),
                Some(Area::even_odd(&swept)),
                Op::Union,
            )
        };
    }
    out.reverse();
    Ok(out)
}

/// How far from its start the radius reaches none going `toward`.
fn r_zero(r0: f64, r1: f64, toward: f64) -> f64 {
    let dr = r1 - r0;
    if dr.abs() <= 1e-300 {
        return 0.0;
    }
    if toward < 0.0 { -r0 / dr } else { -r1 / dr }
}

/// A band's span cut to where the radius is not negative.
fn clamp_to_positive(a: f64, b: f64, r0: f64, r1: f64) -> (f64, f64) {
    let dr = r1 - r0;
    if dr.abs() <= 1e-300 {
        return if r0 >= 0.0 { (a, b) } else { (0.0, 0.0) };
    }
    let zero = -r0 / dr;
    if dr > 0.0 {
        (a.max(zero), b)
    } else {
        (a, b.min(zero))
    }
}

fn function_based(
    file: &PdfFile,
    d: &Dict,
    shading: &Shading,
    to_page: &Map,
    area: &ClipArea,
) -> Result<Vec<Piece>, String> {
    let dom = numbers(file, d, "Domain");
    let (x0, x1, y0, y1) = if dom.len() == 4 {
        (dom[0], dom[1], dom[2], dom[3])
    } else {
        (0.0, 1.0, 0.0, 1.0)
    };
    let m = numbers(file, d, "Matrix");
    let matrix: Map = if m.len() == 6 {
        [m[0], m[1], m[2], m[3], m[4], m[5]]
    } else {
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
    };
    let whole = concat(&matrix, to_page);
    let size = |a: P2, b: P2| {
        let (p, q) = (apply(&whole, a), apply(&whole, b));
        (q[0] - p[0]).hypot(q[1] - p[1])
    };
    // Cells of about a millimetre and a half (four points).
    let nx = ((size([x0, y0], [x1, y0]) / 4.0).ceil() as usize).clamp(2, 128);
    let ny = ((size([x0, y0], [x0, y1]) / 4.0).ceil() as usize).clamp(2, 128);
    let mut out = Vec::new();
    for j in 0..ny {
        let (ya, yb) = (
            y0 + (y1 - y0) * j as f64 / ny as f64,
            y0 + (y1 - y0) * (j + 1) as f64 / ny as f64,
        );
        let mut i = 0;
        while i < nx {
            let color_at = |i: usize| {
                let x = x0 + (x1 - x0) * (i as f64 + 0.5) / nx as f64;
                shading.rgb(&[x, 0.5 * (ya + yb)])
            };
            let color = color_at(i);
            // Cells of one color along the row are one.
            let mut k = i + 1;
            while k < nx && color_at(k) == color {
                k += 1;
            }
            if let Some(color) = color {
                let xa = x0 + (x1 - x0) * i as f64 / nx as f64;
                let xb = x0 + (x1 - x0) * k as f64 / nx as f64;
                let rings = cut(area, mapped_rect(&whole, xa, ya, xb, yb));
                if !rings.is_empty() {
                    out.push((rings, color));
                }
            }
            i = k;
        }
    }
    Ok(out)
}

/// A mesh's vertex: its place in the shading's space and its color's
/// components (or its `t`).
#[derive(Clone, Debug)]
struct Vertex {
    at: P2,
    c: Vec<f64>,
}

fn mix(a: &[f64], b: &[f64], t: f64) -> Vec<f64> {
    a.iter().zip(b).map(|(x, y)| x + (y - x) * t).collect()
}

struct MeshOut<'a> {
    shading: &'a Shading,
    to_page: &'a Map,
    area: &'a ClipArea,
    out: Vec<Piece>,
}

impl MeshOut<'_> {
    /// A triangle, cut finer while its colors differ and it is larger
    /// than three points.
    fn triangle(&mut self, v: [&Vertex; 3], depth: usize) -> Result<(), String> {
        if self.out.len() > MAX_PIECES {
            return Err("a shading has more parts than an underlay keeps".to_string());
        }
        let pts: Vec<P2> = v.iter().map(|x| apply(self.to_page, x.at)).collect();
        let colors: Vec<Option<[u8; 3]>> = v.iter().map(|x| self.shading.rgb(&x.c)).collect();
        let longest = (0..3)
            .map(|k| {
                let (a, b) = (pts[k], pts[(k + 1) % 3]);
                (b[0] - a[0]).hypot(b[1] - a[1])
            })
            .fold(0.0, f64::max);
        let differ = colors.iter().flatten().any(|c| {
            colors
                .iter()
                .flatten()
                .any(|d| (0..3).any(|i| (i32::from(c[i]) - i32::from(d[i])).abs() > 2))
        });
        if depth < 6 && differ && longest > 3.0 {
            let m01 = Vertex {
                at: mid(v[0].at, v[1].at),
                c: mix(&v[0].c, &v[1].c, 0.5),
            };
            let m12 = Vertex {
                at: mid(v[1].at, v[2].at),
                c: mix(&v[1].c, &v[2].c, 0.5),
            };
            let m20 = Vertex {
                at: mid(v[2].at, v[0].at),
                c: mix(&v[2].c, &v[0].c, 0.5),
            };
            self.triangle([v[0], &m01, &m20], depth + 1)?;
            self.triangle([&m01, v[1], &m12], depth + 1)?;
            self.triangle([&m20, &m12, v[2]], depth + 1)?;
            self.triangle([&m01, &m12, &m20], depth + 1)?;
            return Ok(());
        }
        let centre: Vec<f64> = (0..v[0].c.len())
            .map(|i| {
                (v[0].c[i]
                    + v[1].c.get(i).copied().unwrap_or(0.0)
                    + v[2].c.get(i).copied().unwrap_or(0.0))
                    / 3.0
            })
            .collect();
        let Some(color) = self.shading.rgb(&centre) else {
            return Ok(());
        };
        let mut ring = pts;
        if signed_area2(&ring).abs() <= 1e-300 {
            return Ok(());
        }
        if signed_area2(&ring) < 0.0 {
            ring.reverse();
        }
        let rings = cut(self.area, ring);
        if !rings.is_empty() {
            self.out.push((rings, color));
        }
        Ok(())
    }
}

fn mid(a: P2, b: P2) -> P2 {
    [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]
}

/// A mesh's stream read: its vertices' and patches' places and colors.
struct MeshReader<'a> {
    bits: Bits<'a>,
    coord_bits: u32,
    comp_bits: u32,
    flag_bits: u32,
    decode: Vec<f64>,
    comps: usize,
}

impl MeshReader<'_> {
    fn value(&mut self, bits: u32, lo: f64, hi: f64) -> Option<f64> {
        let raw = self.bits.read(bits)?;
        let top = ((1u64 << bits) - 1) as f64;
        Some(lo + f64::from(raw) * (hi - lo) / top)
    }

    fn flag(&mut self) -> Option<u32> {
        self.bits.read(self.flag_bits)
    }

    fn point(&mut self) -> Option<P2> {
        let (b, d) = (self.coord_bits, self.decode.clone());
        Some([self.value(b, d[0], d[1])?, self.value(b, d[2], d[3])?])
    }

    fn color(&mut self) -> Option<Vec<f64>> {
        let b = self.comp_bits;
        (0..self.comps)
            .map(|i| {
                let (lo, hi) = (self.decode[4 + 2 * i], self.decode[5 + 2 * i]);
                self.value(b, lo, hi)
            })
            .collect()
    }
}

fn mesh(
    file: &PdfFile,
    d: &Dict,
    data: &[u8],
    kind: i64,
    shading: &Shading,
    to_page: &Map,
    area: &ClipArea,
) -> Result<Vec<Piece>, String> {
    let num = |key: &str| file.entry(d, key).num().unwrap_or(0.0) as u32;
    let comps = if shading.function.is_some() {
        1
    } else {
        shading.space.components()
    };
    let decode = numbers(file, d, "Decode");
    if decode.len() < 4 + 2 * comps {
        return Err("a mesh shading has no decode ranges".to_string());
    }
    let mut r = MeshReader {
        bits: Bits::new(data),
        coord_bits: num("BitsPerCoordinate"),
        comp_bits: num("BitsPerComponent"),
        flag_bits: num("BitsPerFlag"),
        decode,
        comps,
    };
    if !(1..=32).contains(&r.coord_bits) || !(1..=16).contains(&r.comp_bits) {
        return Err("a mesh shading's depths are not ones MitCad reads".to_string());
    }
    let mut out = MeshOut {
        shading,
        to_page,
        area,
        out: Vec::new(),
    };
    match kind {
        4 => {
            let mut last: Vec<Vertex> = Vec::new();
            while !r.bits.at_end() {
                let Some(flag) = r.flag() else { break };
                let (Some(at), Some(c)) = (r.point(), r.color()) else {
                    break;
                };
                r.bits.align();
                let v = Vertex { at, c };
                match flag {
                    0 => {
                        let mut tri = vec![v];
                        for _ in 0..2 {
                            if r.flag().is_none() {
                                break;
                            }
                            let (Some(at), Some(c)) = (r.point(), r.color()) else {
                                break;
                            };
                            r.bits.align();
                            tri.push(Vertex { at, c });
                        }
                        if tri.len() < 3 {
                            break;
                        }
                        out.triangle([&tri[0], &tri[1], &tri[2]], 0)?;
                        last = tri;
                    }
                    1 | 2 if last.len() == 3 => {
                        let tri = if flag == 1 {
                            vec![last[1].clone(), last[2].clone(), v]
                        } else {
                            vec![last[0].clone(), last[2].clone(), v]
                        };
                        out.triangle([&tri[0], &tri[1], &tri[2]], 0)?;
                        last = tri;
                    }
                    _ => break,
                }
            }
        }
        5 => {
            let per_row = num("VerticesPerRow") as usize;
            if per_row < 2 {
                return Err("a lattice shading has fewer than two vertices a row".to_string());
            }
            let mut prev: Vec<Vertex> = Vec::new();
            'rows: loop {
                let mut row = Vec::with_capacity(per_row);
                for _ in 0..per_row {
                    let (Some(at), Some(c)) = (r.point(), r.color()) else {
                        break 'rows;
                    };
                    row.push(Vertex { at, c });
                }
                if prev.len() == per_row {
                    for i in 0..per_row - 1 {
                        out.triangle([&prev[i], &prev[i + 1], &row[i]], 0)?;
                        out.triangle([&prev[i + 1], &row[i + 1], &row[i]], 0)?;
                    }
                }
                prev = row;
            }
        }
        _ => {
            let tensor = kind == 7;
            let mut last: Option<([P2; 16], [Vec<f64>; 4])> = None;
            while !r.bits.at_end() {
                let Some(flag) = r.flag() else { break };
                // The points 1 to 12 round the boundary (and 13 to 16
                // inside), the colors at its corners.
                let mut p: Vec<P2> = Vec::new();
                let mut c: Vec<Vec<f64>> = Vec::new();
                let (new_points, new_colors) = if flag == 0 { (12, 4) } else { (8, 2) };
                if flag != 0 {
                    let Some((lp, lc)) = &last else { break };
                    let (pi, ci): ([usize; 4], [usize; 2]) = match flag {
                        1 => ([3, 4, 5, 6], [1, 2]),
                        2 => ([6, 7, 8, 9], [2, 3]),
                        _ => ([9, 10, 11, 0], [3, 0]),
                    };
                    p.extend(pi.iter().map(|i| lp[*i]));
                    c.extend(ci.iter().map(|i| lc[*i].clone()));
                }
                let more = new_points + if tensor { 4 } else { 0 };
                for _ in 0..more {
                    match r.point() {
                        Some(q) => p.push(q),
                        None => break,
                    }
                }
                for _ in 0..new_colors {
                    match r.color() {
                        Some(q) => c.push(q),
                        None => break,
                    }
                }
                r.bits.align();
                if p.len() < 12 + if tensor { 4 } else { 0 } || c.len() < 4 {
                    break;
                }
                let mut all = [[0.0; 2]; 16];
                all[..p.len().min(16)].copy_from_slice(&p[..p.len().min(16)]);
                let colors = [c[0].clone(), c[1].clone(), c[2].clone(), c[3].clone()];
                patch(&mut out, &all, &colors, tensor)?;
                last = Some((all, colors));
            }
        }
    }
    Ok(out.out)
}

fn bezier(p: [P2; 4], t: f64) -> P2 {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [
        a * p[0][0] + b * p[1][0] + c * p[2][0] + d * p[3][0],
        a * p[0][1] + b * p[1][1] + c * p[2][1] + d * p[3][1],
    ]
}

/// A patch: its points as the stream gives them (1 to 12 round its
/// boundary from its corner at u = v = 0 up its side at u = 0, and 13 to
/// 16 inside for a tensor patch), its corners' colors; painted as a grid
/// of cells, each cut finer by [`MeshOut::triangle`].
fn patch(
    out: &mut MeshOut<'_>,
    p: &[P2; 16],
    c: &[Vec<f64>; 4],
    tensor: bool,
) -> Result<(), String> {
    // The control points by (u, v) index.
    let mut g = [[[0.0; 2]; 4]; 4];
    g[0][0] = p[0];
    g[0][1] = p[1];
    g[0][2] = p[2];
    g[0][3] = p[3];
    g[1][3] = p[4];
    g[2][3] = p[5];
    g[3][3] = p[6];
    g[3][2] = p[7];
    g[3][1] = p[8];
    g[3][0] = p[9];
    g[2][0] = p[10];
    g[1][0] = p[11];
    if tensor {
        g[1][1] = p[12];
        g[1][2] = p[13];
        g[2][2] = p[14];
        g[2][1] = p[15];
    }
    let at = |u: f64, v: f64| -> P2 {
        if tensor {
            let rows: Vec<P2> = (0..4).map(|i| bezier(g[i], v)).collect();
            return bezier([rows[0], rows[1], rows[2], rows[3]], u);
        }
        let c1 = bezier([g[0][0], g[1][0], g[2][0], g[3][0]], u);
        let c2 = bezier([g[0][3], g[1][3], g[2][3], g[3][3]], u);
        let d1 = bezier(g[0], v);
        let d2 = bezier(g[3], v);
        let corner = |a: P2, b: P2, cc: P2, d: P2, k: usize| {
            (1.0 - u) * (1.0 - v) * a[k]
                + (1.0 - u) * v * b[k]
                + u * (1.0 - v) * d[k]
                + u * v * cc[k]
        };
        let (a, b, cc, d) = (g[0][0], g[0][3], g[3][3], g[3][0]);
        [
            (1.0 - v) * c1[0] + v * c2[0] + (1.0 - u) * d1[0] + u * d2[0] - corner(a, b, cc, d, 0),
            (1.0 - v) * c1[1] + v * c2[1] + (1.0 - u) * d1[1] + u * d2[1] - corner(a, b, cc, d, 1),
        ]
    };
    // Colors: c[0] at u = v = 0, c[1] at u = 0, v = 1, c[2] at u = v = 1,
    // c[3] at u = 1, v = 0.
    let color = |u: f64, v: f64| -> Vec<f64> {
        let lo = mix(&c[0], &c[3], u);
        let hi = mix(&c[1], &c[2], u);
        mix(&lo, &hi, v)
    };
    let size = {
        let pts: Vec<P2> = g.iter().flatten().map(|q| apply(out.to_page, *q)).collect();
        let xs = pts.iter().map(|q| q[0]);
        let ys = pts.iter().map(|q| q[1]);
        let w = xs.clone().fold(f64::NEG_INFINITY, f64::max) - xs.fold(f64::INFINITY, f64::min);
        let h = ys.clone().fold(f64::NEG_INFINITY, f64::max) - ys.fold(f64::INFINITY, f64::min);
        w.max(h)
    };
    let n = ((size / 6.0).ceil() as usize).clamp(2, 16);
    for i in 0..n {
        for j in 0..n {
            let (u0, u1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
            let (v0, v1) = (j as f64 / n as f64, (j + 1) as f64 / n as f64);
            let vx = |u: f64, v: f64| Vertex {
                at: at(u, v),
                c: color(u, v),
            };
            let (a, b, cc, d) = (vx(u0, v0), vx(u1, v0), vx(u1, v1), vx(u0, v1));
            out.triangle([&a, &b, &cc], 0)?;
            out.triangle([&a, &cc, &d], 0)?;
        }
    }
    Ok(())
}
