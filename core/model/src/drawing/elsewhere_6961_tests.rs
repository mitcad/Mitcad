// SPDX-License-Identifier: MIT
//! Views moved to another sheet and views whose parent is on another sheet
//! (mitcad#6961), on the drawing alone: what moves and what stays, what
//! each sheet knows of the others' views, the labels that name the other
//! sheet, what does not hold between two sheets, and what is refused.

use serde_json::{Value, json};

use super::*;
use crate::drawing::view_link_def::ViewLink;

/// A drawing of two sheets. Sheet1: a base view (1), a view projected right
/// of it (2), a section A-A of it (3) and a detail B of the section (4).
/// Sheet2: a base view of its own (5), at the scale of Sheet1's.
fn drawing() -> Drawing {
    let mut drawing: Drawing = serde_json::from_value(json!({
        "uid": "D1",
        "name": "Drawing1",
        "sheets": [
            {"name": "Sheet1", "views": [
                {"id": 1, "kind": {"type": "base", "direction": "front"},
                 "place": [100.0, 120.0], "scale": 0.5},
                {"id": 2, "kind": {"type": "projected", "parent": 1, "side": "right"},
                 "place": [200.0, 120.0]},
                {"id": 3, "kind": {"type": "section", "parent": 1, "origin": [0.0, 0.0, 0.0],
                                   "normal": [1.0, 0.0, 0.0], "letter": "A"},
                 "place": [300.0, 120.0]},
                {"id": 4, "kind": {"type": "detail", "parent": 3, "center": [5.0, 5.0],
                                   "radius": 4.0, "letter": "B"},
                 "place": [300.0, 200.0]}
            ]},
            {"name": "Sheet2", "views": [
                {"id": 5, "kind": {"type": "base", "direction": "top"},
                 "place": [100.0, 120.0], "scale": 0.5}
            ]}
        ]
    }))
    .unwrap();
    drawing.link_sheets();
    drawing.check().unwrap();
    drawing
}

fn ids(sheet: &DrawingSheet) -> Vec<u32> {
    sheet.views.iter().map(|v| v.id).collect()
}

/// The views a sheet knows of the others, each with its sheet.
fn known(sheet: &DrawingSheet) -> Vec<(u32, usize)> {
    sheet
        .elsewhere
        .iter()
        .map(|e| (e.view.id, e.sheet))
        .collect()
}

#[test]
fn a_moved_view_is_the_same_view_and_its_children_stay_and_keep_it() {
    let mut d = drawing();
    let before = d.sheets[0].view(1).unwrap().clone();
    let spec = d.sheets[0].spec(3).unwrap();
    assert!(!d.has_views_apart());
    let moved = d.move_views(&[1], 1).unwrap();
    d.check().unwrap();
    assert_eq!(moved.views, [1]);
    assert_eq!(ids(&d.sheets[0]), [2, 3, 4]);
    assert_eq!(ids(&d.sheets[1]), [5, 1]);
    assert_eq!(d.sheets[1].view(1), Some(&before));
    // Each sheet knows what it needs of the other.
    assert!(d.has_views_apart());
    assert_eq!(known(&d.sheets[0]), [(1, 1)]);
    let children: Vec<u32> = d.sheets[1]
        .children_elsewhere()
        .map(|e| e.view.id)
        .collect();
    assert_eq!(children, [2, 3]);
    // The children look as they did: direction, plane and scale.
    assert_eq!(d.sheets[0].spec(3).unwrap(), spec);
    assert_eq!(d.sheets[0].scale(2), 0.5);
    assert_eq!(d.sheets[0].scale(4), 1.0);
    // They change with their parent, on its sheet.
    d.sheets[1].views[1].scale = Some(0.2);
    assert!(d.link_sheets(), "the parent changed");
    assert_eq!(d.sheets[0].scale(2), 0.2);
    // Moved back, nothing is known of other sheets any more.
    d.move_views(&[1], 0).unwrap();
    assert!(d.sheets.iter().all(|s| s.elsewhere.is_empty()));
    assert_eq!(ids(&d.sheets[0]), [1, 2, 3, 4], "each after its parent");
}

#[test]
fn a_view_apart_names_the_other_sheet_and_is_not_kept_in_line() {
    let mut d = drawing();
    assert_eq!(d.sheets[0].aligned_axis(3), Some(1));
    d.move_views(&[3], 1).unwrap();
    d.check().unwrap();
    assert_eq!(
        d.sheets[1].label(3).as_deref(),
        Some("SECTION A-A (SHEET 1)")
    );
    // The detail's parent is on Sheet2 now, which the parent's own label
    // does not tell.
    assert!(
        d.sheets[0].label(4).unwrap().ends_with("(SHEET 2)"),
        "{:?}",
        d.sheets[0].label(4)
    );
    // `aligned` stays on, for when it is back, and holds nothing now.
    assert!(d.sheets[1].view(3).unwrap().aligned);
    assert_eq!(d.sheets[1].aligned_axis(3), None);
    assert!(!d.sheets[1].can_inherit_breaks(3));
    // ASME's words, and the number follows the sheets' order.
    d.defaults.standard = Standard::Asme;
    let last = d.sheets.remove(1);
    d.sheets.insert(0, last);
    d.link_sheets();
    assert_eq!(
        d.sheets[0].label(3).as_deref(),
        Some("SECTION A-A SEE SHEET 2")
    );
    // A label typed by hand stays as typed.
    let i = d.sheets[0].view_index(3).unwrap();
    d.sheets[0].views[i].label = Some("CUT".to_owned());
    assert_eq!(d.sheets[0].label(3).as_deref(), Some("CUT"));
}

#[test]
fn a_projected_view_looks_the_same_way_on_a_sheet_of_the_other_projection() {
    let mut d = drawing();
    d.sheets[1].projection = match d.sheets[0].projection {
        Projection::ThirdAngle => Projection::FirstAngle,
        Projection::FirstAngle => Projection::ThirdAngle,
    };
    let axes = d.sheets[0].axes(2).unwrap();
    d.move_views(&[2], 1).unwrap();
    assert_eq!(d.sheets[1].axes(2).unwrap(), axes);
    assert!(matches!(
        d.sheets[1].view(2).unwrap().kind,
        ViewKind::Projected {
            side: Side::Left,
            ..
        }
    ));
    // Its parent's sheet knows it by its own sheet's projection.
    assert_eq!(d.sheets[0].axes(2).unwrap(), axes);
    d.move_views(&[2], 0).unwrap();
    assert_eq!(d, drawing_with_other_projection());
}

/// [`drawing`] as the test above leaves it: its second sheet's projection
/// is the other one.
fn drawing_with_other_projection() -> Drawing {
    let mut d = drawing();
    d.sheets[1].projection = match d.sheets[0].projection {
        Projection::ThirdAngle => Projection::FirstAngle,
        Projection::FirstAngle => Projection::ThirdAngle,
    };
    // Back on its sheet the view is the last of those it was among.
    let view = d.sheets[0].views.remove(1);
    d.sheets[0].views.push(view);
    d
}

#[test]
fn links_go_with_both_their_views_and_are_removed_otherwise() {
    let mut d = drawing();
    let link = |id: u32, first: Value, second: Value| -> ViewLink {
        serde_json::from_value(json!({
            "id": id, "type": "leader", "first": first, "second": second
        }))
        .unwrap()
    };
    let on =
        |view: u32| json!({"on": "drafting", "view": view, "entity": "2A", "local": [0.0, 0.0]});
    d.sheets[0].links = vec![
        link(11, on(1), json!({"on": "sheet", "at": [10.0, 10.0]})),
        link(12, on(1), on(2)),
        link(13, on(3), on(4)),
    ];
    let moved = d.move_views(&[1], 1).unwrap();
    assert_eq!(
        (moved.links.as_slice(), moved.links_removed),
        (&[11][..], 1)
    );
    let left: Vec<u32> = d.sheets[0].links.iter().map(|l| l.id).collect();
    assert_eq!(left, [13]);
    // Moved on over its new sheet, the leader's point goes along.
    let place = d.sheets[1].view(1).unwrap().place;
    d.shift_moved(1, &moved, [5.0, -5.0]);
    assert_eq!(
        d.sheets[1].view(1).unwrap().place,
        [place[0] + 5.0, place[1] - 5.0]
    );
    assert_eq!(
        d.sheets[1].links[0].second,
        LinkEnd::Sheet { at: [15.0, 5.0] }
    );
    assert_eq!(d.sheets[1].view(5).unwrap().place, [100.0, 120.0]);
}

#[test]
fn a_revolved_cross_section_goes_with_its_parent_only() {
    let mut d = drawing();
    let i = d.sheets[0].view_index(3).unwrap();
    let mut value = serde_json::to_value(&d.sheets[0].views[i]).unwrap();
    value["kind"]["section_type"] = json!("cross_section");
    value["kind"]["placement"] = json!("revolved");
    d.sheets[0].views[i] = serde_json::from_value(value).unwrap();
    assert!(d.sheets[0].views[i].kind.is_revolved());
    let before = d.clone();
    let error = d.move_views(&[3], 1).unwrap_err();
    assert!(error.contains("lies on the view it is cut in"), "{error}");
    assert_eq!(d, before, "refused, unchanged");
    let moved = d.move_views(&[1], 1).unwrap();
    assert_eq!(moved.views, [1, 3]);
    d.check().unwrap();
}

#[test]
fn what_comes_from_a_view_is_found_and_removed_on_every_sheet() {
    let mut d = drawing();
    d.move_views(&[3], 1).unwrap();
    assert_eq!(d.views_from(1), [2, 4, 3], "in the drawing's order");
    // On its own sheet only the views that hang on it there move with it.
    assert_eq!(d.sheets[0].moving_along(1), [2]);
    assert_eq!(d.sheets[0].dependents(1), [2, 4]);
    d.remove_views(&[1, 2, 3, 4]);
    assert_eq!(ids(&d.sheets[0]), [0; 0]);
    assert_eq!(ids(&d.sheets[1]), [5]);
    d.check().unwrap();
}

#[test]
fn refused_moves_and_parents_that_are_not_there() {
    let mut d = drawing();
    let before = d.clone();
    let error = d.move_views(&[9], 1).unwrap_err();
    assert!(error.contains("has no view 9"), "{error}");
    let error = d.move_views(&[1], 7).unwrap_err();
    assert!(error.contains("has no sheet 7"), "{error}");
    assert_eq!(d.move_views(&[5], 1).unwrap(), MovedViews::default());
    assert_eq!(d, before);
    // A parent on no sheet, and two views that are each other's.
    d.move_views(&[3], 1).unwrap();
    let mut gone = d.clone();
    gone.sheets[0].views.clear();
    gone.link_sheets();
    let error = gone.check().unwrap_err();
    assert!(
        error.contains("view 3: its parent 1 is not an earlier view of the sheet"),
        "{error}"
    );
    // The same for a view whose parent is there, on the other sheet, but
    // whose parent's own is not.
    let mut gone = d.clone();
    gone.sheets[0].views.retain(|v| v.id == 4);
    gone.link_sheets();
    let error = gone.check().unwrap_err();
    assert!(error.contains("view 4: there is no view 1"), "{error}");
    let mut round = d.clone();
    let base = round.sheets[0].view_index(1).unwrap();
    round.sheets[0].views[base].kind = ViewKind::Projected {
        parent: 3,
        side: Side::Right,
    };
    round.link_sheets();
    assert!(round.check().is_err());
}

/// A view at its sheet's scale (mitcad#6965): the views made from it on
/// other sheets are at that scale as soon as the sheet's changes, also
/// through a sheet whose own scale comes from it.
#[test]
fn views_apart_take_the_scale_of_a_parent_at_its_sheets_scale() {
    let view = |value: Value| -> DrawingView { serde_json::from_value(value).unwrap() };
    let projected = |id: u32, parent: u32, sheet_scale: bool| {
        view(json!({
            "id": id, "kind": {"type": "projected", "parent": parent, "side": "right"},
            "place": [200.0, 200.0], "sheet_scale": sheet_scale
        }))
    };
    let mut d = drawing();
    d.sheets[0].views.push(view(json!({
        "id": 6, "kind": {"type": "base", "direction": "top"},
        "place": [100.0, 200.0], "scale": 0.5, "sheet_scale": true
    })));
    for (name, views) in [
        (
            "Sheet3",
            vec![projected(7, 6, false), projected(8, 7, true)],
        ),
        ("Sheet4", vec![projected(9, 8, false)]),
    ] {
        let mut sheet = DrawingSheet::new(name);
        sheet.views = views;
        d.sheets.push(sheet.into());
    }
    d.link_sheets();
    let scales = |d: &Drawing| [(0, 6), (2, 7), (2, 8), (3, 9)].map(|(s, v)| d.sheets[s].scale(v));
    assert_eq!(scales(&d), [0.5; 4]);
    d.sheets[0].views[0].scale = Some(0.2);
    assert!(d.link_sheets());
    assert_eq!(scales(&d), [0.2; 4]);
    assert!(!d.link_sheets(), "all of it at once");
}

#[test]
fn nothing_of_the_other_sheets_is_written_or_copied() {
    let d = drawing();
    let mut same = d.clone();
    assert!(!same.link_sheets());
    assert!(
        d.sheets
            .iter()
            .zip(&same.sheets)
            .all(|(a, b)| Shared::ptr_eq(a, b)),
        "a drawing without views apart stays shared"
    );
    let mut apart = d;
    apart.move_views(&[3], 1).unwrap();
    let written = serde_json::to_value(&apart).unwrap();
    assert!(!written.to_string().contains("elsewhere"), "{written}");
    assert_eq!(written["sheets"][1]["views"][1]["kind"]["parent"], 1);
    let mut read: Drawing = serde_json::from_value(written).unwrap();
    read.link_sheets();
    assert_eq!(read, apart);
}
