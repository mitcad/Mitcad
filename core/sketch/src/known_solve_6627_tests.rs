// SPDX-License-Identifier: MIT
//! One added constraint or dimension solves the sketch twice (mitcad#6627):
//! once before the change, once with it. The later steps of the edit (what
//! is implied, whether it is needed, the finish) and the recompute take the
//! second solve, while the definition and the values are those it was made
//! for; a changed one is solved anew. The solves are counted
//! ([`crate::solve::solves_made`]), not timed.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::*;
use crate::def::SketchDef;
use crate::edit::{EditReport, Freedom, SketchEdit};
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::known_solve::KnownSolve;
use crate::modify::DragTarget;
use crate::parameters::Parameters;
use crate::solve::{Solved, SolverItem, solves_made};
use crate::values::ValueInput;

/// Two joined lines, neither level nor upright: from the fixed point
/// (0, 0) to (30, 2) and on to (33, 20). The definition, the first line and
/// its free end.
fn two_lines(params: &mut Parameters) -> (SketchDef, EntityUid, EntityUid) {
    let mut edit = SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1");
    let a = edit.add_point([0.0, 0.0]);
    let b = edit.add_point([30.0, 2.0]);
    let c = edit.add_point([33.0, 20.0]);
    edit.def.entity_mut(a).unwrap().fixed = true;
    let line = |start, end| EntityKind::Line {
        start,
        end,
        centerline: false,
    };
    let first = edit.add_curve(line(a, b));
    edit.add_curve(line(b, c));
    let (def, _) = edit.finish().unwrap();
    (def, first, b)
}

fn edit_of(def: SketchDef, params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(def, params, FeatureUid(1), "Sketch1")
}

/// The stored definition solved from its positions, as the recompute solved
/// it every time before.
fn solved_again(def: &SketchDef, params: &Parameters) -> Solved {
    def.solve_with(&mut |id| params.value(id).ok_or_else(String::new), &|id| {
        params.name(id)
    })
    .unwrap()
}

fn same_places(a: &Solved, b: &Solved) {
    assert_eq!(a.points.len(), b.points.len());
    for (id, p) in &a.points {
        let q: P2 = b.points[id];
        assert!(dist(*p, q) < 1e-9, "p{}: {p:?} {q:?}", id.0);
    }
}

/// The solve an edit handed over is the one a recompute would make of the
/// definition it stored: the same positions and the same status.
fn is_the_stored_one(
    finished: (SketchDef, EditReport, Option<Box<KnownSolve>>),
    params: &Parameters,
) -> (SketchDef, EditReport) {
    let (def, report, known) = finished;
    let known = known.expect("the edit's solve is handed over");
    assert!(known.is_of(&def, params));
    let again = solved_again(&def, params);
    same_places(known.solved(), &again);
    assert_eq!(known.solved().status, again.status);
    (def, report)
}

#[test]
fn an_added_constraint_solves_twice() {
    let mut params = Parameters::default();
    let (def, first, end) = two_lines(&mut params);
    let start = solves_made();
    // The steps of `sketch.add_constraint`.
    let mut edit = edit_of(def, &mut params);
    let before = edit.solved().unwrap().status;
    let id = edit.add_constraint(ConstraintKind::Horizontal { line: first });
    assert!(edit.drop_implied(id, &before).is_empty());
    edit.require_needed(Freedom::of(&before)).unwrap();
    let finished = edit.finish_with_solve().unwrap();
    let made = solves_made() - start;
    assert!((1..=2).contains(&made), "{made} solves");
    let (def, report) = is_the_stored_one(finished, &params);
    assert_eq!(report.status.dof + 1, before.dof);
    // The report tells what the positions before did not meet; the stored
    // solution meets all.
    assert_eq!(
        report.status.stored_violations,
        [SolverItem::Constraint(id)]
    );
    let Some(EntityKind::Point { at }) = def.entity(end).map(|e| &e.kind) else {
        panic!("the line's end is a point");
    };
    assert!(at[1].abs() < 1e-9, "{at:?}");
}

#[test]
fn an_added_dimension_solves_twice() {
    // With a value, and with the measured one, which asks for the solved
    // sketch once more.
    for value in [Some(ValueInput::Number(40.0)), None] {
        let mut params = Parameters::default();
        let (def, first, end) = two_lines(&mut params);
        let start = solves_made();
        // The steps of `sketch.add_dimension`.
        let mut edit = edit_of(def, &mut params);
        let before = edit.redundancy().unwrap();
        edit.add_dimension(
            DimensionKind::Length { line: first },
            value.as_ref(),
            false,
            None,
        )
        .unwrap();
        edit.require_needed(before).unwrap();
        let finished = edit.finish_with_solve().unwrap();
        let made = solves_made() - start;
        assert!((1..=2).contains(&made), "{value:?}: {made} solves");
        let (def, _) = is_the_stored_one(finished, &params);
        let Some(EntityKind::Point { at }) = def.entity(end).map(|e| &e.kind) else {
            panic!("the line's end is a point");
        };
        let length = if value.is_some() {
            40.0
        } else {
            30f64.hypot(2.0)
        };
        assert!((at[0].hypot(at[1]) - length).abs() < 1e-9, "{at:?}");
    }
}

#[test]
fn a_changed_definition_or_value_is_solved_anew() {
    let mut params = Parameters::default();
    let (def, first, end) = two_lines(&mut params);
    let mut edit = edit_of(def, &mut params);
    edit.add_dimension(
        DimensionKind::Length { line: first },
        Some(&ValueInput::Number(40.0)),
        false,
        None,
    )
    .unwrap();
    let length = |edit: &SketchEdit<'_>| {
        let p = edit.solved().unwrap().points[&end];
        p[0].hypot(p[1])
    };
    let start = solves_made();
    assert!((length(&edit) - 40.0).abs() < 1e-9);
    assert!((length(&edit) - 40.0).abs() < 1e-9);
    assert_eq!(solves_made() - start, 1, "the same again is known");
    // The parameter's value.
    let value = edit.def.dimensions[0].value.unwrap();
    edit.params.set_value(value, 50.0).unwrap();
    assert!((length(&edit) - 50.0).abs() < 1e-9);
    assert_eq!(solves_made() - start, 2);
    // A point moved: the line goes on from there.
    edit.def.entity_mut(end).unwrap().kind = EntityKind::Point { at: [0.0, 7.0] };
    let turned = edit.solved().unwrap().points[&end];
    assert!(dist(turned, [0.0, 50.0]) < 1e-9, "{turned:?}");
    assert_eq!(solves_made() - start, 3);
    // The dimension left out.
    edit.def.dimensions[0].active = false;
    assert!((length(&edit) - 7.0).abs() < 1e-9);
    assert_eq!(solves_made() - start, 4);
}

#[test]
fn the_source_joins_of_an_offset_are_compared_too() {
    // They are in no file and no query, but the solve takes them.
    let mut params = Parameters::default();
    let (def, first, end) = two_lines(&mut params);
    let mut edit = edit_of(def, &mut params);
    edit.offset(&[first], &ValueInput::Number(2.0)).unwrap();
    edit.solved().unwrap();
    let start = solves_made();
    edit.solved().unwrap();
    assert_eq!(solves_made(), start);
    edit.set_offset_point_aliases(Arc::new(BTreeMap::from([(end, end)])));
    edit.solved().unwrap();
    assert!(solves_made() > start);
}

#[test]
fn the_handed_over_solve_is_of_its_values_only() {
    let mut params = Parameters::default();
    let (def, first, _) = two_lines(&mut params);
    let mut edit = edit_of(def, &mut params);
    edit.add_dimension(
        DimensionKind::Length { line: first },
        Some(&ValueInput::Number(40.0)),
        false,
        None,
    )
    .unwrap();
    let (def, _, known) = edit.finish_with_solve().unwrap();
    let known = known.unwrap();
    assert!(known.is_of(&def, &params));
    let value = def.dimensions[0].value.unwrap();
    assert!(known.parameters().any(|p| p == value));
    let mut other = def.clone();
    other.constraints.push(Constraint::new(
        ConstraintUid(90),
        ConstraintKind::Horizontal { line: first },
    ));
    assert!(!known.is_of(&other, &params));
    params.set_value(value, 41.0).unwrap();
    assert!(!known.is_of(&def, &params));
}

#[test]
fn a_drag_hands_its_solve_over_unless_offsets_follow_it() {
    let mut params = Parameters::default();
    let (def, first, end) = two_lines(&mut params);
    let start = solves_made();
    let mut edit = edit_of(def.clone(), &mut params);
    edit.drag(&[DragTarget::Point(end, [25.0, 9.0])]).unwrap();
    let finished = edit.finish_with_solve().unwrap();
    assert_eq!(solves_made() - start, 1, "the drag's own solve");
    let (dragged, _) = is_the_stored_one(finished, &params);
    let Some(EntityKind::Point { at }) = dragged.entity(end).map(|e| &e.kind) else {
        panic!("the line's end is a point");
    };
    assert!(dist(*at, [25.0, 9.0]) < 1e-9, "{at:?}");
    // The free ends of an offset are placed by the solve after the drag
    // (mitcad#2277), so that one is made.
    let mut edit = edit_of(def, &mut params);
    edit.offset(&[first], &ValueInput::Number(2.0)).unwrap();
    let (with_offset, _) = edit.finish().unwrap();
    let mut edit = edit_of(with_offset, &mut params);
    edit.drag(&[DragTarget::Point(end, [25.0, 9.0])]).unwrap();
    assert!(edit.finish_with_solve().unwrap().2.is_none());
}

#[test]
fn an_offset_s_joined_end_is_placed_as_the_next_solve_places_it() {
    // A quarter arc about a fixed centre, its free end held by a horizontal
    // distance, offset by 2 with a line of the user's from the result's free
    // end: nothing ties that end to the source's, the start of each solve
    // places it. A solve that left it behind is not handed over.
    let mut params = Parameters::default();
    let mut edit = edit_of(SketchDef::default(), &mut params);
    let center = edit.add_point([0.0, 0.0]);
    let start = edit.add_point([10.0, 0.0]);
    let end = edit.add_point([6.0, 8.0]);
    for p in [center, start] {
        edit.def.entity_mut(p).unwrap().fixed = true;
    }
    let arc = edit.add_curve(EntityKind::Arc { center, start, end });
    let span = edit
        .add_dimension(
            DimensionKind::HorizontalDistance {
                a: Ref::Point(center),
                b: Ref::Point(end),
                signed: false,
                reversed: false,
            },
            Some(&ValueInput::Number(6.0)),
            false,
            None,
        )
        .unwrap();
    let (_, made) = edit.offset(&[arc], &ValueInput::Number(2.0)).unwrap();
    let Some(EntityKind::Arc { end: free, .. }) = edit.def.entity(made[0]).map(|e| e.kind.clone())
    else {
        panic!("an arc's offset is an arc");
    };
    let far = edit.add_point([0.0, 30.0]);
    edit.add_curve(EntityKind::Line {
        start: free,
        end: far,
        centerline: false,
    });
    let (def, _) = edit.finish().unwrap();
    let mut edit = edit_of(def, &mut params);
    edit.set_dimension(span, &ValueInput::Number(8.0)).unwrap();
    let (def, _, known) = edit.finish_with_solve().unwrap();
    let again = solved_again(&def, &params);
    assert!(dist(again.points[&end], [8.0, 6.0]) < 1e-9);
    if let Some(known) = known {
        same_places(known.solved(), &again);
        assert_eq!(known.solved().status, again.status);
    }
}
