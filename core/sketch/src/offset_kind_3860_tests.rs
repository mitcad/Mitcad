// SPDX-License-Identifier: MIT
//! Offset's Constrain to Source and Geometry Type (mitcad#3860): an offset
//! made as construction geometry outward around the automatic face outline
//! leaves the outline's profile participation as it was (a normal one makes
//! the outline bound profiles, mitcad#3184), and an offset unlinked in the
//! same step leaves nothing of the offset in the sketch or in the edit's
//! report.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::values::ValueInput;
use crate::{ConstraintKind, EntityKind, Projection, ProjectionSource, Ref};

/// The corners of the 60 x 40 face, counter-clockwise.
const CORNERS: [[f64; 2]; 4] = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];

/// A sketch with the face's outline drawn as four lines, all listed by the
/// automatic outline projection.
fn outline(params: &mut Parameters) -> (SketchEdit<'_>, Vec<EntityUid>) {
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
        entities: lines.iter().map(|id| Ref::Curve(*id)).collect(),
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

/// A free 40 x 20 rectangle, counter-clockwise.
fn rectangle(edit: &mut SketchEdit) -> Vec<EntityUid> {
    let corners = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]];
    let points: Vec<EntityUid> = corners.iter().map(|c| edit.add_point(*c)).collect();
    (0..4)
        .map(|i| {
            edit.add_curve(EntityKind::Line {
                start: points[i],
                end: points[(i + 1) % 4],
                centerline: false,
            })
        })
        .collect()
}

fn construction(edit: &SketchEdit, id: EntityUid) -> bool {
    edit.def.entity(id).is_some_and(|e| e.construction)
}

#[test]
fn a_construction_offset_around_the_face_outline_leaves_its_profiles_as_they_were() {
    // One of the two sides is outward: a normal offset there makes the
    // outline bound profiles (mitcad#3184), a construction one does not.
    let mut outward = 0;
    for d in [3.0, -3.0] {
        let mut params = Parameters::default();
        let (mut normal, lines) = outline(&mut params);
        normal.offset(&lines, &ValueInput::Number(d)).unwrap();
        let banded = !normal.def.projections[0].boundaries.is_empty();
        outward += usize::from(banded);

        let mut params = Parameters::default();
        let (mut edit, lines) = outline(&mut params);
        let (_, made) = edit
            .offset_cornered_as(&lines, &ValueInput::Number(d), false, false, true)
            .unwrap();
        assert_eq!(made.len(), 4, "{d}");
        assert!(made.iter().all(|c| construction(&edit, *c)), "{d}");
        assert!(edit.def.projections[0].boundaries.is_empty(), "{d}");
        assert!(edit.def.projections[0].automatic, "{d}");
        // Its other side (Two Sides) is construction geometry too and
        // leaves the outline as it was as well.
        let mut params = Parameters::default();
        let (mut edit, lines) = outline(&mut params);
        let (_, made) = edit
            .offset_both_sides_as(&lines, &ValueInput::Number(d), None, true, false, true)
            .unwrap();
        assert!(made.iter().all(|c| construction(&edit, *c)), "{d}");
        for o in &edit.def.offsets {
            assert!(o.made().iter().all(|c| construction(&edit, *c)), "{d}");
        }
        assert!(edit.def.projections[0].boundaries.is_empty(), "{d}");
    }
    assert_eq!(outward, 1, "one of the two sides is outward");
}

#[test]
fn an_unlinked_offset_leaves_no_record_constraint_or_report_of_one() {
    for round in [false, true] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let lines = rectangle(&mut edit);
        let before_points: Vec<EntityUid> = edit
            .def
            .entities
            .iter()
            .filter(|e| e.is_point())
            .map(|e| e.id)
            .collect();
        edit.report = Default::default();
        let (ids, made) = edit
            .offset_both_sides_as(&lines, &ValueInput::Number(3.0), None, round, false, false)
            .unwrap();
        edit.unlink_new_offsets(&ids).unwrap();
        assert_eq!(made.len(), 8, "{round}");
        assert!(edit.def.offsets.is_empty(), "{round}");
        assert!(
            edit.def.constraints.is_empty(),
            "{round}: {:?}",
            edit.def.constraints
        );
        assert!(edit.def.dimensions.is_empty(), "{round}");
        assert!(
            !edit
                .def
                .constraints
                .iter()
                .any(|c| matches!(c.kind, ConstraintKind::Tangent { .. })),
            "{round}"
        );
        // No helper line: every curve is the rectangle's or a result.
        let curves: Vec<&crate::Entity> =
            edit.def.entities.iter().filter(|e| !e.is_point()).collect();
        let arcs = curves
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Arc { .. }))
            .count();
        assert_eq!(curves.len(), 4 + 8 + arcs, "{round}");
        assert_eq!(arcs, if round { 4 } else { 0 }, "{round}");
        // A round corner's arc has a centre of its own, not the source's
        // corner point.
        for e in &curves {
            if let EntityKind::Arc { center, .. } = e.kind {
                assert!(!before_points.contains(&center), "{round}");
            }
        }
        // The report says what is there: no offset, constraint or
        // dimension, nothing both made and removed.
        let report = &edit.report;
        assert!(report.constraints.is_empty(), "{round}: {report:?}");
        assert!(report.dimensions.is_empty(), "{round}: {report:?}");
        assert!(report.removed.is_empty(), "{round}: {report:?}");
        assert!(report.parameters.is_empty(), "{round}: {report:?}");
        assert!(
            report
                .entities
                .iter()
                .all(|r| edit.def.entity(r.uid()).is_some()),
            "{round}: {report:?}"
        );
        assert!(edit.solved().is_ok(), "{round}");
    }
}
