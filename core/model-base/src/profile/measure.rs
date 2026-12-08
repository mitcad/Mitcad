// SPDX-License-Identifier: MIT
//! A profile region's area and centre of area, and whether a point lies
//! inside it, on its curves themselves (mitcad#3714): Green's theorem along
//! each segment (lines in closed form, arcs, circles, ellipses, elliptical
//! arcs and splines by Gauss quadrature on short pieces of the curve, to
//! rounding), and a winding number that follows the curves as closely as
//! the point needs. The sampled loops of [`ProfileRegion::polygons`] cut an
//! arc into 16 chords and a spline into its control polygon: a circle's
//! area 2.5 % short, and no region found for a point near its edge.

use std::f64::consts::{PI, TAU};

use super::{ProfileRegion, SegmentGeometry};

/// Five-point Gauss-Legendre nodes and weights on [-1, 1]: exact for
/// polynomials up to degree 9 (a polynomial spline of degree 3 in one
/// piece), to rounding for a conic's short pieces.
const GAUSS: [(f64, f64); 5] = [
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.0, 0.568_888_888_888_888_9),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
];

/// The longest parameter piece of a conic integrated or followed at once.
const CONIC_PIECE: f64 = PI / 16.0;

/// The pieces each knot span of a spline is cut into.
const SPAN_PIECES: u32 = 8;

/// How often the point test halves a piece the point lies close to: a
/// piece of a 1 m curve then shrinks below a nanometre.
const MAX_DEPTH: u32 = 48;

/// A B-spline ready to evaluate: its full knot vector, a periodic one
/// unrolled into an open one of `degree` more poles.
struct Spline {
    degree: usize,
    poles: Vec<[f64; 2]>,
    weights: Vec<f64>,
    knots: Vec<f64>,
}

impl Spline {
    /// None for a spline whose knots do not fit its poles.
    fn new(geometry: &SegmentGeometry) -> Option<Spline> {
        let SegmentGeometry::BSpline {
            degree,
            poles,
            weights,
            knots,
            multiplicities,
            periodic,
        } = geometry
        else {
            return None;
        };
        let p = *degree as usize;
        let n = poles.len();
        if knots.len() != multiplicities.len()
            || n <= p
            || (!weights.is_empty() && weights.len() != n)
        {
            return None;
        }
        let weight = |i: usize| weights.get(i).copied().unwrap_or(1.0);
        let flatten = |count: usize| -> Vec<f64> {
            knots[..count]
                .iter()
                .zip(multiplicities)
                .flat_map(|(k, m)| std::iter::repeat_n(*k, *m as usize))
                .collect()
        };
        if !*periodic {
            let flat = flatten(knots.len());
            if flat.len() != n + p + 1 {
                return None;
            }
            return Some(Spline {
                degree: p,
                poles: poles.clone(),
                weights: (0..n).map(weight).collect(),
                knots: flat,
            });
        }
        // One period of knots (the last knot is the first one again),
        // continued by `p` knots before and `p + 1` after; the first `p`
        // poles follow the last one.
        let period = knots.last()? - knots.first()?;
        let base = flatten(knots.len() - 1);
        if base.len() != n || period <= 0.0 {
            return None;
        }
        let mut flat: Vec<f64> = base[n - p..].iter().map(|k| k - period).collect();
        flat.extend(&base);
        flat.extend(base[..=p].iter().map(|k| k + period));
        Some(Spline {
            degree: p,
            poles: (0..n + p).map(|i| poles[i % n]).collect(),
            weights: (0..n + p).map(|i| weight(i % n)).collect(),
            knots: flat,
        })
    }

    /// Its parameter range cut into pieces: each knot span of the domain in
    /// [`SPAN_PIECES`].
    fn pieces(&self) -> Vec<(f64, f64)> {
        let (p, n) = (self.degree, self.poles.len());
        let mut pieces = Vec::new();
        for span in self.knots[p..=n].windows(2) {
            let (a, b) = (span[0], span[1]);
            if b > a {
                let at = |k: u32| a + (b - a) * f64::from(k) / f64::from(SPAN_PIECES);
                pieces.extend((0..SPAN_PIECES).map(|k| (at(k), at(k + 1))));
            }
        }
        pieces
    }

    /// Its point and first derivative at `t` (de Boor on the homogeneous
    /// poles; the derivative from the two points one level before the
    /// last).
    fn eval(&self, t: f64) -> ([f64; 2], [f64; 2]) {
        let (p, n, u) = (self.degree, self.poles.len(), &self.knots);
        let mut k = p;
        while k + 1 < n && u[k + 1] <= t {
            k += 1;
        }
        let mut d: Vec<[f64; 3]> = (0..=p)
            .map(|j| {
                let i = k + j - p;
                let (q, w) = (self.poles[i], self.weights[i]);
                [q[0] * w, q[1] * w, w]
            })
            .collect();
        let mut tangent = [0.0; 3];
        for r in 1..=p {
            if r == p {
                let span = u[k + 1] - u[k];
                if span > 0.0 {
                    tangent = std::array::from_fn(|c| p as f64 * (d[p][c] - d[p - 1][c]) / span);
                }
            }
            for j in (r..=p).rev() {
                let i = k + j - p;
                let span = u[i + p + 1 - r] - u[i];
                let alpha = if span == 0.0 { 0.0 } else { (t - u[i]) / span };
                let before = d[j - 1];
                d[j] = std::array::from_fn(|c| (1.0 - alpha) * before[c] + alpha * d[j][c]);
            }
        }
        let h = d[p];
        let point = [h[0] / h[2], h[1] / h[2]];
        let derivative = [
            (tangent[0] - point[0] * tangent[2]) / h[2],
            (tangent[1] - point[1] * tangent[2]) / h[2],
        ];
        (point, derivative)
    }
}

/// A segment's curve as it is measured.
enum Curve {
    Line([f64; 2], [f64; 2]),
    /// A circle or an ellipse from parameter `start` counter-clockwise by
    /// `sweep`.
    Conic {
        center: [f64; 2],
        major: f64,
        minor: f64,
        rotation: f64,
        start: f64,
        sweep: f64,
    },
    Spline(Spline),
    /// The control polygon of a spline whose knots do not fit its poles,
    /// as the sampled loops have it.
    Polygon(Vec<[f64; 2]>),
}

impl SegmentGeometry {
    fn curve(&self) -> Curve {
        // Counter-clockwise from the start to the end, as `sample` runs.
        let sweep = |start: f64, end: f64| {
            if end <= start {
                end + TAU - start
            } else {
                end - start
            }
        };
        match self {
            Self::Line { start, end } => Curve::Line(*start, *end),
            Self::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => Curve::Conic {
                center: *center,
                major: *radius,
                minor: *radius,
                rotation: 0.0,
                start: *start_angle,
                sweep: sweep(*start_angle, *end_angle),
            },
            Self::Circle { center, radius, .. } => Curve::Conic {
                center: *center,
                major: *radius,
                minor: *radius,
                rotation: 0.0,
                start: 0.0,
                sweep: TAU,
            },
            Self::Ellipse {
                center,
                major_radius,
                minor_radius,
                rotation,
            } => Curve::Conic {
                center: *center,
                major: *major_radius,
                minor: *minor_radius,
                rotation: *rotation,
                start: 0.0,
                sweep: TAU,
            },
            Self::EllipseArc {
                center,
                major_radius,
                minor_radius,
                rotation,
                start_angle,
                end_angle,
            } => Curve::Conic {
                center: *center,
                major: *major_radius,
                minor: *minor_radius,
                rotation: *rotation,
                start: *start_angle,
                sweep: sweep(*start_angle, *end_angle),
            },
            Self::BSpline { poles, .. } => {
                Spline::new(self).map_or_else(|| Curve::Polygon(poles.clone()), Curve::Spline)
            }
        }
    }
}

/// The signed area and first moments (∬x, ∬y) a line from
/// `a` to `b` adds to a loop, by Green's theorem.
fn line_moments(a: [f64; 2], b: [f64; 2]) -> [f64; 3] {
    [
        (a[0] * b[1] - b[0] * a[1]) / 2.0,
        (b[1] - a[1]) * (a[0] * a[0] + a[0] * b[0] + b[0] * b[0]) / 6.0,
        -(b[0] - a[0]) * (a[1] * a[1] + a[1] * b[1] + b[1] * b[1]) / 6.0,
    ]
}

/// The angle from `a` to `b` as seen from `point` (radians, -π to π).
fn angle(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (u, v) = (
        [a[0] - point[0], a[1] - point[1]],
        [b[0] - point[0], b[1] - point[1]],
    );
    (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1])
}

/// The distance from `point` to the segment from `a` to `b`.
fn segment_distance(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (d, w) = (
        [b[0] - a[0], b[1] - a[1]],
        [point[0] - a[0], point[1] - a[1]],
    );
    let length = d[0] * d[0] + d[1] * d[1];
    let s = if length > 0.0 {
        ((w[0] * d[0] + w[1] * d[1]) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (w[0] - s * d[0]).hypot(w[1] - s * d[1])
}

impl Curve {
    /// Its point and first derivative at `t` (conics and splines).
    fn eval(&self, t: f64) -> ([f64; 2], [f64; 2]) {
        match self {
            Self::Conic {
                center,
                major,
                minor,
                rotation,
                ..
            } => {
                let (s, c) = rotation.sin_cos();
                let (st, ct) = t.sin_cos();
                let turn = |x: f64, y: f64| [x * c - y * s, x * s + y * c];
                let p = turn(major * ct, minor * st);
                (
                    [center[0] + p[0], center[1] + p[1]],
                    turn(-major * st, minor * ct),
                )
            }
            Self::Spline(spline) => spline.eval(t),
            // Measured in closed form, never by parameter.
            Self::Line(..) | Self::Polygon(_) => ([0.0; 2], [0.0; 2]),
        }
    }

    /// Its parameter range in pieces short enough for the quadrature.
    fn pieces(&self) -> Vec<(f64, f64)> {
        match self {
            Self::Conic { start, sweep, .. } => {
                let count = (sweep / CONIC_PIECE).ceil().max(1.0) as u32;
                let at = |k: u32| start + sweep * f64::from(k) / f64::from(count);
                (0..count).map(|k| (at(k), at(k + 1))).collect()
            }
            Self::Spline(spline) => spline.pieces(),
            Self::Line(..) | Self::Polygon(_) => Vec::new(),
        }
    }

    /// The signed area and first moments (∬x, ∬y) it adds to a loop that
    /// runs along it, coordinates taken from `origin`.
    fn moments(&self, origin: [f64; 2]) -> [f64; 3] {
        let local = |p: [f64; 2]| [p[0] - origin[0], p[1] - origin[1]];
        match self {
            Self::Line(a, b) => line_moments(local(*a), local(*b)),
            Self::Polygon(points) => points.windows(2).fold([0.0; 3], |sum, w| {
                let m = line_moments(local(w[0]), local(w[1]));
                [sum[0] + m[0], sum[1] + m[1], sum[2] + m[2]]
            }),
            Self::Conic { .. } | Self::Spline(_) => {
                let mut m = [0.0; 3];
                for (t0, t1) in self.pieces() {
                    let (mid, half) = ((t0 + t1) / 2.0, (t1 - t0) / 2.0);
                    for (x, weight) in GAUSS {
                        let (p, d) = self.eval(mid + half * x);
                        let p = local(p);
                        let f = weight * half / 2.0;
                        m[0] += f * (p[0] * d[1] - p[1] * d[0]);
                        m[1] += f * p[0] * p[0] * d[1];
                        m[2] -= f * p[1] * p[1] * d[0];
                    }
                }
                m
            }
        }
    }

    /// The angle it turns about `point` (radians, counter-clockwise
    /// positive) from its start to its end.
    fn turning(&self, point: [f64; 2]) -> f64 {
        match self {
            Self::Line(a, b) => angle(point, *a, *b),
            Self::Polygon(points) => points.windows(2).map(|w| angle(point, w[0], w[1])).sum(),
            Self::Conic { .. } | Self::Spline(_) => self
                .pieces()
                .into_iter()
                .map(|(t0, t1)| {
                    let (a, b) = (self.eval(t0).0, self.eval(t1).0);
                    self.piece_turning(point, (t0, a), (t1, b), 0)
                })
                .sum(),
        }
    }

    /// The angle the piece from `t0` (at `a`) to `t1` (at `b`) turns about
    /// `point`: its chord's, when the point lies farther from the chord
    /// than twice the most the piece bends away from it (the piece and its
    /// chord then do not enclose the point), else its halves'.
    fn piece_turning(
        &self,
        point: [f64; 2],
        (t0, a): (f64, [f64; 2]),
        (t1, b): (f64, [f64; 2]),
        depth: u32,
    ) -> f64 {
        let at = |share: f64| self.eval(t0 + (t1 - t0) * share).0;
        let middle = at(0.5);
        let bulge = [at(0.25), middle, at(0.75)]
            .into_iter()
            .map(|q| segment_distance(q, a, b))
            .fold(0.0, f64::max);
        if depth >= MAX_DEPTH || segment_distance(point, a, b) > 2.0 * bulge {
            return angle(point, a, b);
        }
        let tm = (t0 + t1) / 2.0;
        self.piece_turning(point, (t0, a), (tm, middle), depth + 1)
            + self.piece_turning(point, (tm, middle), (t1, b), depth + 1)
    }
}

impl ProfileRegion {
    /// The region's area (mm², the outer loop less the holes) and centre
    /// of area in sketch coordinates, on its curves (mitcad#3714): lines,
    /// arcs, circles, ellipses, elliptical arcs and splines to rounding.
    /// The `profiles` query's `area` and `center`.
    pub fn area_and_centre(&self) -> (f64, [f64; 2]) {
        // Measured from a point of the region, so that a region far from
        // the sketch's origin loses no digits.
        let origin = self
            .loops
            .iter()
            .flat_map(|l| &l.segments)
            .find_map(|s| s.geometry.sample().first().copied())
            .unwrap_or([0.0; 2]);
        let mut total = [0.0; 3];
        for (i, l) in self.loops.iter().enumerate() {
            let mut m = [0.0; 3];
            for (segment, reverse) in l.segments.iter().zip(l.reversed()) {
                let sign = if reverse { -1.0 } else { 1.0 };
                let s = segment.geometry.curve().moments(origin);
                for (sum, value) in m.iter_mut().zip(s) {
                    *sum += sign * value;
                }
            }
            // Outer loop counts positive, holes negative, whatever their
            // turning direction.
            let sign = if (i == 0) == (m[0] >= 0.0) { 1.0 } else { -1.0 };
            for (sum, value) in total.iter_mut().zip(m) {
                *sum += sign * value;
            }
        }
        let area = total[0];
        if area.abs() < 1e-12 {
            return (0.0, [0.0; 2]);
        }
        (
            area,
            [origin[0] + total[1] / area, origin[1] + total[2] / area],
        )
    }

    /// Whether a point in sketch coordinates lies inside the region (in
    /// its outer loop and outside its holes), on its curves (mitcad#3714):
    /// each loop's winding number about the point, its curves followed in
    /// pieces that shrink as the point comes near them. The `profiles`
    /// query's `point`.
    pub fn encloses(&self, point: [f64; 2]) -> bool {
        let mut inside = false;
        for l in &self.loops {
            let turning: f64 = l
                .segments
                .iter()
                .zip(l.reversed())
                .map(|(segment, reverse)| {
                    let turning = segment.geometry.curve().turning(point);
                    if reverse { -turning } else { turning }
                })
                .sum();
            if (turning / TAU).abs() > 0.5 {
                inside = !inside;
            }
        }
        inside
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ProfileLoop, ProfileSegment};
    use super::*;

    const HALF: f64 = std::f64::consts::FRAC_PI_2;

    fn region(loops: Vec<Vec<SegmentGeometry>>) -> ProfileRegion {
        ProfileRegion {
            key: "r{c1}".parse().unwrap(),
            loops: loops
                .into_iter()
                .map(|segments| ProfileLoop {
                    segments: segments
                        .into_iter()
                        .map(|geometry| ProfileSegment {
                            key: "c1".parse().unwrap(),
                            geometry,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn circle(center: [f64; 2], radius: f64) -> SegmentGeometry {
        SegmentGeometry::Circle {
            center,
            radius,
            start: 0.0,
        }
    }

    fn line(start: [f64; 2], end: [f64; 2]) -> SegmentGeometry {
        SegmentGeometry::Line { start, end }
    }

    fn arc(center: [f64; 2], radius: f64, start_angle: f64, end_angle: f64) -> SegmentGeometry {
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        }
    }

    fn bezier(poles: Vec<[f64; 2]>, weights: Vec<f64>) -> SegmentGeometry {
        SegmentGeometry::BSpline {
            degree: poles.len() as u32 - 1,
            poles,
            weights,
            knots: vec![0.0, 1.0],
            multiplicities: vec![3, 3],
            periodic: false,
        }
    }

    /// Within `relative` of `expected` (relative, absolute near zero).
    fn close(value: f64, expected: f64, relative: f64) -> bool {
        (value - expected).abs() <= relative * expected.abs().max(1.0)
    }

    fn assert_measures(region: &ProfileRegion, area: f64, centre: [f64; 2]) {
        let (a, c) = region.area_and_centre();
        assert!(close(a, area, 1e-9), "area {a}, not {area}");
        assert!(
            close(c[0], centre[0], 1e-9) && close(c[1], centre[1], 1e-9),
            "centre {c:?}, not {centre:?}"
        );
    }

    /// The report: a Ø5 circle is π·2.5², not a 16-gon's 19.134172; the
    /// sampled measure keeps the 16-gon for text explode.
    #[test]
    fn a_circle_is_its_exact_area() {
        let disc = region(vec![vec![circle([12.0, -7.5], 2.5)]]);
        assert_measures(&disc, PI * 2.5 * 2.5, [12.0, -7.5]);
        assert!((disc.area_and_centre().0 - 19.634_954).abs() < 1e-6);
        assert!((disc.sampled_area_and_centre().0 - 19.134_172).abs() < 1e-6);
    }

    /// The report's slot: 4.2857 wide, its centres 190.001 apart, its top
    /// line drawn against the loop's direction, about 828.713.
    #[test]
    fn a_slot_is_its_rectangle_and_two_half_discs() {
        let (length, r) = (190.001, 4.2857 / 2.0);
        let (x, y) = (-40.0, 25.0);
        let slot = region(vec![vec![
            line([x, y - r], [x + length, y - r]),
            arc([x + length, y], r, -HALF, HALF),
            line([x, y + r], [x + length, y + r]),
            arc([x, y], r, HALF, 3.0 * HALF),
        ]]);
        let area = length * 2.0 * r + PI * r * r;
        assert_measures(&slot, area, [x + length / 2.0, y]);
        assert!((area - 828.713).abs() < 1e-3, "{area}");
    }

    /// A half disc of radius 10 (its arc from above the x axis round the
    /// left) with a circle of radius 2 at (-4, 3) as a hole: the areas and
    /// first moments of the two, the half disc's centre 4R/3π left of the
    /// diameter.
    #[test]
    fn an_arc_bounded_region_with_a_hole() {
        let half_disc = vec![
            arc([0.0, 0.0], 10.0, HALF, 3.0 * HALF),
            line([0.0, -10.0], [0.0, 10.0]),
        ];
        let with_hole = region(vec![half_disc.clone(), vec![circle([-4.0, 3.0], 2.0)]]);
        let (outer, hole) = (PI * 100.0 / 2.0, PI * 4.0);
        let outer_x = -40.0 / (3.0 * PI);
        let area = outer - hole;
        let centre = [(outer * outer_x - hole * -4.0) / area, (-hole * 3.0) / area];
        assert_measures(&with_hole, area, centre);
        // The same arc with its end angle below its start (counter-clockwise
        // past the angle 2π back to it).
        let mut turned = with_hole.clone();
        turned.loops[0].segments[0].geometry = arc([0.0, 0.0], 10.0, HALF, -HALF);
        assert_measures(&turned, area, centre);
        // A point in the hole is not in the region, a point beside it is.
        assert!(!with_hole.encloses([-4.0, 3.0]));
        assert!(with_hole.encloses([-4.0, 5.001]));
        assert!(!with_hole.encloses([-4.0, 4.999]));
        assert!(with_hole.encloses([-2.0, -6.0]));
        assert!(!with_hole.encloses([1.0, 0.0]));
    }

    /// An ellipse turned by 0.4 is πab about its centre; its half from the
    /// major axis round is 4b/3π from the axis, toward the minor one.
    #[test]
    fn ellipses_and_their_arcs() {
        let (a, b, rotation) = (7.0, 3.0, 0.4_f64);
        let ellipse = region(vec![vec![SegmentGeometry::Ellipse {
            center: [5.0, 1.0],
            major_radius: a,
            minor_radius: b,
            rotation,
        }]]);
        assert_measures(&ellipse, PI * a * b, [5.0, 1.0]);
        let (s, c) = rotation.sin_cos();
        let major = [5.0 + a * c, 1.0 + a * s];
        let opposite = [5.0 - a * c, 1.0 - a * s];
        let half = region(vec![vec![
            SegmentGeometry::EllipseArc {
                center: [5.0, 1.0],
                major_radius: a,
                minor_radius: b,
                rotation,
                start_angle: 0.0,
                end_angle: PI,
            },
            line(opposite, major),
        ]]);
        let off = 4.0 * b / (3.0 * PI);
        assert_measures(&half, PI * a * b / 2.0, [5.0 - off * s, 1.0 + off * c]);
        // Near the end of the minor axis, 1e-3 inside and outside.
        let edge = |d: f64| [5.0 - (b + d) * s, 1.0 + (b + d) * c];
        assert!(ellipse.encloses(edge(-1e-3)) && half.encloses(edge(-1e-3)));
        assert!(!ellipse.encloses(edge(1e-3)) && !half.encloses(edge(1e-3)));
    }

    /// Splines against their known areas: a parabola's segment (2/3 of
    /// base times height, its centre 2/5 of the height up), a quarter
    /// circle as a rational spline with two radii, and a unit square as an
    /// open and as a periodic linear spline of several spans.
    #[test]
    fn spline_bounded_regions() {
        let parabola = region(vec![vec![
            bezier(vec![[0.0, 0.0], [1.0, 2.0], [2.0, 0.0]], Vec::new()),
            line([0.0, 0.0], [2.0, 0.0]),
        ]]);
        assert_measures(&parabola, 4.0 / 3.0, [1.0, 0.4]);
        assert!(parabola.encloses([1.0, 0.999]) && !parabola.encloses([1.0, 1.001]));
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let quarter = region(vec![vec![
            line([0.0, 0.0], [3.0, 0.0]),
            bezier(vec![[3.0, 0.0], [3.0, 3.0], [0.0, 3.0]], vec![1.0, w, 1.0]),
            line([0.0, 3.0], [0.0, 0.0]),
        ]]);
        let off = 4.0 * 3.0 / (3.0 * PI);
        assert_measures(&quarter, PI * 9.0 / 4.0, [off, off]);
        let at = 3.0 * (PI / 5.0).cos() - 1e-3;
        assert!(quarter.encloses([at, 3.0 * (PI / 5.0).sin()]));
        let square = |periodic: bool| {
            let mut poles = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let multiplicities = if periodic {
                vec![1, 1, 1, 1, 1]
            } else {
                poles.push([0.0, 0.0]);
                vec![2, 1, 1, 1, 2]
            };
            region(vec![vec![SegmentGeometry::BSpline {
                degree: 1,
                poles,
                weights: Vec::new(),
                knots: vec![0.0, 1.0, 2.0, 3.0, 4.0],
                multiplicities,
                periodic,
            }]])
        };
        assert_measures(&square(false), 1.0, [0.5, 0.5]);
        assert_measures(&square(true), 1.0, [0.5, 0.5]);
        assert!(square(true).encloses([0.999, 0.5]) && !square(true).encloses([1.001, 0.5]));
    }

    /// The point test decides on the curves: 1e-3 and 1e-6 inside a
    /// circle's edge is inside (the sampled loops lose the outer 1.9 % of
    /// the radius between their chords), 1e-6 outside is not.
    #[test]
    fn points_near_a_curved_edge() {
        let disc = region(vec![vec![circle([30.0, 0.0], 2.0)]]);
        for angle in [0.0, 0.1, PI / 16.0, 1.0, 2.5, -2.0] {
            let at = |r: f64| [30.0 + r * f64::cos(angle), r * f64::sin(angle)];
            assert!(disc.encloses(at(2.0 - 1e-3)), "{angle}");
            assert!(disc.encloses(at(2.0 - 1e-6)), "{angle}");
            assert!(!disc.encloses(at(2.0 + 1e-6)), "{angle}");
        }
        // Between two of the 16 chords the sampled loops miss it.
        let (s, c) = (PI / 16.0).sin_cos();
        assert!(!disc.contains([30.0 + 1.999 * c, 1.999 * s]));
        assert!(disc.encloses([30.0 + 1.999 * c, 1.999 * s]));
        assert!(disc.encloses([30.0, 0.0]) && !disc.encloses([0.0, 0.0]));
    }
}
