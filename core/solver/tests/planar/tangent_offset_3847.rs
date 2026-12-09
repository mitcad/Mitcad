// SPDX-License-Identifier: MIT
//! Circles tangent to the offset of a curve (mitcad#3847): the circle's
//! centre on the offset by `left + side r`, `c = S(t) + (left + side r)
//! n(t)`, with the contact `t` free in a range, following the curve and the
//! radius as they change; a contact the range or fixes cannot reach does not
//! solve.

use mitcad_solver::Constraint::*;
use mitcad_solver::{EntityId, OffsetAt, SolveOptions, System};

/// The smallest distance from `p` to the spline (dense sampling).
fn distance_to_spline(s: &System, e: EntityId, p: [f64; 2]) -> f64 {
    let mut best = f64::INFINITY;
    for k in 0..=20000 {
        let q = s.spline_point(e, k as f64 / 20000.0).unwrap();
        best = best.min((q[0] - p[0]).hypot(q[1] - p[1]));
    }
    best
}

/// A gentle wave through five control points, all fixed.
fn wave(s: &mut System) -> (Vec<mitcad_solver::PointId>, EntityId) {
    let at = [
        [0.0, 0.0],
        [10.0, 4.0],
        [20.0, -2.0],
        [30.0, 4.0],
        [40.0, 0.0],
    ];
    let ctrl: Vec<_> = at.iter().map(|p| s.add_point(p[0], p[1])).collect();
    let e = s.add_bspline(3, &ctrl, None, None).unwrap();
    for c in &ctrl {
        s.add_constraint(FixPoint(*c)).unwrap();
    }
    (ctrl, e)
}

#[test]
fn a_circle_touches_a_spline_offset_on_either_side() {
    // The offset by 1 to the spline's left (above it); one circle beyond
    // it, one between it and the spline.
    for (start, side, radius) in [([20.0, 4.5], 1.0, 1.0), ([20.0, 0.6], -1.0, 0.4)] {
        let mut s = System::new();
        let (ctrl, e) = wave(&mut s);
        let centre = s.add_point(start[0], start[1]);
        let circle = s.add_circle(centre, radius).unwrap();
        s.add_constraint(Radius {
            entity: circle,
            value: radius,
        })
        .unwrap();
        s.add_constraint(TangentToOffset {
            circle,
            curve: e,
            left: 1.0,
            side,
            at: OffsetAt::Along {
                t: 0.5,
                range: Some((0.0, 1.0)),
            },
        })
        .unwrap();
        let r = s.solve(&SolveOptions::default());
        assert!(r.is_ok(), "{r:?}");
        let c = s.point(centre).unwrap();
        let gap = distance_to_spline(&s, e, c);
        assert!((gap - (1.0 + side * radius)).abs() < 1e-5, "{c:?}: {gap}");
        // The circle slides along the offset only.
        assert_eq!(s.analyze().dof, 1);
        // The spline changes: the circle follows.
        s.set_point(ctrl[2], [20.0, -3.0]).unwrap();
        let r = s.solve(&SolveOptions::default());
        assert!(r.is_ok(), "{r:?}");
        let c = s.point(centre).unwrap();
        let gap = distance_to_spline(&s, e, c);
        assert!((gap - (1.0 + side * radius)).abs() < 1e-5, "{c:?}: {gap}");
    }
}

#[test]
fn a_fixed_circle_out_of_reach_does_not_solve() {
    let mut s = System::new();
    let (_, e) = wave(&mut s);
    let centre = s.add_point(20.0, 30.0);
    let circle = s.add_circle(centre, 1.0).unwrap();
    s.add_constraint(FixEntity(circle)).unwrap();
    s.add_constraint(TangentToOffset {
        circle,
        curve: e,
        left: 1.0,
        side: 1.0,
        at: OffsetAt::Along {
            t: 0.5,
            range: Some((0.4, 0.6)),
        },
    })
    .unwrap();
    let r = s.solve(&SolveOptions::default());
    assert!(!r.is_ok(), "{r:?}");
}

#[test]
fn a_side_other_than_one_or_minus_one_is_refused() {
    let mut s = System::new();
    let (_, e) = wave(&mut s);
    let centre = s.add_point(20.0, 3.0);
    let circle = s.add_circle(centre, 1.0).unwrap();
    let error = s.add_constraint(TangentToOffset {
        circle,
        curve: e,
        left: 1.0,
        side: 0.5,
        at: OffsetAt::Along {
            t: 0.5,
            range: None,
        },
    });
    assert!(error.is_err());
}
