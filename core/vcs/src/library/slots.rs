// SPDX-License-Identifier: MIT
//! The openings of a profile's section and whether they are slots of its
//! system (mitcad#3656): `library check` reads the section from the
//! design's sketch and tells a slot frame on a groove that holds no nut
//! (narrower or shallower than the slot) from one on a slot.
//!
//! An opening is a gap between the straight pieces of the outline on one
//! of the section's sides (the sides of its bounds, as the layout of
//! `docs/libraries.md` names them: `x+`, `x-`, `y+`, `y-`). Its depth is
//! the distance from the side to the first curve straight in from its
//! middle; its neck the narrowest width square to that line within the
//! first half of the depth. It is a slot when its neck is at least
//! [`NECK_SHARE`] of the slot's opening and its depth at least
//! [`DEPTH_SHARE`] of the slot's depth. The parts library's generator
//! (`tools/libraries/make-profile-library.py`, `profile_frames`) measures
//! the same way with the same shares.

use std::collections::HashMap;
use std::f64::consts::TAU;

use serde_json::Value;

/// A slot's neck is at least this share of the system's slot opening.
pub const NECK_SHARE: f64 = 0.85;
/// A slot is at least this share of the slot's depth deep.
pub const DEPTH_SHARE: f64 = 0.75;
/// Points this close are one (mm).
const TOLERANCE: f64 = 1e-3;

type Point = [f64; 2];

enum Curve {
    Line(Point, Point),
    /// Counter-clockwise from the start angle to the end angle around the
    /// centre; a circle runs all the way round.
    Arc {
        center: Point,
        radius: f64,
        start: f64,
        end: f64,
        full: bool,
    },
    /// A spline as points along it: coarse (for the bounds) and fine (for
    /// the measuring lines).
    Polyline(Vec<Point>, Vec<Point>),
}

/// A profile's section: its curves and bounds.
pub struct Section {
    curves: Vec<Curve>,
    low: Point,
    high: Point,
}

/// An opening of the outline on a side.
#[derive(Debug, Clone, PartialEq)]
pub struct Opening {
    /// `x+`, `x-`, `y+` or `y-`.
    pub side: &'static str,
    /// Where it starts and ends along the side (mm).
    pub from: f64,
    pub to: f64,
    /// None when it runs through the section.
    pub depth: Option<f64>,
    pub neck: f64,
}

/// The size of the system's slot: its opening and depth (mm), each when
/// known.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SlotSize {
    pub opening: Option<f64>,
    pub depth: Option<f64>,
}

impl Opening {
    /// Whether it is a slot of that size; what is wrong when it is not.
    pub fn fits(&self, size: SlotSize) -> Result<(), String> {
        if let Some(opening) = size.opening
            && self.neck < NECK_SHARE * opening
        {
            return Err(format!(
                "its neck is {} mm wide, narrower than the slot's {} mm",
                round(self.neck),
                round(opening)
            ));
        }
        if let (Some(slot), Some(depth)) = (size.depth, self.depth)
            && depth < DEPTH_SHARE * slot
        {
            return Err(format!(
                "it is {} mm deep, shallower than the slot's {} mm",
                round(depth),
                round(slot)
            ));
        }
        Ok(())
    }
}

fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn arc_points(center: Point, radius: f64, start: f64, end: f64, samples: usize) -> Vec<Point> {
    let steps = ((samples as f64 * (end - start) / TAU) as usize).max(4);
    (0..=steps)
        .map(|i| {
            let a = start + (end - start) * i as f64 / steps as f64;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect()
}

/// A point of a (rational) B-spline by de Boor's algorithm; empty
/// `weights` is non-rational, empty `knots` clamped uniform.
fn spline_point(degree: usize, control: &[Point], weights: &[f64], knots: &[f64], t: f64) -> Point {
    let n = control.len();
    let weight = |j: usize| if weights.len() == n { weights[j] } else { 1.0 };
    let mut span = degree;
    while span < n - 1 && t >= knots[span + 1] {
        span += 1;
    }
    let mut d: Vec<[f64; 3]> = (span - degree..=span)
        .map(|j| {
            let w = weight(j);
            [control[j][0] * w, control[j][1] * w, w]
        })
        .collect();
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let i = span - degree + j;
            let denominator = knots[i + degree - r + 1] - knots[i];
            let alpha = if denominator == 0.0 {
                0.0
            } else {
                (t - knots[i]) / denominator
            };
            let (before, here) = (d[j - 1], d[j]);
            d[j] = std::array::from_fn(|k| (1.0 - alpha) * before[k] + alpha * here[k]);
        }
    }
    let w = if d[degree][2] == 0.0 {
        1.0
    } else {
        d[degree][2]
    };
    [d[degree][0] / w, d[degree][1] / w]
}

fn spline_points(
    degree: usize,
    control: &[Point],
    weights: &[f64],
    knots: &[f64],
    samples: usize,
) -> Vec<Point> {
    let n = control.len();
    let knots: Vec<f64> = if knots.len() == n + degree + 1 {
        knots.to_vec()
    } else {
        let inner = n.saturating_sub(degree + 1);
        let mut k = vec![0.0; degree + 1];
        k.extend((0..inner).map(|i| (i + 1) as f64 / (inner + 1) as f64));
        k.extend(vec![1.0; degree + 1]);
        k
    };
    let (lo, hi) = (knots[degree], knots[n]);
    (0..=samples)
        .map(|i| {
            spline_point(
                degree,
                control,
                weights,
                &knots,
                lo + (hi - lo) * i as f64 / samples as f64,
            )
        })
        .collect()
}

fn numbers(value: Option<&Value>) -> Vec<f64> {
    value
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

impl Section {
    /// The section a sketch of the design holds (its entities' last
    /// positions), without its construction geometry. None when the sketch
    /// has a curve the measuring does not read (an ellipse, a conic, a
    /// spline through points) or no curves.
    pub fn read(sketch: &Value) -> Option<Self> {
        let entities = sketch.get("entities")?.as_array()?;
        let mut points: HashMap<&str, Point> = HashMap::new();
        for entity in entities {
            if entity.get("type").and_then(Value::as_str) == Some("point") {
                let at = numbers(entity.get("at"));
                if at.len() == 2 {
                    points.insert(entity.get("id")?.as_str()?, [at[0], at[1]]);
                }
            }
        }
        let point = |entity: &Value, key: &str| -> Option<Point> {
            points.get(entity.get(key)?.as_str()?).copied()
        };
        let mut curves = Vec::new();
        for entity in entities {
            if entity.get("construction").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            match entity.get("type").and_then(Value::as_str)? {
                "point" => {}
                "line" => curves.push(Curve::Line(point(entity, "start")?, point(entity, "end")?)),
                "circle" => curves.push(Curve::Arc {
                    center: point(entity, "center")?,
                    radius: entity.get("radius")?.as_f64()?,
                    start: 0.0,
                    end: TAU,
                    full: true,
                }),
                "arc" => {
                    let center = point(entity, "center")?;
                    let (a, b) = (point(entity, "start")?, point(entity, "end")?);
                    let start = (a[1] - center[1]).atan2(a[0] - center[0]);
                    let mut end = (b[1] - center[1]).atan2(b[0] - center[0]);
                    while end <= start {
                        end += TAU;
                    }
                    let radius = (a[0] - center[0]).hypot(a[1] - center[1]);
                    curves.push(Curve::Arc {
                        center,
                        radius,
                        start,
                        end,
                        full: false,
                    });
                }
                "spline" => {
                    let degree = usize::try_from(entity.get("degree")?.as_u64()?).ok()?;
                    let control = entity
                        .get("control")?
                        .as_array()?
                        .iter()
                        .map(|id| points.get(id.as_str()?).copied())
                        .collect::<Option<Vec<Point>>>()?;
                    if degree == 0 || control.len() <= degree {
                        return None;
                    }
                    let weights = numbers(entity.get("weights"));
                    let knots = numbers(entity.get("knots"));
                    curves.push(Curve::Polyline(
                        spline_points(degree, &control, &weights, &knots, 48),
                        spline_points(degree, &control, &weights, &knots, 256),
                    ));
                }
                _ => return None,
            }
        }
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for curve in &curves {
            let coarse = match curve {
                Curve::Line(a, b) => vec![*a, *b],
                Curve::Arc {
                    center,
                    radius,
                    start,
                    end,
                    ..
                } => arc_points(*center, *radius, *start, *end, 48),
                Curve::Polyline(coarse, _) => coarse.clone(),
            };
            for p in coarse {
                for i in 0..2 {
                    low[i] = low[i].min(p[i]);
                    high[i] = high[i].max(p[i]);
                }
            }
        }
        if curves.is_empty() || !low[0].is_finite() {
            return None;
        }
        Some(Self { curves, low, high })
    }

    /// Where a side lies: its axis across (0 for x, 1 for y) and its
    /// coordinate on that axis.
    pub fn side(&self, side: &str) -> (usize, f64) {
        match side {
            "x+" => (0, self.high[0]),
            "x-" => (0, self.low[0]),
            "y+" => (1, self.high[1]),
            _ => (1, self.low[1]),
        }
    }

    /// The distances along a line from `origin` in `direction` (a unit
    /// vector) at which it crosses the curves, nearest first.
    fn hits(&self, origin: Point, direction: Point) -> Vec<f64> {
        let mut out = Vec::new();
        let segment = |a: Point, b: Point, out: &mut Vec<f64>| {
            let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
            let denominator = direction[0] * ey - direction[1] * ex;
            if denominator.abs() < 1e-12 {
                return;
            }
            let (wx, wy) = (a[0] - origin[0], a[1] - origin[1]);
            let t = (wx * ey - wy * ex) / denominator;
            let u = (wx * direction[1] - wy * direction[0]) / denominator;
            if t > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&u) {
                out.push(t);
            }
        };
        for curve in &self.curves {
            match curve {
                Curve::Line(a, b) => segment(*a, *b, &mut out),
                Curve::Arc {
                    center,
                    radius,
                    start,
                    end,
                    full,
                } => {
                    let (fx, fy) = (origin[0] - center[0], origin[1] - center[1]);
                    let b = fx * direction[0] + fy * direction[1];
                    let discriminant = b * b - (fx * fx + fy * fy - radius * radius);
                    if discriminant < 0.0 {
                        continue;
                    }
                    let root = discriminant.sqrt();
                    for t in [-b - root, -b + root] {
                        if t <= 0.0 {
                            continue;
                        }
                        let p = [origin[0] + t * direction[0], origin[1] + t * direction[1]];
                        let mut a = (p[1] - center[1]).atan2(p[0] - center[0]);
                        while a < start - 1e-9 {
                            a += TAU;
                        }
                        if *full || a <= end + 1e-9 {
                            out.push(t);
                        }
                    }
                }
                Curve::Polyline(_, fine) => {
                    for pair in fine.windows(2) {
                        segment(pair[0], pair[1], &mut out);
                    }
                }
            }
        }
        out.sort_by(f64::total_cmp);
        out
    }

    /// The openings of the outline on the four sides: gaps between the
    /// straight pieces lying on a side, each measured from its middle.
    pub fn openings(&self) -> Vec<Opening> {
        let mut out = Vec::new();
        for side in ["x+", "x-", "y+", "y-"] {
            let (across, at) = self.side(side);
            let along = 1 - across;
            let mut pieces: Vec<(f64, f64)> = self
                .curves
                .iter()
                .filter_map(|c| match c {
                    Curve::Line(a, b)
                        if (a[across] - at).abs() < TOLERANCE
                            && (b[across] - at).abs() < TOLERANCE =>
                    {
                        Some((a[along].min(b[along]), a[along].max(b[along])))
                    }
                    _ => None,
                })
                .collect();
            pieces.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let mut merged: Vec<(f64, f64)> = Vec::new();
            for (lo, hi) in pieces {
                match merged.last_mut() {
                    Some(last) if lo <= last.1 + TOLERANCE => last.1 = last.1.max(hi),
                    _ => merged.push((lo, hi)),
                }
            }
            let reach = self.high[across] - self.low[across];
            let outward = if side.ends_with('+') { 1.0 } else { -1.0 };
            for pair in merged.windows(2) {
                let (from, to) = (pair[0].1, pair[1].0);
                if to - from <= TOLERANCE {
                    continue;
                }
                let middle = (from + to) / 2.0;
                let (depth, neck) = self.measure(across, at, middle, outward, reach);
                out.push(Opening {
                    side,
                    from,
                    to,
                    depth,
                    neck,
                });
            }
        }
        out
    }

    /// The depth and neck of the opening on the side across `across` at
    /// `at`, from its middle.
    fn measure(
        &self,
        across: usize,
        at: f64,
        middle: f64,
        outward: f64,
        reach: f64,
    ) -> (Option<f64>, f64) {
        let along = 1 - across;
        let mut start = [0.0; 2];
        start[across] = at;
        start[along] = middle;
        let mut inward = [0.0; 2];
        inward[across] = -outward;
        let mut lateral = [0.0; 2];
        lateral[along] = 1.0;
        let back = [-lateral[0], -lateral[1]];
        let depth = self
            .hits(start, inward)
            .into_iter()
            .find(|t| *t > TOLERANCE);
        let mut neck: f64 = 0.0;
        let steps = 16;
        for i in 1..=steps {
            let t = depth.unwrap_or(reach) * 0.5 * i as f64 / steps as f64;
            let p = [start[0] + t * inward[0], start[1] + t * inward[1]];
            let up = self.hits(p, lateral).into_iter().find(|h| *h > 1e-9);
            let down = self.hits(p, back).into_iter().find(|h| *h > 1e-9);
            if let (Some(up), Some(down)) = (up, down) {
                let width = up + down;
                neck = if neck == 0.0 { width } else { neck.min(width) };
            }
        }
        (depth, neck)
    }
}
