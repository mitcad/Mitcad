// SPDX-License-Identifier: MIT
//! Leaders and offsets between a sheet's views (mitcad#5816): what a link
//! keeps and refuses, and offsets held by moving their second end's view
//! along their axis, the views from it with it, two offsets holding a view
//! in both directions, and the refusals of a view that cannot move.

use super::*;

/// A sheet of two base views, 1 at (100, 100) and 2 at (300, 100), and a
/// view projected beside view 2 (3, kept in line with it along y).
fn sheet() -> DrawingSheet {
    serde_json::from_value(serde_json::json!({
        "name": "Sheet1",
        "views": [
            {"id": 1, "kind": {"type": "base", "direction": "front"}, "place": [100.0, 100.0]},
            {"id": 2, "kind": {"type": "base", "direction": "front"}, "place": [300.0, 100.0]},
            {"id": 3, "kind": {"type": "projected", "parent": 2, "side": "right"},
             "place": [380.0, 100.0]}
        ]
    }))
    .unwrap()
}

fn sheet_end(at: P2) -> LinkEnd {
    LinkEnd::Sheet { at }
}

fn drafting_end(view: u32) -> LinkEnd {
    LinkEnd::Drafting {
        view,
        entity: Handle(0x2A),
        local: [0.0, 0.0],
    }
}

fn offset(id: u32, first: LinkEnd, second: LinkEnd, axis: SheetAxis, distance: f64) -> ViewLink {
    ViewLink {
        id,
        kind: LinkKind::Offset,
        first,
        second,
        text: None,
        axis: Some(axis),
        distance: Some(distance),
    }
}

fn found(link: u32, first: P2, second: P2, scale: f64) -> FoundOffset {
    FoundOffset {
        link,
        first: Ok(first),
        second: Ok(second),
        scale: Ok(scale),
    }
}

fn place(sheet: &DrawingSheet, id: u32) -> P2 {
    sheet.view(id).unwrap().place
}

#[test]
fn a_link_keeps_its_ends_and_its_type_through_json() {
    let link = offset(
        4,
        sheet_end([10.0, 20.0]),
        drafting_end(2),
        SheetAxis::Y,
        -1000.0,
    );
    let text = serde_json::to_value(&link).unwrap();
    assert_eq!(text["type"], "offset");
    assert_eq!(text["first"]["on"], "sheet");
    assert_eq!(text["second"]["on"], "drafting");
    assert_eq!(text["second"]["entity"], "2A");
    assert_eq!(text["axis"], "y");
    let back: ViewLink = serde_json::from_value(text).unwrap();
    assert_eq!(back, link);
}

#[test]
fn what_a_link_cannot_keep_is_refused_in_words() {
    let mut leader = ViewLink {
        id: 1,
        kind: LinkKind::Leader,
        first: sheet_end([0.0, 0.0]),
        second: sheet_end([5.0, 5.0]),
        text: None,
        axis: None,
        distance: None,
    };
    assert!(leader.check().unwrap_err().contains("holds on to a view"));
    leader.first = drafting_end(1);
    assert!(leader.check().is_ok());
    leader.text = Some("  ".to_owned());
    assert!(leader.check().unwrap_err().contains("no text"));
    leader.text = None;
    leader.distance = Some(3.0);
    assert!(
        leader
            .check()
            .unwrap_err()
            .contains("no axis and no distance")
    );

    let same = offset(2, drafting_end(1), drafting_end(1), SheetAxis::X, 5.0);
    assert!(same.check().unwrap_err().contains("two views"));
    let fixed = offset(2, drafting_end(1), sheet_end([1.0, 1.0]), SheetAxis::X, 5.0);
    assert!(fixed.check().unwrap_err().contains("view it moves"));
    let mut endless = offset(2, sheet_end([1.0, 1.0]), drafting_end(1), SheetAxis::X, 5.0);
    endless.distance = Some(f64::NAN);
    assert!(endless.check().unwrap_err().contains("number"));
}

#[test]
fn an_offset_moves_its_second_view_along_its_axis_only() {
    let mut s = sheet();
    // From a sheet point (50, 50): 100 paper mm along x to view 2's point
    // that lies 20 mm left of its place now.
    s.links.push(offset(
        1,
        sheet_end([50.0, 50.0]),
        drafting_end(2),
        SheetAxis::X,
        100.0,
    ));
    let (status, moved) = hold_offsets(&mut s, &[found(1, [50.0, 50.0], [280.0, 90.0], 1.0)]);
    assert!(moved);
    assert_eq!(status, vec![(1, Ok(()))]);
    // The point goes to x 150: the view 130 mm left, its y kept; the view
    // projected beside it goes with it.
    assert_eq!(place(&s, 2), [170.0, 100.0]);
    assert_eq!(place(&s, 3), [250.0, 100.0]);
    assert_eq!(place(&s, 1), [100.0, 100.0]);
    // Held: nothing moves again.
    let (_, again) = hold_offsets(&mut s, &[found(1, [50.0, 50.0], [150.0, 90.0], 1.0)]);
    assert!(!again);
}

#[test]
fn a_plan_offset_of_1000_at_1_to_10_is_100_on_paper() {
    let mut s = sheet();
    s.links.push(offset(
        1,
        drafting_end(1),
        drafting_end(2),
        SheetAxis::Y,
        1000.0,
    ));
    // The first point on view 1 (a plan at 1:10: 0.1 paper mm per unit).
    hold_offsets(&mut s, &[found(1, [100.0, 60.0], [300.0, 100.0], 0.1)]);
    assert!((place(&s, 2)[1] - 160.0).abs() < 1e-9, "{:?}", place(&s, 2));
    assert_eq!(place(&s, 2)[0], 300.0);
}

#[test]
fn two_offsets_hold_a_view_in_both_directions_and_follow_the_first() {
    let mut s = sheet();
    s.links.push(offset(
        1,
        drafting_end(1),
        drafting_end(2),
        SheetAxis::X,
        150.0,
    ));
    s.links.push(offset(
        2,
        drafting_end(1),
        drafting_end(2),
        SheetAxis::Y,
        -20.0,
    ));
    // The plan (view 1) was moved by 10, 5 by a command; its point is found
    // where it is now: the second view follows it, each offset kept.
    s.views[0].place = [110.0, 105.0];
    let first = [110.0, 105.0];
    let second = [300.0, 100.0];
    let both = [found(1, first, second, 1.0), found(2, first, second, 1.0)];
    let (status, moved) = hold_offsets(&mut s, &both);
    assert!(moved);
    assert!(status.iter().all(|(_, r)| r.is_ok()), "{status:?}");
    assert_eq!(place(&s, 2), [260.0, 85.0]);
}

#[test]
fn a_lost_end_or_a_view_kept_in_line_says_why_and_moves_nothing() {
    let mut s = sheet();
    // View 3 keeps in line with view 2 along y: held along y it cannot be.
    s.links.push(offset(
        1,
        drafting_end(1),
        drafting_end(3),
        SheetAxis::Y,
        10.0,
    ));
    s.links.push(offset(
        2,
        sheet_end([0.0, 0.0]),
        drafting_end(1),
        SheetAxis::X,
        10.0,
    ));
    let lost = FoundOffset {
        link: 2,
        first: Ok([0.0, 0.0]),
        second: Err("the drafted item it was picked on is gone".to_owned()),
        scale: Ok(1.0),
    };
    let (status, moved) = hold_offsets(
        &mut s,
        &[found(1, [100.0, 100.0], [380.0, 100.0], 1.0), lost],
    );
    assert!(!moved);
    assert!(
        status[0].1.as_ref().unwrap_err().contains("in line"),
        "{status:?}"
    );
    assert!(
        status[1].1.as_ref().unwrap_err().contains("gone"),
        "{status:?}"
    );
    assert_eq!(place(&s, 3), [380.0, 100.0]);
}

#[test]
fn an_offset_whose_first_point_would_move_with_its_view_is_refused() {
    let mut s = sheet();
    s.links.push(offset(
        1,
        drafting_end(1),
        drafting_end(2),
        SheetAxis::X,
        50.0,
    ));
    // View 1 held to view 2 along x: view 2 moves with view 1 already.
    let back = offset(2, drafting_end(2), drafting_end(1), SheetAxis::X, 50.0);
    assert!(
        s.check_offset(&back, None)
            .unwrap_err()
            .contains("move with")
    );
    // View 3 comes from view 2: its point moves with view 2.
    let child = offset(2, drafting_end(3), drafting_end(2), SheetAxis::Y, 5.0);
    assert!(
        s.check_offset(&child, None)
            .unwrap_err()
            .contains("move with")
    );
    // A second offset of view 2 along x.
    let twice = offset(2, sheet_end([0.0, 0.0]), drafting_end(2), SheetAxis::X, 5.0);
    assert!(
        s.check_offset(&twice, None)
            .unwrap_err()
            .contains("already")
    );
    // Along y it is free; the first one edited is not a second one.
    let across = offset(2, sheet_end([0.0, 0.0]), drafting_end(2), SheetAxis::Y, 5.0);
    assert!(s.check_offset(&across, None).is_ok());
    let edited = offset(
        1,
        sheet_end([0.0, 0.0]),
        drafting_end(2),
        SheetAxis::X,
        80.0,
    );
    assert!(s.check_offset(&edited, Some(1)).is_ok());
}
