// SPDX-License-Identifier: MIT
//! Clipped references (mitcad#5215): the boundary kept in the block's
//! coordinates, what a clipped reference draws, snaps to and takes as its
//! extent, the clip frame, and a clip going round through DXF.

use std::collections::HashSet;

use super::*;
use crate::blocks::Originals;
use crate::dxf::{WriteOptions, read, write};
use crate::entity::Line;
use crate::render::{ViewSpec, render_view};

/// A drawing with a block of two lines (a horizontal one 0,0 to 100,0 and
/// a vertical one 50,-10 to 50,10) and one reference of it at the origin;
/// the reference's handle.
fn drawing() -> (Drafting, Handle) {
    let mut d = Drafting::new();
    let mut handles = Vec::new();
    for (start, end) in [([0.0, 0.0], [100.0, 0.0]), ([50.0, -10.0], [50.0, 10.0])] {
        let common = d.new_common();
        handles.push(
            d.add(
                &SpaceId::Model,
                common,
                EntityKind::Line(Line { start, end }),
            )
            .unwrap(),
        );
    }
    let (_, reference) = d
        .define_block(
            &SpaceId::Model,
            "Plan",
            [0.0, 0.0],
            &handles,
            Originals::Convert,
        )
        .unwrap();
    // No frame: what the view draws is the block's.
    set_clip_frame(d.header_mut(), ClipFrame::Hidden);
    (d, reference.expect("the reference made"))
}

fn reference(d: &Drafting, h: Handle) -> Entity {
    (**d.model.get(h).unwrap()).clone()
}

/// Every line the model space draws, flat.
fn drawn_lines(d: &Drafting) -> Vec<Vec<f64>> {
    let spec = ViewSpec {
        window: Rect::new([-1000.0, -1000.0], [1000.0, 1000.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    render_view(d, &SpaceId::Model, &spec, &HashSet::new(), &|_| false)
        .unwrap()
        .tiles
        .into_iter()
        .flat_map(|t| t.groups)
        .flat_map(|g| g.lines)
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_region_cuts_lines_and_areas_at_its_boundary() {
    let clip = XClip::new(vec![[0.0, 0.0], [10.0, 10.0]], false);
    let region = Region::of(&clip, |p| p).unwrap();
    let pieces = region.cut_polyline(&[[-5.0, 5.0], [15.0, 5.0]]);
    assert_eq!(pieces, vec![vec![[0.0, 5.0], [10.0, 5.0]]]);
    let outside = Region::of(&XClip::new(clip.boundary.clone(), true), |p| p).unwrap();
    let pieces = outside.cut_polyline(&[[-5.0, 5.0], [15.0, 5.0]]);
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    // A square half in: its inside half.
    let square = vec![[-5.0, 2.0], [5.0, 2.0], [5.0, 8.0], [-5.0, 8.0]];
    let cut = region.cut_rings(std::slice::from_ref(&square));
    assert_eq!(cut.len(), 1);
    let area = signed_area2(&cut[0]).abs() / 2.0;
    assert!(near(area, 30.0), "{cut:?}");
    // Inverted: the square and its inside half, even-odd.
    assert_eq!(outside.cut_rings(&[square]).len(), 2);
    // An L-shaped boundary is cut in convex pieces.
    let l = XClip::new(
        vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 4.0],
            [4.0, 4.0],
            [4.0, 10.0],
            [0.0, 10.0],
        ],
        false,
    );
    let region = Region::of(&l, |p| p).unwrap();
    assert!(region.shows([2.0, 8.0]));
    assert!(!region.shows([8.0, 8.0]));
    let cut = region.cut_rings(&[vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]]);
    let area: f64 = cut.iter().map(|r| signed_area2(r).abs() / 2.0).sum();
    assert!(near(area, 64.0), "{cut:?}");
}

#[test]
fn a_boundary_is_checked_in_words() {
    assert!(
        Boundary::Polygon(vec![[0.0, 0.0], [1.0, 1.0]])
            .checked()
            .is_err()
    );
    let bow = Boundary::Polygon(vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]]);
    let refused = bow.checked().unwrap_err();
    assert!(refused.contains("cross"), "{refused}");
    assert!(
        Boundary::Rectangle([0.0, 0.0], [0.0, 5.0])
            .checked()
            .is_err()
    );
    assert_eq!(
        Boundary::Rectangle([0.0, 0.0], [4.0, 5.0])
            .checked()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn a_clip_is_kept_in_the_block_s_coordinates_and_moves_with_the_reference() {
    let (mut d, h) = drawing();
    // The reference moved to 100,0 and scaled 2.
    let mut e = reference(&d, h);
    if let EntityKind::Insert(i) = &mut e.kind {
        i.at = [100.0, 0.0];
        i.scale = [2.0, 2.0];
    }
    d.place(&mut e);
    d.model.replace(e);
    set_clip(
        &mut d,
        &SpaceId::Model,
        h,
        &Boundary::Rectangle([100.0, -40.0], [180.0, 40.0]),
        false,
    )
    .unwrap();
    let e = reference(&d, h);
    let clip = e.common.xclip.as_deref().unwrap();
    // The space's 100..180 are the block's 0..40: kept as two corners.
    assert_eq!(clip.boundary, vec![[0.0, -20.0], [40.0, 20.0]]);
    // Its extent: the block's lines within the boundary, placed.
    let EntityKind::Insert(i) = &e.kind else {
        unreachable!()
    };
    let extent = i.extent.unwrap();
    assert!(near(extent.max[0], 180.0), "{extent:?}");
    // The horizontal line drawn to 180 only, the vertical one (at 200)
    // not at all.
    let lines = drawn_lines(&d);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        near(lines[0][0], 100.0) && near(lines[0][2], 180.0),
        "{lines:?}"
    );
    // Moved again: the boundary goes with it.
    let mut e = reference(&d, h);
    if let EntityKind::Insert(i) = &mut e.kind {
        i.at = [0.0, 0.0];
    }
    d.place(&mut e);
    d.model.replace(e);
    let ring = space_boundary(&d, &reference(&d, h)).unwrap();
    assert!(
        ring.iter().all(|p| p[0] >= -1e-9 && p[0] <= 80.0 + 1e-9),
        "{ring:?}"
    );
}

#[test]
fn off_shows_the_reference_whole_and_delete_takes_the_boundary_out() {
    let (mut d, h) = drawing();
    let boundary = Boundary::Polygon(vec![[0.0, -20.0], [40.0, -20.0], [40.0, 20.0], [0.0, 20.0]]);
    set_clip(&mut d, &SpaceId::Model, h, &boundary, false).unwrap();
    assert_eq!(drawn_lines(&d).len(), 1);
    set_clip_on(&mut d, &SpaceId::Model, h, false).unwrap();
    assert_eq!(drawn_lines(&d).len(), 2);
    assert!(reference(&d, h).common.xclip.is_some());
    set_clip_on(&mut d, &SpaceId::Model, h, true).unwrap();
    // Inverted: what is outside, the horizontal line from 40 and the
    // whole vertical one.
    set_clip(&mut d, &SpaceId::Model, h, &boundary, true).unwrap();
    let lines = drawn_lines(&d);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(delete_clip(&mut d, &SpaceId::Model, h).unwrap());
    assert!(reference(&d, h).common.xclip.is_none());
    assert!(!delete_clip(&mut d, &SpaceId::Model, h).unwrap());
    assert!(set_clip_on(&mut d, &SpaceId::Model, h, true).is_err());
}

#[test]
fn generate_polyline_draws_the_boundary_and_a_polyline_gives_one() {
    let (mut d, h) = drawing();
    set_clip(
        &mut d,
        &SpaceId::Model,
        h,
        &Boundary::Rectangle([10.0, -5.0], [60.0, 5.0]),
        false,
    )
    .unwrap();
    let p = boundary_polyline(&mut d, &SpaceId::Model, h).unwrap();
    let e = reference(&d, p);
    let points = polyline_boundary(&e).unwrap();
    assert_eq!(points.len(), 4);
    assert!(points.contains(&[60.0, 5.0]), "{points:?}");
    assert!(polyline_boundary(&reference(&d, h)).is_err());
}

#[test]
fn the_clip_frame_is_the_header_s_and_a_new_drawing_s_is_shown_not_plotted() {
    assert_eq!(clip_frame(&Drafting::new().header), ClipFrame::Shown);
    let (mut d, h) = drawing();
    set_clip_frame(d.header_mut(), ClipFrame::Shown);
    set_clip(
        &mut d,
        &SpaceId::Model,
        h,
        &Boundary::Rectangle([0.0, -20.0], [40.0, 20.0]),
        false,
    )
    .unwrap();
    // The frame: a closed ring of five points, the line's piece besides.
    let lines = drawn_lines(&d);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().any(|l| l.len() == 10));
    set_clip_frame(d.header_mut(), ClipFrame::Hidden);
    assert_eq!(clip_frame(&d.header), ClipFrame::Hidden);
    assert_eq!(drawn_lines(&d).len(), 1);
    set_clip_frame(d.header_mut(), ClipFrame::Plotted);
    let text = write(&d, &WriteOptions::default());
    assert!(text.contains("$XCLIPFRAME\n280\n1\n"), "{text}");
    let back = read(text.as_bytes()).unwrap().drafting;
    assert_eq!(clip_frame(&back.header), ClipFrame::Plotted);
}

#[test]
fn a_clip_goes_round_through_dxf_as_a_spatial_filter() {
    let (mut d, h) = drawing();
    let boundary = Boundary::Polygon(vec![[0.0, -20.0], [40.0, -20.0], [20.0, 20.0]]);
    set_clip(&mut d, &SpaceId::Model, h, &boundary, true).unwrap();
    let text = write(&d, &WriteOptions::default());
    assert!(text.contains("SPATIAL_FILTER"), "{text}");
    assert!(text.contains("ACAD_FILTER"), "{text}");
    assert!(text.contains(INVERTED_RECORD), "{text}");
    assert!(text.contains("AcDbSpatialFilter"), "{text}");
    let back = read(text.as_bytes()).unwrap().drafting;
    let e = back
        .model
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Insert(_)))
        .unwrap()
        .clone();
    let clip = e.common.xclip.as_deref().expect("the clip read");
    assert!(clip.inverted);
    assert!(clip.on);
    assert_eq!(clip.boundary.len(), 3);
    assert!(clip.boundary.contains(&[20.0, 20.0]), "{:?}", clip.boundary);
    // Written again, one filter, not two; deleted, none.
    let again = write(&back, &WriteOptions::default());
    assert_eq!(again.matches("  0\nSPATIAL_FILTER\n").count(), 1, "{again}");
    let mut back = back;
    let handle = e.handle;
    delete_clip(&mut back, &SpaceId::Model, handle).unwrap();
    let gone = write(&back, &WriteOptions::default());
    assert_eq!(gone.matches("  0\nSPATIAL_FILTER\n").count(), 0, "{gone}");
    let read_again = read(gone.as_bytes()).unwrap().drafting;
    assert!(read_again.model.iter().all(|e| e.common.xclip.is_none()));
}

#[test]
fn a_clipped_reference_snaps_only_where_it_shows() {
    use crate::command::Ucs;
    use crate::snap::{SnapAsk, SnapKind, SnapSettings, snap_in};
    let (mut d, h) = drawing();
    set_clip(
        &mut d,
        &SpaceId::Model,
        h,
        &Boundary::Rectangle([-10.0, -20.0], [40.0, 20.0]),
        false,
    )
    .unwrap();
    let settings = SnapSettings {
        running: vec![SnapKind::Endpoint],
        tracking: false,
        polar: false,
        ..SnapSettings::default()
    };
    let ask = |cursor: P2| SnapAsk {
        cursor,
        aperture: 1.0,
        base: None,
        only: None,
        acquired: &[],
        ucs: Ucs::WORLD,
        settings: &settings,
    };
    // The vertical line's end at 50,10 is outside: no endpoint there.
    let s = snap_in(&d.tables, &d.model, &ask([50.2, 10.2]));
    assert_ne!(s.snap, Some(SnapKind::Endpoint), "{:?}", s.point);
    // The horizontal line's start at the origin is inside.
    let s = snap_in(&d.tables, &d.model, &ask([0.2, 0.2]));
    assert_eq!(s.snap, Some(SnapKind::Endpoint));
    assert_eq!(s.point, [0.0, 0.0]);
}
