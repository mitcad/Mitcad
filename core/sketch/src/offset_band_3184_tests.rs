// SPDX-License-Identifier: MIT
//! An offset outward around a whole loop of the automatic face outline
//! (mitcad#3184): the loop's curves bound profiles
//! ([`crate::Projection::boundaries`]), so that the band between the loop
//! and its offset is a profile of its own while the loop stays linked to
//! the face. An offset inward, of part of the loop, or of a loop with a
//! curve the user drew leaves the outline as it was.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::Curve2;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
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
