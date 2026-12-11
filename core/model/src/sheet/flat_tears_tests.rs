// SPDX-License-Identifier: MIT
//! A Tear's slit on the Flat Pattern as one cut line (mitcad#4052), on
//! hand-made outlines with no kernel: a 60 x 20 blank with a slit the
//! Tear's clearance wide from its edge x = 60 in along y = 16, 5 deep.

use super::super::{MaterialRegionExt, SheetCurveId, SheetLoop, SheetRegion, SheetSegment};
use super::*;

const C: f64 = TEAR_CLEARANCE;

fn line(start: P2, end: P2) -> SegmentGeometry {
    SegmentGeometry::Line { start, end }
}

/// The blank's outline counter-clockwise from the origin, the slit's
/// notch between y = 16 and y = 16 + C from x = 60 back to x = 55.
fn notched() -> Vec<SegmentGeometry> {
    let points = [
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 16.0],
        [55.0, 16.0],
        [55.0, 16.0 + C],
        [60.0, 16.0 + C],
        [60.0, 20.0],
        [0.0, 20.0],
    ];
    (0..points.len())
        .map(|i| line(points[i], points[(i + 1) % points.len()]))
        .collect()
}

fn close(a: P2, b: P2) -> bool {
    length(sub(a, b)) <= 1e-12
}

#[test]
fn a_slit_the_clearance_wide_is_one_cut_line_across_a_closed_mouth() {
    let (pieces, tears) = collapsed(notched());
    assert_eq!(tears.len(), 1, "{tears:?}");
    let tear = &tears[0];
    assert!(close(tear.start, [60.0, 16.0 + C / 2.0]), "{tear:?}");
    assert!(close(tear.end, [55.0, 16.0 + C / 2.0]), "{tear:?}");
    assert!((tear.length - 5.0).abs() <= 1e-12, "{tear:?}");
    // The two sides of the slit and its bottom are gone; the outline runs
    // across the mouth on the edge x = 60, the blank's 4 sides.
    assert_eq!(pieces.len(), 4, "{pieces:?}");
    assert!(
        pieces.contains(&line([60.0, 0.0], [60.0, 20.0])),
        "{pieces:?}"
    );
    for piece in &pieces {
        let (a, b) = ends(piece).expect("lines");
        assert!(
            (a[0] - 55.0).abs() > 1e-9 && (b[0] - 55.0).abs() > 1e-9,
            "{piece:?}"
        );
    }
    let mut at = ends(&pieces[0]).expect("a line").0;
    for piece in &pieces {
        let (a, b) = ends(piece).expect("lines");
        assert!(close(a, at), "{pieces:?}");
        at = b;
    }
    assert!(close(at, ends(&pieces[0]).expect("a line").0));
}

#[test]
fn a_slit_whose_sides_differ_keeps_the_longer_side_to_the_mouth() {
    // The bend's side runs on past the material beside it (to x = 70),
    // as a flange's wall does; its edge x = 70 runs the other way round.
    // The slit's first side, (60, 16) to (55, 16), stays and is joined
    // with the piece before it into one 15 long.
    let mut pieces = notched();
    pieces[1] = line([60.0, 0.0], [70.0, 0.0]);
    pieces.insert(2, line([70.0, 16.0], [70.0, 0.0]));
    pieces.insert(3, line([70.0, 16.0], [60.0, 16.0]));
    assert!(pieces.contains(&line([60.0, 16.0], [55.0, 16.0])));
    let pieces = joined(pieces);
    let (closed, tears) = collapsed(pieces);
    assert_eq!(tears.len(), 1, "{tears:?}");
    assert!((tears[0].length - 5.0).abs() <= 1e-12, "{tears:?}");
    assert!(
        closed.contains(&line([70.0, 16.0], [60.0, 16.0])),
        "{closed:?}"
    );
}

#[test]
fn notches_of_other_sizes_are_kept() {
    // Twice the clearance wide: an ordinary notch, cut as it is.
    let mut pieces = notched();
    pieces[3] = line([55.0, 16.0], [55.0, 16.0 + 2.0 * C]);
    pieces[4] = line([55.0, 16.0 + 2.0 * C], [60.0, 16.0 + 2.0 * C]);
    pieces[5] = line([60.0, 16.0 + 2.0 * C], [60.0, 20.0]);
    let (kept, tears) = collapsed(pieces.clone());
    assert!(tears.is_empty());
    assert_eq!(kept, pieces);
}

#[test]
fn the_flat_pattern_lists_each_tear() {
    let segments = notched()
        .into_iter()
        .enumerate()
        .map(|(i, geometry)| SheetSegment {
            id: SheetCurveId::Generated {
                feature: "F3".parse().expect("a uid"),
                slot: 20 + i as u32,
            },
            geometry,
        })
        .collect();
    let region = MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop { segments }],
    })
    .expect("a region");
    let found = tears(&[region]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!((found[0].length - 5.0).abs() <= 1e-12, "{found:?}");
}

/// The notched blank as a Flat Pattern's region, its top edge `top`.
fn region_with_top(top: SegmentGeometry) -> MaterialRegion {
    let mut pieces = notched();
    pieces[6] = top;
    let segments = pieces
        .into_iter()
        .enumerate()
        .map(|(i, geometry)| SheetSegment {
            id: SheetCurveId::Generated {
                feature: "F3".parse().expect("a uid"),
                slot: 20 + i as u32,
            },
            geometry,
        })
        .collect();
    MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop { segments }],
    })
    .expect("a region")
}

fn piece_length(piece: &super::super::flat_dxf::FlatPiece) -> f64 {
    use super::super::flat_dxf::FlatPiece;
    match piece {
        FlatPiece::Line(a, b) => length(sub(*b, *a)),
        FlatPiece::Arc { radius, sweep, .. } => radius * sweep,
        FlatPiece::Polyline(points) => points.windows(2).map(|w| length(sub(w[1], w[0]))).sum(),
    }
}

#[test]
fn the_cut_sheets_outline_is_closed_across_a_tears_mouth() {
    // mitcad#4188: one loop of the blank's 4 sides, no piece of the slit
    // (none shorter than 0.001 mm); the tear is the Flat Pattern's line.
    let region = region_with_top(line([60.0, 20.0], [0.0, 20.0]));
    let loops =
        super::super::flat_dxf::outline_loops(std::slice::from_ref(&region)).expect("an outline");
    assert_eq!(loops.len(), 1, "{loops:?}");
    assert!(loops[0].outer);
    assert_eq!(loops[0].pieces.len(), 4, "{loops:?}");
    for piece in &loops[0].pieces {
        assert!(piece_length(piece) > 1e-3, "{piece:?}");
    }
    assert!(
        loops[0]
            .pieces
            .contains(&super::super::flat_dxf::FlatPiece::Line(
                [60.0, 0.0],
                [60.0, 20.0]
            ))
    );
    assert_eq!(tears(&[region]).len(), 1);
}

#[test]
fn a_loop_with_a_curve_is_closed_across_a_tears_mouth_too() {
    // The top a half ellipse from (60, 20) over (30, 25) to (0, 20): kept
    // as points along it, the slit closed as on a loop of lines.
    let region = region_with_top(SegmentGeometry::EllipseArc {
        center: [30.0, 20.0],
        major_radius: 30.0,
        minor_radius: 5.0,
        rotation: 0.0,
        start_angle: 0.0,
        end_angle: std::f64::consts::PI,
    });
    let loops =
        super::super::flat_dxf::outline_loops(std::slice::from_ref(&region)).expect("an outline");
    assert_eq!(loops.len(), 1, "{loops:?}");
    assert_eq!(loops[0].pieces.len(), 4, "{loops:?}");
    for piece in &loops[0].pieces {
        assert!(piece_length(piece) > 1e-3, "{piece:?}");
    }
    assert_eq!(
        loops[0]
            .pieces
            .iter()
            .filter(|p| matches!(p, super::super::flat_dxf::FlatPiece::Polyline(_)))
            .count(),
        1
    );
    assert_eq!(tears(&[region]).len(), 1);
}

#[test]
fn a_notch_wider_than_the_slit_stays_in_the_cut_sheets_outline() {
    // Twice the clearance wide: an ordinary notch, its 8 pieces kept.
    let mut pieces = notched();
    pieces[3] = line([55.0, 16.0], [55.0, 16.0 + 2.0 * C]);
    pieces[4] = line([55.0, 16.0 + 2.0 * C], [60.0, 16.0 + 2.0 * C]);
    pieces[5] = line([60.0, 16.0 + 2.0 * C], [60.0, 20.0]);
    let segments = pieces
        .into_iter()
        .enumerate()
        .map(|(i, geometry)| SheetSegment {
            id: SheetCurveId::Generated {
                feature: "F3".parse().expect("a uid"),
                slot: 20 + i as u32,
            },
            geometry,
        })
        .collect();
    let region = MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop { segments }],
    })
    .expect("a region");
    let loops = super::super::flat_dxf::outline_loops(&[region]).expect("an outline");
    assert_eq!(loops[0].pieces.len(), 8, "{loops:?}");
}
