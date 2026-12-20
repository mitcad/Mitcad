// SPDX-License-Identifier: MIT
//! Tests of a drawing's header (mitcad#4900): the variables MitCad keeps
//! read from their groups, the others kept, the header written as DXF
//! variables and read again, its JSON, and what the renderer and the plot
//! take of it.

use super::*;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn g(code: i32, value: &str) -> Vec<RawGroup> {
    vec![RawGroup(code, value.to_string())]
}

#[test]
fn a_new_header_follows_its_unit() {
    let mm = Header::default();
    assert_eq!(mm.units.unit, Units::Millimeters);
    assert_eq!(mm.measurement, Measurement::Metric);
    assert_eq!(mm.ltscale, 1.0);
    assert!(mm.psltscale && mm.msltscale && !mm.lwdisplay);
    assert_eq!(mm.cannoscale, "1:1");
    let inches = Header::of(DrawingUnits::of(Units::Inches));
    assert_eq!(inches.measurement, Measurement::Imperial);
    assert_eq!(
        Header::of(DrawingUnits::of(Units::Meters)).measurement,
        Measurement::Metric
    );
    assert_eq!(Header::unitless().units.unit, Units::Unitless);
    assert_eq!(Header::unitless().measurement, Measurement::Metric);
}

#[test]
fn variables_are_read_into_fields_or_kept() {
    let mut h = Header::unitless();
    h.read_var("$ACADVER", &g(1, "AC1032"));
    h.read_var("$insunits", &g(70, "1"));
    h.read_var("$LUNITS", &g(70, "4"));
    h.read_var("$LUPREC", &g(70, "5"));
    h.read_var("$AUNITS", &g(70, "1"));
    h.read_var("$AUPREC", &g(70, "3"));
    h.read_var("$ANGBASE", &g(50, "90"));
    h.read_var("$ANGDIR", &g(70, "1"));
    h.read_var("$MEASUREMENT", &g(70, "0"));
    h.read_var("$LTSCALE", &g(40, "48.0"));
    h.read_var("$PSLTSCALE", &g(70, "0"));
    h.read_var("$MSLTSCALE", &g(70, "0"));
    h.read_var("$CELTSCALE", &g(40, "0.5"));
    h.read_var("$CANNOSCALE", &g(2, "1/4\" = 1'-0\""));
    h.read_var("$PDMODE", &g(70, "35"));
    h.read_var("$PDSIZE", &g(40, "-5"));
    h.read_var("$LWDISPLAY", &g(290, "1"));
    // A value that does not read is kept as the file has it.
    h.read_var("$LUNITS", &g(70, "6"));
    h.read_var(
        "$EXTMIN",
        &[
            RawGroup(10, "0".into()),
            RawGroup(20, "0".into()),
            RawGroup(30, "0".into()),
        ],
    );

    assert_eq!(h.units.unit, Units::Inches);
    assert_eq!(h.units.length_format, LengthFormat::Architectural);
    assert_eq!(h.units.length_precision, 5);
    assert_eq!(h.units.angle_format, AngleFormat::DegreesMinutesSeconds);
    assert_eq!(h.units.angle_precision, 3);
    assert!((h.units.angle_base - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert!(h.units.angle_clockwise);
    assert_eq!(h.measurement, Measurement::Imperial);
    assert_eq!(h.ltscale, 48.0);
    assert!(!h.psltscale && !h.msltscale);
    assert_eq!(h.celtscale, 0.5);
    assert_eq!(h.cannoscale, "1/4\" = 1'-0\"");
    assert_eq!(h.pdmode, 35);
    assert_eq!(h.pdsize, -5.0);
    assert!(h.lwdisplay);
    let names: Vec<&str> = h.others.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["$ACADVER", "$LUNITS", "$EXTMIN"]);
    assert_eq!(h.other("$extmin").unwrap().groups.len(), 3);
}

#[test]
fn the_header_round_trips_through_its_dxf_variables_and_json() {
    let mut h = Header::of(DrawingUnits::of(Units::Feet));
    h.units.length_format = LengthFormat::Engineering;
    h.units.length_precision = 2;
    h.units.angle_format = AngleFormat::Surveyor;
    h.units.angle_clockwise = true;
    h.ltscale = 12.5;
    h.psltscale = false;
    h.celtscale = 2.0;
    h.cannoscale = "1:100".to_string();
    h.pdmode = 3;
    h.pdsize = 0.25;
    h.lwdisplay = true;
    h.others.push(HeaderVar {
        name: "$ACADVER".to_string(),
        groups: g(1, "AC1027"),
    });
    // A field the file had in a form MitCad does not read: written as the
    // file had it, once.
    h.others.push(HeaderVar {
        name: "$AUPREC".to_string(),
        groups: g(70, "12"),
    });

    let vars = h.to_dxf();
    let names: Vec<&str> = vars.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names.iter().filter(|n| **n == "$AUPREC").count(), 1);
    assert_eq!(names.first(), Some(&"$INSUNITS"));
    assert_eq!(&names[names.len() - 2..], ["$ACADVER", "$AUPREC"]);
    let mut back = Header::unitless();
    for v in &vars {
        back.read_var(&v.name, &v.groups);
    }
    assert_eq!(back, h);

    let json = serde_json::to_value(&h).unwrap();
    assert_eq!(json["unit"], "feet");
    assert_eq!(json["length_format"], "engineering");
    assert_eq!(json["measurement"], "imperial");
    assert_eq!(json["ltscale"], 12.5);
    let read: Header = serde_json::from_value(json).unwrap();
    assert_eq!(read, h);
    // A new drawing's header is short; an empty one is a new drawing's.
    let new = serde_json::to_value(Header::default()).unwrap();
    assert_eq!(
        new,
        serde_json::json!({
            "unit": "millimeters", "length_format": "decimal", "length_precision": 4,
            "angle_format": "degrees", "angle_precision": 0, "angle_base": 0.0,
            "angle_clockwise": false
        })
    );
    assert_eq!(
        serde_json::from_str::<Header>("{}").unwrap(),
        Header::default()
    );
}

#[test]
fn the_renderer_takes_the_dash_scale_and_the_point_size() {
    let mut h = Header {
        ltscale: 2.0,
        ..Default::default()
    };
    // The model space: LTSCALE times the entity's, times the annotation
    // scale with MSLTSCALE.
    assert_eq!(h.dash_scale(0.5, None), 1.0);
    h.cannoscale = "1:50".to_string();
    assert_eq!(h.dash_scale(1.0, None), 100.0);
    h.msltscale = false;
    assert_eq!(h.dash_scale(1.0, None), 2.0);
    // A 1:50 viewport with PSLTSCALE: the paper length.
    assert!(near(h.dash_scale(1.0, Some(0.02)), 100.0));
    h.psltscale = false;
    assert_eq!(h.dash_scale(1.0, Some(0.02)), 2.0);
    for (name, factor) in [("1:1", 1.0), ("2:1", 0.5), ("1 : 20", 20.0), ("x", 1.0)] {
        h.cannoscale = name.to_string();
        assert_eq!(h.annotation_factor(), factor, "{name}");
    }

    h.pdsize = 0.0;
    assert!(near(h.point_size(200.0), 10.0));
    h.pdsize = -10.0;
    assert!(near(h.point_size(200.0), 20.0));
    h.pdsize = 3.0;
    assert_eq!(h.point_size(200.0), 3.0);
}
