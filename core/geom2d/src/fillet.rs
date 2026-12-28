// SPDX-License-Identifier: MIT
//! The geometry of a sketch fillet at a corner of a line, circular arc,
//! conic (mitcad#1192, mitcad#2255) or elliptical arc (mitcad#3233): which
//! circle of a radius tangent to both
//! curves rounds the corner, and where it touches them (moved here from
//! the sketch, mitcad#4730). The sketch edit (`mitcad_sketch::modify`)
//! makes the entities and constraints.

use super::conic::ConicPiece;
use super::geometry::{Curve2, P2, add, cross, dist, dot, norm, perp, scale, sub, unit};

/// The sine of the angle between two curves' directions at a corner at or
/// below which they are taken as tangent there (or as leaving it the same
/// way): no corner to round.
pub const TANGENT: f64 = 1e-7;

/// A curve as it leaves a corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Leg {
    /// A line from the corner along `dir` (a unit vector) for `len`.
    Line { dir: P2, len: f64 },
    /// A circular arc about `center` of `radius` that leaves the corner
    /// counter-clockwise when `ccw` (else clockwise), `sweep` radians long.
    Arc {
        center: P2,
        radius: f64,
        ccw: bool,
        sweep: f64,
    },
    /// A rational conic leaving the corner from its start or its end.
    Conic { piece: ConicPiece, from_start: bool },
    /// An elliptical arc (mitcad#3233) about `center` with the semi-axes
    /// `major` (at `rotation`) and `minor`, counter-clockwise in the
    /// ellipse parameter from `start` to `end`, leaving the corner from its
    /// start or its end.
    Ellipse {
        center: P2,
        major: f64,
        minor: f64,
        rotation: f64,
        start: f64,
        end: f64,
        from_start: bool,
    },
}

/// The circle that rounds a corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fillet {
    pub center: P2,
    /// Where it touches the first and the second curve.
    pub touch: [P2; 2],
    /// How far from the corner along each curve it touches it: for conics
    /// its fraction of the original parameter span, otherwise mm.
    pub along: [f64; 2],
}

/// The path of a fillet's centre beside one curve: the curve offset by
/// the fillet's radius.
#[derive(Debug, Clone, Copy)]
enum CenterPath {
    Line { at: P2, dir: P2 },
    Circle { center: P2, radius: f64 },
}

impl Leg {
    /// The unit direction in which the curve leaves `corner`.
    pub fn direction(&self, corner: P2) -> P2 {
        match *self {
            Leg::Line { dir, .. } => dir,
            Leg::Arc { center, ccw, .. } => {
                let tangent = perp(unit(sub(corner, center)));
                if ccw { tangent } else { scale(tangent, -1.0) }
            }
            Leg::Conic { piece, from_start } => {
                let end = if from_start { piece.start } else { piece.end };
                unit(sub(piece.apex, end))
            }
            Leg::Ellipse {
                start,
                end,
                from_start,
                ..
            } => {
                let (curve, _) = self.curve(corner);
                let along = unit(curve.eval(if from_start { start } else { end })[1]);
                if from_start {
                    along
                } else {
                    scale(along, -1.0)
                }
            }
        }
    }

    /// Its extent: for a conic the unit parameter span, otherwise mm.
    pub fn length(&self) -> f64 {
        match *self {
            Leg::Line { len, .. } => len,
            Leg::Arc { radius, sweep, .. } => radius * sweep,
            Leg::Conic { .. } => 1.0,
            Leg::Ellipse { start, end, .. } => self.ellipse_length(start, end),
        }
    }

    /// How far along the curve from the corner the point at the fraction
    /// `u` of its parameter span is (as [`Leg::length`] measures it).
    fn along(&self, u: f64) -> f64 {
        match *self {
            Leg::Ellipse {
                start,
                end,
                from_start,
                ..
            } => {
                let span = u * (end - start);
                if from_start {
                    self.ellipse_length(start, start + span)
                } else {
                    self.ellipse_length(end - span, end)
                }
            }
            _ => u * self.length(),
        }
    }

    /// The length of an elliptical arc leg's ellipse from the parameter
    /// `t0` to `t1` (composite Simpson's rule on its speed, smooth over the
    /// whole ellipse).
    fn ellipse_length(&self, t0: f64, t1: f64) -> f64 {
        let Leg::Ellipse { major, minor, .. } = *self else {
            return 0.0;
        };
        let speed = |t: f64| (major * t.sin()).hypot(minor * t.cos());
        let steps = 256;
        let h = (t1 - t0) / f64::from(steps);
        let sum: f64 = (0..=steps)
            .map(|i| {
                let weight = if i == 0 || i == steps {
                    1.0
                } else if i % 2 == 1 {
                    4.0
                } else {
                    2.0
                };
                weight * speed(t0 + h * f64::from(i))
            })
            .sum();
        sum * h / 3.0
    }

    /// Whether a circle of `r` about `center` touching the elliptical arc
    /// leg at the fraction `u` of its parameter span lies on its concave
    /// side with more than its radius of curvature there: it would bulge
    /// out past the ellipse instead of rounding the corner.
    fn too_round(&self, corner: P2, u: f64, center: P2, r: f64) -> bool {
        let Leg::Ellipse {
            start,
            end,
            from_start,
            ..
        } = *self
        else {
            return false;
        };
        let t = if from_start {
            start + u * (end - start)
        } else {
            end - u * (end - start)
        };
        let (curve, _) = self.curve(corner);
        let [point, d1, d2] = curve.eval(t);
        let speed = norm(d1);
        let bend = cross(d1, d2);
        if bend.abs() <= f64::EPSILON * speed * speed {
            return false;
        }
        // The counter-clockwise ellipse bends to its left (bend > 0).
        let concave = dot(sub(sub(center, corner), point), perp(d1)) * bend.signum() > 0.0;
        concave && r >= speed * speed * speed / bend.abs()
    }

    /// Where a circle about `x` tangent to the curve touches it, and how
    /// far from `corner` along the curve that is (negative behind it).
    fn touch(&self, corner: P2, x: P2) -> (P2, f64) {
        match *self {
            Leg::Line { dir, .. } => {
                let along = dot(sub(x, corner), dir);
                (add(corner, scale(dir, along)), along)
            }
            Leg::Arc {
                center,
                radius,
                ccw,
                ..
            } => {
                let (from, to) = (sub(corner, center), sub(x, center));
                let at = add(center, scale(unit(to), radius));
                let turn = cross(from, to).atan2(dot(from, to));
                let turn = if ccw { turn } else { -turn };
                (at, turn * radius)
            }
            Leg::Conic { .. } | Leg::Ellipse { .. } => {
                unreachable!("conic and ellipse offsets are intersected with their parameters")
            }
        }
    }

    /// The path of the centre of a circle of `r` tangent to the curve on
    /// the side of the unit normal `side` (at the corner): an arc's circle
    /// grows by `r` where the fillet lies outside it and shrinks where it
    /// lies inside it, which takes `r` less than its radius.
    fn center_path(&self, corner: P2, side: P2, r: f64) -> Option<CenterPath> {
        match *self {
            Leg::Line { dir, .. } => Some(CenterPath::Line {
                at: add(corner, scale(side, r)),
                dir,
            }),
            Leg::Arc { center, radius, .. } => {
                let inside = dot(sub(center, corner), side) > 0.0;
                let radius = if inside { radius - r } else { radius + r };
                (radius > 0.0).then_some(CenterPath::Circle { center, radius })
            }
            Leg::Conic { .. } | Leg::Ellipse { .. } => None,
        }
    }

    /// The leg's geometry relative to the corner, and whether its forward
    /// direction leaves the corner.
    fn curve(&self, corner: P2) -> (Curve2, bool) {
        match *self {
            Leg::Line { dir, len } => (
                Curve2::Line {
                    a: [0.0; 2],
                    b: scale(dir, len),
                },
                true,
            ),
            Leg::Arc {
                center,
                radius,
                ccw,
                sweep,
            } => {
                let radial = sub(corner, center);
                let angle = radial[1].atan2(radial[0]);
                let (start, end) = if ccw {
                    (angle, angle + sweep)
                } else {
                    (angle - sweep, angle)
                };
                (
                    Curve2::Arc {
                        center: sub(center, corner),
                        radius,
                        start,
                        end,
                    },
                    ccw,
                )
            }
            Leg::Conic { piece, from_start } => {
                let relative = ConicPiece {
                    start: sub(piece.start, corner),
                    apex: sub(piece.apex, corner),
                    end: sub(piece.end, corner),
                    rho: piece.rho,
                };
                (relative.curve(), from_start)
            }
            Leg::Ellipse {
                center,
                major,
                minor,
                rotation,
                start,
                end,
                from_start,
            } => (
                Curve2::EllipticalArc {
                    center: sub(center, corner),
                    major,
                    minor,
                    rotation,
                    start,
                    end,
                },
                from_start,
            ),
        }
    }
}

/// Whether two curves that leave `corner` make a corner a fillet can
/// round: not tangent there, nor leaving it the same way.
pub fn is_corner(corner: P2, a: &Leg, b: &Leg) -> bool {
    cross(a.direction(corner), b.direction(corner)).abs() > TANGENT
}

/// The fillet of radius `r` at `corner` of the curves `a` and `b`: the
/// circle tangent to both on the side where they bound the corner
/// (between their directions, as for two lines), touching both ahead of
/// the corner, the one nearest to it. None when no such circle exists (an
/// arc's circle too small for the radius inside it, curves tangent at the
/// corner). Whether it fits within the curves' lengths is the caller's to
/// check against [`Leg::length`].
pub fn fillet_at(corner: P2, a: &Leg, b: &Leg, r: f64) -> Option<Fillet> {
    let (da, db) = (a.direction(corner), b.direction(corner));
    let turn = cross(da, db);
    if turn.abs() <= TANGENT {
        return None;
    }
    let exact = |leg: &Leg| matches!(leg, Leg::Conic { .. } | Leg::Ellipse { .. });
    if exact(a) || exact(b) {
        let (center, touch, [u, v]) =
            super::offset::fillet_crossing(a.curve(corner), b.curve(corner), turn, r)?;
        let center = add(center, corner);
        // An elliptical arc rounded on its concave side by more than its
        // radius of curvature where the circle touches it (mitcad#3233).
        if a.too_round(corner, u, center, r) || b.too_round(corner, v, center, r) {
            return None;
        }
        return Some(Fillet {
            center,
            touch: touch.map(|point| add(point, corner)),
            along: [a.along(u), b.along(v)],
        });
    }
    // The normals of the two curves into the corner's side.
    let side_a = scale(perp(da), turn.signum());
    let side_b = scale(perp(db), -turn.signum());
    let path_a = a.center_path(corner, side_a, r)?;
    let path_b = b.center_path(corner, side_b, r)?;
    crossings(path_a, path_b)
        .into_iter()
        .filter_map(|x| {
            let (ta, la) = a.touch(corner, x);
            let (tb, lb) = b.touch(corner, x);
            (la > 0.0 && lb > 0.0).then_some(Fillet {
                center: x,
                touch: [ta, tb],
                along: [la, lb],
            })
        })
        .min_by(|p, q| (p.along[0] + p.along[1]).total_cmp(&(q.along[0] + q.along[1])))
}

/// A curve of any kind between a corner and its far end, by its parameters
/// there.
#[derive(Debug, Clone, Copy)]
pub struct Side<'a> {
    pub curve: &'a Curve2,
    pub corner: f64,
    pub far: f64,
}

/// The circle that rounds a corner of two curves of any kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rounding {
    pub center: P2,
    /// Where it touches the first and the second curve.
    pub touch: [P2; 2],
    /// Those places as the curves' parameters.
    pub at: [f64; 2],
}

/// The circle of radius `r` that rounds the corner two curves of any kind
/// share (a spline too, mitcad#6926): tangent to both between the corner and
/// their far ends, on the corner's inner side, the nearest to the corner.
/// None where none fits: a curve too short or, on its concave side, bent
/// tighter than `r` where the circle would touch it, or no corner there.
pub fn rounding_between(a: Side<'_>, b: Side<'_>, r: f64) -> Option<Rounding> {
    let leaves = |s: &Side<'_>| {
        let d = unit(s.curve.eval(s.corner)[1]);
        if s.far < s.corner { scale(d, -1.0) } else { d }
    };
    let turn = cross(leaves(&a), leaves(&b));
    if turn.abs() <= TANGENT {
        return None;
    }
    let leg = |s: &Side<'_>| {
        let span = (s.corner.min(s.far), s.corner.max(s.far));
        // (An arc's own radius says whether the circle fits inside it.)
        let curve = match *s.curve {
            Curve2::Circle { center, radius, .. } => Curve2::Arc {
                center,
                radius,
                start: span.0,
                end: span.1,
            },
            _ => s.curve.clone(),
        };
        (span, curve, s.corner < s.far)
    };
    super::offset::fillets_between(leg(&a), leg(&b), turn, r)
        .into_iter()
        .filter(|f| f.within)
        .min_by(|p, q| p.setback.total_cmp(&q.setback))
        .map(|f| {
            let at = |s: &Side<'_>, u: f64| s.corner + u * (s.far - s.corner);
            Rounding {
                center: f.center,
                touch: f.touch,
                at: [at(&a, f.along[0]), at(&b, f.along[1])],
            }
        })
}

/// Where two centre paths cross.
fn crossings(a: CenterPath, b: CenterPath) -> Vec<P2> {
    use CenterPath::{Circle, Line};
    match (a, b) {
        (Line { at: p, dir: d }, Line { at: q, dir: e }) => {
            let denom = cross(d, e);
            if denom.abs() <= 1e-12 {
                return Vec::new();
            }
            vec![add(p, scale(d, cross(sub(q, p), e) / denom))]
        }
        (Line { at, dir }, Circle { center, radius })
        | (Circle { center, radius }, Line { at, dir }) => {
            // at + s dir on the circle (dir is a unit vector).
            let w = sub(at, center);
            let half = dot(w, dir);
            let disc = half * half - (dot(w, w) - radius * radius);
            if disc < 0.0 {
                return Vec::new();
            }
            let root = disc.sqrt();
            vec![
                add(at, scale(dir, -half - root)),
                add(at, scale(dir, -half + root)),
            ]
        }
        (
            Circle {
                center: c1,
                radius: r1,
            },
            Circle {
                center: c2,
                radius: r2,
            },
        ) => {
            let d = dist(c1, c2);
            if d <= 1e-12 || d > r1 + r2 || d < (r1 - r2).abs() {
                return Vec::new();
            }
            let along = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
            let across = (r1 * r1 - along * along).max(0.0).sqrt();
            let u = scale(sub(c2, c1), 1.0 / d);
            let foot = add(c1, scale(u, along));
            vec![
                add(foot, scale(perp(u), across)),
                sub(foot, scale(perp(u), across)),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: P2, b: P2) -> bool {
        dist(a, b) < 1e-9
    }

    /// A line along -x from (10, 0) and the upper half circle of r 10 about
    /// the origin, counter-clockwise from (10, 0): a half disc's corner,
    /// rounded inside the circle.
    #[test]
    fn line_and_arc_inside_the_circle() {
        let corner = [10.0, 0.0];
        let line = Leg::Line {
            dir: [-1.0, 0.0],
            len: 20.0,
        };
        let arc = Leg::Arc {
            center: [0.0, 0.0],
            radius: 10.0,
            ccw: true,
            sweep: std::f64::consts::PI,
        };
        let f = fillet_at(corner, &line, &arc, 2.0).expect("a fillet");
        // Its centre 2 above the line, 8 from the origin.
        let x = 60f64.sqrt();
        assert!(close(f.center, [x, 2.0]), "{f:?}");
        assert!(close(f.touch[0], [x, 0.0]), "{f:?}");
        assert!(close(f.touch[1], scale([x, 2.0], 10.0 / 8.0)), "{f:?}");
        assert!((f.along[0] - (10.0 - x)).abs() < 1e-9, "{f:?}");
        // The same with the curves the other way round.
        let g = fillet_at(corner, &arc, &line, 2.0).expect("a fillet");
        assert!(close(g.center, f.center), "{g:?}");
        // A radius the circle cannot hold inside it.
        assert!(fillet_at(corner, &line, &arc, 10.0).is_none());
    }

    /// The line along +x from (10, 0) and the circle of r 10 about the
    /// origin leaving (10, 0) upwards: the corner lies outside the circle,
    /// so the fillet touches it from outside.
    #[test]
    fn line_and_arc_outside_the_circle() {
        let corner = [10.0, 0.0];
        let line = Leg::Line {
            dir: [1.0, 0.0],
            len: 20.0,
        };
        let arc = Leg::Arc {
            center: [0.0, 0.0],
            radius: 10.0,
            ccw: true,
            sweep: 1.0,
        };
        let f = fillet_at(corner, &line, &arc, 2.0).expect("a fillet");
        // 2 above the line, 12 from the origin.
        let x = 140f64.sqrt();
        assert!(close(f.center, [x, 2.0]), "{f:?}");
        assert!(close(f.touch[1], scale([x, 2.0], 10.0 / 12.0)), "{f:?}");
        assert!((f.along[0] - (x - 10.0)).abs() < 1e-9, "{f:?}");
    }

    /// Arcs of r 10 about (0, 0) and (10, 0) that bound the lens between
    /// the two circles: its top corner rounded inside both circles.
    #[test]
    fn two_arcs() {
        let corner = [5.0, 75f64.sqrt()];
        let left = Leg::Arc {
            center: [0.0, 0.0],
            radius: 10.0,
            ccw: false,
            sweep: 1.0,
        };
        let right = Leg::Arc {
            center: [10.0, 0.0],
            radius: 10.0,
            ccw: true,
            sweep: 1.0,
        };
        let f = fillet_at(corner, &left, &right, 1.0).expect("a fillet");
        // Inside both circles: 9 from both centres.
        assert!((dist(f.center, [0.0, 0.0]) - 9.0).abs() < 1e-9, "{f:?}");
        assert!((dist(f.center, [10.0, 0.0]) - 9.0).abs() < 1e-9, "{f:?}");
        assert!(f.center[1] < corner[1], "{f:?}");
        assert!(f.along[0] > 0.0 && f.along[1] > 0.0, "{f:?}");
    }

    #[test]
    fn conic_and_arc_and_two_conics_meet_on_their_exact_offsets() {
        let corner = [0.0, 0.0];
        let a = Leg::Conic {
            piece: ConicPiece {
                start: corner,
                apex: [10.0, 0.0],
                end: [20.0, 8.0],
                rho: 0.3,
            },
            from_start: true,
        };
        let conic = Leg::Conic {
            piece: ConicPiece {
                start: [8.0, 20.0],
                apex: [0.0, 10.0],
                end: corner,
                rho: 0.7,
            },
            from_start: false,
        };
        let arc = Leg::Arc {
            center: [-10.0, 0.0],
            radius: 10.0,
            ccw: true,
            sweep: 1.0,
        };
        for b in [arc, conic] {
            let f = fillet_at(corner, &a, &b, 1.0).expect("a fillet");
            for (leg, touch_index) in [a, b].into_iter().zip(0..2) {
                let (curve, forward) = leg.curve(corner);
                let (lo, hi) = curve.domain();
                let u = f.along[touch_index] / leg.length();
                let t = if forward {
                    lo + u * (hi - lo)
                } else {
                    hi - u * (hi - lo)
                };
                let [point, derivative, _] = curve.eval(t);
                let radial = sub(point, f.center);
                assert!(close(point, f.touch[touch_index]), "{f:?}");
                assert!((dist(point, f.center) - 1.0).abs() < 1e-9, "{f:?}");
                assert!(dot(unit(derivative), radial).abs() < 1e-9, "{f:?}");
            }
        }
    }

    /// The cap of the ellipse about the origin with the semi-axes 20 and 10
    /// above the chord y = 5 (mitcad#3233): the chord along -x from its
    /// right end (sqrt(300), 5), the elliptical arc counter-clockwise from
    /// there (parameter 30 degrees) to (-sqrt(300), 5) (150 degrees).
    fn cap_corner() -> (P2, Leg, Leg) {
        let x = 300f64.sqrt();
        let corner = [x, 5.0];
        let line = Leg::Line {
            dir: [-1.0, 0.0],
            len: 2.0 * x,
        };
        let arc = Leg::Ellipse {
            center: [0.0, 0.0],
            major: 20.0,
            minor: 10.0,
            rotation: 0.0,
            start: 30f64.to_radians(),
            end: 150f64.to_radians(),
            from_start: true,
        };
        (corner, line, arc)
    }

    #[test]
    fn line_and_elliptical_arc_meet_on_the_ellipses_exact_offset() {
        let (corner, line, arc) = cap_corner();
        assert!(is_corner(corner, &line, &arc));
        for (a, b, ellipse) in [(line, arc, 1), (arc, line, 0)] {
            let f = fillet_at(corner, &a, &b, 2.0).expect("a fillet");
            // 2 above the chord, inside the cap.
            assert!((f.center[1] - 7.0).abs() < 1e-9, "{f:?}");
            assert!(f.center[0] > 0.0 && f.center[0] < corner[0], "{f:?}");
            let line_touch = f.touch[1 - ellipse];
            assert!(close(line_touch, [f.center[0], 5.0]), "{f:?}");
            // On the ellipse, 2 from the centre, the radius along its
            // normal (x / 400, y / 100).
            let [x, y] = f.touch[ellipse];
            assert!((x * x / 400.0 + y * y / 100.0 - 1.0).abs() < 1e-9, "{f:?}");
            let radial = sub(f.touch[ellipse], f.center);
            assert!((norm(radial) - 2.0).abs() < 1e-9, "{f:?}");
            assert!(cross(unit([x / 400.0, y / 100.0]), unit(radial)).abs() < 1e-9);
            // How far along each curve it touches, in mm.
            assert!(
                (f.along[1 - ellipse] - (corner[0] - f.center[0])).abs() < 1e-9,
                "{f:?}"
            );
            let along = f.along[ellipse];
            assert!(along > 0.0 && along < dist(corner, f.touch[ellipse]) * 1.05);
            assert!(along >= dist(corner, f.touch[ellipse]) - 1e-9, "{f:?}");
        }
        // The arc's length: between the chord (2 sqrt(300)) and the chord
        // plus twice the cap's height.
        let length = arc.length();
        assert!(length > 2.0 * 300f64.sqrt() && length < 2.0 * 300f64.sqrt() + 10.0);
    }

    #[test]
    fn an_elliptical_arc_rounded_past_its_curvature_has_no_fillet() {
        // The cap is 5 high: a circle of 6 tangent to the chord from above
        // reaches past the ellipse.
        let (corner, line, arc) = cap_corner();
        assert!(fillet_at(corner, &line, &arc, 6.0).is_none());
        // Near the major vertex (20, 0) the ellipse's radius of curvature
        // is 100 / 20 = 5 (at most 5.3 between the parameters -0.1 and
        // 0.1): the corner of the chord between those parameters and the
        // arc over the vertex has no fillet of 6, wherever a circle of 6
        // would touch the arc from inside.
        let on = |t: f64| [20.0 * t.cos(), 10.0 * t.sin()];
        let (from, to) = (on(-0.1), on(0.1));
        let leg = Leg::Ellipse {
            center: [0.0, 0.0],
            major: 20.0,
            minor: 10.0,
            rotation: 0.0,
            start: -0.1,
            end: 0.1,
            from_start: true,
        };
        let chord = Leg::Line {
            dir: unit(sub(to, from)),
            len: dist(from, to),
        };
        assert!(is_corner(from, &chord, &leg));
        assert!(fillet_at(from, &chord, &leg, 6.0).is_none());
        // A small one fits. The lens between the chord and the arc is only
        // 0.1 deep: with the circle of curvature 5 about (15, 0) a fillet
        // of r touches where y^2 = 0.99 - 19.8 r, so 0.05 would reach the
        // vertex; one of 0.02 touches near y = -0.77, ahead of the corner.
        let f = fillet_at(from, &chord, &leg, 0.02).expect("a fillet of 0.02");
        assert!(f.center[1] < 0.0 && f.along[0] < chord.length(), "{f:?}");
    }

    /// A corner of a line and a spline, and of the same spline and an arc,
    /// each run either way round: the circle touches both at its radius,
    /// square to them, between the corner and their far ends.
    #[test]
    fn any_two_curves_are_rounded_tangent_to_both() {
        use crate::geometry::Nurbs;
        let spline = Curve2::Nurbs(Nurbs {
            degree: 3,
            control: vec![[0.0, 0.0], [10.0, 12.0], [30.0, 12.0], [40.0, 30.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        });
        let line = Curve2::Line {
            a: [-50.0, 0.0],
            b: [0.0, 0.0],
        };
        // Through (0, 0), its centre at (0, 40).
        let circle = Curve2::Circle {
            center: [0.0, 40.0],
            radius: 40.0,
            start: 0.0,
        };
        let on_line = Side {
            curve: &line,
            corner: 1.0,
            far: 0.0,
        };
        let on_arc = Side {
            curve: &circle,
            corner: -std::f64::consts::FRAC_PI_2,
            far: -std::f64::consts::PI,
        };
        let on_spline = Side {
            curve: &spline,
            corner: 0.0,
            far: 1.0,
        };
        for beside in [on_line, on_arc] {
            for r in [2.0, 6.0] {
                let f = rounding_between(beside, on_spline, r).expect("a circle");
                for (side, i) in [(beside, 0), (on_spline, 1)] {
                    let [point, along, _] = side.curve.eval(f.at[i]);
                    assert!(close(point, f.touch[i]), "{f:?}");
                    assert!((dist(point, f.center) - r).abs() < 1e-9, "{f:?}");
                    let radial = sub(point, f.center);
                    assert!(dot(unit(along), radial).abs() < 1e-8, "{f:?}");
                    let way = (f.at[i] - side.corner) / (side.far - side.corner);
                    assert!(way > 0.0 && way < 1.0, "{f:?}");
                }
                // The other way round it is the same circle.
                let g = rounding_between(on_spline, beside, r).expect("a circle");
                assert!(close(g.center, f.center), "{g:?} {f:?}");
            }
            // One the curves are too short for.
            assert!(rounding_between(beside, on_spline, 400.0).is_none());
        }
        // Inside a circle of 40 there is no room for one of 41.
        let chord = Curve2::Line {
            a: [0.0, 0.0],
            b: [-30.0, 40.0 - 700.0_f64.sqrt()],
        };
        let on_chord = Side {
            curve: &chord,
            corner: 0.0,
            far: 1.0,
        };
        assert!(rounding_between(on_chord, on_arc, 41.0).is_none());
    }

    #[test]
    fn tangent_curves_make_no_corner() {
        // A line running on into an arc tangent to it.
        let corner = [10.0, 0.0];
        let line = Leg::Line {
            dir: [0.0, -1.0],
            len: 5.0,
        };
        let arc = Leg::Arc {
            center: [0.0, 0.0],
            radius: 10.0,
            ccw: true,
            sweep: 1.0,
        };
        assert!(!is_corner(corner, &line, &arc));
        assert!(fillet_at(corner, &line, &arc, 1.0).is_none());
    }
}
