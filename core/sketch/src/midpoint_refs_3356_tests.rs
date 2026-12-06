// SPDX-License-Identifier: MIT
//! A line's or an arc's midpoint as a constraint's point (mitcad#3356,
//! GitHub mitcad/Mitcad#1049): `c4:mid` in the point slots of Coincident,
//! Horizontal and Vertical of two points and Symmetry, with no point entity
//! of its own. The solve holds a point of its own system at the curve's
//! midpoint, so the constraint follows the curve; a removed curve takes the
//! constraint with it, a split one drops it with a note, as a Midpoint
//! constraint goes. Old ids read as before; the other slots refuse it.

use serde_json::json;

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::modify::{BreakAt, BreakMode, Item};
use crate::parameters::Parameters;
use crate::{Constraint, ConstraintKind, ConstraintUid, EntityKind, Ref};

fn line(edit: &mut SketchEdit, a: P2, b: P2) -> EntityUid {
    let (start, end) = (edit.add_point(a), edit.add_point(b));
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

fn fixed_point(edit: &mut SketchEdit, at: P2) -> EntityUid {
    let p = edit.add_point(at);
    edit.def.entity_mut(p).unwrap().fixed = true;
    p
}

/// A line between two fixed points.
fn fixed_line(edit: &mut SketchEdit, a: P2, b: P2) -> (EntityUid, EntityUid, EntityUid) {
    let (start, end) = (fixed_point(edit, a), fixed_point(edit, b));
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    (line, start, end)
}

fn solved_at(edit: &SketchEdit, p: EntityUid) -> P2 {
    edit.solved().unwrap().points[&p]
}

fn middle(edit: &SketchEdit, curve: EntityUid) -> P2 {
    edit.solved().unwrap().curves[&curve].middle().unwrap()
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-7
}

fn kind(value: serde_json::Value) -> Result<ConstraintKind, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}

#[test]
fn midpoint_ids_are_read_and_written_in_the_point_slots_only() {
    let read = [
        json!({"type": "coincident", "point": "p3", "entity": "c7:mid"}),
        json!({"type": "coincident", "point": "c4:mid", "entity": "c7"}),
        json!({"type": "coincident", "point": "c4:mid", "entity": "p3"}),
        json!({"type": "horizontal_points", "a": "c4:mid", "b": "p3"}),
        json!({"type": "vertical_points", "a": "p3", "b": "c4:mid"}),
        json!({"type": "symmetric", "a": "c4:mid", "b": "p3", "axis": "c9"}),
    ];
    for value in read {
        let k = kind(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
        assert!(k.names_mid(), "{value}");
        assert_eq!(serde_json::to_value(&k).unwrap(), value, "written as read");
    }
    let c = kind(json!({"type": "coincident", "point": "c4:mid", "entity": "c7:mid"})).unwrap();
    assert_eq!(
        c.refs(),
        vec![Ref::Mid(EntityUid(4)), Ref::Mid(EntityUid(7))]
    );
    // Older designs' points read as before.
    let old = kind(json!({"type": "coincident", "point": "p3", "entity": "p5"})).unwrap();
    assert_eq!(
        old,
        ConstraintKind::coincident(EntityUid(3), Ref::Point(EntityUid(5)))
    );
    let level = kind(json!({"type": "horizontal_points", "a": "p3", "b": "p5"})).unwrap();
    assert_eq!(
        level,
        ConstraintKind::horizontal_points(EntityUid(3), EntityUid(5))
    );
    // A curve is no point, and the other slots take no midpoint.
    for value in [
        json!({"type": "coincident", "point": "c4", "entity": "p3"}),
        json!({"type": "horizontal_points", "a": "c4", "b": "p3"}),
        json!({"type": "coincident", "point": "c4:middle", "entity": "p3"}),
        json!({"type": "midpoint", "point": "c4:mid", "curve": "c7"}),
        json!({"type": "equal_spacing", "anchors": ["c4:mid", "p1", "p2"], "mode": "horizontal"}),
        json!({"type": "tangent", "a": "c4", "b": "c5", "at": "c4:mid"}),
    ] {
        assert!(kind(value.clone()).is_err(), "{value} is refused");
    }
    assert_eq!(Ref::parse_with_mid("c4:mid"), Ok(Ref::Mid(EntityUid(4))));
    assert!(
        "c4:mid".parse::<Ref>().is_err(),
        "an entity id is no midpoint"
    );
}

#[test]
fn a_point_at_a_line_s_midpoint_follows_the_line() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (line, _, end) = fixed_line(&mut edit, [0.0, 0.0], [10.0, 4.0]);
    let p = edit.add_point([3.0, 7.0]);
    assert_eq!(edit.solved().unwrap().status.dof, 2);
    edit.add_constraint(ConstraintKind::coincident(p, Ref::Mid(line)));
    edit.def.check_definition().unwrap();
    let solved = edit.solved().unwrap();
    assert!(
        near(solved.points[&p], [5.0, 2.0]),
        "{:?}",
        solved.points[&p]
    );
    // The stand-in's two unknowns and two equations change nothing else.
    assert_eq!(solved.status.dof, 0);
    assert!(solved.status.redundant.is_empty());
    assert!(solved.status.fully_constrained.contains(&p));
    // The line's end moved: the point goes with its midpoint.
    edit.def.entity_mut(end).unwrap().kind = EntityKind::Point { at: [20.0, -6.0] };
    assert!(near(solved_at(&edit, p), [10.0, -3.0]));
    assert!(
        edit.def.entities.iter().all(|e| e.id.0 <= p.0),
        "no point was made"
    );
}

#[test]
fn an_arc_s_midpoint_holds_a_point_level_with_it() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let center = fixed_point(&mut edit, [0.0, 0.0]);
    let start = fixed_point(&mut edit, [10.0, 0.0]);
    let end = fixed_point(&mut edit, [0.0, 10.0]);
    let arc = edit.add_curve(EntityKind::Arc { center, start, end });
    let q = edit.add_point([20.0, 3.0]);
    edit.add_constraint(ConstraintKind::HorizontalPoints {
        a: Ref::Mid(arc),
        b: Ref::Point(q),
    });
    edit.def.check_definition().unwrap();
    let half = 10.0 / 2f64.sqrt();
    assert!(near(middle(&edit, arc), [half, half]));
    let at = solved_at(&edit, q);
    assert!(
        (at[1] - half).abs() < 1e-7 && (at[0] - 20.0).abs() < 1e-7,
        "{at:?}"
    );
    assert_eq!(edit.solved().unwrap().status.dof, 1);
    // Vertical too, and the arc's end turned: the point follows.
    edit.add_constraint(ConstraintKind::VerticalPoints {
        a: Ref::Point(q),
        b: Ref::Mid(arc),
    });
    edit.def.entity_mut(end).unwrap().kind = EntityKind::Point { at: [-10.0, 0.0] };
    assert!(near(solved_at(&edit, q), [0.0, 10.0]));
}

#[test]
fn a_line_s_midpoint_lies_on_a_curve_and_at_another_midpoint() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (axis, _, _) = fixed_line(&mut edit, [0.0, -20.0], [0.0, 20.0]);
    let free = line(&mut edit, [2.0, 1.0], [12.0, 5.0]);
    assert_eq!(edit.solved().unwrap().status.dof, 4);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Mid(free),
        entity: Ref::Curve(axis),
    });
    edit.def.check_definition().unwrap();
    assert!(middle(&edit, free)[0].abs() < 1e-7);
    assert_eq!(edit.solved().unwrap().status.dof, 3);
    // A second line's midpoint at the first one's.
    let other = line(&mut edit, [-8.0, 9.0], [-2.0, 13.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Mid(other),
        entity: Ref::Mid(free),
    });
    edit.def.check_definition().unwrap();
    assert!(near(middle(&edit, other), middle(&edit, free)));
    assert_eq!(edit.solved().unwrap().status.dof, 5);
    // Symmetric about the axis: a point and a midpoint.
    let p = edit.add_point([-9.0, 2.0]);
    let (sym, _, _) = fixed_line(&mut edit, [30.0, -20.0], [30.0, 20.0]);
    edit.add_constraint(ConstraintKind::Symmetric {
        a: Ref::Point(p),
        b: Ref::Mid(free),
        axis: Ref::Curve(sym),
        radii: true,
        centres: true,
    });
    edit.def.check_definition().unwrap();
    let (at, mid) = (solved_at(&edit, p), middle(&edit, free));
    assert!((at[0] + mid[0] - 60.0).abs() < 1e-7 && (at[1] - mid[1]).abs() < 1e-7);
}

#[test]
fn a_midpoint_is_of_a_line_or_an_arc_and_not_on_its_own_curve() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let center = edit.add_point([0.0, 0.0]);
    let circle = edit.add_curve(EntityKind::Circle {
        center,
        radius: 5.0,
        start: 0.0,
    });
    let l = line(&mut edit, [10.0, 0.0], [20.0, 0.0]);
    let p = edit.add_point([3.0, 30.0]);
    let with = |kind: ConstraintKind| {
        let mut def = edit.def.clone();
        def.constraints
            .push(Constraint::new(ConstraintUid(90), kind));
        def
    };
    let refused = |kind: ConstraintKind, words: &str| {
        let error = with(kind).check_definition().unwrap_err();
        assert!(error.contains(words), "{error}");
    };
    let circle_mid = ConstraintKind::coincident(p, Ref::Mid(circle));
    refused(circle_mid.clone(), "is a circle, expected line or arc");
    // Refused in words before the solve too.
    let early = with(circle_mid).check_new_constraint(ConstraintUid(90));
    assert!(early.unwrap_err().contains("expected line or arc"));
    refused(
        ConstraintKind::Coincident {
            point: Ref::Mid(l),
            entity: Ref::Curve(l),
        },
        "an entity is constrained to itself",
    );
    refused(
        ConstraintKind::Coincident {
            point: Ref::Mid(l),
            entity: Ref::Mid(l),
        },
        "a point is coincident with itself",
    );
    refused(
        ConstraintKind::coincident(p, Ref::Mid(EntityUid(77))),
        "c77:mid does not exist",
    );
}

#[test]
fn removing_the_curve_takes_its_midpoint_s_constraints() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let l = line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
    let p = edit.add_point([5.0, 5.0]);
    let held = edit.add_constraint(ConstraintKind::VerticalPoints {
        a: Ref::Point(p),
        b: Ref::Mid(l),
    });
    edit.remove(&[Item::Entity(Ref::Curve(l))]).unwrap();
    assert!(edit.def.constraints.iter().all(|c| c.id != held));
    assert!(edit.def.entity(p).is_some(), "the point stays");
    edit.def.check_definition().unwrap();
    edit.solved().unwrap();
}

#[test]
fn a_split_or_trimmed_curve_drops_its_midpoint_s_constraints() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let l = line(&mut edit, [0.0, 0.0], [30.0, 0.0]);
    let p = edit.add_point([15.0, 8.0]);
    let held = edit.add_constraint(ConstraintKind::VerticalPoints {
        a: Ref::Point(p),
        b: Ref::Mid(l),
    });
    edit.break_curve(l, BreakAt::At([5.0, 0.0]), BreakMode::Point)
        .unwrap();
    assert!(edit.def.constraints.iter().all(|c| c.id != held));
    let notes = edit.report.notes.join(" | ");
    assert!(notes.contains("midpoint"), "{notes}");
    edit.def.check_definition().unwrap();

    // Trim: the curve's middle moves, so the constraint on it goes.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let l = line(&mut edit, [0.0, 0.0], [30.0, 0.0]);
    line(&mut edit, [20.0, -5.0], [20.0, 5.0]);
    let p = edit.add_point([15.0, 8.0]);
    let held = edit.add_constraint(ConstraintKind::VerticalPoints {
        a: Ref::Point(p),
        b: Ref::Mid(l),
    });
    edit.trim(l, [25.0, 0.0]).unwrap();
    assert!(edit.def.constraints.iter().all(|c| c.id != held));
    edit.def.check_definition().unwrap();
}

#[test]
fn a_copy_names_its_own_curve_s_midpoint() {
    let mut kind = ConstraintKind::Coincident {
        point: Ref::Mid(EntityUid(4)),
        entity: Ref::Point(EntityUid(3)),
    };
    let copies = [(EntityUid(4), EntityUid(14)), (EntityUid(3), EntityUid(13))]
        .into_iter()
        .collect();
    crate::modify::remap(&mut kind, &copies);
    assert_eq!(
        kind,
        ConstraintKind::Coincident {
            point: Ref::Mid(EntityUid(14)),
            entity: Ref::Point(EntityUid(13)),
        }
    );
    assert_eq!(
        Ref::Mid(EntityUid(4)).with_uid(EntityUid(9)),
        Ref::Mid(EntityUid(9))
    );
    assert_eq!(Ref::Mid(EntityUid(4)).to_string(), "c4:mid");
}

#[test]
fn a_3d_sketch_takes_a_point_at_a_midpoint_as_a_midpoint_and_refuses_the_rest() {
    use crate::spatial::SpatialConstraintKind;
    use crate::spatial_convert::spatial_from_planar;
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let l = line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
    let p = edit.add_point([5.0, 0.0]);
    let q = edit.add_point([5.0, 8.0]);
    let at = edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Mid(l),
        entity: Ref::Point(p),
    });
    let converted = spatial_from_planar(&edit.def, None).unwrap();
    let kind = &converted.def.constraint(at).unwrap().kind;
    assert!(
        matches!(kind, SpatialConstraintKind::InPlane { relation: ConstraintKind::Midpoint { point, curve }, .. }
            if *point == p && *curve == l),
        "{kind:?}"
    );
    edit.add_constraint(ConstraintKind::VerticalPoints {
        a: Ref::Point(q),
        b: Ref::Mid(l),
    });
    let error = spatial_from_planar(&edit.def, None).unwrap_err();
    assert!(error.contains("Midpoint before the conversion"), "{error}");
}
