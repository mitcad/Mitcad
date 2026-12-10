// SPDX-License-Identifier: MIT
//! Two carriages on one rail in a rigid group across levels (mitcad#4036,
//! mitcad#2274 with mitcad#4012): the group holds the carriages and a free
//! part Pad of a Flexible placement Holder:1 of the root. The carriages
//! placed in the root follow the first of them as in a group of the
//! root's own: a drag of the second moves both, its stored offset
//! rewritten, and the Pad comes along for Holder:1.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::assembly::inverse;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_tests_support::test_library::*;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The value a carriage's slide is driven to (its Placement Offset).
fn slide(doc: &Document<MockKernel>, carriage: &Value) -> f64 {
    let joint: FeatureUid = carriage["joint"].as_str().unwrap().parse().unwrap();
    let FeatureDef::Joint(j) = &doc.feature(joint).unwrap().def else {
        panic!("a joint");
    };
    doc.parameters().value(j.position[&Motion::Tx]).unwrap()
}

fn assert_slides(doc: &Document<MockKernel>, c1: &Value, c2: &Value, first: f64, second: f64) {
    let (s1, s2) = (slide(doc, c1), slide(doc, c2));
    assert!(
        near(s1, first) && near(s2, second),
        "slides {s1}, {s2} instead of {first}, {second}"
    );
}

/// An upright, a rail 400 long on it from 100, and two carriages on the
/// rail `at1` and `at2` from its end A (a carriage is 40 long: its travel
/// is 20 to 380).
fn rail_and_two_carriages(doc: &mut Document<MockKernel>, at1: f64, at2: f64) -> (Value, Value) {
    let t = first(doc, "p30", [0.0; 3], 1000.0);
    let tp = derived(doc, component(&t));
    let rail = place(
        doc,
        json!({"part": part("rail15"),
               "at": {"occurrence": t["occurrence"], "geometry": {"mount": format!("{tp}:mount(slot_x+_1)")},
                      "offset": 100},
               "length": 400}),
    );
    let rp = derived(doc, component(&rail));
    let carriage = |doc: &mut Document<MockKernel>, offset: f64| {
        place(
            doc,
            json!({"part": part("carriage15"),
                   "at": {"occurrence": rail["occurrence"], "geometry": {"mount": format!("{rp}:mount(rail)")},
                          "offset": offset}}),
        )
    };
    let c1 = carriage(doc, at1);
    let c2 = carriage(doc, at2);
    all_ok(doc);
    (c1, c2)
}

/// A component Holder of the root 500 up with a component Pad in it,
/// Holder:1 Flexible: its Pad is free in the root.
fn flexible_holder(doc: &mut Document<MockKernel>) -> (OccurrenceUid, OccurrenceUid) {
    let (_, holder1) = doc
        .create_component(
            Some("Holder"),
            Transform::translation([0.0, 0.0, 500.0]),
            true,
        )
        .unwrap();
    let (_, pad) = doc
        .create_component(Some("Pad"), Transform::IDENTITY, false)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let made = command(
        doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": holder1.to_string(),
               "flexible": true}),
    )
    .unwrap();
    assert_eq!(made["flexible"], true, "{made}");
    (holder1, pad)
}

/// Drags a carriage `by` along its rail.
fn drag_along(doc: &mut Document<MockKernel>, carriage: &Value, by: f64) {
    let at = placed(doc, occurrence(carriage));
    let along = at.apply_vector([1.0, 0.0, 0.0]);
    let from = at.translation;
    let target: [f64; 3] = std::array::from_fn(|i| from[i] + along[i] * by);
    command(
        doc,
        json!({"cmd": "drag_occurrence", "occurrence": carriage["occurrence"], "point": from,
               "target": target}),
    )
    .unwrap();
    all_ok(doc);
}

#[test]
fn carriages_in_a_group_across_levels_follow_the_first() {
    let mut doc = design();
    let (c1, c2) = rail_and_two_carriages(&mut doc, 100.0, 250.0);
    let (holder1, pad) = flexible_holder(&mut doc);
    let group = command(
        &mut doc,
        json!({"cmd": "add_rigid_group",
               "occurrences": [c1["occurrence"], c2["occurrence"], format!("{holder1}/{pad}")]}),
    )
    .unwrap();
    assert_eq!(group["error"], Value::Null, "{group}");
    all_ok(&doc);
    assert_slides(&doc, &c1, &c2, 100.0, 250.0);
    let pad_to_c1 = |doc: &Document<MockKernel>| {
        inverse(&doc.path_transform(&[occurrence(&c1)]))
            .after(&doc.path_transform(&[holder1, pad]))
            .apply_point([0.0; 3])
    };
    let held = pad_to_c1(&doc);

    // A drag of the second carriage moves the first with it (it follows
    // the first, whose offset the drag rewrites too), and the Pad.
    drag_along(&mut doc, &c2, 50.0);
    assert_slides(&doc, &c1, &c2, 150.0, 300.0);
    assert!(
        close(pad_to_c1(&doc), held),
        "the Pad held to the first carriage: {:?}, not {held:?}",
        pad_to_c1(&doc)
    );
    // A drag of the first, the same.
    drag_along(&mut doc, &c1, -100.0);
    assert_slides(&doc, &c1, &c2, 50.0, 200.0);
    assert!(close(pad_to_c1(&doc), held), "the Pad held");
}
