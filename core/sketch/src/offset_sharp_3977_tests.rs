// SPDX-License-Identifier: MIT
//! Derived offsets with sharp outer corners (mitcad#3977): where a chain of
//! a line and a spline turns away from the offset, the line's offset runs
//! on along itself and the spline's straight along its end tangent until
//! they cross, as an imported offset of such a chain has it; the result
//! spline takes the straight run as a piece of its own. A derived offset
//! without `sharp` keeps its round corner arc.

use std::f64::consts::SQRT_2;

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, Nurbs, P2, dist};
use crate::ids::FeatureUid;
use crate::offset::{Join, compute_derived};
use crate::parameters::Parameters;
use crate::values::ValueInput;

/// The spline's control points: it leaves (7.5, 20) at 45 degrees up and
/// to the right and bends gently on up (its radius of curvature on the
/// offset's side stays above 20, well clear of the distance 3, also after
/// the last test moves its start).
const SPLINE: [P2; 4] = [[7.5, 20.0], [12.5, 25.0], [17.5, 35.0], [17.5, 45.0]];

/// A line up x = 7.5 from y 5 to 20 and the spline on from its end.
fn chain() -> Vec<(Curve2, bool)> {
    vec![
        (
            Curve2::Line {
                a: [7.5, 5.0],
                b: [7.5, 20.0],
            },
            true,
        ),
        (
            Curve2::Nurbs(Nurbs {
                degree: 3,
                control: SPLINE.to_vec(),
                weights: Vec::new(),
                knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            }),
            true,
        ),
    ]
}

/// Where the line's offset 3 to the left (x = 4.5) meets the straight run
/// back from the start of the spline's offset, (7.5, 20) + 3 (-1, 1) / √2,
/// along (1, 1).
fn corner() -> P2 {
    [4.5, 17.0 + 3.0 * SQRT_2]
}

fn name(i: usize) -> String {
    format!("c{i}")
}

#[test]
fn a_derived_offset_without_sharp_keeps_its_round_corner() {
    let computed = compute_derived(&chain(), -3.0, false, None, false, &name).unwrap();
    assert_eq!(computed.joins, vec![Join::Round]);
    assert_eq!(computed.corners.len(), 1);
}

#[test]
fn a_sharp_derived_offset_follows_its_source() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let a = edit.add_point([7.5, 5.0]);
    let control: Vec<EntityUid> = SPLINE.iter().map(|p| edit.add_point(*p)).collect();
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: control[0],
        centerline: false,
    });
    let spline = edit.add_curve(EntityKind::Spline {
        degree: 3,
        control: control.clone(),
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    });
    let (id, results) = edit
        .derived_offset(
            &[(line, true), (spline, true)],
            false,
            &ValueInput::Number(3.0),
            -3.0,
            true,
        )
        .unwrap();
    let offset = edit.def.offsets.iter().find(|o| o.id == id).unwrap();
    assert!(offset.derived && offset.sharp && offset.left);
    assert!(offset.corners.is_empty());
    // The line's offset and the spline's share the corner point.
    let Some(EntityKind::Line { end: shared, .. }) =
        edit.def.entity(results[0]).map(|e| e.kind.clone())
    else {
        panic!("the line's offset is a line");
    };
    let Some(EntityKind::Spline { control: made, .. }) =
        edit.def.entity(results[1]).map(|e| e.kind.clone())
    else {
        panic!("the spline's offset is a spline");
    };
    assert_eq!(made[0], shared);
    let solved = edit.solved().unwrap();
    assert!(dist(solved.points[&shared], corner()) < 1e-9);
    // The source's corner and the spline's start move up 2 together (its
    // tangent stays): the sharp corner follows, 2 higher.
    for p in [control[0], control[1]] {
        if let Some(EntityKind::Point { at }) = edit.def.entity_mut(p).map(|e| &mut e.kind) {
            at[1] += 2.0;
        }
    }
    let solved = edit.solved().unwrap();
    let want = [4.5, 19.0 + 3.0 * SQRT_2];
    assert!(
        dist(solved.points[&shared], want) < 1e-9,
        "{:?}",
        solved.points[&shared]
    );
    edit.finish().unwrap();
}
