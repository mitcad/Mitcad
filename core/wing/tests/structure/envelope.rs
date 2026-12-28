// SPDX-License-Identifier: MIT
//! The ribs' outlines (`docs/wings.md`, "The envelope").

use mitcad_sketch::airfoil::TrailingEdge;
use mitcad_wing::envelope::{RibOutline, conforming, flat_outline};
use mitcad_wing::{Orientation, RibMode, RibShape, Wing};

use crate::support::{
    area, away, dots, exact, names, near, outline, prism, reach, seat_at, shape, tapered, wing,
};

/// Curves are drawn within 0.000 002 of the chord.
const DRAWN: f64 = 0.0007;

fn rib(wing: &Wing, z: f64, shape: &RibShape) -> RibOutline {
    flat_outline(wing, &seat_at(wing, z, shape), shape).unwrap()
}

fn skin(allowance: f64) -> RibShape {
    RibShape {
        upper_allowance: allowance,
        lower_allowance: allowance,
        ..shape()
    }
}

#[test]
fn without_a_skin_it_is_the_section() {
    let rib = rib(&prism(), 250.0, &shape());
    assert_eq!(names(&rib.segments), ["lower", "trailing_edge", "upper"]);
    let points = outline(&rib.segments);
    let mut section = exact(300.0);
    section.push(section[0]);
    for p in points.iter().step_by(7) {
        near(away(&section, *p), 0.0, DRAWN);
    }
    // The integral of the polynomial, on a chord of 300 mm.
    let whole = 2.0
        * 0.6
        * (0.2969 / 1.5 - 0.126 / 2.0 - 0.3516 / 3.0 + 0.2843 / 4.0 - 0.1015 / 5.0)
        * 90_000.0;
    near(area(&points), whole, 0.5);
    near(rib.edge_excess, 0.0, 1e-6);
    assert!(!rib.past_end);
}

#[test]
fn the_skin_is_as_thick_everywhere() {
    let rib = rib(&prism(), 250.0, &skin(1.5));
    assert_eq!(names(&rib.segments), ["lower", "upper"]);
    let points = outline(&rib.segments);
    let section = exact(300.0);
    for p in points.iter().step_by(7) {
        near(away(&section, *p), 1.5, DRAWN);
    }
}

/// Front and rear from a separate calculation with the polynomials and
/// their normals (bisection on the crossing of the two offset curves). The
/// rear is where they cross at a small angle: what the curves are off is
/// there up to seven times as much along the chord.
#[test]
fn the_offset_curves_end_where_they_cross() {
    let small = wing(
        "0012",
        TrailingEdge::Standard,
        100.0,
        &[[100.0, 0.0, 0.0, 100.0]],
    );
    let [front, rear] = reach(&outline(&rib(&small, 50.0, &skin(1.5)).segments), 0);
    near(front, 1.5 - 25.0, DRAWN);
    near(rear, 89.4865 - 25.0, 0.005);
    // Tapered: the skin is square to the surface, not to the rib's edge.
    let [front, rear] = reach(&outline(&rib(&tapered(), 200.0, &skin(1.5)).segments), 0);
    near(front, 1.5042 - 60.0, 0.001);
    near(rear, 231.1676 - 60.0, 0.005);
    let swept = wing(
        "0012",
        TrailingEdge::Sharp,
        300.0,
        &[[500.0, 0.2f64.to_degrees(), 0.0, 200.0]],
    );
    let nose = 200.0 * 0.2f64.tan() - 65.0;
    let points = outline(&rib(&swept, 200.0, &skin(1.5)).segments);
    let [front, rear] = reach(&points, 0);
    near(front - nose, 1.5472, 0.001);
    near(rear - nose, 249.3041, 0.005);
}

#[test]
fn the_two_sides_are_independent() {
    let shape = RibShape {
        upper_allowance: 1.0,
        lower_allowance: 3.0,
        ..shape()
    };
    let rib = rib(&prism(), 250.0, &shape);
    let section = exact(300.0);
    let (upper, lower) = section.split_at(section.len() / 2);
    for segment in &rib.segments {
        let (side, skin) = match segment.name.as_str() {
            "lower" => (lower, 3.0),
            "upper" => (upper, 1.0),
            _ => continue,
        };
        let points = dots(&segment.geometry, 40);
        for p in points.iter().filter(|p| p[0] > -60.0 && p[0] < 180.0) {
            near(away(side, *p), skin, DRAWN);
        }
    }
}

#[test]
fn setbacks_and_parts_of_the_chord() {
    let set_back = RibShape {
        leading_edge_setback: 10.0,
        trailing_edge_setback: 20.0,
        ..shape()
    };
    let cut = rib(&prism(), 250.0, &set_back);
    assert_eq!(names(&cut.segments), ["lower", "rear", "upper", "front"]);
    let [front, rear] = reach(&outline(&cut.segments), 0);
    near(front, -65.0, DRAWN);
    near(rear, 205.0, DRAWN);
    let half = RibShape {
        chord_end_ratio: 0.3,
        ..shape()
    };
    let [front, rear] = reach(&outline(&rib(&prism(), 250.0, &half).segments), 0);
    near(front, -75.0, DRAWN);
    near(rear, 15.0, DRAWN);
}

#[test]
fn nothing_left_is_said() {
    let wing = prism();
    // The section is 36 mm thick.
    for shape in [
        skin(18.5),
        RibShape {
            leading_edge_setback: 200.0,
            trailing_edge_setback: 150.0,
            ..shape()
        },
    ] {
        let seat = seat_at(&wing, 250.0, &shape);
        assert!(flat_outline(&wing, &seat, &shape).is_err());
        assert!(conforming(&wing, &seat, &shape).is_err());
    }
    let negative = skin(-1.0);
    let seat = seat_at(&wing, 250.0, &negative);
    assert!(flat_outline(&wing, &seat, &negative).is_err());
}

/// The trailing edge goes forward 0.225 mm for each along the span: 0.3375
/// mm on half the thickness, `0.3375 cos(atan 0.225)` square to it.
#[test]
fn a_flat_rib_stands_out_on_a_taper() {
    let wing = tapered();
    near(rib(&wing, 200.0, &shape()).edge_excess, 0.32927, 1e-4);
    // Sharp it is as far from the edge; cut off behind, only the nose is
    // out, by `0.1125 cos(atan 0.075)`.
    let sharp = wing_with(TrailingEdge::Sharp);
    near(rib(&sharp, 200.0, &shape()).edge_excess, 0.32927, 1e-3);
    let set_back = RibShape {
        trailing_edge_setback: 100.0,
        ..shape()
    };
    near(rib(&wing, 200.0, &set_back).edge_excess, 0.11218, 1e-4);
}

fn wing_with(edge: TrailingEdge<f64>) -> Wing {
    wing("0012", edge, 300.0, &[[500.0, 0.0, 0.0, 150.0]])
}

#[test]
fn a_leaning_rib_goes_past_the_end() {
    let lean = RibShape {
        orientation: Orientation::Angle(0.4),
        ..shape()
    };
    let wing = prism();
    assert!(!rib(&wing, 250.0, &lean).past_end);
    assert!(rib(&wing, 480.0, &lean).past_end);
    // As long as its shadow on the root's plane.
    let [front, rear] = reach(&outline(&rib(&wing, 250.0, &lean).segments), 0);
    near(rear - front, 300.0 / 0.4f64.cos(), 0.002);
}

#[test]
fn a_conforming_rib_has_the_sections_of_its_faces() {
    let shape = RibShape {
        mode: RibMode::Conforming,
        ..shape()
    };
    let wing = tapered();
    let solid = conforming(&wing, &seat_at(&wing, 200.0, &shape), &shape).unwrap();
    assert!(solid.between.is_none());
    assert!(solid.deviation <= DRAWN);
    for (face, z) in solid.faces.iter().zip([198.5, 201.5]) {
        near(face.plane.origin[2], z, 1e-9);
        let mut section = exact(300.0 - 0.3 * z);
        section.push(section[0]);
        for p in outline(&face.outline).iter().step_by(7) {
            near(away(&section, *p), 0.0, DRAWN);
        }
    }
    // Every surface goes from one face to the other.
    for surface in &solid.surfaces {
        for row in surface.poles.chunks(surface.nv) {
            let (a, b) = (row[0][2], row[surface.nv - 1][2]);
            near(a.min(b), 198.5, 1e-9);
            near(a.max(b), 201.5, 1e-9);
        }
    }
}
