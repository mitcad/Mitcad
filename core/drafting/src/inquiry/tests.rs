// SPDX-License-Identifier: MIT
//! Tests of measure and inquiry (mitcad#4750): each measure of picked
//! points and of entities, shown in the drawing's units and formats, and
//! List's rows.

use std::f64::consts::FRAC_PI_2;

use super::*;
use crate::entity::{
    Arc, Boundary, Circle, Common, Ellipse, Hatch, HatchLoop, Line, Polyline, Spline,
};
use crate::handle::HandleSeed;
use crate::units::Units;

fn entity(kind: EntityKind) -> Entity {
    Entity::new(Handle(0x30), Common::on(Handle(0x10)), kind)
}

fn mm() -> DrawingUnits {
    DrawingUnits::default()
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn square(side: f64, at: P2) -> Vec<Vertex> {
    [[0.0, 0.0], [side, 0.0], [side, side], [0.0, side]]
        .iter()
        .map(|p| Vertex::at([at[0] + p[0], at[1] + p[1]]))
        .collect()
}

#[test]
fn a_distance_gives_its_length_direction_and_deltas_in_the_drawings_formats() {
    let r = distance_report([10.0, 10.0], [40.0, 50.0], &mm());
    assert_eq!(r.kind, "distance");
    assert_eq!(r.number("distance"), Some(50.0));
    assert_eq!(r.shown("distance"), Some("50.0000"));
    assert!(r.rows[0].main, "the distance is the main value");
    assert_eq!(r.number("delta_x"), Some(30.0));
    assert_eq!(r.number("delta_y"), Some(40.0));
    assert_eq!(r.shown("angle"), Some("53"));

    // An inch drawing in feet and inches, its angles from north
    // clockwise.
    let mut arch = DrawingUnits::of(Units::Inches);
    arch.length_format = LengthFormat::Architectural;
    arch.length_precision = 0;
    arch.angle_base = FRAC_PI_2;
    arch.angle_clockwise = true;
    let r = distance_report([0.0, 0.0], [150.0, 0.0], &arch);
    assert_eq!(r.shown("distance"), Some("12'-6\""));
    // Along x: a quarter turn clockwise from north.
    assert_eq!(r.shown("angle"), Some("90"));
}

#[test]
fn an_angle_is_measured_at_its_vertex_and_between_lines() {
    let a = angle_at([0.0, 0.0], [10.0, 0.0], [0.0, 5.0]).unwrap();
    assert!(close(a, FRAC_PI_2, 1e-12));
    // The smaller way round.
    let a = angle_at([0.0, 0.0], [10.0, 0.0], [10.0, -10.0]).unwrap();
    assert!(close(a, PI / 4.0, 1e-12));
    assert!(angle_at([0.0, 0.0], [0.0, 0.0], [1.0, 0.0]).is_err());

    let a = angle_between(([0.0, 0.0], [10.0, 0.0]), ([5.0, 5.0], [5.0, 20.0])).unwrap();
    assert!(close(a, FRAC_PI_2, 1e-12));
    let a = angle_between(([0.0, 0.0], [10.0, 10.0]), ([0.0, 0.0], [-10.0, 0.0])).unwrap();
    assert!(close(a, 3.0 * PI / 4.0, 1e-12));
    assert!(angle_between(([0.0, 0.0], [0.0, 0.0]), ([0.0, 0.0], [1.0, 0.0])).is_err());

    let r = angle_report(FRAC_PI_2, &mm());
    assert_eq!(r.shown("angle"), Some("90"));
    // A swept angle is not turned by the base angle.
    let mut turned = mm();
    turned.angle_base = 0.3;
    turned.angle_clockwise = true;
    assert_eq!(angle_report(FRAC_PI_2, &turned).shown("angle"), Some("90"));

    let line = entity(EntityKind::Line(Line {
        start: [0.0, 0.0],
        end: [3.0, 4.0],
    }));
    assert_eq!(line_of(&line).unwrap(), ([0.0, 0.0], [3.0, 4.0]));
    let circle = entity(EntityKind::Circle(Circle {
        center: [0.0, 0.0],
        radius: 1.0,
    }));
    assert!(line_of(&circle).is_err());
}

#[test]
fn a_radius_is_a_circles_an_arcs_or_a_polylines_arcs() {
    let circle = entity(EntityKind::Circle(Circle {
        center: [0.0, 0.0],
        radius: 12.5,
    }));
    assert_eq!(radius_of(&circle), Ok(12.5));
    let arc = entity(EntityKind::Arc(Arc {
        center: [0.0, 0.0],
        radius: 4.0,
        start_angle: 0.0,
        end_angle: 1.0,
    }));
    assert_eq!(radius_of(&arc), Ok(4.0));
    let r = radius_report(12.5, &mm());
    assert_eq!(r.number("diameter"), Some(25.0));
    assert_eq!(r.shown("radius"), Some("12.5000"));

    // A slot: two half circles of radius 5.
    let mut slot = square(10.0, [0.0, 0.0]);
    slot[1].bulge = 1.0;
    slot[3].bulge = 1.0;
    let polyline = entity(EntityKind::Polyline(Polyline {
        vertices: slot,
        closed: true,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    }));
    assert!(close(radius_of(&polyline).unwrap(), 5.0, 1e-9));
    let straight = entity(EntityKind::Polyline(Polyline {
        vertices: square(10.0, [0.0, 0.0]),
        closed: true,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    }));
    assert!(radius_of(&straight).unwrap_err().contains("no arc"));
    let line = entity(EntityKind::Line(Line {
        start: [0.0, 0.0],
        end: [1.0, 0.0],
    }));
    assert!(radius_of(&line).is_err());
}

#[test]
fn an_area_of_points_and_of_entities_with_its_perimeter() {
    let e = points_area(&[[0.0, 0.0], [30.0, 0.0], [30.0, 20.0], [0.0, 20.0]]).unwrap();
    assert_eq!(e.area, 600.0);
    assert_eq!(e.perimeter, 100.0);
    assert!(points_area(&[[0.0, 0.0], [1.0, 0.0]]).is_err());

    let circle = entity(EntityKind::Circle(Circle {
        center: [5.0, 5.0],
        radius: 10.0,
    }));
    let e = entity_area(&circle).unwrap();
    assert!(close(e.area, PI * 100.0, 1e-9));
    assert!(close(e.perimeter, TAU * 10.0, 1e-9));

    let ellipse = entity(EntityKind::Ellipse(Ellipse {
        center: [0.0, 0.0],
        major_axis: [20.0, 0.0],
        ratio: 0.5,
        start: 0.0,
        end: TAU,
    }));
    let e = entity_area(&ellipse).unwrap();
    assert!(close(e.area, PI * 200.0, 1e-9));
    // Ramanujan's perimeter of a 20 by 10 ellipse: 96.884.
    assert!(close(e.perimeter, 96.884, 0.01), "{}", e.perimeter);

    // A closed square of 10 with one side bulged out into a half circle.
    let mut bulged = square(10.0, [0.0, 0.0]);
    bulged[0].bulge = 1.0;
    let polyline = entity(EntityKind::Polyline(Polyline {
        vertices: bulged,
        closed: true,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    }));
    let e = entity_area(&polyline).unwrap();
    assert!(close(e.area, 100.0 + PI * 25.0 / 2.0, 1e-9), "{}", e.area);
    assert!(close(e.perimeter, 30.0 + PI * 5.0, 1e-9));
    assert!(!e.open);

    // An open polyline: closed by a straight line, its own length.
    let open = entity(EntityKind::Polyline(Polyline {
        vertices: square(10.0, [0.0, 0.0]),
        closed: false,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    }));
    let e = entity_area(&open).unwrap();
    assert_eq!(e.area, 100.0);
    assert_eq!(e.perimeter, 30.0);
    assert!(e.open);
    let r = area_report(e, &mm());
    assert_eq!(r.shown("area"), Some("100.0000"));
    assert_eq!(r.number("length"), Some(30.0));
    assert_eq!(r.number("perimeter"), None);

    // A spline through a square's corners, closed: about its area.
    let spline = entity(EntityKind::Spline(Spline {
        degree: 1,
        knots: vec![0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0],
        control: vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [0.0, 10.0],
            [0.0, 0.0],
        ],
        weights: Vec::new(),
        fit: Vec::new(),
        closed: true,
        periodic: false,
        ..Default::default()
    }));
    let e = entity_area(&spline).unwrap();
    assert!(close(e.area, 100.0, 1e-9), "{}", e.area);
    assert!(close(e.perimeter, 40.0, 1e-9));
    assert!(!e.open);

    let line = entity(EntityKind::Line(Line {
        start: [0.0, 0.0],
        end: [1.0, 0.0],
    }));
    assert!(entity_area(&line).unwrap_err().contains("encloses no area"));
}

#[test]
fn a_hatchs_area_leaves_its_holes_out() {
    // A square of 20 with a square hole of 10 in it.
    let lp = |side: f64, at: P2| HatchLoop {
        flags: 0,
        boundary: Boundary::Polyline {
            vertices: square(side, at),
            closed: true,
        },
        sources: Vec::new(),
    };
    let hatch = entity(EntityKind::Hatch(Hatch {
        pattern: "SOLID".to_string(),
        solid: true,
        associative: false,
        style: 0,
        pattern_type: 1,
        angle: 0.0,
        scale: 1.0,
        double: false,
        loops: vec![lp(20.0, [0.0, 0.0]), lp(10.0, [5.0, 5.0])],
        pattern_lines: Vec::new(),
        seeds: Vec::new(),
        gradient: None,
    }));
    let e = entity_area(&hatch).unwrap();
    assert!(close(e.area, 300.0, 1e-9), "{}", e.area);
    assert!(close(e.perimeter, 120.0, 1e-9));
}

#[test]
fn an_area_is_shown_in_square_units_or_square_inches_and_feet() {
    assert_eq!(show_area(&mm(), 1250.5), "1250.5000");
    let mut two = mm();
    two.length_precision = 2;
    assert_eq!(show_area(&two, -0.0001), "0.00");
    let mut arch = DrawingUnits::of(Units::Inches);
    arch.length_format = LengthFormat::Architectural;
    arch.length_precision = 2;
    assert_eq!(show_area(&arch, 288.0), "288.00 sq in (2.00 sq ft)");
    // A millimeter drawing in feet and inches: its square millimeters
    // read as square inches.
    let mut mm_arch = mm();
    mm_arch.length_format = LengthFormat::Engineering;
    mm_arch.length_precision = 1;
    assert_eq!(
        show_area(&mm_arch, 25.4 * 25.4 * 144.0),
        "144.0 sq in (1.0 sq ft)"
    );
}

#[test]
fn list_gives_each_entitys_kind_layer_properties_and_values() {
    let mut seed = HandleSeed::starting_at(Handle(0x10));
    let tables = Tables::new(&mut seed);
    let layer0 = tables.current_layer;
    let line = Entity::new(
        Handle(0x40),
        Common::on(layer0),
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [30.0, 40.0],
        }),
    );
    let circle = Entity::new(
        Handle(0x41),
        Common::on(layer0),
        EntityKind::Circle(Circle {
            center: [5.0, 5.0],
            radius: 2.0,
        }),
    );
    let spline = Entity::new(
        Handle(0x42),
        Common::on(layer0),
        EntityKind::Spline(Spline {
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 1.0],
            control: vec![[0.0, 0.0], [3.0, 4.0]],
            weights: Vec::new(),
            fit: Vec::new(),
            closed: false,
            periodic: false,
            ..Default::default()
        }),
    );
    let r = list_report([&line, &circle, &spline], &tables, &mm());
    assert_eq!(r.kind, "list");
    assert_eq!(r.groups.len(), 3);
    let g = &r.groups[0];
    assert_eq!(g.title, "Line on layer 0");
    assert_eq!(g.handle, Handle(0x40));
    let shown = |g: &ReportGroup, key: &str| {
        g.rows
            .iter()
            .find(|r| r.key == key)
            .map(|r| r.shown.clone())
    };
    assert_eq!(shown(g, "layer").as_deref(), Some("0"));
    assert_eq!(shown(g, "color").as_deref(), Some("ByLayer"));
    assert_eq!(shown(g, "linetype").as_deref(), Some("ByLayer"));
    assert_eq!(shown(g, "length").as_deref(), Some("50.0000"));
    assert_eq!(shown(g, "start").as_deref(), Some("0.0000,0.0000"));
    // The circle's area from the palette's rows, once.
    let c = &r.groups[1];
    assert_eq!(c.title, "Circle on layer 0");
    assert_eq!(c.rows.iter().filter(|r| r.key == "area").count(), 1);
    // A spline's length, which the palette does not give.
    let s = &r.groups[2];
    assert_eq!(s.title, "Spline on layer 0");
    assert_eq!(shown(s, "length").as_deref(), Some("5.0000"));
    // No handle in what the UI shows.
    for g in &r.groups {
        assert!(!g.title.contains("40") && !g.title.contains("41"));
    }
}
