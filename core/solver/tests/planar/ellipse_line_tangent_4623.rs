// SPDX-License-Identifier: MIT
//! Tangent between a line and a full ellipse (mitcad#4623, cloud report
//! #1819), in either order. With an end of the line held on the ellipse
//! by a point on curve, the line is square to the ellipse's normal at that
//! end, one degree of freedom less, also after the ellipse's radii change
//! and the line is dragged. Without a shared point the line touches the
//! ellipse at a contact parameter of the constraint's own, started at the
//! nearer of the two places where the ellipse runs along the line: the
//! line keeps the side of the ellipse it is on while the ellipse changes
//! and the line is dragged. To 1e-6, on a tilted ellipse.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{ConstraintId, DragGoal, EntityId, PointId, System};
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

    /// The unit tangent at `t`.
    fn tangent(&self, t: f64) -> [f64; 2] {
        let m = self.minor();
        let d = [
            -self.a[0] * t.sin() + m[0] * t.cos(),
            -self.a[1] * t.sin() + m[1] * t.cos(),
        ];
        let n = d[0].hypot(d[1]);
        [d[0] / n, d[1] / n]
    }

    /// The outward normal at `t` (the tangent turned right).
    fn normal(&self, t: f64) -> [f64; 2] {
        let d = self.tangent(t);
        [d[1], -d[0]]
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
}

/// How a line lies against an ellipse.
struct Contact {
    /// The distance between the line and the ellipse's nearer side: 0
    /// when the line touches it.
    gap: f64,
    /// The side of the line (left +1, right -1 of its direction) the
    /// ellipse's centre is on.
    side: f64,
    /// The ellipse's parameter on its side nearer to the line.
    t: f64,
}

/// The line `l` against the ellipse `e`: the ellipse's signed distance
/// from the line is `n.(c - p) + (n.A) cos t + (n.B) sin t`, least and
/// greatest at `atan2(n.B, n.A)` and half a turn on.
fn contact(s: &System, e: EntityId, l: EntityId) -> Contact {
    let o = Oval::of(s, e);
    let (p, q) = ends(s, l);
    let len = dist(p, q);
    let n = [-(q[1] - p[1]) / len, (q[0] - p[0]) / len];
    let m = o.minor();
    let dot = |v: [f64; 2]| n[0] * v[0] + n[1] * v[1];
    let (na, nb) = (dot(o.a), dot(m));
    let amp = na.hypot(nb);
    let dc = dot([o.c[0] - p[0], o.c[1] - p[1]]);
    let far = nb.atan2(na);
    if dc > 0.0 {
        Contact {
            gap: (dc - amp).abs(),
            side: 1.0,
            t: wrap(far + PI),
        }
    } else {
        Contact {
            gap: (dc + amp).abs(),
            side: -1.0,
            t: far,
        }
    }
}

fn wrap(t: f64) -> f64 {
    (t + PI).rem_euclid(2.0 * PI) - PI
}

fn turned(v: [f64; 2], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// The tilted ellipse: centre at the origin, major radius 20 at 30
/// degrees, minor radius 10; its centre and major point fixed, its minor
/// radius held by a dimension (returned) so that it can change.
fn tilted_ellipse(s: &mut System) -> (EntityId, ConstraintId) {
    let c = s.add_point(0.0, 0.0);
    let (sin, cos) = (PI / 6.0).sin_cos();
    let major = s.add_point(20.0 * cos, 20.0 * sin);
    let e = s.add_ellipse(c, major, 10.0).unwrap();
    s.add_constraint(FixPoint(c)).unwrap();
    s.add_constraint(FixPoint(major)).unwrap();
    let minor = s
        .add_constraint(MinorRadius {
            ellipse: e,
            value: 10.0,
        })
        .unwrap();
    (e, minor)
}

/// A line 16 long by the ellipse's point at `t0`, `off` out along its
/// normal there (inside when negative), turned `turn` from its tangent.
fn line_near(
    s: &mut System,
    e: EntityId,
    t0: f64,
    off: f64,
    turn: f64,
) -> (EntityId, [PointId; 2]) {
    let o = Oval::of(s, e);
    let (p, n) = (o.at(t0), o.normal(t0));
    let d = turned(o.tangent(t0), turn);
    let m = [p[0] + off * n[0], p[1] + off * n[1]];
    let p1 = s.add_point(m[0] - 8.0 * d[0], m[1] - 8.0 * d[1]);
    let p2 = s.add_point(m[0] + 8.0 * d[0], m[1] + 8.0 * d[1]);
    (s.add_line(p1, p2).unwrap(), [p1, p2])
}

/// The line touches the ellipse on the side it was on, near the
/// parameter `t` (within `within`); returns the contact's parameter.
fn assert_touching(
    s: &System,
    e: EntityId,
    l: EntityId,
    side: f64,
    (t, within): (f64, f64),
    what: &str,
) -> f64 {
    let k = contact(s, e, l);
    assert!(k.gap < EPS, "{what}: the line is {} off the ellipse", k.gap);
    assert_eq!(k.side, side, "{what}: the line went over to the other side");
    assert!(
        wrap(k.t - t).abs() < within,
        "{what}: the contact jumped from {t} to {}",
        k.t
    );
    k.t
}

#[test]
fn a_line_by_a_tilted_ellipse_comes_to_touch_it_in_either_order() {
    // Outside the rim and turned 10 degrees, and crossing it 1.5 deep and
    // turned the other way: each touches at the nearer side.
    for (off, turn) in [(3.0, 10f64.to_radians()), (-1.5, -8f64.to_radians())] {
        for line_first in [true, false] {
            let mut s = System::new();
            let (e, _) = tilted_ellipse(&mut s);
            let t0 = 2.0;
            let (l, _) = line_near(&mut s, e, t0, off, turn);
            // The nearer side and where the ellipse runs along the line there.
            let Contact {
                side, t: nearer, ..
            } = contact(&s, e, l);
            let free = s.analyze().dof;
            let pair = if line_first {
                Tangent(l, e)
            } else {
                Tangent(e, l)
            };
            s.add_constraint(pair).unwrap();
            solve_ok(&mut s);
            let what = format!("off {off}, line first {line_first}");
            assert_touching(&s, e, l, side, (nearer, 0.5), &what);
            let an = s.analyze();
            assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
            assert_eq!(an.dof, free - 1, "{what}: one degree of freedom less");
            assert_eq!(an.dof, 3, "{what}: the line slides and turns along it");
        }
    }
}

#[test]
fn the_line_keeps_its_side_as_the_ellipse_changes_and_the_line_is_dragged() {
    let mut s = System::new();
    let (e, minor) = tilted_ellipse(&mut s);
    let t0 = 1.2;
    let (l, [p1, p2]) = line_near(&mut s, e, t0, 2.0, 0.2);
    s.add_constraint(Length {
        line: l,
        value: 16.0,
    })
    .unwrap();
    let Contact {
        side, t: nearer, ..
    } = contact(&s, e, l);
    s.add_constraint(Tangent(l, e)).unwrap();
    solve_ok(&mut s);
    let mut t = assert_touching(&s, e, l, side, (nearer, 0.5), "first solve");
    assert_eq!(s.analyze().dof, 2, "the line slides and turns along it");

    // The ellipse's minor radius grows past and shrinks below the line.
    for value in [14.0, 6.0, 10.0] {
        s.set_dimension_value(minor, value).unwrap();
        solve_ok(&mut s);
        t = assert_touching(&s, e, l, side, (t, 1.0), &format!("minor radius {value}"));
        assert_near(line_len(&s, l), 16.0, "length");
    }

    // Each end dragged, also towards the ellipse's inside.
    let c = Oval::of(&s, e).c;
    for (point, step) in [(p1, 0.2), (p2, -0.15), (p1, 0.3)] {
        let here = pt(&s, point);
        let target = [
            here[0] + step * (c[0] - here[0]) + 1.0,
            here[1] + step * (c[1] - here[1]) - 0.5,
        ];
        let r = s.drag(&[DragGoal::Point { point, target }], &opts());
        assert!(r.is_ok(), "{r:?}");
        solve_ok(&mut s);
        t = assert_touching(&s, e, l, side, (t, 1.0), "dragged");
        assert_near(line_len(&s, l), 16.0, "length");
    }
    let an = s.analyze();
    assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
}

/// The reporter's ellipse: centre fixed at the origin, its major point
/// straight below it (major radius 10), minor radius 12 across. Returns
/// the ellipse and the two radius dimensions.
fn reported_ellipse(s: &mut System) -> (EntityId, ConstraintId, ConstraintId) {
    let c = s.add_point(0.0, 0.0);
    let major = s.add_point(0.0, -10.0);
    let e = s.add_ellipse(c, major, 12.0).unwrap();
    s.add_constraint(FixPoint(c)).unwrap();
    s.add_constraint(VerticalPoints(c, major)).unwrap();
    let big = s
        .add_constraint(MajorRadius {
            ellipse: e,
            value: 10.0,
        })
        .unwrap();
    let small = s
        .add_constraint(MinorRadius {
            ellipse: e,
            value: 12.0,
        })
        .unwrap();
    (e, big, small)
}

/// The line `far end` - `end` is square to the ellipse's normal at `end`,
/// which is on the ellipse.
fn assert_tangent_at(s: &System, e: EntityId, [far, end]: [PointId; 2], what: &str) {
    let o = Oval::of(s, e);
    let (p, q) = (pt(s, far), pt(s, end));
    let (t, off) = o.param(q);
    assert!(
        off.abs() < EPS,
        "{what}: the end is off the ellipse by {off}"
    );
    let n = o.normal(t);
    let u = [p[0] - q[0], p[1] - q[1]];
    let cos = (n[0] * u[0] + n[1] * u[1]) / u[0].hypot(u[1]);
    assert!(
        cos.abs() < EPS,
        "{what}: the line is off the tangent, cos {cos}"
    );
}

#[test]
fn a_line_ending_on_the_ellipse_stays_tangent_at_that_end() {
    for line_first in [true, false] {
        let mut s = System::new();
        let (e, big, small) = reported_ellipse(&mut s);
        // The report's line, its end held on the ellipse.
        let far = s.add_point(8.334909099710439, 16.051941317684335);
        let end = s.add_point(-6.026860235510943, 8.647292274560789);
        let l = s.add_line(far, end).unwrap();
        s.add_constraint(PointOnCurve(end, e)).unwrap();
        solve_ok(&mut s);
        assert_eq!(s.analyze().dof, 3, "the line, its end on the ellipse");
        let pair = if line_first {
            Tangent(l, e)
        } else {
            Tangent(e, l)
        };
        s.add_constraint(pair).unwrap();
        solve_ok(&mut s);
        let what = if line_first {
            "line first"
        } else {
            "ellipse first"
        };
        assert_tangent_at(&s, e, [far, end], what);
        let an = s.analyze();
        assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
        // The end slides along the ellipse, the far end along the tangent.
        assert_eq!(an.dof, 2, "{what}: one degree of freedom less");

        s.set_dimension_value(small, 15.0).unwrap();
        solve_ok(&mut s);
        assert_tangent_at(&s, e, [far, end], "minor radius 15");
        s.set_dimension_value(big, 14.0).unwrap();
        solve_ok(&mut s);
        assert_tangent_at(&s, e, [far, end], "major radius 14");
        let here = pt(&s, far);
        let target = [here[0] + 3.0, here[1] - 1.0];
        let r = s.drag(&[DragGoal::Point { point: far, target }], &opts());
        assert!(r.is_ok(), "{r:?}");
        solve_ok(&mut s);
        assert_tangent_at(&s, e, [far, end], "dragged");
        let an = s.analyze();
        assert!(an.redundant.is_empty() && an.conflicts.is_empty(), "{an:?}");
        assert_eq!(an.dof, 2);
    }
}

#[test]
fn an_elliptical_arc_still_takes_a_line_only_at_its_ends() {
    // Unchanged by mitcad#4623: only the full ellipse touches a line
    // anywhere.
    let mut s = System::new();
    let c = s.add_point(0.0, 0.0);
    let major = s.add_point(10.0, 0.0);
    let start = s.add_point(10.0, 0.0);
    let end = s.add_point(0.0, 5.0);
    let arc = s.add_elliptical_arc(c, major, 5.0, start, end).unwrap();
    let (a, b) = (s.add_point(-3.0, 6.0), s.add_point(3.0, 6.5));
    let line = s.add_line(a, b).unwrap();
    assert!(s.add_constraint(Tangent(line, arc)).is_err());
    assert!(s.add_constraint(Tangent(arc, line)).is_err());
}
