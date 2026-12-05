// SPDX-License-Identifier: MIT
//! A double bend's Extend (mitcad#3266) with no kernel: which face falls
//! short at each end of the span, and the outline of an extension at one
//! end of a boundary in its port frame's operation coordinates (the
//! boundary on `x = 0`, the face's material at `x < 0`). The extensions
//! built, united and bent are checked with OCCT by the CLI fixture
//! `sheet_double_bend_extend`.

use super::*;

fn close(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9)
}

#[test]
fn the_face_that_falls_short_is_found_at_each_end() {
    // The same span: nothing to extend (the double bend as before).
    assert_eq!(
        shortfalls(20.0, (0.0, 20.0)).unwrap(),
        [Short::Neither, Short::Neither]
    );
    // Within rounding of the same span: still nothing.
    assert_eq!(
        shortfalls(20.0, (1e-9, 20.0 - 1e-9)).unwrap(),
        [Short::Neither, Short::Neither]
    );
    // The cut face shorter at both ends.
    assert_eq!(
        shortfalls(20.0, (5.0, 15.0)).unwrap(),
        [Short::Cut, Short::Cut]
    );
    // The fixed face shorter at both ends.
    assert_eq!(
        shortfalls(20.0, (-5.0, 25.0)).unwrap(),
        [Short::Fixed, Short::Fixed]
    );
    // Staggered: each face falls short at one end.
    assert_eq!(
        shortfalls(24.0, (5.0, 35.0)).unwrap(),
        [Short::Cut, Short::Fixed]
    );
    assert_eq!(
        shortfalls(20.0, (0.0, 12.0)).unwrap(),
        [Short::Neither, Short::Cut]
    );
}

#[test]
fn edges_that_do_not_lie_side_by_side_are_refused() {
    for span in [(45.0, 59.0), (20.0, 30.0), (-10.0, 0.0)] {
        let message = shortfalls(20.0, span).unwrap_err();
        assert!(message.contains("do not lie side by side"), "{message}");
    }
}

#[test]
fn a_perpendicular_extension_is_a_rectangle_as_deep_as_the_side() {
    // The lower end: from the span's end 5 below the boundary's, back 25
    // along the face's side.
    let outline = end_outline([0.0, -5.0], [0.0, 0.0], [-25.0, 0.0], [-1.0, 0.0]).unwrap();
    assert!(
        close(
            &outline,
            &[[0.0, -5.0], [0.0, 0.0], [-25.0, 0.0], [-25.0, -5.0]]
        ),
        "{outline:?}"
    );
    assert!((area(&outline) - 125.0).abs() < 1e-9);
    // The upper end of a 10 mm boundary, the span to 15.
    let outline = end_outline([0.0, 15.0], [0.0, 10.0], [-25.0, 10.0], [-1.0, 0.0]).unwrap();
    assert!(
        close(
            &outline,
            &[[0.0, 15.0], [0.0, 10.0], [-25.0, 10.0], [-25.0, 15.0]]
        ),
        "{outline:?}"
    );
}

#[test]
fn an_aligned_extension_follows_the_other_side() {
    // A side that runs away from the boundary 1 in 6: the new side widens
    // the face to 5 + 25/6 at the side's depth.
    let dir = g2::unit([-6.0, -1.0]);
    let outline = end_outline([0.0, -5.0], [0.0, 0.0], [-25.0, 0.0], dir).unwrap();
    assert!(
        close(
            &outline,
            &[
                [0.0, -5.0],
                [0.0, 0.0],
                [-25.0, 0.0],
                [-25.0, -5.0 - 25.0 / 6.0]
            ]
        ),
        "{outline:?}"
    );
    assert!((area(&outline) - 25.0 * (5.0 + 5.0 + 25.0 / 6.0) / 2.0).abs() < 1e-9);
    // A side that closes in 1 in 3 meets the face's side 15 back: the
    // extension ends there, a triangle.
    let dir = g2::unit([-3.0, 1.0]);
    let outline = end_outline([0.0, -5.0], [0.0, 0.0], [-30.0, 0.0], dir).unwrap();
    assert!(
        close(&outline, &[[0.0, -5.0], [0.0, 0.0], [-15.0, 0.0]]),
        "{outline:?}"
    );
    // ... and exactly at the side's far end.
    let outline = end_outline([0.0, -5.0], [0.0, 0.0], [-15.0, 0.0], dir).unwrap();
    assert!(
        close(&outline, &[[0.0, -5.0], [0.0, 0.0], [-15.0, 0.0]]),
        "{outline:?}"
    );
}

#[test]
fn a_face_that_goes_on_along_the_bend_line_is_refused() {
    // The side at the boundary's end runs on along the line, or outward.
    for s in [[0.0, -8.0], [5.0, 0.0]] {
        let message = end_outline([0.0, -5.0], [0.0, 0.0], s, [-1.0, 0.0]).unwrap_err();
        assert!(message.contains("goes on along the bend line"), "{message}");
    }
    // A new side along the bend line has no end.
    let message = end_outline([0.0, -5.0], [0.0, 0.0], [-25.0, 0.0], [0.0, -1.0]).unwrap_err();
    assert!(message.contains("choose Perpendicular"), "{message}");
}
