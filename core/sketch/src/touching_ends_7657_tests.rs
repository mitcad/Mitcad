// SPDX-License-Identifier: MIT
//! The ends that touch a curve without being attached to it (mitcad#7657):
//! on a face, where the outline projected when the sketch was made is met
//! but shows no ends of its own, and in inserted DXF and SVG drawings, whose
//! joined ends are shared points. What holds an end is tested through the
//! `sketch` query (`core/model-tests/api/src/open_ends_5753_tests.rs`).

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_dxf::{Drawing, Geometry, Point2, Units};

use super::def::SketchDef;
use super::dxf::insert_drawing;
use super::edit::SketchEdit;
use super::geometry::{Curve2, P2};
use super::ids::{EntityUid, FeatureUid};
use super::parameters::Parameters;
use super::regions::{RegionCurve, own_area_regions};
use super::svg::{SvgOptions, insert, read};
use super::touching_ends::{TouchingEnd, touching_ends};
use super::{Constraint, ConstraintKind, ConstraintUid, Entity, EntityKind, Ref};

/// A line `id` with end points of its own (`id + 100`, `id + 200`), as its
/// entities and as the regions take it.
fn line(id: u32, a: P2, b: P2) -> (Vec<Entity>, RegionCurve) {
    let (start, end) = (EntityUid(id + 100), EntityUid(id + 200));
    let entities = vec![
        Entity::point(start, a),
        Entity::point(end, b),
        Entity::new(
            EntityUid(id),
            EntityKind::Line {
                start,
                end,
                centerline: false,
            },
        ),
    ];
    (
        entities,
        RegionCurve::new(EntityUid(id), Curve2::Line { a, b }),
    )
}

/// Each as its curve, its end point and the curve it touches.
fn named(found: &[TouchingEnd]) -> Vec<(u32, u32, String)> {
    found
        .iter()
        .map(|e| (e.curve.0, e.end.0, e.touches.to_string()))
        .collect()
}

#[test]
fn an_automatic_boundary_is_touched_but_shows_no_ends_of_its_own() {
    // The outline's corners are separate points at one place.
    let (own_entities, own) = line(1, [-20.0, 0.0], [20.0, 0.0]);
    let sides = [
        line(2, [-20.0, -10.0], [20.0, -10.0]),
        line(3, [20.0, -10.0], [20.0, 10.0]),
        line(4, [20.0, 10.0], [-20.0, 10.0]),
        line(5, [-20.0, 10.0], [-20.0, -10.0]),
    ];
    let mut entities = own_entities;
    let mut automatic = Vec::new();
    for (side, curve) in sides {
        entities.extend(side);
        automatic.push(curve);
    }
    let layout = own_area_regions(&[own], &automatic).layout;
    let found = |constraints: &[Constraint]| {
        named(&touching_ends(
            &entities,
            constraints,
            &Default::default(),
            &layout,
        ))
    };
    assert_eq!(
        found(&[]),
        [(1, 101, "c5".to_owned()), (1, 201, "c3".to_owned())]
    );
    // Held on the side it touches.
    let held = Constraint::new(
        ConstraintUid(1),
        ConstraintKind::Coincident {
            point: Ref::Point(EntityUid(101)),
            entity: Ref::Curve(EntityUid(5)),
        },
    );
    assert_eq!(found(&[held]), [(1, 201, "c3".to_owned())]);
}

/// The touching ends of a sketch with what `add` inserts into it.
fn inserted(add: impl FnOnce(&mut SketchEdit<'_>)) -> Vec<TouchingEnd> {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    add(&mut edit);
    let solved = edit.solved().unwrap();
    let (regions, layout) = edit.def.regions_and_layout_of(&solved, &[]);
    assert!(!regions.is_empty(), "the plate bounds a region");
    touching_ends(
        &edit.def.entities,
        &edit.def.constraints,
        &Default::default(),
        &layout,
    )
}

/// A plate of 60 x 40 mm with rounded corners and two holes, and with
/// `divider` a line from the middle of one long side to the other's.
fn dxf_plate(divider: bool) -> Drawing {
    let mut drawing = Drawing::new(Units::Millimeters);
    let mut line = |a: [f64; 2], b: [f64; 2]| {
        drawing.push(
            "0",
            Geometry::Line {
                start: Point2::new(a[0], a[1]),
                end: Point2::new(b[0], b[1]),
            },
        );
    };
    line([5.0, 0.0], [55.0, 0.0]);
    line([60.0, 5.0], [60.0, 35.0]);
    line([55.0, 40.0], [5.0, 40.0]);
    line([0.0, 35.0], [0.0, 5.0]);
    if divider {
        line([30.0, 0.0], [30.0, 40.0]);
    }
    for (center, start) in [
        ([55.0, 5.0], -FRAC_PI_2),
        ([55.0, 35.0], 0.0),
        ([5.0, 35.0], FRAC_PI_2),
        ([5.0, 5.0], PI),
    ] {
        drawing.push(
            "0",
            Geometry::Arc {
                center: Point2::new(center[0], center[1]),
                radius: 5.0,
                start_angle: start,
                end_angle: start + FRAC_PI_2,
            },
        );
    }
    for x in [15.0, 45.0] {
        drawing.push(
            "0",
            Geometry::Circle {
                center: Point2::new(x, 20.0),
                radius: 4.0,
            },
        );
    }
    drawing
}

/// The same plate as an SVG drawing.
fn svg_plate(divider: bool) -> String {
    let divider = if divider {
        r#"<path d="M30 0 V40" fill="none" stroke="black"/>"#
    } else {
        ""
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 40" width="60mm" height="40mm"><rect width="60" height="40" rx="5"/><circle cx="15" cy="20" r="4"/><circle cx="45" cy="20" r="4"/>{divider}</svg>"#
    )
}

/// An outline's joins come in as shared points: no circle on any of them.
/// Only a line that ends on the middle of another's touches it.
#[test]
fn inserted_outlines_are_attached_and_a_line_ending_on_a_side_is_not() {
    for (divider, touching) in [(false, 0), (true, 2)] {
        let dxf = inserted(|edit| {
            insert_drawing(edit, &dxf_plate(divider), [0.0, 0.0]).unwrap();
        });
        assert_eq!(dxf.len(), touching, "DXF: {dxf:?}");
        let svg = inserted(|edit| {
            let drawing = read(&svg_plate(divider), &SvgOptions::default()).unwrap();
            insert(edit, &drawing, false).unwrap();
        });
        assert_eq!(svg.len(), touching, "SVG: {svg:?}");
    }
}
