// SPDX-License-Identifier: MIT
//! A hatch's gradient as plotted (mitcad#5034): laid out on the sheet as
//! the Model tab paints it (the app's `DraftingTiles`, mitcad#4746), for
//! the PDF writer's mesh shading ([`super::pdf`]) and the SVG writer's
//! gradients ([`super::svg`]).
//!
//! The colors run over the box of the gradient's area along its
//! direction: across the box's extent in that direction, moved from the
//! box's middle towards its side by its shift. The kinds after the DXF
//! names: `linear` from the first color to the last; `cylinder` the last
//! in the middle, the first at both sides; `curved` linear but bent
//! towards the last (the last from three tenths on); `spherical` the last
//! at the middle, the first at the box's half extent around it;
//! `hemispherical` so from the side the direction starts at, out to the
//! whole extent; an `inv…` kind each with its colors swapped. Beyond its
//! ends a gradient keeps its end colors. A plot style table has already
//! given its colors their plotted ones (the renderer's plot).

use std::f64::consts::TAU;

use mitcad_model::drafting::render::GradientFill;

use super::P2;
use super::plot::{PlotLayer, color_rgb};
use super::shade::{self, Gradient};

/// The pieces of a circle a radial gradient's mesh is made of: its
/// colors, linear in the distance from the center, are off by less than a
/// two-thousandth of their range between them.
const CIRCLE_PIECES: usize = 96;

/// The least half extent of a gradient, millimeters on the sheet: an
/// area without extent along the gradient's direction still has one.
const LEAST_HALF: f64 = 1e-6;

/// Where a gradient's colors are laid out on the sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// Offsets along the way from `from` (0) to `to` (1), the same along
    /// each line square to it.
    Linear { from: P2, to: P2 },
    /// Offsets by the distance from `center`, 1 at `radius`.
    Radial { center: P2, radius: f64 },
}

/// A hatch's gradient on the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Paint {
    pub shape: Shape,
    /// Offsets from 0 to 1, rising, each with its color (red, green and
    /// blue from 0 to 1); between them the colors are mixed linearly.
    pub stops: Vec<(f64, [f64; 3])>,
    /// The box of its area on the sheet: min and max.
    pub bounds: [P2; 2],
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// `p` moved by `d` times `k`.
fn moved(p: P2, d: P2, k: f64) -> P2 {
    [p[0] + d[0] * k, p[1] + d[1] * k]
}

/// The least and the greatest of `f` at the points.
fn range(points: &[P2], f: impl Fn(P2) -> f64) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
            let v = f(*p);
            (low.min(v), high.max(v))
        })
}

fn mix(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

impl Paint {
    /// A pen group's gradient placed on the sheet by its space's `layer`;
    /// a color left out is the pen's, `pen`. None when it has no point.
    pub fn of(fill: &GradientFill, layer: &PlotLayer, pen: [f64; 3]) -> Option<Paint> {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for ring in &fill.rings {
            for [x, y] in ring.as_chunks::<2>().0 {
                let p = layer.place(*x, *y);
                min = [min[0].min(p[0]), min[1].min(p[1])];
                max = [max[0].max(p[0]), max[1].max(p[1])];
            }
        }
        if !min.iter().chain(&max).all(|v| v.is_finite()) {
            return None;
        }
        let color = |c: Option<&Option<String>>| {
            c.and_then(|c| c.as_deref())
                .map_or(pen, |c| color_rgb(Some(c)))
        };
        let mut first = color(fill.colors.first());
        let mut last = if fill.colors.len() < 2 {
            first
        } else {
            color(fill.colors.last())
        };
        let lower = fill.kind.to_ascii_lowercase();
        let kind = match lower.strip_prefix("inv") {
            Some(rest) => {
                std::mem::swap(&mut first, &mut last);
                rest
            }
            None => lower.as_str(),
        };
        // Its direction (a space's map onto the sheet is a uniform scale
        // and a turn), and half the box's extent along it.
        let along = [fill.angle.cos(), fill.angle.sin()];
        let along = if along.iter().all(|v| v.is_finite()) {
            layer.turn.apply(along)
        } else {
            [1.0, 0.0]
        };
        let (width, height) = (max[0] - min[0], max[1] - min[1]);
        let extent = 0.5 * (along[0].abs() * width + along[1].abs() * height);
        let half = extent.max(LEAST_HALF);
        let shift = if fill.shift.is_finite() {
            fill.shift.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
        let middle = moved(center, along, shift * half);
        let (shape, stops) = match kind {
            "spherical" => (
                Shape::Radial {
                    center: middle,
                    radius: half,
                },
                vec![(0.0, last), (1.0, first)],
            ),
            "hemispherical" => (
                Shape::Radial {
                    center: moved(middle, along, -half),
                    radius: 2.0 * half,
                },
                vec![(0.0, last), (1.0, first)],
            ),
            _ => {
                let stops = match kind {
                    "cylinder" => vec![(0.0, first), (0.5, last), (1.0, first)],
                    "curved" => vec![(0.0, first), (0.3, last), (1.0, last)],
                    _ => vec![(0.0, first), (1.0, last)],
                };
                let shape = Shape::Linear {
                    from: moved(middle, along, -half),
                    to: moved(middle, along, half),
                };
                (shape, stops)
            }
        };
        Some(Paint {
            shape,
            stops,
            bounds: [min, max],
        })
    }

    /// Its one color when its stops are all the same in 8-bit sRGB (a
    /// monochrome plot's black): a solid fill.
    pub fn solid(&self) -> Option<[f64; 3]> {
        let (_, first) = *self.stops.first()?;
        self.stops
            .iter()
            .all(|(_, c)| shade::bytes(*c) == shade::bytes(first))
            .then_some(first)
    }

    /// Where a point of the sheet lies among its stops: 0 to 1.
    pub fn offset(&self, p: P2) -> f64 {
        let t = match self.shape {
            Shape::Linear { from, to } => {
                let d = sub(to, from);
                let length = dot(d, d);
                if length <= 0.0 {
                    0.0
                } else {
                    dot(sub(p, from), d) / length
                }
            }
            Shape::Radial { center, radius } => {
                let d = sub(p, center);
                d[0].hypot(d[1]) / radius
            }
        };
        if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Its color at an offset (0 to 1).
    pub fn color_at(&self, t: f64) -> [f64; 3] {
        let Some(&(start, first)) = self.stops.first() else {
            return [0.0; 3];
        };
        if t <= start {
            return first;
        }
        for pair in self.stops.windows(2) {
            let ((a, ca), (b, cb)) = (pair[0], pair[1]);
            if t <= b {
                let span = b - a;
                return if span > 0.0 {
                    mix(ca, cb, (t - a) / span)
                } else {
                    cb
                };
            }
        }
        self.stops.last().map_or(first, |s| s.1)
    }

    /// Its color at a point of the sheet.
    pub fn at(&self, p: P2) -> [f64; 3] {
        self.color_at(self.offset(p))
    }

    /// Convex polygons covering the box of its area, each with a linear
    /// gradient of two colors that gives its corners their colors: the
    /// PDF writer's mesh shading of it, to be clipped to its area. A
    /// linear kind's bands between its stops are exact; a radial one's
    /// pieces of rings follow its circles within `CIRCLE_PIECES`.
    pub fn mesh(&self) -> Vec<(Vec<P2>, Gradient)> {
        let [min, max] = self.bounds;
        // A little beyond the box, so that its edges are painted whole.
        let margin = 0.01 * (max[0] - min[0]).max(max[1] - min[1]) + 0.01;
        let corners = [
            [min[0] - margin, min[1] - margin],
            [max[0] + margin, min[1] - margin],
            [max[0] + margin, max[1] + margin],
            [min[0] - margin, max[1] + margin],
        ];
        let mut out = Vec::new();
        match self.shape {
            Shape::Linear { from, to } => {
                let d = sub(to, from);
                let length = d[0].hypot(d[1]);
                if !(length.is_finite() && length > 0.0) {
                    return out;
                }
                let u = [d[0] / length, d[1] / length];
                let v = [-u[1], u[0]];
                let (t0, t1) = range(&corners, |p| dot(sub(p, from), u) / length);
                let (q0, q1) = range(&corners, |p| dot(sub(p, from), v));
                // Bands between the stops, and the end colors' beyond.
                let mut cuts = vec![t0];
                for (t, _) in &self.stops {
                    if *t > t0 && *t < t1 {
                        cuts.push(*t);
                    }
                }
                cuts.push(t1);
                let at = |t: f64, q: f64| moved(moved(from, u, t * length), v, q);
                for pair in cuts.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    if b <= a {
                        continue;
                    }
                    let band = vec![at(a, q0), at(b, q0), at(b, q1), at(a, q1)];
                    let paint = Gradient {
                        from: at(a, 0.0),
                        to: at(b, 0.0),
                        colors: [self.color_at(a), self.color_at(b)],
                    };
                    out.push((band, paint));
                }
            }
            Shape::Radial { center, radius } => {
                if !(radius.is_finite() && radius > 0.0) {
                    return out;
                }
                let step = TAU / CIRCLE_PIECES as f64;
                // A piece's chord lies within its arc: the last ring
                // reaches beyond the box's farthest corner by that.
                let inner = (step / 2.0).cos();
                let (_, farthest) = range(&corners, |p| {
                    let d = sub(p, center);
                    d[0].hypot(d[1]) / inner
                });
                let on = |a: f64, r: f64| moved(center, [a.cos(), a.sin()], r);
                let mut radii = vec![0.0, radius];
                if farthest > radius {
                    radii.push(farthest);
                }
                for pair in radii.windows(2) {
                    let (r0, r1) = (pair[0], pair[1]);
                    let colors = [self.color_at(r0 / radius), self.color_at(r1 / radius)];
                    for i in 0..CIRCLE_PIECES {
                        let a0 = step * i as f64;
                        let a1 = a0 + step;
                        let piece = if r0 > 0.0 {
                            vec![on(a0, r0), on(a1, r0), on(a1, r1), on(a0, r1)]
                        } else {
                            vec![center, on(a0, r1), on(a1, r1)]
                        };
                        // Along the piece's middle: its corners at r0 and
                        // at r1 lie on the lines square to it there.
                        let middle = a0 + step / 2.0;
                        let paint = Gradient {
                            from: on(middle, r0 * inner),
                            to: on(middle, r1 * inner),
                            colors,
                        };
                        out.push((piece, paint));
                    }
                }
            }
        }
        out
    }
}
