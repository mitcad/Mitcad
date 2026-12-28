// SPDX-License-Identifier: MIT
//! Tests of the Properties palette's geometry values (mitcad#4743): the
//! rows each kind shows, in the drawing's formats, and the values set
//! again from their text.

use super::*;
use crate::entity::{Arc, Circle, Common, Line, Polyline, Text};
use crate::handle::Handle;
use crate::units::{AngleFormat, Units};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn entity(kind: EntityKind) -> Entity {
    Entity::new(Handle(0x20), Common::on(Handle(0x10)), kind)
}

fn row<'a>(rows: &'a [GeometryField], key: &str) -> &'a GeometryField {
    rows.iter().find(|r| r.key == key).expect(key)
}

fn number(field: &GeometryField) -> f64 {
    match field.value {
        GeometryValue::Number(v) => v,
        _ => panic!("{} is no number", field.key),
    }
}

#[test]
fn a_line_shows_its_ends_length_and_angle() {
    let units = DrawingUnits::default();
    let e = entity(EntityKind::Line(Line {
        start: [0.0, 0.0],
        end: [30.0, 40.0],
    }));
    let rows = geometry(&e, &units);
    let keys: Vec<&str> = rows.iter().map(|r| r.key).collect();
    assert_eq!(
        keys,
        ["start", "end", "length", "angle", "delta_x", "delta_y"]
    );
    assert!(near(number(row(&rows, "length")), 50.0));
    assert!(row(&rows, "length").editable);
    assert!(!row(&rows, "angle").editable);
    assert_eq!(row(&rows, "length").shown, units.show_length(50.0));
    assert_eq!(
        row(&rows, "end").shown,
        format!("{},{}", units.show_length(30.0), units.show_length(40.0))
    );
}

#[test]
fn a_line_s_length_is_set_along_its_direction() {
    let units = DrawingUnits::default();
    let mut e = entity(EntityKind::Line(Line {
        start: [10.0, 10.0],
        end: [13.0, 14.0],
    }));
    set_geometry(&mut e, "length", "10", &units).unwrap();
    let EntityKind::Line(l) = &e.kind else {
        panic!()
    };
    assert!(near(l.end[0], 16.0) && near(l.end[1], 18.0));
    set_geometry(&mut e, "start", "1,2", &units).unwrap();
    let EntityKind::Line(l) = &e.kind else {
        panic!()
    };
    assert_eq!(l.start, [1.0, 2.0]);
    assert!(set_geometry(&mut e, "length", "-3", &units).is_err());
    assert!(set_geometry(&mut e, "start", "1;2", &units).is_err());
    assert!(set_geometry(&mut e, "angle", "30", &units).is_err());
    let refused = set_geometry(&mut e, "radius", "3", &units).unwrap_err();
    assert!(refused.contains("LINE"), "{refused}");
}

#[test]
fn a_circle_shows_its_sizes_and_takes_a_diameter() {
    let units = DrawingUnits::default();
    let mut e = entity(EntityKind::Circle(Circle {
        center: [0.0, 0.0],
        radius: 5.0,
    }));
    let rows = geometry(&e, &units);
    assert!(near(number(row(&rows, "diameter")), 10.0));
    assert!(near(
        number(row(&rows, "circumference")),
        10.0 * std::f64::consts::PI
    ));
    assert!(near(
        number(row(&rows, "area")),
        25.0 * std::f64::consts::PI
    ));
    set_geometry(&mut e, "diameter", "8", &units).unwrap();
    let EntityKind::Circle(c) = &e.kind else {
        panic!()
    };
    assert!(near(c.radius, 4.0));
    assert!(set_geometry(&mut e, "radius", "0", &units).is_err());
}

#[test]
fn an_arc_s_angles_follow_the_drawing_s_angle_format() {
    let units = DrawingUnits {
        angle_format: AngleFormat::Radians,
        ..Default::default()
    };
    let mut e = entity(EntityKind::Arc(Arc {
        center: [0.0, 0.0],
        radius: 2.0,
        start_angle: 0.0,
        end_angle: std::f64::consts::FRAC_PI_2,
    }));
    let rows = geometry(&e, &units);
    assert!(near(
        number(row(&rows, "total_angle")),
        std::f64::consts::FRAC_PI_2
    ));
    assert!(near(number(row(&rows, "arc_length")), std::f64::consts::PI));
    assert_eq!(
        row(&rows, "total_angle").shown,
        units.show_angle(std::f64::consts::FRAC_PI_2)
    );
    let degrees = DrawingUnits::default();
    set_geometry(&mut e, "end_angle", "180", &degrees).unwrap();
    let EntityKind::Arc(a) = &e.kind else {
        panic!()
    };
    assert!(near(a.end_angle, std::f64::consts::PI));
}

#[test]
fn lengths_are_read_in_the_drawing_s_unit_format() {
    let units = DrawingUnits::of(Units::Inches);
    let mut e = entity(EntityKind::Circle(Circle {
        center: [0.0, 0.0],
        radius: 1.0,
    }));
    // A foot and a half: 18 in a drawing in inches, 457.2 in one in
    // millimeters.
    set_geometry(&mut e, "radius", "1'6\"", &units).unwrap();
    let EntityKind::Circle(c) = &e.kind else {
        panic!()
    };
    assert!(near(c.radius, 18.0), "{}", c.radius);
}

#[test]
fn a_closed_polyline_shows_its_length_and_area() {
    let units = DrawingUnits::default();
    let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let e = entity(EntityKind::Polyline(Polyline {
        vertices: square.iter().map(|p| Vertex::at(*p)).collect(),
        closed: true,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    }));
    let rows = geometry(&e, &units);
    assert!(near(number(row(&rows, "length")), 40.0));
    assert!(near(number(row(&rows, "area")), 100.0));
    assert!(near(number(row(&rows, "vertices")), 4.0));
}

#[test]
fn a_bulged_segment_counts_as_its_arc() {
    // Two half circles of radius 5: a whole circle.
    let mut a = Vertex::at([0.0, 0.0]);
    a.bulge = 1.0;
    let mut b = Vertex::at([10.0, 0.0]);
    b.bulge = 1.0;
    let vertices = [a, b];
    assert!(near(
        polyline_length(&vertices, true),
        10.0 * std::f64::consts::PI
    ));
    assert!(near(
        polyline_area(&vertices).abs(),
        25.0 * std::f64::consts::PI
    ));
}

#[test]
fn a_text_s_contents_and_height_are_set() {
    let units = DrawingUnits::default();
    let mut e = entity(EntityKind::Text(Text {
        at: [0.0, 0.0],
        align_at: None,
        height: 2.5,
        text: "A".to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: Handle::NONE,
        halign: 0,
        valign: 0,
        flags: 0,
    }));
    set_geometry(&mut e, "text", "Room 12", &units).unwrap();
    set_geometry(&mut e, "height", "3.5", &units).unwrap();
    let rows = geometry(&e, &units);
    assert_eq!(
        row(&rows, "text").value,
        GeometryValue::Text("Room 12".into())
    );
    assert!(near(number(row(&rows, "height")), 3.5));
}

/// A multiline text's line spacing, background mask and columns as rows,
/// set again from their text (mitcad#5222).
#[test]
fn a_multiline_text_s_spacing_mask_and_columns() {
    let units = DrawingUnits::default();
    let mut e = entity(EntityKind::MText(MText {
        height: 2.5,
        width: 30.0,
        text: "One\\PTwo".to_string(),
        ..MText::default()
    }));
    let rows = geometry(&e, &units);
    assert_eq!(row(&rows, "line_spacing_style").shown, "At least");
    assert_eq!(row(&rows, "background_mask").shown, "Off");
    assert_eq!(row(&rows, "columns").shown, "None");
    assert!(
        rows.iter()
            .all(|r| r.key != "mask_offset" && r.key != "gutter")
    );

    for (key, text) in [
        ("line_spacing_style", "Exactly"),
        ("line_spacing", "1.5"),
        ("background_mask", "background"),
        ("mask_offset", "1.25"),
        ("columns", "static"),
        ("column_count", "3"),
        ("column_width", "10"),
        ("gutter", "2"),
        ("column_height", "40"),
    ] {
        set_geometry(&mut e, key, text, &units).unwrap_or_else(|m| panic!("{key}: {m}"));
    }
    let EntityKind::MText(m) = &e.kind else {
        panic!("a multiline text");
    };
    assert_eq!(m.spacing_style, SpacingStyle::Exactly);
    assert!(near(m.line_spacing, 1.5));
    assert_eq!(
        m.mask.as_deref().map(|m| (m.color, m.offset)),
        Some((None, 1.25))
    );
    let c = m.columns.as_deref().unwrap();
    assert_eq!((c.kind, c.count), (ColumnKind::Static, 3));
    assert!(near(c.width, 10.0) && near(c.gutter, 2.0) && near(m.defined_height, 40.0));
    let rows = geometry(&e, &units);
    assert_eq!(row(&rows, "background_mask").shown, "Background");
    assert_eq!(row(&rows, "column_count").shown, "3");

    set_geometry(&mut e, "background_mask", "Red", &units).unwrap();
    assert_eq!(row(&geometry(&e, &units), "background_mask").shown, "Red");
    set_geometry(&mut e, "background_mask", "#102030", &units).unwrap();
    assert_eq!(
        row(&geometry(&e, &units), "background_mask").shown,
        "#102030"
    );
    for (key, text) in [
        ("background_mask", "plaid"),
        ("line_spacing", "9"),
        ("line_spacing_style", "loose"),
        ("column_count", "1"),
    ] {
        assert!(
            set_geometry(&mut e, key, text, &units).is_err(),
            "{key} {text}"
        );
    }
    set_geometry(&mut e, "background_mask", "off", &units).unwrap();
    set_geometry(&mut e, "columns", "none", &units).unwrap();
    let EntityKind::MText(m) = &e.kind else {
        panic!("a multiline text");
    };
    assert!(m.mask.is_none() && m.columns.is_none());
    assert!(set_geometry(&mut e, "gutter", "1", &units).is_err());
}
