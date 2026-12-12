// SPDX-License-Identifier: MIT
//! Trim and Extend on a curve that Mirror ties to its copy (mitcad#4239,
//! GitHub mitcad/Mitcad#1469). Mirror holds a copied line, circle or arc
//! with a symmetry of the whole curves (mitcad#3491). Trim and Extend
//! change only the clicked curve: a line's or an arc's symmetry moves to a
//! construction curve along its old extent (its full side), and a circle
//! made an arc keeps its center's symmetry and an Equal radius. The copy
//! stays where it was, and the sketch solves with no new conflict, no new
//! redundancy and no more freedom than before.

use std::collections::BTreeMap;

use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::tools::SlotMode;
use crate::{ConstraintKind, EntityKind, Ref};

fn near(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-6
}

/// The y axis as a mirror line between two fixed points.
fn axis(edit: &mut SketchEdit) -> EntityUid {
    let start = edit.add_point([0.0, -50.0]);
    let end = edit.add_point([0.0, 50.0]);
    for p in [start, end] {
        edit.def.entity_mut(p).unwrap().fixed = true;
    }
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    edit.def.entity_mut(line).unwrap().construction = true;
    line
}

fn line(edit: &mut SketchEdit, a: P2, b: P2) -> EntityUid {
    let start = edit.add_point(a);
    let end = edit.add_point(b);
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

/// An arc about `center` of `radius` from `from` to `to` degrees (counter
/// clockwise).
fn arc(edit: &mut SketchEdit, center: P2, radius: f64, from: f64, to: f64) -> EntityUid {
    let at = |deg: f64| {
        let a = deg.to_radians();
        [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
    };
    let c = edit.add_point(center);
    let start = edit.add_point(at(from));
    let end = edit.add_point(at(to));
    edit.add_curve(EntityKind::Arc {
        center: c,
        start,
        end,
    })
}

/// A curve with its points, as a window picks them for Mirror.
fn with_points(edit: &SketchEdit, curve: EntityUid) -> Vec<Ref> {
    let mut refs = vec![Ref::Curve(curve)];
    refs.extend(
        edit.def
            .entity(curve)
            .unwrap()
            .kind
            .points()
            .into_iter()
            .map(Ref::Point),
    );
    refs
}

/// Mirrors `entities` about `axis` and returns the copies' points with
/// where they are.
fn mirror(edit: &mut SketchEdit, entities: &[Ref], axis: EntityUid) -> BTreeMap<EntityUid, P2> {
    let copies = edit.mirror(entities, axis).unwrap();
    let solved = edit.solved().unwrap();
    let mut points = BTreeMap::new();
    for r in copies {
        let e = edit.def.entity(r.uid()).unwrap();
        let ids = if e.is_point() {
            vec![e.id]
        } else {
            e.kind.points()
        };
        for p in ids {
            points.insert(p, solved.points[&p]);
        }
    }
    points
}

/// What a test sketch is: the curve to trim or extend and the entities
/// to mirror.
type Build<'b> = &'b dyn Fn(&mut SketchEdit) -> (EntityUid, Vec<Ref>);

/// Builds the sketch twice, once with `build`'s entities mirrored about
/// the y axis, runs `op` on the picked curve of each and returns the
/// mirrored one to `then`. With the mirror, the copy's points stay where
/// they were and the sketch solves with no new conflict or redundancy; its
/// degrees of freedom grow by no more than what the removed piece frees
/// in the sketch without the mirror (none where that one loses freedom).
fn check(
    build: Build<'_>,
    op: &dyn Fn(&mut SketchEdit, EntityUid),
    then: &dyn Fn(&SketchEdit, EntityUid),
) {
    let freed = {
        let mut params = Parameters::default();
        let mut edit = new_edit(&mut params);
        axis(&mut edit);
        let (picked, _) = build(&mut edit);
        let before = freedom(&edit);
        op(&mut edit, picked);
        let after = freedom(&edit);
        after.0.saturating_sub(before.0)
    };
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let axis = axis(&mut edit);
    let (picked, entities) = build(&mut edit);
    let copy = mirror(&mut edit, &entities, axis);
    let before = freedom(&edit);
    op(&mut edit, picked);
    let solved = edit.solved().unwrap();
    assert!(
        solved.status.conflicts.is_empty(),
        "no conflict: {:?}",
        solved.status.conflicts
    );
    assert!(
        solved.status.redundant.len() <= before.1,
        "nothing new repeats: {:?}",
        solved.status.redundant
    );
    assert!(
        solved.status.dof <= before.0 + freed,
        "no more freedom: {} after, {} before, {freed} freed",
        solved.status.dof,
        before.0
    );
    for (p, at) in &copy {
        assert!(
            near(solved.points[p], *at),
            "the copy's point {p:?} stays at {at:?}, now {:?}",
            solved.points[p]
        );
    }
    then(&edit, picked);
}

fn trim_at(at: P2) -> impl Fn(&mut SketchEdit, EntityUid) {
    move |edit, id| edit.trim(id, at).unwrap()
}

fn extend_at(at: P2) -> impl Fn(&mut SketchEdit, EntityUid) {
    move |edit, id| {
        edit.extend(id, at).unwrap();
    }
}

fn freedom(edit: &SketchEdit) -> (usize, usize) {
    let s = edit.solved().unwrap();
    (s.status.dof, s.status.redundant.len())
}

fn new_edit(params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1")
}

/// The construction curves holding a symmetry of a whole curve.
fn full_sides(edit: &SketchEdit) -> Vec<EntityUid> {
    edit.def
        .entities
        .iter()
        .filter(|e| e.construction && !e.is_point())
        .filter(|e| {
            edit.def.constraints.iter().any(|c| {
                matches!(c.kind, ConstraintKind::Symmetric { a, b, .. }
                    if a == Ref::Curve(e.id) || b == Ref::Curve(e.id))
            })
        })
        .map(|e| e.id)
        .collect()
}

fn ends(edit: &SketchEdit, curve: EntityUid) -> (P2, P2) {
    let solved = edit.solved().unwrap();
    let (s, e) = edit.def.entity(curve).unwrap().kind.ends().unwrap();
    (solved.points[&s], solved.points[&e])
}

/// A line from (10, 5) to (30, 5), crossed by vertical lines at `xs`.
fn crossed_line(edit: &mut SketchEdit, xs: &[f64]) -> (EntityUid, Vec<Ref>) {
    let original = line(edit, [10.0, 5.0], [30.0, 5.0]);
    for x in xs {
        line(edit, [*x, 0.0], [*x, 10.0]);
    }
    (original, with_points(edit, original))
}

/// An arc about (20, 0) of radius 10 from -60 to 60 degrees, crossed by
/// horizontal lines at `ys`.
fn crossed_arc(edit: &mut SketchEdit, ys: &[f64]) -> (EntityUid, Vec<Ref>) {
    let original = arc(edit, [20.0, 0.0], 10.0, -60.0, 60.0);
    for y in ys {
        line(edit, [25.0, *y], [40.0, *y]);
    }
    (original, with_points(edit, original))
}

#[test]
fn a_mirrored_line_trimmed_at_one_end_leaves_its_copy() {
    check(
        &|edit| crossed_line(edit, &[20.0]),
        &trim_at([25.0, 5.0]),
        &|edit, original| {
            let (a, b) = ends(edit, original);
            assert!(near(a, [10.0, 5.0]) && near(b, [20.0, 5.0]), "{a:?} {b:?}");
            let sides = full_sides(edit);
            assert_eq!(sides.len(), 1, "a full side holds the symmetry");
            let (a, b) = ends(edit, sides[0]);
            assert!(near(a, [10.0, 5.0]) && near(b, [30.0, 5.0]), "{a:?} {b:?}");
        },
    );
}

#[test]
fn a_mirrored_line_trimmed_in_the_middle_leaves_its_copy() {
    check(
        &|edit| crossed_line(edit, &[15.0, 25.0]),
        &trim_at([20.0, 5.0]),
        &|edit, original| {
            let (a, b) = ends(edit, original);
            assert!(near(a, [10.0, 5.0]) && near(b, [15.0, 5.0]), "{a:?} {b:?}");
            assert_eq!(full_sides(edit).len(), 1);
        },
    );
}

#[test]
fn a_mirrored_arc_trimmed_at_one_end_leaves_its_copy() {
    let pick = (-40.0f64).to_radians();
    check(
        &|edit| crossed_arc(edit, &[0.0]),
        &trim_at([20.0 + 10.0 * pick.cos(), 10.0 * pick.sin()]),
        &|edit, original| {
            let (a, _) = ends(edit, original);
            assert!(near(a, [30.0, 0.0]), "the arc starts at the cut: {a:?}");
            assert_eq!(full_sides(edit).len(), 1);
        },
    );
}

#[test]
fn a_mirrored_arc_trimmed_in_the_middle_leaves_its_copy() {
    check(
        &|edit| crossed_arc(edit, &[3.0, -3.0]),
        &trim_at([30.0, 0.0]),
        &|edit, _| {
            assert_eq!(full_sides(edit).len(), 1);
            let arcs = edit
                .def
                .entities
                .iter()
                .filter(|e| !e.construction && matches!(e.kind, EntityKind::Arc { .. }))
                .count();
            assert_eq!(arcs, 3, "two pieces and the copy");
        },
    );
}

/// A circle about (20, 10) of radius 5, crossed by a horizontal line
/// through its centre.
fn crossed_circle(edit: &mut SketchEdit) -> (EntityUid, Vec<Ref>) {
    let c = edit.add_point([20.0, 10.0]);
    let original = edit.add_curve(EntityKind::Circle {
        center: c,
        radius: 5.0,
        start: 0.0,
    });
    line(edit, [-40.0, 10.0], [40.0, 10.0]);
    (original, with_points(edit, original))
}

/// The reported case: a circle mirrored, then trimmed where a line crosses
/// it twice, and its copy trimmed as well, as the report's drag did.
#[test]
fn a_mirrored_circle_made_an_arc_keeps_its_copy_and_both_can_be_trimmed() {
    check(
        &crossed_circle,
        &trim_at([20.0, 15.0]),
        &|edit, original| {
            assert!(matches!(
                edit.def.entity(original).unwrap().kind,
                EntityKind::Arc { .. }
            ));
            // The copy circle's radius follows the arc's.
            let copy = edit
                .def
                .entities
                .iter()
                .find(|e| matches!(e.kind, EntityKind::Circle { .. }))
                .unwrap()
                .id;
            assert!(edit.def.constraints.iter().any(|c| c.kind
                == ConstraintKind::Equal {
                    a: original,
                    b: copy
                }));
        },
    );
    // Both trimmed: both are arcs, mirrored.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let axis = axis(&mut edit);
    let (original, entities) = crossed_circle(&mut edit);
    mirror(&mut edit, &entities, axis);
    let before = freedom(&edit);
    edit.trim(original, [20.0, 15.0]).unwrap();
    let copy = edit
        .def
        .entities
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Circle { .. }))
        .unwrap()
        .id;
    edit.trim(copy, [-20.0, 15.0]).unwrap();
    let solved = edit.solved().unwrap();
    assert!(solved.status.conflicts.is_empty());
    assert!(solved.status.redundant.len() <= before.1);
    let (a, b) = ends(&edit, original);
    let (p, q) = ends(&edit, copy);
    let mirrored = |x: P2| [-x[0], x[1]];
    assert!(
        near(mirrored(a), q) && near(mirrored(b), p),
        "{a:?} {b:?} {p:?} {q:?}"
    );
}

/// A slot from (10, 12) to (30, 12), 6 wide, crossed by the lines
/// `crossing`; the slot's curve nearest `pick` and the slot's entities.
fn slot(edit: &mut SketchEdit, crossing: &[(P2, P2)], pick: P2) -> (EntityUid, Vec<Ref>) {
    let from = edit.def.entities.len();
    edit.slot(
        SlotMode::CenterToCenter {
            a: PointInput::At([10.0, 12.0]),
            b: PointInput::At([30.0, 12.0]),
        },
        6.0,
        false,
    )
    .unwrap();
    let slot: Vec<Ref> = edit.def.entities[from..]
        .iter()
        .map(|e| e.as_ref())
        .collect();
    for (a, b) in crossing {
        line(edit, *a, *b);
    }
    let solved = edit.solved().unwrap();
    let picked = slot
        .iter()
        .filter_map(|r| match r {
            Ref::Curve(id) if !edit.def.entity(*id).unwrap().construction => Some(*id),
            _ => None,
        })
        .min_by(|a, b| {
            let d = |id: &EntityUid| solved.curves[id].closest(pick).1;
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    (picked, slot)
}

/// A slot mirrored, then one of its end arcs and one of its sides
/// trimmed at one end and in the middle.
#[test]
fn a_mirrored_slot_trimmed_at_one_end_and_in_the_middle_leaves_its_copy() {
    let cases: [(&[(P2, P2)], P2); 4] = [
        // The right end arc: at one end, in the middle.
        (&[([32.0, 0.0], [32.0, 30.0])], [30.78, 14.9]),
        (&[([32.0, 0.0], [32.0, 30.0])], [33.0, 12.0]),
        // The top side: at one end, in the middle.
        (&[([15.0, 13.0], [15.0, 17.0])], [12.0, 15.0]),
        (
            &[([15.0, 13.0], [15.0, 17.0]), ([25.0, 13.0], [25.0, 17.0])],
            [20.0, 15.0],
        ),
    ];
    for (crossing, pick) in cases {
        check(
            &|edit| slot(edit, crossing, pick),
            &trim_at(pick),
            &|_, _| {},
        );
    }
}

/// A line from (10, 5) to (20, 5) and a vertical line at x = 30.
fn short_line(edit: &mut SketchEdit) -> (EntityUid, Vec<Ref>) {
    let original = line(edit, [10.0, 5.0], [20.0, 5.0]);
    line(edit, [30.0, 0.0], [30.0, 10.0]);
    (original, with_points(edit, original))
}

#[test]
fn a_mirrored_line_extended_leaves_its_copy() {
    check(&short_line, &extend_at([19.0, 5.0]), &|edit, original| {
        let (a, b) = ends(edit, original);
        assert!(near(a, [10.0, 5.0]) && near(b, [30.0, 5.0]), "{a:?} {b:?}");
        let sides = full_sides(edit);
        assert_eq!(sides.len(), 1);
        let (a, b) = ends(edit, sides[0]);
        assert!(near(a, [10.0, 5.0]) && near(b, [20.0, 5.0]), "{a:?} {b:?}");
    });
}

/// An arc about (20, 0) of radius 5 from 0 to 270 degrees, with a line
/// from its start outwards: the extension meets it there.
fn open_arc(edit: &mut SketchEdit) -> (EntityUid, Vec<Ref>) {
    let original = arc(edit, [20.0, 0.0], 5.0, 0.0, 270.0);
    let start = match edit.def.entity(original).unwrap().kind {
        EntityKind::Arc { start, .. } => start,
        _ => unreachable!(),
    };
    let tip = edit.add_point([35.0, 0.0]);
    edit.add_curve(EntityKind::Line {
        start,
        end: tip,
        centerline: false,
    });
    (original, with_points(edit, original))
}

/// An arc extended all the way round becomes a circle; its full side keeps
/// the symmetry, which a circle and an arc cannot share.
#[test]
fn a_mirrored_arc_extended_to_a_circle_leaves_its_copy() {
    check(&open_arc, &extend_at([20.0, -5.0]), &|edit, original| {
        assert!(matches!(
            edit.def.entity(original).unwrap().kind,
            EntityKind::Circle { .. }
        ));
    });
}
