// SPDX-License-Identifier: MIT
//! The dimensions the commands make (mitcad#4745), in the current
//! dimension style, their texts at their own places, measured, without a
//! block (drawn by the layout).
//!
//! - A linear dimension measures along the direction its placing point
//!   chooses when none is given, as the sheets' dimensions do: placed
//!   above or below its points horizontal, beside them vertical.
//! - A baseline dimension starts at its base's first point, its line a
//!   DIMDLI step (times its scale) further out; a continued one starts at
//!   its base's second point on the same line.

use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_geom2d::geometry::P2;

use super::value::{measure, measure_arc};
use crate::entity::{DimKind, Dimension};
use crate::handle::Handle;
use crate::kinds::ArcDimension;

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn mid(a: P2, b: P2) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn unit(v: P2) -> Option<P2> {
    let l = v[0].hypot(v[1]);
    (l > 0.0 && l.is_finite()).then(|| [v[0] / l, v[1] / l])
}

/// A dimension of a kind in a style with every point at the origin.
pub fn blank(kind: DimKind, style: Handle) -> Dimension {
    Dimension {
        kind,
        definition: [0.0, 0.0],
        text_at: [0.0, 0.0],
        p13: None,
        p14: None,
        p15: None,
        p16: None,
        rotation: 0.0,
        oblique: 0.0,
        text_rotation: 0.0,
        text: String::new(),
        style,
        block: None,
        measurement: None,
        leader_length: 0.0,
        ordinate_x: false,
        text_moved: false,
        extra: Vec::new(),
        links: Vec::new(),
    }
}

/// The direction (radians) a linear dimension of `a` and `b` placed at
/// `at` measures along: horizontal placed above or below them (between
/// them along x), vertical beside them, else along their larger spread.
pub fn placed_rotation(a: P2, b: P2, at: P2) -> f64 {
    let between = |k: usize| at[k] > a[k].min(b[k]) && at[k] < a[k].max(b[k]);
    match (between(0), between(1)) {
        (true, false) => 0.0,
        (false, true) => FRAC_PI_2,
        _ => {
            if (b[0] - a[0]).abs() >= (b[1] - a[1]).abs() {
                0.0
            } else {
                FRAC_PI_2
            }
        }
    }
}

/// Where a linear dimension's line crosses its extension lines and the
/// middle of that: its text's own place.
fn line_middle(a: P2, b: P2, line_at: P2, angle: f64) -> P2 {
    let d = [angle.cos(), angle.sin()];
    let n = [-d[1], d[0]];
    let foot = |p: P2| add(p, scale(n, dot(sub(line_at, p), n)));
    mid(foot(a), foot(b))
}

/// A linear dimension of `a` and `b`, its line through `line_at`,
/// measuring along `rotation` (radians) or, None, aligned with them.
pub fn linear(a: P2, b: P2, line_at: P2, rotation: Option<f64>, style: Handle) -> Dimension {
    let kind = if rotation.is_some() {
        DimKind::Linear
    } else {
        DimKind::Aligned
    };
    let angle = rotation.unwrap_or_else(|| {
        let v = sub(b, a);
        v[1].atan2(v[0])
    });
    let mut d = blank(kind, style);
    d.p13 = Some(a);
    d.p14 = Some(b);
    d.rotation = rotation.unwrap_or(0.0);
    // Its line's point at the second extension line, as files have it.
    let dir = [angle.cos(), angle.sin()];
    let n = [-dir[1], dir[0]];
    d.definition = add(b, scale(n, dot(sub(line_at, b), n)));
    d.text_at = line_middle(a, b, line_at, angle);
    d.measurement = measure(&d);
    d
}

/// An angle between two lines (each by two points), its arc through
/// `arc_at`.
pub fn angular(first: [P2; 2], second: [P2; 2], arc_at: P2, style: Handle) -> Dimension {
    let mut d = blank(DimKind::Angular, style);
    d.p13 = Some(first[0]);
    d.p14 = Some(first[1]);
    d.p15 = Some(second[0]);
    d.definition = second[1];
    d.p16 = Some(arc_at);
    d.text_at = arc_at;
    d.measurement = measure(&d);
    d
}

/// An angle at `vertex` from the ray to `a` to the ray to `b`, its arc
/// through `arc_at`.
pub fn angular_3(vertex: P2, a: P2, b: P2, arc_at: P2, style: Handle) -> Dimension {
    let mut d = blank(DimKind::Angular3Point, style);
    d.p15 = Some(vertex);
    d.p13 = Some(a);
    d.p14 = Some(b);
    d.definition = arc_at;
    d.text_at = arc_at;
    d.measurement = measure(&d);
    d
}

/// A radius (`diameter` false) or a diameter of a circle, its text at
/// `text_at`: its point on the curve towards the text.
pub fn round(center: P2, radius: f64, text_at: P2, diameter: bool, style: Handle) -> Dimension {
    let toward = unit(sub(text_at, center)).unwrap_or([1.0, 0.0]);
    let near = add(center, scale(toward, radius));
    let mut d = if diameter {
        let mut d = blank(DimKind::Diameter, style);
        d.p15 = Some(near);
        d.definition = sub(center, scale(toward, radius));
        d
    } else {
        let mut d = blank(DimKind::Radius, style);
        d.definition = center;
        d.p15 = Some(near);
        d
    };
    d.text_at = text_at;
    d.text_moved = true;
    d.measurement = measure(&d);
    d
}

/// An ordinate of `feature` from `origin` along x (`x`: its leader
/// vertical) or y, its leader to `leader_end`.
pub fn ordinate(origin: P2, feature: P2, leader_end: P2, x: bool, style: Handle) -> Dimension {
    let mut d = blank(DimKind::Ordinate, style);
    d.definition = origin;
    d.p13 = Some(feature);
    // The leader runs straight: its end level with the feature across.
    d.p14 = Some(if x {
        [feature[0], leader_end[1]]
    } else {
        [leader_end[0], feature[1]]
    });
    d.ordinate_x = x;
    d.text_at = d.p14.unwrap_or(leader_end);
    d.measurement = measure(&d);
    d
}

/// Whether an ordinate's leader to `leader_end` from `feature` is
/// vertical (it measures x): it runs further up or down than across.
pub fn ordinate_is_x(feature: P2, leader_end: P2) -> bool {
    (leader_end[1] - feature[1]).abs() >= (leader_end[0] - feature[0]).abs()
}

/// An arc length dimension of an arc (its center, radius and angles
/// counter-clockwise), its dimension arc through `arc_at`.
pub fn arc_length(
    center: P2,
    radius: f64,
    start: f64,
    end: f64,
    arc_at: P2,
    style: Handle,
) -> ArcDimension {
    let at = |t: f64| [center[0] + radius * t.cos(), center[1] + radius * t.sin()];
    let mut d = blank(DimKind::Linear, style);
    d.p13 = Some(at(start));
    d.p14 = Some(at(end));
    d.p15 = Some(center);
    d.definition = arc_at;
    d.text_at = arc_at;
    let mut a = ArcDimension {
        dimension: d,
        start_angle: start.rem_euclid(TAU),
        end_angle: end.rem_euclid(TAU),
        partial: false,
        has_leader: false,
        p17: None,
    };
    a.dimension.measurement = measure_arc(&a);
    a
}

/// The dimension a baseline or a continued dimension makes from `base`
/// to `to`: of a linear or aligned base, its line moved out by `step` for
/// a baseline one; of an ordinate, the same origin and leader level.
/// None for another kind.
pub fn next_from(base: &Dimension, to: P2, baseline: bool, step: f64) -> Option<Dimension> {
    match base.kind {
        DimKind::Linear | DimKind::Aligned => {
            let (a, b) = (base.p13?, base.p14?);
            let angle = if base.kind == DimKind::Linear {
                base.rotation
            } else {
                let v = sub(b, a);
                v[1].atan2(v[0])
            };
            let dir = [angle.cos(), angle.sin()];
            let n = [-dir[1], dir[0]];
            // Its base's direction, an aligned base's too.
            let rotation = Some(angle);
            if baseline {
                let side = if dot(sub(base.definition, a), n) >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let line_at = add(base.definition, scale(n, side * step));
                Some(linear(a, to, line_at, rotation, base.style))
            } else {
                Some(linear(b, to, base.definition, rotation, base.style))
            }
        }
        DimKind::Ordinate => {
            let end = base.p14?;
            let leader_end = if base.ordinate_x {
                [to[0], end[1]]
            } else {
                [end[0], to[1]]
            };
            Some(ordinate(
                base.definition,
                to,
                leader_end,
                base.ordinate_x,
                base.style,
            ))
        }
        _ => None,
    }
}
