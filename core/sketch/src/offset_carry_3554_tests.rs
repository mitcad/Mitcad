// SPDX-License-Identifier: MIT
//! Geometry that hangs on a corner of an offset follows the corner when
//! the seed moves it (mitcad#3554). A vise's groove sketch has a rectangle
//! standing 1 mm on a corner of its clearance offset, its height a point
//! distance from that corner; the base's thickness moved the linked
//! channel, and with it the corner, 2 mm up, past the rectangle's top, and
//! the solve met the distance with the rectangle below the corner,
//! mirrored. The seed now moves the hanging geometry with the corner as the
//! solve's start, and the solve keeps it on its side.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::solve::Solved;
use crate::values::ValueInput;

const TOL: f64 = 1e-6;

fn fixed_point(id: u32, at: P2) -> Entity {
    let mut e = Entity::point(EntityUid(id), at);
    e.fixed = true;
    e
}

fn fixed_line(id: u32, start: u32, end: u32) -> Entity {
    let mut e = Entity::new(
        EntityUid(id),
        EntityKind::Line {
            start: EntityUid(start),
            end: EntityUid(end),
            centerline: false,
        },
    );
    e.fixed = true;
    e
}

fn solve(def: &SketchDef, params: &Parameters) -> Solved {
    def.solve_with(&mut |id| params.value(id).ok_or_else(String::new), &|id| {
        params.name(id)
    })
    .expect("the sketch solves")
}

fn line_points(def: &SketchDef, line: EntityUid) -> (EntityUid, EntityUid) {
    match def.entity(line).map(|e| &e.kind) {
        Some(EntityKind::Line { start, end, .. }) => (*start, *end),
        other => panic!("c{} is no line: {other:?}", line.0),
    }
}

#[test]
fn a_post_on_an_offsets_corner_stays_on_its_side_when_the_source_moves_past_it() {
    // A fixed corner (as a linked projection is): p1 (0, 0) to p2 (10, 0)
    // to p3 (10, 10), offset 1 mm.
    let mut params = Parameters::default();
    let def = SketchDef {
        entities: vec![
            fixed_point(1, [0.0, 0.0]),
            fixed_point(2, [10.0, 0.0]),
            fixed_point(3, [10.0, 10.0]),
            fixed_line(4, 1, 2),
            fixed_line(5, 2, 3),
        ],
        ..SketchDef::default()
    };
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let (_, results) = edit
        .offset(&[EntityUid(4), EntityUid(5)], &ValueInput::Number(1.0))
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert_eq!(results.len(), 2);
    // The offset's corner: the point its two lines share.
    let (a0, a1) = line_points(&def, results[0]);
    let (b0, b1) = line_points(&def, results[1]);
    let corner = [a0, a1]
        .into_iter()
        .find(|p| *p == b0 || *p == b1)
        .expect("the offset's corner");
    let solved = solve(&def, &params);
    let at = solved.points[&corner];
    // Below or above the source's first line: the side the post stands on,
    // away from it.
    let side = if at[1] < 0.0 { -1.0 } else { 1.0 };
    // A vertical post 2 mm long from the corner, away from the source, its
    // length a distance between its points (no side of its own).
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let top = edit.add_point([at[0], at[1] + 2.0 * side]);
    let post = edit.add_curve(EntityKind::Line {
        start: corner,
        end: top,
        centerline: false,
    });
    edit.add_constraint(ConstraintKind::Vertical { line: post });
    edit.add_dimension(
        DimensionKind::Distance {
            a: crate::Ref::Point(corner),
            b: crate::Ref::Point(top),
        },
        Some(&ValueInput::Number(2.0)),
        false,
        None,
    )
    .unwrap();
    let (mut def, _) = edit.finish().unwrap();
    let solved = solve(&def, &params);
    assert!(
        dist(solved.points[&top], [at[0], at[1] + 2.0 * side]) < TOL,
        "{solved:?}"
    );
    // The source moves 4 mm away from the post's side's opposite (as a
    // linked projection follows its face): the corner moves 4 mm, past the
    // post's top, where the post's stored top meets its length below it.
    for e in &mut def.entities {
        if let EntityKind::Point { at } = &mut e.kind
            && [EntityUid(1), EntityUid(2), EntityUid(3)].contains(&e.id)
        {
            at[1] += 4.0 * side;
        }
    }
    let solved = solve(&def, &params);
    let moved = solved.points[&corner];
    assert!(dist(moved, [at[0], at[1] + 4.0 * side]) < TOL, "{solved:?}");
    // The post stands on its side of the corner, as before.
    assert!(
        dist(solved.points[&top], [moved[0], moved[1] + 2.0 * side]) < TOL,
        "the post flipped: {solved:?}"
    );
}
