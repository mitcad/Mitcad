// SPDX-License-Identifier: MIT
//! A dragged ellipse rim changes the radius its held points leave free
//! (mitcad#3899, GitHub mitcad/Mitcad#1348): an ellipse whose centre and
//! major point the constraints hold, with one degree of freedom left (its
//! minor radius), follows the pointer with that radius, also past its
//! major radius; a driving minor radius dimension holds it; a free ellipse
//! still moves with the pointer; an elliptical arc keeps its ends at their
//! places on the ellipse as it grows; the crossed radii keep one closed
//! profile.

use std::f64::consts::{FRAC_PI_2, PI};

use super::*;
use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::modify::{DragTarget, Item};
use crate::parameters::Parameters;
use crate::regions::{RegionCurve, regions};
use crate::values::ValueInput;

/// The layout of the report: the major axis on a fixed level line through
/// the origin, the major point at a fixed point, the centre on the line
/// and a fixed point on the far end of the major axis held on the ellipse.
/// The centre lies halfway, the major radius is about 21.5 mm and the
/// minor radius is free: one degree of freedom.
const LEFT: P2 = [-27.584, 0.0];
const RIGHT: P2 = [15.484, 0.0];
const CENTER: P2 = [(LEFT[0] + RIGHT[0]) / 2.0, 0.0];
const MAJOR: f64 = (RIGHT[0] - LEFT[0]) / 2.0;

struct Held {
    ellipse: EntityUid,
    center: EntityUid,
    major: EntityUid,
}

fn fixed_point(edit: &mut SketchEdit, at: P2) -> EntityUid {
    let p = edit.add_point(at);
    edit.def.entity_mut(p).unwrap().fixed = true;
    p
}

/// The report's layout with the given minor radius.
fn held(edit: &mut SketchEdit, minor: f64) -> Held {
    let left = fixed_point(edit, LEFT);
    let right = fixed_point(edit, RIGHT);
    let (s, e) = (
        fixed_point(edit, [0.0, 0.0]),
        fixed_point(edit, [100.0, 0.0]),
    );
    let axis = edit.add_curve(EntityKind::Line {
        start: s,
        end: e,
        centerline: false,
    });
    edit.def.entity_mut(axis).unwrap().fixed = true;
    let center = edit.add_point(CENTER);
    let major = edit.add_point(RIGHT);
    let ellipse = edit.add_curve(EntityKind::Ellipse {
        center,
        major,
        minor_radius: minor,
    });
    edit.add_constraint(ConstraintKind::coincident(center, Ref::Curve(axis)));
    edit.add_constraint(ConstraintKind::coincident(major, Ref::Point(right)));
    edit.add_constraint(ConstraintKind::coincident(left, Ref::Curve(ellipse)));
    Held {
        ellipse,
        center,
        major,
    }
}

/// The solved ellipse: centre, major radius (to the major point), minor
/// radius.
fn ellipse(edit: &SketchEdit, c: EntityUid) -> (P2, f64, f64) {
    let solved = edit.solved().unwrap();
    match solved.curves[&c] {
        Curve2::Ellipse {
            center,
            major,
            minor,
            ..
        }
        | Curve2::EllipticalArc {
            center,
            major,
            minor,
            ..
        } => (center, major, minor),
        ref other => panic!("not an ellipse: {other:?}"),
    }
}

fn counts(edit: &SketchEdit) -> (usize, usize, usize) {
    (
        edit.def.entities.len(),
        edit.def.constraints.len(),
        edit.def.dimensions.len(),
    )
}

#[test]
fn a_rim_drag_changes_the_free_minor_radius_and_lets_it_cross_the_major() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let h = held(&mut edit, 30.0);
    let solved = edit.solved().unwrap();
    assert_eq!(solved.status.dof, 1, "{:?}", solved.status);
    let (center, major, minor) = ellipse(&edit, h.ellipse);
    assert!(dist(center, CENTER) < 1e-6, "{center:?}");
    assert!((major - MAJOR).abs() < 1e-6 && (minor - 30.0).abs() < 1e-9);
    let made = counts(&edit);
    // The top of the rim pulled up by 5 mm: the minor radius follows.
    let top = [CENTER[0], 30.0];
    edit.drag(&[DragTarget::Grab(h.ellipse, top, [CENTER[0], 35.0])])
        .unwrap();
    let (center, major, minor) = ellipse(&edit, h.ellipse);
    assert!((minor - 35.0).abs() < 1e-6, "{minor}");
    assert!(dist(center, CENTER) < 1e-6 && (major - MAJOR).abs() < 1e-6);
    // Down below the major radius: the radii cross back.
    edit.drag(&[DragTarget::Grab(
        h.ellipse,
        [CENTER[0], 35.0],
        [CENTER[0], 12.0],
    )])
    .unwrap();
    let (center, major, minor) = ellipse(&edit, h.ellipse);
    assert!((minor - 12.0).abs() < 1e-6, "{minor}");
    assert!(dist(center, CENTER) < 1e-6 && (major - MAJOR).abs() < 1e-6);
    // A grab off the axes, pulled outward: the held major radius stays,
    // the minor one takes the pull across the axis.
    let t = PI / 3.0;
    let from = [CENTER[0] + MAJOR * t.cos(), 12.0 * t.sin()];
    edit.drag(&[DragTarget::Grab(
        h.ellipse,
        from,
        [from[0] + 3.0, 20.0 * t.sin()],
    )])
    .unwrap();
    let (center, major, minor) = ellipse(&edit, h.ellipse);
    assert!((minor - 20.0).abs() < 1e-6, "{minor}");
    assert!(dist(center, CENTER) < 1e-6 && (major - MAJOR).abs() < 1e-6);
    // Still held where it was: the far end of the major axis on the
    // ellipse, the major point on its fixed point; nothing added.
    let solved = edit.solved().unwrap();
    assert!(dist(solved.points[&h.major], RIGHT) < 1e-9);
    assert!(dist(solved.points[&h.center], CENTER) < 1e-6);
    assert_eq!(solved.status.dof, 1);
    assert!(solved.status.conflicts.is_empty(), "{:?}", solved.status);
    assert_eq!(counts(&edit), made);
}

#[test]
fn a_driving_minor_radius_dimension_holds_the_rim() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let h = held(&mut edit, 30.0);
    let k = edit
        .add_dimension(
            DimensionKind::MinorRadius { ellipse: h.ellipse },
            Some(&ValueInput::Number(30.0)),
            false,
            None,
        )
        .unwrap();
    assert_eq!(edit.solved().unwrap().status.dof, 0);
    let made = counts(&edit);
    edit.drag(&[DragTarget::Grab(
        h.ellipse,
        [CENTER[0], 30.0],
        [CENTER[0], 38.0],
    )])
    .unwrap();
    let (center, major, minor) = ellipse(&edit, h.ellipse);
    assert!((minor - 30.0).abs() < 1e-9, "{minor}");
    assert!(dist(center, CENTER) < 1e-6 && (major - MAJOR).abs() < 1e-6);
    assert_eq!(counts(&edit), made);
    // The dimension below and above the major radius: an ellipse each
    // time, its minor radius the value.
    for value in [15.0, 40.0] {
        edit.set_dimension(k, &ValueInput::Number(value)).unwrap();
        let (_, major, minor) = ellipse(&edit, h.ellipse);
        assert!((minor - value).abs() < 1e-6 && (major - MAJOR).abs() < 1e-6);
    }
    // Removed: the minor radius is free again and the rim drag takes it.
    edit.remove(&[Item::Constraint(k)]).unwrap();
    assert_eq!(edit.solved().unwrap().status.dof, 1);
    edit.drag(&[DragTarget::Grab(
        h.ellipse,
        [CENTER[0], 40.0],
        [CENTER[0], 25.0],
    )])
    .unwrap();
    let (_, _, minor) = ellipse(&edit, h.ellipse);
    assert!((minor - 25.0).abs() < 1e-6, "{minor}");
}

#[test]
fn a_free_ellipse_moves_with_its_rim() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let c = edit
        .ellipse(
            PointInput::At([0.0, 0.0]),
            PointInput::At([20.0, 0.0]),
            10.0,
            None,
            false,
        )
        .unwrap();
    edit.drag(&[DragTarget::Grab(c, [0.0, 10.0], [4.0, 13.0])])
        .unwrap();
    let (center, major, minor) = ellipse(&edit, c);
    assert!(dist(center, [4.0, 3.0]) < 1e-6, "{center:?}");
    assert!((major - 20.0).abs() < 1e-6 && (minor - 10.0).abs() < 1e-6);
}

#[test]
fn a_held_elliptical_arc_grows_with_its_ends_at_their_places() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (a, b) = (20.0, 10.0);
    let on = |t: f64, b: f64| [a * t.cos(), b * t.sin()];
    let (t0, t1) = (-PI / 6.0, 5.0 * PI / 6.0);
    let c = edit
        .ellipse(
            PointInput::At([0.0, 0.0]),
            PointInput::At([a, 0.0]),
            b,
            Some((PointInput::At(on(t0, b)), PointInput::At(on(t1, b)))),
            false,
        )
        .unwrap();
    let EntityKind::EllipticalArc {
        center,
        major,
        start,
        end,
        ..
    } = edit.def.entity(c).unwrap().kind
    else {
        panic!("an elliptical arc");
    };
    for p in [center, major] {
        edit.def.entity_mut(p).unwrap().fixed = true;
    }
    let made = counts(&edit);
    // The top of the arc up by 6 mm: its minor radius follows, its ends
    // stay at the same ellipse parameters, so the sweep is the same.
    edit.drag(&[DragTarget::Grab(c, [0.0, b], [0.0, b + 6.0])])
        .unwrap();
    let (centre, big, small) = ellipse(&edit, c);
    assert!(dist(centre, [0.0, 0.0]) < 1e-9 && (big - a).abs() < 1e-9);
    assert!((small - 16.0).abs() < 1e-6, "{small}");
    let solved = edit.solved().unwrap();
    assert!(
        dist(solved.points[&start], on(t0, 16.0)) < 1e-6,
        "{solved:?}"
    );
    assert!(dist(solved.points[&end], on(t1, 16.0)) < 1e-6, "{solved:?}");
    let Curve2::EllipticalArc {
        start: s, end: e, ..
    } = solved.curves[&c]
    else {
        panic!("an elliptical arc");
    };
    assert!(((e - s) - (t1 - t0)).abs() < 1e-6, "{s} {e}");
    assert_eq!(counts(&edit), made);
}

#[test]
fn crossed_radii_after_a_drag_keep_one_closed_profile() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let h = held(&mut edit, 12.0);
    edit.drag(&[DragTarget::Grab(
        h.ellipse,
        [CENTER[0], 12.0],
        [CENTER[0], 30.0],
    )])
    .unwrap();
    let solved = edit.solved().unwrap();
    let curve = solved.curves[&h.ellipse].clone();
    let Curve2::Ellipse { major, minor, .. } = curve else {
        panic!("an ellipse");
    };
    assert!(minor > major, "{major} {minor}");
    // The grabbed top is where the pointer left it.
    assert!(dist(curve.point(FRAC_PI_2), [CENTER[0], 30.0]) < 1e-6);
    let found = regions(&[RegionCurve::new(h.ellipse, curve)]);
    assert_eq!(found.len(), 1);
    let (area, centre) = found[0].profile.area_and_centre();
    assert!((area - PI * MAJOR * 30.0).abs() < 1e-6 * area, "{area}");
    assert!(dist(centre, CENTER) < 1e-6, "{centre:?}");
}
