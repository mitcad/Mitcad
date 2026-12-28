// SPDX-License-Identifier: MIT
//! Suppress When on the feature that holds a linked design's bodies
//! (mitcad#7370, GitHub #2038), with the mock kernel: it was refused, as an
//! edit of the linked file, though Suppress takes the same feature by hand.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

const FILE: &str = "Armour.mitcad";
const WEDGE: &str = "Armour_Config == 'Wedge'";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

struct Folder(PathBuf);

impl Folder {
    /// Saves a design of one block, `height` high.
    fn save_block(&self, height: f64) {
        let mut doc = Document::new(MockKernel::default());
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        doc.add_feature(&extrude(sketch, &[&region], height, "new_body", &[]), None)
            .unwrap();
        doc.save_file(&self.0.join(FILE), FileFormat::Single)
            .unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        mitcad_model::testing::remove_temp(&self.0);
    }
}

/// The condition of `feature` in the timeline, and whether it is suppressed.
fn state(doc: &Document<MockKernel>, feature: FeatureUid) -> (Option<String>, bool) {
    let timeline: Value =
        serde_json::from_str(&doc.query(r#"{"query": "timeline"}"#).unwrap()).unwrap();
    let entry = timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(feature))
        .unwrap()
        .clone();
    (
        entry["suppressed_when"].as_str().map(str::to_owned),
        entry["suppressed"].as_bool().unwrap(),
    )
}

#[test]
fn a_linked_designs_feature_follows_a_condition() {
    let folder = Folder(mitcad_model::testing::unique_temp_dir("7370-linked"));
    folder.save_block(5.0);
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Armour_Config", "unit": "Text",
               "expression": "'Forks'", "values": ["'Forks'", "'Wedge'"]}),
    );
    let inserted = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": FILE, "base": folder.0.to_string_lossy()}),
    );
    let linked: ComponentUid = inserted["component"].as_str().unwrap().parse().unwrap();
    let base = doc
        .assembly()
        .component(linked)
        .and_then(|c| c.link.as_ref())
        .unwrap()
        .feature;
    let choose = |doc: &mut Document<MockKernel>, option: &str| {
        command(
            doc,
            json!({"cmd": "set_parameter", "name": "Armour_Config",
                   "expression": format!("'{option}'")}),
        );
    };
    let wedge = Some(WEDGE.to_owned());

    // Kept while it does not hold, and followed both ways.
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": base, "expression": WEDGE}),
    );
    assert_eq!(state(&doc, base), (wedge.clone(), false));
    assert_eq!(doc.component_bodies(linked).len(), 1);
    choose(&mut doc, "Wedge");
    assert_eq!(state(&doc, base), (wedge.clone(), true));
    assert_eq!(doc.component_bodies(linked).len(), 0);
    choose(&mut doc, "Forks");
    assert_eq!(state(&doc, base), (wedge.clone(), false));
    assert_eq!(doc.component_bodies(linked).len(), 1);

    // A plain number at once, and one undo step.
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": base, "expression": "1"}),
    );
    assert_eq!(state(&doc, base), (Some("1".to_owned()), true));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(state(&doc, base), (wedge.clone(), false));

    // The linked file read again leaves the condition.
    folder.save_block(8.0);
    let updated = doc.update_link(Some(linked), Some(&folder.0)).unwrap();
    assert_eq!(updated.updated, [linked]);
    assert_eq!(state(&doc, base), (wedge.clone(), false));

    // So does the design file.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(state(&opened, base), (wedge.clone(), false));
    choose(&mut opened, "Wedge");
    assert_eq!(state(&opened, base), (wedge, true));
}
