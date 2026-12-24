// SPDX-License-Identifier: MIT
//! Tangent between an ellipse (or an elliptical arc) and a circle or arc
//! (mitcad#3235): taken in either order; at a point on both curves (the
//! arc's start held on the ellipse, a shared end) the arc's radius there
//! runs along the ellipse's normal, elsewhere the circle touches the
//! ellipse at a contact the solve moves along it; one degree of freedom
//! less, to 1e-6, also on a tilted ellipse and after edits.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{DragGoal, EntityId, Error, PointId, System};
use std::f64::consts::PI;

/// An ellipse as it is now: centre, major semi-axis, minor radius.
struct Oval {
    c: [f64; 2],
    a: [f64; 2],
    b: f64,
}

impl Oval {
    fn of(s: &System, e: EntityId) -> Oval {
        let p = s.entity_points(e).expect("ellipse");
        let (c, a) = (pt(s, p[0]), pt(s, p[1]));
        Oval {
            c,
            a: [a[0] - c[0], a[1] - c[1]],
            b: s.minor_radius(e).expect("minor radius"),
        }
    }

    /// The minor semi-axis: the major one turned left, `b` long.
    fn minor(&self) -> [f64; 2] {
        let k = self.b / self.a[0].hypot(self.a[1]);
        [-self.a[1] * k, self.a[0] * k]
    }

    fn at(&self, t: f64) -> [f64; 2] {
        let m = self.minor();
        [
            self.c[0] + self.a[0] * t.cos() + m[0] * t.sin(),
            self.c[1] + self.a[1] * t.cos() + m[1] * t.sin(),
        ]
    }

    /// The tangent direction `E'(t)`.
    fn d1(&self, t: f64) -> [f64; 2] {
        let m = self.minor();
        [
            -self.a[0] * t.sin() + m[0] * t.cos(),
            -self.a[1] * t.sin() + m[1] * t.cos(),
        ]
    }

    /// The outward normal at `t` (the tangent turned right).
    fn normal(&self, t: f64) -> [f64; 2] {
        let d = self.d1(t);
        let n = d[0].hypot(d[1]);
        [d[1] / n, -d[0] / n]
    }

    /// The parameter of a point and how far it is off the ellipse (in
    /// units of its implicit equation: 0 on it).
    fn param(&self, p: [f64; 2]) -> (f64, f64) {
        let big = self.a[0].hypot(self.a[1]);
        let u = [self.a[0] / big, self.a[1] / big];
        let d = [p[0] - self.c[0], p[1] - self.c[1]];
        let x = (d[0] * u[0] + d[1] * u[1]) / big;
        let y = (-d[0] * u[1] + d[1] * u[0]) / self.b;
        (y.atan2(x), x * x + y * y - 1.0)
    }

    /// The least distance from `p` to the ellipse and its parameter: a
    /// dense sampling refined by a golden-section search.
    fn nearest(&self, p: [f64; 2]) -> (f64, f64) {
        let f = |t: f64| dist(self.at(t), p);
        let n = 7200;
        let step = 2.0 * PI / n as f64;
        let mut best = (f64::INFINITY, 0.0);
        for i in 0..n {
            let t = step * i as f64;
            if f(t) < best.0 {
                best = (f(t), t);
            }
        }
        const G: f64 = 0.618_033_988_749_894_9;
        let (mut lo, mut hi) = (best.1 - step, best.1 + step);
        for _ in 0..200 {
            let (x1, x2) = (hi - G * (hi - lo), lo + G * (hi - lo));
            if f(x1) < f(x2) {
                hi = x2;
            } else {
                lo = x1;
            }
        }
        let t = 0.5 * (lo + hi);
        (f(t), t)
    }
}

/// The cosine of the angle between the ellipse's tangent at `p` (a point
/// on it) and the direction from `p` to `centre`: 0 when the radius of a
/// circle about `centre` through `p` is square to the ellipse there.
fn off_normal(o: &Oval, p: [f64; 2], centre: [f64; 2]) -> f64 {
    let (t, _) = o.param(p);
    let d = o.d1(t);
    let r = [centre[0] - p[0], centre[1] - p[1]];
    (d[0] * r[0] + d[1] * r[1]) / (d[0].hypot(d[1]) * r[0].hypot(r[1]))
}

fn turned(v: [f64; 2], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// The tilted ellipse of the report, fixed: centre at the origin, major
/// radius 20 at 30 degrees, minor radius 10.
fn tilted_ellipse(s: &mut System) -> EntityId {
    let c = s.add_point(0.0, 0.0);
    let (sin, cos) = (PI / 6.0).sin_cos();
    let major = s.add_point(20.0 * cos, 20.0 * sin);
    let e = s.add_ellipse(c, major, 10.0).unwrap();
    s.add_constraint(FixEntity(e)).unwrap();
    e
}

/// The report's arc: starting on the ellipse at the parameter 1, its
/// start held there by a point on curve, its centre 8 away but 25 degrees
/// off the ellipse's normal; it turns 100 degrees counter-clockwise.
/// Returns the arc and its centre, start and end.
fn arc_on_ellipse(s: &mut System, e: EntityId) -> (EntityId, [PointId; 3]) {
    let o = Oval::of(s, e);
    let start = o.at(1.0);
    let dir = turned(o.normal(1.0), 25f64.to_radians());
    let centre = [start[0] + 8.0 * dir[0], start[1] + 8.0 * dir[1]];
    let back = turned(
        [start[0] - centre[0], start[1] - centre[1]],
        100f64.to_radians(),
    );
    let end = [centre[0] + back[0], centre[1] + back[1]];
    let c = s.add_point(centre[0], centre[1]);
    let st = s.add_point(start[0], start[1]);
    let en = s.add_point(end[0], end[1]);
    let arc = s.add_arc(c, st, en).unwrap();
    s.add_constraint(PointOnCurve(st, e)).unwrap();
    (arc, [c, st, en])
}

/// The arc touches the ellipse at its start: on the ellipse, its radius
/// there along the ellipse's normal, its ends equally far from its centre.
fn assert_touches_at_start(s: &System, e: EntityId, [c, st, en]: [PointId; 3], what: &str) {
    let o = Oval::of(s, e);
    let (centre, start, end) = (pt(s, c), pt(s, st), pt(s, en));
    let (_, off) = o.param(start);
    assert!(off.abs() < EPS, "{what}: start off the ellipse by {off}");
    let cos = off_normal(&o, start, centre);
    assert!(cos.abs() < EPS, "{what}: radius off the normal, cos {cos}");
    assert_near(dist(centre, start), dist(centre, end), what);
}

#[test]
fn an_arc_starting_on_a_tilted_ellipse_takes_tangent_in_either_order() {
    for arc_first in [true, false] {
        let mut s = System::new();
        let e = tilted_ellipse(&mut s);
        let (arc, pts) = arc_on_ellipse(&mut s, e);
        let free = s.analyze().dof;
        let pair = if arc_first {
            Tangent(arc, e)
        } else {
            Tangent(e, arc)
        };
        s.add_constraint(pair).unwrap();
        solve_ok(&mut s);
        let what = if arc_first {
            "arc first"
        } else {
            "ellipse first"
        };
        assert_touches_at_start(&s, e, pts, what);
        let an = s.analyze();
        assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
        assert_eq!(an.dof, free - 1, "{what}: one degree of freedom less");
    }
}

#[test]
fn the_arc_stays_tangent_at_its_start_when_the_sketch_is_edited() {
    let mut s = System::new();
    let e = tilted_ellipse(&mut s);
    let (arc, pts) = arc_on_ellipse(&mut s, e);
    let [c, st, _] = pts;
    // The contact chosen at the arc's start, as Tangent picked there.
    s.add_constraint(TangentAt {
        a: arc,
        b: e,
        at: st,
    })
    .unwrap();
    let radius = s
        .add_constraint(Radius {
            entity: arc,
            value: 8.0,
        })
        .unwrap();
    solve_ok(&mut s);
    assert_touches_at_start(&s, e, pts, "first solve");
    assert_near(s.radius(arc).unwrap(), 8.0, "radius");

    // A larger radius: still tangent where the arc starts.
    s.set_dimension_value(radius, 12.0).unwrap();
    solve_ok(&mut s);
    assert_touches_at_start(&s, e, pts, "radius 12");
    assert_near(s.radius(arc).unwrap(), 12.0, "radius");

    // Dragging the centre slides the start along the ellipse, tangent.
    let target = [pt(&s, c)[0] + 3.0, pt(&s, c)[1] - 4.0];
    let r = s.drag(&[DragGoal::Point { point: c, target }], &opts());
    assert!(r.is_ok(), "{r:?}");
    solve_ok(&mut s);
    assert_touches_at_start(&s, e, pts, "dragged");
    assert_near(s.radius(arc).unwrap(), 12.0, "radius");
    let an = s.analyze();
    assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
}

#[test]
fn a_circle_off_a_tilted_ellipse_comes_to_touch_it() {
    // The centre `off` along the outward normal at the parameter 2: a
    // circle 2 short of touching from outside, and one 2 too far in.
    for (outside, off, r) in [(true, 6.0, 4.0), (false, -5.0, 3.0)] {
        let mut s = System::new();
        let e = tilted_ellipse(&mut s);
        let o = Oval::of(&s, e);
        let (t0, n) = (2.0, o.normal(2.0));
        let p = o.at(t0);
        let c = s.add_point(p[0] + off * n[0], p[1] + off * n[1]);
        let circle = s.add_circle(c, r).unwrap();
        let radius = s
            .add_constraint(Radius {
                entity: circle,
                value: r,
            })
            .unwrap();
        s.add_constraint(Tangent(circle, e)).unwrap();
        solve_ok(&mut s);
        let what = if outside { "outside" } else { "inside" };
        let check = |s: &System, r: f64, step: &str| {
            let o = Oval::of(s, e);
            let centre = pt(s, c);
            let (d, t) = o.nearest(centre);
            assert!(
                (d - r).abs() < EPS,
                "{what}, {step}: nearest {d}, radius {r}"
            );
            let (_, beyond) = o.param(centre);
            assert_eq!(beyond > 0.0, outside, "{what}, {step}: on its side");
            t
        };
        let t = check(&s, r, "first solve");
        assert!(
            (t - t0).abs() < 0.2,
            "{what}: touches near where it was, {t}"
        );
        // The circle and the fixed ellipse: the centre slides along the
        // ellipse, the rest is held (the contact parameter adds nothing).
        let an = s.analyze();
        assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
        assert_eq!(an.dof, 1, "{what}: one degree of freedom left");

        let bigger = if outside { 7.0 } else { 4.0 };
        s.set_dimension_value(radius, bigger).unwrap();
        solve_ok(&mut s);
        check(&s, bigger, "larger radius");

        let here = pt(&s, c);
        let target = [here[0] + 1.0, here[1] + 1.5];
        let res = s.drag(&[DragGoal::Point { point: c, target }], &opts());
        assert!(res.is_ok(), "{res:?}");
        solve_ok(&mut s);
        check(&s, bigger, "dragged");
    }
}

#[test]
fn an_arc_joined_to_an_elliptical_arc_is_tangent_where_they_meet() {
    let mut s = System::new();
    // A quarter of the ellipse about the origin, semi-axes 12 along x and
    // 6, from (12, 0) to (0, 6): its normal at (0, 6) is vertical.
    let c = s.add_point(0.0, 0.0);
    let major = s.add_point(12.0, 0.0);
    let start = s.add_point(12.0, 0.0);
    let end = s.add_point(0.0, 6.0);
    let quarter = s.add_elliptical_arc(c, major, 6.0, start, end).unwrap();
    s.add_constraint(FixEntity(quarter)).unwrap();
    // An arc from the quarter's end, its centre off the vertical there.
    let centre = s.add_point(-2.0, 2.0);
    let far = s.add_point(-6.0, 4.0);
    let arc = s.add_arc(centre, end, far).unwrap();
    let free = s.analyze().dof;
    s.add_constraint(Tangent(quarter, arc)).unwrap();
    solve_ok(&mut s);
    let m = pt(&s, centre);
    assert!(m[0].abs() < EPS, "the centre on the normal, {m:?}");
    assert!(
        dist(pt(&s, end), [0.0, 6.0]) < 1e-9,
        "the quarter stays fixed"
    );
    let an = s.analyze();
    assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
    assert_eq!(an.dof, free - 1);
}

// A line touches a full ellipse too since mitcad#4623
// (ellipse_line_tangent_4623); another ellipse or a spline is still refused.
#[test]
fn an_ellipse_is_tangent_only_to_a_line_a_circle_or_an_arc() {
    let mut s = System::new();
    let e = tilted_ellipse(&mut s);
    let c2 = s.add_point(50.0, 0.0);
    let m2 = s.add_point(60.0, 0.0);
    let other = s.add_ellipse(c2, m2, 4.0).unwrap();
    let ctrl = [
        s.add_point(30.0, 10.0),
        s.add_point(33.0, 14.0),
        s.add_point(36.0, 11.0),
        s.add_point(40.0, 15.0),
    ];
    let spline = s.add_bspline(3, &ctrl, None, None).unwrap();
    for pair in [Tangent(e, other), Tangent(spline, e)] {
        assert!(
            matches!(s.add_constraint(pair.clone()), Err(Error::Unsupported(_))),
            "{pair:?} refused"
        );
    }
}

/// The end of an ellipse's own major axis is on the ellipse without a point
/// on curve (mitcad#6135): an arc that starts at that very point takes the
/// tangent there, one degree of freedom less and nothing redundant.
#[test]
fn an_arc_starting_at_the_major_axis_end_touches_the_ellipse_there() {
    for chosen in [true, false] {
        let what = if chosen { "tangent at" } else { "tangent" };
        let mut s = System::new();
        let c = s.add_point(0.0, 0.0);
        let (sin, cos) = (PI / 6.0).sin_cos();
        let major = s.add_point(20.0 * cos, 20.0 * sin);
        let e = s.add_ellipse(c, major, 10.0).unwrap();
        // The arc's centre 8 away, 25 degrees off the ellipse's normal.
        let o = Oval::of(&s, e);
        let start = o.at(0.0);
        let dir = turned(o.normal(0.0), 25f64.to_radians());
        let centre = [start[0] + 8.0 * dir[0], start[1] + 8.0 * dir[1]];
        let back = turned(
            [start[0] - centre[0], start[1] - centre[1]],
            100f64.to_radians(),
        );
        let centre_point = s.add_point(centre[0], centre[1]);
        let end = s.add_point(centre[0] + back[0], centre[1] + back[1]);
        let arc = s.add_arc(centre_point, major, end).unwrap();
        let free = s.analyze().dof;
        s.add_constraint(if chosen {
            TangentAt {
                a: e,
                b: arc,
                at: major,
            }
        } else {
            Tangent(e, arc)
        })
        .unwrap();
        solve_ok(&mut s);
        assert_touches_at_start(&s, e, [centre_point, major, end], what);
        let an = s.analyze();
        assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
        assert_eq!(an.dof, free - 1, "{what}: one degree of freedom less");
    }
}
