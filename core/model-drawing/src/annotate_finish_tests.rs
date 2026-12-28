// SPDX-License-Identifier: MIT
//! Surface finish symbols on an edge's extension line, square to their
//! edge, turned and on the sheet; frames' and weld symbols' arrows on an
//! edge's extension line (mitcad#4170). A 40 mm edge of the view runs from
//! the sheet's (100, 100) to (140, 100) at 1:1.

use super::*;

const H: f64 = DIMENSION_TEXT;

fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

fn frame(map: &ViewMap) -> Frame<'_> {
    let mut view_box = Bounds::empty();
    view_box.add([100.0, 100.0]);
    view_box.add([140.0, 120.0]);
    Frame {
        map,
        view_box,
        text: H,
        standard: Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    }
}

fn near(a: P2, b: P2) -> bool {
    len2(sub2(a, b)) < 1e-9
}

fn lines(laid: &Laid) -> Vec<(P2, P2)> {
    laid.group
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { a, b, .. } => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

fn fills(laid: &Laid) -> usize {
    laid.group
        .items
        .iter()
        .filter(|i| matches!(i, Item::Fill { .. }))
        .count()
}

/// The requirement's place and angle (radians).
fn writing(laid: &Laid) -> (P2, f64) {
    laid.group
        .items
        .iter()
        .find_map(|i| match i {
            Item::Text { at, angle, .. } => Some((*at, *angle)),
            _ => None,
        })
        .expect("a requirement")
}

/// The line along the edge's line (y 100) from `from` to `to`, if drawn.
fn extension(laid: &Laid) -> Option<(P2, P2)> {
    lines(laid)
        .into_iter()
        .find(|(a, b)| (a[1] - 100.0).abs() < 1e-9 && (b[1] - 100.0).abs() < 1e-9)
}

fn finish(stand: Option<FinishSide>, rotation: Option<f64>) -> ViewAnnotation {
    let mut a = ViewAnnotation::new(1, AnnotationType::Finish, Vec::new());
    a.finish = Some(SurfaceFinish {
        process: FinishProcess::Removal,
        text: Some("Ra 1.6".to_owned()),
        rotation,
        stand,
    });
    a
}

/// The one pick a finish takes: a model edge. An annotation's check counts
/// its picks before it reaches its finish (mitcad#4211).
fn edge_pick() -> ViewPick {
    ViewPick {
        body: "F2.b0".parse().unwrap(),
        occurrence: None,
        edge: Some("E{F2:start|F2:side(c1[c4,c2])}".parse().unwrap()),
        face: None,
        point: None,
        on_face: None,
        on_cut: None,
        drawn: None,
        side: None,
        outline: None,
        extreme: None,
        bend: None,
        crossing: None,
        along: None,
        leg: None,
    }
}

/// A symbol's legs: its first two lines, from its root.
fn legs(laid: &Laid) -> [(P2, P2); 2] {
    let l = lines(laid);
    [l[0], l[1]]
}

#[test]
fn a_finish_dragged_past_its_edges_end_draws_its_extension_line_and_follows_the_edge() {
    let map = map();
    let frame = frame(&map);
    let edge = Seen::Line([0.0, 0.0], [40.0, 0.0]);
    // On the edge's middle, standing on its left (up on the sheet).
    let mut a = finish(Some(FinishSide::Left), None);
    a.at = Some([20.0, 0.0]);
    let laid = lay_out(&a, &[edge], &frame, None, &[]).unwrap();
    assert_eq!(extension(&laid), None);
    assert!(near(legs(&laid)[0].0, [120.0, 100.0]));
    // Its tip dragged 30 mm along and 2 off: a quarter of the edge past its
    // end, on its line, with an extension line of its own from 1 mm off
    // the end to 2 mm past the tip; the symbol stands there, no leader.
    slid(&mut a, &[edge], &frame, [30.0, 2.0]);
    assert!((a.tip_along.unwrap() - 1.25).abs() < 1e-12, "{a:?}");
    let mut picked = a.clone();
    picked.picks = vec![edge_pick()];
    picked.check().unwrap();
    let laid = lay_out(&a, &[edge], &frame, None, &[]).unwrap();
    let (from, to) = extension(&laid).expect("an extension line");
    assert!(
        near(from, [141.0, 100.0]) && near(to, [152.0, 100.0]),
        "{from:?} {to:?}"
    );
    assert!(near(legs(&laid)[0].0, [150.0, 100.0]));
    assert_eq!(fills(&laid), 0, "no leader");
    // The edge twice as long in the model: a quarter past its new end.
    let long = Seen::Line([0.0, 0.0], [80.0, 0.0]);
    let laid = lay_out(&a, &[long], &frame, None, &[]).unwrap();
    let (from, to) = extension(&laid).expect("an extension line");
    assert!(
        near(from, [181.0, 100.0]) && near(to, [202.0, 100.0]),
        "{from:?} {to:?}"
    );
    assert!(near(legs(&laid)[0].0, [200.0, 100.0]));
    // Dragged back onto the edge: none.
    slid(&mut a, &[edge], &frame, [-20.0, 0.0]);
    assert!((a.tip_along.unwrap() - 0.75).abs() < 1e-12, "{a:?}");
    let laid = lay_out(&a, &[edge], &frame, None, &[]).unwrap();
    assert_eq!(extension(&laid), None);
}

#[test]
fn a_finish_stands_square_to_its_edge_and_its_rotation_turns_it() {
    let map = map();
    let frame = frame(&map);
    let (c60, s60) = (0.5, 3f64.sqrt() / 2.0);
    let (short, long) = (1.4 * H, 2.8 * H);
    // An upright edge, the sheet's (100, 100) to (100, 120); the symbol on
    // its right (away from the material on its left).
    let upright = Seen::Line([0.0, 0.0], [0.0, 20.0]);
    let mut a = finish(Some(FinishSide::Right), None);
    a.at = Some([0.0, 10.0]);
    let laid = lay_out(&a, &[upright], &frame, None, &[]).unwrap();
    let [(root, one), (root2, other)] = legs(&laid);
    assert!(near(root, [100.0, 110.0]) && near(root2, root));
    // Its legs rise to the right, square to the edge: each as far out as
    // its length's share; its long leg up the sheet, so that the
    // requirement reads from the right.
    assert!(
        near(one, [100.0 + short * s60, 110.0 - short * c60]),
        "{one:?}"
    );
    assert!(
        near(other, [100.0 + long * s60, 110.0 + long * c60]),
        "{other:?}"
    );
    let (_, angle) = writing(&laid);
    assert!(
        (angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12,
        "{angle}"
    );
    // Every line on the edge's right.
    assert!(
        lines(&laid)
            .iter()
            .all(|(p, q)| p[0] >= 100.0 - 1e-9 && q[0] >= 100.0 - 1e-9)
    );
    // On its left: its legs out to the left, reading from the right too.
    let mut left = a.clone();
    left.finish.as_mut().unwrap().stand = Some(FinishSide::Left);
    let laid = lay_out(&left, &[upright], &frame, None, &[]).unwrap();
    let [(_, one), (_, other)] = legs(&laid);
    assert!(
        near(one, [100.0 - short * s60, 110.0 - short * c60]),
        "{one:?}"
    );
    assert!(
        near(other, [100.0 - long * s60, 110.0 + long * c60]),
        "{other:?}"
    );
    assert!((writing(&laid).1 - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    // Under a level edge on its right (down the sheet): mirrored, so that
    // it reads from the bottom.
    let level = Seen::Line([0.0, 0.0], [40.0, 0.0]);
    let mut under = finish(Some(FinishSide::Right), None);
    under.at = Some([20.0, 0.0]);
    let laid = lay_out(&under, &[level], &frame, None, &[]).unwrap();
    let [(_, one), (_, other)] = legs(&laid);
    assert!(
        near(one, [120.0 - short * c60, 100.0 - short * s60]),
        "{one:?}"
    );
    assert!(
        near(other, [120.0 + long * c60, 100.0 - long * s60]),
        "{other:?}"
    );
    assert!(writing(&laid).1.abs() < 1e-12);

    // Rotation 30: turned 30 degrees counter-clockwise from upright,
    // whatever its edge.
    let mut turned = finish(Some(FinishSide::Right), Some(30.0));
    turned.at = Some([0.0, 10.0]);
    let laid = lay_out(&turned, &[upright], &frame, None, &[]).unwrap();
    let a30 = 30f64.to_radians();
    let (across, up) = ([a30.cos(), a30.sin()], [-a30.sin(), a30.cos()]);
    let [(_, _), (_, other)] = legs(&laid);
    let expected = add2(
        [100.0, 110.0],
        add2(mul2(across, long * c60), mul2(up, long * s60)),
    );
    assert!(near(other, expected), "{other:?} {expected:?}");
    assert!((writing(&laid).1 - a30).abs() < 1e-12);
    // It turns with its view (a quarter: 120).
    turned_with_view(&mut turned, 90.0);
    assert_eq!(turned.finish.as_ref().unwrap().rotation, Some(120.0));

    // A finish of an older file (no side, no rotation) stands upright as
    // before.
    let mut older = finish(None, None);
    older.at = Some([0.0, 10.0]);
    let laid = lay_out(&older, &[upright], &frame, None, &[]).unwrap();
    let [(_, one), (_, other)] = legs(&laid);
    assert!(
        near(one, [100.0 - short * c60, 110.0 + short * s60]),
        "{one:?}"
    );
    assert!(
        near(other, [100.0 + long * c60, 110.0 + long * s60]),
        "{other:?}"
    );
    let (at, angle) = writing(&laid);
    assert!(near(
        at,
        [100.0 + long * c60 + 0.5, 110.0 + long * s60 - H - 0.8]
    ));
    assert_eq!(angle.to_bits(), 0.0f64.to_bits(), "not -0");
    // Checked: a rotation of more than a whole turn is refused, a whole
    // turn either way is not. With its one pick, so the check reaches the
    // finish (mitcad#4211).
    let mut checked = older.clone();
    checked.picks = vec![edge_pick()];
    checked.check().unwrap();
    for whole in [360.0, -360.0] {
        let mut turned = checked.clone();
        turned.finish.as_mut().unwrap().rotation = Some(whole);
        turned.check().unwrap();
    }
    for past in [400.0, -400.0, f64::NAN] {
        let mut wrong = checked.clone();
        wrong.finish.as_mut().unwrap().rotation = Some(past);
        let error = wrong.check().unwrap_err();
        assert!(error.contains("degrees"), "{past}: {error}");
        assert!(
            wrong
                .finish
                .as_ref()
                .unwrap()
                .check()
                .unwrap_err()
                .contains("degrees")
        );
    }
}

#[test]
fn a_new_finish_stands_away_from_the_material_else_from_its_views_middle() {
    let map = map();
    let frame = frame(&map);
    // An upright edge at the view box's left side (sheet x 100), the box's
    // middle at (120, 110).
    let upright = Seen::Line([0.0, 0.0], [0.0, 20.0]);
    let mut a = finish(None, None);
    a.at = Some([0.0, 10.0]);
    // The material on its left (x below 0 in the view): it stands on the
    // right.
    assert_eq!(
        finish_side(&a, &upright, &frame, |q| q[0] < 0.0),
        Some(FinishSide::Right)
    );
    assert_eq!(
        finish_side(&a, &upright, &frame, |q| q[0] > 0.0),
        Some(FinishSide::Left)
    );
    // Material on both sides or neither: away from the view's middle, on
    // the edge's left (the sheet's left).
    assert_eq!(
        finish_side(&a, &upright, &frame, |_| false),
        Some(FinishSide::Left)
    );
    assert_eq!(
        finish_side(&a, &upright, &frame, |_| true),
        Some(FinishSide::Left)
    );
    // Placed off its tip: on the side it was placed.
    a.text_offset = Some([12.0, 3.0]);
    assert_eq!(
        finish_side(&a, &upright, &frame, |q| q[0] > 0.0),
        Some(FinishSide::Right)
    );
    // On a point: none, upright.
    assert_eq!(
        finish_side(&a, &Seen::Point([0.0, 0.0]), &frame, |_| false),
        None
    );
}

#[test]
fn a_finish_of_the_sheet_has_no_leader() {
    let note = SheetNote {
        id: 4,
        text: String::new(),
        at: [30.0, 250.0],
        height: None,
        finish: Some(SurfaceFinish {
            process: FinishProcess::NoRemoval,
            text: Some("Ra 6.3".to_owned()),
            ..SurfaceFinish::default()
        }),
        style: Default::default(),
        table: None,
        color: None,
        text_color: None,
    };
    note.check().unwrap();
    let laid = lay_out_note(&note, H);
    assert_eq!(laid.group.class, "surface-finish");
    assert_eq!(laid.group.id.as_deref(), Some("A4"));
    assert_eq!(fills(&laid), 0, "no arrow");
    // Upright, its root at its place.
    let [(root, one), (_, other)] = legs(&laid);
    assert!(near(root, [30.0, 250.0]));
    assert!(one[1] > 250.0 && other[1] > 250.0);
    assert_eq!(writing(&laid).1, 0.0);
    // Turned by its rotation.
    let mut turned = note.clone();
    turned.finish.as_mut().unwrap().rotation = Some(90.0);
    let laid = lay_out_note(&turned, H);
    let [(_, one), (_, other)] = legs(&laid);
    assert!(one[0] < 30.0 && other[0] < 30.0, "{one:?} {other:?}");
    // Checked: no text of its own, no side to stand on.
    let mut text = note.clone();
    text.text = "X".to_owned();
    assert!(text.check().unwrap_err().contains("no text of its own"));
    let mut stood = note.clone();
    stood.finish.as_mut().unwrap().stand = Some(FinishSide::Left);
    assert!(stood.check().unwrap_err().contains("no edge"));
}

#[test]
fn a_frames_and_a_weld_symbols_arrow_run_on_along_their_edges_line() {
    let map = map();
    let frame = frame(&map);
    let edge = Seen::Line([0.0, 0.0], [40.0, 0.0]);
    let cells = ["".to_owned(), "0.05".to_owned()];
    let mut f = ViewAnnotation::new(2, AnnotationType::Frame, Vec::new());
    f.at = Some([20.0, 0.0]);
    keep_tip_along(&mut f, &[edge]);
    let mut w = ViewAnnotation::new(3, AnnotationType::Weld, Vec::new());
    w.at = Some([20.0, 0.0]);
    w.weld = Some(WeldSymbol::arrow(WeldSide::new(WeldKind::Fillet)));
    for a in [&mut f, &mut w] {
        let laid = lay_out(a, &[edge], &frame, None, &cells).unwrap();
        assert_eq!(extension(&laid), None, "{:?}", a.kind);
        // Dragged a quarter of the edge past its end.
        slid(a, &[edge], &frame, [30.0, -1.0]);
        assert!((a.tip_along.unwrap() - 1.25).abs() < 1e-12, "{a:?}");
        let laid = lay_out(a, &[edge], &frame, None, &cells).unwrap();
        let (from, to) = extension(&laid).expect("an extension line");
        assert!(
            near(from, [141.0, 100.0]) && near(to, [152.0, 100.0]),
            "{from:?} {to:?}"
        );
        // Its arrow at the tip on the line: its first fill's point.
        let tip = laid
            .group
            .items
            .iter()
            .find_map(|i| match i {
                Item::Fill { points } => points.first().copied(),
                _ => None,
            })
            .expect("an arrow");
        assert!(near(tip, [150.0, 100.0]), "{:?} {tip:?}", a.kind);
    }
    // The frame stays level (ISO 1101): its box's sides level and upright.
    let laid = lay_out(&f, &[edge], &frame, None, &cells).unwrap();
    assert!(laid.group.items.iter().any(|i| matches!(
        i,
        Item::Polyline { points, closed: true, .. }
            if points.len() == 4 && (points[0][1] - points[1][1]).abs() < 1e-9
    )));
}
