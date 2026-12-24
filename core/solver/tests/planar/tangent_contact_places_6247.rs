// SPDX-License-Identifier: MIT
//! Two more contacts a dimension change keeps (mitcad#6247): an arc slot's
//! end arcs, tangent to its side arcs at shared points, stay between its
//! sides through a large change and back; and a circle that moves along a
//! spline or an ellipse into a valley too tight for it goes on to touch the
//! valley's other side, on its own side of the curve.

use crate::common::*;
use crate::tangent_contact_sides_6145::{assert_on_side, fixed_spline};
use mitcad_solver::Constraint::*;
use mitcad_solver::{EntityId, PointId, System};

/// An arc slot as Three Point Arc Slot and Center Point Arc Slot make it:
/// two sides and a centre line about `c`, an arc about `start` and one
/// about `end` across its ends.
struct ArcSlot {
    c: PointId,
    start: PointId,
    end: PointId,
    /// The outer, inner, start and end arcs and the centre line.
    outer: EntityId,
    inner: EntityId,
    cap_start: EntityId,
    cap_end: EntityId,
    axis: EntityId,
}

/// The slot about the origin, its centre line of radius `big` from the
/// angle `from` to `to`, `2 r` wide.
fn arc_slot(s: &mut System, big: f64, r: f64, from: f64, to: f64) -> ArcSlot {
    let mut at = |radius: f64, a: f64| s.add_point(radius * a.cos(), radius * a.sin());
    let c = at(0.0, 0.0);
    let (start, end) = (at(big, from), at(big, to));
    let (outer_s, outer_e) = (at(big + r, from), at(big + r, to));
    let (inner_s, inner_e) = (at(big - r, from), at(big - r, to));
    let outer = s.add_arc(c, outer_s, outer_e).unwrap();
    let cap_end = s.add_arc(end, outer_e, inner_e).unwrap();
    let inner = s.add_arc(c, inner_s, inner_e).unwrap();
    let cap_start = s.add_arc(start, inner_s, outer_s).unwrap();
    let axis = s.add_arc(c, start, end).unwrap();
    for (side, cap) in [
        (outer, cap_end),
        (outer, cap_start),
        (inner, cap_end),
        (inner, cap_start),
    ] {
        s.add_constraint(Tangent(side, cap)).unwrap();
    }
    ArcSlot {
        c,
        start,
        end,
        outer,
        inner,
        cap_start,
        cap_end,
        axis,
    }
}

/// Both end arcs of radius `r` and midway between the sides, which are
/// `2 r` apart: an end arc that turned about its contact lies beyond a side.
fn assert_slot(s: &System, slot: &ArcSlot, r: f64, what: &str) {
    let (outer, inner) = (s.radius(slot.outer).unwrap(), s.radius(slot.inner).unwrap());
    assert_near(outer - inner, 2.0 * r, &format!("{what}: the width"));
    for (cap, centre) in [(slot.cap_start, slot.start), (slot.cap_end, slot.end)] {
        assert_near(s.radius(cap).unwrap(), r, &format!("{what}: an end arc"));
        assert_near(
            dist(pt(s, slot.c), pt(s, centre)),
            0.5 * (outer + inner),
            &format!("{what}: an end arc's centre"),
        );
    }
}

/// A slot whose width and radius have dimensions, moved from 75 to far away
/// and back: an end arc came out beyond the sides, every constraint met.
#[test]
fn an_arc_slot_moved_far_keeps_its_shape() {
    for (sweep, far) in [(1.2, 450.0), (1.2, 750.0), (2.4, 750.0), (4.0, 750.0)] {
        let mut s = System::new();
        let slot = arc_slot(&mut s, 15.0, 2.0, 0.0, sweep);
        let origin = s.add_point(-60.0, -60.0);
        s.add_constraint(FixPoint(origin)).unwrap();
        for (entity, value) in [(slot.cap_end, 2.0), (slot.axis, 15.0)] {
            s.add_constraint(Radius { entity, value }).unwrap();
        }
        let along = s
            .add_constraint(HorizontalDistance {
                a: origin,
                b: slot.start,
                value: 75.0,
                signed: false,
            })
            .unwrap();
        solve_ok(&mut s);
        for x in [75.0, far, 75.0] {
            s.set_dimension_value(along, x).unwrap();
            solve_ok(&mut s);
            let what = format!("sweep {sweep}, at {x}");
            assert_near(pt(&s, slot.start)[0], x - 60.0, &what);
            assert_slot(&s, &slot, 2.0, &what);
            assert_near(s.radius(slot.outer).unwrap(), 17.0, &what);
        }
    }
}

/// A short, wide slot held at one end, its centre moved from 60 to 120 and
/// back: the sides' radius follows, the width stays.
#[test]
fn an_arc_slot_keeps_its_width_as_its_centre_moves() {
    let mut s = System::new();
    let slot = arc_slot(&mut s, 15.0, 6.0, 0.6, 1.2);
    let origin = s.add_point(-60.0, -60.0);
    s.add_constraint(FixPoint(origin)).unwrap();
    s.add_constraint(FixPoint(slot.start)).unwrap();
    s.add_constraint(Radius {
        entity: slot.cap_end,
        value: 6.0,
    })
    .unwrap();
    let along = s
        .add_constraint(HorizontalDistance {
            a: origin,
            b: slot.c,
            value: 60.0,
            signed: false,
        })
        .unwrap();
    solve_ok(&mut s);
    for x in [60.0, 120.0, 60.0] {
        s.set_dimension_value(along, x).unwrap();
        solve_ok(&mut s);
        let what = format!("at {x}");
        assert_near(pt(&s, slot.c)[0], x - 60.0, &what);
        assert_slot(&s, &slot, 6.0, &what);
    }
}

/// A circle moved along a wavy spline through a valley too tight for it:
/// the change was refused where the circle meets both sides of the valley.
/// It goes on along the other side, never into the spline, and back.
#[test]
fn a_circle_goes_on_through_a_valley_too_tight_for_it() {
    let wave = [
        [0.0, 0.0],
        [20.0, 0.0],
        [30.0, 40.0],
        [45.0, -30.0],
        [60.0, 35.0],
        [75.0, 0.0],
        [100.0, 5.0],
    ];
    for (centre, r, side, to, y, back) in [
        ([47.5, 1.39], 4.0, 1.0, 34.0, 20.397, true),
        ([43.15, -2.66], 2.0, 1.0, 52.0, 6.122, true),
        ([40.3, 8.83], 4.0, 1.0, 52.0, 10.544, false),
        // Under the spline, through a valley open downward.
        ([27.78, 10.5], 5.0, -1.0, 52.0, -8.651, false),
    ] {
        let mut s = System::new();
        let (spline, origin) = fixed_spline(&mut s, &wave);
        let c = s.add_point(centre[0], centre[1]);
        let circle = s.add_circle(c, r).unwrap();
        s.add_constraint(Radius {
            entity: circle,
            value: r,
        })
        .unwrap();
        s.add_constraint(Tangent(circle, spline)).unwrap();
        let x = s
            .add_constraint(HorizontalDistance {
                a: origin,
                b: c,
                value: centre[0],
                signed: false,
            })
            .unwrap();
        solve_ok(&mut s);
        let start = pt(&s, c);
        let what = format!("radius {r}, from {} to {to}", centre[0]);
        let check = |s: &System, at: [f64; 2], what: &str| {
            assert!(dist(pt(s, c), at) < 1e-3, "{what}: {:?}", pt(s, c));
            assert_on_side(s, spline, c, r, side, what);
            let nearest = (0..=4000)
                .map(|i| s.spline_point(spline, f64::from(i) / 4000.0).unwrap())
                .map(|p| dist(p, pt(s, c)))
                .fold(f64::INFINITY, f64::min);
            assert!(nearest > r - 1e-5, "{what}: the spline {nearest} away");
        };
        s.set_dimension_value(x, to).unwrap();
        solve_ok(&mut s);
        check(&s, [to, y], &what);
        if back {
            s.set_dimension_value(x, centre[0]).unwrap();
            solve_ok(&mut s);
            check(&s, start, &format!("{what} and back"));
        }
    }
}

/// The same at the end of an ellipse, too tight for a circle of radius 3
/// inside it: moved down past the long axis, the circle comes to touch the
/// ellipse's lower side.
#[test]
fn a_circle_goes_on_past_the_tight_end_of_an_ellipse() {
    let (major, minor) = (20.0, 6.0);
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    let m = s.add_point(major, 0.0);
    let ellipse = s.add_ellipse(o, m, minor).unwrap();
    s.add_constraint(FixEntity(ellipse)).unwrap();
    let below = s.add_point(0.0, -50.0);
    s.add_constraint(FixPoint(below)).unwrap();
    let c = s.add_point(16.11, 0.25);
    let circle = s.add_circle(c, 3.0).unwrap();
    s.add_constraint(Radius {
        entity: circle,
        value: 3.0,
    })
    .unwrap();
    s.add_constraint(Tangent(circle, ellipse)).unwrap();
    let height = s
        .add_constraint(VerticalDistance {
            a: below,
            b: c,
            value: 50.25,
            signed: false,
        })
        .unwrap();
    solve_ok(&mut s);
    s.set_dimension_value(height, 49.0).unwrap();
    solve_ok(&mut s);
    let now = pt(&s, c);
    assert!(dist(now, [14.399, -1.0]) < 1e-3, "the centre at {now:?}");
    // Inside, and touching below the long axis only.
    let nearest = (0..36000)
        .map(|i| f64::from(i).to_radians() / 100.0)
        .map(|t| [major * t.cos(), minor * t.sin()])
        .min_by(|a, b| dist(*a, now).total_cmp(&dist(*b, now)))
        .unwrap();
    assert!((dist(nearest, now) - 3.0).abs() < 1e-5, "{nearest:?}");
    assert!(nearest[1] < 0.0, "touches below: {nearest:?}");
}
