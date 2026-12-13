// SPDX-License-Identifier: MIT
//! A shaded sheet's view content reused (mitcad#4558): the `drawing` query
//! leaves out the shaded areas its asker holds (`known_shading`) until a
//! change of the view's geometry, place, shading or appearance changes
//! their key, while an annotation's edit and its undo keep it; a sheet
//! drawn from the cache with more shading to send than its `shade_limit`
//! is left to a job (`uncached`). A balloon's drag snap answers its preview:
//! its circle with its number where it goes and its leader from its
//! anchor, as the drop then draws it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn edge_of(doc: &Document<MockKernel>, body: &str) -> String {
    let body: BodyUid = body.parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .find_map(|e| e.name)
        .unwrap()
}

/// An assembly: Plate (a 40 x 30 x 5 block, F2.b0) placed twice (the
/// second 50 along X), Pin (a 10 x 10 x 20 block at y 40, F4.b0) once; a
/// drawing of the design's top view at 1:1, shaded, with a parts list and
/// a balloon on the second Plate. Returns the balloon's id.
fn shaded_assembly() -> (Document<MockKernel>, u64) {
    let mut doc = Document::new(MockKernel::default());
    let plate = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    )["occurrence"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let second = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": plate,
               "transform": {"translation": [50, 0, 0]}}),
    )["occurrence"]
        .as_str()
        .unwrap()
        .to_owned();
    command(&mut doc, json!({"cmd": "create_component", "name": "Pin"}));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 40], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1", "style": {"shaded": true}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280]}),
    );
    let edge = edge_of(&doc, "F2.b0");
    let balloon = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "picks": [{"body": "F2.b0", "occurrence": second, "edge": edge}]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    (doc, balloon)
}

/// The `drawing` query of D1 with `extra` fields.
fn drawn(doc: &Document<MockKernel>, extra: Value) -> Value {
    let mut asked = json!({"query": "drawing", "drawing": "D1"});
    for (key, value) in extra.as_object().unwrap() {
        asked[key] = value.clone();
    }
    query(doc, asked)
}

fn groups(answer: &Value) -> Vec<Value> {
    answer["sheets"][0]["groups"]
        .as_array()
        .unwrap_or_else(|| panic!("no groups: {answer}"))
        .clone()
}

/// The group of this id.
fn group(answer: &Value, id: &str) -> Value {
    groups(answer)
        .into_iter()
        .find(|g| g["id"] == id)
        .unwrap_or_else(|| panic!("no group {id}"))
}

/// The view's group (the one with shaded areas) of a plain answer: its id
/// and items.
fn shaded_view(answer: &Value) -> (String, Vec<Value>) {
    let g = groups(answer)
        .into_iter()
        .find(|g| {
            g["items"]
                .as_array()
                .is_some_and(|items| items.iter().any(|i| i.get("shade").is_some()))
        })
        .unwrap_or_else(|| panic!("no shaded group: {answer}"));
    (
        g["id"].as_str().unwrap().to_owned(),
        g["items"].as_array().unwrap().clone(),
    )
}

/// A group's `shade_key` and `shade_count`, and whether its areas were
/// left out.
fn keyed(g: &Value) -> (String, usize, bool) {
    (
        g["shade_key"]
            .as_str()
            .unwrap_or_else(|| panic!("no shade_key: {}", g["id"]))
            .to_owned(),
        g["shade_count"].as_u64().unwrap() as usize,
        g["shades_kept"].as_bool().unwrap_or(false),
    )
}

#[test]
fn shading_held_is_not_sent_again_until_the_view_changes() {
    let (mut doc, balloon) = shaded_assembly();
    let plain = drawn(&doc, json!({}));
    let (id, items) = shaded_view(&plain);
    // Asked as before: no keys, every area sent.
    assert!(groups(&plain).iter().all(|g| g.get("shade_key").is_none()));

    // Asked with what is held (nothing yet): the same items, keyed by
    // the areas the group starts with.
    let first = group(&drawn(&doc, json!({"known_shading": {}})), &id);
    let (key, count, kept) = keyed(&first);
    assert!(!kept);
    assert!(count > 0);
    assert_eq!(first["items"].as_array().unwrap(), &items);
    assert!(items[..count].iter().all(|i| i.get("shade").is_some()));
    assert!(items[count..].iter().all(|i| i.get("shade").is_none()));

    // Held: the areas left out, the view's lines sent.
    let held = json!({"known_shading": {id.clone(): key.clone()}});
    let again = group(&drawn(&doc, held.clone()), &id);
    assert_eq!(keyed(&again), (key.clone(), count, true));
    assert_eq!(again["items"].as_array().unwrap()[..], items[count..]);

    // An annotation moved, and its move undone: the same areas.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloon,
               "move": [12, 8]}),
    );
    assert_eq!(
        keyed(&group(&drawn(&doc, held.clone()), &id)),
        (key.clone(), count, true)
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        keyed(&group(&drawn(&doc, held.clone()), &id)),
        (key.clone(), count, true)
    );

    // Another appearance: other paints, sent again.
    command(
        &mut doc,
        json!([
            {"cmd": "create_appearance", "id": "red", "name": "Red", "base_color": [0.9, 0.1, 0.1]},
            {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "red"},
        ]),
    );
    let painted = group(&drawn(&doc, held.clone()), &id);
    let (painted_key, painted_count, kept) = keyed(&painted);
    assert_ne!(painted_key, key);
    assert!(!kept);
    assert!(
        painted["items"].as_array().unwrap()[..painted_count]
            .iter()
            .all(|i| i.get("shade").is_some())
    );

    // The view moved: its areas elsewhere on the sheet, sent again.
    let held = json!({"known_shading": {id.clone(): painted_key.clone()}});
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [10, 0]}),
    );
    let moved = group(&drawn(&doc, held), &id);
    let (moved_key, _, kept) = keyed(&moved);
    assert_ne!(moved_key, painted_key);
    assert!(!kept);

    // Shaded off: no areas, no key.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"shaded": false}}),
    );
    let unshaded = drawn(&doc, json!({"known_shading": {id.clone(): moved_key}}));
    assert!(
        groups(&unshaded)
            .iter()
            .all(|g| g.get("shade_key").is_none())
    );
}

#[test]
fn a_cached_sheet_with_more_shading_than_its_limit_is_left_to_a_job() {
    let (doc, _) = shaded_assembly();
    // Drawn once: its projections and shading in the cache.
    let (id, _) = shaded_view(&drawn(&doc, json!({})));
    let first = group(&drawn(&doc, json!({"known_shading": {}})), &id);
    let (key, count, _) = keyed(&first);

    // Nothing held, no room: not drawn, how many areas said.
    let heavy = drawn(
        &doc,
        json!({"cached": true, "known_shading": {}, "shade_limit": 0}),
    );
    assert_eq!(heavy["uncached"], true, "{heavy}");
    assert_eq!(heavy["shaded_areas"].as_u64(), Some(count as u64));
    assert!(heavy["sheets"][0].get("groups").is_none());

    // Room enough: drawn.
    let roomy = drawn(
        &doc,
        json!({"cached": true, "known_shading": {}, "shade_limit": count}),
    );
    assert!(roomy.get("uncached").is_none(), "{roomy}");
    assert!(!keyed(&group(&roomy, &id)).2);

    // Held: nothing to send, drawn without the areas.
    let light = drawn(
        &doc,
        json!({"cached": true, "known_shading": {id.clone(): key.clone()}, "shade_limit": 0}),
    );
    assert!(light.get("uncached").is_none(), "{light}");
    assert_eq!(keyed(&group(&light, &id)), (key, count, true));
}

/// The first item of a group with this field.
fn item_with<'a>(items: &'a [Value], field: &str) -> &'a Value {
    items
        .iter()
        .find(|i| i.get(field).is_some())
        .unwrap_or_else(|| panic!("no {field} among {items:?}"))
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

#[test]
fn a_dragged_balloon_shows_its_number_and_leader_where_it_goes() {
    let (mut doc, balloon) = shaded_assembly();
    let own = format!("A{balloon}");
    let before = group(&drawn(&doc, json!({})), &own);
    let before = before["items"].as_array().unwrap().clone();
    let snap = query(
        &doc,
        json!({"query": "drawing_snap",
               "command": {"cmd": "edit_drawing_annotation", "drawing": "D1",
                           "annotation": balloon, "move": [12, 8]}}),
    );
    // Off the grid: where it is dragged.
    assert_eq!(snap["snapped"], false, "{snap}");
    assert_eq!(point(&snap["move"]), [12.0, 8.0]);
    let preview = &snap["preview"];
    assert_eq!(preview["group"]["id"], own.as_str(), "{snap}");
    assert_eq!(preview["box"].as_array().map(Vec::len), Some(2), "{snap}");
    let items = preview["group"]["items"].as_array().unwrap().clone();
    // Its number, moved with its circle.
    let (text, was) = (item_with(&items, "text"), item_with(&before, "text"));
    assert_eq!(text["text"], "2");
    assert_eq!(text["text"], was["text"]);
    let (at, at_was) = (point(&text["at"]), point(&was["at"]));
    assert!(
        (at[0] - at_was[0] - 12.0).abs() < 1e-9 && (at[1] - at_was[1] - 8.0).abs() < 1e-9,
        "{at:?} from {at_was:?}"
    );
    // Its leader still from its anchor.
    let tip = point(&item_with(&items, "line")["line"][1]);
    let tip_was = point(&item_with(&before, "line")["line"][1]);
    assert!(
        (tip[0] - tip_was[0]).abs() < 1e-9 && (tip[1] - tip_was[1]).abs() < 1e-9,
        "{tip:?} from {tip_was:?}"
    );

    // Dropped there: drawn as the preview showed it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloon,
               "move": [12, 8]}),
    );
    let after = group(&drawn(&doc, json!({})), &own);
    assert_eq!(after["items"].as_array().unwrap(), &items);
}
