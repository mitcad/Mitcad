// SPDX-License-Identifier: MIT
//! Auto Constrain holds every fit point spline tangent (mitcad#4728, cloud
//! report #1880, a follow-up of mitcad#4567): an own or automatic tangent,
//! which the solve takes as given and a handle drag still changed, gets
//! the handle length and the handle angle that hold it at what it is; an
//! end a tangency holds gets only its length, an end a smooth join holds
//! nothing. The freedom stays as it was, the spline keeps its shape, a
//! second run adds nothing, and every handle then refuses a drag in
//! words. A handle drag keeps to the handle's own dimensions: a length
//! held, it turns; an angle held, it changes its length. Relations-only
//! runs and equation curves get no handle dimensions, and a drag of a
//! handle without relations is as before.

use super::*;
use crate::auto_constrain::AutoConstrainOptions;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::equation::{EquationInput, EquationMode};
use crate::expr::{ParamSpec, Unit};
use crate::geometry::{P2, add, dist, dot, norm, sub, unit};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::solve::{Solved, measure};
use crate::spline_handles::{HandleRef, HandleTo};
use crate::spline_tangents::{
    FitTangent, HandleDrag, HandleSide, TangentChange, TangentHandle, tangent_handles,
};
use crate::values::ValueInput;

/// Fit points away from the origin and the axes, so that no relation to
/// them holds.
const FIT: [P2; 4] = [[5.0, 5.0], [15.0, 15.0], [25.0, 5.0], [35.0, 15.0]];

/// A fit point spline through `places` with the own tangents `own` (by
/// fit point index), every fit point fixed when `fixed`: the spline and
/// its points.
fn spline(
    edit: &mut SketchEdit<'_>,
    places: &[P2],
    own: &[(usize, P2)],
    fixed: bool,
) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    if fixed {
        for p in &points {
            edit.def.entity_mut(*p).unwrap().fixed = true;
        }
    }
    let tangents = own
        .iter()
        .map(|(j, t)| FitTangent {
            point: points[*j],
            tangent: *t,
        })
        .collect();
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed: false,
        tangents,
    });
    (id, points)
}

fn handles(edit: &SketchEdit<'_>, curve: EntityUid) -> Vec<TangentHandle> {
    tangent_handles(&edit.def, &edit.solved().unwrap(), curve)
}

fn handle(curve: EntityUid, point: EntityUid, side: HandleSide) -> HandleRef {
    HandleRef { curve, point, side }
}

/// A driving dimension `kind` at the value it measures now.
fn as_is(edit: &mut SketchEdit<'_>, kind: DimensionKind) {
    let now = measure(&kind, &edit.solved().unwrap()).unwrap();
    edit.add_dimension(kind, Some(&ValueInput::Number(now)), false, None)
        .unwrap();
}

fn dimensions_only() -> AutoConstrainOptions {
    AutoConstrainOptions {
        relations: false,
        ..AutoConstrainOptions::default()
    }
}

/// How many driving handle lengths and handle angles name the fit point
/// `point` of `curve` (either side).
fn held_by(edit: &SketchEdit<'_>, curve: EntityUid, point: EntityUid) -> (usize, usize) {
    let ours = |h: &HandleRef| h.curve == curve && h.point == point;
    let mut out = (0, 0);
    for d in edit.def.dimensions.iter().filter(|d| d.value.is_some()) {
        match &d.kind {
            DimensionKind::HandleLength { handle } if ours(handle) => out.0 += 1,
            DimensionKind::HandleAngle { handle, .. } if ours(handle) => out.1 += 1,
            _ => {}
        }
    }
    out
}

/// The spline's curve in `after` within `tol` of its curve in `before`.
fn same_shape(before: &Solved, after: &Solved, curve: EntityUid, tol: f64) {
    let (a, b) = (&before.curves[&curve], &after.curves[&curve]);
    let (lo, hi) = a.domain();
    for i in 0..=40 {
        let p = a.point(lo + (hi - lo) * i as f64 / 40.0);
        let (_, off) = b.closest(p);
        assert!(
            off <= tol,
            "{p:?} is {off} mm off the curve\n before: {}\n after: {}",
            trace(before, curve),
            trace(after, curve)
        );
    }
}

/// A solve's state as a failure message shows it: the status, the
/// points, the free tangents and the handles of `curve`.
fn trace(solved: &Solved, curve: EntityUid) -> String {
    format!(
        "status {:?}; points {:?}; free tangents {:?}; handles {:?}",
        solved.status,
        solved.points,
        solved.tangents.get(&curve),
        solved.fit_handles.get(&curve)
    )
}

/// What Auto Constrain promises a spline (`Run::keeps_splines`): its shape
/// in `after` within `tol` plus the farthest its fit points `fit` moved of
/// its shape in `start`, the solve the run started from, at the fractions
/// of its parameter range the run checks (33 places); every fit point
/// within `tol` of where it started. `what` names the case in a failure.
fn kept_shape(
    what: &str,
    start: &Solved,
    after: &Solved,
    curve: EntityUid,
    fit: &[EntityUid],
    tol: f64,
) {
    let say = || {
        format!(
            "{what}\n start: {}\n after: {}",
            trace(start, curve),
            trace(after, curve)
        )
    };
    let moved = fit
        .iter()
        .map(|p| dist(start.points[p], after.points[p]))
        .fold(0.0, f64::max);
    assert!(moved <= tol, "a fit point moved {moved} mm: {}", say());
    let (a, b) = (&start.curves[&curve], &after.curves[&curve]);
    let (lo, hi) = a.domain();
    for i in 0..=32 {
        let p = a.point(lo + (hi - lo) * i as f64 / 32.0);
        let (_, off) = b.closest(p);
        assert!(
            off <= tol + moved,
            "{p:?} is {off} mm off the curve (its fit points moved {moved} mm): {}",
            say()
        );
    }
}

/// The side a fit point's handle has (after it, before it at an open
/// spline's end) and its tip there.
fn tip(h: &TangentHandle) -> (HandleSide, P2) {
    match (h.after, h.before) {
        (Some(after), _) => (HandleSide::After, after),
        (None, Some(before)) => (HandleSide::Before, before),
        (None, None) => panic!("a handle without tips: {h:?}"),
    }
}

/// Every handle of `curve` dragged a little: each refused in words, and
/// the sketch as it was.
fn no_handle_moves(edit: &mut SketchEdit<'_>, curve: EntityUid) {
    let before = edit.solved().unwrap();
    let def = edit.def.clone();
    for h in handles(edit, curve) {
        assert_eq!(h.drag, HandleDrag::Fixed, "{h:?}");
        let (side, at) = tip(&h);
        let error = edit
            .set_spline_tangent(
                curve,
                h.point,
                TangentChange::Handle {
                    side,
                    to: add(at, [4.0, 3.0]),
                },
            )
            .expect_err("a held handle does not move");
        assert!(
            error.contains("hold this handle's length and direction"),
            "{error}"
        );
    }
    assert_eq!(edit.def, def, "nothing changed");
    same_shape(&before, &edit.solved().unwrap(), curve, 1e-9);
}

#[test]
fn a_sketch_like_the_reported_one_gets_every_tangent_held_and_no_handle_moves() {
    // As reported: a spline through six points from the origin, one on
    // the y axis, an own tangent at the fourth; every fit point placed by
    // its distances from the origin; a line from the first fit point held
    // tangent to the spline, with a horizontal distance and a length.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let origin = edit.origin();
    let y_axis = edit.axis(SketchAxis::Y);
    let places: [P2; 5] = [
        [0.0, 40.77],
        [28.66, 50.85],
        [92.70, 20.39],
        [72.91, -60.20],
        [-75.91, -65.36],
    ];
    let mut fit = vec![origin];
    fit.extend(places.iter().map(|p| edit.add_point(*p)));
    let c = edit.add_curve(EntityKind::FittedSpline {
        points: fit.clone(),
        closed: false,
        tangents: vec![FitTangent {
            point: fit[3],
            tangent: [0.3468, -0.6980],
        }],
    });
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(fit[1]),
        entity: Ref::Curve(y_axis),
    });
    let o = Ref::Point(origin);
    as_is(
        &mut edit,
        DimensionKind::VerticalDistance {
            a: o,
            b: Ref::Point(fit[1]),
            signed: false,
            reversed: false,
        },
    );
    for p in &fit[2..] {
        let b = Ref::Point(*p);
        as_is(
            &mut edit,
            DimensionKind::HorizontalDistance {
                a: o,
                b,
                signed: false,
                reversed: false,
            },
        );
        as_is(
            &mut edit,
            DimensionKind::VerticalDistance {
                a: o,
                b,
                signed: false,
                reversed: false,
            },
        );
    }
    let far = edit.add_point([18.42, -38.77]);
    let line = edit.add_curve(EntityKind::Line {
        start: origin,
        end: far,
        centerline: false,
    });
    edit.add_constraint(ConstraintKind::Tangent {
        a: line,
        b: c,
        at: None,
    });
    as_is(
        &mut edit,
        DimensionKind::HorizontalDistance {
            a: o,
            b: Ref::Point(far),
            signed: false,
            reversed: false,
        },
    );
    as_is(&mut edit, DimensionKind::Length { line });
    let before = edit.solved().unwrap();
    before.store(&mut edit.def.entities);
    assert!(before.status.redundant.is_empty(), "{:?}", before.status);
    assert!(before.status.conflicts.is_empty(), "{:?}", before.status);
    // The handles moved before (the solve took their tangents as given).
    assert!(
        handles(&edit, c)
            .iter()
            .all(|h| h.drag != HandleDrag::Fixed),
        "{:?}",
        handles(&edit, c)
    );

    let made = edit
        .auto_constrain(&AutoConstrainOptions::default())
        .unwrap();
    assert_eq!(made.dof, 0, "{made:?}");
    let after = edit.solved().unwrap();
    assert_eq!(after.status.dof, 0, "{:?}", after.status);
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    assert!(after.status.conflicts.is_empty(), "{:?}", after.status);
    // Every fit point's tangent held: a length and an angle, the end the
    // tangency holds its length only.
    for (j, p) in fit.iter().enumerate() {
        let want = if j == 0 { (1, 0) } else { (1, 1) };
        assert_eq!(held_by(&edit, c, *p), want, "fit point {j}: {made:?}");
    }
    same_shape(&before, &after, c, 0.01);
    for (id, at) in &before.points {
        assert!(dist(after.points[id], *at) <= 0.01, "{id:?} moved");
    }
    // Their values are what the handles had.
    for d in &edit.def.dimensions {
        let value = edit.params.value(d.value.unwrap()).unwrap();
        let measured = measure(&d.kind, &after).unwrap();
        assert!(
            (value - measured).abs() < 1e-6,
            "{d:?}: {value} vs {measured}"
        );
    }

    // No handle moves now.
    no_handle_moves(&mut edit, c);

    // A second run adds nothing.
    let again = edit
        .auto_constrain(&AutoConstrainOptions::default())
        .unwrap();
    assert!(again.dimensions.is_empty(), "{again:?}");
    assert!(again.constraints.is_empty(), "{again:?}");
    assert_eq!(again.dof, 0);
}

#[test]
fn own_and_automatic_tangents_are_held_without_new_freedom() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // Fixed fit points: the sketch is fully constrained, yet every handle
    // dragged; the second point's tangent is its own.
    let (c, p) = spline(&mut edit, &FIT, &[(1, [1.0, 0.4])], true);
    let before = edit.solved().unwrap();
    assert_eq!(before.status.dof, 0);
    let was = handles(&edit, c);
    assert!(was.iter().all(|h| h.drag == HandleDrag::Free), "{was:?}");

    let made = edit.auto_constrain(&dimensions_only()).unwrap();
    assert_eq!(made.dof, 0, "{made:?}");
    assert_eq!(made.added.get("handle_length"), Some(&4), "{made:?}");
    assert_eq!(made.added.get("handle_angle"), Some(&4), "{made:?}");
    for id in &p {
        assert_eq!(held_by(&edit, c, *id), (1, 1));
    }
    let after = edit.solved().unwrap();
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    same_shape(&before, &after, c, 1e-6);
    // The tangents are what they were, the own one too.
    let now = handles(&edit, c);
    for (a, b) in was.iter().zip(&now) {
        assert!(dist(a.tangent, b.tangent) < 1e-6, "{a:?} vs {b:?}");
    }
    assert!(dist(now[1].tangent, [1.0, 0.4]) < 1e-6, "{:?}", now[1]);
    // The angles go to the x axis, their values beside the handles.
    for d in &edit.def.dimensions {
        if let DimensionKind::HandleAngle { to, .. } = &d.kind {
            let HandleTo::Line(axis) = to else {
                panic!("an angle to an axis: {to:?}");
            };
            assert!(edit.def.entity(*axis).unwrap().axis.is_some());
        }
        assert!(d.text.is_some(), "a placed value: {d:?}");
    }

    no_handle_moves(&mut edit, c);
    let again = edit.auto_constrain(&dimensions_only()).unwrap();
    assert!(again.dimensions.is_empty(), "{again:?}");
}

/// A fixed line from (-10, 0) to (0, 0) and a spline from there through
/// (10, 5) and (20, 0), joined by a tangent constraint (every fit point
/// fixed) or a smooth one (its start fixed with the line, the others
/// free).
fn joined(edit: &mut SketchEdit<'_>, smooth: bool) -> (EntityUid, Vec<EntityUid>) {
    let a = edit.add_point([-10.0, 0.0]);
    let (c, points) = spline(edit, &[[0.0, 0.0], [10.0, 5.0], [20.0, 0.0]], &[], false);
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: points[0],
        centerline: false,
    });
    let held = if smooth { 1 } else { points.len() };
    for id in [a, line].iter().chain(&points[..held]) {
        edit.def.entity_mut(*id).unwrap().fixed = true;
    }
    edit.add_constraint(if smooth {
        ConstraintKind::Smooth {
            a: line,
            b: c,
            at: None,
        }
    } else {
        ConstraintKind::Tangent {
            a: line,
            b: c,
            at: None,
        }
    });
    (c, points)
}

#[test]
fn an_end_a_tangency_holds_gets_its_length_and_a_smooth_end_nothing() {
    // The tangency's end: its length; the others a length and an angle.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = joined(&mut edit, false);
    assert_eq!(handles(&edit, c)[0].drag, HandleDrag::Length);
    let before = edit.solved().unwrap();
    let made = edit.auto_constrain(&dimensions_only()).unwrap();
    assert_eq!(made.dof, 0, "{made:?}");
    assert_eq!(held_by(&edit, c, p[0]), (1, 0));
    assert_eq!(held_by(&edit, c, p[1]), (1, 1));
    assert_eq!(held_by(&edit, c, p[2]), (1, 1));
    let after = edit.solved().unwrap();
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    assert!(after.status.conflicts.is_empty(), "{:?}", after.status);
    // Every fit point fixed: the run starts from this very solve.
    kept_shape("the tangency's spline", &before, &after, c, &p, 0.01);
    no_handle_moves(&mut edit, c);

    // The smooth join's end: nothing, its handle still held by the join.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = joined(&mut edit, true);
    assert_eq!(handles(&edit, c)[0].drag, HandleDrag::Held);
    let first = edit.solved().unwrap();
    first.store(&mut edit.def.entities);
    // The run starts from a solve of what is stored, not from the first
    // solve. Only the first fit point is fixed, and every solve starts the
    // spline's control points from the fit points' natural curve, which
    // the smooth join does not keep, so a solve of this sketch can move
    // the free fit points again (a bundle check saw the shape after the
    // run 0.024 mm off the first solve's). The run's promise is against
    // its start.
    let start = edit.solved().unwrap();
    let made = edit.auto_constrain(&dimensions_only()).unwrap();
    assert_eq!(held_by(&edit, c, p[0]), (0, 0), "{made:?}");
    assert_eq!(held_by(&edit, c, p[1]), (1, 1), "{made:?}");
    assert_eq!(held_by(&edit, c, p[2]), (1, 1), "{made:?}");
    let after = edit.solved().unwrap();
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    assert!(after.status.conflicts.is_empty(), "{:?}", after.status);
    assert_eq!(handles(&edit, c)[0].drag, HandleDrag::Held);
    kept_shape(
        &format!(
            "the smooth join's spline (made {made:?}; first solve {})",
            trace(&first, c)
        ),
        &start,
        &after,
        c,
        &p,
        0.01,
    );
}

#[test]
fn a_handle_drag_keeps_to_its_dimensions() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, &[], true);
    let x_axis = edit.axis(SketchAxis::X);
    let sized = handle(c, p[1], HandleSide::After);
    let turned = handle(c, p[2], HandleSide::After);
    as_is(&mut edit, DimensionKind::HandleLength { handle: sized });
    as_is(
        &mut edit,
        DimensionKind::HandleAngle {
            handle: turned,
            to: HandleTo::Line(x_axis),
            reverse: false,
        },
    );
    let h = handles(&edit, c);
    assert_eq!(h[0].drag, HandleDrag::Free);
    assert_eq!(h[1].drag, HandleDrag::Turn);
    assert_eq!(h[2].drag, HandleDrag::Length);
    assert_eq!(h[3].drag, HandleDrag::Free);

    // A length held: the drag turns the tangent to the pointer, its length
    // as it was.
    let to = add(h[1].at, [3.0, -4.0]);
    edit.set_spline_tangent(
        c,
        p[1],
        TangentChange::Handle {
            side: HandleSide::After,
            to,
        },
    )
    .unwrap();
    let now = handles(&edit, c);
    assert!(
        dot(unit(now[1].tangent), unit(sub(to, h[1].at))) > 1.0 - 1e-9,
        "{:?}",
        now[1]
    );
    assert!((norm(now[1].tangent) - norm(h[1].tangent)).abs() < 1e-9);
    let solved = edit.solved().unwrap();
    let length = edit
        .def
        .dimensions
        .iter()
        .find(|d| matches!(d.kind, DimensionKind::HandleLength { .. }))
        .unwrap();
    let value = edit.params.value(length.value.unwrap()).unwrap();
    assert!((measure(&length.kind, &solved).unwrap() - value).abs() < 1e-6);

    // An angle held: the drag changes the length only.
    let to = add(h[2].at, [12.0, 2.0]);
    edit.set_spline_tangent(
        c,
        p[2],
        TangentChange::Handle {
            side: HandleSide::After,
            to,
        },
    )
    .unwrap();
    let now = handles(&edit, c);
    assert!(
        dist(unit(now[2].tangent), unit(h[2].tangent)) < 1e-9,
        "{:?}",
        now[2]
    );
    assert!((norm(now[2].tangent) - norm(h[2].tangent)).abs() > 1e-3);

    // Both held: refused in words, nothing changes.
    as_is(
        &mut edit,
        DimensionKind::HandleAngle {
            handle: sized,
            to: HandleTo::Line(x_axis),
            reverse: false,
        },
    );
    let def = edit.def.clone();
    let error = edit
        .set_spline_tangent(
            c,
            p[1],
            TangentChange::Handle {
                side: HandleSide::After,
                to: add(h[1].at, [-2.0, 5.0]),
            },
        )
        .unwrap_err();
    assert!(
        error.contains("hold this handle's length and direction"),
        "{error}"
    );
    assert_eq!(edit.def, def);

    // A handle without relations moves as before: its own tangent is the
    // tip's offset times three over the stretch's chord.
    let to = add(h[0].at, [2.0, 1.0]);
    edit.set_spline_tangent(
        c,
        p[0],
        TangentChange::Handle {
            side: HandleSide::After,
            to,
        },
    )
    .unwrap();
    let chord = dist(FIT[0], FIT[1]);
    let EntityKind::FittedSpline { tangents, .. } = &edit.def.entity(c).unwrap().kind else {
        panic!("a fit point spline");
    };
    let own = tangents.iter().find(|t| t.point == p[0]).unwrap();
    assert!(
        dist(own.tangent, [6.0 / chord, 3.0 / chord]) < 1e-9,
        "{own:?}"
    );
}

#[test]
fn relations_only_and_equation_curves_get_no_handle_dimensions() {
    // Relations only: none, the tangents still automatic.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, _) = spline(&mut edit, &FIT, &[], false);
    let made = edit
        .auto_constrain(&AutoConstrainOptions {
            dimensions: false,
            ..AutoConstrainOptions::default()
        })
        .unwrap();
    assert!(made.dimensions.is_empty(), "{made:?}");
    assert!(
        handles(&edit, c)
            .iter()
            .all(|h| !h.own && h.drag == HandleDrag::Free),
        "{:?}",
        handles(&edit, c)
    );

    // An equation curve's formulas shape it: no handle dimension, while a
    // spline drawn beside it gets its tangents held.
    let mut params = Parameters::default();
    params
        .add(ParamSpec::user("r", "12 mm", Unit::MM), None)
        .expect("a parameter");
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let mut input = EquationInput {
        mode: Some(EquationMode::Parametric),
        start: Some(ValueInput::Name("0".to_owned())),
        end: Some(ValueInput::Name("2".to_owned())),
        ..EquationInput::default()
    };
    input.x = Some("r*(cos(t)+t*sin(t))".to_owned());
    input.y = Some("r*(sin(t)-t*cos(t))".to_owned());
    let curve = edit.equation_curve(&input).unwrap().curve;
    let shifted: Vec<P2> = FIT.iter().map(|[x, y]| [*x, *y + 60.0]).collect();
    let (drawn, q) = spline(&mut edit, &shifted, &[], true);
    edit.auto_constrain(&AutoConstrainOptions::default())
        .unwrap();
    let named: Vec<&HandleRef> =
        edit.def
            .dimensions
            .iter()
            .filter_map(|d| match &d.kind {
                DimensionKind::HandleLength { handle }
                | DimensionKind::HandleAngle { handle, .. } => Some(handle),
                _ => None,
            })
            .collect();
    assert!(named.iter().all(|h| h.curve != curve), "{named:?}");
    for id in &q {
        assert_eq!(held_by(&edit, drawn, *id), (1, 1));
    }
    assert!(tangent_handles(&edit.def, &edit.solved().unwrap(), curve).is_empty());
}
