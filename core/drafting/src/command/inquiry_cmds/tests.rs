// SPDX-License-Identifier: MIT
//! Tests of Measure, Distance, Area and List through the command line
//! (mitcad#4750): typed points and selections, the reports in the
//! drawing's formats, the modes switched by options, and that none
//! changes the drawing.

use super::super::{CommandLine, Ending, Input, Registry, Response};
use super::*;
use crate::entity::{Arc, Circle, Common, Line, Polyline, Vertex};
use crate::units::{DrawingUnits, LengthFormat, Units};

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn pick(h: Handle) -> Input {
    Input::Selection { handles: vec![h] }
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let layer = d.tables.current_layer;
    d.add(&SpaceId::Model, Common::on(layer), kind).unwrap()
}

fn shown(r: &Response, key: &str) -> String {
    let report = r
        .report
        .as_ref()
        .unwrap_or_else(|| panic!("no report: {r:?}"));
    report
        .shown(key)
        .unwrap_or_else(|| panic!("no {key}: {report:?}"))
        .to_string()
}

#[test]
fn distance_reports_once_in_the_drawings_formats() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let before = d.clone();
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, text("DI"));
    assert_eq!(r.command.as_deref(), Some("distance"));
    assert_eq!(r.prompt.as_ref().unwrap().prompt, "First point");
    line.input(&mut d, &model, text("10,10"));
    let r = line.input(&mut d, &model, text("@30,40"));
    assert_eq!(shown(&r, "distance"), "50.0000");
    assert_eq!(r.report.as_ref().unwrap().number("delta_y"), Some(40.0));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_none(), "nothing drawn, no undo step");
    assert_eq!(d, before);

    // An inch drawing in feet and inches.
    let mut units = DrawingUnits::of(Units::Inches);
    units.length_format = LengthFormat::Architectural;
    units.length_precision = 0;
    let mut inches = Drafting::new_in(units, Handle(1));
    line.input(&mut inches, &model, text("distance"));
    line.input(&mut inches, &model, text("0,0"));
    let r = line.input(&mut inches, &model, text("150,0"));
    assert_eq!(shown(&r, "distance"), "12'-6\"");
}

#[test]
fn measure_switches_modes_and_goes_on_until_enter() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let circle = add(
        &mut d,
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 12.5,
        }),
    );
    let arc = add(
        &mut d,
        EntityKind::Arc(Arc {
            center: [0.0, 0.0],
            radius: 3.0,
            start_angle: 0.0,
            end_angle: std::f64::consts::FRAC_PI_2,
        }),
    );
    let a = add(
        &mut d,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        }),
    );
    let b = add(
        &mut d,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 10.0],
        }),
    );
    let square = add(
        &mut d,
        EntityKind::Polyline(Polyline {
            vertices: [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]]
                .iter()
                .map(|p| Vertex::at(*p))
                .collect(),
            closed: true,
            width: 0.0,
            linetype_gen: false,
            curve: None,
        }),
    );
    let before = d.clone();
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, text("MEA"));
    assert_eq!(r.command.as_deref(), Some("measure"));
    let options: Vec<&str> = r
        .prompt
        .as_ref()
        .unwrap()
        .options
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(options, ["Distance", "Radius", "Angle", "Area"]);

    // Distance, then it asks again.
    line.input(&mut d, &model, text("0,0"));
    let r = line.input(&mut d, &model, text("3,4"));
    assert_eq!(shown(&r, "distance"), "5.0000");
    assert_eq!(r.command.as_deref(), Some("measure"));
    assert_eq!(r.prompt.as_ref().unwrap().prompt, "First point");

    // Radius of a circle; a line is refused in words.
    line.input(&mut d, &model, text("r"));
    let r = line.input(&mut d, &model, pick(a));
    assert!(r.message.is_some() && r.report.is_none(), "{r:?}");
    let r = line.input(&mut d, &model, pick(circle));
    assert_eq!(shown(&r, "radius"), "12.5000");
    assert_eq!(shown(&r, "diameter"), "25.0000");

    // Angle of an arc, between two lines, and by a vertex.
    line.input(&mut d, &model, text("an"));
    let r = line.input(&mut d, &model, pick(arc));
    assert_eq!(shown(&r, "angle"), "90");
    line.input(&mut d, &model, pick(a));
    let r = line.input(&mut d, &model, pick(b));
    assert_eq!(shown(&r, "angle"), "45");
    line.input(&mut d, &model, Input::Enter);
    line.input(&mut d, &model, text("0,0"));
    line.input(&mut d, &model, text("10,0"));
    let r = line.input(&mut d, &model, text("0,-10"));
    assert_eq!(shown(&r, "angle"), "90");

    // Area of corners and of an entity.
    line.input(&mut d, &model, text("ar"));
    for corner in ["0,0", "30,0", "30,20"] {
        line.input(&mut d, &model, text(corner));
    }
    let r = line.input(&mut d, &model, text("0,20"));
    assert!(r.report.is_none(), "not before Enter");
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(shown(&r, "area"), "600.0000");
    assert_eq!(shown(&r, "perimeter"), "100.0000");
    line.input(&mut d, &model, text("o"));
    let r = line.input(&mut d, &model, pick(square));
    assert_eq!(shown(&r, "area"), "400.0000");

    // Enter at the first prompt ends it, the drawing as it was.
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.report.is_none());
    assert_eq!(d, before);
}

#[test]
fn area_refuses_fewer_than_three_corners_and_ends_after_one() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut d, &model, text("AA"));
    line.input(&mut d, &model, text("0,0"));
    line.input(&mut d, &model, text("10,0"));
    let r = line.input(&mut d, &model, Input::Enter);
    assert!(r.message.unwrap().contains("three corners"));
    assert_eq!(r.command.as_deref(), Some("area"));
    line.input(&mut d, &model, text("10,10"));
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(shown(&r, "area"), "50.0000");
    assert_eq!(r.ended, Some(Ending::Finished));
}

#[test]
fn list_reports_each_selected_entity() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let a = add(
        &mut d,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [3.0, 4.0],
        }),
    );
    let c = add(
        &mut d,
        EntityKind::Circle(Circle {
            center: [1.0, 1.0],
            radius: 2.0,
        }),
    );
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, text("LI"));
    assert_eq!(r.command.as_deref(), Some("list"));
    // The same entity twice is listed once.
    let r = line.input(
        &mut d,
        &model,
        Input::Selection {
            handles: vec![a, c, a],
        },
    );
    let report = r.report.clone().expect("the list");
    assert_eq!(report.kind, "list");
    assert_eq!(report.groups.len(), 2);
    assert_eq!(report.groups[0].title, "Line on layer 0");
    assert_eq!(report.groups[1].title, "Circle on layer 0");
    assert_eq!(r.ended, Some(Ending::Finished));
    // As JSON: the rows with their keys, names and shown values.
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["groups"][0]["rows"][0]["key"], "layer");
    assert_eq!(json["groups"][0]["rows"][0]["shown"], "0");
}
