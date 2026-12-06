// SPDX-License-Identifier: MIT
//! One sketch dimension label per independent exact-offset distance
//! (mitcad#3468, GitHub mitcad/Mitcad#1179). An Offset of a rounded
//! rectangle by 2 mm holds its distance with four line distances and four
//! lengths across its arcs, all on the offset's parameter; the views drew
//! all eight. [`offset_labels`] groups them by the offset whose distance
//! they show, one label each (Symmetric one, Two Sides two), and a value
//! set on any of them is the offset's distance, as Edit Offset sets it. The
//! definition, the solve and the bindings stay as they were.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::expr::{ParamSpec, Unit};
use crate::geometry::{Curve2, P2};
use crate::ids::FeatureUid;
use crate::offset_labels::{OffsetLabel, offset_labels, offset_of_label};
use crate::parameters::{ParamId, Parameters};
use crate::solve::Solved;
use crate::values::ValueInput;

const TOL: f64 = 1e-6;

/// A 60 x 40 outline with corners rounded by 10, counter-clockwise from its
/// bottom line, each line running on tangentially into the next arc:
/// fixed (as projected) or free (as drawn).
fn rounded_rectangle(fixed: bool) -> (SketchDef, Vec<EntityUid>) {
    let (w, h, r) = (60.0, 40.0, 10.0);
    let curves: [(Option<P2>, P2, P2); 8] = [
        (None, [r, 0.0], [w - r, 0.0]),
        (Some([w - r, r]), [w - r, 0.0], [w, r]),
        (None, [w, r], [w, h - r]),
        (Some([w - r, h - r]), [w, h - r], [w - r, h]),
        (None, [w - r, h], [r, h]),
        (Some([r, h - r]), [r, h], [0.0, h - r]),
        (None, [0.0, h - r], [0.0, r]),
        (Some([r, r]), [0.0, r], [r, 0.0]),
    ];
    let mut entities: Vec<Entity> = Vec::new();
    let point = |entities: &mut Vec<Entity>, at: P2, shared: bool| {
        if shared
            && let Some(e) = entities
                .iter()
                .find(|e| matches!(e.kind, EntityKind::Point { at: p } if p == at))
        {
            return e.id;
        }
        let mut e = Entity::point(EntityUid(entities.len() as u32 + 1), at);
        e.fixed = fixed;
        let id = e.id;
        entities.push(e);
        id
    };
    let mut outline = Vec::new();
    for (center, a, b) in curves {
        let (start, end) = (point(&mut entities, a, true), point(&mut entities, b, true));
        let kind = match center {
            None => EntityKind::Line {
                start,
                end,
                centerline: false,
            },
            Some(c) => EntityKind::Arc {
                center: point(&mut entities, c, false),
                start,
                end,
            },
        };
        let mut e = Entity::new(EntityUid(entities.len() as u32 + 1), kind);
        e.fixed = fixed;
        outline.push(e.id);
        entities.push(e);
    }
    let def = SketchDef {
        entities,
        ..SketchDef::default()
    };
    (def, outline)
}

fn solve(def: &SketchDef, params: &Parameters) -> Solved {
    def.solve_with(&mut |id| params.value(id).ok_or_else(String::new), &|id| {
        params.name(id)
    })
    .expect("the sketch solves")
}

/// The dimensions of offset distance `offset`, in rank order.
fn group(def: &SketchDef, offset: ConstraintUid) -> Vec<ConstraintUid> {
    let labels = offset_labels(def);
    let mut members: Vec<(usize, ConstraintUid)> = labels
        .iter()
        .filter(|(_, l)| l.offset == offset)
        .map(|(id, l)| (l.rank, *id))
        .collect();
    members.sort();
    members.into_iter().map(|(_, id)| id).collect()
}

fn dimension(def: &SketchDef, id: ConstraintUid) -> &Dimension<ParamId> {
    def.dimensions
        .iter()
        .find(|d| d.id == id)
        .expect("the dimension")
}

/// The offset distances of `def`, each with its number of dimensions.
fn distances(def: &SketchDef) -> Vec<(ConstraintUid, usize)> {
    let mut out: Vec<(ConstraintUid, usize)> = Vec::new();
    for label in offset_labels(def).values() {
        match out.iter_mut().find(|(o, _)| *o == label.offset) {
            Some((_, n)) => *n += 1,
            None => out.push((label.offset, 1)),
        }
    }
    out.sort();
    out
}

/// The radii of the arcs among `results`, solved.
fn arc_radii(solved: &Solved, results: &[EntityUid]) -> Vec<f64> {
    results
        .iter()
        .filter_map(|id| match solved.curves.get(id) {
            Some(Curve2::Arc { radius, .. }) => Some(*radius),
            _ => None,
        })
        .collect()
}

#[test]
fn a_rounded_rectangles_offset_has_one_label_of_its_eight_distance_dimensions() {
    for fixed in [true, false] {
        let (def, outline) = rounded_rectangle(fixed);
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
        let (id, _) = edit.offset(&outline, &ValueInput::Number(2.0)).unwrap();
        let (def, _) = edit.finish().unwrap();
        // The definition keeps the eight, all on the offset's parameter.
        let offset = def.offsets.iter().find(|o| o.id == id).unwrap();
        let on_distance: Vec<&Dimension<ParamId>> = def
            .dimensions
            .iter()
            .filter(|d| d.value == Some(offset.distance))
            .collect();
        assert_eq!(on_distance.len(), 8, "fixed {fixed}");
        // One offset distance of the eight, its label a line distance.
        assert_eq!(distances(&def), vec![(id, 8)], "fixed {fixed}");
        let members = group(&def, id);
        assert!(matches!(
            dimension(&def, members[0]).kind,
            DimensionKind::LineDistance { .. }
        ));
        // Lines first, then the lengths across the arcs.
        let lengths: Vec<bool> = members
            .iter()
            .map(|m| matches!(dimension(&def, *m).kind, DimensionKind::Length { .. }))
            .collect();
        assert_eq!(
            lengths,
            [false, false, false, false, true, true, true, true]
        );
        // The labels follow from the definition alone: an edit that changes
        // nothing of the offset keeps them.
        let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
        let _ = edit.add_point([100.0, 100.0]);
        let (def, _) = edit.finish().unwrap();
        assert_eq!(group(&def, id), members, "fixed {fixed}");
    }
}

#[test]
fn a_value_set_on_the_label_or_another_of_its_dimensions_is_the_offsets_distance() {
    let (def, outline) = rounded_rectangle(true);
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let (id, results) = edit.offset(&outline, &ValueInput::Number(2.0)).unwrap();
    let (def, _) = edit.finish().unwrap();
    let members = group(&def, id);
    let distance = def.offsets[0].distance;
    // The label set to 3: the parameter, every arc of the offset and the
    // dimensions follow.
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_dimension(members[0], &ValueInput::Number(3.0))
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!((params.value(distance).unwrap() - 3.0).abs() < TOL);
    assert_eq!(def.offsets[0].distance, distance);
    assert_eq!(group(&def, id), members);
    let solved = solve(&def, &params);
    let radii = arc_radii(&solved, &results);
    assert_eq!(radii.len(), 4);
    for r in radii {
        assert!(((r - 10.0).abs() - 3.0).abs() < TOL, "radius {r}");
    }
    // A length across an arc, not drawn, sets the same distance.
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_dimension(members[7], &ValueInput::Number(1.5))
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!((params.value(distance).unwrap() - 1.5).abs() < TOL);
    for r in arc_radii(&solve(&def, &params), &results) {
        assert!(((r - 10.0).abs() - 1.5).abs() < TOL, "radius {r}");
    }
    // A user parameter's name: the offset and all its dimensions use it,
    // still one label.
    let gap = params
        .add(ParamSpec::user("Gap", "4 mm", Unit::MM), None)
        .unwrap();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_dimension(members[0], &ValueInput::Name("Gap".to_owned()))
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(def.offsets[0].distance, gap);
    for m in &members {
        assert_eq!(dimension(&def, *m).value, Some(gap));
    }
    assert_eq!(group(&def, id), members);
    for r in arc_radii(&solve(&def, &params), &results) {
        assert!(((r - 10.0).abs() - 4.0).abs() < TOL, "radius {r}");
    }
}

#[test]
fn edit_offset_rebinds_the_dimensions_and_keeps_one_label() {
    let (def, outline) = rounded_rectangle(true);
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let (id, _) = edit.offset(&outline, &ValueInput::Number(2.0)).unwrap();
    let (def, _) = edit.finish().unwrap();
    let members = group(&def, id);
    let gap = params
        .add(ParamSpec::user("Gap", "2.5 mm", Unit::MM), None)
        .unwrap();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.edit_offset(id, Some(&ValueInput::Name("Gap".to_owned())), false)
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(def.offsets[0].distance, gap);
    assert_eq!(group(&def, id), members);
    assert_eq!(offset_of_label(&def, members[0]), Some(id));
    // A number again: its own parameter, the same label.
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.edit_offset(id, Some(&ValueInput::Number(1.0)), false)
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_ne!(def.offsets[0].distance, gap);
    assert_eq!(group(&def, id), members);
}

#[test]
fn symmetric_has_one_distance_and_two_sides_two() {
    // Symmetric: both sides on one parameter, one label of sixteen.
    let (def, outline) = rounded_rectangle(true);
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let ([one, two], made) = edit
        .offset_both_sides(&outline, &ValueInput::Number(2.0), None, false)
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    let first = one.min(two);
    assert_eq!(distances(&def), vec![(first, 16)]);
    // Set through a dimension of the second side: both sides follow.
    let second_side = group(&def, first)
        .into_iter()
        .rev()
        .find(|m| {
            let d = dimension(&def, *m);
            match d.kind {
                DimensionKind::LineDistance { a, b } => {
                    let record = def.offsets.iter().find(|o| o.id == one.max(two)).unwrap();
                    record.results.contains(&a) || record.results.contains(&b)
                }
                _ => false,
            }
        })
        .expect("a line distance of the second side");
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_dimension(second_side, &ValueInput::Number(3.0))
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    for o in &def.offsets {
        assert!((params.value(o.distance).unwrap() - 3.0).abs() < TOL);
    }
    assert_eq!(distances(&def), vec![(first, 16)]);
    for r in arc_radii(&solve(&def, &params), &made) {
        assert!(((r - 10.0).abs() - 3.0).abs() < TOL, "radius {r}");
    }

    // Two Sides: a distance per side, one label each.
    let (def, outline) = rounded_rectangle(true);
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let ([one, two], _) = edit
        .offset_both_sides(
            &outline,
            &ValueInput::Number(2.0),
            Some(&ValueInput::Number(3.0)),
            false,
        )
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    let mut both = vec![(one, 8), (two, 8)];
    both.sort();
    assert_eq!(distances(&def), both);
    // One side's label sets that side only.
    let label = group(&def, two)[0];
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_dimension(label, &ValueInput::Number(1.0)).unwrap();
    let (def, _) = edit.finish().unwrap();
    let value = |id: ConstraintUid| {
        let o = def.offsets.iter().find(|o| o.id == id).unwrap();
        params.value(o.distance).unwrap()
    };
    assert!((value(one) - 2.0).abs() < TOL);
    assert!((value(two) - 1.0).abs() < TOL);
    assert_eq!(distances(&def), both);
}

#[test]
fn separately_authored_dimensions_and_offsets_on_the_same_parameter_keep_their_own_labels() {
    let (def, outline) = rounded_rectangle(true);
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let (id, _) = edit.offset(&outline, &ValueInput::Number(2.0)).unwrap();
    let name = params_name(&edit, id);
    // Lines of the user's: one 2 mm long as a number of its own (the same
    // expression as the offset's), one the offset's parameter by name.
    fn user_line(edit: &mut SketchEdit<'_>, y: f64) -> EntityUid {
        let a = edit.add_point([100.0, y]);
        let b = edit.add_point([102.0, y]);
        edit.add_curve(EntityKind::Line {
            start: a,
            end: b,
            centerline: false,
        })
    }
    let line = user_line(&mut edit, 0.0);
    let own = edit
        .add_dimension(
            DimensionKind::Length { line },
            Some(&ValueInput::Number(2.0)),
            false,
            None,
        )
        .unwrap();
    let line = user_line(&mut edit, 10.0);
    let by_name = edit
        .add_dimension(
            DimensionKind::Length { line },
            Some(&ValueInput::Name(name.clone())),
            false,
            None,
        )
        .unwrap();
    // A circle offset by the same parameter: an offset of its own.
    let center = edit.add_point([200.0, 0.0]);
    let circle = edit.add_curve(EntityKind::Circle {
        center,
        radius: 5.0,
        start: 0.0,
    });
    let (other, _) = edit.offset(&[circle], &ValueInput::Name(name)).unwrap();
    let (def, _) = edit.finish().unwrap();
    let labels = offset_labels(&def);
    assert!(!labels.contains_key(&own));
    assert!(!labels.contains_key(&by_name));
    let distance = def.offsets.iter().find(|o| o.id == id).unwrap().distance;
    assert_eq!(dimension(&def, by_name).value, Some(distance));
    let mut expected = vec![(id, 8), (other, 1)];
    expected.sort();
    assert_eq!(distances(&def), expected);
    // The circle's offset: its length across the gap is its label.
    let circle_label = group(&def, other);
    assert!(matches!(
        dimension(&def, circle_label[0]).kind,
        DimensionKind::Length { .. }
    ));
    assert_eq!(
        labels.get(&circle_label[0]),
        Some(&OffsetLabel {
            offset: other,
            rank: 0
        })
    );
    // The user's own dimension sets its own value, as before: the offset
    // keeps its distance.
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_dimension(own, &ValueInput::Number(7.0)).unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!((params.value(distance).unwrap() - 2.0).abs() < TOL);
    assert_ne!(dimension(&def, own).value, Some(distance));
}

#[test]
fn a_design_with_one_distance_dimension_left_shows_it() {
    // Saved with one line distance of the offset (as the reported design
    // was): that one is its label.
    let (def, outline) = rounded_rectangle(true);
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let (id, _) = edit.offset(&outline, &ValueInput::Number(2.0)).unwrap();
    let (mut def, _) = edit.finish().unwrap();
    let members = group(&def, id);
    let kept = members[1];
    def.dimensions
        .retain(|d| !members.contains(&d.id) || d.id == kept);
    assert_eq!(distances(&def), vec![(id, 1)]);
    assert_eq!(
        offset_labels(&def).get(&kept),
        Some(&OffsetLabel {
            offset: id,
            rank: 0
        })
    );
}

fn params_name(edit: &SketchEdit<'_>, offset: ConstraintUid) -> String {
    let param = edit
        .def
        .offsets
        .iter()
        .find(|o| o.id == offset)
        .unwrap()
        .distance;
    edit.params.name(param)
}
