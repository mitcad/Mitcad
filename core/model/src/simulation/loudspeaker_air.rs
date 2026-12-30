// SPDX-License-Identifier: MIT
//! How the air of a loudspeaker is found on its bodies' triangles
//! (mitcad#7998): a port followed in from its mouth ([`passage`]), the slit
//! around a driver's frame and what closes it ([`seal`]), and the place
//! where a box that should be closed leaks ([`leak`]). Lengths are mm, in
//! the design's coordinates. The chambers themselves are the kernel's closed
//! regions ([`super::loudspeaker_box`]).

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::f64::consts::{PI, TAU};

use mitcad_tetmesh::Triangulation;
use mitcad_vec3::{self as v3, Vec3};

use crate::mesh_tools::bvh::Bvh;

/// A slit around a driver's frame up to this wide counts as sealed: a
/// gasket closes it.
pub const SLIT: f64 = 1.0;
/// How far a closing sheet goes into the material on each side at most.
const INTO: f64 = 0.5;
/// A port ends where its section has grown to so many times its smallest.
const OPENS: f64 = 2.0;
/// A section is looked at to so many radii of the mouth, or, in a long slot,
/// so far past the ends of its rim.
const REACH: f64 = 3.0;
const PAST: f64 = 1.2;

/// Axes with their origin: `n` along the way looked at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    pub origin: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub n: Vec3,
}

impl Axes {
    /// Axes at `origin` with `n` along `direction`; None for a direction
    /// without a length.
    pub fn along(origin: Vec3, direction: Vec3) -> Option<Self> {
        let n = v3::unit(direction)?;
        let u = v3::unit(crate::transform::perpendicular(n))?;
        Some(Self {
            origin,
            u,
            v: v3::cross(n, u),
            n,
        })
    }

    /// The point at `(x, y)` and `depth` along `n`.
    pub fn point(&self, [x, y]: [f64; 2], depth: f64) -> Vec3 {
        let flat = v3::combine(self.u, x, self.v, y);
        v3::add(self.origin, v3::add_scaled(flat, self.n, depth))
    }

    /// `(x, y)` and the depth of a point.
    pub fn local(&self, p: Vec3) -> ([f64; 2], f64) {
        let d = v3::sub(p, self.origin);
        ([v3::dot(d, self.u), v3::dot(d, self.v)], v3::dot(d, self.n))
    }
}

/// A piece of a cut through a surface, in the plane's coordinates.
type Segment = [[f64; 2]; 2];

/// Where the plane at `depth` cuts a surface.
fn cut(surface: &Triangulation, axes: &Axes, depth: f64) -> Vec<Segment> {
    let points: Vec<([f64; 2], f64)> = surface
        .points
        .iter()
        .map(|p| {
            let (flat, along) = axes.local(*p);
            (flat, along - depth)
        })
        .collect();
    let mut out = Vec::new();
    for triangle in &surface.triangles {
        let corners = triangle.map(|i| points[i as usize]);
        let above = corners.map(|(_, d)| d >= 0.0);
        if above[0] == above[1] && above[1] == above[2] {
            continue;
        }
        let mut ends = [[0.0; 2]; 2];
        let mut count = 0;
        for k in 0..3 {
            let next = (k + 1) % 3;
            if above[k] == above[next] || count == 2 {
                continue;
            }
            let ((a, da), (b, db)) = (corners[k], corners[next]);
            let share = da / (da - db);
            ends[count] = [a[0] + share * (b[0] - a[0]), a[1] + share * (b[1] - a[1])];
            count += 1;
        }
        if count == 2 && ends[0] != ends[1] {
            out.push(ends);
        }
    }
    out
}

fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// How far from the origin along `angle` a segment is met; None when the ray
/// passes it.
fn met([a, b]: &Segment, angle: f64) -> Option<f64> {
    let way = [angle.cos(), angle.sin()];
    let along = [b[0] - a[0], b[1] - a[1]];
    let under = cross2(way, along);
    if under.abs() < 1e-300 {
        return None;
    }
    let radius = cross2(*a, along) / under;
    let share = cross2(*a, way) / under;
    (radius > 0.0 && (0.0..=1.0).contains(&share)).then_some(radius)
}

/// How far along `angle` the whole line of a segment lies: `met` without its
/// ends, for the edges of a sector.
fn on_line([a, b]: &Segment, angle: f64) -> f64 {
    let way = [angle.cos(), angle.sin()];
    let along = [b[0] - a[0], b[1] - a[1]];
    let under = cross2(way, along);
    if under.abs() < 1e-300 {
        a[0].hypot(a[1])
    } else {
        cross2(*a, along) / under
    }
}

/// The angles at which the segments begin and end, and enough others that no
/// sector between two is wide; from −π to π.
fn angles<'a>(segments: impl Iterator<Item = &'a Segment>) -> Vec<f64> {
    let mut out: Vec<f64> = (0..=48).map(|i| -PI + TAU * f64::from(i) / 48.0).collect();
    out.extend(segments.flatten().map(|p| p[1].atan2(p[0])));
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    out
}

/// The free space around the origin in a cut, up to `most`: its area and the
/// share of the directions in which nothing ends it.
fn free_section(segments: &[Segment], most: f64) -> (f64, f64) {
    let near: Vec<&Segment> = segments
        .iter()
        .filter(|[a, b]| {
            // The nearest point of the segment to the origin.
            let along = [b[0] - a[0], b[1] - a[1]];
            let length = along[0] * along[0] + along[1] * along[1];
            let share = if length > 0.0 {
                (-(a[0] * along[0] + a[1] * along[1]) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a[0] + share * along[0]).hypot(a[1] + share * along[1]) < most
        })
        .collect();
    let (mut area, mut open) = (0.0, 0.0);
    for pair in angles(near.iter().copied()).windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let middle = 0.5 * (from + to);
        let nearest = near
            .iter()
            .filter_map(|s| Some((met(s, middle)?, *s)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match nearest {
            Some((radius, segment)) if radius < most => {
                let (one, other) = (on_line(segment, from), on_line(segment, to));
                area += 0.5 * one * other * (to - from).sin();
            }
            _ => {
                area += 0.5 * most * most * (to - from);
                open += (to - from) / TAU;
            }
        }
    }
    (area, open)
}

/// The mouth of a port: a flat, closed rim.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouthPlane {
    pub center: Vec3,
    /// Square to the rim, either way.
    pub normal: Vec3,
    /// mm².
    pub area: f64,
    /// From its middle to the farthest place of its rim, mm.
    pub reach: f64,
}

/// How far the farthest of a rim's points is from its middle.
pub(super) fn reach_of(center: Vec3, rim: &[Vec3]) -> f64 {
    rim.iter()
        .map(|p| v3::distance(*p, center))
        .fold(0.0, f64::max)
}

/// The rim's plane, middle and area from its points in order. Refused when
/// the points lie in no plane: `off` is how far a rim may leave it.
pub fn mouth_plane(rim: &[Vec3], off: f64) -> Result<MouthPlane, String> {
    let Some(first) = rim.first().copied() else {
        return Err("its rim has no points".to_owned());
    };
    let mut twice = [0.0; 3];
    for pair in 0..rim.len() {
        let (a, b) = (rim[pair], rim[(pair + 1) % rim.len()]);
        twice = v3::add(twice, v3::cross(v3::sub(a, first), v3::sub(b, first)));
    }
    let area = 0.5 * v3::norm(twice);
    let Some(normal) = v3::unit(twice).filter(|_| area > 1e-6) else {
        return Err("its rim encloses nothing".to_owned());
    };
    if rim
        .iter()
        .any(|p| v3::dot(v3::sub(*p, first), normal).abs() > off)
    {
        return Err("its rim does not lie in one plane".to_owned());
    }
    // The middle of the area, by the triangles from the first point.
    let mut center = [0.0; 3];
    for pair in 0..rim.len() {
        let (a, b) = (rim[pair], rim[(pair + 1) % rim.len()]);
        let part = 0.5 * v3::dot(v3::cross(v3::sub(a, first), v3::sub(b, first)), normal);
        let middle = v3::scale(v3::add(v3::add(first, a), b), 1.0 / 3.0);
        center = v3::add_scaled(center, middle, part / area);
    }
    Ok(MouthPlane {
        center,
        normal,
        area,
        reach: reach_of(center, rim),
    })
}

/// A port as the air goes through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Passage {
    /// Into the box.
    pub inward: Vec3,
    /// From the mouth to the inner end, mm.
    pub length: f64,
    /// Its smallest section, mm².
    pub area: f64,
    /// The length a port of that section all the way would have for the same
    /// weight of air to move, mm: shorter than `length` where the port is
    /// wider.
    pub even_length: f64,
    /// The air in it, mm³.
    pub volume: f64,
    /// A wall this near behind its inner end, mm: the port may bend there.
    pub wall_behind: Option<f64>,
}

/// Follows a port from its mouth straight into the box, between the bodies'
/// surfaces, to where it opens. Refused in words when the rim leads nowhere.
pub fn passage(bodies: &[&Triangulation], mouth: &MouthPlane) -> Result<Passage, String> {
    let radius = (mouth.area / PI).sqrt();
    let most = (REACH * radius).max(PAST * mouth.reach);
    let section = |axes: &Axes, depth: f64| {
        let segments: Vec<Segment> = bodies
            .iter()
            .flat_map(|body| cut(body, axes, depth))
            .collect();
        free_section(&segments, most)
    };
    let step = (0.1 * radius).clamp(0.05, 2.0);
    let filled = |axes: &Axes, depth: f64| {
        let at = axes.point([0.0; 2], depth);
        bodies.iter().any(|body| inside(body, at))
    };
    // The side on which the rim goes on as walls, with air between them.
    let sides = [mouth.normal, v3::scale(mouth.normal, -1.0)].map(|n| {
        let axes = Axes::along(mouth.center, n)?;
        let (area, open) = section(&axes, 0.25 * step);
        let led = open == 0.0 && area < OPENS * mouth.area && !filled(&axes, 0.25 * step);
        led.then_some((axes, area))
    });
    let axes = match sides {
        [Some((one, a)), Some((other, b))] => {
            // Walls on both sides: the box's is the one that stays nearest
            // to the rim's own opening.
            if (a - mouth.area).abs() <= (b - mouth.area).abs() {
                one
            } else {
                other
            }
        }
        [Some((axes, _)), None] | [None, Some((axes, _))] => axes,
        [None, None] => {
            return Err(
                "nothing leads in from its rim: pick the rim of the outer mouth".to_owned(),
            );
        }
    };
    let far = bodies
        .iter()
        .flat_map(|body| &body.points)
        .map(|p| axes.local(*p).1)
        .fold(0.0, f64::max);
    let mut depth = 0.0;
    let (mut least, mut volume, mut slices) = (f64::INFINITY, 0.0, Vec::new());
    let opens = |area: f64, open: f64, least: f64| open > 0.0 || area > OPENS * least;
    loop {
        if depth > far {
            return Err(
                "its inner end was not found: pick the rim of the inner end too".to_owned(),
            );
        }
        let (area, open) = section(&axes, depth + 0.5 * step);
        if opens(area, open, least.min(area)) {
            break;
        }
        if filled(&axes, depth + 0.5 * step) {
            return Err("something stands in it: pick the rim of the inner end too".to_owned());
        }
        least = least.min(area);
        volume += area * step;
        slices.push(area);
        depth += step;
    }
    // The end lies within a step of here.
    let (mut inside, mut outside) = (depth - 0.5 * step, depth + 0.5 * step);
    for _ in 0..12 {
        let middle = 0.5 * (inside + outside);
        let (area, open) = section(&axes, middle);
        if opens(area, open, least) {
            outside = middle;
        } else {
            inside = middle;
        }
    }
    let length = inside.max(0.0);
    if slices.is_empty() || length <= 0.0 {
        return Err("nothing leads in from its rim: pick the rim of the outer mouth".to_owned());
    }
    let last = slices.last().copied().unwrap_or(least);
    let rest = length - depth;
    volume += rest * last;
    let even_length =
        slices.iter().map(|area| step * least / area).sum::<f64>() + rest * least / last;
    // Something solid close behind the end.
    let triangles: Vec<[Vec3; 3]> = bodies
        .iter()
        .flat_map(|body| (0..body.triangles.len()).map(|t| body.corners(t)))
        .collect();
    let wall_behind = Bvh::of_triangles(triangles)
        .first_hit(
            axes.point([0.0; 2], length + 1e-3),
            axes.n,
            2.0 * (least / PI).sqrt(),
            |_| true,
        )
        .map(|(_, distance)| distance);
    Ok(Passage {
        inward: axes.n,
        length,
        area: least,
        even_length,
        volume,
        wall_behind,
    })
}

/// What closes the slit around a driver's frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Seal {
    /// A flat ring from the frame into what is around it, in the plane
    /// through the axes' origin.
    Ring {
        axes: Axes,
        outer: Vec<[f64; 2]>,
        inner: Vec<[f64; 2]>,
        widest: f64,
    },
    /// A round wall from the frame into what it lies on, between two depths.
    Collar {
        axes: Axes,
        radius: f64,
        from: f64,
        to: f64,
        widest: f64,
    },
}

impl Seal {
    /// The widest part of the slit it closes, mm.
    pub fn widest(&self) -> f64 {
        match self {
            Self::Ring { widest, .. } | Self::Collar { widest, .. } => *widest,
        }
    }
}

/// A stretch of material along a line.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    from: f64,
    to: f64,
    /// Whether it is the driver's.
    driver: bool,
}

/// Stretches of material from where a closed surface is met.
fn stretches(mut hits: Vec<f64>, driver: bool, out: &mut Vec<Stretch>) {
    hits.sort_by(f64::total_cmp);
    // Met twice at the edge between two triangles.
    hits.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    for [from, to] in hits.as_chunks::<2>().0 {
        out.push(Stretch {
            from: *from,
            to: *to,
            driver,
        });
    }
}

/// The slit along one direction in a cut: the frame's outer edge and what is
/// next beyond it, each with how thick its material is there.
fn slit_at(cuts: &[(Vec<Segment>, bool)], angle: f64) -> Option<(Stretch, Stretch)> {
    let mut all = Vec::new();
    for (segments, driver) in cuts {
        let mut hits: Vec<f64> = segments.iter().filter_map(|s| met(s, angle)).collect();
        // The origin lies in the material: it begins there.
        if hits.len() % 2 == 1 {
            hits.push(0.0);
        }
        stretches(hits, *driver, &mut all);
    }
    let frame = all
        .iter()
        .filter(|s| s.driver)
        .max_by(|a, b| a.to.total_cmp(&b.to))
        .copied()?;
    let around = all
        .iter()
        .filter(|s| !s.driver && s.to > frame.to)
        .min_by(|a, b| a.from.total_cmp(&b.from))
        .copied()?;
    Some((frame, around))
}

/// A flat ring at `depth`, when a slit no wider than [`SLIT`] runs all round
/// there.
fn ring_at(
    driver: &[&Triangulation],
    others: &[&Triangulation],
    axes: &Axes,
    depth: f64,
) -> Option<Seal> {
    let cuts: Vec<(Vec<Segment>, bool)> = driver
        .iter()
        .map(|body| (cut(body, axes, depth), true))
        .chain(others.iter().map(|body| (cut(body, axes, depth), false)))
        .collect();
    let all: Vec<&Segment> = cuts.iter().flat_map(|(s, _)| s).collect();
    let (mut outer, mut inner, mut widest) = (Vec::new(), Vec::new(), 0.0f64);
    let mut put = |angle: f64| -> Option<()> {
        let (frame, around) = slit_at(&cuts, angle)?;
        let gap = (around.from - frame.to).max(0.0);
        widest = widest.max(gap);
        if gap > SLIT {
            return None;
        }
        let into = INTO.min(0.5 * (frame.to - frame.from));
        let beyond = INTO.min(0.5 * (around.to - around.from.max(frame.to)));
        let at = |radius: f64| [radius * angle.cos(), radius * angle.sin()];
        inner.push(at(frame.to - into));
        outer.push(at(around.from.max(frame.to) + beyond));
        Some(())
    };
    for pair in angles(all.iter().copied()).windows(2) {
        // Just inside each end of the sector: a corner belongs to two.
        let off = (0.01 * (pair[1] - pair[0])).min(1e-4);
        put(pair[0] + off)?;
        put(pair[1] - off)?;
    }
    let origin = axes.point([0.0; 2], depth);
    Some(Seal::Ring {
        axes: Axes { origin, ..*axes },
        outer: thinned(&outer),
        inner: thinned(&inner),
        widest,
    })
}

/// A closed loop without the points that lie on the one before them.
fn thinned(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    const APART: f64 = 0.1;
    let far = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) > APART;
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_none_or(|last| far(last, p)) {
            out.push(*p);
        }
    }
    while out.len() > 3 && !far(&out[0], &out[out.len() - 1]) {
        out.pop();
    }
    out
}

/// Where the line at `(x, y)` along the axes' `n` meets a surface.
fn hits_along(points: &[([f64; 2], f64)], triangles: &[[u32; 3]], at: [f64; 2]) -> Vec<f64> {
    let mut out = Vec::new();
    for triangle in triangles {
        let [a, b, c] = triangle.map(|i| points[i as usize]);
        let side = |p: [f64; 2], q: [f64; 2]| {
            cross2([q[0] - p[0], q[1] - p[1]], [at[0] - p[0], at[1] - p[1]])
        };
        let (wa, wb, wc) = (side(b.0, c.0), side(c.0, a.0), side(a.0, b.0));
        let whole = wa + wb + wc;
        if whole.abs() < 1e-12 {
            continue;
        }
        if [wa, wb, wc].iter().all(|w| w / whole >= 0.0) {
            out.push((wa * a.1 + wb * b.1 + wc * c.1) / whole);
        }
    }
    out
}

/// A round wall at `radius` that closes a slit no wider than [`SLIT`] under
/// the frame, when there is one all round.
fn collar_at(driver: &[Flat], others: &[Flat], axes: &Axes, radius: f64) -> Option<Seal> {
    const AROUND: u32 = 72;
    // The depths that are in the material all round, before the slit and
    // after it.
    let whole = [f64::NEG_INFINITY, f64::INFINITY];
    let (mut above, mut below) = (whole, whole);
    let mut widest = 0.0f64;
    let mut frame_first = None;
    for k in 0..AROUND {
        // Off the axes: a square frame's middles are edges of triangles.
        let angle = TAU * (f64::from(k) + 0.37) / f64::from(AROUND);
        let at = [radius * angle.cos(), radius * angle.sin()];
        let mut all = Vec::new();
        for (bodies, is_driver) in [(driver, true), (others, false)] {
            for body in bodies {
                stretches(
                    hits_along(&body.points, body.triangles, at),
                    is_driver,
                    &mut all,
                );
            }
        }
        all.sort_by(|a, b| a.from.total_cmp(&b.from));
        let (one, other) = all
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .filter(|(one, other)| one.driver != other.driver)
            .min_by(|a, b| (a.1.from - a.0.to).total_cmp(&(b.1.from - b.0.to)))?;
        let gap = (other.from - one.to).max(0.0);
        if gap > SLIT || *frame_first.get_or_insert(one.driver) != one.driver {
            return None;
        }
        widest = widest.max(gap);
        above = [above[0].max(one.from), above[1].min(one.to)];
        below = [below[0].max(other.from), below[1].min(other.to)];
    }
    let from = above[1] - INTO.min(0.5 * (above[1] - above[0]));
    let to = below[0] + INTO.min(0.5 * (below[1] - below[0]));
    if above[1] <= above[0] || below[1] <= below[0] || from >= to {
        return None;
    }
    Some(Seal::Collar {
        axes: *axes,
        radius,
        from,
        to,
        widest,
    })
}

/// A surface's points in the axes' coordinates.
struct Flat<'a> {
    points: Vec<([f64; 2], f64)>,
    triangles: &'a [[u32; 3]],
}

fn flat<'a>(bodies: &[&'a Triangulation], axes: &Axes) -> Vec<Flat<'a>> {
    bodies
        .iter()
        .map(|body| Flat {
            points: body.points.iter().map(|p| axes.local(*p)).collect(),
            triangles: &body.triangles,
        })
        .collect()
}

/// What closes the slit around a driver's frame, `axes` in the middle of the
/// driver with `n` the way it looks; None when no slit of at most [`SLIT`]
/// runs all round it.
pub fn seal(driver: &[&Triangulation], others: &[&Triangulation], axes: &Axes) -> Option<Seal> {
    const MOST_CUTS: usize = 120;
    let own = flat(driver, axes);
    let (mut low, mut high, mut reach) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
    for (at, depth) in own.iter().flat_map(|body| &body.points) {
        low = low.min(*depth);
        high = high.max(*depth);
        reach = reach.max(at[0].hypot(at[1]));
    }
    let beside = flat(others, axes);
    // Between the depths at which something begins or ends the cuts are
    // alike.
    let mut depths: Vec<f64> = own
        .iter()
        .chain(&beside)
        .flat_map(|body| &body.points)
        .filter(|(at, depth)| {
            (low..=high).contains(depth) && at[0].hypot(at[1]) <= 1.5 * reach + SLIT
        })
        .map(|(_, depth)| *depth)
        .collect();
    depths.sort_by(f64::total_cmp);
    depths.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let middles: Vec<f64> = depths.windows(2).map(|p| 0.5 * (p[0] + p[1])).collect();
    let each = middles.len().div_ceil(MOST_CUTS).max(1);
    let ring = middles
        .iter()
        .step_by(each)
        .filter_map(|depth| ring_at(driver, others, axes, *depth))
        .min_by(|a, b| a.widest().total_cmp(&b.widest()));
    if ring.is_some() {
        return ring;
    }
    // The outermost: a frame lies on the wall with its rim, and a magnet near
    // a back wall closes nothing.
    (1..32)
        .rev()
        .find_map(|k| collar_at(&own, &beside, axes, reach * f64::from(k) / 32.0))
}

/// Whether a point lies in the material of a closed surface: by the solid
/// angle the surface has seen from it.
pub fn inside(surface: &Triangulation, p: Vec3) -> bool {
    let mut whole = 0.0;
    for t in 0..surface.triangles.len() {
        let [a, b, c] = surface.corners(t).map(|q| v3::sub(q, p));
        let (la, lb, lc) = (v3::norm(a), v3::norm(b), v3::norm(c));
        let over = v3::dot(a, v3::cross(b, c));
        let under = la * lb * lc + v3::dot(a, b) * lc + v3::dot(b, c) * la + v3::dot(c, a) * lb;
        whole += 2.0 * over.atan2(under);
    }
    whole.abs() > TAU
}

/// Where a box leaks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leak {
    /// The narrowest place on the way out.
    pub at: Vec3,
    /// How wide it is there, mm: across the largest ball that goes
    /// through.
    pub width: f64,
}

/// A grid whose links know whether a surface is between their ends.
struct Grid {
    /// The places along each axis.
    lines: [Vec<f64>; 3],
    /// By axis, then by node: a surface lies between it and the next one
    /// along the axis.
    blocked: [Vec<bool>; 3],
}

impl Grid {
    fn new(bodies: &[&Triangulation], cells: usize) -> Option<Self> {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in bodies.iter().flat_map(|body| &body.points) {
            for k in 0..3 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        let longest = (0..3).map(|k| high[k] - low[k]).fold(0.0, f64::max);
        if !(longest.is_finite() && longest > 0.0) {
            return None;
        }
        let step = longest / cells as f64;
        // Off every round number, so that no line runs in a face.
        let lines: [Vec<f64>; 3] = std::array::from_fn(|k| {
            let from = low[k] - 1.618 * step;
            let count = ((high[k] - low[k] + 3.0 * step) / step).ceil() as usize + 1;
            let mut out: Vec<f64> = (0..count).map(|i| from + i as f64 * step).collect();
            // And one in each gap between two flat faces across the axis.
            let mut faces: Vec<f64> = bodies
                .iter()
                .flat_map(|body| {
                    body.triangles.iter().filter_map(|t| {
                        let [a, b, c] = t.map(|i| body.points[i as usize][k]);
                        ((a - b).abs() < 1e-6 && (b - c).abs() < 1e-6).then_some(a)
                    })
                })
                .collect();
            faces.sort_by(f64::total_cmp);
            faces.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
            out.extend(
                faces
                    .windows(2)
                    .filter(|pair| pair[1] - pair[0] < 2.0 * step)
                    .map(|pair| 0.5 * (pair[0] + pair[1])),
            );
            out.sort_by(f64::total_cmp);
            out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            out
        });
        let count = lines.iter().map(Vec::len).product::<usize>();
        if count > 40_000_000 {
            return None;
        }
        let mut grid = Self {
            lines,
            blocked: std::array::from_fn(|_| vec![false; count]),
        };
        for body in bodies {
            for t in 0..body.triangles.len() {
                grid.block(body.corners(t));
            }
        }
        Some(grid)
    }

    fn node(&self, at: [usize; 3]) -> usize {
        (at[2] * self.lines[1].len() + at[1]) * self.lines[0].len() + at[0]
    }

    fn at(&self, node: usize) -> [usize; 3] {
        let (nx, ny) = (self.lines[0].len(), self.lines[1].len());
        [node % nx, node / nx % ny, node / nx / ny]
    }

    fn place(&self, node: usize) -> Vec3 {
        let at = self.at(node);
        std::array::from_fn(|k| self.lines[k][at[k]])
    }

    /// Marks the links a triangle lies across.
    fn block(&mut self, corners: [Vec3; 3]) {
        for k in 0..3 {
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            let flat = corners.map(|p| [p[i], p[j]]);
            let range = |axis: usize, lines: &[f64]| {
                let values = flat.map(|p| p[axis]);
                let low = values.iter().copied().fold(f64::INFINITY, f64::min) - 1e-7;
                let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max) + 1e-7;
                lines.partition_point(|x| *x < low)..lines.partition_point(|x| *x <= high)
            };
            let side = |p: [f64; 2], q: [f64; 2], at: [f64; 2]| {
                cross2([q[0] - p[0], q[1] - p[1]], [at[0] - p[0], at[1] - p[1]])
            };
            let whole = cross2(
                [flat[1][0] - flat[0][0], flat[1][1] - flat[0][1]],
                [flat[2][0] - flat[0][0], flat[2][1] - flat[0][1]],
            );
            if whole.abs() < 1e-12 {
                continue;
            }
            let (along_i, along_j) = (range(0, &self.lines[i]), range(1, &self.lines[j]));
            for a in along_i {
                for b in along_j.clone() {
                    let at = [self.lines[i][a], self.lines[j][b]];
                    let weights = [
                        side(flat[1], flat[2], at) / whole,
                        side(flat[2], flat[0], at) / whole,
                        side(flat[0], flat[1], at) / whole,
                    ];
                    // A little over the edges, so that none slips between
                    // two triangles.
                    if weights.iter().any(|w| *w < -1e-9) {
                        continue;
                    }
                    let height: f64 = (0..3).map(|c| weights[c] * corners[c][k]).sum();
                    let next = self.lines[k].partition_point(|x| *x < height);
                    if next == 0 || next == self.lines[k].len() {
                        continue;
                    }
                    let mut node = [0; 3];
                    node[k] = next - 1;
                    node[i] = a;
                    node[j] = b;
                    let node = self.node(node);
                    self.blocked[k][node] = true;
                }
            }
        }
    }

    /// The nodes a node is joined to by a link nothing lies across.
    fn next_to(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        let at = self.at(node);
        let strides = [
            1,
            self.lines[0].len(),
            self.lines[0].len() * self.lines[1].len(),
        ];
        (0..3).flat_map(move |k| {
            let up = (at[k] + 1 < self.lines[k].len() && !self.blocked[k][node])
                .then(|| node + strides[k]);
            let down =
                (at[k] > 0 && !self.blocked[k][node - strides[k]]).then(|| node - strides[k]);
            up.into_iter().chain(down)
        })
    }

    fn is_outside(&self, node: usize) -> bool {
        let at = self.at(node);
        (0..3).any(|k| at[k] == 0 || at[k] + 1 == self.lines[k].len())
    }

    /// The nodes that can be seen from a point, among the nearest ones.
    fn seen_from(&self, tree: &Bvh, p: Vec3) -> Vec<usize> {
        let around: [std::ops::Range<usize>; 3] = std::array::from_fn(|k| {
            let next = self.lines[k].partition_point(|x| *x < p[k]);
            next.saturating_sub(2)..(next + 2).min(self.lines[k].len())
        });
        let mut out = Vec::new();
        for x in around[0].clone() {
            for y in around[1].clone() {
                for z in around[2].clone() {
                    let node = self.node([x, y, z]);
                    let way = v3::sub(self.place(node), p);
                    let clear = v3::unit(way).is_none_or(|unit| {
                        tree.first_hit(p, unit, v3::norm(way), |_| true).is_none()
                    });
                    if clear {
                        out.push(node);
                    }
                }
            }
        }
        out
    }
}

/// A node on the way out, the roomiest first.
#[derive(PartialEq)]
struct Step {
    /// How near a surface the way came so far.
    room: f64,
    node: usize,
}

impl Eq for Step {}

impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Step {
    fn cmp(&self, other: &Self) -> Ordering {
        self.room
            .total_cmp(&other.room)
            .then_with(|| other.node.cmp(&self.node))
    }
}

/// The way out of a box from a point inside it: the roomiest one, and where
/// it is the narrowest. A way found is a true one, whatever the grid; None
/// when none was found, which a very small hole beside the grid's lines can
/// be the reason of.
pub fn leak(bodies: &[&Triangulation], from: Vec3) -> Option<Leak> {
    let tree = Bvh::of_triangles(
        bodies
            .iter()
            .flat_map(|body| (0..body.triangles.len()).map(|t| body.corners(t)))
            .collect(),
    );
    [60, 97, 151].into_iter().find_map(|cells| {
        let grid = Grid::new(bodies, cells)?;
        let start = grid.seen_from(&tree, from);
        // Whether there is a way at all, before the roomiest is looked for.
        let mut seen = vec![false; grid.blocked[0].len()];
        let mut todo = start.clone();
        for node in &start {
            seen[*node] = true;
        }
        let mut out = false;
        while let Some(node) = todo.pop() {
            if grid.is_outside(node) {
                out = true;
                break;
            }
            for next in grid.next_to(node) {
                if !seen[next] {
                    seen[next] = true;
                    todo.push(next);
                }
            }
        }
        out.then(|| roomiest(&grid, &tree, &start)).flatten()
    })
}

/// The narrowest place of the roomiest way from the nodes to the outside.
fn roomiest(grid: &Grid, tree: &Bvh, start: &[usize]) -> Option<Leak> {
    const NONE: u32 = u32::MAX;
    let room = |node: usize| {
        tree.closest(grid.place(node))
            .map_or(f64::INFINITY, |c| c.distance)
    };
    let mut before = vec![NONE; grid.blocked[0].len()];
    let mut heap = BinaryHeap::new();
    for node in start {
        before[*node] = *node as u32;
        heap.push(Step {
            room: room(*node),
            node: *node,
        });
    }
    let mut end = None;
    while let Some(step) = heap.pop() {
        if grid.is_outside(step.node) {
            end = Some(step.node);
            break;
        }
        for next in grid.next_to(step.node) {
            if before[next] == NONE {
                before[next] = step.node as u32;
                heap.push(Step {
                    room: step.room.min(room(next)),
                    node: next,
                });
            }
        }
    }
    let mut node = end?;
    // Places along the way, closer than the grid's own: a hole in a thin
    // sheet may have no node in it.
    const BETWEEN: u32 = 8;
    let mut way = Vec::new();
    loop {
        let from = before[node] as usize;
        let (a, b) = (grid.place(node), grid.place(from));
        for k in 0..BETWEEN {
            let at = v3::add_scaled(a, v3::sub(b, a), f64::from(k) / f64::from(BETWEEN));
            way.extend(tree.closest(at).map(|c| (c.distance, at)));
        }
        if from == node {
            break;
        }
        node = from;
    }
    // The ways of the grid run beside a hole's middle: what counts is the
    // room in the middle, the least along the way. A place has no more in
    // its middle than at itself.
    way.sort_by(|a, b| a.0.total_cmp(&b.0));
    let open = (0..3)
        .map(|k| grid.lines[k].last().zip(grid.lines[k].first()))
        .map(|ends| ends.map_or(0.0, |(last, first)| last - first))
        .fold(0.0, f64::max);
    let mut narrowest: Option<(f64, Vec3)> = None;
    for (room, at) in way {
        if narrowest.is_some_and(|(least, _)| room >= least) {
            break;
        }
        let most = narrowest.map_or(open, |(least, _)| least);
        let (own, middle) = in_the_middle(tree, at, most);
        if narrowest.is_none_or(|(least, _)| own < least) {
            narrowest = Some((own, middle));
        }
    }
    narrowest.map(|(least, at)| Leak {
        at,
        width: 2.0 * least,
    })
}

/// The largest ball that a place in a narrow opening is pushed into by the
/// walls around it: away from the nearest one until another is as near, on
/// between the two, and so on until they hold it from both sides. Its radius
/// and its middle; in a round hole the hole's own. One that has come to
/// `most` is in the open and goes no farther.
fn in_the_middle(tree: &Bvh, from: Vec3, most: f64) -> (f64, Vec3) {
    /// The most times it is pushed.
    const PUSHES: usize = 12;
    /// How far on, by its radius, the wall that stopped it is the nearest.
    const ON: f64 = 1e-4;
    let room = |p: Vec3| tree.closest(p).map_or(f64::INFINITY, |c| c.distance);
    let away = |p: Vec3| {
        let near = tree.closest(p)?;
        v3::unit(v3::sub(p, near.point))
    };
    let (mut at, mut least) = (from, room(from));
    let Some(mut way) = away(at) else {
        return (least, at);
    };
    let mut held = false;
    for _ in 0..PUSHES {
        // On along `way` while there is more room, never farther at a time
        // than the ball free around the place, so that no wall is passed.
        loop {
            if least >= most {
                return (least, at);
            }
            let on = v3::add_scaled(at, way, least);
            let there = room(on);
            if there <= 1.999 * least {
                break;
            }
            (at, least) = (on, there);
        }
        // The most between here and there: the room grows, then falls.
        let (mut low, mut high) = (0.0, least);
        for _ in 0..40 {
            let third = (high - low) / 3.0;
            let (one, other) = (low + third, high - third);
            if room(v3::add_scaled(at, way, one)) < room(v3::add_scaled(at, way, other)) {
                low = one;
            } else {
                high = other;
            }
        }
        let there = v3::add_scaled(at, way, 0.5 * (low + high));
        let now = room(there);
        let grew = now > least * (1.0 + 1e-6);
        if grew {
            (at, least) = (there, now);
        } else if held {
            break;
        }
        held = !grew;
        // The walls it is between now: the one behind and the one ahead.
        let step = ON * least;
        let (Some(behind), Some(ahead)) = (
            away(v3::add_scaled(at, way, -step)),
            away(v3::add_scaled(at, way, step)),
        ) else {
            break;
        };
        if v3::dot(behind, ahead) <= -0.999 {
            // From both sides.
            break;
        }
        let Some(between) = v3::unit(v3::add(behind, ahead)) else {
            break;
        };
        way = between;
    }
    (least, at)
}

#[cfg(test)]
#[path = "loudspeaker_air_tests.rs"]
mod tests;
