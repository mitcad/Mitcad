// SPDX-License-Identifier: MIT
//! A Rest Machining that follows a chosen operation and has no areas of
//! its own (mitcad#2915, follow-up of mitcad#2821): its panel's Auto
//! Bottom (`cam_operation_auto`) comes from the chosen operation's areas,
//! the depth its toolpath cuts to; none while the chosen operation cannot
//! be followed, as Generate refuses it then.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;

use super::{FLOOR, add, near, planar_face, plate};
use super::{command, query};

/// The values of the rest's empty fields: a new one's with `changes`, or
/// the saved `operation`'s.
fn auto(doc: &Document<MockKernel>, operation: Option<&Value>, changes: Value) -> Value {
    let mut asked = json!({"query": "cam_operation_auto", "setup": 1, "changes": changes});
    if let Some(id) = operation {
        asked["operation"] = id.clone();
    }
    query(doc, asked)["values"].clone()
}

/// A rest machining by the 6 mm end mill following `chosen`, without areas
/// or a Bottom of its own.
fn rest_following(chosen: &Value) -> Value {
    json!({"name": "Rest", "kind": {"type": "rest", "source": {"kind": "operation", "operation": chosen}},
           "tool": 1})
}

#[test]
fn a_rest_without_areas_shows_the_chosen_operations_bottom_that_it_cuts_to() {
    let mut doc = plate();
    // A roughing of the recess stopped 2 mm short of its floor (-4): the
    // rest takes the floor of the roughing's picks, not its Bottom set.
    let roughing = add(
        &mut doc,
        json!({"name": "Roughing", "kind": {"type": "pocket"}, "tool": 1,
               "inputs": [planar_face(FLOOR)], "depths": {"bottom": -2}}),
    );

    // A new one, before it is added.
    let values = auto(&doc, None, rest_following(&roughing));
    let bottom = &values["bottom"];
    assert_eq!(bottom["source"], "followed_picks", "{values}");
    near(bottom["value"].as_f64().unwrap(), -4.0);

    // Saved, edited: the same.
    let rest = add(&mut doc, rest_following(&roughing));
    let saved = auto(&doc, Some(&rest), json!({}));
    assert_eq!(saved["bottom"], values["bottom"], "{saved}");

    // The toolpath cuts down to it.
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == rest)
        .unwrap_or_else(|| panic!("the rest in {paths}"));
    assert!(path.get("error").is_none(), "{path}");
    near(
        path["bounds"][0][2].as_f64().unwrap(),
        bottom["value"].as_f64().unwrap(),
    );

    // Areas of its own: their depth, as picks.
    let own = auto(&doc, Some(&rest), json!({"inputs": [planar_face(FLOOR)]}));
    assert_eq!(own["bottom"]["source"], "picks", "{own}");
    near(own["bottom"]["value"].as_f64().unwrap(), -4.0);

    // The chosen operation suppressed: Generate refuses the rest, the
    // panel shows plain Auto.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": roughing,
               "changes": {"suppressed": true}}),
    );
    let values = auto(&doc, Some(&rest), json!({}));
    assert!(values.get("bottom").is_none(), "{values}");
}
