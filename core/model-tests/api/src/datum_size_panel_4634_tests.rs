// SPDX-License-Identifier: MIT
//! A construction plane's or axis's display size given with its feature
//! (mitcad#4634, the panels' Display Size): `add_feature`'s and
//! `edit_feature`'s `display_size` in the same undo step as the feature,
//! cleared by null and kept when left out, the preview drawn at the pending
//! size; and Keep Screen Size (`set_datum_screen_size`): the queries, undo,
//! the design file, the display size kept for when it goes off.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err(&format!("{command} was accepted"))
        .0
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn preview(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .preview(&command.to_string())
        .unwrap_or_else(|e| panic!("preview {command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn offset_plane(distance: f64) -> Value {
    json!({"type": "construction_plane",
           "definition": {"type": "offset", "plane": "xy", "distance": distance}})
}

fn z_axis() -> Value {
    json!({"type": "construction_axis",
           "definition": {"type": "two_planes", "plane1": "xz", "plane2": "yz"}})
}

fn origin_point() -> Value {
    json!({"type": "construction_point",
           "definition": {"type": "three_planes", "plane1": "xy", "plane2": "xz", "plane3": "yz"}})
}

/// The datum the `datums` query lists for a uid.
fn listed(doc: &Document<MockKernel>, uid: &str) -> Value {
    let datums = query(doc, json!({"query": "datums"}));
    datums
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["uid"] == uid)
        .unwrap_or_else(|| panic!("{uid} is not in {datums}"))
        .clone()
}

fn listed_size(doc: &Document<MockKernel>, uid: &str) -> Value {
    listed(doc, uid)
        .get("display_size")
        .cloned()
        .unwrap_or(Value::Null)
}

fn features(doc: &Document<MockKernel>) -> usize {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .map_or(0, Vec::len)
}

#[test]
fn a_plane_and_an_axis_are_added_with_their_display_size_in_one_undo_step() {
    let mut doc = Document::new(MockKernel::default());
    // A house's reference plane, 5 m across.
    let depth = doc.undo_depth();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": offset_plane(10.0), "display_size": 5000}),
    );
    assert_eq!(added["uid"], "F1", "{added}");
    assert_eq!(
        doc.undo_depth(),
        depth + 1,
        "the add and its size are one step"
    );
    assert_eq!(listed_size(&doc, "F1"), json!(5000.0));
    let drawn = &listed(&doc, "F1")["drawn"];
    assert_eq!(drawn["source"], "display_size", "{drawn}");
    assert_eq!(drawn["size"], json!(5000.0), "{drawn}");
    let label = doc.undo_label().unwrap().to_owned();
    assert!(label.contains("Plane1"), "{label}");

    // A tower's axis, 30 m long.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": z_axis(), "display_size": 30000}),
    );
    assert_eq!(doc.undo_depth(), depth + 2);
    assert_eq!(listed_size(&doc, "F2"), json!(30000.0));

    // Without one: fitted or the default, as before.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": offset_plane(20.0)}),
    );
    assert_eq!(listed_size(&doc, "F3"), Value::Null);
    assert_eq!(listed(&doc, "F3")["drawn"]["source"], "default");

    // One undo takes the axis back with its size, redo brings both.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(features(&doc), 1);
    assert_eq!(doc.datum_display_size("F2".parse().unwrap()), None);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(listed_size(&doc, "F2"), json!(30000.0));

    // Saved with the features and read back.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(listed_size(&loaded, "F1"), json!(5000.0));
    assert_eq!(listed_size(&loaded, "F2"), json!(30000.0));
}

#[test]
fn a_display_size_the_model_does_not_keep_adds_nothing() {
    let mut doc = Document::new(MockKernel::default());
    let depth = doc.undo_depth();
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": origin_point(), "display_size": 50}),
    );
    assert!(
        error.contains("only construction planes and axes have a display size"),
        "{error}"
    );
    for size in [json!(0), json!(-5), json!(2.0e6)] {
        let error = refused(
            &mut doc,
            json!({"cmd": "add_feature", "def": offset_plane(10.0), "display_size": size}),
        );
        assert!(error.contains("must be greater than 0"), "{size}: {error}");
    }
    assert_eq!(doc.undo_depth(), depth);
    assert_eq!(features(&doc), 0);
}

#[test]
fn an_edit_sets_clears_or_keeps_the_display_size_in_one_undo_step() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": offset_plane(10.0)}),
    );
    // A size the resize handles set, which the edit panel loads.
    command(
        &mut doc,
        json!({"cmd": "set_datum_display_size", "uid": "F1", "size": 40}),
    );
    let feature = query(&doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(feature["display_size"], json!(40.0), "{feature}");

    // A bridge's plane: 20 m, with a new distance, one step.
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": offset_plane(15.0),
               "display_size": 20000}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(listed_size(&doc, "F1"), json!(20000.0));
    assert_eq!(listed(&doc, "F1")["origin"], json!([0.0, 0.0, 15.0]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(listed_size(&doc, "F1"), json!(40.0));
    assert_eq!(listed(&doc, "F1")["origin"], json!([0.0, 0.0, 10.0]));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(listed_size(&doc, "F1"), json!(20000.0));

    // Left out: kept.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": offset_plane(12.0)}),
    );
    assert_eq!(listed_size(&doc, "F1"), json!(20000.0));

    // The size alone, the definition as it is: one step.
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": offset_plane(12.0),
               "display_size": 5000}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(listed_size(&doc, "F1"), json!(5000.0));

    // Null: drawn fitted again (the default here), one step.
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": offset_plane(12.0),
               "display_size": null}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(listed_size(&doc, "F1"), Value::Null);
    assert_eq!(listed(&doc, "F1")["drawn"]["source"], "default");

    // A size refused leaves the feature as it was.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": offset_plane(30.0),
               "display_size": -1}),
    );
    assert!(error.contains("must be greater than 0"), "{error}");
    assert_eq!(listed(&doc, "F1")["origin"], json!([0.0, 0.0, 12.0]));
}

#[test]
fn the_preview_is_drawn_at_the_pending_display_size() {
    let mut doc = Document::new(MockKernel::default());
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": offset_plane(10.0), "display_size": 5000}),
    );
    let drawn = &report["datum"]["drawn"];
    assert_eq!(drawn["source"], "display_size", "{report}");
    assert_eq!(drawn["size"], json!(5000.0), "{report}");
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": offset_plane(10.0)}),
    );
    assert_eq!(report["datum"]["drawn"]["source"], "default", "{report}");

    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": z_axis(), "display_size": 30000}),
    );
    // Left out: the axis's own size; null: fitted; a value: that value.
    let own = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": z_axis()}),
    );
    assert_eq!(own["datum"]["drawn"]["size"], json!(30000.0), "{own}");
    let cleared = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": z_axis(), "display_size": null}),
    );
    assert_eq!(cleared["datum"]["drawn"]["source"], "default", "{cleared}");
    let pending = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": z_axis(), "display_size": 250}),
    );
    assert_eq!(pending["datum"]["drawn"]["size"], json!(250.0), "{pending}");
    // The preview changes nothing.
    assert_eq!(listed_size(&doc, "F1"), json!(30000.0));
}

/// The panel's Keep Screen Size and an emptied Display Size (mitcad#8084):
/// each in the step of its add or edit.
#[test]
fn an_add_and_an_edit_take_keep_screen_size_and_clear_size_and_place_in_their_step() {
    let mut doc = Document::new(MockKernel::default());
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": offset_plane(10.0), "display_size": [220, 30],
               "screen_size": true}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    let label = doc.undo_label().unwrap().to_owned();
    assert!(!label.contains("Screen Size"), "{label}");
    assert_eq!(listed(&doc, "F1")["screen_size"], json!(true));
    assert_eq!(listed_size(&doc, "F1"), json!([220.0, 30.0]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(features(&doc), 0);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(listed(&doc, "F1")["screen_size"], json!(true));

    // Left out, both stay; the preview is drawn as kept.
    command(
        &mut doc,
        json!({"cmd": "set_datum_display_offset", "uid": "F1", "offset": [5, 6]}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": offset_plane(12.0)}),
    );
    assert_eq!(listed(&doc, "F1")["screen_size"], json!(true));
    let own = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": offset_plane(12.0)}),
    );
    assert_eq!(
        own["datum"]["drawn"]["rect"]["center"],
        json!([5.0, 6.0, 12.0]),
        "{own}"
    );

    // The field emptied and the box cleared, the definition as it is.
    let depth = doc.undo_depth();
    let cleared = json!({"cmd": "edit_feature", "uid": "F1", "def": offset_plane(12.0),
                         "display_size": null, "display_offset": null, "screen_size": false});
    let shown = preview(&mut doc, cleared.clone());
    assert_eq!(
        shown["datum"]["drawn"]["rect"]["center"],
        json!([0.0, 0.0, 12.0]),
        "{shown}"
    );
    command(&mut doc, cleared);
    assert_eq!(doc.undo_depth(), depth + 1);
    let plane = listed(&doc, "F1");
    for gone in ["display_size", "display_offset", "screen_size"] {
        assert!(plane.get(gone).is_none(), "{gone}: {plane}");
    }

    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": origin_point(), "screen_size": true}),
    );
    assert!(error.contains("keep a screen size"), "{error}");
    assert_eq!(features(&doc), 1);
}

#[test]
fn keep_screen_size_is_kept_per_plane_and_axis_with_undo_and_in_the_file() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": offset_plane(10.0), "display_size": 5000}),
    );
    command(&mut doc, json!({"cmd": "add_feature", "def": z_axis()}));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": offset_plane(20.0)}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": origin_point()}),
    );
    // Off for every feature at first.
    for uid in ["F1", "F2", "F3"] {
        assert!(listed(&doc, uid).get("screen_size").is_none(), "{uid}");
    }

    let result = command(
        &mut doc,
        json!({"cmd": "set_datum_screen_size", "uid": "F1", "on": true}),
    );
    assert_eq!(result["recomputed"], 0, "{result}");
    assert_eq!(doc.undo_label(), Some("Keep Screen Size Plane1"));
    command(
        &mut doc,
        json!({"cmd": "set_datum_screen_size", "uid": "F2", "on": true}),
    );
    assert_eq!(doc.undo_label(), Some("Keep Screen Size Axis1"));
    assert_eq!(listed(&doc, "F1")["screen_size"], json!(true));
    assert_eq!(listed(&doc, "F2")["screen_size"], json!(true));
    assert!(listed(&doc, "F3").get("screen_size").is_none());
    assert_eq!(
        query(&doc, json!({"query": "datum", "uid": "F2"}))["screen_size"],
        json!(true)
    );
    assert_eq!(
        query(&doc, json!({"query": "feature", "uid": "F1"}))["screen_size"],
        json!(true)
    );
    // The size in millimetres is kept for when it goes off.
    assert_eq!(listed_size(&doc, "F1"), json!(5000.0));

    // The same again is no step.
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "set_datum_screen_size", "uid": "F1", "on": true}),
    );
    assert_eq!(doc.undo_depth(), depth);

    // Undo and redo.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(listed(&doc, "F2").get("screen_size").is_none());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(listed(&doc, "F2")["screen_size"], json!(true));

    // Saved with the feature and read back.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["features"][0]["screen_size"], json!(true));
    assert_eq!(file["features"][1]["screen_size"], json!(true));
    assert!(file["features"][2].get("screen_size").is_none());
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert!(loaded.datum_screen_size("F1".parse().unwrap()));
    assert!(loaded.datum_screen_size("F2".parse().unwrap()));
    assert!(!loaded.datum_screen_size("F3".parse().unwrap()));

    // Off: its size in millimetres as before.
    command(
        &mut doc,
        json!({"cmd": "set_datum_screen_size", "uid": "F1", "on": false}),
    );
    assert_eq!(doc.undo_label(), Some("Model Size Plane1"));
    assert!(listed(&doc, "F1").get("screen_size").is_none());
    assert_eq!(listed_size(&doc, "F1"), json!(5000.0));
    assert_eq!(listed(&doc, "F1")["drawn"]["size"], json!(5000.0));

    // Only planes and axes.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_datum_screen_size", "uid": "F4", "on": true}),
    );
    assert!(error.contains("Point1 has no screen size"), "{error}");

    // A file with it on another feature reads without it; one that is no
    // flag is refused.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["features"][3]["screen_size"] = json!(true);
    let loaded = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    assert!(!loaded.datum_screen_size("F4".parse().unwrap()));
    file["features"][1]["screen_size"] = json!("yes");
    let error = Document::from_json(&file.to_string(), MockKernel::default())
        .err()
        .expect("a screen_size that is no flag was read");
    assert!(error.to_string().contains("screen_size"), "{error}");

    // Deleting the feature forgets it.
    command(
        &mut doc,
        json!({"cmd": "delete_feature", "uid": "F2", "dependents": true}),
    );
    assert!(!doc.to_json().contains("screen_size"));
}
