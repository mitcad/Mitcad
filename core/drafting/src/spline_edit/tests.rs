// SPDX-License-Identifier: MIT
//! Edit Spline's work (mitcad#5220): each change of the fit data and of
//! the control data, the shape kept where it must be (points of the old
//! and the new curve within 0.000 001 of the drawing's unit), the fit
//! points' grips, transforms of the fit data and the DXF round trip of
//! every change.

use mitcad_geom2d::geometry::{Curve2, P2};

use super::*;
use crate::dxf::{DxfVersion, WriteOptions, read, write_bytes};
use crate::entity::{Common, Line};
use crate::grips::{GripKind, grips, stretch};
use crate::outline::spline_curve;
use crate::transform::Similarity;

/// How near a point of one curve is to the other where the shape is kept.
const KEPT: f64 = 1e-6;

fn fit_spline(points: &[P2]) -> Spline {
    let mut s = Spline {
        fit: points.to_vec(),
        ..Default::default()
    };
    refit(&mut s).unwrap();
    s
}

/// Four points of a wave.
fn wave() -> Spline {
    fit_spline(&[[0.0, 0.0], [10.0, 8.0], [20.0, -4.0], [30.0, 5.0]])
}

/// A cubic spline of six control points, no fit data.
fn control_spline() -> Spline {
    let control = vec![
        [0.0, 0.0],
        [5.0, 10.0],
        [12.0, 12.0],
        [18.0, -3.0],
        [26.0, 4.0],
        [30.0, 0.0],
    ];
    Spline {
        degree: 3,
        knots: clamped_uniform_knots(control.len(), 3),
        control,
        ..Default::default()
    }
}

fn curve(s: &Spline) -> Curve2 {
    spline_curve(s.degree, &s.knots, &s.control, &s.weights).expect("a curve")
}

/// Points along a spline: 200 steps of its domain.
fn samples(s: &Spline) -> Vec<P2> {
    let c = curve(s);
    let (lo, hi) = c.domain();
    (0..=200)
        .map(|i| c.point(lo + (hi - lo) * f64::from(i) / 200.0))
        .collect()
}

/// How far a point is from a spline.
fn off(s: &Spline, p: P2) -> f64 {
    curve(s).closest(p).1
}

/// Every point of each curve is on the other within `KEPT`.
fn assert_same_shape(a: &Spline, b: &Spline) {
    for p in samples(a) {
        assert!(
            off(b, p) <= KEPT,
            "{p:?} is {} off the new curve",
            off(b, p)
        );
    }
    for p in samples(b) {
        assert!(
            off(a, p) <= KEPT,
            "{p:?} is {} off the old curve",
            off(a, p)
        );
    }
}

fn assert_through_fit_points(s: &Spline) {
    for p in &s.fit {
        assert!(off(s, *p) <= 1e-9, "{p:?} is {} off the spline", off(s, *p));
    }
}

fn near(a: P2, b: P2, tol: f64) -> bool {
    dist(a, b) <= tol
}

fn unit_of(v: P2) -> P2 {
    let l = v[0].hypot(v[1]);
    [v[0] / l, v[1] / l]
}

#[test]
fn a_fit_spline_runs_through_its_points_free_of_bend_at_its_ends() {
    let s = wave();
    assert_eq!(s.degree, 3);
    assert_eq!(s.control.len(), 6);
    assert_through_fit_points(&s);
    let n = nurbs::of(&s).unwrap();
    let (lo, hi) = n.domain();
    for t in [lo, hi] {
        let second = n.eval(t)[2];
        assert!(second[0].hypot(second[1]) < 1e-9, "{second:?}");
    }
}

#[test]
fn closed_the_fit_spline_is_one_smooth_curve_round() {
    let s = apply(&wave(), &SplineEdit::Close).unwrap();
    assert!(s.closed);
    assert_through_fit_points(&s);
    let n = nurbs::of(&s).unwrap();
    let (lo, hi) = n.domain();
    let (a, b) = (n.eval(lo), n.eval(hi));
    for k in 0..3 {
        assert!(
            near(a[k], b[k], 1e-6),
            "derivative {k}: {:?} {:?}",
            a[k],
            b[k]
        );
    }
    // Opened again, it is the open spline through the same points.
    let open = apply(&s, &SplineEdit::Open).unwrap();
    assert!(!open.closed);
    assert_same_shape(&open, &wave());
    assert_eq!(
        apply(&open, &SplineEdit::Open).unwrap_err(),
        "The spline is open already."
    );
}

#[test]
fn fit_points_are_added_deleted_and_moved_and_the_spline_fitted_again() {
    let s = wave();
    let added = apply(
        &s,
        &SplineEdit::AddFit {
            index: 1,
            before: false,
            at: [15.0, 6.0],
        },
    )
    .unwrap();
    assert_eq!(added.fit.len(), 5);
    assert_eq!(added.fit[2], [15.0, 6.0]);
    assert_through_fit_points(&added);
    let before = apply(
        &s,
        &SplineEdit::AddFit {
            index: 0,
            before: true,
            at: [-5.0, 3.0],
        },
    )
    .unwrap();
    assert_eq!(before.fit[0], [-5.0, 3.0]);
    assert_through_fit_points(&before);

    let deleted = apply(&added, &SplineEdit::DeleteFit { index: 2 }).unwrap();
    assert_eq!(deleted.fit, s.fit);
    assert_same_shape(&deleted, &s);
    let two = fit_spline(&[[0.0, 0.0], [5.0, 5.0]]);
    assert_eq!(
        apply(&two, &SplineEdit::DeleteFit { index: 0 }).unwrap_err(),
        "A spline keeps two fit points at least."
    );

    let moved = apply(
        &s,
        &SplineEdit::MoveFit {
            index: 2,
            to: [20.0, -10.0],
        },
    )
    .unwrap();
    assert_eq!(moved.fit[2], [20.0, -10.0]);
    assert_through_fit_points(&moved);
    assert_eq!(
        apply(
            &s,
            &SplineEdit::MoveFit {
                index: 9,
                to: [0.0, 0.0]
            }
        )
        .unwrap_err(),
        "The spline has no such fit point."
    );
}

#[test]
fn a_kink_makes_a_corner_that_the_knots_keep() {
    let s = wave();
    // At a fit point.
    let kinked = apply(&s, &SplineEdit::Kink { at: [10.0, 8.0] }).unwrap();
    assert_eq!(kinked.kinks, vec![1]);
    assert_eq!(kinked.fit, s.fit);
    assert_through_fit_points(&kinked);
    let n = nurbs::of(&kinked).unwrap();
    let (values, mults) = n.distinct_knots();
    let corner = values
        .iter()
        .zip(&mults)
        .find(|(v, m)| near(n.point(**v), [10.0, 8.0], 1e-9) && **m >= 3)
        .map(|(v, _)| *v)
        .expect("a knot of full multiplicity at the kink");
    let left = n.eval(corner - 1e-9)[1];
    let right = n.eval(corner + 1e-9)[1];
    let (l, r) = (unit_of(left), unit_of(right));
    assert!(dist(l, r) > 1e-3, "no corner: {l:?} {r:?}");
    // The reader finds the kink by its knots.
    assert_eq!(kinks_of(&kinked), vec![1]);

    // Between fit points: a new fit point there.
    let between = apply(&s, &SplineEdit::Kink { at: [15.0, 2.0] }).unwrap();
    assert_eq!(between.fit.len(), 5);
    assert_eq!(between.kinks, vec![2]);
    assert_through_fit_points(&between);
    assert!(
        off(&s, between.fit[2]) <= 1e-9,
        "the kink is on the old curve"
    );
}

#[test]
fn tangents_set_the_directions_at_the_ends() {
    let s = apply(
        &wave(),
        &SplineEdit::Tangents {
            start: Some([0.0, 2.0]),
            end: Some([1.0, -1.0]),
        },
    )
    .unwrap();
    assert_eq!(s.start_tangent, Some([0.0, 1.0]));
    let end = s.end_tangent.unwrap();
    assert!(near(end, unit_of([1.0, -1.0]), 1e-15));
    assert_through_fit_points(&s);
    let n = nurbs::of(&s).unwrap();
    let (lo, hi) = n.domain();
    assert!(near(unit_of(n.eval(lo)[1]), [0.0, 1.0], 1e-9));
    assert!(near(unit_of(n.eval(hi)[1]), end, 1e-9));
    // System default again.
    let free = apply(
        &s,
        &SplineEdit::Tangents {
            start: None,
            end: None,
        },
    )
    .unwrap();
    assert_eq!(free.start_tangent, None);
    assert_same_shape(&free, &wave());
    assert!(
        apply(
            &s,
            &SplineEdit::Tangents {
                start: Some([0.0, 0.0]),
                end: None
            }
        )
        .is_err()
    );
}

#[test]
fn a_tolerance_takes_fewer_control_points_within_it() {
    let points: Vec<P2> = (0..=20)
        .map(|i| {
            let x = f64::from(i);
            [x, (x / 3.0).sin() * 4.0 + 0.05 * (x * 7.0).sin()]
        })
        .collect();
    let s = fit_spline(&points);
    let loose = apply(&s, &SplineEdit::Tolerance(0.2)).unwrap();
    assert_eq!(loose.fit_tolerance, 0.2);
    assert!(
        loose.control.len() < s.control.len(),
        "{} control points",
        loose.control.len()
    );
    for p in &points {
        assert!(off(&loose, *p) <= 0.2 + 1e-9, "{p:?}");
    }
    // Its ends stay on the end points.
    let c = curve(&loose);
    let (lo, hi) = c.domain();
    assert!(near(c.point(lo), points[0], 1e-9));
    assert!(near(c.point(hi), points[20], 1e-9));
    assert!(apply(&s, &SplineEdit::Tolerance(-1.0)).is_err());
    let exact = apply(&loose, &SplineEdit::Tolerance(0.0)).unwrap();
    assert_same_shape(&exact, &s);
}

#[test]
fn purge_and_fit_points_at_the_knots_keep_the_shape() {
    let s = wave();
    let purged = apply(&s, &SplineEdit::PurgeFit).unwrap();
    assert!(purged.fit.is_empty());
    assert_eq!(purged.control, s.control);
    assert_same_shape(&purged, &s);
    assert!(apply(&purged, &SplineEdit::PurgeFit).is_err());

    let c = control_spline();
    let fitted = apply(&c, &SplineEdit::ToFit).unwrap();
    assert_eq!(fitted.control, c.control);
    assert_eq!(fitted.fit.len(), 4, "the ends and the two inner knots");
    assert_through_fit_points(&fitted);
    assert_same_shape(&fitted, &c);
    assert!(fitted.start_tangent.is_some() && fitted.end_tangent.is_some());
    assert!(apply(&fitted, &SplineEdit::ToFit).is_err());
}

#[test]
fn control_points_added_and_the_order_raised_keep_the_shape() {
    let c = control_spline();
    let added = apply(&c, &SplineEdit::AddControl { at: [15.0, 8.0] }).unwrap();
    assert_eq!(added.control.len(), c.control.len() + 1);
    assert_same_shape(&added, &c);

    let raised = apply(&c, &SplineEdit::ElevateOrder(6)).unwrap();
    assert_eq!(raised.degree, 5);
    assert_same_shape(&raised, &c);
    assert!(apply(&c, &SplineEdit::ElevateOrder(4)).is_err());
    assert!(apply(&c, &SplineEdit::ElevateOrder(27)).is_err());

    // On a fit spline the fit data goes.
    let raised = apply(&wave(), &SplineEdit::ElevateOrder(5)).unwrap();
    assert!(raised.fit.is_empty());
    assert_same_shape(&raised, &wave());
}

#[test]
fn control_points_are_deleted_moved_and_weighted() {
    let c = control_spline();
    let deleted = apply(&c, &SplineEdit::DeleteControl { index: 2 }).unwrap();
    assert_eq!(deleted.control.len(), 5);
    assert!(curve(&deleted).domain().1 > curve(&deleted).domain().0);
    let four = Spline {
        degree: 3,
        knots: clamped_uniform_knots(4, 3),
        control: c.control[..4].to_vec(),
        ..Default::default()
    };
    assert_eq!(
        apply(&four, &SplineEdit::DeleteControl { index: 1 }).unwrap_err(),
        "A spline of order 4 keeps 4 control points at least."
    );

    let moved = apply(
        &wave(),
        &SplineEdit::MoveControl {
            index: 2,
            to: [9.0, 20.0],
        },
    )
    .unwrap();
    assert_eq!(moved.control[2], [9.0, 20.0]);
    assert!(moved.fit.is_empty(), "the fit points no longer give it");

    let weighted = apply(
        &c,
        &SplineEdit::Weight {
            index: 2,
            weight: 4.0,
        },
    )
    .unwrap();
    assert_eq!(weighted.weights, vec![1.0, 1.0, 4.0, 1.0, 1.0, 1.0]);
    // A heavier weight pulls the curve to its point.
    assert!(off(&weighted, c.control[2]) < off(&c, c.control[2]));
    let back = apply(
        &weighted,
        &SplineEdit::Weight {
            index: 2,
            weight: 1.0,
        },
    )
    .unwrap();
    assert!(back.weights.is_empty());
    assert!(
        apply(
            &c,
            &SplineEdit::Weight {
                index: 2,
                weight: 0.0
            }
        )
        .is_err()
    );
}

#[test]
fn a_spline_of_control_points_closes_periodic_and_opens_again() {
    let c = control_spline();
    let closed = apply(&c, &SplineEdit::Close).unwrap();
    assert!(closed.closed && closed.periodic);
    assert_eq!(nurbs::wrapped(&closed), 3);
    assert_eq!(visible_control(&closed), 6);
    let n = nurbs::of(&closed).unwrap();
    let (lo, hi) = n.domain();
    let (a, b) = (n.eval(lo), n.eval(hi));
    for k in 0..3 {
        assert!(near(a[k], b[k], 1e-6), "derivative {k}");
    }
    // Its first point moves with its wrapped twin.
    let moved = apply(
        &closed,
        &SplineEdit::MoveControl {
            index: 0,
            to: [-2.0, -2.0],
        },
    )
    .unwrap();
    assert_eq!(moved.control[0], [-2.0, -2.0]);
    assert_eq!(moved.control[6], [-2.0, -2.0]);
    let open = apply(&closed, &SplineEdit::Open).unwrap();
    assert!(!open.closed && !open.periodic);
    assert_eq!(open.control, c.control);
    assert_same_shape(&open, &c);
    // A control point added to the closed one keeps its shape.
    let added = apply(&closed, &SplineEdit::AddControl { at: [20.0, 5.0] }).unwrap();
    assert!(added.closed);
    assert_same_shape(&added, &closed);
}

#[test]
fn reverse_keeps_the_shape_and_runs_the_other_way() {
    let s = apply(
        &wave(),
        &SplineEdit::Tangents {
            start: Some([1.0, 0.0]),
            end: None,
        },
    )
    .unwrap();
    let r = apply(&s, &SplineEdit::Reverse).unwrap();
    assert_same_shape(&r, &s);
    let (cs, cr) = (curve(&s), curve(&r));
    assert!(near(
        cr.point(cr.domain().0),
        cs.point(cs.domain().1),
        1e-12
    ));
    let mut fit = s.fit.clone();
    fit.reverse();
    assert_eq!(r.fit, fit);
    assert_eq!(r.end_tangent, Some([-1.0, 0.0]));
    assert_eq!(r.start_tangent, None);
    // Its fit data still gives it.
    let mut refitted = r.clone();
    refit(&mut refitted).unwrap();
    assert_same_shape(&refitted, &r);
}

#[test]
fn convert_to_polyline_puts_points_of_the_spline_in_its_place() {
    let mut d = Drafting::new();
    let s = wave();
    let common = d.new_common();
    let h = d
        .add(&SpaceId::Model, common, EntityKind::Spline(s.clone()))
        .unwrap();
    let done = edit_spline(
        &mut d,
        &SpaceId::Model,
        h,
        &SplineEdit::ToPolyline { precision: 4 },
    )
    .unwrap();
    assert_eq!(done.kind, "LWPOLYLINE");
    let EntityKind::Polyline(p) = &d.model.get(h).unwrap().kind else {
        panic!("no polyline");
    };
    // Three knot spans of four steps, and the end.
    assert_eq!(p.vertices.len(), 13);
    for v in &p.vertices {
        assert!(off(&s, v.at) <= 1e-9);
    }
    assert!(
        edit_spline(
            &mut d,
            &SpaceId::Model,
            h,
            &SplineEdit::ToPolyline { precision: 4 }
        )
        .is_err()
    );
}

#[test]
fn join_takes_the_objects_meeting_its_ends_into_it() {
    let mut d = Drafting::new();
    let s = wave();
    let common = d.new_common();
    let h = d
        .add(
            &SpaceId::Model,
            common.clone(),
            EntityKind::Spline(s.clone()),
        )
        .unwrap();
    let after = d
        .add(
            &SpaceId::Model,
            common.clone(),
            EntityKind::Line(Line {
                start: [30.0, 5.0],
                end: [40.0, 5.0],
            }),
        )
        .unwrap();
    let before = d
        .add(
            &SpaceId::Model,
            common.clone(),
            EntityKind::Line(Line {
                start: [-10.0, 0.0],
                end: [0.0, 0.0],
            }),
        )
        .unwrap();
    let apart = d
        .add(
            &SpaceId::Model,
            common,
            EntityKind::Line(Line {
                start: [100.0, 0.0],
                end: [110.0, 0.0],
            }),
        )
        .unwrap();
    assert_eq!(
        edit_spline(&mut d, &SpaceId::Model, h, &SplineEdit::Join(vec![apart])).unwrap_err(),
        "The objects do not meet the spline's ends."
    );
    let done = edit_spline(
        &mut d,
        &SpaceId::Model,
        h,
        &SplineEdit::Join(vec![after, before]),
    )
    .unwrap();
    assert_eq!(done.joined, vec![after, before]);
    assert!(d.model.get(after).is_none() && d.model.get(before).is_none());
    let EntityKind::Spline(j) = &d.model.get(h).unwrap().kind else {
        panic!("no spline");
    };
    assert!(j.fit.is_empty());
    let c = curve(j);
    let (lo, hi) = c.domain();
    assert!(near(c.point(lo), [-10.0, 0.0], 1e-9));
    assert!(near(c.point(hi), [40.0, 5.0], 1e-9));
    // The old spline and the lines are all on it.
    for p in samples(&s) {
        assert!(off(j, p) <= KEPT, "{p:?}");
    }
    for p in [[-5.0, 0.0], [35.0, 5.0]] {
        assert!(off(j, p) <= KEPT, "{p:?}");
    }
}

#[test]
fn a_fit_spline_shows_its_fit_points_grips_and_a_dragged_one_refits_it() {
    let common = Common::on(Handle(0x10));
    let e = Entity::new(Handle(0x20), common, EntityKind::Spline(wave()));
    let g = grips(&e);
    assert_eq!(g.len(), 4);
    assert!(g.iter().all(|g| g.kind == GripKind::Fit));
    assert_eq!(g[1].at, [10.0, 8.0]);
    let dragged = stretch(&e, 1, [10.0, 12.0]).unwrap();
    let EntityKind::Spline(s) = &dragged.kind else {
        panic!("no spline");
    };
    assert_eq!(s.fit[1], [10.0, 12.0]);
    assert_through_fit_points(s);

    // A spline of control points shows them; a periodic one its wrapped
    // points once.
    let c = Entity::new(
        Handle(0x21),
        Common::on(Handle(0x10)),
        EntityKind::Spline(control_spline()),
    );
    let g = grips(&c);
    assert_eq!(g.len(), 6);
    assert!(g.iter().all(|g| g.kind == GripKind::Control));
    let closed = apply(&control_spline(), &SplineEdit::Close).unwrap();
    let p = Entity::new(
        Handle(0x22),
        Common::on(Handle(0x10)),
        EntityKind::Spline(closed),
    );
    assert_eq!(grips(&p).len(), 6);
    let dragged = stretch(&p, 0, [-1.0, -1.0]).unwrap();
    let EntityKind::Spline(s) = &dragged.kind else {
        panic!("no spline");
    };
    assert_eq!(s.control[0], s.control[6]);
}

#[test]
fn a_transform_turns_the_tangents_and_scales_the_tolerance() {
    let mut s = apply(
        &wave(),
        &SplineEdit::Tangents {
            start: Some([1.0, 0.0]),
            end: None,
        },
    )
    .unwrap();
    s.fit_tolerance = 0.5;
    let mut kind = EntityKind::Spline(s);
    let m = Similarity::rotation([0.0, 0.0], std::f64::consts::FRAC_PI_2)
        .then(&Similarity::scaling([0.0, 0.0], 2.0));
    assert!(kind.transform(&m, false));
    let EntityKind::Spline(t) = &kind else {
        panic!("no spline");
    };
    assert!(near(t.start_tangent.unwrap(), [0.0, 1.0], 1e-12));
    assert!((t.fit_tolerance - 1.0).abs() < 1e-12);
}

/// A drawing with one spline, written in every version and read back: the
/// spline read is the one written.
fn round_trip(s: &Spline) {
    let mut d = Drafting::new();
    let common = d.new_common();
    d.add(&SpaceId::Model, common, EntityKind::Spline(s.clone()))
        .unwrap();
    for v in DxfVersion::ALL {
        let options = WriteOptions {
            version: Some(v),
            ..WriteOptions::default()
        };
        let bytes = write_bytes(&d, &options);
        let back = read(&bytes)
            .unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
            .drafting;
        let read_back = back
            .model
            .iter()
            .find_map(|e| match &e.kind {
                EntityKind::Spline(s) => Some(s.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{}: no spline read", v.name()));
        assert_eq!(read_back.degree, s.degree, "{}", v.name());
        assert_eq!(read_back.knots, s.knots, "{}", v.name());
        assert_eq!(read_back.control, s.control, "{}", v.name());
        assert_eq!(read_back.weights, s.weights, "{}", v.name());
        assert_eq!(read_back.fit, s.fit, "{}", v.name());
        assert_eq!(
            (read_back.closed, read_back.periodic),
            (s.closed, s.periodic)
        );
        assert_eq!(read_back.fit_tolerance, s.fit_tolerance, "{}", v.name());
        assert_eq!(read_back.kinks, s.kinks, "{}", v.name());
        for (a, b) in [
            (read_back.start_tangent, s.start_tangent),
            (read_back.end_tangent, s.end_tangent),
        ] {
            match (a, b) {
                (Some(a), Some(b)) => assert!(near(a, b, 1e-12), "{}", v.name()),
                (a, b) => assert_eq!(a, b, "{}", v.name()),
            }
        }
    }
}

#[test]
fn every_change_is_written_to_dxf_and_read_back_the_same() {
    let wave = wave();
    let c = control_spline();
    let changes: Vec<Spline> = vec![
        wave.clone(),
        apply(&wave, &SplineEdit::Close).unwrap(),
        apply(
            &wave,
            &SplineEdit::AddFit {
                index: 1,
                before: false,
                at: [15.0, 6.0],
            },
        )
        .unwrap(),
        apply(&wave, &SplineEdit::DeleteFit { index: 1 }).unwrap(),
        apply(&wave, &SplineEdit::Kink { at: [10.0, 8.0] }).unwrap(),
        apply(
            &wave,
            &SplineEdit::MoveFit {
                index: 0,
                to: [1.0, 1.0],
            },
        )
        .unwrap(),
        apply(&wave, &SplineEdit::PurgeFit).unwrap(),
        apply(
            &wave,
            &SplineEdit::Tangents {
                start: Some([0.0, 1.0]),
                end: Some([1.0, 1.0]),
            },
        )
        .unwrap(),
        apply(&wave, &SplineEdit::Tolerance(0.5)).unwrap(),
        apply(&c, &SplineEdit::AddControl { at: [15.0, 8.0] }).unwrap(),
        apply(&c, &SplineEdit::DeleteControl { index: 2 }).unwrap(),
        apply(&c, &SplineEdit::ElevateOrder(5)).unwrap(),
        apply(
            &c,
            &SplineEdit::MoveControl {
                index: 1,
                to: [4.0, 9.0],
            },
        )
        .unwrap(),
        apply(
            &c,
            &SplineEdit::Weight {
                index: 3,
                weight: 2.5,
            },
        )
        .unwrap(),
        apply(&c, &SplineEdit::Close).unwrap(),
        apply(&wave, &SplineEdit::Reverse).unwrap(),
        apply(&c, &SplineEdit::ToFit).unwrap(),
    ];
    for s in &changes {
        round_trip(s);
    }
}
