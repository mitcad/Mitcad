// SPDX-License-Identifier: MIT
//! Move/Copy of 3D sketch geometry (mitcad#6144), without the document: a
//! line and an arc translated, lines and a plane-bound circle turned about
//! a line of the sketch with their relations, a turn off the frame's axes,
//! a copy with the relations among the copied entities, what holds a move
//! short of its images, and the refusals in words.

use crate::Ref;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::spatial::*;
use crate::spatial_edit::*;
use crate::spatial_move::{SpatialHeldBy, SpatialMap};

use SpatialPointInput::{At, Existing};
use std::f64::consts::FRAC_PI_2;

const TOL: f64 = 1e-6;

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= TOL)
}

fn edit(def: SpatialSketchDef, params: &mut Parameters) -> SpatialEdit<'_> {
    SpatialEdit::new(def, params, FeatureUid(1), "3DSketch1")
}

/// Solves `def` and keeps where the solve put everything.
fn settle(def: &mut SpatialSketchDef, params: &Parameters) {
    let mut value = |id| params.value(id).ok_or_else(|| "no value".to_owned());
    let solved = def
        .build_with(&mut value, &SpatialInputs::default())
        .and_then(|mut model| model.solve())
        .unwrap_or_else(|e| panic!("{e}"));
    def.store_solved(&solved);
}

fn has(def: &SpatialSketchDef, kind: &SpatialConstraintKind) -> bool {
    def.constraints.iter().any(|c| c.kind == *kind)
}

/// Every point of `before` in `points` where `map` takes it in `after`.
fn assert_moved(
    before: &SpatialSketchDef,
    after: &SpatialSketchDef,
    points: &[EntityUid],
    map: &SpatialMap,
) {
    for p in points {
        let want = map.apply(before.position(*p).unwrap());
        let at = after.position(*p).unwrap();
        assert!(near(at, want), "p{} at {at:?}, wanted {want:?}", p.0);
    }
}

/// The turn of `angle` about `line`, as the command makes it.
fn about(e: &SpatialEdit<'_>, line: EntityUid, entities: &[Ref], angle: f64) -> SpatialMap {
    let axis = e.turn_axis(line, entities).unwrap();
    SpatialMap::rotation(axis.origin, axis.direction, angle).unwrap()
}

#[test]
fn a_line_and_an_arc_move_along_z() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let line = e
        .add_line(At([10.0, 2.0, 0.0]), At([20.0, 4.0, 6.0]), false)
        .unwrap();
    let [_, joint] = e.def.line(line).unwrap();
    let arc = e
        .add_arc(&ArcRequest::new(
            Existing(joint),
            At([26.0, 10.0, 9.0]),
            ArcPlacement::Centre {
                center: At([26.0, 4.0, 6.0]),
                normal: [0.3, 0.5, 1.0],
            },
        ))
        .unwrap()
        .arc;
    let other = e.add_point([1.0, 1.0, 1.0]).unwrap();
    let (mut before, _, _) = e.finish().unwrap();
    settle(&mut before, &params);

    let map = SpatialMap::translation([0.0, 0.0, 10.0]);
    let mut e = edit(before.clone(), &mut params);
    let moved = e
        .move_entities(&[Ref::Curve(line), Ref::Curve(arc)], &map)
        .unwrap();
    let (mut after, _, _) = e.finish().unwrap();
    settle(&mut after, &params);
    let points = [
        before.curve(line).unwrap().points(),
        before.curve(arc).unwrap().points(),
    ]
    .concat();
    assert_moved(&before, &after, &points, &map);
    assert_moved(&before, &after, &[other], &SpatialMap::IDENTITY);
    // The arc in its own plane, of its own radius.
    let ((n, r), (m, s)) = (
        before.stored_round(arc).unwrap(),
        after.stored_round(arc).unwrap(),
    );
    assert!(near(n, m) && (r - s).abs() <= TOL, "{n:?} {m:?} {r} {s}");
    assert_eq!(moved.held(&after), None);
}

#[test]
fn a_turn_about_a_line_takes_the_relations_with_it() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    // The axis: parallel to X, off the origin.
    let axis = e
        .add_line(At([0.0, 5.0, 2.0]), At([10.0, 5.0, 2.0]), false)
        .unwrap();
    let up = e
        .add_line(At([3.0, 8.0, 0.0]), At([3.0, 8.0, 7.0]), false)
        .unwrap();
    let circle = e
        .add_circle(
            At([20.0, 9.0, 4.0]),
            3.0,
            [0.0, 0.0, 1.0],
            Some(SpatialDirection {
                axis: SpatialAxis::Z,
                sense: SpatialSense::Positive,
            }),
            false,
        )
        .unwrap();
    e.add_constraint(SpatialConstraintKind::Align {
        line: up,
        axis: SpatialAxis::Z,
        sense: SpatialSense::Positive,
    })
    .unwrap();
    let (mut before, _, _) = e.finish().unwrap();
    settle(&mut before, &params);
    let entities = [Ref::Curve(up), Ref::Curve(circle)];
    let points = [
        before.curve(up).unwrap().points(),
        before.curve(circle).unwrap().points(),
    ]
    .concat();

    // A quarter turn about +X takes Z to -Y: still the frame's axes.
    let mut e = edit(before.clone(), &mut params);
    let map = about(&e, axis, &entities, FRAC_PI_2);
    let moved = e.move_entities(&entities, &map).unwrap();
    let (mut after, _, _) = e.finish().unwrap();
    settle(&mut after, &params);
    assert_moved(&before, &after, &points, &map);
    assert_eq!(moved.held(&after), None);
    assert!(
        has(
            &after,
            &SpatialConstraintKind::Align {
                line: up,
                axis: SpatialAxis::Y,
                sense: SpatialSense::Negative,
            }
        ),
        "{:?}",
        after.constraints
    );
    let SpatialCurveKind::Circle { plane, .. } = &after.curve(circle).unwrap().kind else {
        panic!()
    };
    assert_eq!(
        *plane,
        Some(SpatialDirection {
            axis: SpatialAxis::Y,
            sense: SpatialSense::Negative,
        })
    );
    // The axis stays where it was.
    let ends = before.line(axis).unwrap();
    assert_moved(&before, &after, &ends, &SpatialMap::IDENTITY);

    // An oblique turn: along the turned directions, the circle's plane
    // free and held along its turned normal.
    let mut e = edit(before.clone(), &mut params);
    let map = about(&e, axis, &entities, 0.5);
    let moved = e.move_entities(&entities, &map).unwrap();
    let (mut after, _, _) = e.finish().unwrap();
    settle(&mut after, &params);
    assert_moved(&before, &after, &points, &map);
    assert_eq!(moved.held(&after), None);
    let z = map.turn([0.0, 0.0, 1.0]);
    let along = |line: EntityUid| {
        after.constraints.iter().any(|c| {
            matches!(&c.kind, SpatialConstraintKind::AlignAlong { line: l, direction, .. }
                if *l == line && near(*direction, z))
        })
    };
    assert!(along(up), "{:?}", after.constraints);
    assert!(
        after.constraints.iter().any(|c| {
            matches!(&c.kind, SpatialConstraintKind::NormalAlong { curve, direction }
                if *curve == circle && near(*direction, z))
        }),
        "{:?}",
        after.constraints
    );
    assert!(near(after.stored_round(circle).unwrap().0, z));
}

#[test]
fn a_copy_has_the_relations_among_its_entities_only() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let a = e
        .add_line(At([0.0, 0.0, 0.0]), At([10.0, 0.0, 0.0]), false)
        .unwrap();
    let [start, corner] = e.def.line(a).unwrap();
    let b = e
        .add_line(Existing(corner), At([10.0, 6.0, 3.0]), false)
        .unwrap();
    let stays = e
        .add_line(At([0.0, 20.0, 0.0]), At([10.0, 20.0, 0.0]), false)
        .unwrap();
    e.add_constraint(SpatialConstraintKind::Perpendicular { a, b })
        .unwrap();
    e.add_constraint(SpatialConstraintKind::Parallel { a, b: stays })
        .unwrap();
    e.fix(start).unwrap();
    let (mut before, _, _) = e.finish().unwrap();
    settle(&mut before, &params);

    let map = SpatialMap::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap();
    let mut e = edit(before.clone(), &mut params);
    let made = e.copy_moved(&[Ref::Curve(a), Ref::Curve(b)], &map).unwrap();
    let (mut after, report, _) = e.finish().unwrap();
    settle(&mut after, &params);
    let [Ref::Curve(ca), Ref::Curve(cb)] = made[..] else {
        panic!("{made:?}")
    };
    assert_eq!(
        report.points.len(),
        3,
        "the corner is one point of the copy"
    );
    assert_eq!(after.line(ca).unwrap()[1], after.line(cb).unwrap()[0]);
    for (from, to) in [(a, ca), (b, cb)] {
        let (from, to) = (before.line(from).unwrap(), after.line(to).unwrap());
        for k in 0..2 {
            let want = map.apply(before.position(from[k]).unwrap());
            assert!(near(after.position(to[k]).unwrap(), want));
        }
        assert_moved(&before, &after, &from, &SpatialMap::IDENTITY);
    }
    // Square to each other as the originals; not parallel to the line that
    // was not copied, not fixed.
    assert_eq!(after.constraints.len(), before.constraints.len() + 1);
    assert!(has(
        &after,
        &SpatialConstraintKind::Perpendicular { a: ca, b: cb }
    ));
}

#[test]
fn a_fixed_point_and_on_sketch_plane_hold_a_move() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let line = e
        .add_line(At([0.0, 0.0, 0.0]), At([10.0, 0.0, 0.0]), false)
        .unwrap();
    let [start, end] = e.def.line(line).unwrap();
    let (base, _, _) = e.finish().unwrap();

    let mut e = edit(base.clone(), &mut params);
    let fix = e.fix(start).unwrap();
    let moved = e
        .move_entities(
            &[Ref::Curve(line)],
            &SpatialMap::translation([0.0, 4.0, 3.0]),
        )
        .unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    settle(&mut def, &params);
    let held = moved.held(&def).unwrap();
    assert!((held.short - 5.0).abs() <= TOL, "{held:?}");
    assert_eq!(held.by, SpatialHeldBy::Fixed);
    assert_eq!(held.relations, vec![fix]);
    assert_eq!(held.points, vec![start]);

    let mut e = edit(base, &mut params);
    let on_plane = e.keep_on_sketch_plane(&[start, end]).unwrap();
    let moved = e
        .move_entities(
            &[Ref::Curve(line)],
            &SpatialMap::translation([1.0, 0.0, 2.5]),
        )
        .unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    settle(&mut def, &params);
    let held = moved.held(&def).unwrap();
    assert!((held.short - 2.5).abs() <= TOL, "{held:?}");
    assert_eq!(held.by, SpatialHeldBy::SketchPlane);
    assert_eq!(held.relations, vec![on_plane]);
    assert!(near(def.position(end).unwrap(), [11.0, 0.0, 0.0]));

    // A turn out of the plane would flatten it: refused in words; one in
    // the plane is not held.
    let mut e = edit(def.clone(), &mut params);
    let out = SpatialMap::rotation([0.0; 3], [0.0, 1.0, 0.0], FRAC_PI_2).unwrap();
    let refused = e.move_entities(&[Ref::Curve(line)], &out).unwrap_err();
    assert!(refused.contains("Release from Plane"), "{refused}");
    let flat = SpatialMap::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap();
    let mut e = edit(def, &mut params);
    let moved = e.move_entities(&[Ref::Curve(line)], &flat).unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    settle(&mut def, &params);
    assert_eq!(moved.held(&def), None);
    assert!(near(def.position(end).unwrap(), [0.0, 11.0, 0.0]));
}

#[test]
fn an_axis_is_a_line_that_does_not_turn() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let line = e
        .add_line(At([0.0, 0.0, 0.0]), At([0.0, 0.0, 10.0]), false)
        .unwrap();
    let circle = e
        .add_circle(At([5.0, 0.0, 0.0]), 2.0, [0.0, 0.0, 1.0], None, false)
        .unwrap();
    let axis = e.turn_axis(line, &[Ref::Curve(circle)]).unwrap();
    assert!(near(axis.direction, [0.0, 0.0, 1.0]));
    let own = e.turn_axis(line, &[Ref::Curve(line)]).unwrap_err();
    assert!(own.contains("one of the lines to turn"), "{own}");
    let round = e.turn_axis(circle, &[Ref::Curve(line)]).unwrap_err();
    assert!(round.contains("only when it is a straight line"), "{round}");
    let map = SpatialMap::translation([1.0, 0.0, 0.0]);
    let none = e.move_entities(&[], &map).unwrap_err();
    assert!(none.contains("pick points or curves"), "{none}");
    let middle = e.move_entities(&[Ref::Mid(line)], &map).unwrap_err();
    assert!(middle.contains("not a midpoint"), "{middle}");
}
