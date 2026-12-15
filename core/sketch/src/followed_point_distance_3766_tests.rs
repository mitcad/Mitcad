// SPDX-License-Identifier: MIT
//! A point held on a projected line 0.5 mm from its start keeps its side of
//! that start when the line moves 2.4 mm along itself (mitcad#3766, a
//! reported chain link whose pin moved with the link's length). The sketch
//! spans 18 mm (its origin among its points), so the move was solved in two
//! steps of 1.2 mm; an aligned distance has no side, and the point came out
//! 0.5 mm before the line's start, off the line, which left the triangle it
//! closed no profile. The steps now move less than half that distance.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::dist;
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::project::solve_followed;
use crate::values::ValueInput;

#[test]
fn a_point_dimensioned_from_a_projected_lines_end_keeps_its_side_when_the_line_moves_far() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch2");
    let origin = edit.add_point([0.0, 0.0]);
    let (start, end) = (
        edit.add_point([10.575, -9.0]),
        edit.add_point([13.425, -9.0]),
    );
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    let point = edit.add_point([11.075, -9.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(point),
        entity: Ref::Curve(line),
    });
    edit.add_dimension(
        DimensionKind::Distance {
            a: crate::Ref::Point(point),
            b: crate::Ref::Point(start),
        },
        Some(&ValueInput::Number(0.5)),
        false,
        None,
    )
    .unwrap();
    let mut stored = edit.def.clone();
    // The origin and the projected line are fixed, as a projection's are.
    for e in &mut stored.entities {
        if [origin, start, end, line].contains(&e.id) {
            e.fixed = true;
        }
    }
    // The projection followed its source 2.4 mm along x.
    let mut followed = stored.clone();
    for e in &mut followed.entities {
        if (e.id == start || e.id == end)
            && let EntityKind::Point { at } = &mut e.kind
        {
            at[0] += 2.4;
        }
    }
    let solved = solve_followed(
        &stored,
        &followed,
        &mut |id| params.value(id).ok_or_else(String::new),
        &|id| params.name(id),
    )
    .unwrap_or_else(|e| panic!("{}", e.message));
    let at = solved.points[&point];
    assert!(dist(at, [13.475, -9.0]) < 1e-6, "{at:?}");
}
