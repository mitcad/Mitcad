// SPDX-License-Identifier: MIT
//! Axis-aligned rectangles (windows, bounds), an entity's extent, and the
//! tests of curves, segments, lines and polygons against a rectangle that
//! the window and crossing queries use.

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::{Curve2, P2, dist, dot, polygon_contains, sub};
use mitcad_geom2d::intersect::intersections;

/// How close a curve must come to a rectangle's side to touch it, mm.
const TOUCH_TOLERANCE: f64 = 1e-9;

/// An axis-aligned rectangle, its sides included: `min` is the lower left
/// corner, `max` the upper right one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub min: P2,
    pub max: P2,
}

impl Rect {
    /// The rectangle with the corners `a` and `b`, in any order.
    pub fn new(a: P2, b: P2) -> Rect {
        Rect {
            min: [a[0].min(b[0]), a[1].min(b[1])],
            max: [a[0].max(b[0]), a[1].max(b[1])],
        }
    }

    /// The square of half side `radius` around `p`.
    pub fn around(p: P2, radius: f64) -> Rect {
        Rect {
            min: [p[0] - radius, p[1] - radius],
            max: [p[0] + radius, p[1] + radius],
        }
    }

    /// The smallest rectangle holding the points; None without points.
    pub fn of_points(points: impl IntoIterator<Item = P2>) -> Option<Rect> {
        let mut out: Option<Rect> = None;
        for p in points {
            match out.as_mut() {
                Some(r) => r.include(p),
                None => out = Some(Rect { min: p, max: p }),
            }
        }
        out
    }

    pub fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }

    pub fn height(&self) -> f64 {
        self.max[1] - self.min[1]
    }

    /// The longer side: what a level-of-detail cut compares.
    pub fn size(&self) -> f64 {
        self.width().max(self.height())
    }

    pub fn center(&self) -> P2 {
        [
            (self.min[0] + self.max[0]) / 2.0,
            (self.min[1] + self.max[1]) / 2.0,
        ]
    }

    /// Whether every coordinate is a finite number.
    pub fn is_finite(&self) -> bool {
        self.min
            .iter()
            .chain(self.max.iter())
            .all(|v| v.is_finite())
    }

    /// Whether `p` lies in the rectangle or on its sides.
    pub fn contains(&self, p: P2) -> bool {
        p[0] >= self.min[0] && p[0] <= self.max[0] && p[1] >= self.min[1] && p[1] <= self.max[1]
    }

    /// Whether `other` lies wholly in this rectangle (sides included).
    pub fn contains_rect(&self, other: &Rect) -> bool {
        other.min[0] >= self.min[0]
            && other.max[0] <= self.max[0]
            && other.min[1] >= self.min[1]
            && other.max[1] <= self.max[1]
    }

    /// Whether the rectangles share a point (touching sides count).
    pub fn intersects(&self, other: &Rect) -> bool {
        self.min[0] <= other.max[0]
            && other.min[0] <= self.max[0]
            && self.min[1] <= other.max[1]
            && other.min[1] <= self.max[1]
    }

    /// The smallest rectangle holding both.
    pub fn union(&self, other: &Rect) -> Rect {
        Rect {
            min: [self.min[0].min(other.min[0]), self.min[1].min(other.min[1])],
            max: [self.max[0].max(other.max[0]), self.max[1].max(other.max[1])],
        }
    }

    /// The rectangle both cover (a side or a corner when they only touch);
    /// None when they share no point.
    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        self.intersects(other).then(|| Rect {
            min: [self.min[0].max(other.min[0]), self.min[1].max(other.min[1])],
            max: [self.max[0].min(other.max[0]), self.max[1].min(other.max[1])],
        })
    }

    /// Grows the rectangle to hold `p`.
    pub fn include(&mut self, p: P2) {
        for (k, v) in p.iter().enumerate() {
            self.min[k] = self.min[k].min(*v);
            self.max[k] = self.max[k].max(*v);
        }
    }

    /// The rectangle grown by `d` on every side.
    pub fn inflate(&self, d: f64) -> Rect {
        Rect {
            min: [self.min[0] - d, self.min[1] - d],
            max: [self.max[0] + d, self.max[1] + d],
        }
    }

    /// The corners counter-clockwise from `min`.
    pub fn corners(&self) -> [P2; 4] {
        [
            self.min,
            [self.max[0], self.min[1]],
            self.max,
            [self.min[0], self.max[1]],
        ]
    }

    /// The sides as lines, counter-clockwise from `min`.
    pub fn edges(&self) -> [Curve2; 4] {
        let c = self.corners();
        [
            Curve2::Line { a: c[0], b: c[1] },
            Curve2::Line { a: c[1], b: c[2] },
            Curve2::Line { a: c[2], b: c[3] },
            Curve2::Line { a: c[3], b: c[0] },
        ]
    }
}

/// Where an entity lies, for the spatial index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Extent {
    /// Within this rectangle (it holds the whole entity).
    Rect(Rect),
    /// Without end (construction lines and rays): tested exactly by every
    /// query.
    Unbounded,
    /// Nowhere (an empty text): found by no query.
    Empty,
}

impl Extent {
    /// The rectangle of a bounded extent. A rectangle with a coordinate
    /// that is not finite is unbounded, so that it is tested exactly and
    /// never reaches the index.
    pub fn of(rect: Option<Rect>) -> Extent {
        match rect {
            Some(r) if r.is_finite() => Extent::Rect(r),
            Some(_) => Extent::Unbounded,
            None => Extent::Empty,
        }
    }

    /// The rectangle holding every curve (a spline by its control
    /// polygon).
    pub fn of_curves<'a>(curves: impl IntoIterator<Item = &'a Curve2>) -> Extent {
        let mut out: Option<Rect> = None;
        for c in curves {
            let (lo, hi) = c.bounds();
            let r = Rect { min: lo, max: hi };
            out = Some(match out {
                Some(o) => o.union(&r),
                None => r,
            });
        }
        Extent::of(out)
    }

    pub fn rect(self) -> Option<Rect> {
        match self {
            Extent::Rect(r) => Some(r),
            _ => None,
        }
    }

    /// The smallest extent holding both.
    pub fn union(self, other: Extent) -> Extent {
        match (self, other) {
            (Extent::Unbounded, _) | (_, Extent::Unbounded) => Extent::Unbounded,
            (Extent::Empty, e) | (e, Extent::Empty) => e,
            (Extent::Rect(a), Extent::Rect(b)) => Extent::Rect(a.union(&b)),
        }
    }
}

/// Whether the line through `a` with direction `d`, between the
/// parameters `t0` and `t1` (infinite ones allowed), touches the
/// rectangle (Liang-Barsky clipping).
fn clipped(a: P2, d: P2, mut t0: f64, mut t1: f64, r: &Rect) -> bool {
    let sides = [
        (-d[0], a[0] - r.min[0]),
        (d[0], r.max[0] - a[0]),
        (-d[1], a[1] - r.min[1]),
        (d[1], r.max[1] - a[1]),
    ];
    for (p, q) in sides {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            if t > t1 {
                return false;
            }
            if t > t0 {
                t0 = t;
            }
        } else {
            if t < t0 {
                return false;
            }
            if t < t1 {
                t1 = t;
            }
        }
    }
    t0 <= t1
}

/// Whether the segment from `a` to `b` touches the rectangle.
pub fn segment_touches_rect(a: P2, b: P2, r: &Rect) -> bool {
    clipped(a, sub(b, a), 0.0, 1.0, r)
}

/// Whether the line through `base` along `direction` touches the
/// rectangle: both ways (a construction line) or from `base` on only (a
/// ray).
pub fn line_touches_rect(base: P2, direction: P2, ray: bool, r: &Rect) -> bool {
    if direction == [0.0, 0.0] {
        return r.contains(base);
    }
    let t0 = if ray { 0.0 } else { f64::NEG_INFINITY };
    clipped(base, direction, t0, f64::INFINITY, r)
}

/// The distance of `p` from the segment from `a` to `b`.
pub fn distance_to_segment(p: P2, a: P2, b: P2) -> f64 {
    let d = sub(b, a);
    let len2 = dot(d, d);
    let t = if len2 > 0.0 {
        (dot(sub(p, a), d) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist(p, [a[0] + d[0] * t, a[1] + d[1] * t])
}

/// The distance of `p` from the line through `base` along `direction`
/// (both ways, or from `base` on for a ray).
pub fn distance_to_line(p: P2, base: P2, direction: P2, ray: bool) -> f64 {
    let len2 = dot(direction, direction);
    if len2 <= 0.0 {
        return dist(p, base);
    }
    let mut t = dot(sub(p, base), direction) / len2;
    if ray {
        t = t.max(0.0);
    }
    dist(p, [base[0] + direction[0] * t, base[1] + direction[1] * t])
}

/// Whether the curve touches the rectangle: a point of it inside, or a
/// crossing of a side.
pub fn curve_touches_rect(c: &Curve2, r: &Rect) -> bool {
    if let Curve2::Line { a, b } = c {
        return segment_touches_rect(*a, *b, r);
    }
    let (lo, hi) = c.bounds();
    let bounds = Rect { min: lo, max: hi };
    if !bounds.intersects(r) {
        return false;
    }
    let (t0, _) = c.domain();
    if r.contains(c.point(t0)) {
        return true;
    }
    r.edges()
        .iter()
        .any(|side| !intersections(c, side, TOUCH_TOLERANCE).is_empty())
}

/// Whether the curve lies wholly in the rectangle, by its bounds (a
/// spline by its control polygon, so a spline whose polygon leaves the
/// rectangle is not inside).
pub fn curve_inside_rect(c: &Curve2, r: &Rect) -> bool {
    let (lo, hi) = c.bounds();
    r.contains_rect(&Rect { min: lo, max: hi })
}

/// Whether a closed polygon's area or outline touches the rectangle: a
/// side crossing it or lying in it, or the rectangle lying in the
/// polygon.
pub fn polygon_touches_rect(polygon: &[P2], r: &Rect) -> bool {
    let n = polygon.len();
    if n == 0 {
        return false;
    }
    if n == 1 {
        return r.contains(polygon[0]);
    }
    let crossed = (0..n).any(|i| segment_touches_rect(polygon[i], polygon[(i + 1) % n], r));
    crossed || polygon_contains(polygon, r.center())
}

/// The distance of `p` from a closed polygon's area: zero inside, else
/// from its outline.
pub fn distance_to_polygon_area(polygon: &[P2], p: P2) -> f64 {
    if polygon.len() >= 3 && polygon_contains(polygon, p) {
        return 0.0;
    }
    distance_to_polyline(polygon, true, p)
}

/// The distance of `p` from a chain of segments (closed: the last point
/// joined to the first).
pub fn distance_to_polyline(points: &[P2], closed: bool, p: P2) -> f64 {
    match points.len() {
        0 => f64::INFINITY,
        1 => dist(p, points[0]),
        n => {
            let segments = if closed { n } else { n - 1 };
            (0..segments)
                .map(|i| distance_to_segment(p, points[i], points[(i + 1) % n]))
                .fold(f64::INFINITY, f64::min)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_and_lines_against_a_rectangle() {
        let r = Rect::new([0.0, 0.0], [10.0, 5.0]);
        assert!(
            segment_touches_rect([-5.0, 2.0], [15.0, 2.0], &r),
            "through"
        );
        assert!(segment_touches_rect([1.0, 1.0], [2.0, 2.0], &r), "inside");
        assert!(
            segment_touches_rect([-5.0, 0.0], [0.0, 0.0], &r),
            "ends on a corner"
        );
        assert!(!segment_touches_rect([-5.0, 6.0], [15.0, 6.0], &r), "above");
        assert!(
            !segment_touches_rect([-5.0, -1.0], [-1.0, 4.0], &r),
            "beside"
        );
        assert!(line_touches_rect([-100.0, 2.0], [1.0, 0.0], false, &r));
        assert!(
            line_touches_rect([100.0, 2.0], [1.0, 0.0], false, &r),
            "a line both ways"
        );
        assert!(
            !line_touches_rect([100.0, 2.0], [1.0, 0.0], true, &r),
            "a ray away"
        );
        assert!(
            line_touches_rect([100.0, 2.0], [-1.0, 0.0], true, &r),
            "a ray towards it"
        );
        assert!(!line_touches_rect([0.0, 20.0], [1.0, 1.0], false, &r));
        assert_eq!(
            distance_to_line([5.0, 3.0], [0.0, 0.0], [2.0, 0.0], false),
            3.0
        );
        assert_eq!(
            distance_to_line([-4.0, 3.0], [0.0, 0.0], [1.0, 0.0], true),
            5.0
        );
    }

    #[test]
    fn round_curves_against_a_rectangle() {
        let r = Rect::new([0.0, 0.0], [10.0, 10.0]);
        let around = Curve2::Circle {
            center: [5.0, 5.0],
            radius: 20.0,
            start: 0.0,
        };
        assert!(
            !curve_touches_rect(&around, &r),
            "a circle around the window"
        );
        let inside = Curve2::Circle {
            center: [5.0, 5.0],
            radius: 2.0,
            start: 0.0,
        };
        assert!(curve_touches_rect(&inside, &r) && curve_inside_rect(&inside, &r));
        let crossing = Curve2::Circle {
            center: [0.0, 5.0],
            radius: 2.0,
            start: 0.0,
        };
        assert!(curve_touches_rect(&crossing, &r) && !curve_inside_rect(&crossing, &r));
        // The arc's part that would cross the window is not drawn.
        let away = Curve2::Arc {
            center: [-1.0, 5.0],
            radius: 3.0,
            start: std::f64::consts::FRAC_PI_2,
            end: 3.0 * std::f64::consts::FRAC_PI_2,
        };
        assert!(!curve_touches_rect(&away, &r));
    }

    #[test]
    fn polygons_touch_by_their_area() {
        let r = Rect::new([4.0, 4.0], [6.0, 6.0]);
        let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(
            polygon_touches_rect(&square, &r),
            "the window inside the polygon"
        );
        let small = [[4.5, 4.5], [5.0, 4.5], [5.0, 5.0]];
        assert!(
            polygon_touches_rect(&small, &r),
            "the polygon inside the window"
        );
        let apart = [[20.0, 20.0], [30.0, 20.0], [30.0, 30.0]];
        assert!(!polygon_touches_rect(&apart, &r));
        assert_eq!(distance_to_polygon_area(&square, [5.0, 5.0]), 0.0);
        assert_eq!(distance_to_polygon_area(&square, [13.0, 5.0]), 3.0);
    }

    #[test]
    fn extents_of_curves_and_their_union() {
        let line = Curve2::Line {
            a: [1.0, 2.0],
            b: [3.0, -1.0],
        };
        let e = Extent::of_curves([&line]);
        assert_eq!(e, Extent::Rect(Rect::new([1.0, -1.0], [3.0, 2.0])));
        assert_eq!(
            Extent::of_curves(std::iter::empty::<&Curve2>()),
            Extent::Empty
        );
        assert_eq!(e.union(Extent::Empty), e);
        assert_eq!(e.union(Extent::Unbounded), Extent::Unbounded);
        let nan = Rect {
            min: [f64::NAN, 0.0],
            max: [1.0, 1.0],
        };
        assert_eq!(Extent::of(Some(nan)), Extent::Unbounded);
    }
}
