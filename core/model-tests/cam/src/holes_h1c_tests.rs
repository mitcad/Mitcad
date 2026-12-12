// SPDX-License-Identifier: MIT
//! Thread data of the holes found (H1c): the plate of `holes_h1a_tests`
//! without its boss and a Hole feature (F9) tapped M6x1 - 6H at two
//! places, 8 deep, beside a plain hole of the same bore (F10): each hole
//! names its feature and thread, and the tapped holes group apart.

use super::*;

fn tapped_plate() -> Document<MockKernel> {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    // The plate's top is a plane the holes go into.
    doc.kernel().measures_selections.set(true);
    doc.kernel().side_planes.borrow_mut().insert(
        "F1:top".into(),
        mitcad_model::kernel::Plane {
            origin: [0.0, 0.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    let up = [0.0, 0.0, 1.0];
    for (face, at) in [
        ("F9:hole0.wall", [20.0, 20.0]),
        ("F9:hole1.wall", [40.0, 25.0]),
        ("F10:hole0.wall", [20.0, 35.0]),
    ] {
        wall(
            doc.kernel(),
            face,
            [at[0], at[1], 2.0],
            up,
            5.0,
            8.0,
            true,
            1.0,
        );
    }
    let hole = |points: Value, thread: Option<Value>| {
        let mut def = json!({"type": "hole",
            "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": points},
            "diameter": 5, "extent": {"type": "distance", "depth": 8}});
        if let Some(thread) = thread {
            def["thread"] = thread;
        }
        json!({"cmd": "add_feature", "def": def})
    };
    command(
        &mut doc,
        hole(
            json!([[20, 20, 10], [40, 25, 10]]),
            Some(json!({"designation": "M6x1", "class": "6H"})),
        ),
    );
    command(&mut doc, hole(json!([[20, 35, 10]]), None));
    doc
}

#[test]
fn a_tapped_holes_thread_comes_from_its_hole_feature() {
    let answer = holes(&tapped_plate());
    let found: Vec<&Value> = answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["feature"].is_string())
        .collect();
    assert_eq!(found.len(), 3, "{answer:#}");
    let at = |x: f64, y: f64| {
        *found
            .iter()
            .find(|h| h["center"] == json!([x, y]))
            .unwrap_or_else(|| panic!("no hole at {x}, {y}: {answer:#}"))
    };
    let tapped = at(20.0, 20.0);
    assert_eq!(tapped["feature"], json!("F9"));
    assert_eq!(tapped["feature_hole"], json!(0));
    assert_eq!(at(40.0, 25.0)["feature_hole"], json!(1));
    let thread = &tapped["thread"];
    assert_eq!(thread["designation"], json!("M6x1 - 6H"), "{thread}");
    assert_eq!(thread["major"], json!(6.0));
    assert_eq!(thread["pitch"], json!(1.0));
    assert!(thread["minor"].as_f64().unwrap() < 5.0, "{thread}");
    assert_eq!(thread["hand"], json!("right"));
    assert_eq!(thread["modelled"], json!(false));
    assert_eq!(thread["depth"], json!(null), "the whole wall");
    let plain = at(20.0, 35.0);
    assert_eq!(plain["feature"], json!("F10"));
    assert_eq!(plain["thread"], json!(null));
    // The two tapped holes are one group, the plain one of the same bore
    // another.
    let groups = answer["groups"].as_array().unwrap();
    let tapped_group = groups
        .iter()
        .find(|g| g["thread"] == json!("M6x1 - 6H"))
        .unwrap_or_else(|| panic!("{answer:#}"));
    assert_eq!(tapped_group["count"], json!(2));
    assert!(
        groups.iter().any(|g| g["thread"].is_null()
            && g["diameter"] == json!(5.0)
            && g["count"] == json!(1)
            && g["depth"] == json!(8.0)),
        "{answer:#}"
    );
}

/// A left-handed thread, part of the wall from an offset: its words and
/// depth.
#[test]
fn a_left_handed_thread_along_part_of_the_wall() {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F9", "def": {"type": "hole",
               "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                             "points": [[20, 20, 10], [40, 25, 10]]},
               "diameter": 5, "extent": {"type": "distance", "depth": 8},
               "thread": {"designation": "M6x1", "right_handed": false, "length": 5, "offset": 1}}}),
    );
    let answer = holes(&doc);
    let tapped = answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["feature"] == json!("F9"))
        .unwrap()
        .clone();
    assert_eq!(tapped["thread"]["designation"], json!("M6x1 LH"));
    assert_eq!(tapped["thread"]["hand"], json!("left"));
    assert_eq!(tapped["thread"]["depth"], json!(6.0));
}
