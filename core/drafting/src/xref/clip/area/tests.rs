// SPDX-License-Identifier: MIT
//! Picks, windows, crossings and extents of clipped references
//! (mitcad#5314): a rectangular, a polygonal and an inverted clip, a turned
//! and scaled array of clipped copies, a block of one line, and a clip read
//! back from DXF.

use super::*;
use crate::blocks::Originals;
use crate::dxf::{WriteOptions, read, write};
use crate::entity::{Entity, EntityKind, Line};
use crate::handle::Handle;
use crate::select::{WindowKind, in_window, under};
use crate::space::{Drafting, SpaceId};
use crate::xref::clip::{Boundary, set_clip};

/// The pick aperture of these tests.
const APERTURE: f64 = 0.75;

/// A drawing with a block of these lines (its base point at the origin)
/// and one reference of it at the origin; the reference's handle.
fn drawing_of(lines: &[(P2, P2)]) -> (Drafting, Handle) {
    let mut d = Drafting::new();
    let mut handles = Vec::new();
    for (start, end) in lines {
        let common = d.new_common();
        let kind = EntityKind::Line(Line {
            start: *start,
            end: *end,
        });
        handles.push(d.add(&SpaceId::Model, common, kind).unwrap());
    }
    let (_, reference) = d
        .define_block(
            &SpaceId::Model,
            "Plate",
            [0.0, 0.0],
            &handles,
            Originals::Convert,
        )
        .unwrap();
    (d, reference.expect("the reference made"))
}

/// A block of a square's sides, 0,0 to 100,100.
fn plate() -> (Drafting, Handle) {
    drawing_of(&[
        ([0.0, 0.0], [100.0, 0.0]),
        ([100.0, 0.0], [100.0, 100.0]),
        ([100.0, 100.0], [0.0, 100.0]),
        ([0.0, 100.0], [0.0, 0.0]),
    ])
}

fn clip(d: &mut Drafting, h: Handle, boundary: Boundary, inverted: bool) {
    set_clip(d, &SpaceId::Model, h, &boundary, inverted).unwrap();
}

fn reference(d: &Drafting, h: Handle) -> Entity {
    (**d.model.get(h).unwrap()).clone()
}

/// Whether a click at `p` takes the reference.
fn picks(d: &Drafting, h: Handle, p: P2) -> bool {
    under(d, &SpaceId::Model, p, APERTURE).contains(&h)
}

/// Whether a window (or a crossing) from `a` to `b` takes the reference.
fn takes(d: &Drafting, h: Handle, a: P2, b: P2, kind: WindowKind) -> bool {
    in_window(d, &SpaceId::Model, a, b, kind).contains(&h)
}

/// The reference's extent, checked to be the space's extent too (its
/// spatial index, Zoom Extents).
fn extent(d: &Drafting, h: Handle) -> Rect {
    let EntityKind::Insert(i) = &reference(d, h).kind else {
        unreachable!()
    };
    let extent = i.extent.expect("an extent");
    assert_eq!(d.model.bounds(), Some(extent));
    extent
}

fn assert_rect(r: Rect, min: P2, max: P2) {
    let near = |a: P2, b: P2| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
    assert!(near(r.min, min) && near(r.max, max), "{r:?}");
}

#[test]
fn a_rectangular_clip_is_found_where_it_shows() {
    let (mut d, h) = plate();
    clip(
        &mut d,
        h,
        Boundary::Rectangle([0.0, 0.0], [50.0, 50.0]),
        false,
    );
    assert_rect(extent(&d, h), [0.0, 0.0], [50.0, 50.0]);
    assert!(reference(&d, h).clip_area.is_some());
    // Picked inside what shows and at its side, not in the block's
    // hidden part.
    assert!(picks(&d, h, [25.0, 25.0]));
    assert!(picks(&d, h, [50.5, 25.0]));
    assert!(!picks(&d, h, [52.0, 25.0]));
    assert!(!picks(&d, h, [75.0, 75.0]));
    assert!(!picks(&d, h, [25.0, 75.0]));
    // A window round what shows takes it; one short of it does not.
    let window = WindowKind::Window;
    assert!(takes(&d, h, [-1.0, -1.0], [51.0, 51.0], window));
    assert!(!takes(&d, h, [-1.0, -1.0], [40.0, 60.0], window));
    // A crossing over what shows takes it; one in the hidden part only
    // does not.
    let crossing = WindowKind::Crossing;
    assert!(takes(&d, h, [40.0, 40.0], [60.0, 60.0], crossing));
    assert!(!takes(&d, h, [60.0, 60.0], [90.0, 90.0], crossing));
}

#[test]
fn a_polygonal_clip_is_found_within_its_boundary_not_its_box() {
    let (mut d, h) = plate();
    // A triangle pointing into the block from its right: it shows the
    // triangle 80,50 / 100,15 / 100,85.
    let triangle = vec![[80.0, 50.0], [120.0, -20.0], [120.0, 120.0]];
    clip(&mut d, h, Boundary::Polygon(triangle), false);
    // Its extent is the triangle's, not the boundary's box within the
    // block's (80,0 to 100,100).
    assert_rect(extent(&d, h), [80.0, 15.0], [100.0, 85.0]);
    assert!(picks(&d, h, [95.0, 50.0]));
    assert!(picks(&d, h, [100.5, 50.0]));
    assert!(!picks(&d, h, [102.0, 50.0]));
    // Within the boundary's box and the block's, outside the triangle.
    assert!(!picks(&d, h, [85.0, 20.0]));
    assert!(!picks(&d, h, [85.0, 80.0]));
    assert!(!picks(&d, h, [50.0, 50.0]));
    let window = WindowKind::Window;
    assert!(takes(&d, h, [79.0, 14.0], [101.0, 86.0], window));
    assert!(!takes(&d, h, [79.0, 20.0], [101.0, 86.0], window));
    let crossing = WindowKind::Crossing;
    // Wholly within what shows.
    assert!(takes(&d, h, [90.0, 45.0], [92.0, 55.0], crossing));
    // Over its lower corner.
    assert!(takes(&d, h, [99.0, 10.0], [110.0, 20.0], crossing));
    // In the boundary's box, beside the triangle.
    assert!(!takes(&d, h, [84.0, 18.0], [88.0, 22.0], crossing));
    assert!(!takes(&d, h, [84.0, 78.0], [88.0, 82.0], crossing));
}

#[test]
fn an_inverted_clip_is_found_outside_its_boundary() {
    let (mut d, h) = plate();
    // A hole in the middle: the frame round it shows.
    clip(
        &mut d,
        h,
        Boundary::Rectangle([25.0, 25.0], [75.0, 75.0]),
        true,
    );
    assert_rect(extent(&d, h), [0.0, 0.0], [100.0, 100.0]);
    assert!(picks(&d, h, [10.0, 10.0]));
    assert!(picks(&d, h, [50.0, 90.0]));
    assert!(picks(&d, h, [50.0, 75.5]));
    assert!(!picks(&d, h, [50.0, 50.0]));
    assert!(!picks(&d, h, [30.0, 70.0]));
    let window = WindowKind::Window;
    assert!(takes(&d, h, [-1.0, -1.0], [101.0, 101.0], window));
    assert!(!takes(&d, h, [-1.0, -1.0], [101.0, 90.0], window));
    let crossing = WindowKind::Crossing;
    // Wholly in the hole.
    assert!(!takes(&d, h, [40.0, 40.0], [60.0, 60.0], crossing));
    // Over the hole's side.
    assert!(takes(&d, h, [70.0, 40.0], [80.0, 60.0], crossing));
    // Wholly in the frame.
    assert!(takes(&d, h, [5.0, 40.0], [15.0, 60.0], crossing));

    // Inverted over the block's whole left half: the right half shows,
    // and the extent is that half's, not the block's.
    clip(
        &mut d,
        h,
        Boundary::Rectangle([-10.0, -10.0], [50.0, 110.0]),
        true,
    );
    assert_rect(extent(&d, h), [50.0, 0.0], [100.0, 100.0]);
    assert!(picks(&d, h, [75.0, 50.0]));
    assert!(!picks(&d, h, [25.0, 50.0]));
    assert!(takes(&d, h, [49.0, -1.0], [101.0, 101.0], window));
    assert!(!takes(&d, h, [10.0, 40.0], [20.0, 60.0], crossing));
    assert!(takes(&d, h, [40.0, 40.0], [60.0, 60.0], crossing));
}

#[test]
fn a_turned_and_scaled_array_is_found_by_each_copy_s_shown_part() {
    let (mut d, h) = plate();
    // Turned a quarter, scaled 2, three columns 300 apart: the block's
    // x,y lies at -2y, 2x + 300 per column.
    let mut e = reference(&d, h);
    if let EntityKind::Insert(i) = &mut e.kind {
        i.rotation = std::f64::consts::FRAC_PI_2;
        i.scale = [2.0, 2.0];
        i.columns = 3;
        i.column_spacing = 300.0;
    }
    e.common.xclip = Some(Box::new(XClip::new(vec![[0.0, 0.0], [50.0, 50.0]], false)));
    d.place(&mut e);
    d.model.replace(e);
    // Each copy shows -100..0 by 0..100, the next 300 higher.
    assert_rect(extent(&d, h), [-100.0, 0.0], [0.0, 700.0]);
    assert!(picks(&d, h, [-50.0, 50.0]));
    assert!(picks(&d, h, [-50.0, 350.0]));
    assert!(picks(&d, h, [-50.0, 650.0]));
    // The first and the second copy's hidden parts within the extent, and
    // between the copies.
    assert!(!picks(&d, h, [-50.0, 150.0]));
    assert!(!picks(&d, h, [-50.0, 450.0]));
    assert!(!picks(&d, h, [-50.0, 250.0]));
    // Beside the third copy's hidden part, outside the extent.
    assert!(!picks(&d, h, [-150.0, 650.0]));
    let window = WindowKind::Window;
    assert!(takes(&d, h, [-101.0, -1.0], [1.0, 701.0], window));
    assert!(!takes(&d, h, [-101.0, 599.0], [1.0, 701.0], window));
    let crossing = WindowKind::Crossing;
    assert!(takes(&d, h, [-60.0, 640.0], [-40.0, 660.0], crossing));
    assert!(!takes(&d, h, [-160.0, 640.0], [-140.0, 660.0], crossing));
    assert!(!takes(&d, h, [-60.0, 440.0], [-40.0, 460.0], crossing));

    // Moved: what it shows goes with it, nothing worked out again.
    let mut e = reference(&d, h);
    let area = e.clip_area.clone();
    if let EntityKind::Insert(i) = &mut e.kind {
        i.at = [1000.0, 0.0];
    }
    d.place(&mut e);
    assert_eq!(e.clip_area, area);
    d.model.replace(e);
    assert!(picks(&d, h, [950.0, 650.0]));
    assert!(!picks(&d, h, [-50.0, 650.0]));
}

#[test]
fn a_block_of_one_line_is_found_by_the_part_it_shows() {
    let (mut d, h) = drawing_of(&[([0.0, 0.0], [100.0, 0.0])]);
    clip(
        &mut d,
        h,
        Boundary::Rectangle([20.0, -10.0], [60.0, 10.0]),
        false,
    );
    assert_rect(extent(&d, h), [20.0, 0.0], [60.0, 0.0]);
    assert!(picks(&d, h, [40.0, 0.5]));
    assert!(!picks(&d, h, [80.0, 0.0]));
    assert!(takes(&d, h, [19.0, -1.0], [61.0, 1.0], WindowKind::Window));
    assert!(!takes(
        &d,
        h,
        [70.0, -1.0],
        [90.0, 1.0],
        WindowKind::Crossing
    ));
}

#[test]
fn a_clip_read_from_dxf_is_found_where_it_shows() {
    let (mut d, h) = plate();
    let triangle = vec![[80.0, 50.0], [120.0, -20.0], [120.0, 120.0]];
    clip(&mut d, h, Boundary::Polygon(triangle), false);
    let text = write(&d, &WriteOptions::default());
    let back = read(text.as_bytes()).unwrap().drafting;
    let e = back
        .model
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Insert(_)))
        .unwrap()
        .clone();
    assert_eq!(e.clip_area, reference(&d, h).clip_area);
    assert_rect(extent(&back, e.handle), [80.0, 15.0], [100.0, 85.0]);
    assert!(picks(&back, e.handle, [95.0, 50.0]));
    assert!(!picks(&back, e.handle, [85.0, 20.0]));
}
