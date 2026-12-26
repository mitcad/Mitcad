// SPDX-License-Identifier: MIT
//! A spline handle's tip as a point, and handles with other geometry
//! (mitcad#6707, GitHub mitcad/Mitcad#1931): the file forms, what they
//! refer to, a tip held on a point and on curves, aligned with a point and
//! measured from a point and a line, a handle as long as a line, on one
//! line with one and tangent to a circle; a spline fully constrained by
//! them; the drag they leave, the refusals, copies, Auto Constrain and the
//! words of a conflict.

use std::collections::BTreeSet;

use super::*;
use crate::auto_constrain::AutoConstrainOptions;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, cross, dist, dot, norm, sub};
use crate::ids::FeatureUid;
use crate::modify::{Item, Map2};
use crate::parameters::Parameters;
use crate::solve::{Solved, measure};
use crate::spline_handles::{HandleRef, HandleTo, handle_tip, handle_vector};
use crate::spline_tangents::{HandleDrag, HandleSide, TangentChange, tangent_handles};
use crate::values::ValueInput;

const FIT: [P2; 4] = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]];

/// An open fit point spline through `FIT`, its points fixed: the spline
/// and its points.
fn spline(edit: &mut SketchEdit<'_>) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = FIT.iter().map(|p| fixed_point(edit, *p)).collect();
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed: false,
        tangents: Vec::new(),
    });
    (id, points)
}

fn fixed_point(edit: &mut SketchEdit<'_>, at: P2) -> EntityUid {
    let id = edit.add_point(at);
    edit.def.entity_mut(id).unwrap().fixed = true;
    id
}

/// A line between two fixed points.
fn fixed_line(edit: &mut SketchEdit<'_>, a: P2, b: P2) -> EntityUid {
    let (start, end) = (fixed_point(edit, a), fixed_point(edit, b));
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

fn after(curve: EntityUid, point: EntityUid) -> HandleRef {
    HandleRef {
        curve,
        point,
        side: HandleSide::After,
    }
}

fn tip(solved: &Solved, h: HandleRef) -> P2 {
    handle_tip(&solved.fit_handles, h).expect("a handle of the solve")
}

fn dimension(edit: &mut SketchEdit<'_>, kind: DimensionKind, value: f64) -> ConstraintUid {
    edit.add_dimension(kind, Some(&ValueInput::Number(value)), false, None)
        .unwrap()
}

/// Solved, fully constrained, with nothing redundant or in conflict.
fn solved_in_full(edit: &SketchEdit<'_>) -> Solved {
    edit.def.check_definition().unwrap();
    let solved = edit.solved().unwrap();
    assert_eq!(solved.status.dof, 0, "{:?}", solved.status);
    assert!(solved.status.redundant.is_empty(), "{:?}", solved.status);
    assert!(solved.status.conflicts.is_empty(), "{:?}", solved.status);
    solved
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) < 1e-6
}

macro_rules! edit {
    ($edit:ident) => {
        let mut params = Parameters::default();
        #[allow(unused_mut)]
        let mut $edit =
            SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    };
}

#[test]
fn a_tip_is_written_as_its_handle_and_names_its_spline_and_fit_point() {
    let u = EntityUid;
    let h = after(u(4), u(3));
    let cases = [
        (
            serde_json::json!({"type": "coincident", "point": "c4:p3:after", "entity": "p9"}),
            ConstraintKind::Coincident {
                point: Ref::Tip(h),
                entity: Ref::Point(u(9)),
            },
            vec![Ref::Curve(u(4)), Ref::Point(u(3)), Ref::Point(u(9))],
        ),
        (
            serde_json::json!({"type": "horizontal_points", "a": "p9", "b": "c4:p3:after"}),
            ConstraintKind::HorizontalPoints {
                a: Ref::Point(u(9)),
                b: Ref::Tip(h),
            },
            vec![Ref::Point(u(9)), Ref::Curve(u(4)), Ref::Point(u(3))],
        ),
        (
            serde_json::json!({"type": "handle_equal", "a": "c4:p3:after", "b": "c7"}),
            ConstraintKind::HandleEqual {
                a: h,
                b: HandleTo::Line(u(7)),
            },
            vec![Ref::Curve(u(4)), Ref::Point(u(3)), Ref::Curve(u(7))],
        ),
        (
            serde_json::json!({"type": "handle_collinear", "handle": "c4:p3:after", "to": "c7"}),
            ConstraintKind::HandleCollinear {
                handle: h,
                to: HandleTo::Line(u(7)),
            },
            vec![Ref::Curve(u(4)), Ref::Point(u(3)), Ref::Curve(u(7))],
        ),
        (
            serde_json::json!({"type": "handle_tangent", "handle": "c4:p3:after", "curve": "c8"}),
            ConstraintKind::HandleTangent {
                handle: h,
                curve: u(8),
            },
            vec![Ref::Curve(u(4)), Ref::Point(u(3)), Ref::Curve(u(8))],
        ),
    ];
    for (json, kind, refs) in cases {
        assert_eq!(serde_json::to_value(&kind).unwrap(), json);
        let read: ConstraintKind = serde_json::from_value(json).unwrap();
        assert_eq!(read, kind);
        assert_eq!(read.refs(), refs);
        assert_eq!(read.handles(), vec![h]);
        assert!(!read.names_twice());
    }
    let json = serde_json::json!({"type": "distance", "a": "p9", "b": "c4:p3:after"});
    let read: DimensionKind = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), json);
    assert_eq!(read.handles(), vec![h]);
    // An entity id names no tip.
    assert!("c4:p3:after".parse::<Ref>().is_err());
    // Two handles of one spline are two things; the two sides of one fit
    // point, or a tip at its own fit point, are not.
    let equal = |b: HandleRef| ConstraintKind::HandleEqual {
        a: h,
        b: HandleTo::Handle(b),
    };
    assert!(!equal(after(u(4), u(5))).names_twice());
    assert!(equal(h.opposite()).names_twice());
    assert!(ConstraintKind::coincident(u(3), Ref::Tip(h)).names_twice());
}

#[test]
fn a_tip_held_on_a_point_takes_the_handle_there_and_leaves_the_point() {
    edit!(edit);
    let (c, p) = spline(&mut edit);
    let h = after(c, p[0]);
    // The point is free: the handle goes to it, not it to the handle.
    let target = edit.add_point([2.0, 5.0]);
    let id = edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Tip(h),
        entity: Ref::Point(target),
    });
    edit.def.check_new_constraint(id).unwrap();
    assert!(edit.place_handle(id));
    let solved = edit.solved().unwrap();
    assert!(near(solved.points[&target], [2.0, 5.0]));
    assert!(near(tip(&solved, h), [2.0, 5.0]));
    // The point's own freedom is all that is left.
    assert_eq!(solved.status.dof, 2, "{:?}", solved.status);
    // The curve still starts at its fit point, toward the tip.
    let start = solved.curves[&c].eval(0.0);
    assert!(near(start[0], FIT[0]));
    assert!(cross(start[1], [2.0, 5.0]).abs() < 1e-6 && dot(start[1], [2.0, 5.0]) > 0.0);
    // Fixed, the spline is fully constrained with it.
    edit.def.entity_mut(target).unwrap().fixed = true;
    solved_in_full(&edit);

    // The held tip does not move, and says why; its drag is fixed.
    let handles = tangent_handles(&edit.def, &edit.solved().unwrap(), c);
    assert_eq!(handles[0].drag, HandleDrag::Fixed);
    assert_eq!(handles[1].drag, HandleDrag::Free);
    let def = edit.def.clone();
    let error = edit
        .set_spline_tangent(
            c,
            p[0],
            TangentChange::Handle {
                side: HandleSide::After,
                to: [6.0, 1.0],
            },
        )
        .unwrap_err();
    assert!(error.contains("tip is held on a point"), "{error}");
    assert_eq!(edit.def, def, "nothing changed");
}

#[test]
fn a_tip_lies_on_a_line_and_on_a_circle_that_stays_where_it_is() {
    edit!(edit);
    let (c, p) = spline(&mut edit);
    let h = after(c, p[0]);
    let upright = fixed_line(&mut edit, [4.0, -20.0], [4.0, 20.0]);
    let center = edit.add_point([4.0, 6.0]);
    let circle = edit.add_curve(EntityKind::Circle {
        center,
        radius: 2.0,
        start: 0.0,
    });
    for on in [upright, circle] {
        let id = edit.add_constraint(ConstraintKind::Coincident {
            point: Ref::Tip(h),
            entity: Ref::Curve(on),
        });
        edit.def.check_new_constraint(id).unwrap();
        assert!(edit.place_handle(id));
    }
    let solved = edit.solved().unwrap();
    let at = tip(&solved, h);
    assert!((at[0] - 4.0).abs() < 1e-6, "{at:?}");
    assert!((dist(at, [4.0, 6.0]) - 2.0).abs() < 1e-6, "{at:?}");
    assert!(near(solved.points[&center], [4.0, 6.0]));
    assert!((solved.radii[&circle] - 2.0).abs() < 1e-6);
    // Only the circle's own freedom is left: its centre and its radius.
    assert_eq!(solved.status.dof, 3, "{:?}", solved.status);
}

#[test]
fn a_spline_held_by_its_fit_points_and_tip_relations_is_fully_constrained() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit);
    let target = fixed_point(&mut edit, [3.0, 7.0]);
    let level = fixed_line(&mut edit, [-5.0, -4.0], [40.0, -4.0]);
    // The start: level with the point, five to the right of its own fit
    // point.
    let start = after(c, p[0]);
    edit.add_constraint(ConstraintKind::HorizontalPoints {
        a: Ref::Point(target),
        b: Ref::Tip(start),
    });
    dimension(
        &mut edit,
        DimensionKind::HorizontalDistance {
            a: Ref::Point(p[0]),
            b: Ref::Tip(start),
            signed: false,
            reversed: false,
        },
        5.0,
    );
    // The second: a distance from the line and one from the point.
    let second = after(c, p[1]);
    let from_line = DimensionKind::PointLineDistance {
        point: Ref::Tip(second),
        line: level,
    };
    dimension(&mut edit, from_line.clone(), 12.0);
    let from_point = DimensionKind::Distance {
        a: Ref::Point(p[1]),
        b: Ref::Tip(second),
    };
    let own = dimension(&mut edit, from_point.clone(), 6.0);
    let solved = solved_in_full(&edit);
    assert!(
        near(tip(&solved, start), [5.0, 7.0]),
        "{:?}",
        tip(&solved, start)
    );
    let at = tip(&solved, second);
    assert!((at[1] - 8.0).abs() < 1e-6, "{at:?}");
    assert!((dist(at, FIT[1]) - 6.0).abs() < 1e-6, "{at:?}");
    assert!((measure(&from_line, &solved).unwrap() - 12.0).abs() < 1e-6);
    // A changed value moves the tip, not the fit point.
    edit.set_dimension(own, &ValueInput::Number(4.0)).unwrap();
    let solved = solved_in_full(&edit);
    assert!((measure(&from_point, &solved).unwrap() - 4.0).abs() < 1e-6);
    assert!(near(solved.points[&p[1]], FIT[1]));

    // Written and read again it is the same sketch.
    let (def, _) = edit.finish().unwrap();
    let named: SketchDef<String> = def
        .map_params(&mut |_, id| Ok::<String, String>(params.name(*id)))
        .unwrap();
    let text = serde_json::to_string(&named).unwrap();
    assert!(text.contains(&format!("\"{start}\"")), "{text}");
    let read: SketchDef<String> = serde_json::from_str(&text).unwrap();
    assert_eq!(read, named);
}

#[test]
fn a_handle_is_as_long_as_a_line_on_one_line_with_one_and_tangent_to_a_circle() {
    edit!(edit);
    let (c, p) = spline(&mut edit);
    let five = fixed_line(&mut edit, [0.0, -20.0], [3.0, -16.0]);
    let through_start = fixed_line(&mut edit, [-8.0, -6.0], [-4.0, -3.0]);
    let center = fixed_point(&mut edit, [20.0, 14.0]);
    let circle = edit.add_curve(EntityKind::Circle {
        center,
        radius: 6.0,
        start: 0.0,
    });
    dimension(&mut edit, DimensionKind::Radius { curve: circle }, 6.0);
    // The start: along the line, as long as the other.
    let start = after(c, p[0]);
    let long = edit.add_constraint(ConstraintKind::HandleEqual {
        a: start,
        b: HandleTo::Line(five),
    });
    assert!(edit.place_handle(long));
    assert_eq!(edit.solved().unwrap().status.dof, 1);
    // The third point's handle touches the circle, its length held.
    let third = after(c, p[2]);
    let touching = edit.add_constraint(ConstraintKind::HandleTangent {
        handle: third,
        curve: circle,
    });
    edit.def.check_new_constraint(touching).unwrap();
    assert!(edit.place_handle(touching));
    dimension(
        &mut edit,
        DimensionKind::HandleLength { handle: third },
        4.0,
    );
    assert_eq!(edit.solved().unwrap().status.dof, 1);
    edit.add_constraint(ConstraintKind::HandleParallel {
        handle: start,
        to: HandleTo::Line(through_start),
    });
    let solved = solved_in_full(&edit);
    let v = handle_vector(&solved.fit_handles, start).unwrap();
    assert!((norm(v) - 5.0).abs() < 1e-6, "{v:?}");
    let w = handle_vector(&solved.fit_handles, third).unwrap();
    let off = cross(w, sub([20.0, 14.0], FIT[2])).abs() / norm(w);
    assert!((off - 6.0).abs() < 1e-6, "{off}");
    // A drag of the tangent handle changes only a length, and that is
    // held: nothing.
    let handles = tangent_handles(&edit.def, &solved, c);
    assert_eq!(handles[2].drag, HandleDrag::Fixed);
}

#[test]
fn a_collinear_handle_runs_along_the_line_and_its_drag_keeps_to_it() {
    edit!(edit);
    let (c, p) = spline(&mut edit);
    // A line that moves: its far end is free.
    let end = edit.add_point([-9.0, -4.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: p[0],
        end,
        centerline: false,
    });
    let start = after(c, p[0]);
    let id = edit.add_constraint(ConstraintKind::HandleCollinear {
        handle: start,
        to: HandleTo::Line(line),
    });
    edit.def.check_new_constraint(id).unwrap();
    assert!(edit.place_handle(id));
    let solved = edit.solved().unwrap();
    assert!(solved.status.redundant.is_empty(), "{:?}", solved.status);
    assert!(near(solved.points[&end], [-9.0, -4.0]), "the line stays");
    let v = handle_vector(&solved.fit_handles, start).unwrap();
    assert!(cross(v, [9.0, 4.0]).abs() < 1e-6 * norm(v), "{v:?}");
    let handles = tangent_handles(&edit.def, &solved, c);
    assert_eq!(handles[0].drag, HandleDrag::Length);
    edit.set_spline_tangent(
        c,
        p[0],
        TangentChange::Handle {
            side: HandleSide::After,
            to: [9.0, 5.0],
        },
    )
    .unwrap();
    let dragged = edit.solved().unwrap();
    let w = handle_vector(&dragged.fit_handles, start).unwrap();
    assert!(cross(w, [9.0, 4.0]).abs() < 1e-6 * norm(w), "{w:?}");
    assert!((norm(w) - norm(v)).abs() > 0.1, "its length changed");
}

#[test]
fn relations_a_tip_cannot_have_are_refused_in_words() {
    edit!(edit);
    let (c, p) = spline(&mut edit);
    let line = fixed_line(&mut edit, [0.0, -5.0], [9.0, -5.0]);
    let def = edit.def.clone();
    let refused = |kind: ConstraintKind| {
        let mut d = def.clone();
        d.constraints
            .push(Constraint::new(ConstraintUid(90), kind.clone()));
        let early = d.check_new_constraint(ConstraintUid(90)).unwrap_err();
        let whole = d.check_definition().unwrap_err();
        assert!(!early.is_empty() && !whole.is_empty());
        early
    };
    let h = after(c, p[1]);
    let on = |tip: HandleRef, entity: Ref| ConstraintKind::Coincident {
        point: Ref::Tip(tip),
        entity,
    };
    let e = refused(on(h, Ref::Point(p[1])));
    assert!(e.contains("own fit point"), "{e}");
    let e = refused(on(h, Ref::Curve(c)));
    assert!(e.contains("own spline"), "{e}");
    let e = refused(on(h, Ref::Tip(h.opposite())));
    assert!(e.contains("share one tangent"), "{e}");
    let e = refused(on(after(c, p[3]), Ref::Curve(line)));
    assert!(e.contains("no handle after its end"), "{e}");
    let e = refused(on(after(line, p[1]), Ref::Point(p[0])));
    assert!(e.contains("is not a fit point spline"), "{e}");
    let e = refused(ConstraintKind::HandleTangent {
        handle: h,
        curve: line,
    });
    assert!(e.contains("is not a circle or an arc"), "{e}");
    let e = refused(ConstraintKind::HandleEqual {
        a: h,
        b: HandleTo::Line(c),
    });
    assert!(e.contains("is not a line"), "{e}");
    let e = refused(ConstraintKind::HandleCollinear {
        handle: h,
        to: HandleTo::Handle(h.opposite()),
    });
    assert!(e.contains("share one tangent"), "{e}");
    // Level with its own fit point is a level handle.
    let mut d = def.clone();
    d.constraints.push(Constraint::new(
        ConstraintUid(90),
        ConstraintKind::HorizontalPoints {
            a: Ref::Tip(h),
            b: Ref::Point(p[1]),
        },
    ));
    d.check_definition().unwrap();
}

#[test]
fn a_deleted_fit_point_and_a_copy_take_their_tip_relations_with_them() {
    edit!(edit);
    let (c, p) = spline(&mut edit);
    let target = edit.add_point([2.0, 5.0]);
    let h = after(c, p[1]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Tip(h),
        entity: Ref::Point(target),
    });
    let copies = edit
        .copy_entities(
            &[Ref::Curve(c), Ref::Point(target)],
            &Map2::translation([0.0, 50.0]),
            &BTreeSet::new(),
            true,
        )
        .unwrap();
    let copied = after(copies[&c], copies[&p[1]]);
    assert!(
        edit.def.constraints.iter().any(|k| k.kind
            == ConstraintKind::Coincident {
                point: Ref::Tip(copied),
                entity: Ref::Point(copies[&target]),
            }),
        "{:?}",
        edit.def.constraints
    );
    edit.remove(&[Item::Entity(Ref::Curve(c))]).unwrap();
    assert!(
        edit.def.constraints.iter().all(|k| k.kind.tips() != [h]),
        "{:?}",
        edit.def.constraints
    );
    assert!(
        edit.def
            .constraints
            .iter()
            .any(|k| k.kind.tips() == [copied])
    );
}

#[test]
fn auto_constrain_counts_a_tip_relation() {
    edit!(edit);
    let (c, p) = spline(&mut edit);
    let target = fixed_point(&mut edit, [2.0, 5.0]);
    let h = after(c, p[1]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Tip(h),
        entity: Ref::Point(target),
    });
    edit.auto_constrain(&AutoConstrainOptions {
        relations: false,
        ..AutoConstrainOptions::default()
    })
    .unwrap();
    // The other three tangents are held; this one is by its point.
    let named = |point: EntityUid| {
        edit.def
            .dimensions
            .iter()
            .filter(|d| d.kind.handles().iter().any(|h| h.point == point))
            .count()
    };
    assert_eq!(named(p[1]), 0, "{:?}", edit.def.dimensions);
    assert_eq!([named(p[0]), named(p[2]), named(p[3])], [2, 2, 2]);
    solved_in_full(&edit);
}

#[test]
fn a_conflict_names_the_handle() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit);
    let a = fixed_point(&mut edit, [2.0, 5.0]);
    let b = fixed_point(&mut edit, [6.0, 5.0]);
    let held = |on: EntityUid| ConstraintKind::Coincident {
        point: Ref::Tip(after(c, p[0])),
        entity: Ref::Point(on),
    };
    let there = edit.add_constraint(held(a));
    let (def, _) = edit.finish().unwrap();
    // A refusal names what was in the sketch before, not what the edit
    // itself adds: the second relation comes in an edit of its own.
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.add_constraint(held(b));
    let error = edit.finish().map(|_| ()).unwrap_err();
    assert!(
        error.contains("the Coincident between a spline handle and a point can't hold"),
        "{error}"
    );
    assert!(
        error.ends_with(&crate::conflict::trailer(&[there])),
        "{error}"
    );
}
