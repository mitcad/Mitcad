// SPDX-License-Identifier: MIT
//! Tests of polylines with a width (mitcad#6196): the area drawn for a
//! constant width, a tapered segment, an arc, a corner, a closed polyline,
//! a dashed one and a block reference, and a click inside it.

use std::collections::HashSet;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use super::*;
use crate::entity::{Common, Insert, Vertex};
use crate::tables::BlockDef;

fn vertex(at: P2, bulge: f64, widths: [f64; 2]) -> Vertex {
    Vertex {
        at,
        bulge,
        start_width: widths[0],
        end_width: widths[1],
    }
}

fn polyline(vertices: Vec<Vertex>, closed: bool, width: f64) -> EntityKind {
    EntityKind::Polyline(Polyline {
        vertices,
        closed,
        width,
        linetype_gen: false,
        curve: None,
    })
}

/// A polyline of straight segments with one width.
fn chain(points: &[P2], closed: bool, width: f64) -> EntityKind {
    polyline(
        points.iter().map(|p| Vertex::at(*p)).collect(),
        closed,
        width,
    )
}

fn drawing(kind: EntityKind) -> Drafting {
    let mut d = Drafting::new();
    let common = Common::on(d.tables.current_layer);
    d.add(&SpaceId::Model, common, kind).unwrap();
    d
}

fn view(pixel: f64) -> ViewSpec {
    ViewSpec {
        window: Rect::new([-100.0, -100.0], [200.0, 200.0]),
        pixel,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    }
}

fn groups(d: &Drafting, pixel: f64) -> Vec<PenGroup> {
    render_view(d, &SpaceId::Model, &view(pixel), &HashSet::new(), &|_| {
        false
    })
    .unwrap()
    .tiles
    .into_iter()
    .flat_map(|t| t.groups)
    .collect()
}

/// How often a ring runs round a point, counter-clockwise positive.
fn winding(ring: &[f64], p: P2) -> i32 {
    let points = ring.as_chunks::<2>().0;
    let n = points.len();
    let mut turns = 0;
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let left = cross([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        if a[1] <= p[1] && b[1] > p[1] && left > 0.0 {
            turns += 1;
        } else if a[1] > p[1] && b[1] <= p[1] && left < 0.0 {
            turns -= 1;
        }
    }
    turns
}

/// Whether the bands drawn cover a point, by the nonzero rule.
fn covers(groups: &[PenGroup], p: P2) -> bool {
    groups
        .iter()
        .flat_map(|g| &g.bands)
        .any(|band| band.iter().map(|r| winding(r, p)).sum::<i32>() != 0)
}

fn check(groups: &[PenGroup], inside: &[P2], outside: &[P2]) {
    for p in inside {
        assert!(covers(groups, *p), "{p:?} is filled");
    }
    for p in outside {
        assert!(!covers(groups, *p), "{p:?} is not filled");
    }
}

fn line_count(groups: &[PenGroup]) -> usize {
    groups.iter().map(|g| g.lines.len()).sum()
}

/// The reported polyline: 40 long and 4 wide is filled 2 to each side, its
/// ends square, and no thin line is drawn along it.
#[test]
fn a_constant_width_is_filled() {
    let g = groups(&drawing(chain(&[[0.0, 0.0], [40.0, 0.0]], false, 4.0)), 0.1);
    assert_eq!(line_count(&g), 0);
    check(
        &g,
        &[[20.0, 0.0], [20.0, 1.9], [20.0, -1.9], [0.1, 1.9]],
        &[[20.0, 2.1], [20.0, -2.1], [-0.1, 0.0], [40.1, 0.0]],
    );
}

/// Without a width nothing changes: a line for each segment, no fill.
#[test]
fn a_polyline_without_a_width_is_its_lines() {
    let d = drawing(chain(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0]], false, 0.0));
    let g = groups(&d, 0.1);
    assert_eq!(line_count(&g), 2);
    assert!(g.iter().all(|g| g.bands.is_empty()));
}

/// A segment's own widths: from 4 at its start to a point at its end; the
/// segment after it, without a width, is a line.
#[test]
fn a_tapered_segment_narrows_along_it() {
    let g = groups(
        &drawing(polyline(
            vec![
                vertex([0.0, 0.0], 0.0, [4.0, 0.0]),
                Vertex::at([40.0, 0.0]),
                Vertex::at([60.0, 0.0]),
            ],
            false,
            0.0,
        )),
        0.1,
    );
    assert_eq!(line_count(&g), 1);
    check(
        &g,
        &[[10.0, 1.4], [30.0, -0.4]],
        &[[10.0, 1.6], [30.0, -0.6], [50.0, 0.0]],
    );
}

/// An arc's band lies between its two circles, whichever way it runs; one
/// tapered narrows along it.
#[test]
fn an_arc_segment_is_filled_between_its_circles() {
    // Half circles about (10, 0) of radius 10: below for a positive bulge,
    // above for a negative one.
    for (bulge, side) in [(1.0, -1.0), (-1.0, 1.0)] {
        let g = groups(
            &drawing(polyline(
                vec![
                    vertex([0.0, 0.0], bulge, [4.0, 4.0]),
                    Vertex::at([20.0, 0.0]),
                ],
                false,
                0.0,
            )),
            0.01,
        );
        assert_eq!(line_count(&g), 0);
        check(
            &g,
            &[[10.0, side * 8.1], [10.0, side * 11.9], [0.0, side * 0.1]],
            &[
                [10.0, side * 7.9],
                [10.0, side * 12.1],
                [10.0, 0.0],
                [10.0, -side * 10.0],
            ],
        );
    }
    let g = groups(
        &drawing(polyline(
            vec![vertex([0.0, 0.0], 1.0, [0.0, 4.0]), Vertex::at([20.0, 0.0])],
            false,
            0.0,
        )),
        0.01,
    );
    // Halfway its width is 2.
    check(
        &g,
        &[[10.0, -9.1], [10.0, -10.9], [18.1, -0.1]],
        &[[10.0, -8.9], [10.0, -11.1], [1.9, -0.1]],
    );
}

/// An arc wider than its radius covers the far side of its center too.
#[test]
fn an_arc_wider_than_its_radius_reaches_past_its_center() {
    let g = groups(
        &drawing(polyline(
            vec![vertex([0.0, 0.0], 1.0, [6.0, 6.0]), Vertex::at([2.0, 0.0])],
            false,
            0.0,
        )),
        0.001,
    );
    check(
        &g,
        &[[1.0, -3.9], [1.0, -0.5], [1.0, 1.9]],
        &[[1.0, -4.1], [1.0, 2.1]],
    );
}

/// A closed polyline's corners are all joined to their tips; an open one
/// back to its start has square ends there. A last point repeating the
/// first changes nothing.
#[test]
fn a_closed_polyline_joins_every_corner() {
    let square = [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]];
    let mut round = square.to_vec();
    round.push([0.0, 0.0]);
    let tips = [[-0.9, -0.9], [20.9, -0.9], [20.9, 20.9], [-0.9, 20.9]];
    let beside = [[10.0, 10.0], [-1.1, 5.0], [1.1, 5.0], [-1.1, -1.1]];
    for points in [&square[..], &round[..]] {
        let g = groups(&drawing(chain(points, true, 2.0)), 0.1);
        assert_eq!(line_count(&g), 0);
        check(&g, &tips, &beside);
    }
    let g = groups(&drawing(chain(&round, false, 2.0)), 0.1);
    check(&g, &tips[1..], &[tips[0]]);
}

/// A corner too sharp for a tip is cut straight across.
#[test]
fn a_sharp_corner_is_cut_across() {
    let d = drawing(chain(&[[0.0, 0.0], [100.0, 0.0], [0.0, 10.0]], false, 4.0));
    check(&groups(&d, 0.1), &[[100.05, 0.0]], &[[100.5, 0.0]]);
}

/// A polyline crossing itself and its overlapping bands stay filled: every
/// ring runs counter-clockwise.
#[test]
fn a_polyline_crossing_itself_stays_filled() {
    let cross = [
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 10.0],
        [10.0, 10.0],
        [10.0, -10.0],
    ];
    let g = groups(&drawing(chain(&cross, false, 2.0)), 0.1);
    check(
        &g,
        &[[10.0, 0.0], [20.9, -0.9], [19.5, 0.5]],
        &[[15.0, 5.0]],
    );
}

/// A dashed line type dashes the area; a corner is joined where the dashes
/// reach it.
#[test]
fn a_dashed_line_type_dashes_the_width() {
    let mut d = Drafting::new();
    let mut common = Common::on(d.tables.current_layer);
    // DASHED: 12.7 drawn, 6.35 left out.
    common.linetype = LinetypeRef::Handle(d.tables.linetypes.by_name("DASHED").unwrap().handle);
    let kind = chain(&[[0.0, 0.0], [60.0, 0.0]], false, 4.0);
    d.add(&SpaceId::Model, common, kind).unwrap();
    check(
        &groups(&d, 0.1),
        &[[5.0, 1.9], [12.6, -1.9], [20.0, 1.9]],
        &[[12.8, 0.0], [19.0, 0.0], [5.0, 2.1]],
    );
}

/// With its pattern running on over the vertices the area is dashed as one
/// however short the segments (mitcad#6468); without it each starts anew
/// and is filled whole.
#[test]
fn a_pattern_over_the_vertices_dashes_the_width_as_one() {
    let points: Vec<P2> = (0..=60).map(|i| [f64::from(i), 0.0]).collect();
    let draw = |on: bool| {
        let mut d = Drafting::new();
        let mut common = Common::on(d.tables.current_layer);
        common.linetype = LinetypeRef::Handle(d.tables.linetypes.by_name("DASHED").unwrap().handle);
        let mut kind = chain(&points, false, 4.0);
        if let EntityKind::Polyline(p) = &mut kind {
            p.linetype_gen = on;
        }
        d.add(&SpaceId::Model, common, kind).unwrap();
        groups(&d, 0.1)
    };
    // DASHED: 12.7 drawn, 6.35 left out.
    let drawn = [[5.3, 1.9], [12.6, -1.9], [19.2, 0.0], [31.5, 1.9]];
    let gaps = [[12.8, 0.0], [15.5, 0.0], [18.9, 0.0], [32.3, 0.0]];
    check(&draw(true), &drawn, &gaps);
    check(&draw(false), &[&drawn[..], &gaps[..]].concat(), &[]);
}

/// A reference's scale scales the width with the rest, turned and mirrored
/// too; an unequal scale scales it across the segment.
#[test]
fn a_block_reference_scales_the_width() {
    let placed = |scale: P2, rotation: f64| {
        let mut d = Drafting::new();
        let common = Common::on(d.tables.current_layer);
        let block = d.next_handle();
        let handle = d.next_handle();
        let mut def = BlockDef::new(block, "WIDE", [0.0, 0.0]);
        let kind = chain(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], false, 1.0);
        def.entities.push(Entity::new(handle, common.clone(), kind));
        Arc::make_mut(&mut d.tables).blocks.insert(def);
        d.add(
            &SpaceId::Model,
            common,
            EntityKind::Insert(Insert {
                block,
                at: [50.0, 50.0],
                scale,
                rotation,
                columns: 1,
                rows: 1,
                column_spacing: 0.0,
                row_spacing: 0.0,
                attributes: Vec::new(),
                extent: None,
            }),
        )
        .unwrap();
        groups(&d, 0.01)
    };
    // Twice as large: 2 wide.
    check(
        &placed([2.0, 2.0], 0.0),
        &[[55.0, 50.9], [55.0, 49.1], [70.9, 49.1]],
        &[[55.0, 51.1], [55.0, 48.9]],
    );
    // Turned a quarter: along the y axis.
    check(
        &placed([2.0, 2.0], FRAC_PI_2),
        &[[50.9, 55.0], [49.1, 55.0], [50.9, 70.9]],
        &[[51.1, 55.0], [48.9, 55.0]],
    );
    // Mirrored: to the left, filled as well.
    check(
        &placed([-2.0, 2.0], 0.0),
        &[[45.0, 50.9], [29.1, 49.1]],
        &[[45.0, 51.1], [55.0, 50.0]],
    );
    // Three times as high: the segment along x is 3 wide, the other 1.
    check(
        &placed([1.0, 3.0], 0.0),
        &[[55.0, 51.4], [60.4, 65.0]],
        &[[55.0, 51.6], [60.6, 65.0]],
    );
}

/// Narrower than a pixel it is drawn as its line, so that it does not
/// vanish from the view.
#[test]
fn a_width_below_a_pixel_is_a_line() {
    let g = groups(&drawing(chain(&[[0.0, 0.0], [40.0, 0.0]], false, 0.5)), 1.0);
    assert_eq!(line_count(&g), 1);
    assert!(g.iter().all(|g| g.bands.is_empty()));
}

/// A clipped reference's boundary cuts the area, an inverted one leaves
/// what is outside.
#[test]
fn a_clip_boundary_cuts_the_width() {
    let square = |x: f64| vec![[x, -2.0], [x + 10.0, -2.0], [x + 10.0, 2.0], [x, 2.0]];
    // Two rings overlapping from 5 to 10.
    let rings = [square(0.0), square(5.0)];
    for (inverted, inside, outside) in [
        (false, [7.0, 1.0], [2.0, 1.0]),
        (true, [2.0, 1.0], [7.0, 1.0]),
    ] {
        let clip = XClip::new(vec![[6.0, -5.0], [20.0, 5.0]], inverted);
        let region = Region::of(&clip, |p| p).unwrap();
        let cut = region.cut_bands(&rings);
        let turns = |p: P2| -> i32 { cut.iter().map(|r| winding(&flat(r), p)).sum() };
        assert!(turns(inside) > 0, "inverted {inverted}: {cut:?}");
        assert_eq!(turns(outside), 0, "inverted {inverted}: {cut:?}");
    }
}

/// A click finds the polyline where it is filled, to a corner's tip, and
/// not beside a tapered segment's narrow end.
#[test]
fn a_click_inside_the_width_finds_it() {
    let picked = |d: &Drafting, p: P2| {
        d.space(&SpaceId::Model)
            .and_then(|s| s.pick(p, 0.01))
            .is_some()
    };
    let d = drawing(chain(&[[0.0, 0.0], [40.0, 0.0]], false, 4.0));
    assert!(picked(&d, [20.0, 1.9]) && !picked(&d, [20.0, 2.1]));
    // A corner of 45 degrees: its tip lies 2.6 half widths from its vertex.
    let d = drawing(chain(&[[0.0, 0.0], [40.0, 0.0], [0.0, 40.0]], false, 4.0));
    let tip = [44.7, -1.9];
    assert!(covers(&groups(&d, 0.01), tip) && picked(&d, tip));
    let d = drawing(polyline(
        vec![vertex([0.0, 0.0], 0.0, [4.0, 0.0]), Vertex::at([40.0, 0.0])],
        false,
        0.0,
    ));
    assert!(picked(&d, [4.0, 1.7]) && !picked(&d, [36.0, 1.7]));
}

/// A selected one's highlight has the area and the line along its middle.
#[test]
fn a_highlight_shows_the_width() {
    let d = drawing(chain(&[[0.0, 0.0], [40.0, 0.0]], false, 4.0));
    let handle = d
        .space(&SpaceId::Model)
        .and_then(|s| s.pick([20.0, 0.0], 0.01))
        .unwrap()
        .handle;
    let h = render_entities(&d, &SpaceId::Model, &view(0.1), &[handle]).unwrap();
    assert_eq!((h.group.lines.len(), h.group.bands.len()), (1, 1));
}
