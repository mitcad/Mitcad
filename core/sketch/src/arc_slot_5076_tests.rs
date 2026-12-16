// SPDX-License-Identifier: MIT
//! An arc slot repeats nothing (mitcad#5076): its four tangents hold the
//! end caps equal, as its side arcs share the centre point, so the slot has
//! no Equal of its own. A fresh arc slot (Three Point Arc Slot, Center Point
//! Arc Slot) solves with nothing redundant and the freedom it had with the
//! Equal; an Equal between its caps, as a design saved before keeps it, is
//! redundant and frees nothing; a width or radius dimension sizes both
//! caps, which stay tangent to both sides.

use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::solve::Solved;
use crate::tools::SlotMode;
use crate::values::ValueInput;
use crate::{ConstraintKind, DimensionKind, EntityKind};

/// An arc slot 4 mm wide about `center`, its start cap's centre at
/// `start`, to the direction straight up from (25, 5); its outline: outer,
/// cap at end, inner, cap at start.
fn arc_slot(edit: &mut SketchEdit, center: PointInput, start: PointInput) -> Vec<EntityUid> {
    let curves = edit
        .slot(
            SlotMode::Arc {
                center,
                start,
                end: [25.0, 30.0],
            },
            4.0,
            false,
        )
        .unwrap();
    assert_eq!(curves.len(), 4);
    curves
}

/// An arc's centre, start and end points.
fn arc_points(edit: &SketchEdit, id: EntityUid) -> [EntityUid; 3] {
    match edit.def.entity(id).map(|e| &e.kind) {
        Some(EntityKind::Arc { center, start, end }) => [*center, *start, *end],
        other => panic!("c{} is not an arc: {other:?}", id.0),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6
}

fn cross(o: P2, a: P2, b: P2) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// The slot as solved: both caps `width` wide (`None`: equal), each cap's
/// centre midway between the side arcs on the ray from the slot's centre
/// through its contact points, so that it touches both sides. Returns the
/// outer and inner radii.
fn assert_slot(
    edit: &SketchEdit,
    solved: &Solved,
    curves: &[EntityUid],
    width: Option<f64>,
) -> (f64, f64) {
    let at = |p: EntityUid| solved.points[&p];
    let [c, outer_s, outer_e] = arc_points(edit, curves[0]);
    let [inner_c, inner_s, inner_e] = arc_points(edit, curves[2]);
    assert_eq!(c, inner_c, "the side arcs share the centre point");
    let outer = dist(at(c), at(outer_s));
    let inner = dist(at(c), at(inner_s));
    assert!(
        close(outer, dist(at(c), at(outer_e))),
        "the outer arc's ends"
    );
    assert!(
        close(inner, dist(at(c), at(inner_e))),
        "the inner arc's ends"
    );
    // The cap at the end runs from the outer arc to the inner one, the cap
    // at the start back.
    let caps = [
        (curves[1], [outer_e, inner_e]),
        (curves[3], [inner_s, outer_s]),
    ];
    let mut radii = Vec::new();
    for (cap, ends) in caps {
        let [k, from, to] = arc_points(edit, cap);
        assert_eq!([from, to], ends, "c{} joins the sides", cap.0);
        let r = dist(at(k), at(from));
        assert!(close(r, dist(at(k), at(to))), "c{}'s ends", cap.0);
        // Tangent to both sides where it meets them: its centre on the
        // line from the slot's centre through both contact points.
        for p in [from, to] {
            assert!(
                close(cross(at(c), at(k), at(p)), 0.0),
                "c{} touches a side",
                cap.0
            );
        }
        assert!(
            close(dist(at(c), at(k)), (outer + inner) / 2.0),
            "c{}'s centre",
            cap.0
        );
        assert!(close(r, (outer - inner) / 2.0), "c{}'s radius", cap.0);
        radii.push(r);
    }
    assert!(close(radii[0], radii[1]), "equal caps: {radii:?}");
    if let Some(width) = width {
        assert!(
            close(radii[0] * 2.0, width),
            "{radii:?} for a width of {width}"
        );
    }
    (outer, inner)
}

/// No conflict and nothing redundant; the degrees of freedom left.
fn clean(edit: &SketchEdit) -> (Solved, usize) {
    let solved = edit.solved().unwrap();
    assert!(
        solved.status.conflicts.is_empty(),
        "{:?}",
        solved.status.conflicts
    );
    assert!(
        solved.status.redundant.is_empty(),
        "redundant: {:?}",
        solved.status.redundant_sets
    );
    let dof = solved.status.dof;
    (solved, dof)
}

/// The arc slot made with the Equal it had before: the Equal is redundant
/// and changes no freedom.
fn assert_equal_repeats(edit: &SketchEdit, curves: &[EntityUid], dof: usize) {
    assert!(
        !edit
            .def
            .constraints
            .iter()
            .any(|k| matches!(k.kind, ConstraintKind::Equal { .. })),
        "the arc slot makes no Equal"
    );
    let mut params = Parameters::default();
    let mut before = SketchEdit::new(edit.def.clone(), &mut params, FeatureUid(1), "Sketch1");
    before.add_constraint(ConstraintKind::Equal {
        a: curves[1],
        b: curves[3],
    });
    let solved = before.solved().unwrap();
    assert!(solved.status.conflicts.is_empty());
    assert_eq!(
        solved.status.redundant.len(),
        1,
        "the Equal follows from the tangents"
    );
    assert_eq!(
        solved.status.dof, dof,
        "the Equal frees nothing when deleted"
    );
}

/// A fresh arc slot on free points: nothing redundant, its centre (two),
/// its centre arc's radius, its width and its two ends' angles free.
#[test]
fn an_arc_slot_on_free_points_repeats_nothing() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let curves = arc_slot(
        &mut edit,
        PointInput::At([25.0, 5.0]),
        PointInput::At([40.0, 5.0]),
    );
    let (solved, dof) = clean(&edit);
    assert_eq!(dof, 6);
    let (outer, inner) = assert_slot(&edit, &solved, &curves, Some(4.0));
    assert!(close(outer, 17.0) && close(inner, 13.0), "{outer} {inner}");
    assert_equal_repeats(&edit, &curves, dof);
}

/// An arc slot about an existing point, free or fixed, and from an
/// existing start point: nothing redundant, the same freedom.
#[test]
fn an_arc_slot_about_an_existing_point_repeats_nothing() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let c = edit.add_point([25.0, 5.0]);
    let curves = arc_slot(
        &mut edit,
        PointInput::Existing(c),
        PointInput::At([40.0, 5.0]),
    );
    assert_eq!(
        arc_points(&edit, curves[0])[0],
        c,
        "the slot is about the point"
    );
    let (solved, dof) = clean(&edit);
    assert_eq!(dof, 6);
    assert_slot(&edit, &solved, &curves, Some(4.0));
    assert_equal_repeats(&edit, &curves, dof);

    // The centre fixed (as the sketch origin is): two less.
    edit.def.entity_mut(c).unwrap().fixed = true;
    let (solved, dof) = clean(&edit);
    assert_eq!(dof, 4);
    assert_slot(&edit, &solved, &curves, Some(4.0));
    assert_equal_repeats(&edit, &curves, dof);

    // The start cap's centre an existing point too.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let c = edit.add_point([25.0, 5.0]);
    let s = edit.add_point([40.0, 5.0]);
    let curves = arc_slot(&mut edit, PointInput::Existing(c), PointInput::Existing(s));
    assert_eq!(
        arc_points(&edit, curves[3])[0],
        s,
        "the start cap is about the point"
    );
    let (solved, dof) = clean(&edit);
    assert_eq!(dof, 6);
    assert_slot(&edit, &solved, &curves, Some(4.0));
}

/// A width dimension on one cap (as a typed width makes it) sizes both,
/// and a radius on the outer arc moves the caps with it: both stay equal
/// and tangent to both sides, nothing repeats, and each takes one degree
/// of freedom.
#[test]
fn a_width_on_one_cap_sizes_both() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let curves = arc_slot(
        &mut edit,
        PointInput::At([25.0, 5.0]),
        PointInput::At([40.0, 5.0]),
    );
    edit.add_dimension(
        DimensionKind::Diameter { curve: curves[1] },
        Some(&ValueInput::Number(6.0)),
        false,
        None,
    )
    .unwrap();
    let (solved, dof) = clean(&edit);
    assert_eq!(dof, 5);
    assert_slot(&edit, &solved, &curves, Some(6.0));
    solved.store(&mut edit.def.entities);

    edit.add_dimension(
        DimensionKind::Radius { curve: curves[0] },
        Some(&ValueInput::Number(20.0)),
        false,
        None,
    )
    .unwrap();
    let (solved, dof) = clean(&edit);
    assert_eq!(dof, 4);
    let (outer, inner) = assert_slot(&edit, &solved, &curves, Some(6.0));
    assert!(close(outer, 20.0) && close(inner, 14.0), "{outer} {inner}");

    // A width on the cap at the start sizes the cap at the end too.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let curves = arc_slot(
        &mut edit,
        PointInput::At([25.0, 5.0]),
        PointInput::At([40.0, 5.0]),
    );
    edit.add_dimension(
        DimensionKind::Diameter { curve: curves[3] },
        Some(&ValueInput::Number(2.0)),
        false,
        None,
    )
    .unwrap();
    let (solved, _) = clean(&edit);
    assert_slot(&edit, &solved, &curves, Some(2.0));
}
