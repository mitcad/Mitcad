// SPDX-License-Identifier: MIT
//! A small entity for the store's and the queries' tests (mitcad#4732):
//! a line, an arc or a circle on `mitcad-geom2d`'s curves, or a
//! construction line without end, and random drawings of them.

use std::f64::consts::TAU;

use mitcad_geom2d::geometry::{Curve2, P2};

use crate::handle::Handle;
use crate::query::Spatial;
use crate::rect::{
    Extent, Rect, curve_inside_rect, curve_touches_rect, distance_to_line, line_touches_rect,
};
use crate::store::StoreItem;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Geometry {
    Curve(Curve2),
    /// A construction line through `base` along `direction`.
    XLine {
        base: P2,
        direction: P2,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shape {
    pub handle: Handle,
    pub geometry: Geometry,
    /// A property an edit may change without moving the shape.
    pub layer: u32,
}

impl StoreItem for Shape {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn extent(&self) -> Extent {
        match &self.geometry {
            Geometry::Curve(c) => Extent::of_curves([c]),
            Geometry::XLine { .. } => Extent::Unbounded,
        }
    }
}

impl Spatial for Shape {
    fn distance(&self, p: P2) -> f64 {
        match &self.geometry {
            Geometry::Curve(c) => c.closest(p).1,
            Geometry::XLine { base, direction } => distance_to_line(p, *base, *direction, false),
        }
    }

    fn touches(&self, r: &Rect) -> bool {
        match &self.geometry {
            Geometry::Curve(c) => curve_touches_rect(c, r),
            Geometry::XLine { base, direction } => line_touches_rect(*base, *direction, false, r),
        }
    }

    fn inside(&self, r: &Rect) -> bool {
        match &self.geometry {
            Geometry::Curve(c) => curve_inside_rect(c, r),
            Geometry::XLine { .. } => false,
        }
    }
}

pub(crate) fn line(h: u64, a: P2, b: P2) -> Shape {
    Shape {
        handle: Handle(h),
        geometry: Geometry::Curve(Curve2::Line { a, b }),
        layer: 0,
    }
}

pub(crate) fn circle(h: u64, center: P2, radius: f64) -> Shape {
    Shape {
        handle: Handle(h),
        geometry: Geometry::Curve(Curve2::Circle {
            center,
            radius,
            start: 0.0,
        }),
        layer: 0,
    }
}

pub(crate) fn arc(h: u64, center: P2, radius: f64, start: f64, end: f64) -> Shape {
    Shape {
        handle: Handle(h),
        geometry: Geometry::Curve(Curve2::Arc {
            center,
            radius,
            start,
            end,
        }),
        layer: 0,
    }
}

pub(crate) fn xline(h: u64, base: P2, direction: P2) -> Shape {
    Shape {
        handle: Handle(h),
        geometry: Geometry::XLine { base, direction },
        layer: 0,
    }
}

/// A small fast generator of numbers in [0, 1) (xorshift64*), the same
/// sequence for a seed on every platform.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub(crate) fn f(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    pub(crate) fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.f()
    }

    pub(crate) fn point(&mut self, size: f64) -> P2 {
        [self.range(0.0, size), self.range(0.0, size)]
    }
}

/// A random shape of handle `h` in a square of side `size`: mostly short
/// lines, some arcs and circles, now and then a long line or a
/// construction line (when `xlines`).
pub(crate) fn random_shape(rng: &mut Rng, h: u64, size: f64, xlines: bool) -> Shape {
    let kind = rng.f();
    let p = rng.point(size);
    let short = size / 200.0;
    if kind < 0.6 {
        let q = [
            p[0] + rng.range(-short, short),
            p[1] + rng.range(-short, short),
        ];
        line(h, p, q)
    } else if kind < 0.75 {
        circle(h, p, rng.range(short / 20.0, short))
    } else if kind < 0.9 {
        let start = rng.range(0.0, TAU);
        arc(
            h,
            p,
            rng.range(short / 20.0, short),
            start,
            start + rng.range(0.1, TAU - 0.1),
        )
    } else if kind < 0.995 || !xlines {
        line(h, p, rng.point(size))
    } else {
        let angle = rng.range(0.0, TAU);
        xline(h, p, [angle.cos(), angle.sin()])
    }
}

/// `n` random shapes of handles 1 to `n`.
pub(crate) fn random_shapes(seed: u64, n: usize, size: f64, xlines: bool) -> Vec<Shape> {
    let mut rng = Rng::new(seed);
    (1..=n as u64)
        .map(|h| random_shape(&mut rng, h, size, xlines))
        .collect()
}
