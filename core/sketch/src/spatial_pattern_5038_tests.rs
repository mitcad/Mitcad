// SPDX-License-Identifier: MIT
//! Mirror and patterns of a 3D sketch, the follow-up of mitcad#4707
//! (mitcad#5038), without the document: two arc copies that end at one
//! copy point add no redundant relation (a rectangular pattern of two arcs
//! ending at one point, a mirror of two arcs starting at one point, whose
//! copies end there), and a copy deleted stays deleted when the pattern is
//! edited, also a whole instance whose copies were all deleted, also after
//! the definition is read back from its file form.

use crate::Ref;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::spatial::*;
use crate::spatial_edit::*;
use crate::spatial_pattern::*;
use crate::values::ValueInput;

use SpatialPointInput::{At, Existing};
use mitcad_solver::SpatialMap;

const TOL: f64 = 1e-6;

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= TOL)
}

fn solve(def: &SpatialSketchDef, params: &Parameters) -> SpatialSolved {
    let mut value = |id| params.value(id).ok_or_else(|| "no value".to_owned());
    def.build_with(&mut value, &SpatialInputs::default())
        .and_then(|mut model| model.solve())
        .unwrap_or_else(|e| panic!("{e}"))
}

fn edit<'a>(def: SpatialSketchDef, params: &'a mut Parameters) -> SpatialEdit<'a> {
    SpatialEdit::new(def, params, FeatureUid(1), "3DSketch1")
}

fn settle(def: &mut SpatialSketchDef, params: &Parameters) -> SpatialSolved {
    let solved = solve(def, params);
    def.store_solved(&solved);
    solved
}

/// An arc about `center` from `start` to `end` (an existing point) about
/// `normal`.
fn arc(
    e: &mut SpatialEdit<'_>,
    center: [f64; 3],
    start: SpatialPointInput,
    end: SpatialPointInput,
    normal: [f64; 3],
) -> ArcMade {
    e.add_arc(&ArcRequest::new(
        start,
        end,
        ArcPlacement::Centre {
            center: At(center),
            normal,
        },
    ))
    .unwrap()
}

/// Every point copy of instance `index` of the first pattern where `map`
/// takes its original.
fn assert_images(
    def: &SpatialSketchDef,
    solved: &SpatialSolved,
    index: [u32; 3],
    map: &SpatialMap,
) {
    let (points, _) = def.patterns[0].patterned(def);
    assert!(!points.is_empty());
    for p in points {
        let q = def.patterns[0]
            .copy_of(index, Ref::Point(p))
            .unwrap_or_else(|| panic!("no copy of p{} in {index:?}", p.0))
            .uid();
        let want = map.apply(solved.points[&p]);
        assert!(
            near(solved.points[&q], want),
            "p{} of {index:?} at {:?}, wanted {want:?}",
            q.0,
            solved.points[&q]
        );
    }
}

/// A rectangular pattern of two arcs that end at one point, their radii
/// there at right angles: in the copy that point ends both copies, each
/// arc keeps its distance from its centre, and the image binds only the
/// direction square to both radii. No relation is redundant, the copies
/// add no freedom and are where the pattern puts them.
#[test]
fn two_arc_copies_ending_at_one_point_add_no_redundant_relation() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    // In the XY plane about the origin, from +X to +Y: it ends at j.
    let first = arc(
        &mut e,
        [0.0, 0.0, 0.0],
        At([10.0, 0.0, 0.0]),
        At([0.0, 10.0, 0.0]),
        [0.0, 0.0, 1.0],
    );
    let joint = first.end;
    // In the plane x = 0, from (0, 20, -10) up to j: also ends at j, its
    // radius there along Z.
    let second = arc(
        &mut e,
        [0.0, 10.0, -10.0],
        At([0.0, 20.0, -10.0]),
        Existing(joint),
        [1.0, 0.0, 0.0],
    );
    let before = solve(&e.def.clone(), e.params()).status.dof;
    let kind = SpatialPatternKind::Rectangular {
        directions: vec![SpatialPatternDirection {
            along: SpatialPatternRef::Frame(SpatialAxis::X),
            count: 2,
            distance: ValueInput::Number(40.0),
            extent: false,
            symmetric: false,
        }],
    };
    e.add_pattern(&kind, &[Ref::Curve(first.arc), Ref::Curve(second.arc)])
        .unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    // Both copies end at the joint's copy.
    let joint_copy = def.patterns[0]
        .copy_of([1, 0, 0], Ref::Point(joint))
        .unwrap()
        .uid();
    for original in [first.arc, second.arc] {
        let copied = def.patterns[0]
            .copy_of([1, 0, 0], Ref::Curve(original))
            .unwrap()
            .uid();
        let SpatialCurveKind::Arc { end, .. } = def.curve(copied).unwrap().kind else {
            panic!("an arc's copy is an arc")
        };
        assert_eq!(end, joint_copy);
    }
    let solved = settle(&mut def, &params);
    assert!(
        solved.status.redundant.is_empty(),
        "redundant: {:?}",
        solved.status.redundant
    );
    assert_eq!(solved.status.dof, before, "the copies add no freedom");
    assert_images(
        &def,
        &solved,
        [1, 0, 0],
        &SpatialMap::translation([40.0, 0.0, 0.0]),
    );
}

/// A mirror turns arcs' senses: two arcs that start at one point have
/// copies that end at its image, and that adds no redundant relation
/// either.
#[test]
fn mirrored_arcs_starting_at_one_point_add_no_redundant_relation() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    // From j = (15, 0, 5) about (5, 0, 5) in the plane z = 5.
    let first = arc(
        &mut e,
        [5.0, 0.0, 5.0],
        At([15.0, 0.0, 5.0]),
        At([5.0, 10.0, 5.0]),
        [0.0, 0.0, 1.0],
    );
    let joint = first.start;
    // From j about (15, 0, -5) in the plane y = 0: its radius at j along Z.
    let second = arc(
        &mut e,
        [15.0, 0.0, -5.0],
        Existing(joint),
        At([25.0, 0.0, -5.0]),
        [0.0, 1.0, 0.0],
    );
    let before = solve(&e.def.clone(), e.params()).status.dof;
    let kind = SpatialPatternKind::Mirror {
        plane: SpatialPatternRef::Frame(SpatialAxis::X),
    };
    e.add_pattern(&kind, &[Ref::Curve(first.arc), Ref::Curve(second.arc)])
        .unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    let joint_copy = def.patterns[0]
        .copy_of([1, 0, 0], Ref::Point(joint))
        .unwrap()
        .uid();
    for original in [first.arc, second.arc] {
        let copied = def.patterns[0]
            .copy_of([1, 0, 0], Ref::Curve(original))
            .unwrap()
            .uid();
        let SpatialCurveKind::Arc { end, .. } = def.curve(copied).unwrap().kind else {
            panic!("an arc's copy is an arc")
        };
        assert_eq!(end, joint_copy, "a mirrored arc runs the other way");
    }
    let solved = settle(&mut def, &params);
    assert!(
        solved.status.redundant.is_empty(),
        "redundant: {:?}",
        solved.status.redundant
    );
    assert_eq!(solved.status.dof, before, "the copies add no freedom");
    let map = SpatialMap::mirror([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
    assert_images(&def, &solved, [1, 0, 0], &map);
}

fn line(def: &SpatialSketchDef, id: EntityUid) -> [EntityUid; 2] {
    def.line(id)
        .unwrap_or_else(|| panic!("c{} is no line", id.0))
}

/// Two lines in a rectangular pattern of three: the copies of the first
/// instance all deleted, the first line's copy of the second deleted.
/// Edited to four instances 12 mm apart, the pattern makes the new
/// instance whole and neither deleted copy again; read back from its file
/// form it keeps them deleted.
#[test]
fn a_deleted_copy_stays_deleted_when_the_pattern_is_edited() {
    let mut params = Parameters::default();
    let mut e = edit(SpatialSketchDef::default(), &mut params);
    let a = e
        .add_line(At([0.0, 0.0, 0.0]), At([4.0, 3.0, 2.0]), false)
        .unwrap();
    let b = e
        .add_line(At([0.0, 6.0, 1.0]), At([3.0, 8.0, 5.0]), false)
        .unwrap();
    let kind = SpatialPatternKind::Rectangular {
        directions: vec![SpatialPatternDirection {
            along: SpatialPatternRef::Frame(SpatialAxis::X),
            count: 3,
            distance: ValueInput::Number(10.0),
            extent: false,
            symmetric: false,
        }],
    };
    let id = e
        .add_pattern(&kind, &[Ref::Curve(a), Ref::Curve(b)])
        .unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    settle(&mut def, &params);
    let copy = |def: &SpatialSketchDef, index: [u32; 3], original: EntityUid| {
        def.patterns[0]
            .copy_of(index, Ref::Curve(original))
            .map(|r| r.uid())
    };
    let (a1, b1, a2) = (
        copy(&def, [1, 0, 0], a).unwrap(),
        copy(&def, [1, 0, 0], b).unwrap(),
        copy(&def, [2, 0, 0], a).unwrap(),
    );
    let b2 = copy(&def, [2, 0, 0], b).unwrap();
    let mut e = edit(def, &mut params);
    for gone in [a1, b1, a2] {
        e.delete_curve(gone).unwrap();
    }
    let (mut def, _, _) = e.finish().unwrap();
    // The first instance is kept with its deleted copies alone.
    let first = def.patterns[0]
        .copies
        .iter()
        .find(|c| c.index == [1, 0, 0])
        .expect("the instance whose copies were all deleted is kept")
        .clone();
    assert!(first.entities.is_empty(), "{first:?}");
    assert!(first.deleted.contains(&Ref::Curve(a)));
    assert!(first.deleted.contains(&Ref::Curve(b)));
    def.patterns[0].check(&def).unwrap();
    settle(&mut def, &params);
    // Four instances, 12 mm apart.
    let mut e = edit(def, &mut params);
    let change = SpatialPatternKind::Rectangular {
        directions: vec![SpatialPatternDirection {
            along: SpatialPatternRef::Frame(SpatialAxis::X),
            count: 4,
            distance: Some(ValueInput::Number(12.0)),
            extent: false,
            symmetric: false,
        }],
    };
    e.edit_pattern(id, &change).unwrap();
    let (mut def, _, _) = e.finish().unwrap();
    // Read back from its file form, the deleted copies with it.
    let written: SpatialSketchDef<String> = def
        .map_params(&mut |_: &str, id: &crate::parameters::ParamId| Ok::<_, ()>(params.name(*id)))
        .unwrap();
    let json = serde_json::to_value(&written).unwrap();
    let read: SpatialSketchDef<String> = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(read, written, "{json}");
    assert!(
        read.patterns[0]
            .copies
            .iter()
            .any(|c| c.index == [1, 0, 0] && c.entities.is_empty() && !c.deleted.is_empty()),
        "{json}"
    );
    def.patterns[0].check(&def).unwrap();
    assert!(copy(&def, [1, 0, 0], a).is_none(), "not made again");
    assert!(copy(&def, [1, 0, 0], b).is_none(), "not made again");
    assert!(copy(&def, [2, 0, 0], a).is_none(), "not made again");
    assert_eq!(copy(&def, [2, 0, 0], b), Some(b2), "kept with its id");
    let (a3, b3) = (
        copy(&def, [3, 0, 0], a).expect("the new instance is whole"),
        copy(&def, [3, 0, 0], b).expect("the new instance is whole"),
    );
    assert!(def.curve(a1).is_none() && def.curve(b1).is_none() && def.curve(a2).is_none());
    let solved = settle(&mut def, &params);
    for (original, copied) in [(a, a3), (b, b3), (b, b2)] {
        let steps = if copied == b2 { 2.0 } else { 3.0 };
        for (p, q) in line(&def, original).into_iter().zip(line(&def, copied)) {
            let want = SpatialMap::translation([12.0 * steps, 0.0, 0.0]).apply(solved.points[&p]);
            assert!(
                near(solved.points[&q], want),
                "{:?} {want:?}",
                solved.points[&q]
            );
        }
    }
}
