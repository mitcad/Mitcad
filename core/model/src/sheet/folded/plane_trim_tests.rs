// SPDX-License-Identifier: MIT
//! Where Sheet Cut to a plane cuts a panel's chart (mitcad#2675): the line
//! on the surface that reaches further past the plane, so both surfaces
//! keep to its kept side. The trim itself and the Flat Pattern are covered
//! by the CLI fixture `sheet_cut_plane`.

use super::*;

const COS70: f64 = 0.342_020_143_325_668_7;
const SIN70: f64 = 0.939_692_620_785_908_4;

/// A wall rising at 70 degrees from the edge y = 0 of a base in z = 0,
/// leaning out towards -y: its chart's x along the edge, y up the wall.
/// `front_inner`: the front surface is the one towards the bend's centre
/// (the inside of the enclosure), the back a thickness further out.
fn wall(front_inner: bool) -> (SketchFrame, MaterialParity) {
    let up = [0.0, -COS70, SIN70];
    let out = [0.0, -SIN70, -COS70];
    if front_inner {
        // x × y = (1,0,0) × up = (0, -SIN70, -COS70): out, the back's side.
        (
            SketchFrame {
                origin: [0.0, 0.0, 0.0],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: up,
            },
            MaterialParity::Positive,
        )
    } else {
        // The outer surface: the frame a thickness out, its back inwards.
        (
            SketchFrame {
                origin: out,
                x_axis: [1.0, 0.0, 0.0],
                y_axis: up,
            },
            MaterialParity::Negative,
        )
    }
}

/// The height of a chart point of `frame` and the same point a thickness
/// along the material.
fn heights(frame: &SketchFrame, parity: MaterialParity, t: f64, p: [f64; 2]) -> (f64, f64) {
    let at = |s: f64| {
        let n = frame.normal();
        frame.origin[2] + p[0] * frame.x_axis[2] + p[1] * frame.y_axis[2] + s * parity.sign() * n[2]
    };
    (at(0.0), at(t))
}

#[test]
fn an_inclined_wall_keeps_both_surfaces_below_the_plane() {
    // The plane z = 30, its normal up: the material above goes.
    for front_inner in [true, false] {
        let (frame, parity) = wall(front_inner);
        let cut = chart_cut(&frame, parity, 1.0, [0.0, 0.0, 30.0], [0.0, 0.0, -1.0])
            .expect("the wall crosses the plane");
        // The cut runs along the wall's width: normal along -y of the chart.
        assert!(cut.normal[0].abs() < 1e-12, "{cut:?}");
        assert!((cut.normal[1] + 1.0).abs() < 1e-12, "{cut:?}");
        // A point of the line, at right angles to the material through
        // both surfaces: the inner surface on the plane, the outer one
        // lower by the thickness times cos 70.
        let p = [5.0, -cut.offset];
        assert!(cut.depth(p).abs() < 1e-12);
        let (front, back) = heights(&frame, parity, 1.0, p);
        let (inner, outer) = if front_inner {
            (front, back)
        } else {
            (back, front)
        };
        assert!((inner - 30.0).abs() < 1e-9, "inner {inner}");
        assert!((inner - outer - COS70).abs() < 1e-9, "outer {outer}");
        // Below the line is kept, above taken away.
        assert!(cut.depth([5.0, -cut.offset - 1.0]) < 0.0);
        assert!(cut.depth([5.0, -cut.offset + 1.0]) > 0.0);
    }
}

#[test]
fn a_flipped_plane_keeps_the_other_side() {
    let (frame, parity) = wall(true);
    let cut = chart_cut(&frame, parity, 1.0, [0.0, 0.0, 30.0], [0.0, 0.0, 1.0])
        .expect("the wall crosses the plane");
    // Both surfaces keep z >= 30: the outer one, lower, sets the line.
    let p = [0.0, cut.offset];
    assert!(cut.depth(p).abs() < 1e-12);
    let (inner, outer) = heights(&frame, parity, 1.0, p);
    assert!((outer - 30.0).abs() < 1e-9, "outer {outer}");
    assert!((inner - outer - COS70).abs() < 1e-9, "inner {inner}");
    assert!(cut.depth([0.0, cut.offset + 1.0]) < 0.0);
}

#[test]
fn a_wall_at_right_angles_is_cut_on_the_plane_on_both_surfaces() {
    let frame = SketchFrame {
        origin: [0.0, 0.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 0.0, 1.0],
    };
    let cut = chart_cut(
        &frame,
        MaterialParity::Positive,
        2.0,
        [0.0, 0.0, 30.0],
        [0.0, 0.0, -1.0],
    )
    .expect("the wall crosses the plane");
    let p = [3.0, 30.0];
    assert!(cut.depth(p).abs() < 1e-12, "{cut:?}");
    let (front, back) = heights(&frame, MaterialParity::Positive, 2.0, p);
    assert!((front - 30.0).abs() < 1e-12 && (back - 30.0).abs() < 1e-12);
}

#[test]
fn a_panel_parallel_to_the_plane_has_no_line() {
    // The base in z in [0, 1], its back up.
    let frame = SketchFrame {
        origin: [0.0, 0.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 1.0, 0.0],
    };
    let parity = MaterialParity::Positive;
    // Above it: the whole panel kept, 4 mm short of the plane.
    let kept = chart_cut(&frame, parity, 1.0, [0.0, 0.0, 5.0], [0.0, 0.0, -1.0]);
    assert!(
        matches!(kept, Err(d) if (d - 4.0).abs() < 1e-12),
        "{kept:?}"
    );
    // Through its thickness: the back passes the plane by 0.5.
    let through = chart_cut(&frame, parity, 1.0, [0.0, 0.0, 0.5], [0.0, 0.0, -1.0]);
    assert!(
        matches!(through, Err(d) if (d + 0.5).abs() < 1e-12),
        "{through:?}"
    );
}
