// SPDX-License-Identifier: MIT
//! Point to Point from the middle of what moves (Origin Middle) follows a
//! Rigid Group inserted before the move and a change of its members
//! (mitcad#5642): the move evaluates again and moves the group from the
//! group's middle, not from the middle it had before. The design is the
//! pedestal of `move_across_components_tests`.

use serde_json::json;

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;

use crate::move_across_components_tests::{Pedestal, panel_places, pedestal};

fn assert_ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid).unwrap();
    assert!(matches!(status, FeatureStatus::Ok), "{status:?}");
}

/// Each panel moved by its shift from where it was.
fn assert_moved(p: &Pedestal, was: &[[f64; 3]], by: [[f64; 3]; 4], what: &str) {
    for (k, (now, was)) in panel_places(p).iter().zip(was).enumerate() {
        let expected: [f64; 3] = std::array::from_fn(|i| was[i] + by[k][i]);
        assert!(
            (0..3).all(|i| (now[i] - expected[i]).abs() < 1e-9),
            "{what}: panel {k} at {now:?}, expected {expected:?}"
        );
    }
}

/// Side:1 moved Point to Point with Origin Middle onto the base's top
/// face's center (100, 100, 20): alone, from its own middle (507.5, 350,
/// 190). A Rigid Group of the four panels then inserted before the move
/// (the marker moved back before it, the group added, the marker moved to
/// the end): the move takes the whole column from the column's middle
/// (550, 350, 190). Side:2 then taken out of the group: the rest move from
/// their middle (542.5, 350, 190), Side:2 stays where it was.
#[test]
fn a_middle_move_follows_a_rigid_group_inserted_before_it_and_its_members() {
    let mut p = pedestal();
    let was = panel_places(&p);
    let moved = p
        .doc
        .add_feature(
            &def(
                json!({"type": "move_occurrence", "occurrences": [p.panels[0]],
                "transform": {"type": "point_to_point", "origin": "middle",
                    "to": {"body": p.base_body,
                           "face": format!("{}:top", p.base_body.feature)},
                    "to_occurrence": p.base.to_string()}}),
            ),
            None,
        )
        .unwrap();
    assert_ok(&p.doc, moved.uid);
    let stays = [0.0; 3];
    assert_moved(
        &p,
        &was,
        [[-407.5, -250.0, -170.0], stays, stays, stays],
        "without a group",
    );

    // The group inserted before the move.
    let position = p.doc.features().position(|f| f.uid == moved.uid).unwrap();
    p.doc.set_marker(position).unwrap();
    let group = p
        .doc
        .add_feature(
            &def(json!({"type": "rigid_group", "occurrences": p.panels})),
            None,
        )
        .unwrap();
    let end = p.doc.features().count();
    p.doc.set_marker(end).unwrap();
    let order: Vec<FeatureUid> = p.doc.features().map(|f| f.uid).collect();
    assert_eq!(
        order[position], group.uid,
        "the group comes before the move"
    );
    assert_eq!(order[position + 1], moved.uid);
    let whole = [-450.0, -250.0, -170.0];
    for when in ["marker at the end", "recomputed"] {
        if when == "recomputed" {
            p.doc.recompute();
        }
        assert_ok(&p.doc, group.uid);
        assert_ok(&p.doc, moved.uid);
        assert_moved(&p, &was, [whole; 4], when);
    }

    // Side:2 taken out of the group.
    p.doc
        .edit_feature(
            group.uid,
            &def(json!({"type": "rigid_group",
                "occurrences": [p.panels[0], p.panels[2], p.panels[3]]})),
        )
        .unwrap();
    let rest = [-442.5, -250.0, -170.0];
    for when in ["edited", "edited and recomputed"] {
        if when == "edited and recomputed" {
            p.doc.recompute();
        }
        assert_ok(&p.doc, group.uid);
        assert_ok(&p.doc, moved.uid);
        assert_moved(&p, &was, [rest, stays, rest, rest], when);
    }
}
