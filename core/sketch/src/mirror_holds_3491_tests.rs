// SPDX-License-Identifier: MIT
//! Mirror holds each point's symmetry once (mitcad#3491, GitHub
//! mitcad/Mitcad#1180): a slot mirrored about one line and both slots
//! about a second leave nothing redundant and no freedom of their own, and
//! the copies follow the original. A sketch holding what Mirror wrote
//! before (a Symmetry of every mirrored curve) warns, and Auto Fix's
//! rewrite ([`hold_once`]) holds each point once with the same shape and
//! freedom; a group of Symmetries whose copies the user constrained is
//! left as it is.

use std::collections::{BTreeMap, BTreeSet};

use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::mirror_holds::{REPEATS_WARNING, hold_once, repeats_warning};
use crate::modify::Map2;
use crate::parameters::Parameters;
use crate::solve::Solved;
use crate::tools::SlotMode;
use crate::{ConstraintKind, ConstraintUid, EntityKind, Ref};

fn solve(def: &SketchDef) -> Solved {
    def.solve_with(&mut |_| Err("no parameters".to_owned()), &|_| String::new())
        .unwrap_or_else(|e| panic!("{}", e.message))
}

/// The degrees of freedom and redundant items of a definition's solve, as
/// Auto Fix gives them to [`hold_once`].
fn redundant(def: &SketchDef) -> Option<(usize, usize)> {
    def.solve_with(&mut |_| Err("no parameters".to_owned()), &|_| String::new())
        .ok()
        .filter(|s| s.status.conflicts.is_empty())
        .map(|s| (s.status.dof, s.status.redundant.len()))
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-7
}

/// A line between two fixed points: a mirror line that does not move.
fn fixed_line(edit: &mut SketchEdit, a: P2, b: P2) -> EntityUid {
    let start = edit.add_point(a);
    let end = edit.add_point(b);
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

/// The entities made since `from` entities, as a window over them picks
/// them: curves and points.
fn made_since(edit: &SketchEdit, from: usize) -> Vec<Ref> {
    edit.def.entities[from..]
        .iter()
        .map(|e| e.as_ref())
        .collect()
}

/// A slot between the centres `a` and `b`, 6 wide, with its construction
/// centre line: all its entities.
fn slot(edit: &mut SketchEdit, a: P2, b: P2) -> Vec<Ref> {
    let from = edit.def.entities.len();
    edit.slot(
        SlotMode::CenterToCenter {
            a: PointInput::At(a),
            b: PointInput::At(b),
        },
        6.0,
        false,
    )
    .unwrap();
    made_since(edit, from)
}

fn mirror_x(p: P2) -> P2 {
    [-p[0], p[1]]
}

fn mirror_y(p: P2) -> P2 {
    [p[0], -p[1]]
}

/// Each original point with its copy, from Mirror's entities and what it
/// made of them (in the same order).
fn copies_of(entities: &[Ref], made: &[Ref]) -> BTreeMap<EntityUid, EntityUid> {
    entities
        .iter()
        .zip(made)
        .map(|(a, b)| (a.uid(), b.uid()))
        .collect()
}

fn points(edit: &SketchEdit, refs: &[Ref]) -> Vec<EntityUid> {
    refs.iter()
        .filter(|r| edit.def.entity(r.uid()).is_some_and(|e| e.is_point()))
        .map(|r| r.uid())
        .collect()
}

/// The reported case without the offset (the model's test has it too): a
/// slot mirrored about the y axis, then both slots about the x axis. Each
/// copy's point is where its original mirrored is, also after the
/// original's centres move.
#[test]
fn slots_mirrored_twice_repeat_nothing_and_follow_the_original() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let vertical = fixed_line(&mut edit, [0.0, -50.0], [0.0, 50.0]);
    let horizontal = fixed_line(&mut edit, [-50.0, 0.0], [50.0, 0.0]);
    let original = slot(&mut edit, [10.0, 12.0], [30.0, 16.0]);
    let alone = edit.solved().unwrap().status;
    assert!(alone.redundant.is_empty(), "{alone:?}");

    let first = edit.mirror(&original, vertical).unwrap();
    let mut both = original.clone();
    both.extend(first.iter().copied());
    let second = edit.mirror(&both, horizontal).unwrap();
    let solved = edit.solved().unwrap();
    assert!(
        solved.status.redundant.is_empty(),
        "nothing repeats: {:?}",
        solved.status.redundant
    );
    assert_eq!(solved.status.dof, alone.dof, "the copies keep no freedom");
    // Nothing for Auto Fix either.
    assert_eq!(repeats_warning(&edit.def, &solved.status), None);
    assert!(hold_once(&edit.def, &redundant).is_none());

    // The original's centres moved: every copy follows.
    let in_first = copies_of(&original, &first);
    let in_second = copies_of(&both, &second);
    let centres: Vec<EntityUid> = points(&edit, &original)
        .into_iter()
        .filter(|p| {
            edit.def
                .entities
                .iter()
                .any(|e| matches!(e.kind, EntityKind::Arc { center, .. } if center == *p))
        })
        .collect();
    assert_eq!(centres.len(), 2, "the slot's end centres");
    for (p, to) in centres.iter().zip([[8.0, 20.0], [33.0, 9.0]]) {
        let e = edit.def.entity_mut(*p).unwrap();
        e.kind = EntityKind::Point { at: to };
        e.fixed = true;
    }
    let solved = edit.solved().unwrap();
    let at = |p: EntityUid| solved.points[&p];
    for p in points(&edit, &original) {
        let x = in_first[&p];
        assert!(near(at(x), mirror_x(at(p))), "{p:?} about the y axis");
        assert!(near(at(in_second[&p]), mirror_y(at(p))), "{p:?} about x");
        assert!(
            near(at(in_second[&x]), mirror_y(mirror_x(at(p)))),
            "{p:?} about both"
        );
    }
    assert!(solved.status.redundant.is_empty());
}

/// What Mirror wrote before mitcad#3491: copies, and a Symmetry of every
/// line, circle and arc with its copy.
fn old_mirror(edit: &mut SketchEdit, entities: &[Ref], axis: EntityUid) -> Vec<Ref> {
    let (a, b) = match edit.def.entity(axis).unwrap().kind {
        EntityKind::Line { start, end, .. } => (edit.at(start).unwrap(), edit.at(end).unwrap()),
        _ => unreachable!(),
    };
    let copies = edit
        .copy_entities(entities, &Map2::mirror(a, b), &BTreeSet::new(), false)
        .unwrap();
    for r in entities {
        if !edit.def.entity(r.uid()).unwrap().is_point() {
            edit.add_constraint(ConstraintKind::Symmetric {
                a: Ref::Curve(r.uid()),
                b: Ref::Curve(copies[&r.uid()]),
                axis: Ref::Curve(axis),
                radii: true,
                centres: true,
            });
        }
    }
    entities
        .iter()
        .map(|r| edit.def.entity(copies[&r.uid()]).unwrap().as_ref())
        .collect()
}

/// The reported case as Mirror wrote it before, and its sketch's degrees
/// of freedom with the slot alone.
fn old_design(edit: &mut SketchEdit) -> usize {
    let vertical = fixed_line(edit, [0.0, -50.0], [0.0, 50.0]);
    let horizontal = fixed_line(edit, [-50.0, 0.0], [50.0, 0.0]);
    let original = slot(edit, [10.0, 12.0], [30.0, 16.0]);
    let dof = edit.solved().unwrap().status.dof;
    let first = old_mirror(edit, &original, vertical);
    let mut both = original;
    both.extend(first);
    old_mirror(edit, &both, horizontal);
    dof
}

#[test]
fn what_mirror_wrote_before_warns_and_is_held_once() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let dof = old_design(&mut edit);
    let def = edit.def.clone();
    let before = solve(&def);
    assert!(!before.status.redundant.is_empty(), "the repeats");
    assert_eq!(before.status.dof, dof);
    let warning = repeats_warning(&def, &before.status).expect("a warning");
    assert!(warning.starts_with(REPEATS_WARNING), "{warning}");
    let count = before.status.redundant.len();
    let expected = if count == 1 {
        "A mirror's symmetries hold some points twice: 1 constraint follows from the others"
            .to_owned()
    } else {
        format!(
            "A mirror's symmetries hold some points twice: {count} constraints follow from the \
             others"
        )
    };
    assert_eq!(warning, expected, "every redundant one is the mirror's");

    let fixed = hold_once(&def, &redundant).expect("rewritten");
    let after = solve(&fixed);
    assert!(
        after.status.redundant.is_empty(),
        "{:?}",
        after.status.redundant
    );
    assert_eq!(after.status.dof, dof, "the same freedom");
    for (p, at) in &before.points {
        assert!(near(after.points[p], *at), "{p:?} stays");
    }
    assert_eq!(fixed.entities, def.entities, "only constraints change");
    assert_eq!(repeats_warning(&fixed, &after.status), None);
    assert!(hold_once(&fixed, &redundant).is_none(), "nothing left");
    // A Symmetry kept as it was keeps its id; the new ones come after.
    let old_ids: BTreeSet<ConstraintUid> = def.constraints.iter().map(|c| c.id).collect();
    let kept = fixed
        .constraints
        .iter()
        .filter(|c| old_ids.contains(&c.id))
        .count();
    assert!(kept > 0, "some whole-curve Symmetries stay");
    for c in &fixed.constraints {
        if let Some(old) = def.constraints.iter().find(|o| o.id == c.id) {
            assert_eq!(old.kind, c.kind, "an old id keeps its constraint");
        }
    }
}

/// A Symmetry whose copy the user constrained as well is no Mirror's as
/// it wrote them: no warning, nothing rewritten.
#[test]
fn symmetries_of_curves_the_user_constrained_stay() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let vertical = fixed_line(&mut edit, [0.0, -50.0], [0.0, 50.0]);
    let original = slot(&mut edit, [10.0, 12.0], [30.0, 16.0]);
    let copies = old_mirror(&mut edit, &original, vertical);
    let line = copies
        .iter()
        .find(|r| {
            matches!(
                edit.def.entity(r.uid()).unwrap().kind,
                EntityKind::Line { .. }
            ) && !edit.def.entity(r.uid()).unwrap().construction
        })
        .unwrap()
        .uid();
    let other = copies
        .iter()
        .rev()
        .find(|r| {
            matches!(
                edit.def.entity(r.uid()).unwrap().kind,
                EntityKind::Line { .. }
            ) && !edit.def.entity(r.uid()).unwrap().construction
        })
        .unwrap()
        .uid();
    assert_ne!(line, other);
    edit.add_constraint(ConstraintKind::Equal { a: line, b: other });
    let def = edit.def.clone();
    let status = solve(&def).status;
    assert!(!status.redundant.is_empty());
    assert_eq!(repeats_warning(&def, &status), None);
    assert!(hold_once(&def, &redundant).is_none());
}

/// Half an outline drawn from the mirror line and back (a line, an arc, a
/// line) mirrored: the arc's Symmetry holds the corners, the points on the
/// line are held on it once, nothing repeats.
#[test]
fn a_half_outline_on_the_mirror_line_repeats_nothing() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let axis = fixed_line(&mut edit, [0.0, -50.0], [0.0, 50.0]);
    let p0 = edit.add_point([0.0, 0.0]);
    let p1 = edit.add_point([10.0, 0.0]);
    let c = edit.add_point([10.0, 5.0]);
    let p2 = edit.add_point([10.0, 10.0]);
    let p3 = edit.add_point([0.0, 10.0]);
    let line = |start, end| EntityKind::Line {
        start,
        end,
        centerline: false,
    };
    let l1 = edit.add_curve(line(p0, p1));
    let arc = edit.add_curve(EntityKind::Arc {
        center: c,
        start: p1,
        end: p2,
    });
    let l2 = edit.add_curve(line(p2, p3));
    let before = edit.solved().unwrap().status;
    let count = edit.def.constraints.len();
    edit.mirror(&[Ref::Curve(l1), Ref::Curve(arc), Ref::Curve(l2)], axis)
        .unwrap();
    let solved = edit.solved().unwrap();
    assert!(
        solved.status.redundant.is_empty(),
        "{:?}",
        solved.status.redundant
    );
    // The two points on the line stay on it: one freedom each less.
    assert_eq!(solved.status.dof, before.dof - 2);
    let added: Vec<&ConstraintKind> = edit.def.constraints[count..]
        .iter()
        .map(|c| &c.kind)
        .collect();
    let on_line = added
        .iter()
        .filter(|k| matches!(k, ConstraintKind::Coincident { entity, .. } if *entity == Ref::Curve(axis)))
        .count();
    assert_eq!(on_line, 2, "{added:?}");
}

/// An arc slot (all arcs, the inner and outer about one centre) mirrored:
/// the copies keep no freedom of their own, conflict with nothing and lie
/// where the mirror puts them. Its own constraints already repeat each
/// other where it is drawn (its construction centre arc's ends move along
/// its end caps' tangents, which its own equation does not hold to first
/// order), so the copy of that geometry may repeat as much: only no new
/// freedom and no conflict are asked here.
#[test]
fn an_arc_slot_mirrored_keeps_no_freedom() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let axis = fixed_line(&mut edit, [0.0, -50.0], [0.0, 50.0]);
    let from = edit.def.entities.len();
    edit.slot(
        SlotMode::Arc {
            center: PointInput::At([25.0, 5.0]),
            start: PointInput::At([40.0, 5.0]),
            end: [25.0, 30.0],
        },
        4.0,
        false,
    )
    .unwrap();
    let entities = made_since(&edit, from);
    let before = edit.solved().unwrap().status;
    let count = edit.def.constraints.len();
    let made = edit.mirror(&entities, axis).unwrap();
    let solved = edit.solved().unwrap();
    let added = serde_json::to_string(&edit.def.constraints[count..]).unwrap();
    assert!(solved.status.conflicts.is_empty(), "{added}");
    assert_eq!(solved.status.dof, before.dof, "no new freedom: {added}");
    let copies = copies_of(&entities, &made);
    for p in points(&edit, &entities) {
        assert!(
            near(solved.points[&copies[&p]], mirror_x(solved.points[&p])),
            "{p:?}: {added}"
        );
    }
}

/// Two arcs about one centre point (as an exact offset's arc shares its
/// source's centre) and the lines between their ends, mirrored: one arc's
/// Symmetry holds the centre, the other's holds its ends alone
/// (`centres: false`), nothing repeats, no freedom of its own, and the
/// copies follow the original.
#[test]
fn arcs_about_one_centre_point_repeat_nothing() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let axis = fixed_line(&mut edit, [0.0, -50.0], [0.0, 50.0]);
    let from = edit.def.entities.len();
    let c = edit.add_point([20.0, 20.0]);
    let s1 = edit.add_point([25.0, 20.0]);
    let e1 = edit.add_point([20.0, 25.0]);
    let s2 = edit.add_point([28.0, 20.0]);
    let e2 = edit.add_point([20.0, 28.0]);
    edit.add_curve(EntityKind::Arc {
        center: c,
        start: s1,
        end: e1,
    });
    edit.add_curve(EntityKind::Arc {
        center: c,
        start: s2,
        end: e2,
    });
    for (start, end) in [(s1, s2), (e1, e2)] {
        edit.add_curve(EntityKind::Line {
            start,
            end,
            centerline: false,
        });
    }
    let entities = made_since(&edit, from);
    let before = edit.solved().unwrap().status;
    let count = edit.def.constraints.len();
    let made = edit.mirror(&entities, axis).unwrap();
    let solved = edit.solved().unwrap();
    assert!(
        solved.status.redundant.is_empty(),
        "{:?}",
        solved.status.redundant
    );
    assert_eq!(solved.status.dof, before.dof, "the copies keep no freedom");
    let ends_alone = edit.def.constraints[count..]
        .iter()
        .filter(|k| matches!(k.kind, ConstraintKind::Symmetric { centres: false, .. }))
        .count();
    assert_eq!(ends_alone, 1, "{:?}", &edit.def.constraints[count..]);
    // Written and read back as it is.
    let json = serde_json::to_value(&edit.def.constraints[count..]).unwrap();
    assert!(json.to_string().contains("\"centres\":false"), "{json}");

    // The centre moved far: the copies follow, no end flips over.
    let e = edit.def.entity_mut(c).unwrap();
    e.kind = EntityKind::Point { at: [30.0, 5.0] };
    e.fixed = true;
    let solved = edit.solved().unwrap();
    let copies = copies_of(&entities, &made);
    for p in [c, s1, e1, s2, e2] {
        assert!(
            near(solved.points[&copies[&p]], mirror_x(solved.points[&p])),
            "{p:?}"
        );
    }
}

/// Unchanged: a lone line takes one Symmetry of the two lines, an ellipse
/// its points' Symmetries and the Equal of its minor radius.
#[test]
fn a_line_and_an_ellipse_are_mirrored_as_before() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let axis = fixed_line(&mut edit, [0.0, -50.0], [0.0, 50.0]);
    let start = edit.add_point([5.0, 0.0]);
    let end = edit.add_point([20.0, 8.0]);
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    let count = edit.def.constraints.len();
    let made = edit.mirror(&[Ref::Curve(line)], axis).unwrap();
    let added: Vec<ConstraintKind> = edit.def.constraints[count..]
        .iter()
        .map(|c| c.kind.clone())
        .collect();
    assert_eq!(
        added,
        vec![ConstraintKind::Symmetric {
            a: Ref::Curve(line),
            b: made[0],
            axis: Ref::Curve(axis),
            radii: true,
            centres: true,
        }]
    );
    let ellipse = edit
        .ellipse(
            PointInput::At([30.0, 30.0]),
            PointInput::At([40.0, 30.0]),
            4.0,
            None,
            false,
        )
        .unwrap();
    let count = edit.def.constraints.len();
    edit.mirror(&[Ref::Curve(ellipse)], axis).unwrap();
    let kinds: Vec<String> = edit.def.constraints[count..]
        .iter()
        .map(|c| c.kind.type_name())
        .collect();
    assert_eq!(kinds, ["symmetric", "symmetric", "equal"]);
    let solved = edit.solved().unwrap();
    assert!(solved.status.redundant.is_empty());
}
