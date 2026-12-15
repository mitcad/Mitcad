// SPDX-License-Identifier: MIT
//! An annotation carried over its view seen from the other side
//! (mitcad#4781: a Flat Pattern view's Flip, or the body's Seen From
//! changed), [`mirrored_with_view`]: a 35 x 20 blank at x -30..5, y 0..20
//! of the view, at (150, 150) on the sheet at 1:1, mirrored to x -5..30. A
//! note's arrow and text, a horizontal and a vertical dimension's line and
//! text, an ordinate's value, a finish symbol's rotation and side and a
//! center mark's ends follow the mirror; a dimension at its default place
//! stays there; a broken note's text is mirrored about its arrow.

use super::*;

const MIRROR: [[f64; 2]; 2] = [[-1.0, 0.0], [0.0, 1.0]];

fn frame(map: &ViewMap) -> Frame<'_> {
    Frame {
        map,
        view_box: Bounds::empty(),
        text: DIMENSION_TEXT,
        standard: Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near2(a: Option<P2>, b: P2) -> bool {
    a.is_some_and(|a| near(a[0], b[0]) && near(a[1], b[1]))
}

/// The blank's left and right edges, before and after the mirror.
fn sides() -> ([Seen; 2], [Seen; 2]) {
    (
        [
            Seen::Line([-30.0, 0.0], [-30.0, 20.0]),
            Seen::Line([5.0, 0.0], [5.0, 20.0]),
        ],
        [
            Seen::Line([30.0, 0.0], [30.0, 20.0]),
            Seen::Line([-5.0, 0.0], [-5.0, 20.0]),
        ],
    )
}

/// Mirrors `a` with its picks seen as given before and after.
fn mirror(a: &mut ViewAnnotation, before: &[Seen], after: &[Seen]) {
    let map = ViewMap::new(1.0, [0.0, 0.0], [150.0, 150.0]);
    let f = frame(&map);
    mirrored_with_view(a, MIRROR, Some((before, &f)), Some((after, &f)));
}

#[test]
fn a_notes_arrow_and_text_go_to_the_other_side_of_its_edge() {
    let (before, after) = sides();
    let mut note = ViewAnnotation::new(1, AnnotationType::Note, Vec::new());
    note.text = Some("EDGE".to_owned());
    note.at = Some([5.0, 15.0]);
    note.text_offset = Some([20.0, 20.0]);
    mirror(&mut note, &before[1..], &after[1..]);
    assert!(near2(note.at, [-5.0, 15.0]), "{note:?}");
    assert!(near2(note.text_offset, [-20.0, 20.0]), "{note:?}");
    // Mirrored back, it is where it was.
    mirror(&mut note, &after[1..], &before[1..]);
    assert!(near2(note.at, [5.0, 15.0]), "{note:?}");
    assert!(near2(note.text_offset, [20.0, 20.0]), "{note:?}");
}

#[test]
fn a_horizontal_dimension_keeps_its_line_and_its_text_toward_the_same_edge() {
    let (before, after) = sides();
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    d.along = Some(Along::Horizontal);
    d.line_offset = Some(25.0);
    d.text_offset = Some([4.0, 1.5]);
    let value = measure(&d, &before).unwrap();
    mirror(&mut d, &before, &after);
    assert_eq!(d.along, Some(Along::Horizontal));
    assert_eq!(d.turn, None);
    assert!(near(d.line_offset.unwrap(), 25.0), "{d:?}");
    // Its text was 4 mm towards the edge at x 5, now on the left.
    assert!(near2(d.text_offset, [-4.0, 1.5]), "{d:?}");
    assert!(near(measure(&d, &after).unwrap().unwrap(), value.unwrap()));
}

#[test]
fn a_vertical_dimension_goes_to_the_other_side_of_the_blank() {
    let before = [
        Seen::Line([-30.0, 0.0], [5.0, 0.0]),
        Seen::Line([-30.0, 20.0], [5.0, 20.0]),
    ];
    let after = [
        Seen::Line([30.0, 0.0], [-5.0, 0.0]),
        Seen::Line([30.0, 20.0], [-5.0, 20.0]),
    ];
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    d.along = Some(Along::Vertical);
    // Its line at x -40, left of the blank (its picks' middle at x -12.5).
    d.line_offset = Some(27.5);
    d.text_offset = Some([0.0, 1.5]);
    mirror(&mut d, &before, &after);
    assert_eq!(d.along, Some(Along::Vertical));
    // At x 40, right of the mirrored blank (its middle at x 12.5).
    assert!(near(d.line_offset.unwrap(), -27.5), "{d:?}");
    assert!(near2(d.text_offset, [0.0, -1.5]), "{d:?}");
    assert!(near(measure(&d, &after).unwrap().unwrap(), 20.0));
}

#[test]
fn a_dimension_at_its_default_place_stays_there() {
    let (before, after) = sides();
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    d.along = Some(Along::Horizontal);
    mirror(&mut d, &before, &after);
    assert_eq!(d.line_offset, None, "{d:?}");
    assert_eq!(d.text_offset, None, "{d:?}");
}

#[test]
fn an_ordinate_measures_the_same_value_the_other_way() {
    let before = [Seen::Point([-30.0, 0.0]), Seen::Point([5.0, 20.0])];
    let after = [Seen::Point([30.0, 0.0]), Seen::Point([-5.0, 20.0])];
    let mut d = ViewAnnotation::new(1, AnnotationType::Ordinate, Vec::new());
    d.along = Some(Along::Horizontal);
    d.line_offset = Some(30.0);
    let value = measure(&d, &before).unwrap().unwrap();
    assert!(near(value, 35.0));
    mirror(&mut d, &before, &after);
    assert!(near(d.turn.unwrap(), 180.0), "{d:?}");
    assert!(near(measure(&d, &after).unwrap().unwrap(), value), "{d:?}");
}

#[test]
fn a_finish_symbol_turns_the_mirrored_way_on_the_other_side_and_center_ends_swap() {
    let (before, after) = sides();
    let mut f = ViewAnnotation::new(1, AnnotationType::Finish, Vec::new());
    f.at = Some([5.0, 10.0]);
    f.finish = Some(SurfaceFinish {
        rotation: Some(30.0),
        stand: Some(FinishSide::Left),
        ..SurfaceFinish::default()
    });
    mirror(&mut f, &before[1..], &after[1..]);
    let finish = f.finish.as_ref().unwrap();
    assert!(near(finish.rotation.unwrap(), -30.0), "{finish:?}");
    assert_eq!(finish.stand, Some(FinishSide::Right));

    let mut mark = ViewAnnotation::new(2, AnnotationType::CenterMark, Vec::new());
    mark.reach.left = 2.0;
    mark.reach.top = 1.0;
    mark.reach.start = 3.0;
    mirror(&mut mark, &[], &[]);
    assert!(near(mark.reach.left, 0.0) && near(mark.reach.right, 2.0));
    assert!(near(mark.reach.top, 1.0) && near(mark.reach.bottom, 0.0));
    assert!(near(mark.reach.start, 3.0));
}

#[test]
fn a_broken_notes_text_is_mirrored_about_its_arrow() {
    let mut note = ViewAnnotation::new(1, AnnotationType::Note, Vec::new());
    note.at = Some([5.0, 15.0]);
    note.text_offset = Some([20.0, 20.0]);
    mirrored_with_view(&mut note, MIRROR, None, None);
    assert!(near2(note.at, [-5.0, 15.0]), "{note:?}");
    assert!(near2(note.text_offset, [-20.0, 20.0]), "{note:?}");
}
