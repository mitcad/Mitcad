// SPDX-License-Identifier: MIT
//! Regions (mitcad#5218): Boundary as polylines and regions with an
//! island, a point outside refused, Region of each closed kind and of a
//! loop of lines, Union, Subtract and Intersect (touching, overlapping,
//! with a hole, an empty result), a region moved, scaled, mirrored,
//! exploded and measured, a file's region read (the text form and a newer
//! file's data storage) and drawn, a made region written and read back.

use std::f64::consts::{PI, TAU};

use mitcad_asm::asm::{AsmFile, Token};
use mitcad_geom2d::geometry::P2;

use super::sat::{self, body_groups, loops_of_body, loops_of_text, mask, sat_text};
use super::*;
use crate::command::{CommandLine, Input, Registry};
use crate::dxf::{DxfVersion, WriteOptions, in_version, read, write};
use crate::entity::{Circle, Ellipse, Line, Spline};
use crate::inquiry::{entity_area, list_report};
use crate::outline::Outline;
use crate::raw::RawGroup;
use crate::transform::Similarity;

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let common = d.new_common();
    d.add(&SpaceId::Model, common, kind).unwrap()
}

fn line(a: P2, b: P2) -> EntityKind {
    EntityKind::Line(Line { start: a, end: b })
}

fn circle(center: P2, radius: f64) -> EntityKind {
    EntityKind::Circle(Circle { center, radius })
}

fn vertex(at: P2, bulge: f64) -> Vertex {
    Vertex {
        at,
        bulge,
        start_width: 0.0,
        end_width: 0.0,
    }
}

fn square_polyline(min: P2, size: f64) -> EntityKind {
    EntityKind::Polyline(Polyline {
        vertices: vec![
            vertex(min, 0.0),
            vertex([min[0] + size, min[1]], 0.0),
            vertex([min[0] + size, min[1] + size], 0.0),
            vertex([min[0], min[1] + size], 0.0),
        ],
        closed: true,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    })
}

/// A region's loop of a rectangle, counter-clockwise.
fn rectangle(min: P2, max: P2) -> RegionLoop {
    let corners = [min, [max[0], min[1]], max, [min[0], max[1]]];
    RegionLoop {
        edges: (0..4)
            .map(|i| HatchEdge::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect(),
    }
}

/// A region's loop of a circle, counter-clockwise.
fn round(center: P2, radius: f64) -> RegionLoop {
    RegionLoop {
        edges: vec![HatchEdge::Arc {
            center,
            radius,
            start_angle: 0.0,
            end_angle: TAU,
            ccw: true,
        }],
    }
}

fn region(loops: Vec<RegionLoop>) -> Region {
    Region::of_loops(loops)
}

fn region_of(d: &Drafting, h: Handle) -> Region {
    match &d.model.get(h).expect("the entity").kind {
        EntityKind::Region(r) => r.clone(),
        other => panic!("not a region: {other:?}"),
    }
}

/// A frame of four lines (0..100 by 0..60) with a circle (r 10) in it.
fn frame_with_an_island() -> Drafting {
    let mut d = Drafting::new();
    add(&mut d, line([0.0, 0.0], [100.0, 0.0]));
    add(&mut d, line([100.0, 0.0], [100.0, 60.0]));
    add(&mut d, line([100.0, 60.0], [0.0, 60.0]));
    add(&mut d, line([0.0, 60.0], [0.0, 0.0]));
    add(&mut d, circle([50.0, 30.0], 10.0));
    d
}

fn areas(d: &Drafting, handles: &[Handle]) -> Vec<f64> {
    let mut out: Vec<f64> = handles
        .iter()
        .map(|h| entity_area(d.model.get(*h).unwrap()).unwrap().area)
        .collect();
    out.sort_by(f64::total_cmp);
    out
}

#[test]
fn boundary_makes_closed_polylines_of_the_area_and_its_island() {
    let mut d = frame_with_an_island();
    let before = d.model.len();
    let made = boundary_at(
        &mut d,
        &SpaceId::Model,
        [10.0, 10.0],
        BoundaryObject::Polyline,
        true,
    )
    .unwrap();
    assert_eq!(made.len(), 2);
    assert_eq!(d.model.len(), before + 2, "the frame and circle stay");
    for h in &made {
        let EntityKind::Polyline(p) = &d.model.get(*h).unwrap().kind else {
            panic!("a polyline");
        };
        assert!(p.closed);
    }
    let a = areas(&d, &made);
    assert!(close(a[0], PI * 100.0, 1e-6), "{a:?}");
    assert!(close(a[1], 6000.0, 1e-6), "{a:?}");
    // The circle as two half-turn arcs by their bulges.
    let island = made
        .iter()
        .find_map(|h| match &d.model.get(*h).unwrap().kind {
            EntityKind::Polyline(p) if p.vertices.len() == 2 => Some(p.clone()),
            _ => None,
        })
        .expect("the island's polyline");
    assert!(
        island
            .vertices
            .iter()
            .all(|v| close(v.bulge.abs(), 1.0, 1e-9))
    );
    // The made objects take the current layer.
    let layer = d.tables.current_layer;
    assert!(
        made.iter()
            .all(|h| d.model.get(*h).unwrap().common.layer == layer)
    );
    // Without island detection: the outer loop alone.
    let alone = boundary_at(
        &mut d,
        &SpaceId::Model,
        [10.0, 10.0],
        BoundaryObject::Polyline,
        false,
    );
    // The polylines made first close the area now too: the smallest area
    // around the point is found again, without its island.
    assert_eq!(alone.unwrap().len(), 1);
}

#[test]
fn boundary_makes_regions_of_the_area_and_its_island() {
    let mut d = frame_with_an_island();
    let made = boundary_at(
        &mut d,
        &SpaceId::Model,
        [10.0, 10.0],
        BoundaryObject::Region,
        true,
    )
    .unwrap();
    assert_eq!(made.len(), 2);
    let a = areas(&d, &made);
    assert!(close(a[0], PI * 100.0, 1e-6), "{a:?}");
    assert!(close(a[1], 6000.0, 1e-6), "{a:?}");
    for h in &made {
        let r = region_of(&d, *h);
        assert_eq!(r.loops.len(), 1);
        assert!(loop_area(&r.loops[0]) > 0.0, "counter-clockwise");
        assert!(r.body.is_empty(), "made in MitCad: its body is written");
    }
}

#[test]
fn boundary_of_a_point_outside_every_closed_area_is_refused_in_words() {
    let mut d = frame_with_an_island();
    let before = d.model.len();
    let why = boundary_at(
        &mut d,
        &SpaceId::Model,
        [200.0, 200.0],
        BoundaryObject::Polyline,
        true,
    )
    .unwrap_err();
    assert_eq!(why, NOT_CLOSED);
    assert!(!why.chars().any(|c| c.is_ascii_digit()), "{why}");
    assert_eq!(d.model.len(), before);
}

#[test]
fn boundary_runs_on_the_command_line_with_its_options() {
    let mut d = frame_with_an_island();
    let mut cl = CommandLine::new(Registry::standard());
    let text = |t: &str| Input::Text {
        text: t.to_string(),
        cursor: None,
    };
    let r = cl.input(&mut d, &SpaceId::Model, text("bo"));
    assert_eq!(r.command.as_deref(), Some("boundary"));
    assert_eq!(r.prompt.unwrap().prompt, "Pick an internal point");
    cl.input(&mut d, &SpaceId::Model, text("o"));
    cl.input(&mut d, &SpaceId::Model, text("region"));
    let r = cl.input(&mut d, &SpaceId::Model, Input::Point { at: [10.0, 10.0] });
    assert_eq!(r.message.as_deref(), Some("Boundary made 2 regions."));
    let r = cl.input(&mut d, &SpaceId::Model, Input::Point { at: [500.0, 500.0] });
    assert_eq!(r.message.as_deref(), Some(NOT_CLOSED));
    let r = cl.input(&mut d, &SpaceId::Model, Input::Enter);
    assert!(r.ended.is_some());
    assert!(r.before.is_some(), "one undo step");
    let regions = d
        .model
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Region(_)))
        .count();
    assert_eq!(regions, 2);
}

#[test]
fn region_takes_each_closed_kind_and_a_loop_of_lines() {
    let mut d = Drafting::new();
    let c = add(&mut d, circle([0.0, 0.0], 10.0));
    let p = add(&mut d, square_polyline([100.0, 0.0], 10.0));
    let e = add(
        &mut d,
        EntityKind::Ellipse(Ellipse {
            center: [200.0, 0.0],
            major_axis: [20.0, 0.0],
            ratio: 0.5,
            start: 0.0,
            end: TAU,
        }),
    );
    // A closed spline of degree 1: a triangle of area 50.
    let s = add(
        &mut d,
        EntityKind::Spline(Spline {
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 2.0, 3.0, 3.0],
            control: vec![[300.0, 0.0], [310.0, 0.0], [300.0, 10.0], [300.0, 0.0]],
            weights: Vec::new(),
            fit: Vec::new(),
            closed: false,
            periodic: false,
            ..Spline::default()
        }),
    );
    // A square of four lines, one of them drawn the other way round.
    let lines = [
        add(&mut d, line([400.0, 0.0], [410.0, 0.0])),
        add(&mut d, line([410.0, 10.0], [410.0, 0.0])),
        add(&mut d, line([410.0, 10.0], [400.0, 10.0])),
        add(&mut d, line([400.0, 10.0], [400.0, 0.0])),
    ];
    let stray = add(&mut d, line([500.0, 0.0], [510.0, 0.0]));
    let mut handles = vec![c, p, e, s, stray];
    handles.extend(lines);
    let made = make_regions(&mut d, &SpaceId::Model, &handles).unwrap();
    assert_eq!(made.regions.len(), 5);
    assert_eq!(made.not_closed, 1, "the stray line");
    assert_eq!(made.erased.len(), 8);
    for h in made.erased.iter().chain([&c, &p, &e, &s]) {
        assert!(d.model.get(*h).is_none(), "erased");
    }
    assert!(d.model.get(stray).is_some(), "kept");
    let a = areas(&d, &made.regions);
    let expected = [50.0, 100.0, 100.0, PI * 100.0, PI * 200.0];
    for (got, want) in a.iter().zip(expected) {
        assert!(close(*got, want, 1e-6), "{a:?}");
    }
    for h in &made.regions {
        assert!(loop_area(&region_of(&d, *h).loops[0]) > 0.0);
    }
    // Nothing closed: refused, nothing changed.
    let before = d.model.len();
    assert_eq!(
        make_regions(&mut d, &SpaceId::Model, &[stray]).unwrap_err(),
        NO_LOOP
    );
    assert_eq!(d.model.len(), before);
}

#[test]
fn union_subtract_and_intersect_of_overlapping_regions() {
    let a = region(vec![rectangle([0.0, 0.0], [10.0, 10.0])]);
    let b = region(vec![rectangle([5.0, 0.0], [15.0, 10.0])]);
    let union = region(combine(RegionOp::Union, &[&a, &b], &[]).unwrap());
    assert!(close(union.area(), 150.0, 1e-9));
    assert_eq!(union.loops.len(), 1);
    assert!(close(union.perimeter(), 50.0, 1e-9));
    let cut = region(combine(RegionOp::Subtract, &[&a], &[&b]).unwrap());
    assert!(close(cut.area(), 50.0, 1e-9));
    let common = region(combine(RegionOp::Intersect, &[&a, &b], &[]).unwrap());
    assert!(close(common.area(), 50.0, 1e-9));
    assert!(common.contains([7.5, 5.0]));
    assert!(!common.contains([2.5, 5.0]));
}

#[test]
fn regions_touching_along_an_edge_unite_and_have_no_area_in_common() {
    let a = region(vec![rectangle([0.0, 0.0], [10.0, 10.0])]);
    let b = region(vec![rectangle([10.0, 0.0], [20.0, 10.0])]);
    let union = region(combine(RegionOp::Union, &[&a, &b], &[]).unwrap());
    assert_eq!(union.loops.len(), 1, "one loop around both");
    assert!(close(union.area(), 200.0, 1e-9));
    assert!(
        close(union.perimeter(), 60.0, 1e-9),
        "the edge they share is gone"
    );
    let why = combine(RegionOp::Intersect, &[&a, &b], &[]).unwrap_err();
    assert_eq!(why, "The regions have no area in common: nothing is left.");
    // A region taken away from itself leaves nothing.
    let why = combine(RegionOp::Subtract, &[&a], &[&a.clone()]).unwrap_err();
    assert!(why.starts_with("Nothing is left"), "{why}");
}

#[test]
fn disjoint_regions_have_an_empty_intersection_and_unite_into_one() {
    let a = region(vec![rectangle([0.0, 0.0], [10.0, 10.0])]);
    let b = region(vec![rectangle([20.0, 0.0], [30.0, 10.0])]);
    assert!(combine(RegionOp::Intersect, &[&a, &b], &[]).is_err());
    let union = region(combine(RegionOp::Union, &[&a, &b], &[]).unwrap());
    assert_eq!(union.loops.len(), 2);
    assert!(close(union.area(), 200.0, 1e-9));
}

#[test]
fn subtracting_a_circle_inside_leaves_a_hole() {
    let mut d = Drafting::new();
    let plate = add(
        &mut d,
        EntityKind::Region(region(vec![rectangle([0.0, 0.0], [30.0, 30.0])])),
    );
    let hole = add(
        &mut d,
        EntityKind::Region(region(vec![round([15.0, 15.0], 5.0)])),
    );
    let result = region_boolean(
        &mut d,
        &SpaceId::Model,
        RegionOp::Subtract,
        &[plate],
        &[hole],
    )
    .unwrap();
    assert_eq!(result, plate, "the region subtracted from takes the result");
    assert!(d.model.get(hole).is_none(), "the one taken away is erased");
    let r = region_of(&d, plate);
    assert_eq!(r.loops.len(), 2);
    let signs: Vec<bool> = r.loops.iter().map(|l| loop_area(l) > 0.0).collect();
    assert!(
        signs.contains(&true) && signs.contains(&false),
        "an outer loop and a hole"
    );
    assert!(close(r.area(), 900.0 - 25.0 * PI, 1e-6), "{}", r.area());
    assert!(!r.contains([15.0, 15.0]));
    assert!(r.contains([2.0, 2.0]));
    // Another entity is refused, nothing changed.
    let l = add(&mut d, line([0.0, 0.0], [1.0, 1.0]));
    let why =
        region_boolean(&mut d, &SpaceId::Model, RegionOp::Union, &[plate, l], &[]).unwrap_err();
    assert_eq!(why, format!("{ONLY_REGIONS}."));
    assert!(d.model.get(l).is_some());
}

#[test]
fn subtract_runs_on_the_command_line_in_two_selections() {
    let mut d = Drafting::new();
    let plate = add(
        &mut d,
        EntityKind::Region(region(vec![rectangle([0.0, 0.0], [30.0, 30.0])])),
    );
    let hole = add(
        &mut d,
        EntityKind::Region(region(vec![round([15.0, 15.0], 5.0)])),
    );
    let mut cl = CommandLine::new(Registry::standard());
    let r = cl.input(
        &mut d,
        &SpaceId::Model,
        Input::Text {
            text: "su".to_string(),
            cursor: None,
        },
    );
    assert_eq!(r.prompt.unwrap().prompt, "Select regions to subtract from");
    let r = cl.input(
        &mut d,
        &SpaceId::Model,
        Input::Selection {
            handles: vec![plate],
        },
    );
    assert_eq!(r.prompt.unwrap().prompt, "Select regions to subtract");
    let r = cl.input(
        &mut d,
        &SpaceId::Model,
        Input::Selection {
            handles: vec![hole],
        },
    );
    assert!(r.message.is_none(), "{:?}", r.message);
    assert!(r.before.is_some(), "one undo step");
    assert!(close(region_of(&d, plate).area(), 900.0 - 25.0 * PI, 1e-6));
}

#[test]
fn a_region_moves_scales_mirrors_and_is_measured() {
    let mut d = Drafting::new();
    let h = add(
        &mut d,
        EntityKind::Region(region(vec![rectangle([0.0, 0.0], [20.0, 10.0]), {
            let mut l = round([10.0, 5.0], 2.0);
            reverse_loop(&mut l);
            l
        }])),
    );
    let mut e = (**d.model.get(h).unwrap()).clone();
    let area = 200.0 - 4.0 * PI;
    assert!(close(region_of(&d, h).area(), area, 1e-9));
    assert!(
        e.kind
            .refuses(&Similarity::translation([1.0, 0.0]))
            .is_none()
    );
    assert!(e.transform(&Similarity::translation([5.0, 5.0]), false));
    assert!(e.transform(&Similarity::scaling([0.0, 0.0], 2.0), false));
    let mirror = Similarity::mirror([0.0, 0.0], [0.0, 1.0]).unwrap();
    assert!(e.transform(&mirror, false));
    let EntityKind::Region(r) = &e.kind else {
        panic!("a region");
    };
    assert!(close(r.area(), 4.0 * area, 1e-6), "{}", r.area());
    assert!(
        r.loops.iter().any(|l| loop_area(l) > 0.0),
        "the outer loop still runs counter-clockwise"
    );
    assert!(r.contains([-40.0, 25.0]), "moved, scaled and mirrored");
    // Area and List: its area and perimeter.
    let enclosed = entity_area(&e).unwrap();
    assert!(close(enclosed.area, 4.0 * area, 1e-6));
    // Twice the rectangle's 60 and the circle's 2 TAU.
    let perimeter = 2.0 * (60.0 + TAU * 2.0);
    assert!(
        close(enclosed.perimeter, perimeter, 1e-6),
        "{}",
        enclosed.perimeter
    );
    let report = list_report([&e], &d.tables, d.units());
    let rows = &report.groups[0].rows;
    assert!(rows.iter().any(|r| r.key == "area"));
    assert!(rows.iter().any(|r| r.key == "perimeter"));
}

#[test]
fn a_region_is_exploded_into_its_loops_curves() {
    let mut d = Drafting::new();
    let h = add(
        &mut d,
        EntityKind::Region(region(vec![rectangle([0.0, 0.0], [20.0, 10.0]), {
            let mut l = round([10.0, 5.0], 2.0);
            reverse_loop(&mut l);
            l
        }])),
    );
    let mut cl = CommandLine::new(Registry::standard());
    cl.input(
        &mut d,
        &SpaceId::Model,
        Input::Text {
            text: "x".to_string(),
            cursor: None,
        },
    );
    let r = cl.input(
        &mut d,
        &SpaceId::Model,
        Input::Selection { handles: vec![h] },
    );
    assert!(r.message.is_none(), "{:?}", r.message);
    assert!(d.model.get(h).is_none());
    let lines = d
        .model
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Line(_)))
        .count();
    let circles = d
        .model
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Circle(_)))
        .count();
    assert_eq!((lines, circles), (4, 1));
}

/// A triangle (0,0), (10,0), (0,10) in the text form of version 400 as
/// written here by hand: its face reversed on a plane facing up, so that
/// its loop runs clockwise seen from above.
const TRIANGLE_400: &str = "400 0 1 0\n\
    4 Test 7 ASM 4.0 4 date\n\
    1 9.9999999999999995e-07 1e-10\n\
    body $-1 $1 $-1 $-1 #\n\
    lump $-1 $-1 $2 $0 #\n\
    shell $-1 $-1 $-1 $3 $-1 $1 #\n\
    face $-1 $-1 $4 $2 $-1 $5 reversed double out #\n\
    loop $-1 $-1 $6 $3 #\n\
    plane-surface $-1 0 0 0 0 0 1 1 0 0 forward_v I I I I #\n\
    coedge $-1 $7 $8 $-1 $9 forward $4 $-1 #\n\
    coedge $-1 $8 $6 $-1 $10 forward $4 $-1 #\n\
    coedge $-1 $6 $7 $-1 $11 forward $4 $-1 #\n\
    edge $-1 $12 $14 $6 $18 forward #\n\
    edge $-1 $14 $13 $7 $19 forward #\n\
    edge $-1 $13 $12 $8 $20 forward #\n\
    vertex $-1 $9 $15 #\n\
    vertex $-1 $10 $16 #\n\
    vertex $-1 $9 $17 #\n\
    point $-1 0 0 0 #\n\
    point $-1 10 0 0 #\n\
    point $-1 0 10 0 #\n\
    straight-curve $-1 0 0 0 0 1 0 I I #\n\
    straight-curve $-1 0 10 0 0.7071067811865476 -0.7071067811865476 0 I I #\n\
    straight-curve $-1 10 0 0 -1 0 0 I I #\n";

/// The groups of a body's text as a file stores it.
fn stored(text: &str) -> Vec<RawGroup> {
    let mut out = vec![
        RawGroup::new(100, "AcDbModelerGeometry"),
        RawGroup::new(70, "1"),
    ];
    for line in text.lines() {
        out.push(RawGroup::new(1, mask(line).replace('^', "^ ")));
    }
    out
}

/// A DXF file of groups.
fn dxf_of(groups: &[(i32, String)]) -> Vec<u8> {
    let mut out = String::new();
    for (code, value) in groups {
        out.push_str(&format!("{code}\n{value}\n"));
    }
    out.into_bytes()
}

fn g(code: i32, value: &str) -> (i32, String) {
    (code, value.to_string())
}

#[test]
fn the_text_form_reads_into_a_counter_clockwise_loop() {
    let loops = loops_of_text(TRIANGLE_400);
    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].edges.len(), 3);
    assert!(close(loop_area(&loops[0]), 50.0, 1e-9));
    // Masked, with the caret of its `A`.
    let groups = stored(TRIANGLE_400);
    assert!(groups.iter().any(|g| g.1.contains("^ ")));
    assert_eq!(loops_of_body(&groups), loops);
}

#[test]
fn a_files_region_is_read_and_drawn() {
    let mut groups = vec![
        g(0, "SECTION"),
        g(2, "ENTITIES"),
        g(0, "REGION"),
        g(5, "2A"),
        g(100, "AcDbEntity"),
        g(8, "0"),
    ];
    for r in stored(TRIANGLE_400) {
        groups.push((r.0, r.1));
    }
    groups.extend([g(0, "ENDSEC"), g(0, "EOF")]);
    let read = read(&dxf_of(&groups)).unwrap();
    let d = &read.drafting;
    let e = d.model.iter().next().expect("the region");
    let EntityKind::Region(r) = &e.kind else {
        panic!("a region");
    };
    assert!(close(r.area(), 50.0, 1e-9));
    assert!(matches!(e.kind.outline(), Outline::Curves { .. }));
    // Picked on its edge.
    let picked = d.model.pick([5.0, 0.0], 0.01).expect("picked");
    assert_eq!(picked.handle, e.handle);
    // Its body as the file had it is written back as it was where the
    // version keeps bodies in the entity (up to R2010).
    let options = WriteOptions {
        version: Some(DxfVersion::R2010),
        ..WriteOptions::default()
    };
    let text = write(d, &options);
    assert!(text.contains(&stored(TRIANGLE_400)[3].1));
    // The file names no version, so by default it is written as R2013
    // (`NEW_VERSION`): there the text form does not belong in the entity,
    // the body is written from its loops into the data storage section
    // (mitcad#5251, mitcad#5369).
    let text = write(d, &WriteOptions::default());
    assert!(text.contains("\nREGION\n"));
    assert!(!text.contains(&stored(TRIANGLE_400)[3].1));
    assert!(text.contains("ACDSDATA"));
    assert!(text.contains("  0\nACDSRECORD\n"));
}

#[test]
fn a_newer_files_region_is_read_from_its_data_storage() {
    let binary = mitcad_asm::asm::text::to_binary(TRIANGLE_400.as_bytes()).unwrap();
    let hex: String = binary.iter().map(|b| format!("{b:02X}")).collect();
    let mut groups = vec![
        g(0, "SECTION"),
        g(2, "ENTITIES"),
        g(0, "REGION"),
        g(5, "2A"),
        g(100, "AcDbEntity"),
        g(8, "0"),
        g(100, "AcDbModelerGeometry"),
        g(290, "1"),
        g(2, "{3f0c6a52-91d7-084e-a35b-7c21e9f4d860}"),
        g(0, "ENDSEC"),
        g(0, "SECTION"),
        g(2, "ACDSDATA"),
        g(0, "ACDSRECORD"),
        g(90, "0"),
        g(2, "AcDbDs::ID"),
        g(280, "10"),
        g(320, "2A"),
        g(2, "ASM_Data"),
        g(280, "15"),
        g(94, &binary.len().to_string()),
    ];
    for chunk in hex.as_bytes().chunks(254) {
        groups.push(g(310, std::str::from_utf8(chunk).unwrap()));
    }
    groups.extend([g(0, "ENDSEC"), g(0, "EOF")]);
    let read = read(&dxf_of(&groups)).unwrap();
    let e = read.drafting.model.iter().next().expect("the region");
    let EntityKind::Region(r) = &e.kind else {
        panic!("a region");
    };
    assert!(close(r.area(), 50.0, 1e-9));
}

#[test]
fn a_body_that_does_not_read_stays_as_stored_and_draws_nothing() {
    let body = vec![
        RawGroup::new(100, "AcDbModelerGeometry"),
        RawGroup::new(70, "1"),
        RawGroup::new(1, "body line"),
    ];
    let r = Region::of_file(body.clone(), None);
    assert!(r.loops.is_empty());
    assert_eq!(r.body, body);
    assert!(matches!(
        EntityKind::Region(r.clone()).outline(),
        Outline::Nothing
    ));
    assert!(
        EntityKind::Region(r)
            .refuses(&Similarity::translation([1.0, 0.0]))
            .is_some()
    );
}

#[test]
fn a_made_region_is_written_with_its_body_and_read_back() {
    let loops = vec![rectangle([0.0, 0.0], [30.0, 20.0]), {
        let mut l = round([10.0, 10.0], 4.0);
        reverse_loop(&mut l);
        l
    }];
    let made = region(loops.clone());
    // The text form, read back by the same reader as a file's.
    let text = sat_text(&loops).unwrap();
    // The header counts the records (mitcad#5369): a body, its placement,
    // a lump, shell, face and plane, two loops and five per edge (4 + 1).
    assert!(text.starts_with("400 33 1 0\n"), "{text}");
    assert!(!text.contains('A'), "nothing a caret stands for");
    let back = loops_of_text(&text);
    assert_eq!(back.len(), 2);
    assert!(close(region(back).area(), made.area(), 1e-9));
    // In a drawing written as R2000: the entity's body, read back.
    let mut d = Drafting::new();
    add(&mut d, EntityKind::Region(made.clone()));
    for version in [DxfVersion::R2000, DxfVersion::R2010] {
        let options = WriteOptions {
            version: Some(version),
            ..WriteOptions::default()
        };
        let written = write(&d, &options);
        assert!(written.contains("AcDbModelerGeometry"));
        let read = read(written.as_bytes()).unwrap();
        let e = read
            .drafting
            .model
            .iter()
            .find(|e| matches!(e.kind, EntityKind::Region(_)))
            .expect("the region read back");
        let EntityKind::Region(r) = &e.kind else {
            unreachable!()
        };
        assert_eq!(r.loops.len(), 2, "{version:?}");
        assert!(close(r.area(), made.area(), 1e-9), "{version:?}");
    }
    // A file of R2013 or later keeps bodies in its data storage section,
    // which MitCad writes (mitcad#5251, mitcad#5369): the region is not
    // left out.
    let (_, left) = in_version(&d, DxfVersion::R2018.code());
    assert_eq!(left.regions, 0);
    assert!(left.notes(DxfVersion::R2018.code()).is_empty());
    let written = write(
        &d,
        &WriteOptions {
            version: Some(DxfVersion::R2018),
            ..WriteOptions::default()
        },
    );
    assert!(written.contains("\nREGION\n"));
    assert!(written.contains("\nACDSDATA\n"));
    assert!(written.contains("  0\nACDSRECORD\n"));
    // A region with no shape at all has nothing to write: left out, and
    // said so.
    let mut empty = Drafting::new();
    add(&mut empty, EntityKind::Region(region(Vec::new())));
    let (_, left) = in_version(&empty, DxfVersion::R2018.code());
    assert_eq!(left.regions, 1);
    assert_eq!(
        left.notes(DxfVersion::R2018.code()),
        vec!["1 region without a shape left out".to_string()]
    );
}

#[test]
fn the_written_body_has_ellipses_and_long_splines_with_no_line_cut() {
    let ellipse = RegionLoop {
        edges: vec![HatchEdge::Ellipse {
            center: [0.0, 0.0],
            major_axis: [20.0, 0.0],
            ratio: 0.5,
            start: 0.0,
            end: TAU,
            ccw: true,
        }],
    };
    // A closed cubic spline of many control points: a long record.
    let control: Vec<P2> = (0..40)
        .map(|i| {
            let a = TAU * f64::from(i) / 39.0;
            [100.0 + 10.0 * a.cos(), 10.0 * a.sin()]
        })
        .collect();
    let mut knots = vec![0.0; 4];
    knots.extend((1..37).map(f64::from));
    knots.extend([37.0; 4]);
    let spline = RegionLoop {
        edges: vec![HatchEdge::Spline {
            degree: 3,
            knots,
            control,
            weights: Vec::new(),
        }],
    };
    let loops = vec![ellipse, spline];
    // The exact spline's data ends as a version-400 exact curve's: the safe
    // interval and the three discontinuity counts after the parameter
    // curves (mitcad#5369), then an empty interval (mitcad#6446).
    let text = sat_text(&loops).unwrap();
    assert!(
        text.contains(
            "\n0\nnull_surface\nnull_surface\nnullbs\nnullbs\nI I\n0\n0\n0\nF 1 F 0 } I I #\n"
        ),
        "{text}"
    );
    // The long record goes over many lines, none cut into groups 3
    // (mitcad#6387).
    let groups = body_groups(&loops);
    assert!(groups[2..].iter().all(|g| g.0 == 1), "no line cut");
    assert!(groups.iter().all(|g| g.1.len() <= 255));
    let back = loops_of_body(&groups);
    assert_eq!(back.len(), 2);
    let want: f64 = loops.iter().map(loop_area).sum();
    let got: f64 = back.iter().map(loop_area).sum();
    assert!(close(got, want, 1e-6), "{got} {want}");
    assert!(matches!(back[0].edges[0], HatchEdge::Ellipse { .. }));
    assert!(matches!(back[1].edges[0], HatchEdge::Spline { .. }));
    // Region's saved form loads with its loops.
    let json = serde_json::to_string(&region(back.clone())).unwrap();
    let loaded: Region = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.loops, back);
    let only_body = serde_json::json!({ "body": groups });
    let from_body: Region = serde_json::from_value(only_body).unwrap();
    assert_eq!(from_body.loops.len(), 2);
    let _ = sat::DATA_STORAGE_VERSION;
}

#[test]
fn a_hatch_takes_a_region_as_a_boundary_object() {
    let mut d = Drafting::new();
    let h = add(
        &mut d,
        EntityKind::Region(region(vec![rectangle([0.0, 0.0], [10.0, 10.0])])),
    );
    let loops = crate::hatch::boundary::loops_of(
        &d,
        &SpaceId::Model,
        &[h],
        crate::hatch::boundary::Islands::Normal,
    )
    .unwrap();
    assert_eq!(loops.len(), 1);
}

// --- The strict reader's probe (mitcad#5312) ----------------------------------------

/// A region of each loop combined by a boolean in the model space.
fn combined(
    d: &mut Drafting,
    op: RegionOp,
    keep: Vec<RegionLoop>,
    take: Vec<RegionLoop>,
) -> Handle {
    let mut placed = |loops: Vec<RegionLoop>| -> Vec<Handle> {
        loops
            .into_iter()
            .map(|l| add(d, EntityKind::Region(region(vec![l]))))
            .collect()
    };
    let keep = placed(keep);
    let take = placed(take);
    region_boolean(d, &SpaceId::Model, op, &keep, &take).unwrap()
}

/// Regions made each way, and their handles: by Boundary (an area and its
/// island), by Region (a circle, a closed polyline, an ellipse and a loop
/// of lines) and by each boolean: Union of overlapping rectangles, of
/// disjoint ones (two faces) and of a rectangle and a circle (arcs),
/// Subtract leaving a round hole, a square hole and a notch, Intersect.
fn regions_made_each_way() -> (Drafting, Vec<Handle>) {
    let mut d = frame_with_an_island();
    let mut made = boundary_at(
        &mut d,
        &SpaceId::Model,
        [10.0, 10.0],
        BoundaryObject::Region,
        true,
    )
    .unwrap();
    let closed = vec![
        add(&mut d, circle([130.0, 30.0], 10.0)),
        add(&mut d, square_polyline([150.0, 20.0], 20.0)),
        add(
            &mut d,
            EntityKind::Ellipse(Ellipse {
                center: [200.0, 30.0],
                major_axis: [15.0, 0.0],
                ratio: 0.5,
                start: 0.0,
                end: TAU,
            }),
        ),
        add(&mut d, line([230.0, 20.0], [250.0, 20.0])),
        add(&mut d, line([250.0, 20.0], [250.0, 40.0])),
        add(&mut d, line([250.0, 40.0], [230.0, 40.0])),
        add(&mut d, line([230.0, 40.0], [230.0, 20.0])),
    ];
    made.extend(
        make_regions(&mut d, &SpaceId::Model, &closed)
            .unwrap()
            .regions,
    );
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| rectangle([x0, y0], [x1, y1]);
    made.extend([
        combined(
            &mut d,
            RegionOp::Union,
            vec![
                rect(0.0, 100.0, 20.0, 120.0),
                rect(10.0, 100.0, 30.0, 120.0),
            ],
            Vec::new(),
        ),
        combined(
            &mut d,
            RegionOp::Union,
            vec![
                rect(40.0, 100.0, 50.0, 110.0),
                rect(60.0, 100.0, 70.0, 110.0),
            ],
            Vec::new(),
        ),
        combined(
            &mut d,
            RegionOp::Union,
            vec![rect(80.0, 100.0, 100.0, 120.0), round([100.0, 110.0], 5.0)],
            Vec::new(),
        ),
        combined(
            &mut d,
            RegionOp::Subtract,
            vec![rect(120.0, 100.0, 150.0, 130.0)],
            vec![round([135.0, 115.0], 5.0)],
        ),
        combined(
            &mut d,
            RegionOp::Subtract,
            vec![rect(160.0, 100.0, 190.0, 130.0)],
            vec![rect(170.0, 110.0, 180.0, 120.0)],
        ),
        combined(
            &mut d,
            RegionOp::Subtract,
            vec![rect(200.0, 100.0, 220.0, 120.0)],
            vec![rect(210.0, 110.0, 230.0, 130.0)],
        ),
        combined(
            &mut d,
            RegionOp::Intersect,
            vec![
                rect(240.0, 100.0, 260.0, 120.0),
                rect(250.0, 110.0, 270.0, 130.0),
            ],
            Vec::new(),
        ),
    ]);
    (d, made)
}

/// The regions made by Boundary, Region and each boolean written in R2000
/// and R2010 (the versions that keep a region's body in the entity) and in
/// R2013 and R2018 (the bodies in the data storage section, mitcad#5251,
/// mitcad#5369), read back with their loops and areas; with
/// `MITCAD_DXF_PROBE_DIR` set
/// kept as `5218/<version>/regions.dxf`, named in `5218/manifest.tsv`
/// (file, version and what it holds, mitcad#5193's form), for the strict
/// reader's probe.
#[test]
fn regions_made_each_way_are_written_for_the_strict_reader() {
    let (d, made) = regions_made_each_way();
    assert_eq!(made.len(), 13);
    let holes: usize = made
        .iter()
        .map(|h| {
            region_of(&d, *h)
                .loops
                .iter()
                .filter(|l| loop_area(l) < 0.0)
                .count()
        })
        .sum();
    assert_eq!(holes, 2, "a round and a square hole");
    let probe = std::env::var_os("MITCAD_DXF_PROBE_DIR")
        .map(|dir| std::path::PathBuf::from(dir).join("5218"));
    let mut manifest = String::from("file\tversion\tholds\n");
    // R2013 and R2018 keep the bodies in their data storage section
    // (mitcad#5369).
    for version in [
        DxfVersion::R2000,
        DxfVersion::R2010,
        DxfVersion::R2013,
        DxfVersion::R2018,
    ] {
        let options = WriteOptions {
            version: Some(version),
            ..WriteOptions::default()
        };
        let written = write(&d, &options);
        let read = read(written.as_bytes()).unwrap_or_else(|e| panic!("{version:?}: {e}"));
        for h in &made {
            let (before, after) = (region_of(&d, *h), region_of(&read.drafting, *h));
            assert_eq!(after.loops.len(), before.loops.len(), "{version:?} {h:?}");
            let want = before.area();
            assert!(
                close(after.area(), want, 1e-6 * want.abs().max(1.0)),
                "{version:?} {h:?}: {} {want}",
                after.area()
            );
        }
        let (_, left) = in_version(&d, version.code());
        assert_eq!(left.regions, 0, "{version:?}");
        // From R2013 on each body is a data record of the data storage
        // section (mitcad#5251), one per region.
        // Records of the section, not the schemas' nested `101` ones.
        let records = written.matches("  0\nACDSRECORD\n").count();
        if matches!(version, DxfVersion::R2013 | DxfVersion::R2018) {
            assert_eq!(records, made.len(), "{version:?}");
        } else {
            assert_eq!(records, 0, "{version:?}");
        }
        if let Some(root) = &probe {
            let name = version.name();
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(root.join(name).join("regions.dxf"), &written).unwrap();
            let kept = if sat::keeps_bodies_apart(version.code()) {
                "in the data storage section"
            } else {
                "in the entities"
            };
            manifest.push_str(&format!(
                "{name}/regions.dxf\t{name}\tregions made by Boundary (an area and its island), \
                 by Region (a circle, a closed polyline, an ellipse, a loop of lines) and by \
                 Union, Subtract (a round hole, a square hole, a notch) and Intersect, their \
                 bodies written from their loops {kept}\n"
            ));
        }
    }
    if let Some(root) = &probe {
        std::fs::write(root.join("manifest.tsv"), manifest).unwrap();
    }
}
/// A region's groups in a DXF file's `ENTITIES`: its handle, the active
/// layout's paper space when `paper`, its layer and its body.
fn region_groups(handle: &str, paper: bool, body: &[RawGroup]) -> Vec<(i32, String)> {
    let mut out = vec![g(0, "REGION"), g(5, handle), g(100, "AcDbEntity")];
    if paper {
        out.push(g(67, "1"));
    }
    out.push(g(8, "0"));
    out.extend(body.iter().map(|r| (r.0, r.1.clone())));
    out
}

/// A drawing's region by its handle, in the model space or a paper space.
fn file_region(d: &Drafting, h: Handle) -> Region {
    let e = d
        .model
        .iter()
        .chain(d.papers.values().flat_map(|s| s.iter()))
        .find(|e| e.handle == h)
        .unwrap_or_else(|| panic!("the region {h}"));
    match &e.kind {
        EntityKind::Region(r) => r.clone(),
        other => panic!("{h} is no region: {other:?}"),
    }
}

#[test]
fn regions_whose_body_does_not_read_are_counted_in_the_notes_and_written_back_as_stored() {
    // A damaged body (mitcad#5317): the triangle's text cut off after its
    // face, before the face's loop and surface; and a body that is no
    // body's text at all, in the paper space.
    let cut = TRIANGLE_400.lines().take(7).collect::<Vec<_>>().join("\n");
    let damaged = stored(&cut);
    let garbage = vec![
        RawGroup::new(100, "AcDbModelerGeometry"),
        RawGroup::new(70, "1"),
        RawGroup::new(1, "body line"),
    ];
    let mut groups = vec![g(0, "SECTION"), g(2, "ENTITIES")];
    groups.extend(region_groups("2A", false, &stored(TRIANGLE_400)));
    groups.extend(region_groups("2B", false, &damaged));
    groups.extend(region_groups("2C", true, &garbage));
    groups.extend([g(0, "ENDSEC"), g(0, "EOF")]);
    let first = read(&dxf_of(&groups)).unwrap();
    // The region that reads is not counted; the two that do not are, by
    // their handles, and the note says how many in words, no handles.
    assert_eq!(first.read.get("REGION"), Some(&3));
    assert_eq!(first.unread_regions, vec![Handle(0x2B), Handle(0x2C)]);
    let note = first.unread_regions_note().expect("the note");
    assert_eq!(
        note,
        "2 regions could not be read: they are kept as stored and not drawn"
    );
    assert!(!note.contains("2B") && !note.contains("2C"), "{note}");
    assert!(!file_region(&first.drafting, Handle(0x2A)).loops.is_empty());
    // Each kept as the file has it, drawn as nothing.
    let kept_cut = file_region(&first.drafting, Handle(0x2B));
    assert!(kept_cut.loops.is_empty());
    assert_eq!(kept_cut.body, damaged);
    let kept_garbage = file_region(&first.drafting, Handle(0x2C));
    assert!(kept_garbage.loops.is_empty());
    assert_eq!(kept_garbage.body, garbage);
    assert!(matches!(
        EntityKind::Region(kept_cut).outline(),
        Outline::Nothing
    ));
    // Written back as stored in a version that keeps a body in the entity
    // (R2013 and later do not, mitcad#6171): the damaged body's lines as
    // the file had them, read again into the same regions, counted again.
    let r2010 = WriteOptions {
        version: Some(DxfVersion::R2010),
        ..WriteOptions::default()
    };
    let text = write(&first.drafting, &r2010);
    for line in damaged.iter().filter(|g| g.0 == 1) {
        assert!(text.contains(&format!("\n{}\n", line.1)), "{}", line.1);
    }
    assert!(text.contains("\nbody line\n"));
    let again = read(text.as_bytes()).unwrap();
    let mut handles = again.unread_regions.clone();
    handles.sort();
    assert_eq!(handles, vec![Handle(0x2B), Handle(0x2C)]);
    assert_eq!(file_region(&again.drafting, Handle(0x2B)).body, damaged);
    assert_eq!(file_region(&again.drafting, Handle(0x2C)).body, garbage);
    assert_eq!(again.unread_regions_note().as_deref(), Some(note.as_str()));
    // One region in the singular; none without a note.
    assert_eq!(
        crate::dxf::unread_regions_note(1).as_deref(),
        Some("1 region could not be read: it is kept as stored and not drawn")
    );
    assert_eq!(crate::dxf::unread_regions_note(0), None);
    let fine = read(&dxf_of(&{
        let mut g2 = vec![g(0, "SECTION"), g(2, "ENTITIES")];
        g2.extend(region_groups("2A", false, &stored(TRIANGLE_400)));
        g2.extend([g(0, "ENDSEC"), g(0, "EOF")]);
        g2
    }))
    .unwrap();
    assert!(fine.unread_regions.is_empty());
    assert_eq!(fine.unread_regions_note(), None);
}

// --- The body as a strict reader restores it (mitcad#5369) ----------------------------

/// A 10 by 10 square's body as MitCad writes it, laid out as the bodies of
/// R2000 drawings a strict writer saved: the header's count of the 27
/// records that follow (version 400 has no end marker), the body with an
/// identity placement, then the lump, shell, double-sided face, plane,
/// loop and per edge its coedge, edge, curve, vertex and point.
const SQUARE_WRITTEN: &str = "400 27 1 0\n\
    6 MitCad 10 MitCad 4.0 24 Thu Jan 01 00:00:00 1970\n\
    1 9.9999999999999995e-07 1e-10\n\
    body $-1 $2 $-1 $1 #\n\
    transform $-1 1 0 0 0 1 0 0 0 1 0 0 0 1 no_rotate no_reflect no_shear #\n\
    lump $-1 $-1 $3 $0 #\n\
    shell $-1 $-1 $-1 $4 $-1 $2 #\n\
    face $-1 $-1 $6 $3 $-1 $5 forward double out #\n\
    plane-surface $-1 0 0 0 0 0 1 1 0 0 forward_v I I I I #\n\
    loop $-1 $-1 $7 $4 #\n\
    coedge $-1 $12 $22 $-1 $8 forward $6 $-1 #\n\
    edge $-1 $10 $15 $7 $9 forward #\n\
    straight-curve $-1 0.0 0.0 0 1.0 0.0 0 I I #\n\
    vertex $-1 $8 $11 #\n\
    point $-1 0.0 0.0 0 #\n\
    coedge $-1 $17 $7 $-1 $13 forward $6 $-1 #\n\
    edge $-1 $15 $20 $12 $14 forward #\n\
    straight-curve $-1 10.0 0.0 0 0.0 1.0 0 I I #\n\
    vertex $-1 $13 $16 #\n\
    point $-1 10.0 0.0 0 #\n\
    coedge $-1 $22 $12 $-1 $18 forward $6 $-1 #\n\
    edge $-1 $20 $25 $17 $19 forward #\n\
    straight-curve $-1 10.0 10.0 0 -1.0 0.0 0 I I #\n\
    vertex $-1 $18 $21 #\n\
    point $-1 10.0 10.0 0 #\n\
    coedge $-1 $7 $17 $-1 $23 forward $6 $-1 #\n\
    edge $-1 $25 $10 $22 $24 forward #\n\
    straight-curve $-1 0.0 10.0 0 0.0 -1.0 0 I I #\n\
    vertex $-1 $23 $26 #\n\
    point $-1 0.0 10.0 0 #\n";

#[test]
fn a_written_body_is_laid_out_as_a_strict_writers_r2000_body() {
    let square = vec![rectangle([0.0, 0.0], [10.0, 10.0])];
    let text = sat_text(&square).unwrap();
    assert_eq!(text, SQUARE_WRITTEN);
    // Read back by the same reader as a file's, its placement taken.
    let back = loops_of_text(&text);
    assert_eq!(back.len(), 1);
    assert!(close(loop_area(&back[0]), 100.0, 1e-9));
}

/// The header's record count of a body's text, and the records after the
/// header (each a line ending with `#`).
fn counted_and_records(text: &str) -> (usize, Vec<&str>) {
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(' ').collect();
    assert_eq!(header[0], "400");
    assert_eq!(&header[2..], ["1", "0"], "one body, no history");
    let records: Vec<&str> = lines.skip(2).collect();
    (header[1].parse().unwrap(), records)
}

#[test]
fn every_region_made_each_way_is_written_with_its_record_count() {
    let (d, made) = regions_made_each_way();
    for h in &made {
        let r = region_of(&d, *h);
        let text = sat_text(&r.loops).unwrap_or_else(|| panic!("{h:?}: no body"));
        let (count, records) = counted_and_records(&text);
        assert!(count > 0, "{h:?}");
        assert_eq!(count, records.len(), "{h:?}\n{text}");
        assert!(records.iter().all(|r| r.ends_with(" #")), "{h:?}\n{text}");
        assert!(!text.contains("End-of"), "version 400 has no end marker");
        assert!(records[0].starts_with("body $-1 $2 $-1 $1 #"), "{h:?}");
        assert!(records[1].starts_with("transform $-1 1 0 0 0 1 0 0 0 1 0 0 0 1 "));
        // Every pointer names one of the records.
        for word in records.iter().flat_map(|r| r.split(' ')) {
            if let Some(n) = word.strip_prefix('$') {
                let n: i64 = n.parse().unwrap();
                let records = i64::try_from(count).unwrap();
                assert!((-1..records).contains(&n), "{h:?}: ${n} of {count}");
            }
        }
        // Read back as written.
        let back = region(loops_of_text(&text));
        assert!(close(back.area(), r.area(), 1e-6 * r.area().abs().max(1.0)));
    }
}

// --- The body in a newer file's data storage section (mitcad#5369) --------------------

/// The binary form's end marker: `End-of-ASM-data` as three prefixes and a
/// name.
const END_MARKER: &[u8] = b"\x0e\x03End\x0e\x02of\x0e\x03ASM\x0d\x04data";

/// The record head every record but the header record starts with: no
/// attribute, no history, no pattern.
fn head() -> Vec<Token> {
    vec![Token::Ptr(-1), Token::Int(-1), Token::Ptr(-1)]
}

/// A record's fields after its head.
fn after_head(file: &AsmFile, record: usize) -> Vec<Token> {
    let fields = file.fields(record).to_vec();
    assert_eq!(fields[..3].to_vec(), head(), "record {record}");
    fields[3..].to_vec()
}

#[test]
fn a_binary_body_is_laid_out_for_a_strict_reader() {
    let square = vec![rectangle([0.0, 0.0], [10.0, 10.0])];
    let bytes = sat::sab_bytes(&square).unwrap();
    // The header: the older magic, the version of R2013's modeller, no
    // record count, two entities (the header record and the body), the
    // flags a strict writer's R2013 body has (mitcad#6171); the end marker
    // of that version.
    assert!(bytes.starts_with(mitcad_asm::asm::file::OLDER_MAGIC));
    let word = |i: usize| {
        let at = 15 + 4 * i;
        i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
    };
    assert_eq!([word(0), word(1), word(2), word(3)], [21800, 0, 2, 12]);
    assert!(bytes.ends_with(END_MARKER));
    let file = AsmFile::parse(&bytes).unwrap();
    assert!(file.complete, "the end marker read");
    assert!(file.truncated.is_none());
    assert_eq!(file.header.version, 21800);
    assert_eq!(file.header.product, "MitCad");
    assert_eq!(file.header.units, 1.0);
    let names: Vec<&str> = file.records.iter().map(|r| r.type_name.as_str()).collect();
    // The header record, the body, a lump, shell, face and plane, a loop
    // and five records per edge.
    assert_eq!(names.len(), 27, "{names:?}");
    assert_eq!(
        names[..12].to_vec(),
        [
            "asmheader",
            "body",
            "lump",
            "shell",
            "face",
            "plane-surface",
            "loop",
            "coedge",
            "edge",
            "straight-curve",
            "vertex",
            "point"
        ]
    );
    assert_eq!(
        file.fields(0).to_vec(),
        vec![
            Token::Ptr(-1),
            Token::Int(-1),
            Token::Str("218.0.0.0".into())
        ]
    );
    // The body: its lump, no wire, no placement.
    assert_eq!(
        after_head(&file, 1),
        vec![Token::Ptr(2), Token::Ptr(-1), Token::Ptr(-1)]
    );
    // The lump: no next lump, its shell, the body.
    assert_eq!(
        after_head(&file, 2),
        vec![Token::Ptr(-1), Token::Ptr(3), Token::Ptr(1)]
    );
    // The face: no next face, its loop, shell, no subshell, its plane;
    // forward, double-sided, out.
    assert_eq!(
        after_head(&file, 4),
        vec![
            Token::Ptr(-1),
            Token::Ptr(6),
            Token::Ptr(3),
            Token::Ptr(-1),
            Token::Ptr(5),
            Token::False,
            Token::True,
            Token::False
        ]
    );
    // The plane z = 0 facing up, unbounded.
    assert_eq!(
        after_head(&file, 5),
        vec![
            Token::Pos([0.0, 0.0, 0.0]),
            Token::Vector([0.0, 0.0, 1.0]),
            Token::Vector([1.0, 0.0, 0.0]),
            Token::False,
            Token::False,
            Token::False,
            Token::False,
            Token::False
        ]
    );
    // The first coedge: the next and the previous (the last edge's),
    // no partner, its edge forward, its loop, no parameter curve.
    assert_eq!(
        after_head(&file, 7),
        vec![
            Token::Ptr(12),
            Token::Ptr(22),
            Token::Ptr(-1),
            Token::Ptr(8),
            Token::False,
            Token::Ptr(6),
            Token::Int(0),
            Token::Ptr(-1)
        ]
    );
    // Its edge: from its vertex at 0 to the next edge's at 10 along its
    // line, forward, convexity unknown.
    assert_eq!(
        after_head(&file, 8),
        vec![
            Token::Ptr(10),
            Token::Double(0.0),
            Token::Ptr(15),
            Token::Double(10.0),
            Token::Ptr(7),
            Token::Ptr(9),
            Token::False,
            Token::Str("unknown".into())
        ]
    );
    assert_eq!(
        after_head(&file, 9),
        vec![
            Token::Pos([0.0, 0.0, 0.0]),
            Token::Vector([1.0, 0.0, 0.0]),
            Token::False,
            Token::False
        ]
    );
    // The vertex at the edge's start, and its point.
    assert_eq!(
        after_head(&file, 10),
        vec![Token::Ptr(8), Token::Int(0), Token::Ptr(11)]
    );
    assert_eq!(after_head(&file, 11), vec![Token::Pos([0.0, 0.0, 0.0])]);
    // Read back by the reader of a newer file's data storage.
    let back = sat::loops_of_binary(&bytes);
    assert_eq!(back.len(), 1);
    assert!(close(loop_area(&back[0]), 100.0, 1e-9));
}

#[test]
fn every_region_made_each_way_reads_back_from_its_binary_body() {
    let (d, made) = regions_made_each_way();
    for h in &made {
        let r = region_of(&d, *h);
        let bytes = sat::sab_bytes(&r.loops).unwrap_or_else(|| panic!("{h:?}: no body"));
        let file = AsmFile::parse(&bytes).unwrap();
        assert!(file.complete && file.truncated.is_none(), "{h:?}");
        assert_eq!(file.header.entity_count, 2);
        assert_eq!(file.records[0].type_name, "asmheader");
        assert_eq!(file.records[1].type_name, "body");
        let count = i64::try_from(file.records.len()).unwrap();
        for i in 1..file.records.len() {
            // Every record carries its head, and every pointer names a
            // record.
            after_head(&file, i);
            for t in file.fields(i) {
                if let Token::Ptr(p) = t {
                    assert!((-1..count).contains(p), "{h:?}: record {i} ${p} of {count}");
                }
            }
        }
        let back = region(sat::loops_of_binary(&bytes));
        assert_eq!(back.loops.len(), r.loops.len(), "{h:?}");
        assert!(
            close(back.area(), r.area(), 1e-6 * r.area().abs().max(1.0)),
            "{h:?}: {} {}",
            back.area(),
            r.area()
        );
    }
}

#[test]
fn binary_bodies_of_ellipses_splines_and_clockwise_arcs_read_back() {
    let ellipse = RegionLoop {
        edges: vec![HatchEdge::Ellipse {
            center: [0.0, 0.0],
            major_axis: [20.0, 0.0],
            ratio: 0.5,
            start: 0.0,
            end: TAU,
            ccw: true,
        }],
    };
    let control: Vec<P2> = (0..12)
        .map(|i| {
            let a = TAU * f64::from(i) / 11.0;
            [100.0 + 10.0 * a.cos(), 10.0 * a.sin()]
        })
        .collect();
    let mut knots = vec![0.0; 4];
    knots.extend((1..9).map(f64::from));
    knots.extend([9.0; 4]);
    let spline = RegionLoop {
        edges: vec![HatchEdge::Spline {
            degree: 3,
            knots,
            control,
            weights: Vec::new(),
        }],
    };
    // A rectangle with a clockwise arc biting into its top, a round hole
    // and an elliptical hole (both clockwise).
    let bite = RegionLoop {
        edges: vec![
            HatchEdge::Line {
                start: [200.0, 0.0],
                end: [220.0, 0.0],
            },
            HatchEdge::Line {
                start: [220.0, 0.0],
                end: [220.0, 10.0],
            },
            HatchEdge::Arc {
                center: [210.0, 15.0],
                radius: 125.0_f64.sqrt(),
                start_angle: (-5.0_f64).atan2(10.0),
                end_angle: (-5.0_f64).atan2(-10.0),
                ccw: false,
            },
            HatchEdge::Line {
                start: [200.0, 10.0],
                end: [200.0, 0.0],
            },
        ],
    };
    let mut frame = vec![rectangle([300.0, 0.0], [360.0, 40.0])];
    let mut hole = round([315.0, 20.0], 5.0);
    reverse_loop(&mut hole);
    frame.push(hole);
    let mut oval = RegionLoop {
        edges: vec![HatchEdge::Ellipse {
            center: [340.0, 20.0],
            major_axis: [0.0, 10.0],
            ratio: 0.4,
            start: 0.0,
            end: TAU,
            ccw: true,
        }],
    };
    reverse_loop(&mut oval);
    frame.push(oval);
    let mut loops = vec![ellipse, spline, bite];
    loops.extend(frame);
    let bytes = sat::sab_bytes(&loops).unwrap();
    let back = sat::loops_of_binary(&bytes);
    assert_eq!(back.len(), loops.len());
    // Each loop read back with its own area (the parameters along each
    // edge's curve as written), holes clockwise.
    let mut want: Vec<f64> = loops.iter().map(loop_area).collect();
    let mut got: Vec<f64> = back.iter().map(loop_area).collect();
    want.sort_by(f64::total_cmp);
    got.sort_by(f64::total_cmp);
    for (g, w) in got.iter().zip(&want) {
        assert!(close(*g, *w, 1e-6 * w.abs().max(1.0)), "{got:?} {want:?}");
    }
    assert_eq!(got.iter().filter(|a| **a < 0.0).count(), 2);
    let kinds: Vec<&str> = back
        .iter()
        .flat_map(|l| l.edges.iter())
        .map(|e| match e {
            HatchEdge::Line { .. } => "line",
            HatchEdge::Arc { .. } => "arc",
            HatchEdge::Ellipse { .. } => "ellipse",
            HatchEdge::Spline { .. } => "spline",
        })
        .collect();
    for kind in ["line", "arc", "ellipse", "spline"] {
        assert!(kinds.contains(&kind), "{kind} in {kinds:?}");
    }
    // The exact spline as strict writers store it in the binary form
    // (mitcad#6171): its name there, its version, its full form, its data
    // ending with an unbounded safe interval, four counts of 0, an empty
    // interval and two values of 0.
    let file = AsmFile::parse(&bytes).unwrap();
    let spline_record = file
        .records
        .iter()
        .position(|r| r.type_name == "intcurve-curve")
        .expect("the spline's curve");
    let fields = after_head(&file, spline_record);
    assert_eq!(
        fields[..6].to_vec(),
        vec![
            Token::False,
            Token::SubStart,
            Token::Ident("exact_int_cur".into()),
            Token::Int(21500),
            Token::Enum(0),
            Token::Ident("nubs".into())
        ]
    );
    let tail = fields[fields.len() - 20..].to_vec();
    assert_eq!(
        tail,
        vec![
            Token::Double(0.0),
            Token::Ident("null_surface".into()),
            Token::Ident("null_surface".into()),
            Token::Ident("nullbs".into()),
            Token::Ident("nullbs".into()),
            Token::False,
            Token::False,
            Token::Int(0),
            Token::Int(0),
            Token::Int(0),
            Token::Int(0),
            Token::True,
            Token::Double(1.0),
            Token::True,
            Token::Double(0.0),
            Token::Enum(0),
            Token::Enum(0),
            Token::SubEnd,
            Token::False,
            Token::False
        ]
    );
}

/// The text of the first record of a kind in a written file: from its
/// kind to the next record.
fn record_text<'t>(written: &'t str, kind: &str) -> &'t str {
    let at = written
        .find(&format!("\n{kind}\n"))
        .unwrap_or_else(|| panic!("no {kind}"));
    let rest = &written[at + 1..];
    let end = rest.find("\n  0\n").unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn a_made_region_is_written_in_the_data_storage_of_r2013_and_r2018_and_read_back() {
    let mut hole = round([10.0, 10.0], 4.0);
    reverse_loop(&mut hole);
    let loops = vec![rectangle([0.0, 0.0], [30.0, 20.0]), hole];
    let made = region(loops.clone());
    let mut d = Drafting::new();
    let h = add(&mut d, EntityKind::Region(made.clone()));
    let bytes = sat::sab_bytes(&loops).unwrap();
    let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
    for version in [DxfVersion::R2013, DxfVersion::R2018] {
        let options = WriteOptions {
            version: Some(version),
            ..WriteOptions::default()
        };
        let (_, left) = in_version(&d, version.code());
        assert!(left.is_empty(), "{version:?}: {left:?}");
        let written = write(&d, &options);
        // The entity says that it has a record: no body groups of its own.
        let entity = record_text(&written, "REGION");
        assert!(
            entity.contains("100\nAcDbModelerGeometry\n290\n1\n  2\n{"),
            "{version:?}: {entity}"
        );
        assert!(!entity.contains("\n  1\n"), "{version:?}: {entity}");
        // The data storage section after the objects, at the file's end:
        // its version and schemas, then the region's record by its
        // handle, the body's size and its bytes.
        let section = written
            .find("  0\nSECTION\n  2\nACDSDATA\n 70\n2\n 71\n8\n  0\nACDSSCHEMA\n 90\n0\n  1\nAcDb3DSolid_ASM_Data\n")
            .unwrap_or_else(|| panic!("{version:?}: no data storage section"));
        assert!(written.find("\nOBJECTS\n").unwrap() < section);
        assert!(written.ends_with("  0\nENDSEC\n  0\nEOF\n"));
        for schema in [
            "AcDb_Thumbnail_Schema",
            "AcDbDs::TreatedAsObjectDataSchema",
            "AcDbDs::LegacySchema",
            "AcDbDs::IndexedPropertySchema",
            "AcDbDs::HandleAttributeSchema",
        ] {
            assert!(
                written[section..].contains(&format!("\n{schema}\n")),
                "{schema}"
            );
        }
        let head = format!(
            "  0\nACDSRECORD\n 90\n0\n  2\nAcDbDs::ID\n280\n10\n320\n{}\n  2\nASM_Data\n280\n15\n 94\n{}\n310\n",
            h.hex(),
            bytes.len()
        );
        assert!(
            written[section..].contains(&head),
            "{version:?}: {}",
            &written[section..]
        );
        // The bytes in groups of 127 at most, by the section's group pairs.
        let lines: Vec<&str> = written[section..].lines().collect();
        let mut stored = String::new();
        for pair in lines.chunks(2) {
            if pair[0] == "310" {
                assert!(pair[1].len() <= 254, "{}", pair[1].len());
                stored.push_str(pair[1]);
            }
        }
        assert_eq!(stored, hex, "{version:?}");
        // Read back from the data storage with its loops.
        let read = read(written.as_bytes()).unwrap();
        let back = region_of(&read.drafting, h);
        assert_eq!(back.loops.len(), 2, "{version:?}");
        assert!(close(back.area(), made.area(), 1e-9), "{version:?}");
        assert!(read.unread_regions.is_empty());
        // Written again: the same groups and record.
        let again = write(&read.drafting, &options);
        assert!(again.contains(&head), "{version:?}");
    }
    // A version that keeps the body in the entity has no such section.
    let older = write(
        &d,
        &WriteOptions {
            version: Some(DxfVersion::R2010),
            ..WriteOptions::default()
        },
    );
    assert!(!older.contains("ACDSDATA"));
    assert!(record_text(&older, "REGION").contains("\n 70\n1\n  1\n"));
}

#[test]
fn a_region_read_from_an_older_file_is_written_in_the_data_storage_of_r2018() {
    let mut groups = vec![g(0, "SECTION"), g(2, "ENTITIES")];
    groups.extend(region_groups("2A", false, &stored(TRIANGLE_400)));
    groups.extend([g(0, "ENDSEC"), g(0, "EOF")]);
    let first = read(&dxf_of(&groups)).unwrap();
    let options = WriteOptions {
        version: Some(DxfVersion::R2018),
        ..WriteOptions::default()
    };
    let written = write(&first.drafting, &options);
    // Its loops' body in the data storage section, not the text form.
    let entity = record_text(&written, "REGION");
    assert!(!entity.contains("\n  1\n"), "{entity}");
    assert!(entity.contains("\n290\n1\n"), "{entity}");
    assert!(written.contains("\n320\n2A\n"));
    let again = read(written.as_bytes()).unwrap();
    let back = file_region(&again.drafting, Handle(0x2A));
    assert!(close(back.area(), 50.0, 1e-9));
}
