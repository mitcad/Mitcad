// SPDX-License-Identifier: MIT
//! Auto Constrain and the tangent handles of fit point splines
//! (mitcad#4567, GitHub mitcad/Mitcad#1597): a tangent the solve has free
//! (a handle constraint or a driving handle dimension names its fit point)
//! gets the handle length and the handle angle it lacks, at the values it
//! has, so that the spline can reach zero degrees of freedom and keeps its
//! shape; a handle held level gets only its length, one whose length is
//! held only its angle; a fit point with both sides named counts once; a
//! second run adds nothing; the selection limits it; relations only add
//! none. The tangents no relation names are held too since mitcad#4728
//! (`auto_constrain_held_handles_4728_tests.rs`), which the counts here
//! include.

use super::*;
use crate::auto_constrain::AutoConstrainOptions;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::solve::{Solved, measure};
use crate::spline_handles::{HandleRef, HandleTo, handle_vector};
use crate::spline_tangents::HandleSide;

/// Fit points away from the origin and the axes, so that no relation to
/// them holds.
const FIT: [P2; 4] = [[5.0, 5.0], [15.0, 15.0], [25.0, 5.0], [35.0, 15.0]];

/// A fit point spline through `places`, every fit point fixed when
/// `fixed`: the spline and its points.
fn spline(edit: &mut SketchEdit<'_>, places: &[P2], fixed: bool) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    if fixed {
        for p in &points {
            edit.def.entity_mut(*p).unwrap().fixed = true;
        }
    }
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed: false,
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

/// A driving handle length at the value the handle has now.
fn length_as_is(edit: &mut SketchEdit<'_>, h: HandleRef) {
    let now = measure(
        &DimensionKind::HandleLength { handle: h },
        &edit.solved().unwrap(),
    )
    .unwrap();
    edit.add_dimension(
        DimensionKind::HandleLength { handle: h },
        Some(&crate::values::ValueInput::Number(now)),
        false,
        None,
    )
    .unwrap();
}

fn dimensions_only() -> AutoConstrainOptions {
    AutoConstrainOptions {
        relations: false,
        ..AutoConstrainOptions::default()
    }
}

/// The handle dimensions of the sketch: (type, handle).
fn handle_dimensions(edit: &SketchEdit<'_>) -> Vec<(&'static str, HandleRef)> {
    edit.def
        .dimensions
        .iter()
        .filter_map(|d| match &d.kind {
            DimensionKind::HandleLength { handle } => Some(("handle_length", *handle)),
            DimensionKind::HandleAngle { handle, .. } => Some(("handle_angle", *handle)),
            _ => None,
        })
        .collect()
}

/// The spline's curve in `after` within `tol` of its curve in `before`.
fn same_shape(before: &Solved, after: &Solved, curve: EntityUid, tol: f64) {
    let (a, b) = (&before.curves[&curve], &after.curves[&curve]);
    let (lo, hi) = a.domain();
    for i in 0..=40 {
        let p = a.point(lo + (hi - lo) * i as f64 / 40.0);
        let (_, off) = b.closest(p);
        assert!(off <= tol, "{p:?} is {off} mm off the curve");
    }
}

#[test]
fn a_spline_with_held_fit_points_gets_the_handle_length_and_angle_it_lacks() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, true);
    assert_eq!(edit.solved().unwrap().status.dof, 0);
    // One handle's direction held (its length free), another's length
    // held (its angle free).
    let level = handle(c, p[1], HandleSide::After);
    let sized = handle(c, p[2], HandleSide::After);
    edit.add_constraint(ConstraintKind::HandleHorizontal { handle: level });
    length_as_is(&mut edit, sized);
    let before = edit.solved().unwrap();
    assert_eq!(before.status.dof, 2, "{:?}", before.status);
    let (was_level, was_sized) = (vector(&before, level), vector(&before, sized));

    let made = edit
        .auto_constrain(&AutoConstrainOptions::default())
        .unwrap();
    assert_eq!(made.dof, 0, "{made:?}");
    // The level handle's length and the sized one's angle; the two end
    // tangents the solve took as given are held too (mitcad#4728).
    assert_eq!(made.added.get("handle_length"), Some(&3), "{made:?}");
    assert_eq!(made.added.get("handle_angle"), Some(&3), "{made:?}");
    let after = edit.solved().unwrap();
    assert_eq!(after.status.dof, 0);
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    assert!(after.status.conflicts.is_empty(), "{:?}", after.status);
    // The length went to the level handle, the angle to the sized one,
    // to the x axis.
    let dims = handle_dimensions(&edit);
    assert!(dims.contains(&("handle_length", level)), "{dims:?}");
    assert!(dims.contains(&("handle_angle", sized)), "{dims:?}");
    assert!(!dims.contains(&("handle_angle", level)), "{dims:?}");
    let angle = edit
        .def
        .dimensions
        .iter()
        .find_map(|d| match &d.kind {
            DimensionKind::HandleAngle { to, handle, .. } if *handle == sized => Some(*to),
            _ => None,
        })
        .unwrap();
    let HandleTo::Line(axis) = angle else {
        panic!("an angle to the x axis: {angle:?}");
    };
    assert_eq!(edit.def.entity(axis).unwrap().axis, Some(SketchAxis::X));
    // Their values are what the handles had: nothing moved.
    for d in &edit.def.dimensions {
        let value = edit.params.value(d.value.unwrap()).unwrap();
        let measured = measure(&d.kind, &after).unwrap();
        assert!(
            (value - measured).abs() < 1e-9,
            "{d:?}: {value} vs {measured}"
        );
        // The ones Auto Constrain added have their values placed (the
        // length added by hand above has none).
        if made.dimensions.contains(&d.id) {
            assert!(d.text.is_some(), "a placed value: {d:?}");
        }
    }
    assert!(dist(vector(&after, level), was_level) < 1e-6);
    assert!(dist(vector(&after, sized), was_sized) < 1e-6);
    same_shape(&before, &after, c, 1e-6);
    for (id, at) in p.iter().zip(FIT) {
        assert!(dist(after.points[id], at) < 1e-9);
    }

    // A second run adds nothing.
    let again = edit
        .auto_constrain(&AutoConstrainOptions::default())
        .unwrap();
    assert!(again.dimensions.is_empty(), "{again:?}");
    assert!(again.constraints.is_empty(), "{again:?}");
    assert_eq!(handle_dimensions(&edit).len(), 7);
}

#[test]
fn a_fit_point_with_both_sides_named_is_counted_once() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, true);
    // The inner point's two sides share one tangent: the level side's
    // relation names it, the side after it has a length.
    let before_side = handle(c, p[1], HandleSide::Before);
    let after_side = handle(c, p[1], HandleSide::After);
    edit.add_constraint(ConstraintKind::HandleHorizontal {
        handle: before_side,
    });
    let start = edit.solved().unwrap();
    assert_eq!(start.status.dof, 1, "{:?}", start.status);
    let made = edit.auto_constrain(&dimensions_only()).unwrap();
    assert_eq!(made.dof, 0, "{made:?}");
    // One length for the named tangent, a length and an angle for each
    // of the three others (mitcad#4728).
    assert_eq!(
        made.dimensions.len(),
        7,
        "one length for one tangent: {made:?}"
    );
    // On the side its relation names.
    let named: Vec<_> = handle_dimensions(&edit)
        .into_iter()
        .filter(|(_, h)| h.point == p[1])
        .collect();
    assert_eq!(named, vec![("handle_length", before_side)]);
    let after = edit.solved().unwrap();
    assert!(dist(vector(&after, after_side), vector(&start, after_side)) < 1e-6);
    same_shape(&start, &after, c, 1e-6);
}

#[test]
fn a_free_tangent_gets_a_length_and_an_angle_and_a_level_one_its_angle_to_the_y_axis() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, true);
    // Equal handles free both tangents (four unknowns) and take one.
    let a = handle(c, p[1], HandleSide::After);
    let b = handle(c, p[2], HandleSide::After);
    edit.add_constraint(ConstraintKind::HandleEqual {
        a,
        b: HandleTo::Handle(b),
    });
    let start = edit.solved().unwrap();
    assert_eq!(start.status.dof, 3, "{:?}", start.status);
    let made = edit.auto_constrain(&dimensions_only()).unwrap();
    assert_eq!(made.dof, 0, "{made:?}");
    // The second length follows from the first and the relation; the two
    // end tangents get a length and an angle each (mitcad#4728).
    assert_eq!(made.added.get("handle_length"), Some(&3), "{made:?}");
    assert_eq!(made.added.get("handle_angle"), Some(&4), "{made:?}");
    let after = edit.solved().unwrap();
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    assert!(dist(vector(&after, a), vector(&start, a)) < 1e-6);
    assert!(dist(vector(&after, b), vector(&start, b)) < 1e-6);
    same_shape(&start, &after, c, 1e-6);

    // A handle level within the angle tolerance is measured from the y
    // axis, where its angle is well away from 0 and 180 degrees.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, true);
    // The inner point's own tangent level.
    if let EntityKind::FittedSpline { tangents, .. } = &mut edit.def.entity_mut(c).unwrap().kind {
        tangents.push(crate::spline_tangents::FitTangent {
            point: p[1],
            tangent: [1.0, 0.0],
        });
    }
    let sized = handle(c, p[1], HandleSide::After);
    length_as_is(&mut edit, sized);
    assert_eq!(edit.solved().unwrap().status.dof, 1);
    let made = edit.auto_constrain(&dimensions_only()).unwrap();
    assert_eq!(made.dof, 0, "{made:?}");
    let to = edit
        .def
        .dimensions
        .iter()
        .find_map(|d| match &d.kind {
            DimensionKind::HandleAngle { to, handle, .. } if *handle == sized => Some(*to),
            _ => None,
        })
        .unwrap();
    let HandleTo::Line(axis) = to else {
        panic!("an angle to an axis: {to:?}");
    };
    assert_eq!(edit.def.entity(axis).unwrap().axis, Some(SketchAxis::Y));
}

#[test]
fn free_fit_points_and_held_handle_directions_reach_zero_freedom() {
    // As reported: a spline drawn without constraints, two handles made
    // level, then Auto Constrain on the whole sketch.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT, false);
    edit.add_constraint(ConstraintKind::HandleHorizontal {
        handle: handle(c, p[1], HandleSide::After),
    });
    edit.add_constraint(ConstraintKind::HandleHorizontal {
        handle: handle(c, p[2], HandleSide::Before),
    });
    let start = edit.solved().unwrap();
    // Eight fit point coordinates and one length per held tangent.
    assert_eq!(start.status.dof, 10, "{:?}", start.status);
    start.store(&mut edit.def.entities);
    let made = edit
        .auto_constrain(&AutoConstrainOptions::default())
        .unwrap();
    assert_eq!(made.dof, 0, "{made:?}");
    // The two level handles' lengths, and a length and an angle for each
    // end tangent (mitcad#4728); no angle on a level one.
    assert_eq!(made.added.get("handle_length"), Some(&4), "{made:?}");
    assert_eq!(made.added.get("handle_angle"), Some(&2), "{made:?}");
    let dims = handle_dimensions(&edit);
    assert!(
        dims.iter()
            .all(|(kind, h)| *kind != "handle_angle" || (h.point != p[1] && h.point != p[2])),
        "{dims:?}"
    );
    let after = edit.solved().unwrap();
    assert!(after.status.redundant.is_empty(), "{:?}", after.status);
    assert!(after.status.conflicts.is_empty(), "{:?}", after.status);
    for id in &p {
        assert!(dist(after.points[id], start.points[id]) <= 0.01);
    }
    same_shape(&start, &after, c, 0.02);
}

#[test]
fn the_selection_relations_only_and_splines_without_handle_relations_get_no_handle_dimensions() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (first, p) = spline(&mut edit, &FIT, true);
    let shifted: Vec<P2> = FIT.iter().map(|[x, y]| [*x, *y + 30.0]).collect();
    let (second, q) = spline(&mut edit, &shifted, true);
    edit.add_constraint(ConstraintKind::HandleHorizontal {
        handle: handle(first, p[1], HandleSide::After),
    });
    edit.add_constraint(ConstraintKind::HandleHorizontal {
        handle: handle(second, q[1], HandleSide::After),
    });
    assert_eq!(edit.solved().unwrap().status.dof, 2);

    // Relations only: no dimension.
    let made = edit
        .auto_constrain(&AutoConstrainOptions {
            dimensions: false,
            ..AutoConstrainOptions::default()
        })
        .unwrap();
    assert!(made.dimensions.is_empty(), "{made:?}");
    assert_eq!(made.dof, 2);

    // The first spline selected: its handle only.
    let made = edit
        .auto_constrain(&AutoConstrainOptions {
            scope: Some(vec![Ref::Curve(first)]),
            ..dimensions_only()
        })
        .unwrap();
    assert_eq!(made.dof, 1, "the second spline's length: {made:?}");
    // The first spline's only: its named handle's length, and a length
    // and an angle for each of its other tangents (mitcad#4728).
    let dims = handle_dimensions(&edit);
    assert_eq!(dims.len(), 7, "{dims:?}");
    assert!(dims.iter().all(|(_, h)| h.curve == first), "{dims:?}");
    let named: Vec<_> = dims.iter().filter(|(_, h)| h.point == p[1]).collect();
    assert_eq!(
        named,
        vec![&("handle_length", handle(first, p[1], HandleSide::After))]
    );
}
