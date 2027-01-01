// SPDX-License-Identifier: MIT
//! The order of the browser's folders (mitcad#8211) with the mock kernel:
//! `reorder_folder` for each kind of list, what keeps and what drops a
//! folder's place, the design file, a script and a copy of the component.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureFolderKind, FolderListKind};
use mitcad_model_api::DocumentApi;
use mitcad_model_api::script_export::export_script;
use mitcad_model_commands::prelude::*;

type Doc = Document<MockKernel>;
/// For each kind of list: the kind, its command and the items' fields.
type Kinds = Vec<(FolderListKind, &'static str, Vec<Value>)>;

const ROOT: ComponentUid = ComponentUid::ROOT;

fn command(doc: &mut Doc, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// Four components, bodies, sketches and construction planes in the root:
/// the commands' field and uid of each, by the kind of their list.
fn design() -> (Doc, Kinds) {
    let mut doc = Document::new(MockKernel::default());
    let (mut components, mut bodies) = (Vec::new(), Vec::new());
    let (mut sketches, mut planes) = (Vec::new(), Vec::new());
    for i in 0..4 {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [20.0 * f64::from(i), 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        let block = doc
            .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
            .unwrap()
            .uid;
        let plane = command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": 5}}}),
        );
        let (_, at) = doc
            .create_component(None, Transform::IDENTITY, false)
            .unwrap();
        components.push(json!({"occurrence": at.to_string()}));
        bodies.push(json!({"uid": format!("{block}.b0")}));
        sketches.push(json!({"uid": sketch}));
        planes.push(json!({"uid": plane["uid"]}));
    }
    let kinds = vec![
        (
            FolderListKind::Components,
            "set_occurrence_folder",
            components,
        ),
        (FolderListKind::Bodies, "set_body_folder", bodies),
        (FolderListKind::Sketches, "set_sketch_folder", sketches),
        (
            FolderListKind::Construction,
            "set_construction_folder",
            planes,
        ),
    ];
    (doc, kinds)
}

/// An item into a folder, or out of its folder.
fn put(doc: &mut Doc, cmd: &str, item: &Value, folder: Option<&str>) {
    let mut step = item.clone();
    step["cmd"] = json!(cmd);
    step["folder"] = json!(folder);
    command(doc, step);
}

#[test]
fn reordered_folders_keep_their_order() {
    let (mut doc, kinds) = design();
    for (_, cmd, items) in &kinds {
        for (item, folder) in items.iter().zip(["A", "B", "C"]) {
            put(&mut doc, cmd, item, Some(folder));
        }
    }
    // Never reordered: the order of the first items, and nothing kept.
    assert!(!doc.to_json().contains("folder_order"));
    let recomputes = doc.recompute_count();
    for (kind, cmd, items) in &kinds {
        let folders = |doc: &Doc| doc.browser_folders(ROOT, *kind).join(" ");
        assert_eq!(folders(&doc), "A B C", "{kind:?}");
        let reorder = json!({"cmd": "reorder_folder", "component": "C0", "kind": kind,
                             "folder": "C", "index": 0});
        let answer = command(&mut doc, reorder.clone());
        assert_eq!(answer["index"], 0);
        assert_eq!(answer["folders"], json!(["C", "A", "B"]));
        let listed: Value =
            serde_json::from_str(&doc.query(r#"{"query": "components"}"#).unwrap()).unwrap();
        assert_eq!(
            listed["components"][0]["folder_order"][json!(kind).as_str().unwrap()],
            json!(["C", "A", "B"])
        );
        let depth = doc.undo_depth();
        command(&mut doc, reorder);
        assert_eq!(doc.undo_depth(), depth, "the same order is no step");

        assert_eq!(doc.undo().as_deref(), Some("Reorder C"));
        assert_eq!(folders(&doc), "A B C");
        doc.redo();
        let text = doc.to_json();
        let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
        opened.recompute();
        assert_eq!(opened.to_json(), text);
        assert_eq!(folders(&opened), "C A B");

        let rename = match kind {
            FolderListKind::Components => "rename_occurrence_folder",
            FolderListKind::Bodies => "rename_body_folder",
            FolderListKind::Sketches => "rename_sketch_folder",
            FolderListKind::Construction => "rename_construction_folder",
        };
        command(
            &mut doc,
            json!({"cmd": rename, "component": "C0", "folder": "B", "name": "D"}),
        );
        put(&mut doc, cmd, &items[3], Some("A"));
        assert_eq!(folders(&doc), "C A D");
        // Dissolved, its place is gone: a new folder of the name comes last.
        put(&mut doc, cmd, &items[0], None);
        assert_eq!(folders(&doc), "C A D");
        put(&mut doc, cmd, &items[3], None);
        assert_eq!(folders(&doc), "C D");
        put(&mut doc, cmd, &items[0], Some("A"));
        assert_eq!(folders(&doc), "C D A");

        for (folder, index, why) in [
            ("B", 0, "has no folder B among its"),
            ("A", 3, "from 0 to 2"),
        ] {
            let refused = json!({"cmd": "reorder_folder", "component": "C0", "kind": kind,
                                 "folder": folder, "index": index});
            let error = doc.command(&refused.to_string()).unwrap_err().to_string();
            assert!(error.contains(why), "{error}");
        }
    }
    assert_eq!(doc.recompute_count(), recomputes);

    // C's body comes after the marker: C keeps its place while the folders
    // that are shown are reordered.
    let bodies = |doc: &Doc| doc.browser_folders(ROOT, FolderListKind::Bodies);
    let end = doc.marker();
    doc.set_marker(6).unwrap();
    assert_eq!(bodies(&doc), ["D", "A"]);
    command(
        &mut doc,
        json!({"cmd": "reorder_folder", "component": "C0", "kind": "bodies", "folder": "A",
               "index": 0}),
    );
    doc.set_marker(end).unwrap();
    assert_eq!(bodies(&doc), ["C", "A", "D"]);
}

#[test]
fn a_copy_and_a_script_bring_the_order_of_the_folders() {
    let mut source = Document::new(MockKernel::default());
    let mut sketches: Vec<FeatureUid> = Vec::new();
    for folder in ["A", "B"] {
        let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
        source
            .set_feature_folder(sketch, FeatureFolderKind::Sketches, Some(folder))
            .unwrap();
        sketches.push(sketch);
    }
    source
        .reorder_folders(ROOT, FolderListKind::Sketches, &["B".to_owned()], 0)
        .unwrap();

    let mut doc = Document::new(MockKernel::default());
    let (into, _) = doc
        .create_component(Some("Inserted"), Transform::IDENTITY, false)
        .unwrap();
    doc.fill_component_copy(&source, into, Some("Part"))
        .unwrap();
    assert_eq!(
        doc.browser_folders(into, FolderListKind::Sketches),
        ["B", "A"]
    );

    let script = export_script(&source, None).unwrap().script;
    let mut replayed = Document::new(MockKernel::default());
    for step in script.iter().filter(|step| step.get("cmd").is_some()) {
        command(&mut replayed, step.clone());
    }
    assert_eq!(
        replayed.browser_folders(ROOT, FolderListKind::Sketches),
        ["B", "A"]
    );
}
