// SPDX-License-Identifier: MIT
//! Constraints and dimensions on the tangent handles of fit point splines
//! (mitcad#3619, cloud report #1259): their file form, a spline fully
//! constrained by handle dimensions and constraints alone (no
//! construction lines), a value edit that moves the handle while the curve
//! keeps its fit points, a handle length kept when a fit point moves, an
//! end a tangency holds (only the length free), both sides of a closed
//! spline's seam kept opposite, the solved tangent stored as the fit
//! point's own, the refusals, and splines without handle constraints
//! unchanged.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, cross, dist, dot, norm};
use crate::ids::FeatureUid;
use crate::modify::DragTarget;
use crate::parameters::Parameters;
use crate::solve::{Solved, SolverItem, measure};
use crate::spline_handles::{HandleRef, HandleTo, handle_vector};
use crate::spline_tangents::HandleSide;
use crate::values::ValueInput;

const FIT: [P2; 4] = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]];

/// A fit point spline through `places`, its points fixed where `fixed`
/// says: the spline and its points.
fn spline(
    edit: &mut SketchEdit<'_>,
    places: &[P2],
    closed: bool,
    fixed: impl Fn(usize) -> bool,
) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    for (i, p) in points.iter().enumerate() {
        if fixed(i) {
            edit.def.entity_mut(*p).unwrap().fixed = true;
        }
    }
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed,
        tangents: Vec::new(),
    });
    (id, points)
}

fn handle(curve: EntityUid, point: EntityUid, side: HandleSide) -> HandleRef {
    HandleRef { curve, point, side }
}

fn vector(solved: &Solved, h: HandleRef) -> P2 {
    handle_vector(&solved.fit_handles, h).expect("a handle of the solve")
}

/// The solved curve passes through every place.
fn passes_through(solved: &Solved, curve: EntityUid, places: &[P2]) {
    let c = &solved.curves[&curve];
    for p in places {
        let (t, _) = c.closest(*p);
        assert!(dist(c.eval(t)[0], *p) <= 1e-6, "{p:?} is off the curve");
    }
}

fn length(edit: &mut SketchEdit<'_>, h: HandleRef, value: f64) -> ConstraintUid {
    edit.add_dimension(
        DimensionKind::HandleLength { handle: h },
        Some(&ValueInput::Number(value)),
        false,
        None,
    )
    .unwrap()
}

#[test]
fn handle_relations_read_and_write_their_file_form() {
    let c: Constraint = serde_json::from_str(
        r#"{"id": "k5", "type": "handle_parallel", "handle": "c4:p3:after", "to": "c7"}"#,
    )
    .unwrap();
    let h = handle(EntityUid(4), EntityUid(3), HandleSide::After);
    assert_eq!(
        c.kind,
        ConstraintKind::HandleParallel {
            handle: h,
            to: HandleTo::Line(EntityUid(7)),
        }
    );
    assert_eq!(c.kind.type_name(), "handle_parallel");
    assert_eq!(
        c.kind.refs(),
        vec![
            Ref::Curve(EntityUid(4)),
            Ref::Point(EntityUid(3)),
            Ref::Curve(EntityUid(7))
        ]
    );
    let equal: Constraint = serde_json::from_str(
        r#"{"id": "k6", "type": "handle_equal", "a": "c4:p3:after", "b": "c4:p5:before"}"#,
    )
    .unwrap();
    assert_eq!(equal.kind.handles().len(), 2);
    assert_eq!(
        serde_json::to_value(&equal).unwrap()["b"],
        serde_json::json!("c4:p5:before")
    );

    let d: Dimension<String> = serde_json::from_str(
        r#"{"id": "k8", "type": "handle_angle", "handle": "c4:p3:before", "to": "c4:p5:after", "reverse": true, "value": "d1"}"#,
    )
    .unwrap();
    assert_eq!(d.kind.type_name(), "handle_angle");
    assert_eq!(d.slot(), "dimensions[k8].handle_angle");
    assert!(d.kind.is_angular());
    assert_eq!(d.kind.range(), ValueRange::Angle);
    assert_eq!(
        serde_json::to_value(&d).unwrap(),
        serde_json::json!({"id": "k8", "type": "handle_angle", "handle": "c4:p3:before",
                           "to": "c4:p5:after", "reverse": true, "value": "d1"})
    );
    let l: Dimension<String> = serde_json::from_str(
        r#"{"id": "k9", "type": "handle_length", "handle": "c4:p3:after", "value": "d2"}"#,
    )
    .unwrap();
    assert!(!l.kind.is_angular());
    assert_eq!(l.slot(), "dimensions[k9].handle_length");
    // A handle names a spline, a fit point and a side.
    assert!(
        serde_json::from_str::<Constraint>(
            r#"{"id": "k5", "type": "handle_horizontal", "handle": "c4:p3"}"#
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<Constraint>(
            r#"{"id": "k5", "type": "handle_horizontal", "handle": "c4:p3:middle"}"#
        )
        .is_err()
    );
}

#[test]
fn handle_dimensions_and_constraints_fully_constrain_a_spline_without_construction_lines() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, false, |_| true);
    let before = edit.solved().unwrap();
    // Fit points fixed: the spline is fully constrained already, and its
    // automatic tangents have no unknowns.
    assert_eq!(before.status.dof, 0);
    let start = handle(c, p[0], HandleSide::After);
    let inner_after = handle(c, p[2], HandleSide::After);
    let inner_before = handle(c, p[2], HandleSide::Before);

    // A start handle level and 5 mm long, an inner handle at 60 degrees to
    // it and 4 mm long on its other side.
    edit.add_constraint(ConstraintKind::HandleHorizontal { handle: start });
    let free = edit.solved().unwrap();
    // Each named fit point's tangent is free: two unknowns, one taken.
    assert_eq!(free.status.dof, 1);
    let start_length = length(&mut edit, start, 5.0);
    let angle = edit
        .add_dimension(
            DimensionKind::HandleAngle {
                handle: inner_after,
                to: HandleTo::Handle(start),
                reverse: false,
            },
            Some(&ValueInput::Number(60f64.to_radians())),
            false,
            None,
        )
        .unwrap();
    length(&mut edit, inner_before, 4.0);
    let solved = edit.solved().unwrap();
    assert_eq!(solved.status.dof, 0, "{:?}", solved.status);
    assert!(solved.status.conflicts.is_empty());
    assert!(solved.status.redundant.is_empty());
    passes_through(&solved, c, &FIT);

    let s = vector(&solved, start);
    assert!(s[1].abs() < 1e-6 && (norm(s) - 5.0).abs() < 1e-6, "{s:?}");
    let a = vector(&solved, inner_after);
    let b = vector(&solved, inner_before);
    assert!((norm(b) - 4.0).abs() < 1e-6, "{b:?}");
    // The two sides of the inner point share its tangent.
    assert!(cross(a, b).abs() < 1e-6 * norm(a) * norm(b) && dot(a, b) < 0.0);
    let measured = measure(
        &DimensionKind::HandleAngle {
            handle: inner_after,
            to: HandleTo::Handle(start),
            reverse: false,
        },
        &solved,
    )
    .unwrap();
    assert!((measured - 60f64.to_radians()).abs() < 1e-6, "{measured}");

    // Editing a value moves the handle; the curve keeps its fit points.
    edit.set_dimension(start_length, &ValueInput::Number(8.0))
        .unwrap();
    edit.set_dimension(angle, &ValueInput::Number(45f64.to_radians()))
        .unwrap();
    let edited = edit.solved().unwrap();
    assert_eq!(edited.status.dof, 0);
    passes_through(&edited, c, &FIT);
    assert!((norm(vector(&edited, start)) - 8.0).abs() < 1e-6);
    let a = vector(&edited, inner_after);
    let s = vector(&edited, start);
    let turned = cross(a, s).abs().atan2(dot(a, s));
    assert!((turned - 45f64.to_radians()).abs() < 1e-6, "{turned}");

    // The solved tangents are stored as the fit points' own, so that the
    // curve keeps its shape when the handle constraints go.
    let (def, _) = edit.finish().unwrap();
    let EntityKind::FittedSpline { tangents, .. } = &def.entity(c).unwrap().kind else {
        panic!("a fit point spline");
    };
    let own: Vec<EntityUid> = tangents.iter().map(|t| t.point).collect();
    assert!(own.contains(&p[0]) && own.contains(&p[2]), "{own:?}");
    assert!(!own.contains(&p[1]) && !own.contains(&p[3]), "{own:?}");

    // Saved and read again it keeps the same handles. The file form names
    // its parameters.
    let named: SketchDef<String> = def
        .map_params(&mut |_, id| Ok::<String, String>(params.name(*id)))
        .unwrap();
    let text = serde_json::to_string(&named).unwrap();
    let read: SketchDef<String> = serde_json::from_str(&text).unwrap();
    assert_eq!(read, named);
}

#[test]
fn a_spline_without_handle_relations_keeps_its_shape_and_stores_no_tangents() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, false, |_| true);
    let plain = edit.solved().unwrap();
    // A driven handle dimension measures without freeing anything.
    let h = handle(c, p[1], HandleSide::After);
    edit.add_dimension(DimensionKind::HandleLength { handle: h }, None, true, None)
        .unwrap();
    let measured = edit.solved().unwrap();
    assert_eq!(measured.curves[&c], plain.curves[&c]);
    assert_eq!(measured.status.dof, 0);
    assert!(measured.tangents.is_empty());
    assert!(measure(&DimensionKind::HandleLength { handle: h }, &measured).unwrap() > 0.0);
    // A freed tangent starts where the automatic one was: the same curve.
    edit.add_constraint(ConstraintKind::HandleHorizontal {
        handle: handle(c, p[2], HandleSide::After),
    });
    let freed = edit.solved().unwrap();
    passes_through(&freed, c, &FIT);
    let (def, _) = edit.finish().unwrap();
    let EntityKind::FittedSpline { tangents, .. } = &def.entity(c).unwrap().kind else {
        panic!("a fit point spline");
    };
    assert_eq!(tangents.len(), 1);
    assert_eq!(tangents[0].point, p[2]);
}

#[test]
fn a_handle_length_holds_when_the_next_fit_point_moves() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // The second fit point is free to move.
    let (c, p) = spline(&mut edit, &FIT, false, |i| i != 1);
    let start = handle(c, p[0], HandleSide::After);
    edit.add_constraint(ConstraintKind::HandleHorizontal { handle: start });
    length(&mut edit, start, 6.0);
    edit.drag(&[DragTarget::Point(p[1], [12.0, 16.0])]).unwrap();
    let solved = edit.solved().unwrap();
    let moved = solved.points[&p[1]];
    assert!(dist(moved, [10.0, 10.0]) > 1.0, "{moved:?}");
    let s = vector(&solved, start);
    assert!((norm(s) - 6.0).abs() < 1e-6 && s[1].abs() < 1e-6, "{s:?}");
    passes_through(&solved, c, &[FIT[0], moved, FIT[2], FIT[3]]);
}

#[test]
fn an_end_a_tangency_holds_keeps_its_direction_and_only_its_length_is_free() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, false, |_| true);
    // A level line from the spline's end on, the end tangent to it.
    let tip = edit.add_point([40.0, 10.0]);
    edit.def.entity_mut(tip).unwrap().fixed = true;
    let line = edit.add_curve(EntityKind::Line {
        start: p[3],
        end: tip,
        centerline: false,
    });
    edit.add_constraint(ConstraintKind::Tangent {
        a: line,
        b: c,
        at: Some(p[3]),
    });
    let end = handle(c, p[3], HandleSide::Before);
    length(&mut edit, end, 7.0);
    let solved = edit.solved().unwrap();
    assert_eq!(solved.status.dof, 0, "{:?}", solved.status);
    assert!(solved.status.conflicts.is_empty());
    let v = vector(&solved, end);
    // Before the end, against the line's direction, 7 mm long.
    assert!(
        v[1].abs() < 1e-6 && v[0] < 0.0 && (norm(v) - 7.0).abs() < 1e-6,
        "{v:?}"
    );
    passes_through(&solved, c, &FIT);
    // Level already: a handle horizontal there follows from the tangency.
    let level = edit.add_constraint(ConstraintKind::HandleHorizontal { handle: end });
    let redundant = edit.solved().unwrap();
    assert!(
        redundant
            .status
            .redundant_sets
            .iter()
            .flatten()
            .any(|i| *i == SolverItem::Constraint(level))
            || redundant
                .status
                .redundant
                .contains(&SolverItem::Constraint(level)),
        "{:?}",
        redundant.status
    );
}

#[test]
fn the_two_sides_of_a_closed_splines_seam_stay_opposite() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let square = [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]];
    let (c, p) = spline(&mut edit, &square, true, |_| true);
    let after = handle(c, p[0], HandleSide::After);
    let before = handle(c, p[0], HandleSide::Before);
    edit.add_constraint(ConstraintKind::HandleVertical { handle: after });
    length(&mut edit, before, 5.0);
    let solved = edit.solved().unwrap();
    assert_eq!(solved.status.dof, 0, "{:?}", solved.status);
    passes_through(&solved, c, &square);
    let (a, b) = (vector(&solved, after), vector(&solved, before));
    assert!(a[0].abs() < 1e-6 && b[0].abs() < 1e-6, "{a:?} {b:?}");
    assert!(dot(a, b) < 0.0 && (norm(b) - 5.0).abs() < 1e-6);
}

#[test]
fn equal_handles_take_one_length() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, false, |_| true);
    let a = handle(c, p[1], HandleSide::After);
    let b = handle(c, p[2], HandleSide::Before);
    for h in [a, b] {
        edit.add_constraint(ConstraintKind::HandleHorizontal { handle: h });
    }
    edit.add_constraint(ConstraintKind::HandleEqual {
        a,
        b: HandleTo::Handle(b),
    });
    length(&mut edit, a, 3.0);
    let solved = edit.solved().unwrap();
    assert_eq!(solved.status.dof, 0, "{:?}", solved.status);
    let (va, vb) = (vector(&solved, a), vector(&solved, b));
    assert!((norm(va) - 3.0).abs() < 1e-6 && (norm(vb) - 3.0).abs() < 1e-6);
    passes_through(&solved, c, &FIT);
}

#[test]
fn handles_a_spline_does_not_have_are_refused() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, false, |_| true);
    let other = edit.add_point([50.0, 0.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: p[0],
        end: other,
        centerline: false,
    });
    let def = edit.def.clone();
    let refused = |kind: ConstraintKind| {
        let mut d = def.clone();
        d.constraints.push(Constraint::new(ConstraintUid(90), kind));
        d.check_definition().unwrap_err()
    };
    // No handle before an open spline's start, none after its end.
    let e = refused(ConstraintKind::HandleHorizontal {
        handle: handle(c, p[0], HandleSide::Before),
    });
    assert!(e.contains("no handle before its start"), "{e}");
    let e = refused(ConstraintKind::HandleVertical {
        handle: handle(c, p[3], HandleSide::After),
    });
    assert!(e.contains("no handle after its end"), "{e}");
    // A point that is no fit point of it, a curve that is no fit point
    // spline.
    let e = refused(ConstraintKind::HandleHorizontal {
        handle: handle(c, other, HandleSide::After),
    });
    assert!(e.contains("is not a fit point"), "{e}");
    let e = refused(ConstraintKind::HandleHorizontal {
        handle: handle(line, p[0], HandleSide::After),
    });
    assert!(e.contains("is not a fit point spline"), "{e}");
    // The two sides of a fit point share one tangent.
    let e = refused(ConstraintKind::HandleEqual {
        a: handle(c, p[1], HandleSide::Before),
        b: HandleTo::Handle(handle(c, p[1], HandleSide::After)),
    });
    assert!(e.contains("share one tangent"), "{e}");
    let e = refused(ConstraintKind::HandleParallel {
        handle: handle(c, p[1], HandleSide::Before),
        to: HandleTo::Handle(handle(c, p[1], HandleSide::After)),
    });
    assert!(e.contains("share one tangent"), "{e}");
    // A handle relation refers to a line or a handle.
    let e = refused(ConstraintKind::HandlePerpendicular {
        handle: handle(c, p[1], HandleSide::After),
        to: HandleTo::Line(c),
    });
    assert!(e.contains("is not a line"), "{e}");
}
