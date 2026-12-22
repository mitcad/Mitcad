// SPDX-License-Identifier: MIT
//! Drawing Only designs (mitcad#5815) with the mock kernel: a schematic
//! design started with the Drawing Only preset holds a drawing and two
//! wire ferrules bought for it, refuses model geometry through the JSON
//! commands and the direct calls, and keeps its preset when saved and
//! opened again; a policy change keeps what a design holds. Linked twice
//! into an assembly, its ferrules count four in the Bill of Materials (each
//! view), on a drawing's parts list and in the rows an export writes, with
//! no row for the schematic itself; a changed quantity read with Update
//! Link and a removed placement change both totals, with no row twice.
//! Undo and redo of the insert, a source that is gone and back, and an
//! ordinary empty design still refused as a link.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::policy::{DesignPreset, Policy};
use mitcad_model::testing::MockKernel;

use super::purchased_inserted_tests::{base, insert, place_again, row, rows};
use super::purchased_items_tests::{command, query};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// A new design of `preset`.
fn design(preset: DesignPreset) -> Document<MockKernel> {
    Document::new_design_from_preset(MockKernel::default(), LengthUnit::Millimetre, preset)
}

/// The schematic: a Drawing Only design with a drawing Wiring and two
/// wire ferrules (`ferrules` of them).
fn schematic(ferrules: u32) -> Document<MockKernel> {
    let mut doc = design(DesignPreset::DrawingOnly);
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "name": "Wiring", "size": "A3"}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Wire ferrule",
               "quantity": ferrules.to_string(), "part_number": "WF-075"}),
    )
    .unwrap();
    doc
}

fn refused(doc: &mut Document<MockKernel>, cmd: Value) -> String {
    match command(doc, cmd.clone()) {
        Ok(answer) => panic!("{cmd} was accepted: {answer}"),
        Err(e) => e,
    }
}

/// The rows of a Bill of Materials view that are not purchased items:
/// their components' names.
fn part_rows(doc: &Document<MockKernel>, view: &str) -> Vec<String> {
    query(doc, json!({"query": "parts_list", "view": view}))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["purchased"] != true)
        .filter_map(|r| r["component"].as_str())
        .filter_map(|c| c.parse::<ComponentUid>().ok())
        .map(|c| doc.assembly().name(c))
        .collect()
}

/// Each purchased row of every view of the Bill of Materials: its
/// designation and component's name → quantity, the same in every view.
fn ferrules(doc: &Document<MockKernel>) -> BTreeMap<(String, String), u64> {
    let listed = rows(doc, "list");
    for view in ["structured", "parts"] {
        assert_eq!(rows(doc, view), listed, "{view}");
    }
    listed
}

/// An assembly with a body of its own (a 40 x 30 x 10 block in its root)
/// and the schematic of `dir` linked into it `placements` times: its
/// component.
fn assembly(dir: &Path, placements: usize) -> (Document<MockKernel>, ComponentUid) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch.to_string(), "corner": [0, 0],
               "width": 40, "height": 30}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch.to_string(), "region": R}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    )
    .unwrap();
    let linked = insert(&mut doc, dir, "schematic.mitcad", "Schematic", true);
    for _ in 1..placements {
        place_again(&mut doc, linked);
    }
    (doc, linked)
}

/// A parts list (item, quantity, name) on the assembly's first drawing,
/// D1, of the assembly from the top: its id.
fn add_parts_list(doc: &mut Document<MockKernel>) -> u64 {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"})).unwrap();
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "direction": "top", "at": [150, 150], "scale": "1:1"}),
    )
    .unwrap();
    command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "parts_list", "at": [300, 280],
               "table": {"columns": ["item", "quantity", "name"]}}),
    )
    .unwrap()["annotation"]
        .as_u64()
        .unwrap()
}

/// The label of the parts list `list` on D1.
fn parts_list_label(doc: &Document<MockKernel>, list: u64) -> String {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    sheet["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == list)
        .unwrap()["label"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_drawing_only_design_holds_drawings_and_purchases_and_refuses_model_geometry() {
    let mut doc = schematic(2);
    let policy = query(&doc, json!({"query": "policy", "component": "C0"}));
    assert_eq!(policy["policy"]["preset"], "drawing", "{policy}");
    assert_eq!(policy["policy"]["drawing_only"], true);
    assert_eq!(doc.design_preset(), Some(DesignPreset::DrawingOnly));
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::DRAWING_ONLY);
    // Its drawing and its purchased item.
    assert_eq!(
        query(&doc, json!({"query": "drawings"}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let items = query(&doc, json!({"query": "purchased_items"}));
    assert_eq!(items["items"][0]["designation"], "Wire ferrule", "{items}");

    // No model geometry through the commands: a sketch, a construction
    // plane (which an assembly may hold), a feature, a component.
    for cmd in [
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 4}}}),
        json!({"cmd": "create_component", "name": "Panel"}),
    ] {
        let error = refused(&mut doc, cmd.clone());
        assert!(error.contains("holds drawings only"), "{cmd}: {error}");
    }
    // Nor through a direct call, whose policy checks are off.
    let error = doc.add_sketch(SketchPlane::Xy).unwrap_err().to_string();
    assert!(error.contains("holds drawings only"), "{error}");
    assert_eq!(doc.features().count(), 0);
    assert!(doc.assembly().components.is_empty());

    // Undo and redo of a purchase.
    command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Cable tie", "quantity": "4"}),
    )
    .unwrap();
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(doc.purchased_items().len(), 1);
    command(&mut doc, json!({"cmd": "redo"})).unwrap();
    assert_eq!(doc.purchased_items().len(), 2);

    // Saved and opened again: the same preset, its drawing and items.
    let text = doc.to_json();
    assert_eq!(
        mitcad_model::file::design_preset_of_text(&text).unwrap(),
        Some(DesignPreset::DrawingOnly)
    );
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        saved["root_policy"]["drawing_only"], true,
        "{}",
        saved["root_policy"]
    );
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.design_preset(), Some(DesignPreset::DrawingOnly));
    assert_eq!(opened.purchased_items().len(), 2);
    let error = refused(&mut opened, json!({"cmd": "sketch.create"}));
    assert!(error.contains("holds drawings only"), "{error}");
}

#[test]
fn a_policy_change_to_drawing_only_keeps_what_the_design_holds() {
    let mut doc = design(DesignPreset::Component);
    command(&mut doc, json!({"cmd": "sketch.create"})).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "drawing"}),
    )
    .unwrap();
    assert_eq!(doc.policy(ComponentUid::ROOT), Policy::DRAWING_ONLY);
    // The sketch stays, counted as a violation.
    assert_eq!(doc.features().count(), 1);
    let report = query(&doc, json!({"query": "policy", "component": "C0"}));
    let sketches = report["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["setting"] == "sketches")
        .unwrap()
        .clone();
    assert_eq!(sketches["allowed"], false, "{report}");
    assert_eq!(sketches["count"], 1, "{report}");
    // A Component root holding the sketch fits Component, not Drawing Only.
    let conflicts = |preset: &str| {
        report["presets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["preset"] == preset)
            .unwrap()["conflicts"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(conflicts("part"), 0);
    assert_eq!(conflicts("drawing"), 1);
    // Back to Component: allowed again, nothing lost.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "part"}),
    )
    .unwrap();
    command(&mut doc, json!({"cmd": "sketch.create"})).unwrap();
    assert_eq!(doc.features().count(), 2);
}

#[test]
fn a_linked_schematic_counts_its_ferrules_per_placement_and_is_no_part() {
    let dir = mitcad_model::testing::unique_temp_dir("5815-bom");
    std::fs::write(dir.join("schematic.mitcad"), schematic(2).to_json()).unwrap();

    // Linked once: an ordinary linked component of the Browser with no
    // bodies and the schematic's policy.
    let (mut doc, linked) = assembly(&dir, 1);
    let component = doc.assembly().component(linked).unwrap();
    assert!(component.link.is_some());
    assert!(doc.policy(linked).drawing_only);
    assert!(doc.component_bodies(linked).is_empty());
    assert_eq!(ferrules(&doc)[&row("Wire ferrule", "Schematic")], 2);

    // Undo and redo of the insert.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert!(ferrules(&doc).is_empty());
    command(&mut doc, json!({"cmd": "redo"})).unwrap();
    assert_eq!(ferrules(&doc)[&row("Wire ferrule", "Schematic")], 2);

    // Placed twice: four ferrules in every view, one row, and no row of
    // the schematic as a part.
    place_again(&mut doc, linked);
    let listed = ferrules(&doc);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[&row("Wire ferrule", "Schematic")], 4);
    for view in ["list", "structured", "parts"] {
        let parts = part_rows(&doc, view);
        assert!(!parts.iter().any(|p| p == "Schematic"), "{view}: {parts:?}");
    }
    assert_eq!(
        doc.bom_structure(linked, None),
        mitcad_model::BomStructure::Phantom
    );
    // The drawing's parts list: the ferrules of both placements, no
    // schematic row.
    let list = add_parts_list(&mut doc);
    let label = parts_list_label(&doc, list);
    assert!(label.contains("Wire ferrule x4"), "{label}");
    assert!(!label.contains("Schematic"), "{label}");
    // The rows the export writes (`parts_list` with properties).
    let exported = query(
        &doc,
        json!({"query": "parts_list", "properties": ["Part number"]}),
    );
    let written: Vec<&Value> = exported["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["designation"] == "Wire ferrule")
        .collect();
    assert_eq!(written.len(), 1, "{exported}");
    assert_eq!(written[0]["quantity"], 4);

    // The source's quantity changed and read with Update Link: six.
    std::fs::write(dir.join("schematic.mitcad"), schematic(3).to_json()).unwrap();
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base(&dir)}),
    )
    .unwrap();
    assert_eq!(ferrules(&doc)[&row("Wire ferrule", "Schematic")], 6);
    let label = parts_list_label(&doc, list);
    assert!(label.contains("Wire ferrule x6"), "{label}");
    // One placement removed: three, still one row.
    let second = doc.assembly().occurrences_of(linked).nth(1).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": second.to_string()}),
    )
    .unwrap();
    let listed = ferrules(&doc);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[&row("Wire ferrule", "Schematic")], 3);
    let label = parts_list_label(&doc, list);
    assert!(label.contains("Wire ferrule x3"), "{label}");
    assert_eq!(label.matches("Wire ferrule").count(), 1, "{label}");

    // The source gone: Update Link keeps what was read, and reads it again
    // once it is back.
    let away = dir.join("schematic.away");
    std::fs::rename(dir.join("schematic.mitcad"), &away).unwrap();
    let _ = command(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base(&dir)}),
    );
    assert_eq!(ferrules(&doc)[&row("Wire ferrule", "Schematic")], 3);
    std::fs::rename(&away, dir.join("schematic.mitcad")).unwrap();
    std::fs::write(dir.join("schematic.mitcad"), schematic(2).to_json()).unwrap();
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base(&dir)}),
    )
    .unwrap();
    assert_eq!(ferrules(&doc)[&row("Wire ferrule", "Schematic")], 2);

    // Saved and opened again: the same rows.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(ferrules(&opened)[&row("Wire ferrule", "Schematic")], 2);
    assert!(!part_rows(&opened, "list").iter().any(|p| p == "Schematic"));
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn an_empty_design_that_is_not_drawing_only_is_still_refused_as_a_link() {
    let dir = mitcad_model::testing::unique_temp_dir("5815-empty");
    std::fs::write(
        dir.join("empty.mitcad"),
        design(DesignPreset::Component).to_json(),
    )
    .unwrap();
    let mut doc = Document::new(MockKernel::default());
    let error = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "empty.mitcad", "base": base(&dir),
               "link": true}),
    )
    .unwrap_err();
    assert!(error.contains("no bodies"), "{error}");
    assert!(doc.assembly().components.is_empty());
    mitcad_model::testing::remove_temp(&dir);
}
