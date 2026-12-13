// SPDX-License-Identifier: MIT
//! Insert DXF joins two loose curve ends a hundredth of a micrometre apart
//! (mitcad#4514, GitHub mitcad/Mitcad#1562): a flat blank's outline whose
//! corner the program that wrote it left open by 1.04e-5 mm (two lines at
//! its origin, one starting at x = -1.037e-5, the other at x = 0) makes a
//! profile. An open contour stays open: ends farther apart, an end beside
//! a joint of other curves, and the two ends of one short curve.

use mitcad_dxf::{Drawing, Geometry, Point2, Units};

use super::dxf::{LOOSE_ENDS, insert_drawing};
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};

fn line(drawing: &mut Drawing, a: [f64; 2], b: [f64; 2]) {
    drawing.push(
        "0",
        Geometry::Line {
            start: Point2::new(a[0], a[1]),
            end: Point2::new(b[0], b[1]),
        },
    );
}

/// The drawing inserted into a new sketch: its point entities and the
/// areas of its regions.
fn inserted(drawing: &Drawing) -> (usize, Vec<f64>) {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let result = insert_drawing(&mut edit, drawing, [0.0, 0.0]).unwrap();
    let points = edit
        .def
        .entities
        .iter()
        .filter(|e| e.kind.is_point())
        .count();
    assert_eq!(result.points, points);
    let solved = edit.solved().unwrap();
    let mut def = SketchDef::<ParamId>::default();
    def.entities = edit.def.entities.clone();
    let areas = def
        .regions_of(&solved, &[])
        .iter()
        .map(|r| r.area)
        .collect();
    (points, areas)
}

/// A 10 x 10 square whose last side ends `miss` to the left of its first
/// corner.
fn square(miss: f64) -> Drawing {
    let mut drawing = Drawing::new(Units::Millimeters);
    line(&mut drawing, [0.0, 0.0], [10.0, 0.0]);
    line(&mut drawing, [10.0, 0.0], [10.0, 10.0]);
    line(&mut drawing, [10.0, 10.0], [0.0, 10.0]);
    line(&mut drawing, [0.0, 10.0], [-miss, 0.0]);
    drawing
}

#[test]
fn a_corner_left_open_by_a_hundredth_of_a_micrometre_is_one_point() {
    // The reported blank's miss.
    let (points, areas) = inserted(&square(1.0375e-5));
    assert_eq!(points, 4, "the two loose ends are one point");
    assert_eq!(areas.len(), 1, "{areas:?}");
    assert!((areas[0] - 100.0).abs() < 1e-3, "{areas:?}");
    // Just within the reach.
    let (points, areas) = inserted(&square(0.9 * LOOSE_ENDS));
    assert_eq!((points, areas.len()), (4, 1));
}

#[test]
fn an_open_contour_stays_open() {
    // A gap of a hundredth of a millimetre is drawn, not a miss.
    let (points, areas) = inserted(&square(0.01));
    assert_eq!(points, 5);
    assert!(areas.is_empty(), "{areas:?}");
    // Just past the reach.
    let (points, areas) = inserted(&square(1.1 * LOOSE_ENDS));
    assert_eq!(points, 5);
    assert!(areas.is_empty(), "{areas:?}");
}

#[test]
fn an_end_beside_a_joint_of_other_curves_stays_apart() {
    // Two lines joined at the origin, a third ending 2e-5 mm beside the
    // joint: its end's nearest place is the joint, which is no loose end.
    let mut drawing = Drawing::new(Units::Millimeters);
    line(&mut drawing, [0.0, 0.0], [10.0, 0.0]);
    line(&mut drawing, [0.0, 0.0], [0.0, 10.0]);
    line(&mut drawing, [-2e-5, -2e-5], [-5.0, -5.0]);
    let (points, _) = inserted(&drawing);
    assert_eq!(points, 5);
}

#[test]
fn the_ends_of_one_short_line_stay_apart() {
    // A line of 5e-5 mm, both its ends loose and each the other's nearest:
    // joining them would leave no line.
    let mut drawing = Drawing::new(Units::Millimeters);
    line(&mut drawing, [0.0, 0.0], [5e-5, 0.0]);
    let (points, _) = inserted(&drawing);
    assert_eq!(points, 2);
}
