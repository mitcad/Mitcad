// SPDX-License-Identifier: MIT
//! Round finishing (docs/cam.md, "3-axis machining"; mitcad#6017): passes
//! round a center over the bodies' surfaces, for domes, bowls, bosses and
//! wheels; the tool is dropped onto the surfaces along each pass as raster
//! finishing drops it ([`super::raster`]).
//!
//! The center is the one given, else the middle of the box round the
//! boundary's outline.
//!
//! **Spiral**: one pass along an Archimedean spiral, its turns evenly
//! apart, at most the stepover.
//! - It starts at the center, or at an island round the center with one
//!   turn along that island's edge (a wheel's hub).
//! - Where the boundary is a circle round the center it ends with one turn
//!   along that circle; else it goes out to the boundary's farthest
//!   corner. Where it leaves the boundary it is cut into stretches.
//! - Its points are within the tolerance of the spiral on the surfaces.
//!
//! **Radial**: straight passes along radii, evenly round the center, at
//! most the stepover apart at the boundary's farthest point (or at
//! `stepover_radius`).
//! - Toward the center every other pass ends where it would come closer
//!   than `min_spacing` to its neighbours, then every other one of those
//!   left, and so on. The passes that go farthest in end round a circle
//!   narrower than the stepover. The gaps this leaves are at most the
//!   stepover wide, so `min_spacing` is at most half of it.
//! - To halve evenly the passes are 4 to 7 times a power of two, up to a
//!   quarter more of them than the stepover alone asks for.
//!
//! **Order and direction.** `outside_in` runs from the edge to the center,
//! else from the center out (each pass of the radial pattern too: the tool
//! goes back over the retract height). `direction` puts the material not
//! yet finished, outside the spiral or on the side the radii turn to, on
//! the right of the travel (climb) or on its left (conventional).
//!
//! The boundary, the slope limit, the stock to leave and the joins between
//! passes are raster finishing's.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_8, PI, TAU};

use serde::{Deserialize, Serialize};

use super::path::Area;
use super::raster::{DEFAULT_STEPOVER_SHARE, Linker, Point, Probe, runs, stretches};
use super::surface::{Surface, SurfaceCutter};
use super::zlevel::{
    TOLERANCE, check_slope, check_surface_op, polygon, segment_distance, simplified_by,
};
use super::{Direction, Heights};
use crate::CamError;
use crate::geom::{Contour, Region};
use crate::tool::{Cutting, Tool};
use crate::toolpath::Toolpath;

/// How close radial passes come to each other near the center when
/// `min_spacing` is not given, as a share of the stepover.
pub const DEFAULT_MIN_SPACING_SHARE: f64 = 0.4;

/// How far inside a round boundary's edge the spiral's turn along it runs
/// (mm), so that no rounding puts it outside.
const EDGE_GAP: f64 = 1e-6;

/// An outline whose distance from the center varies at most this share of
/// the stepover is a circle round it.
const ROUND_SHARE: f64 = 0.1;

/// The most turns or radii.
const MAX_PASSES: f64 = 100_000.0;

/// How the passes run round the center.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundPattern {
    /// One continuous spiral.
    #[default]
    Spiral,
    /// Straight passes along radii.
    Radial,
}

/// A round finishing operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundOp {
    #[serde(default)]
    pub pattern: RoundPattern,
    /// The center of the passes; the middle of the boundary's box when
    /// none.
    #[serde(default)]
    pub center: Option<[f64; 2]>,
    /// From the edge to the center instead of from the center out.
    #[serde(default)]
    pub outside_in: bool,
    #[serde(default)]
    pub direction: Direction,
    /// Where the tool's center goes; the box round the bodies when none.
    #[serde(default)]
    pub boundary: Option<Region>,
    /// The distance between turns or radii (mm), at most the tool's
    /// diameter; `None`: a tenth of the diameter, of a tapered mill's ball
    /// tip.
    #[serde(default)]
    pub stepover: Option<f64>,
    /// How far from the center the radii are the stepover apart; the
    /// boundary's farthest point when none. Not used by the spiral.
    #[serde(default)]
    pub stepover_radius: Option<f64>,
    /// The closest radii come to each other (mm), at most half the
    /// stepover; [`DEFAULT_MIN_SPACING_SHARE`] of it when none.
    #[serde(default)]
    pub min_spacing: Option<f64>,
    /// Cut only where the surface is at most this steep (degrees from
    /// the horizontal); every slope when none.
    #[serde(default)]
    pub max_slope: Option<f64>,
    /// The stock's top: the retract height is above it.
    pub top: f64,
    /// The lowest the tip goes, where nothing is under the tool.
    pub bottom: f64,
    pub heights: Heights,
    #[serde(default)]
    pub stock_to_leave: f64,
    pub cutting: Cutting,
    /// How far the path may be from the exact one between its points
    /// (mm); 0.01 when none.
    #[serde(default)]
    pub tolerance: Option<f64>,
}

impl RoundOp {
    pub fn stepover_for(&self, tool: &Tool) -> f64 {
        self.stepover
            .unwrap_or(tool.end_diameter() * DEFAULT_STEPOVER_SHARE)
    }
}

/// How far a polygon's nearest edge and its farthest corner are from `c`.
fn reach(polygon: &[[f64; 2]], c: [f64; 2]) -> (f64, f64) {
    let mut near = f64::INFINITY;
    let mut far: f64 = 0.0;
    for (k, a) in polygon.iter().enumerate() {
        let b = polygon[(k + 1) % polygon.len()];
        near = near.min(segment_distance(c, *a, b));
        far = far.max((a[0] - c[0]).hypot(a[1] - c[1]));
    }
    (near, far)
}

/// Whether `p` is inside the polygons, even-odd (an island's inside is
/// outside).
fn inside(polygons: &[Vec<[f64; 2]>], p: [f64; 2]) -> bool {
    let mut odd = false;
    for poly in polygons {
        for (k, a) in poly.iter().enumerate() {
            let b = poly[(k + 1) % poly.len()];
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                odd = !odd;
            }
        }
    }
    odd
}

/// How far the point `p` is from the line between `a` and `b`, in space.
fn off_line(p: &Point, a: &Point, b: &Point) -> f64 {
    let at = |q: &Point| [q.xy[0], q.xy[1], q.z];
    let (p, a, b) = (at(p), at(a), at(b));
    let d = [0, 1, 2].map(|k| b[k] - a[k]);
    let v = [0, 1, 2].map(|k| p[k] - a[k]);
    let dot = |x: [f64; 3], y: [f64; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let len2 = dot(d, d);
    let t = if len2 > 0.0 {
        (dot(v, d) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let e = [0, 1, 2].map(|k| v[k] - t * d[k]);
    dot(e, e).sqrt()
}

/// An edge of the boundary and its reach from the center.
struct Edge {
    a: [f64; 2],
    b: [f64; 2],
    near: f64,
    far: f64,
}

/// The spiral, from the inside out: `turns` whole turns `pitch` apart from
/// the radius `inner`, with a level turn before them and after them where
/// they follow an edge. `u` is the angle turned.
struct Spiral {
    center: [f64; 2],
    /// 1 turning counter-clockwise on the way out, else -1.
    sense: f64,
    inner: f64,
    pitch: f64,
    turns: f64,
    first_turn: bool,
    last_turn: bool,
}

impl Spiral {
    /// The spiral over the boundary's `polygons`, its outline first; none
    /// when there is nothing round the center to go over.
    fn over(
        polygons: &[Vec<[f64; 2]>],
        center: [f64; 2],
        direction: Direction,
        stepover: f64,
    ) -> Result<Option<Spiral>, CamError> {
        let Some((outer, islands)) = polygons.split_first() else {
            return Ok(None);
        };
        let slack = ROUND_SHARE * stepover;
        let within = |p: &Vec<[f64; 2]>| inside(std::slice::from_ref(p), center);
        let centered = within(outer);
        let (near, far) = reach(outer, center);
        let last_turn = centered && far - near <= slack;
        let end = if last_turn { near - EDGE_GAP } else { far };
        let (inner, first_turn) = if !centered {
            (near, false)
        } else if let Some(island) = islands.iter().find(|i| within(i)) {
            let (near, far) = reach(island, center);
            if far - near <= slack {
                (far + EDGE_GAP, true)
            } else {
                (near, false)
            }
        } else {
            (0.0, false)
        };
        if end <= inner {
            return Ok(None);
        }
        let turns = ((end - inner) / stepover - 1e-9).ceil().max(1.0);
        if turns > MAX_PASSES {
            return Err(CamError::new("The boundary is too wide for the stepover."));
        }
        Ok(Some(Spiral {
            center,
            // The material not finished yet is outside on the way out and
            // inside on the way in: on the travel's right both ways.
            sense: match direction {
                Direction::Climb => 1.0,
                Direction::Conventional => -1.0,
            },
            inner,
            pitch: (end - inner) / turns,
            turns,
            first_turn,
            last_turn,
        }))
    }

    fn radius(&self, u: f64) -> f64 {
        let before = f64::from(u8::from(self.first_turn));
        self.inner + self.pitch * (u / TAU - before).clamp(0.0, self.turns)
    }

    fn at(&self, u: f64) -> [f64; 2] {
        let r = self.radius(u);
        let (sin, cos) = (self.sense * u).sin_cos();
        [self.center[0] + r * cos, self.center[1] + r * sin]
    }

    /// Angles along the whole spiral: at most `spacing` apart, the lines
    /// between them within half the tolerance of it, each turn's start one
    /// of them.
    fn stations(&self, spacing: f64, tolerance: f64) -> Vec<f64> {
        let turns =
            self.turns + f64::from(u8::from(self.first_turn)) + f64::from(u8::from(self.last_turn));
        let mut out = vec![0.0];
        for turn in 0..turns as usize {
            let start = TAU * turn as f64;
            let r = self.radius(start + TAU).max(1e-9);
            let step = FRAC_PI_8.min(spacing / r).min((4.0 * tolerance / r).sqrt());
            let n = (TAU / step).ceil().max(16.0) as usize;
            out.extend((1..=n).map(|i| start + TAU * i as f64 / n as f64));
        }
        out
    }

    /// Where the spiral crosses `edge` between two angles, each with its
    /// point.
    fn crossing(&self, edge: &Edge, lo: (f64, [f64; 2]), hi: (f64, [f64; 2])) -> Option<f64> {
        let d = [edge.b[0] - edge.a[0], edge.b[1] - edge.a[1]];
        let left = |p: [f64; 2]| d[0] * (p[1] - edge.a[1]) - d[1] * (p[0] - edge.a[0]) >= 0.0;
        let from = left(lo.1);
        if from == left(hi.1) {
            return None;
        }
        let (mut lo, mut hi) = (lo.0, hi.0);
        for _ in 0..50 {
            let mid = (lo + hi) / 2.0;
            if left(self.at(mid)) == from {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        // On the edge itself, not on the line past its ends.
        (segment_distance(self.at(hi), edge.a, edge.b) <= 1e-6).then_some(hi)
    }

    /// The stretches of the spiral inside the polygons, each as its angles
    /// from `stations` with its ends on the boundary.
    fn stretches(&self, stations: &[f64], polygons: &[Vec<[f64; 2]>]) -> Vec<Vec<f64>> {
        let edges: Vec<Edge> = polygons
            .iter()
            .flat_map(|poly| (0..poly.len()).map(move |k| (poly[k], poly[(k + 1) % poly.len()])))
            .map(|(a, b)| {
                let far = |p: [f64; 2]| (p[0] - self.center[0]).hypot(p[1] - self.center[1]);
                Edge {
                    a,
                    b,
                    near: segment_distance(self.center, a, b),
                    far: far(a).max(far(b)),
                }
            })
            .collect();
        let mut out = Vec::new();
        let mut open: Vec<f64> = Vec::new();
        // The edges a turn can reach.
        let mut near: Vec<&Edge> = Vec::new();
        let mut turn = None;
        let mut within = None;
        for w in stations.windows(2) {
            let (lo, hi) = (w[0], w[1]);
            let this = ((lo + hi) / 2.0 / TAU) as usize;
            if turn != Some(this) {
                turn = Some(this);
                let start = TAU * this as f64;
                let (r0, r1) = (self.radius(start), self.radius(start + TAU));
                near = edges
                    .iter()
                    .filter(|e| e.near <= r1 + 1e-6 && e.far >= r0 - 1e-6)
                    .collect();
            }
            let mut cuts: Vec<f64> = Vec::new();
            if !near.is_empty() {
                let (a, b) = ((lo, self.at(lo)), (hi, self.at(hi)));
                cuts.extend(near.iter().filter_map(|e| self.crossing(e, a, b)));
            }
            cuts.sort_by(f64::total_cmp);
            let crossed = !cuts.is_empty();
            let mut from = lo;
            for to in cuts.into_iter().chain([hi]) {
                if to - from <= 1e-12 {
                    continue;
                }
                let now = match within {
                    Some(known) if !crossed => known,
                    _ => inside(polygons, self.at((from + to) / 2.0)),
                };
                within = Some(now);
                if now {
                    if open.is_empty() {
                        open.push(from);
                    }
                    open.push(to);
                } else if !open.is_empty() {
                    out.push(std::mem::take(&mut open));
                }
                from = to;
            }
        }
        if !open.is_empty() {
            out.push(open);
        }
        out
    }

    /// The tool dropped along a stretch, again halfway where the line
    /// between two points is off by more than half the tolerance or the
    /// slope's verdict changes.
    fn profile(&self, probe: &Probe, stretch: &[f64]) -> Vec<Point> {
        let mut out: Vec<Point> = Vec::with_capacity(stretch.len());
        for &u in stretch {
            let next = probe.dropped(self.at(u), u);
            if let Some(&last) = out.last() {
                self.refine(probe, last, next, 0, &mut out);
            } else {
                out.push(next);
            }
        }
        out
    }

    fn refine(&self, probe: &Probe, lo: Point, hi: Point, depth: u32, out: &mut Vec<Point>) {
        if depth < 8 {
            let u = (lo.u + hi.u) / 2.0;
            let mid = probe.dropped(self.at(u), u);
            if off_line(&mid, &lo, &hi) > probe.tolerance / 2.0
                || mid.keep != lo.keep
                || mid.keep != hi.keep
            {
                self.refine(probe, lo, mid, depth + 1, out);
                self.refine(probe, mid, hi, depth + 1, out);
                return;
            }
        }
        out.push(hi);
    }

    /// The spiral's runs on the surfaces, from the inside out.
    fn runs(&self, probe: &Probe, polygons: &[Vec<[f64; 2]>]) -> Vec<Vec<Point>> {
        let stations = self.stations(probe.spacing, probe.tolerance);
        self.stretches(&stations, polygons)
            .iter()
            .take_while(|_| !crate::stop::asked())
            .flat_map(|stretch| curve_runs(&self.profile(probe, stretch), probe.tolerance / 2.0))
            .collect()
    }
}

/// The stretches of a curved profile that are cut, each drawn within
/// `tolerance` in space, a quarter of a turn at a time.
fn curve_runs(points: &[Point], tolerance: f64) -> Vec<Vec<Point>> {
    points
        .split(|p| !p.keep)
        .filter(|run| run.len() >= 2)
        .map(|run| {
            let mut out = vec![run[0]];
            let mut from = 0;
            while from + 1 < run.len() {
                let quarter = run[from].u + FRAC_PI_2;
                let to = (from + run[from..].partition_point(|p| p.u <= quarter))
                    .clamp(from + 2, run.len());
                let piece = &run[from..to];
                let kept = simplified_by(piece.len(), tolerance, |k, a, b| {
                    off_line(&piece[k], &piece[a], &piece[b])
                });
                out.extend(kept.into_iter().skip(1).map(|i| piece[i]));
                from = to - 1;
            }
            out
        })
        .collect()
}

/// The radii of a radial finishing: `few` times two to the power
/// `halvings`, evenly round the center.
struct Radii {
    few: usize,
    halvings: u32,
    min_spacing: f64,
}

impl Radii {
    /// The fewest radii at most `stepover` apart at the radius `at` that
    /// halve down to a few, whose ends round the center leave no hole
    /// wider than the stepover.
    fn new(at: f64, stepover: f64, min_spacing: f64) -> Result<Radii, CamError> {
        let least = (TAU * at / stepover - 1e-9).ceil().max(4.0);
        if least > MAX_PASSES {
            return Err(CamError::new("The boundary is too wide for the stepover."));
        }
        let least = least as usize;
        let best = (4..=7_usize)
            .filter(|&few| few == 4 || min_spacing / (PI / few as f64).sin() <= stepover)
            .map(|few| {
                let halvings = (0..).find(|&h| few << h >= least).unwrap_or(0);
                (few << halvings, few, halvings)
            })
            .min();
        let (_, few, halvings) = best.unwrap_or((4, 4, 0));
        Ok(Radii {
            few,
            halvings,
            min_spacing,
        })
    }

    fn count(&self) -> usize {
        self.few << self.halvings
    }

    /// How far from the center pass `k` ends: where the ones going on
    /// beside it are the smallest spacing away, and the last few where
    /// their own ends are.
    fn inner_end(&self, k: usize) -> f64 {
        let halved = if k == 0 {
            self.halvings
        } else {
            k.trailing_zeros().min(self.halvings)
        };
        if halved == self.halvings {
            self.min_spacing / (2.0 * (PI / self.few as f64).sin())
        } else {
            let left = self.count() >> halved;
            self.min_spacing / (TAU / left as f64).sin()
        }
    }
}

/// The toolpath of a round finishing.
pub fn round_finish(op: &RoundOp, surface: &Surface, tool: &Tool) -> Result<Toolpath, CamError> {
    let cutter = SurfaceCutter::of_tool(tool)?.under_shank_of(tool);
    op.cutting.validate().map_err(CamError::new)?;
    op.heights.validate(op.top)?;
    if !(op.bottom.is_finite() && op.bottom <= op.top) {
        return Err(CamError::new("The bottom must be below the top."));
    }
    let tolerance = op.tolerance.unwrap_or(TOLERANCE);
    check_surface_op(surface, tolerance, op.stock_to_leave, op.heights.retract)?;
    check_slope(op.max_slope)?;
    let stepover = op.stepover_for(tool);
    if !(stepover.is_finite() && stepover > 0.0) {
        return Err(CamError::new("The stepover must be more than zero."));
    }
    if stepover > tool.diameter + 1e-9 {
        return Err(CamError::new(
            "The stepover must not be more than the tool's diameter.",
        ));
    }
    if op
        .stepover_radius
        .is_some_and(|r| !(r.is_finite() && r > 0.0))
    {
        return Err(CamError::new("The Stepover Radius must be more than 0."));
    }
    let min_spacing = op
        .min_spacing
        .unwrap_or(stepover * DEFAULT_MIN_SPACING_SHARE);
    if !(min_spacing.is_finite() && min_spacing > 0.0 && min_spacing <= stepover / 2.0 + 1e-9) {
        return Err(CamError::new(
            "The closest spacing of the radial passes must be more than zero and at most half the stepover.",
        ));
    }
    let (smin, smax) = surface.bounds();
    let boundary = match &op.boundary {
        Some(region) => {
            region.validate().map_err(CamError::new)?;
            region.clone()
        }
        None => Region::new(
            Contour::rectangle([smin[0], smin[1]], [smax[0], smax[1]]),
            Vec::new(),
        ),
    };
    let center = match op.center {
        Some(c) if c.iter().all(|v| v.is_finite()) => c,
        Some(_) => return Err(CamError::new("The center of the passes must be a point.")),
        None => {
            let (lo, hi) = boundary
                .outer
                .bounds()
                .ok_or_else(|| CamError::nothing(NOTHING))?;
            [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
        }
    };
    let area = Area::of_region(&boundary);
    let polygons: Vec<Vec<[f64; 2]>> = std::iter::once(&boundary.outer)
        .chain(&boundary.islands)
        .map(|c| polygon(c, tolerance / 10.0))
        .collect();
    let probe = Probe {
        surface,
        cutter: cutter.grown(op.stock_to_leave),
        lift: op.stock_to_leave,
        floor: op.bottom,
        max_slope: op.max_slope,
        within: None,
        tolerance,
        spacing: (cutter.end_radius() / 4.0).clamp(1e-3, 1.0),
    };
    let mut linker = Linker::new(&probe, &area, op.heights, &op.cutting, stepover);
    match op.pattern {
        RoundPattern::Spiral => {
            let spiral = Spiral::over(&polygons, center, op.direction, stepover)?;
            let mut runs = spiral.map_or_else(Vec::new, |s| s.runs(&probe, &polygons));
            crate::stop::check()?;
            if op.outside_in {
                runs.reverse();
                for run in &mut runs {
                    run.reverse();
                }
            }
            for (k, run) in runs.iter().enumerate() {
                linker.cut(k, true, run);
            }
        }
        RoundPattern::Radial => {
            let far = reach(&polygons[0], center).1;
            let radii = Radii::new(op.stepover_radius.unwrap_or(far), stepover, min_spacing)?;
            // The radii turn clockwise when each has the next on the right
            // of its travel, out or in.
            let climb = op.direction == Direction::Climb;
            let sense = if climb == op.outside_in { 1.0 } else { -1.0 };
            let count = radii.count();
            for k in 0..count {
                crate::stop::check()?;
                let (sin, cos) = (sense * TAU * k as f64 / count as f64).sin_cos();
                // Along the radius and across it.
                let turned: Vec<Vec<[f64; 2]>> = polygons
                    .iter()
                    .map(|poly| {
                        poly.iter()
                            .map(|p| {
                                let d = [p[0] - center[0], p[1] - center[1]];
                                [d[0] * cos + d[1] * sin, d[1] * cos - d[0] * sin]
                            })
                            .collect()
                    })
                    .collect();
                let end = radii.inner_end(k);
                let mut pieces: Vec<(f64, f64)> = stretches(&turned, 0.0)
                    .into_iter()
                    .filter(|(_, to)| to - end > 1e-9)
                    .map(|(from, to)| (from.max(end), to))
                    .collect();
                if op.outside_in {
                    pieces.reverse();
                }
                let at = |t: f64| [center[0] + t * cos, center[1] + t * sin];
                let mut first = true;
                for (from, to) in pieces {
                    let (from, to) = if op.outside_in {
                        (to, from)
                    } else {
                        (from, to)
                    };
                    for run in runs(&probe.profile(at(from), at(to)), tolerance) {
                        linker.cut(k, first, &run);
                        first = false;
                    }
                }
            }
        }
    }
    linker.finish().ok_or_else(|| CamError::nothing(NOTHING))
}

const NOTHING: &str = "The round finishing has nothing to cut within its boundary.";

#[cfg(test)]
#[path = "round_tests.rs"]
mod round_tests;
