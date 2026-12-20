// SPDX-License-Identifier: MIT
//! What the draw commands of mitcad#4740 share: adding an entity to the
//! space a command runs in and changing it as the command goes on (a
//! polyline grows by a segment), plane geometry on `[f64; 2]` points (a
//! circle through three points, a polyline arc's bulge, the circles
//! tangent to two curves) and, for the tests, a command line typed into.

use std::f64::consts::TAU;

use mitcad_geom2d::geometry::{Curve2, P2};

use super::Context;
use crate::entity::{Arc as ArcEntity, EntityKind};
use crate::handle::Handle;
use crate::outline::Outline;

/// Adds an entity on the current layer to the command's space.
pub(super) fn add_entity(cx: &mut Context<'_>, kind: EntityKind) -> Result<Handle, String> {
    let common = cx.drafting.new_common();
    cx.drafting
        .add(cx.space, common, kind)
        .ok_or_else(|| "The drawing has no such space.".to_string())
}

/// Makes the command's entity `kind`: adds it the first time, changes it
/// in place after that (the same handle, the same place in the draw
/// order).
pub(super) fn put_entity(
    cx: &mut Context<'_>,
    entity: &mut Option<Handle>,
    kind: EntityKind,
) -> Result<(), String> {
    match *entity {
        None => {
            *entity = Some(add_entity(cx, kind)?);
            Ok(())
        }
        Some(handle) => {
            let space = cx
                .drafting
                .space_mut(cx.space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            if space.modify(handle, |e| e.kind = kind) {
                Ok(())
            } else {
                Err("The entity the command draws is gone.".to_string())
            }
        }
    }
}

// --- Plane geometry ---------------------------------------------------------------

pub(super) fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

pub(super) fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

pub(super) fn scale(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

pub(super) fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// The z of `a × b`: positive when `b` turns counter-clockwise from `a`.
pub(super) fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub(super) fn length(a: P2) -> f64 {
    a[0].hypot(a[1])
}

pub(super) fn dist(a: P2, b: P2) -> f64 {
    length(sub(a, b))
}

/// `a` turned a quarter turn counter-clockwise.
pub(super) fn left(a: P2) -> P2 {
    [-a[1], a[0]]
}

/// `a` of length 1; `a` itself when it has no length.
pub(super) fn unit(a: P2) -> P2 {
    let l = length(a);
    if l > 0.0 { scale(a, 1.0 / l) } else { a }
}

/// The direction of `angle` (radians, counter-clockwise from x).
pub(super) fn direction(angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [c, s]
}

/// `p` turned by `angle` about the origin.
pub(super) fn turn(p: P2, angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// The angle of `to` seen from `from`.
pub(super) fn angle_of(from: P2, to: P2) -> f64 {
    (to[1] - from[1]).atan2(to[0] - from[0])
}

/// The point at `radius` from `center` in the direction `angle`.
pub(super) fn polar(center: P2, radius: f64, angle: f64) -> P2 {
    add(center, scale(direction(angle), radius))
}

/// An angle in [0, 2π); a rounding short of a full turn is 0.
pub(super) fn normal_angle(a: f64) -> f64 {
    let a = a.rem_euclid(TAU);
    if a >= TAU - 1e-12 { 0.0 } else { a }
}

/// Whether two points are the same to the drawing's precision (relative
/// to their size).
pub(super) fn same_point(a: P2, b: P2) -> bool {
    let size = 1.0 + length(a).max(length(b));
    dist(a, b) <= 1e-12 * size
}

/// The circle through three points: its center and radius; None when
/// they lie on a line.
pub(super) fn circle_through(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let d = 2.0 * cross(ab, ac);
    if d.abs() <= 1e-12 * length(ab) * length(ac) || d == 0.0 {
        return None;
    }
    let (lb, lc) = (dot(ab, ab), dot(ac, ac));
    let u = [(ac[1] * lb - ab[1] * lc) / d, (ab[0] * lc - ac[0] * lb) / d];
    Some((add(a, u), length(u)))
}

/// An `ARC` counter-clockwise from `start` to `end` (angles, any turn).
pub(super) fn arc_kind(center: P2, radius: f64, start: f64, end: f64) -> EntityKind {
    EntityKind::Arc(ArcEntity {
        center,
        radius,
        start_angle: normal_angle(start),
        end_angle: normal_angle(end),
    })
}

/// The arc from `start` to `end` through `through`: its center, radius
/// and its angles counter-clockwise (from `start` to `end`, or from `end`
/// to `start` when it runs clockwise); None when the points lie on a
/// line.
pub(super) fn arc_through(start: P2, through: P2, end: P2) -> Option<(P2, f64, f64, f64)> {
    let (center, radius) = circle_through(start, through, end)?;
    let (a, b) = (angle_of(center, start), angle_of(center, end));
    // Counter-clockwise from the start when `through` lies right of the
    // chord.
    if cross(sub(end, start), sub(through, start)) < 0.0 {
        Some((center, radius, a, b))
    } else {
        Some((center, radius, b, a))
    }
}

/// The center of the arc from `start` to `end` turning `included`
/// (radians, positive counter-clockwise, not 0 and less than a turn).
pub(super) fn center_by_angle(start: P2, end: P2, included: f64) -> P2 {
    let chord = sub(end, start);
    let middle = scale(add(start, end), 0.5);
    let reach = length(chord) / 2.0 / (included / 2.0).tan();
    add(middle, scale(unit(left(chord)), reach))
}

/// The bulge (DXF 42) of an arc turning `included` radians, positive
/// counter-clockwise.
pub(super) fn bulge_of(included: f64) -> f64 {
    (included / 4.0).tan()
}

/// The angle a polyline segment with `bulge` turns, positive
/// counter-clockwise.
pub(super) fn included_of(bulge: f64) -> f64 {
    4.0 * bulge.atan()
}

/// The direction a polyline segment from `from` to `to` with `bulge` has
/// at its end.
pub(super) fn end_tangent(from: P2, to: P2, bulge: f64) -> P2 {
    turn(unit(sub(to, from)), included_of(bulge) / 2.0)
}

/// The bulge of the arc from `from`, leaving in the direction `tangent`,
/// to `to`.
pub(super) fn tangent_bulge(from: P2, tangent: P2, to: P2) -> f64 {
    let chord = sub(to, from);
    let half = cross(tangent, chord).atan2(dot(tangent, chord));
    bulge_of(2.0 * half)
}

/// The bulge of the arc from `from` through `through` to `to`; None when
/// the three lie on a line.
pub(super) fn three_point_bulge(from: P2, through: P2, to: P2) -> Option<f64> {
    let side = cross(sub(to, from), sub(through, from));
    let size = length(sub(to, from)) * length(sub(through, from));
    if side.abs() <= 1e-12 * size || side == 0.0 {
        return None;
    }
    // The angle at `through` between the ends: the arc beyond it turns
    // 2π less twice that, a quarter of which the bulge is the tangent of.
    let (a, b) = (sub(from, through), sub(to, through));
    let at = cross(a, b).abs().atan2(dot(a, b));
    let magnitude = 1.0 / (at / 2.0).tan();
    // Counter-clockwise (positive) when `through` lies right of the chord.
    Some(if side < 0.0 { magnitude } else { -magnitude })
}

// --- Tangent circles ----------------------------------------------------------------

/// A curve a circle is drawn tangent to: a line without ends or a circle
/// (an arc's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tangent {
    Line { at: P2, direction: P2 },
    Circle { center: P2, radius: f64 },
}

impl Tangent {
    /// The point of it nearest to `p`.
    fn foot(&self, p: P2) -> P2 {
        match *self {
            Tangent::Line { at, direction } => {
                add(at, scale(direction, dot(sub(p, at), direction)))
            }
            Tangent::Circle { center, radius } => add(center, scale(unit(sub(p, center)), radius)),
        }
    }
}

/// The curve of an entity's outline nearest to `p` as a tangent: a line
/// (a segment, a construction line, a ray) or a circle (a circle, an arc,
/// a polyline's arc); None for any other.
pub(super) fn tangent_of(outline: &Outline, p: P2) -> Option<Tangent> {
    match outline {
        Outline::Infinite {
            base, direction, ..
        } => Some(Tangent::Line {
            at: *base,
            direction: unit(*direction),
        }),
        Outline::Curves { curves, .. } => {
            let nearest = curves
                .iter()
                .min_by(|a, b| a.closest(p).1.total_cmp(&b.closest(p).1))?;
            match nearest {
                Curve2::Line { a, b } if !same_point(*a, *b) => Some(Tangent::Line {
                    at: *a,
                    direction: unit(sub(*b, *a)),
                }),
                Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
                    Some(Tangent::Circle {
                        center: *center,
                        radius: *radius,
                    })
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Where two lines without ends cross.
fn line_line(p: P2, d: P2, q: P2, e: P2) -> Vec<P2> {
    let den = cross(d, e);
    if den.abs() <= 1e-12 {
        return Vec::new();
    }
    let t = cross(sub(q, p), e) / den;
    vec![add(p, scale(d, t))]
}

/// Where a line without ends (`d` of length 1) meets a circle.
fn line_circle(p: P2, d: P2, center: P2, radius: f64) -> Vec<P2> {
    let f = sub(p, center);
    let b = dot(f, d);
    let disc = b * b - (dot(f, f) - radius * radius);
    let eps = 1e-12 * (1.0 + radius * radius + dot(f, f));
    if disc < -eps {
        return Vec::new();
    }
    let s = disc.max(0.0).sqrt();
    if s == 0.0 {
        return vec![add(p, scale(d, -b))];
    }
    vec![add(p, scale(d, -b - s)), add(p, scale(d, -b + s))]
}

/// Where two circles meet.
fn circle_circle(c1: P2, r1: f64, c2: P2, r2: f64) -> Vec<P2> {
    let d = dist(c1, c2);
    let eps = 1e-9 * (r1 + r2).max(1e-300);
    if d <= 0.0 || d > r1 + r2 + eps || d < (r1 - r2).abs() - eps {
        return Vec::new();
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h = (r1 * r1 - a * a).max(0.0).sqrt();
    let along = unit(sub(c2, c1));
    let base = add(c1, scale(along, a));
    if h == 0.0 {
        return vec![base];
    }
    let across = scale(left(along), h);
    vec![add(base, across), sub(base, across)]
}

/// The curves the center of a circle of `radius` tangent to `t` lies on:
/// lines `radius` to each side of a line, circles `radius` farther from
/// and nearer to a circle's center.
fn center_paths(t: Tangent, radius: f64) -> Vec<Tangent> {
    match t {
        Tangent::Line { at, direction } => {
            let side = scale(left(direction), radius);
            vec![
                Tangent::Line {
                    at: add(at, side),
                    direction,
                },
                Tangent::Line {
                    at: sub(at, side),
                    direction,
                },
            ]
        }
        Tangent::Circle { center, radius: r } => {
            let mut paths = vec![Tangent::Circle {
                center,
                radius: r + radius,
            }];
            if (r - radius).abs() > 1e-12 * (r + radius) {
                paths.push(Tangent::Circle {
                    center,
                    radius: (r - radius).abs(),
                });
            }
            paths
        }
    }
}

fn meet(a: Tangent, b: Tangent) -> Vec<P2> {
    match (a, b) {
        (
            Tangent::Line {
                at: p,
                direction: d,
            },
            Tangent::Line {
                at: q,
                direction: e,
            },
        ) => line_line(p, d, q, e),
        (Tangent::Line { at, direction }, Tangent::Circle { center, radius })
        | (Tangent::Circle { center, radius }, Tangent::Line { at, direction }) => {
            line_circle(at, direction, center, radius)
        }
        (
            Tangent::Circle {
                center: c1,
                radius: r1,
            },
            Tangent::Circle {
                center: c2,
                radius: r2,
            },
        ) => circle_circle(c1, r1, c2, r2),
    }
}

/// The center of the circle of `radius` tangent to `first` and `second`
/// whose points of contact lie nearest the points they were picked at;
/// None when no such circle touches both.
pub(super) fn tangent_tangent_radius(
    first: (Tangent, P2),
    second: (Tangent, P2),
    radius: f64,
) -> Option<P2> {
    let mut best: Option<(f64, P2)> = None;
    for a in center_paths(first.0, radius) {
        for b in center_paths(second.0, radius) {
            for center in meet(a, b) {
                let score =
                    dist(first.0.foot(center), first.1) + dist(second.0.foot(center), second.1);
                if best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, center));
                }
            }
        }
    }
    best.map(|(_, center)| center)
}

#[cfg(test)]
pub(super) mod testing {
    //! A command line typed into, on a new drawing's model space.

    use mitcad_geom2d::geometry::P2;

    use super::super::{CommandLine, Input, Registry, Response};
    use crate::entity::EntityKind;
    use crate::space::{Drafting, SpaceId};

    pub(crate) struct Typist {
        pub(crate) drafting: Drafting,
        pub(crate) line: CommandLine,
    }

    impl Typist {
        pub(crate) fn new() -> Typist {
            Typist {
                drafting: Drafting::new(),
                line: CommandLine::new(Registry::standard()),
            }
        }

        pub(crate) fn input(&mut self, input: Input) -> Response {
            self.line.input(&mut self.drafting, &SpaceId::Model, input)
        }

        /// Types a text and Enter.
        pub(crate) fn typed(&mut self, text: &str) -> Response {
            self.input(Input::Text {
                text: text.to_string(),
                cursor: None,
            })
        }

        /// Types each text in turn; the last response.
        pub(crate) fn typed_all(&mut self, texts: &[&str]) -> Response {
            let mut last = None;
            for t in texts {
                let r = self.typed(t);
                assert!(r.message.is_none(), "“{t}” was refused: {r:?}");
                last = Some(r);
            }
            last.expect("something typed")
        }

        pub(crate) fn enter(&mut self) -> Response {
            self.input(Input::Enter)
        }

        pub(crate) fn click(&mut self, at: P2) -> Response {
            self.input(Input::Point { at })
        }

        /// The model space's entities, in draw order.
        pub(crate) fn kinds(&self) -> Vec<EntityKind> {
            self.drafting.model.iter().map(|e| e.kind.clone()).collect()
        }

        /// The topmost entity of the model space.
        pub(crate) fn last(&self) -> EntityKind {
            self.kinds().pop().expect("an entity drawn")
        }
    }

    pub(crate) fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
    }

    pub(crate) fn near_p(a: P2, b: P2) -> bool {
        near(a[0], b[0]) && near(a[1], b[1])
    }

    /// The prompt of a response.
    pub(crate) fn prompt(r: &Response) -> String {
        r.prompt
            .as_ref()
            .map(|p| p.prompt.clone())
            .unwrap_or_default()
    }

    /// The option ids of a response's prompt.
    pub(crate) fn options(r: &Response) -> Vec<String> {
        r.prompt
            .as_ref()
            .map(|p| p.options.iter().map(|o| o.id.clone()).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use super::testing::{near, near_p};
    use super::*;

    #[test]
    fn a_circle_runs_through_its_three_points() {
        let (c, r) = circle_through([10.0, 0.0], [0.0, 10.0], [-10.0, 0.0]).unwrap();
        assert!(near_p(c, [0.0, 0.0]) && near(r, 10.0), "{c:?} {r}");
        assert!(circle_through([0.0, 0.0], [1.0, 1.0], [2.0, 2.0]).is_none());
    }

    #[test]
    fn bulges_follow_the_arcs() {
        // A half circle counter-clockwise below the chord: bulge 1.
        assert!(near(
            three_point_bulge([0.0, 0.0], [1.0, -1.0], [2.0, 0.0]).unwrap(),
            1.0
        ));
        assert!(near(
            three_point_bulge([0.0, 0.0], [1.0, 1.0], [2.0, 0.0]).unwrap(),
            -1.0
        ));
        assert!(three_point_bulge([0.0, 0.0], [1.0, 0.0], [2.0, 0.0]).is_none());
        // Leaving along x to a point straight above: a half circle.
        assert!(near(tangent_bulge([0.0, 0.0], [1.0, 0.0], [0.0, 2.0]), 1.0));
        // Its end leaves along -x.
        assert!(near_p(
            end_tangent([0.0, 0.0], [0.0, 2.0], 1.0),
            [-1.0, 0.0]
        ));
        assert!(near(included_of(bulge_of(FRAC_PI_2)), FRAC_PI_2));
        // A quarter arc counter-clockwise from (1,0) to (0,1) about 0,0.
        assert!(near_p(
            center_by_angle([1.0, 0.0], [0.0, 1.0], FRAC_PI_2),
            [0.0, 0.0]
        ));
        let (c, r, a, b) = arc_through([1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]).unwrap();
        assert!(near_p(c, [0.0, 0.0]) && near(r, 1.0) && near(a, 0.0) && near(b, PI));
    }

    #[test]
    fn a_circle_tangent_to_two_lines_sits_in_the_picked_corner() {
        let x = Tangent::Line {
            at: [0.0, 0.0],
            direction: [1.0, 0.0],
        };
        let y = Tangent::Line {
            at: [0.0, 0.0],
            direction: [0.0, 1.0],
        };
        let c = tangent_tangent_radius((x, [5.0, 0.0]), (y, [0.0, 5.0]), 2.0).unwrap();
        assert!(near_p(c, [2.0, 2.0]), "{c:?}");
        let c = tangent_tangent_radius((x, [-5.0, 0.0]), (y, [0.0, 5.0]), 2.0).unwrap();
        assert!(near_p(c, [-2.0, 2.0]), "{c:?}");
        // Two circles 10 apart, radius 3 each: a circle of 3 above them
        // touching both from outside.
        let a = Tangent::Circle {
            center: [0.0, 0.0],
            radius: 3.0,
        };
        let b = Tangent::Circle {
            center: [10.0, 0.0],
            radius: 3.0,
        };
        let c = tangent_tangent_radius((a, [3.0, 1.0]), (b, [7.0, 1.0]), 3.0).unwrap();
        assert!(near(dist(c, [0.0, 0.0]), 6.0) && near(dist(c, [10.0, 0.0]), 6.0));
        assert!(c[1] > 0.0, "{c:?}");
        // Too small to reach across.
        assert!(tangent_tangent_radius((a, [3.0, 0.0]), (b, [7.0, 0.0]), 0.5).is_none());
    }
}
