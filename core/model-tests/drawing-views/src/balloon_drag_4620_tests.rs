// SPDX-License-Identifier: MIT
//! A balloon dragged among a dozen others (mitcad#4620): at each place the
//! pointer is held, `drawing_snap` answers the balloon's preview, its
//! circle with its number where the drag puts it and its leader from the
//! rim to its arrow, which stays on its component; the drop draws it as the
//! last preview showed it, with Snap to Grid off, on, and bypassed (`free`),
//! the other balloons as they were, and one Undo puts it back.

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

/// An assembly of four blocks of different sizes, each placed three times
/// (twelve occurrences), seen from the top at 1:1 on D1 with a bill of
/// materials and a balloon on each occurrence: twelve balloons, numbered
/// 1 to 4 by the list. Returns the balloons' ids.
fn crowded_assembly() -> (Document<MockKernel>, Vec<u64>) {
    let mut doc = Document::new(MockKernel::default());
    let mut picks: Vec<(String, String)> = Vec::new();
    for k in 0..4u32 {
        let first = command(
            &mut doc,
            json!({"cmd": "create_component", "name": format!("Block{k}")}),
        )["occurrence"]
            .as_str()
            .unwrap()
            .to_owned();
        let sketch = format!("F{}", 2 * k + 1);
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch,
                 "corner": [f64::from(k) * 25.0, 0.0], "width": 12.0 + f64::from(k) * 2.0, "height": 8},
                {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
                  "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            ]),
        );
        command(
            &mut doc,
            json!({"cmd": "activate_component", "component": "C0"}),
        );
        let body = format!("F{}.b0", 2 * k + 2);
        picks.push((body.clone(), first.clone()));
        for j in 1..3 {
            let copy = command(
                &mut doc,
                json!({"cmd": "copy_occurrence", "occurrence": first,
                       "transform": {"translation": [0, 20 * j, 0]}}),
            )["occurrence"]
                .as_str()
                .unwrap()
                .to_owned();
            picks.push((body.clone(), copy));
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [330, 280]}),
    );
    let mut balloons = Vec::new();
    for (body, occurrence) in &picks {
        let edge = edge_of(&doc, body);
        balloons.push(
            command(
                &mut doc,
                json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
                       "picks": [{"body": body, "occurrence": occurrence, "edge": edge}]}),
            )["annotation"]
                .as_u64()
                .unwrap(),
        );
    }
    (doc, balloons)
}

/// The groups of D1's sheet as drawn.
fn groups(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .clone()
}

/// The items of the group of this id.
fn items(groups: &[Value], id: &str) -> Vec<Value> {
    groups
        .iter()
        .find(|g| g["id"] == id)
        .unwrap_or_else(|| panic!("no group {id}"))["items"]
        .as_array()
        .unwrap()
        .clone()
}

/// The first item with this field.
fn item_with<'a>(items: &'a [Value], field: &str) -> &'a Value {
    items
        .iter()
        .find(|i| i.get(field).is_some())
        .unwrap_or_else(|| panic!("no {field} among {items:?}"))
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// A balloon's number, its circle's centre and radius, and its leader's
/// ends (from the rim, to the arrow's tip).
fn balloon(items: &[Value]) -> (String, [f64; 2], f64, [f64; 2], [f64; 2]) {
    let arc = &item_with(items, "arc")["arc"];
    let line = &item_with(items, "line")["line"];
    (
        item_with(items, "text")["text"]
            .as_str()
            .unwrap()
            .to_owned(),
        point(&arc["center"]),
        arc["radius"].as_f64().unwrap(),
        point(&line[0]),
        point(&line[1]),
    )
}

/// The drag of `balloon` by `delta` as the sheet asks it while the pointer
/// is held there: the move its drop runs and the preview's items. Checks
/// the preview is the balloon's own, its number and circle moved by that
/// move, its leader from the rim to the arrow that stays.
fn held(
    doc: &Document<MockKernel>,
    id: u64,
    delta: [f64; 2],
    free: bool,
    before: &[Value],
) -> (Value, [f64; 2], Vec<Value>) {
    let snap = query(
        doc,
        json!({"query": "drawing_snap", "free": free,
               "command": {"cmd": "edit_drawing_annotation", "drawing": "D1",
                           "annotation": id, "move": delta}}),
    );
    let preview = &snap["preview"];
    assert_eq!(preview["group"]["id"], format!("A{id}"), "{snap}");
    assert_eq!(preview["box"].as_array().map(Vec::len), Some(2), "{snap}");
    let moved = point(&snap["move"]);
    let items = preview["group"]["items"].as_array().unwrap().clone();
    let (number, center, radius, rim, tip) = balloon(&items);
    let (number_was, center_was, _, _, tip_was) = balloon(before);
    assert_eq!(number, number_was, "{snap}");
    let at = point(&item_with(&items, "text")["at"]);
    let at_was = point(&item_with(before, "text")["at"]);
    assert!(
        close(at, [at_was[0] + moved[0], at_was[1] + moved[1]]),
        "the number at {at:?} from {at_was:?} by {moved:?}"
    );
    assert!(
        close(center, [center_was[0] + moved[0], center_was[1] + moved[1]]),
        "{center:?} from {center_was:?} by {moved:?}"
    );
    assert!(close(tip, tip_was), "{tip:?} from {tip_was:?}");
    let reach = ((rim[0] - center[0]).powi(2) + (rim[1] - center[1]).powi(2)).sqrt();
    assert!(
        (reach - radius).abs() < 1e-9,
        "{rim:?} off the rim of {center:?}, {radius}"
    );
    (snap, moved, items)
}

/// Every group but the balloon's, as they are drawn.
fn others(groups: &[Value], id: u64) -> Vec<Value> {
    let own = format!("A{id}");
    groups.iter().filter(|g| g["id"] != own).cloned().collect()
}

/// Drags `id` through `deltas`, holding the pointer at each, then drops it
/// at the last one: drawn as the last preview showed it, the other groups
/// as they were; one Undo puts it back.
fn drag_and_drop(
    doc: &mut Document<MockKernel>,
    id: u64,
    deltas: &[[f64; 2]],
    free: bool,
) -> Value {
    let own = format!("A{id}");
    let drawn = groups(doc);
    let before = items(&drawn, &own);
    let mut last = None;
    for delta in deltas {
        last = Some(held(doc, id, *delta, free, &before));
    }
    let (snap, moved, preview) = last.unwrap();
    let depth = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "document"}))["undo_depth"]
            .as_u64()
            .unwrap()
    };
    let depth_before = depth(doc);
    command(
        doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "move": moved}),
    );
    let after = groups(doc);
    assert_eq!(items(&after, &own), preview);
    assert_eq!(others(&after, id), others(&drawn, id));
    // One step: Undo puts it back where it was.
    assert_eq!(depth(doc), depth_before + 1);
    command(doc, json!({"cmd": "undo"}));
    assert_eq!(items(&groups(doc), &own), before);
    assert_eq!(depth(doc), depth_before);
    command(doc, json!({"cmd": "redo"}));
    assert_eq!(items(&groups(doc), &own), preview);
    snap
}

/// Places the pointer is held at around the crowded view, sheet mm.
const HELD: [[f64; 2]; 4] = [[12.0, 8.0], [-31.3, 6.2], [4.4, -27.9], [43.7, 38.1]];

#[test]
fn a_dragged_balloon_among_others_drops_as_its_last_preview_off_the_grid() {
    let (mut doc, balloons) = crowded_assembly();
    assert_eq!(balloons.len(), 12);
    // Their numbers: the list's four rows, three balloons each.
    let drawn = groups(&doc);
    let mut numbers: Vec<String> = balloons
        .iter()
        .map(|id| balloon(&items(&drawn, &format!("A{id}"))).0)
        .collect();
    numbers.sort();
    numbers.dedup();
    assert_eq!(numbers, ["1", "2", "3", "4"]);
    let id = balloons[5];
    let snap = drag_and_drop(&mut doc, id, &HELD, false);
    // Off the grid: where it is dragged.
    assert_eq!(snap["snapped"], false, "{snap}");
    assert!(close(point(&snap["move"]), HELD[3]), "{snap}");
}

#[test]
fn a_dragged_balloon_drops_as_its_last_preview_on_the_grid_and_bypassed() {
    let (mut doc, balloons) = crowded_assembly();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": 5, "snap_grid": true}),
    );
    // Snap to Grid: the preview where the grid puts it.
    let snap = drag_and_drop(&mut doc, balloons[7], &HELD, false);
    assert_eq!(snap["snapped"], true, "{snap}");
    assert_eq!(snap["grid"], 5.0, "{snap}");
    // Shift or Alt held (free): where it is dragged, the grid on.
    let snap = drag_and_drop(&mut doc, balloons[2], &HELD, true);
    assert_eq!(snap["snapped"], false, "{snap}");
    assert!(close(point(&snap["move"]), HELD[3]), "{snap}");
}
