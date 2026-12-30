// SPDX-License-Identifier: MIT
//! Folders of a component's Sketches and Construction folders (mitcad#7754)
//! with the mock kernel: the commands and their undo steps, what the
//! queries list, the design file, a construction set's items and what is
//! refused.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureFolderKind};
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::*;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

fn plane(doc: &mut Document<MockKernel>, distance: f64) -> FeatureUid {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": distance}}}),
    )["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

/// Each feature's folder in the `timeline` query, "" for none.
fn folders(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["folder"].as_str().unwrap_or("").to_owned())
        .collect()
}

#[test]
fn sketch_and_construction_folders_are_set_renamed_saved_and_undone() {
    let mut doc = Document::new(MockKernel::default());
    let first = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let spatial: FeatureUid = command(&mut doc, json!({"cmd": "sketch3d.create"}))["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let last = doc.add_sketch(SketchPlane::Xz).unwrap().uid;
    let rib = plane(&mut doc, 5.0);
    assert_eq!(folders(&doc), ["", "", "", ""]);
    let recomputes = doc.recompute_count();

    // Two folders of the sketches, and one of the construction geometry
    // with the name of one of them: each kind has its own.
    let set = command(
        &mut doc,
        json!({"cmd": "set_sketch_folder", "uid": first, "folder": " Wing "}),
    );
    assert_eq!(set["folder"], "Wing");
    for (uid, folder) in [(spatial, "Wing"), (last, "Tail")] {
        command(
            &mut doc,
            json!({"cmd": "set_sketch_folder", "uid": uid, "folder": folder}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "set_construction_folder", "uid": rib, "folder": "Wing"}),
    );
    assert_eq!(folders(&doc), ["Wing", "Wing", "Tail", "Wing"]);
    assert_eq!(
        query(&doc, json!({"query": "datum", "uid": rib}))["folder"],
        "Wing"
    );
    assert_eq!(
        query(&doc, json!({"query": "feature", "uid": first}))["folder"],
        "Wing"
    );
    assert_eq!(
        doc.feature_folders(ComponentUid::ROOT, FeatureFolderKind::Sketches),
        ["Wing", "Tail"]
    );

    // Renamed: both sketches, not the construction plane.
    command(
        &mut doc,
        json!({"cmd": "rename_sketch_folder", "component": "C0", "folder": "Wing", "name": "Left Wing"}),
    );
    assert_eq!(folders(&doc), ["Left Wing", "Left Wing", "Tail", "Wing"]);
    command(
        &mut doc,
        json!({"cmd": "rename_construction_folder", "component": "C0", "folder": "Wing", "name": "Ribs"}),
    );
    assert_eq!(folders(&doc), ["Left Wing", "Left Wing", "Tail", "Ribs"]);

    // On the features' entries of the file, and read back.
    let text = doc.to_json();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["features"][0]["folder"], "Left Wing");
    assert_eq!(file["features"][3]["folder"], "Ribs");
    let loaded = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(folders(&loaded), folders(&doc));
    assert_eq!(loaded.to_json(), text);

    // An item in a construction set keeps its folder.
    let before = folders(&doc);
    command(
        &mut doc,
        json!({"cmd": "add_construction_set", "name": "Guides", "activate": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_construction_set_members", "name": "Guides", "add": [{"feature": first}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_construction_set", "name": "Guides"}),
    );
    assert_eq!(folders(&doc), before);
    // Nothing recomputed so far. The undo of the construction set's steps
    // may recompute; that of the folders' steps, below, must not.
    assert_eq!(doc.recompute_count(), recomputes);
    for _ in 0..3 {
        doc.undo();
    }
    let recomputes = doc.recompute_count();

    // Refused, with nothing changed: the wrong kind, an empty name, a name
    // another folder there has, a folder there is not.
    for (refused, why) in [
        (
            json!({"cmd": "set_sketch_folder", "uid": rib, "folder": "Tail"}),
            "is not a sketch",
        ),
        (
            json!({"cmd": "set_construction_folder", "uid": first, "folder": "Ribs"}),
            "is not construction geometry",
        ),
        (
            json!({"cmd": "set_sketch_folder", "uid": first, "folder": " "}),
            "the folder name is empty",
        ),
        (
            json!({"cmd": "rename_sketch_folder", "component": "C0", "folder": "Tail", "name": "Left Wing"}),
            "already has a folder named Left Wing",
        ),
        (
            json!({"cmd": "rename_sketch_folder", "component": "C0", "folder": "Ribs", "name": "Spars"}),
            "has no folder Ribs",
        ),
    ] {
        let error = rejected(&mut doc, refused);
        assert!(error.contains(why), "{error}");
    }
    assert_eq!(folders(&doc), before);

    // Out of its folder; each step undone, none of it recomputing.
    command(&mut doc, json!({"cmd": "set_sketch_folder", "uid": last}));
    assert_eq!(folders(&doc), ["Left Wing", "Left Wing", "", "Ribs"]);
    let name = doc.feature(last).unwrap().name.clone();
    for label in [
        format!("Take {name} out of its Folder"),
        "Rename Wing to Ribs".to_owned(),
        "Rename Wing to Left Wing".to_owned(),
    ] {
        assert_eq!(doc.undo(), Some(label));
    }
    assert_eq!(folders(&doc), ["Wing", "Wing", "Tail", "Wing"]);
    for _ in 0..4 {
        doc.undo();
    }
    assert_eq!(folders(&doc), ["", "", "", ""]);
    assert_eq!(doc.recompute_count(), recomputes);
}
