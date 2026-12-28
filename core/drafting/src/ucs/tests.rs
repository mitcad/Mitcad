// SPDX-License-Identifier: MIT
//! Tests of the user coordinate systems (mitcad#4902): a UCS's own
//! coordinates, each place's current UCS with Previous, the named ones read
//! from a DXF `UCS` table and the header's `$UCS…` variables and given
//! back, the UCS each entity kind gives, and the command `ucs` by origin,
//! by two points, by an entity, to the view, Previous, World, Rotate and
//! the named ones, typed coordinates in the UCS and in the world's, ortho
//! in a turned UCS, a viewport's own UCS and the icon's setting.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use mitcad_geom2d::geometry::P2;

use super::*;
use crate::command::{CommandLine, Input, Registry};
use crate::entity::{Arc, Circle, Common, InfiniteLine, Line, Point, Polyline, Vertex};
use crate::header::Header;
use crate::kinds::Solid;
use crate::snap::{Guide, SnapAsk, SnapSettings, snap};

fn near(a: P2, b: P2) -> bool {
    dist(a, b) < 1e-9
}

fn near_angle(a: f64, b: f64) -> bool {
    normal_angle(a - b).abs() < 1e-9
}

fn g(code: i32, value: &str) -> RawGroup {
    RawGroup(code, value.to_string())
}

fn entity(kind: EntityKind) -> Entity {
    Entity::new(Handle(0x99), Common::on(Handle(0x10)), kind)
}

#[test]
fn a_ucs_reads_points_both_ways() {
    let ucs = Ucs::new([10.0, 5.0], 3.0 * FRAC_PI_2);
    assert!(near_angle(ucs.angle, -FRAC_PI_2));
    let p = [3.0, -7.0];
    assert!(near(ucs.point_from_world(ucs.point_to_world(p)), p));
    assert!(near(ucs.point_to_world([1.0, 0.0]), [10.0, 4.0]));
    assert!(near(ucs.x_axis(), [0.0, -1.0]));
    assert!(near(ucs.y_axis(), [1.0, 0.0]));
    let two = Ucs::through([1.0, 1.0], [2.0, 2.0]).unwrap();
    assert!(near_angle(two.angle, FRAC_PI_4));
    assert!(Ucs::through([1.0, 1.0], [1.0, 1.0]).is_none());
    assert!(Ucs::WORLD.is_world() && Ucs::new([0.0, 0.0], 2.0 * PI).is_world());
    assert!(!two.is_world());
    assert!(near_angle(two.turned(FRAC_PI_4).angle, FRAC_PI_2));
    assert!(near(two.moved_to([4.0, 4.0]).origin, [4.0, 4.0]));
}

#[test]
fn each_place_keeps_its_ucs_and_those_before() {
    let mut state = UcsState::default();
    let paper = UcsPlace::Paper("P1".to_string());
    let vp = UcsPlace::Viewport(7);
    let a = UcsSet::unnamed(Ucs::new([1.0, 2.0], 0.5));
    state.set(&UcsPlace::Model, a.clone());
    state.set(&vp, UcsSet::unnamed(Ucs::new([0.0, 0.0], 1.0)));
    assert_eq!(state.current_set(&UcsPlace::Model), a);
    assert!(state.current(&paper).is_world());
    assert!(near_angle(state.current(&vp).angle, 1.0));
    // The same UCS again keeps nothing for Previous.
    state.set(&UcsPlace::Model, a.clone());
    assert_eq!(state.previous_count(&UcsPlace::Model), 1);
    // Previous goes back, then has nothing more.
    assert_eq!(state.go_previous(&vp), Some(UcsSet::world()));
    assert!(state.current(&vp).is_world());
    assert_eq!(state.go_previous(&vp), None);
    assert!(state.viewports.is_empty(), "an empty place is not kept");
    // At most PREVIOUS_KEPT are kept.
    for i in 0..(PREVIOUS_KEPT + 5) {
        state.set(&paper, UcsSet::unnamed(Ucs::new([i as f64, 0.0], 0.0)));
    }
    assert_eq!(state.previous_count(&paper), PREVIOUS_KEPT);
    // A deleted name leaves the UCS, unnamed.
    state.set(
        &UcsPlace::Model,
        UcsSet {
            ucs: a.ucs,
            name: "Plan".to_string(),
        },
    );
    state.forget_name("PLAN");
    assert_eq!(state.current_set(&UcsPlace::Model), a);
    // Saved with the header and read back; a new header has none.
    let header = Header {
        ucs: state.clone(),
        ..Header::default()
    };
    let json = serde_json::to_value(&header).unwrap();
    assert!(json["ucs"]["papers"]["P1"]["previous"].is_array());
    let back: Header = serde_json::from_value(json).unwrap();
    assert_eq!(back.ucs, state);
    assert!(
        serde_json::to_value(Header::default())
            .unwrap()
            .get("ucs")
            .is_none()
    );
    let icon_off = UcsState {
        icon: UcsIcon {
            shown: false,
            at_origin: true,
        },
        ..UcsState::default()
    };
    let json = serde_json::to_value(&icon_off).unwrap();
    assert_eq!(json, serde_json::json!({"icon": {"shown": false}}));
    assert_eq!(serde_json::from_value::<UcsState>(json).unwrap(), icon_off);
}

#[test]
fn named_ucss_and_the_header_variables_read_and_write_dxf() {
    let rest = [
        g(100, "AcDbSymbolTableRecord"),
        g(2, "Plan"),
        g(70, "0"),
        g(10, "100"),
        g(20, "50"),
        g(30, "0"),
        g(11, "0"),
        g(21, "1"),
        g(31, "0"),
        g(12, "-1"),
        g(22, "0"),
        g(32, "0"),
        g(79, "0"),
    ];
    let named = NamedUcs::from_dxf(Handle(0x40), Attached::default(), &rest).unwrap();
    assert_eq!(named.name, "Plan");
    assert!(near(named.ucs.origin, [100.0, 50.0]));
    assert!(near_angle(named.ucs.angle, FRAC_PI_2));
    // Written back and read again: the same.
    let again = NamedUcs::from_dxf(Handle(0x40), Attached::default(), &named.dxf_groups()).unwrap();
    assert_eq!(again.name, named.name);
    assert!(again.ucs.same_as(&named.ucs));
    assert!(again.groups.iter().any(|g| g.0 == 79));
    assert_eq!(again.dxf_groups().iter().filter(|g| g.0 == 30).count(), 1);
    // Tilted out of the plane, or a y axis the wrong way: no 2D UCS.
    let mut tilted = rest.to_vec();
    tilted[8] = g(31, "1");
    assert!(NamedUcs::from_dxf(Handle(0x41), Attached::default(), &tilted).is_none());
    let mut mirrored = rest.to_vec();
    mirrored[9] = g(12, "1");
    assert!(NamedUcs::from_dxf(Handle(0x42), Attached::default(), &mirrored).is_none());

    // The model space's current UCS from the header's variables.
    let mut h = Header::default();
    h.read_var("$UCSNAME", &[g(2, "Plan")]);
    h.read_var("$UCSORG", &[g(10, "100"), g(20, "50"), g(30, "0")]);
    h.read_var("$UCSXDIR", &[g(10, "0"), g(20, "1"), g(30, "0")]);
    h.read_var("$UCSYDIR", &[g(10, "-1"), g(20, "0"), g(30, "0")]);
    assert!(h.others.is_empty(), "{:?}", h.others);
    let current = h.ucs.current_set(&UcsPlace::Model);
    assert_eq!(current.name, "Plan");
    assert!(current.ucs.same_as(&named.ucs));
    let mut back = Header::default();
    for v in h.to_dxf() {
        back.read_var(&v.name, &v.groups);
    }
    assert_eq!(back, h);
    // A tilted one is kept as the file has it.
    let mut tilted = Header::default();
    tilted.read_var("$UCSXDIR", &[g(10, "0"), g(20, "0"), g(30, "1")]);
    assert!(tilted.other("$UCSXDIR").is_some());
    assert!(tilted.ucs.is_default());
    let vars = tilted.to_dxf();
    assert_eq!(vars.iter().filter(|v| v.name == "$UCSXDIR").count(), 1);
    assert!(!vars.iter().any(|v| v.name == "$UCSNAME"), "unnamed");
}

#[test]
fn a_dxf_file_keeps_its_named_ucss_and_its_current_one() {
    let text = "0|SECTION|2|HEADER|9|$UCSNAME|2|Plan|9|$UCSORG|10|100|20|50|30|0\
        |9|$UCSXDIR|10|0|20|1|30|0|9|$UCSYDIR|10|-1|20|0|30|0|0|ENDSEC\
        |0|SECTION|2|TABLES|0|TABLE|2|UCS|5|7|70|2\
        |0|UCS|5|40|100|AcDbSymbolTableRecord|100|AcDbUCSTableRecord|2|Plan|70|0\
        |10|100|20|50|30|0|11|0|21|1|31|0|12|-1|22|0|32|0|79|0\
        |0|UCS|5|41|2|Tilted|70|0|10|0|20|0|30|0|11|1|21|0|31|0|12|0|22|0|32|1\
        |0|ENDTAB|0|ENDSEC|0|EOF|";
    let text = text.replace('|', "\n");
    let read = crate::dxf::read(text.as_bytes()).unwrap();
    let d = &read.drafting;
    let plan = d.named_ucs("plan").unwrap();
    assert_eq!(plan.handle, Handle(0x40));
    assert!(near_angle(plan.ucs.angle, FRAC_PI_2));
    // The tilted one and the table's own record are kept raw.
    assert!(d.named_ucs("Tilted").is_none());
    assert!(d.objects.get(Handle(0x41)).is_some());
    assert_eq!(d.header.ucs.current_set(&UcsPlace::Model).name, "Plan");
    assert!(near(d.ucs(&UcsPlace::Model).origin, [100.0, 50.0]));
    // Saved and loaded the same.
    let saved = crate::save::save_inline(d);
    let json = serde_json::to_string(&saved).unwrap();
    let back = crate::save::load(&serde_json::from_str(&json).unwrap(), None, None).unwrap();
    assert_eq!(&back, d);
}

#[test]
fn each_entity_kind_gives_its_ucs() {
    let current = Ucs::new([0.0, 0.0], 0.3);
    let of = |kind: EntityKind, near_at: P2| ucs_of_entity(&entity(kind), near_at, current);
    // A line: the nearer end, toward the other.
    let line = EntityKind::Line(Line {
        start: [0.0, 0.0],
        end: [0.0, 10.0],
    });
    let u = of(line.clone(), [0.0, 9.0]).unwrap();
    assert!(near(u.origin, [0.0, 10.0]) && near_angle(u.angle, -FRAC_PI_2));
    let u = of(line, [0.0, 1.0]).unwrap();
    assert!(near(u.origin, [0.0, 0.0]) && near_angle(u.angle, FRAC_PI_2));
    // An arc: its center, toward its nearer end.
    let arc = EntityKind::Arc(Arc {
        center: [5.0, 5.0],
        radius: 2.0,
        start_angle: 0.0,
        end_angle: FRAC_PI_2,
    });
    let u = of(arc, [5.0, 7.5]).unwrap();
    assert!(near(u.origin, [5.0, 5.0]) && near_angle(u.angle, FRAC_PI_2));
    // A circle: its center, toward the point.
    let circle = EntityKind::Circle(Circle {
        center: [1.0, 1.0],
        radius: 1.0,
    });
    let u = of(circle, [0.0, 1.0]).unwrap();
    assert!(near(u.origin, [1.0, 1.0]) && near_angle(u.angle, PI));
    // A polyline: its first vertex, toward its second.
    let poly = EntityKind::Polyline(Polyline {
        vertices: vec![
            Vertex::at([2.0, 2.0]),
            Vertex::at([3.0, 3.0]),
            Vertex::at([9.0, 0.0]),
        ],
        closed: false,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    });
    let u = of(poly, [8.0, 1.0]).unwrap();
    assert!(near(u.origin, [2.0, 2.0]) && near_angle(u.angle, FRAC_PI_4));
    // A construction line: its point, along it.
    let xline = EntityKind::XLine(InfiniteLine {
        base: [1.0, 0.0],
        direction: [-1.0, 0.0],
    });
    let u = of(xline, [0.0, 0.0]).unwrap();
    assert!(near(u.origin, [1.0, 0.0]) && near_angle(u.angle, PI));
    // A point: its place, the current axes.
    let point = EntityKind::Point(Point {
        at: [4.0, 4.0],
        angle: 0.0,
    });
    let u = of(point, [4.0, 4.0]).unwrap();
    assert!(near(u.origin, [4.0, 4.0]) && near_angle(u.angle, 0.3));
    // Another kind: refused in words.
    let solid = EntityKind::Solid(Solid {
        corners: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
        thickness: 0.0,
    });
    assert!(
        of(solid, [0.0, 0.0])
            .unwrap_err()
            .contains("this kind of entity")
    );
}

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

/// Gives the command line one input with the UCS of the place a command
/// runs in, as the model sets it before each input.
fn give(line: &mut CommandLine, d: &mut Drafting, space: &SpaceId, input: Input) -> Option<String> {
    let place = UcsPlace::of(space, line.running_viewport().or(line.viewport()));
    line.set_ucs(d.ucs(&place));
    line.input(d, space, input).message
}

fn type_all(line: &mut CommandLine, d: &mut Drafting, space: &SpaceId, typed: &[&str]) {
    for t in typed {
        let input = if t.is_empty() { Input::Enter } else { text(t) };
        if let Some(message) = give(line, d, space, input) {
            panic!("“{t}” was refused: {message}");
        }
    }
}

fn last_line(d: &Drafting) -> (P2, P2) {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some((l.start, l.end)),
            _ => None,
        })
        .last()
        .unwrap()
}

#[test]
fn ucs_by_origin_and_two_points_and_typed_input_in_both() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    // By origin: a point, then Enter keeps the axes.
    type_all(&mut line, &mut d, &model, &["ucs", "100,50", ""]);
    assert!(near(d.ucs(&UcsPlace::Model).origin, [100.0, 50.0]));
    assert!(near_angle(d.ucs(&UcsPlace::Model).angle, 0.0));
    // Typed points are read in it; `*` gives the world's.
    type_all(&mut line, &mut d, &model, &["line", "0,0", "10,0", ""]);
    assert_eq!(last_line(&d), ([100.0, 50.0], [110.0, 50.0]));
    type_all(&mut line, &mut d, &model, &["line", "*0,0", "#10,0", ""]);
    assert_eq!(last_line(&d), ([0.0, 0.0], [110.0, 50.0]));

    // By two points: the origin and a point on the x axis, typed in the
    // UCS current when the command started.
    type_all(&mut line, &mut d, &model, &["ucs", "*0,0", "*10,10"]);
    let ucs = d.ucs(&UcsPlace::Model);
    assert!(near(ucs.origin, [0.0, 0.0]) && near_angle(ucs.angle, FRAC_PI_4));
    type_all(&mut line, &mut d, &model, &["line", "0,0", "@10,0", ""]);
    let (a, b) = last_line(&d);
    let s = 10.0 / 2f64.sqrt();
    assert!(near(a, [0.0, 0.0]) && near(b, [s, s]), "{b:?}");
    // A polar point's angle is counted from the UCS's x axis.
    type_all(&mut line, &mut d, &model, &["line", "0,0", "@10<90", ""]);
    assert!(near(last_line(&d).1, [-s, s]));
    // The same point twice is refused, the step stays.
    give(&mut line, &mut d, &model, text("ucs"));
    give(&mut line, &mut d, &model, text("5,5"));
    let message = give(&mut line, &mut d, &model, text("5,5")).unwrap();
    assert!(message.contains("give a point along the new x axis"));
    give(&mut line, &mut d, &model, Input::Cancel);
    // Each change is one undo step of the drawing.
    let before = d.clone();
    give(&mut line, &mut d, &model, text("ucs"));
    let r = line.input(&mut d, &model, Input::Enter);
    assert!(r.before.is_some_and(|b| b == before));
    assert!(d.ucs(&UcsPlace::Model).is_world());
    // The point on the x axis by its distance and angle from the origin.
    type_all(&mut line, &mut d, &model, &["ucs", "5,5", "@10<30"]);
    let ucs = d.ucs(&UcsPlace::Model);
    assert!(near(ucs.origin, [5.0, 5.0]), "{ucs:?}");
    assert!(near_angle(ucs.angle, 30f64.to_radians()), "{ucs:?}");
}

#[test]
fn ucs_by_entity_view_previous_world_rotate_and_names() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let common = d.new_common();
    d.add(
        &model,
        common,
        EntityKind::Line(Line {
            start: [5.0, 5.0],
            end: [5.0, 15.0],
        }),
    );
    let mut line = CommandLine::new(Registry::standard());
    // By an entity: the line's end nearer the point, its x axis toward
    // the other end.
    type_all(&mut line, &mut d, &model, &["ucs", "e", "5,14"]);
    let ucs = d.ucs(&UcsPlace::Model);
    assert!(near(ucs.origin, [5.0, 15.0]) && near_angle(ucs.angle, -FRAC_PI_2));
    // Nothing near in an empty space: refused.
    let mut empty = Drafting::new();
    give(&mut line, &mut empty, &model, text("ucs"));
    give(&mut line, &mut empty, &model, text("entity"));
    let message = give(&mut line, &mut empty, &model, text("1,1")).unwrap();
    assert!(message.contains("no entity"));
    give(&mut line, &mut empty, &model, Input::Cancel);

    // Rotate: the axes turned by the angle typed.
    type_all(&mut line, &mut d, &model, &["ucs", "r", "30"]);
    let turned = d.ucs(&UcsPlace::Model);
    assert!(near(turned.origin, [5.0, 15.0]));
    assert!(near_angle(turned.angle, (-60f64).to_radians()));
    // View: the origin kept, the view's (the world's) direction.
    type_all(&mut line, &mut d, &model, &["ucs", "v"]);
    let view = d.ucs(&UcsPlace::Model);
    assert!(near(view.origin, [5.0, 15.0]) && near_angle(view.angle, 0.0));
    // Previous, twice: back through Rotate to the entity's.
    type_all(&mut line, &mut d, &model, &["ucs", "p"]);
    assert!(d.ucs(&UcsPlace::Model).same_as(&turned));
    type_all(&mut line, &mut d, &model, &["ucs", "p"]);
    assert!(d.ucs(&UcsPlace::Model).same_as(&ucs));

    // Named: saved under a name, the world, restored by its name.
    type_all(&mut line, &mut d, &model, &["ucs", "n", "s", "Wall A"]);
    assert_eq!(d.header.ucs.current_set(&UcsPlace::Model).name, "Wall A");
    assert!(d.named_ucs("wall a").unwrap().ucs.same_as(&ucs));
    type_all(&mut line, &mut d, &model, &["ucs", "w"]);
    assert!(d.ucs(&UcsPlace::Model).is_world());
    give(&mut line, &mut d, &model, text("ucs"));
    give(&mut line, &mut d, &model, text("named"));
    let r = line.input(&mut d, &model, text("restore"));
    let options = r.prompt.unwrap().options;
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].name, "Wall A");
    give(
        &mut line,
        &mut d,
        &model,
        Input::Option {
            id: options[0].id.clone(),
        },
    );
    assert!(d.ucs(&UcsPlace::Model).same_as(&ucs));
    // Deleted: the UCS stays, unnamed; restoring it is refused.
    type_all(&mut line, &mut d, &model, &["ucs", "n", "d", "WALL A"]);
    assert!(d.named_ucs("Wall A").is_none());
    assert!(d.header.ucs.current_set(&UcsPlace::Model).name.is_empty());
    assert!(d.ucs(&UcsPlace::Model).same_as(&ucs));
    give(&mut line, &mut d, &model, text("ucs"));
    give(&mut line, &mut d, &model, text("n"));
    give(&mut line, &mut d, &model, text("r"));
    let message = give(&mut line, &mut d, &model, text("Wall A")).unwrap();
    assert_eq!(message, "There is no UCS named “Wall A”.");
    // A name DXF does not take.
    give(&mut line, &mut d, &model, Input::Cancel);
    give(&mut line, &mut d, &model, text("ucs"));
    give(&mut line, &mut d, &model, text("n"));
    give(&mut line, &mut d, &model, text("s"));
    let message = give(&mut line, &mut d, &model, text("a/b")).unwrap();
    assert!(message.contains("cannot have “/”"));
    give(&mut line, &mut d, &model, Input::Cancel);
    // Previous with nothing before: refused.
    let mut fresh = Drafting::new();
    give(&mut line, &mut fresh, &model, text("ucs"));
    let message = give(&mut line, &mut fresh, &model, text("p")).unwrap();
    assert!(message.contains("no earlier UCS"));
}

#[test]
fn ortho_and_polar_follow_a_turned_ucs() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    type_all(&mut line, &mut d, &model, &["ucs", "5,5", "@10<30"]);
    let ucs = d.ucs(&UcsPlace::Model);
    assert!(near_angle(ucs.angle, 30f64.to_radians()));
    let settings = SnapSettings {
        object_snaps: false,
        tracking: false,
        ortho: true,
        ..SnapSettings::default()
    };
    let ask = SnapAsk {
        cursor: [10.0, 3.0],
        aperture: 0.5,
        base: Some([0.0, 0.0]),
        only: None,
        acquired: &[],
        ucs,
        settings: &settings,
    };
    let r = snap(&d.model, &ask);
    assert_eq!(r.guide, Some(Guide::Ortho));
    let x = ucs.x_axis();
    let along = 10.0 * x[0] + 3.0 * x[1];
    assert!(near(r.point, [along * x[0], along * x[1]]), "{r:?}");
}

#[test]
fn a_viewport_and_a_paper_space_have_their_own_ucs() {
    let mut d = Drafting::new();
    d.papers
        .insert("P1".to_string(), crate::store::Store::new());
    let model = SpaceId::Model;
    let paper = SpaceId::Paper("P1".to_string());
    let mut line = CommandLine::new(Registry::standard());
    line.set_viewport(Some(3));
    type_all(&mut line, &mut d, &model, &["ucs", "10,0", ""]);
    assert!(near(d.ucs(&UcsPlace::Viewport(3)).origin, [10.0, 0.0]));
    assert!(d.ucs(&UcsPlace::Model).is_world());
    // A line typed in the viewport is drawn in the model space, in its UCS.
    type_all(&mut line, &mut d, &model, &["line", "0,0", "1,0", ""]);
    assert_eq!(last_line(&d), ([10.0, 0.0], [11.0, 0.0]));
    // A paper space has no viewport: its own UCS.
    type_all(&mut line, &mut d, &paper, &["ucs", "0,20", ""]);
    assert!(near(
        d.ucs(&UcsPlace::Paper("P1".to_string())).origin,
        [0.0, 20.0]
    ));
    line.set_viewport(None);
    assert!(d.ucs(&UcsPlace::Model).is_world());
}

#[test]
fn the_ucs_icon_is_shown_or_not_at_the_origin_or_in_the_corner() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    assert_eq!(d.header.ucs.icon, UcsIcon::default());
    type_all(&mut line, &mut d, &model, &["ucsicon", "off"]);
    assert!(!d.header.ucs.icon.shown);
    type_all(&mut line, &mut d, &model, &["ucs_icon", "corner"]);
    assert!(!d.header.ucs.icon.at_origin);
    // Transparent: during a line, which goes on.
    type_all(
        &mut line,
        &mut d,
        &model,
        &["line", "0,0", "'ucs_icon", "on", "5,0", ""],
    );
    assert!(d.header.ucs.icon.shown);
    assert_eq!(last_line(&d), ([0.0, 0.0], [5.0, 0.0]));
}
