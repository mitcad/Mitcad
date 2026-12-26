// SPDX-License-Identifier: MIT
//! Points and curves the repairs make one (mitcad#6467): Join Open Ends and
//! Remove Duplicates keep what Coincident's merge keeps. A fixed end stays
//! where it is, a symmetric pair that becomes one point stays on its axis, a
//! text's frame follows the kept point, a pattern whose centre or original
//! is at the joined end stays whole.

use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::pattern::PatternKind;
use crate::repair::{Join, JoinOptions};
use crate::values::ValueInput;
use crate::{ConstraintKind, ConstraintUid, EntityKind, Ref, SketchText};

fn new_edit(params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1")
}

fn line_between(edit: &mut SketchEdit<'_>, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

/// A line with its own ends: the line, its start and its end.
fn line(edit: &mut SketchEdit<'_>, a: P2, b: P2) -> (EntityUid, EntityUid, EntityUid) {
    let (start, end) = (edit.add_point(a), edit.add_point(b));
    (line_between(edit, start, end), start, end)
}

fn circle(edit: &mut SketchEdit<'_>, center: EntityUid, radius: f64) -> EntityUid {
    edit.add_curve(EntityKind::Circle {
        center,
        radius,
        start: 0.0,
    })
}

fn fix(edit: &mut SketchEdit<'_>, id: EntityUid) {
    edit.def.entity_mut(id).unwrap().fixed = true;
}

fn at(edit: &SketchEdit<'_>, point: EntityUid) -> P2 {
    edit.existing_point(point).unwrap()
}

fn ends(edit: &SketchEdit<'_>, line: EntityUid) -> (EntityUid, EntityUid) {
    edit.def.entity(line).unwrap().kind.ends().unwrap()
}

fn fixed(edit: &SketchEdit<'_>, id: EntityUid) -> bool {
    edit.def.entity(id).unwrap().fixed
}

fn kind(edit: &SketchEdit<'_>, id: ConstraintUid) -> Option<ConstraintKind> {
    let found = edit.def.constraints.iter().find(|c| c.id == id);
    found.map(|c| c.kind.clone())
}

/// Join Open Ends with the default tolerance, which joins one pair.
fn join_one(edit: &mut SketchEdit<'_>) -> Join {
    let joined = edit.join_open_ends(None, &JoinOptions::default()).unwrap();
    assert_eq!(joined.joined.len(), 1, "{joined:?}");
    joined.joined[0]
}

/// The centre of the sketch's one pattern.
fn centre(def: &SketchDef) -> EntityUid {
    assert_eq!(def.patterns.len(), 1, "the pattern stays");
    match def.patterns[0].kind {
        PatternKind::Circular { center, .. } => center,
        ref other => panic!("{other:?}"),
    }
}

fn circles(def: &SketchDef) -> usize {
    def.entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Circle { .. }))
        .count()
}

#[test]
fn a_fixed_end_stays_where_it_is_and_the_joined_point_is_fixed() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    // The free end is the older one, and a constraint names it.
    let (_, _, free) = line(&mut edit, [0.0, 0.0], [20.0, 0.0]);
    let other = edit.add_point([20.0, 30.0]);
    edit.add_constraint(ConstraintKind::VerticalPoints {
        a: Ref::Point(free),
        b: Ref::Point(other),
    });
    let (_, held, _) = line(&mut edit, [20.03, 0.0], [20.03, 10.0]);
    fix(&mut edit, held);
    let joined = join_one(&mut edit);
    assert_eq!(joined.at, [20.03, 0.0]);
    assert_eq!(at(&edit, joined.kept), [20.03, 0.0]);
    assert!(fixed(&edit, joined.kept));
    edit.finish().unwrap();
}

#[test]
fn a_fixed_end_stays_against_an_arcs_end_too() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let center = edit.add_point([0.0, 0.0]);
    let start = edit.add_point([10.0, 0.0]);
    let end = edit.add_point([0.0, 10.0]);
    edit.add_curve(EntityKind::Arc { center, start, end });
    let (_, held, _) = line(&mut edit, [10.02, 0.0], [10.02, -10.0]);
    fix(&mut edit, held);
    let joined = join_one(&mut edit);
    assert_eq!(joined.at, [10.02, 0.0]);
    let (def, _) = edit.finish().unwrap();
    let kept = def.entity(joined.kept).unwrap();
    assert!(kept.fixed);
    assert!(
        matches!(kept.kind, EntityKind::Point { at } if dist(at, [10.02, 0.0]) < 1e-9),
        "{kept:?}"
    );
}

#[test]
fn a_symmetric_pair_joined_into_one_point_stays_on_its_axis() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (axis, _, _) = line(&mut edit, [0.0, -5.0], [0.0, 20.0]);
    edit.set_construction(&[axis], true).unwrap();
    let (_, _, left) = line(&mut edit, [-10.0, 0.0], [-0.02, 10.0]);
    let (_, right, _) = line(&mut edit, [0.02, 10.0], [10.0, 0.0]);
    let pair = edit.add_constraint(ConstraintKind::Symmetric {
        a: Ref::Point(left),
        b: Ref::Point(right),
        axis: Ref::Curve(axis),
        radii: true,
        centres: true,
    });
    let joined = join_one(&mut edit);
    assert_eq!(
        kind(&edit, pair),
        Some(ConstraintKind::Coincident {
            point: Ref::Point(joined.kept),
            entity: Ref::Curve(axis),
        })
    );
    edit.finish().unwrap();
}

#[test]
fn a_pattern_turned_about_a_joined_end_stays() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    // The end that is not the centre is the older one, which stays.
    let (first, _, _) = line(&mut edit, [-20.0, 0.0], [-0.02, 0.0]);
    let (second, turned, _) = line(&mut edit, [0.0, 0.0], [0.0, -20.0]);
    let middle = edit.add_point([10.0, 0.0]);
    let hole = circle(&mut edit, middle, 1.0);
    edit.circular_pattern(
        &[Ref::Curve(hole)],
        PointInput::Existing(turned),
        4,
        &ValueInput::Name("360 deg".to_owned()),
    )
    .unwrap();
    assert_eq!(circles(&edit.def), 4);
    let joined = join_one(&mut edit);
    assert_eq!(ends(&edit, first).1, joined.kept);
    assert_eq!(ends(&edit, second).0, joined.kept);
    let (def, _) = edit.finish().unwrap();
    assert_eq!(centre(&def), joined.kept);
    assert_eq!(circles(&def), 4);
}

#[test]
fn a_text_keeps_its_frame_at_a_joined_corner() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (_, _, older) = line(&mut edit, [-10.0, 0.0], [-0.02, 0.0]);
    let (_, corner, across) = line(&mut edit, [0.0, 0.0], [30.0, 0.0]);
    let up = edit.add_point([0.0, 10.0]);
    let mut text = SketchText::new(EntityUid(1000), "AB", [0.0, 0.0], 5.0);
    text.frame = vec![corner, across, up];
    edit.def.texts.push(text);
    let joined = join_one(&mut edit);
    assert_eq!(joined.kept, older);
    assert_eq!(edit.def.texts[0].frame, vec![older, across, up]);
    edit.def.check_definition().unwrap();
}

#[test]
fn a_patterns_original_and_its_copies_stay_when_its_end_is_joined() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    // The free end is the older one; the other is a patterned line's.
    let (free, _, _) = line(&mut edit, [0.0, -10.0], [-0.02, 0.0]);
    let (original, start, _) = line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
    let above = edit.add_point([0.0, 20.0]);
    let own = line_between(&mut edit, start, above);
    edit.rectangular_pattern(
        &[Ref::Curve(original)],
        [0.0, 1.0],
        None,
        [3, 1],
        [&ValueInput::Number(5.0), &ValueInput::Number(5.0)],
        [false, false],
    )
    .unwrap();
    let lines = |def: &SketchDef| {
        def.entities
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
            .count()
    };
    let before = lines(&edit.def);
    let joined = join_one(&mut edit);
    assert_eq!(joined.kept, start);
    assert_eq!(ends(&edit, free).1, start);
    assert_eq!(ends(&edit, own).0, start);
    let (def, _) = edit.finish().unwrap();
    assert_eq!(def.patterns.len(), 1);
    assert_eq!(lines(&def), before);
}

#[test]
fn remove_duplicates_keeps_fixed_points_a_symmetry_and_a_patterns_centre() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (axis, _, _) = line(&mut edit, [0.0, -5.0], [0.0, 20.0]);
    edit.set_construction(&[axis], true).unwrap();
    // One line twice: the second has the fixed end, the pattern's centre
    // and the partner of the first one's end in a symmetry.
    let (kept, start, end) = line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
    let (again, start2, end2) = line(&mut edit, [0.0, 0.0], [10.0, 0.0]);
    let pair = edit.add_constraint(ConstraintKind::Symmetric {
        a: Ref::Point(start),
        b: Ref::Point(start2),
        axis: Ref::Curve(axis),
        radii: true,
        centres: true,
    });
    fix(&mut edit, end2);
    let middle = edit.add_point([10.0, 6.0]);
    let hole = circle(&mut edit, middle, 1.0);
    edit.circular_pattern(
        &[Ref::Curve(hole)],
        PointInput::Existing(end2),
        3,
        &ValueInput::Name("360 deg".to_owned()),
    )
    .unwrap();
    let removed = edit.remove_duplicates(None, false).unwrap();
    assert_eq!(removed.len(), 1, "{removed:?}");
    assert_eq!((removed[0].curve, removed[0].kept), (again, Some(kept)));
    assert_eq!(ends(&edit, kept), (start, end));
    assert!(edit.def.entity(end2).is_none());
    assert!(fixed(&edit, end));
    assert_eq!(
        kind(&edit, pair),
        Some(ConstraintKind::Coincident {
            point: Ref::Point(start),
            entity: Ref::Curve(axis),
        })
    );
    let (def, _) = edit.finish().unwrap();
    assert_eq!(centre(&def), end);
    assert_eq!(circles(&def), 3);
}

#[test]
fn the_plain_join_still_meets_halfway_and_drops_what_says_nothing() {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let (_, _, a) = line(&mut edit, [0.0, 0.0], [20.0, 0.0]);
    let (_, b, _) = line(&mut edit, [20.04, 0.0], [20.0, 10.0]);
    edit.add_constraint(ConstraintKind::HorizontalPoints {
        a: Ref::Point(a),
        b: Ref::Point(b),
    });
    let joined = join_one(&mut edit);
    assert_eq!((joined.kept, joined.gone), (a, b));
    assert!(dist(joined.at, [20.02, 0.0]) < 1e-9);
    assert!(edit.def.constraints.is_empty());
    edit.finish().unwrap();
}
