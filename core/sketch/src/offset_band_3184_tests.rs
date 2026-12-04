// SPDX-License-Identifier: MIT
//! An offset outward around a whole loop of the automatic face outline
//! (mitcad#3184): the loop's curves bound profiles
//! ([`crate::Projection::boundaries`]), so that the band between the loop
//! and its offset is a profile of its own while the loop stays linked to
//! the face. An offset inward, of part of the loop, or of a loop with a
//! curve the user drew leaves the outline as it was.

use crate::boundary::outward_loop;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::Curve2;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::solve::Solved;
use crate::values::ValueInput;
use crate::{EntityKind, Projection, ProjectionSource, Ref};

/// The corners of the 60 x 40 face, counter-clockwise.
const CORNERS: [[f64; 2]; 4] = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];

/// A sketch with the face's outline drawn as four lines, the first
/// `projected` of them listed by the automatic outline projection (the
/// rest as if the user drew them).
fn outline(params: &mut Parameters, projected: usize) -> (SketchEdit<'_>, Vec<EntityUid>) {
    let mut edit = SketchEdit::new(SketchDef::default(), params, FeatureUid(3), "Sketch3");
    let points: Vec<EntityUid> = CORNERS.iter().map(|c| edit.add_point(*c)).collect();
    let lines: Vec<EntityUid> = (0..4)
        .map(|i| {
            edit.add_curve(EntityKind::Line {
                start: points[i],
                end: points[(i + 1) % 4],
                centerline: false,
            })
        })
        .collect();
    edit.def.projections.push(Projection {
        source: "F2:end".parse::<ProjectionSource>().unwrap(),
        body: None,
        entities: lines[..projected]
            .iter()
            .map(|id| Ref::Curve(*id))
            .collect(),
        link: None,
        by_geometry: true,
        section: false,
        chain: Vec::new(),
        after: None,
        outline: true,
        automatic: true,
        boundaries: Vec::new(),
        part: None,
    });
    (edit, lines)
}

/// Whether every curve in `made` lies outside the face.
fn runs_outside(edit: &SketchEdit, made: &[EntityUid]) -> bool {
    let solved = edit.solved().unwrap();
    let outside = |p: [f64; 2]| p[0] < -1.0 || p[0] > 61.0 || p[1] < -1.0 || p[1] > 41.0;
    made.iter().all(|id| match solved.curves.get(id) {
        Some(Curve2::Line { a, b }) => outside(*a) && outside(*b),
        other => panic!("{id:?}: {other:?}"),
    })
}

fn sorted(mut ids: Vec<EntityUid>) -> Vec<EntityUid> {
    ids.sort_unstable();
    ids
}

#[test]
fn an_offset_outward_around_the_whole_outline_makes_it_bound_profiles() {
    let mut outward = 0;
    for d in [3.0, -3.0] {
        let mut params = Parameters::default();
        let (mut edit, lines) = outline(&mut params, 4);
        let (_, made) = edit.offset(&lines, &ValueInput::Number(d)).unwrap();
        assert_eq!(made.len(), 4);
        let projection = &edit.def.projections[0];
        // The outline stays the linked automatic projection.
        assert!(projection.automatic);
        assert_eq!(projection.entities.len(), 4);
        if runs_outside(&edit, &made) {
            outward += 1;
            assert_eq!(
                sorted(projection.boundaries.clone()),
                sorted(lines.clone()),
                "{d}"
            );
        } else {
            assert!(projection.boundaries.is_empty(), "{d}: inward");
        }
    }
    assert_eq!(outward, 1, "one of the two sides is outward");
}

#[test]
fn an_offset_of_part_of_the_outline_leaves_it_automatic() {
    for d in [3.0, -3.0] {
        let mut params = Parameters::default();
        let (mut edit, lines) = outline(&mut params, 4);
        edit.offset(&lines[..3], &ValueInput::Number(d)).unwrap();
        assert!(edit.def.projections[0].boundaries.is_empty(), "{d}");
    }
}

#[test]
fn a_loop_with_a_drawn_curve_leaves_the_outline_automatic() {
    for d in [3.0, -3.0] {
        let mut params = Parameters::default();
        let (mut edit, lines) = outline(&mut params, 3);
        edit.offset(&lines, &ValueInput::Number(d)).unwrap();
        assert!(edit.def.projections[0].boundaries.is_empty(), "{d}");
    }
}

#[test]
fn the_outward_side_follows_the_loops_direction() {
    let ids: Vec<EntityUid> = (1..=4).map(EntityUid).collect();
    let mut solved = Solved::default();
    for (i, id) in ids.iter().enumerate() {
        solved.curves.insert(
            *id,
            Curve2::Line {
                a: CORNERS[i],
                b: CORNERS[(i + 1) % 4],
            },
        );
    }
    // Counter-clockwise: the right of the direction is outside.
    let ccw: Vec<(EntityUid, bool)> = ids.iter().map(|id| (*id, true)).collect();
    assert_eq!(outward_loop(&ccw, true, &solved, 3.0), Some(ids.clone()));
    assert_eq!(outward_loop(&ccw, true, &solved, -3.0), None);
    // Clockwise (each line backwards, in reverse order): the left is.
    let cw: Vec<(EntityUid, bool)> = ids.iter().rev().map(|id| (*id, false)).collect();
    let back: Vec<EntityUid> = ids.iter().rev().copied().collect();
    assert_eq!(outward_loop(&cw, true, &solved, -3.0), Some(back));
    assert_eq!(outward_loop(&cw, true, &solved, 3.0), None);
    // An open chain bounds no band.
    assert_eq!(outward_loop(&ccw[..3], false, &solved, 3.0), None);
    // A circle runs counter-clockwise: out is a positive distance.
    let circle = EntityUid(9);
    solved.curves.insert(
        circle,
        Curve2::Circle {
            center: [30.0, 20.0],
            radius: 10.0,
            start: 0.0,
        },
    );
    assert_eq!(
        outward_loop(&[(circle, true)], true, &solved, 3.0),
        Some(vec![circle])
    );
    assert_eq!(outward_loop(&[(circle, true)], true, &solved, -3.0), None);
}
