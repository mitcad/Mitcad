// SPDX-License-Identifier: MIT
//! Export Drawing Pack (mitcad#3493) on the mock kernel: what a design
//! offers a pack (the design, a component with a part number, each body;
//! their stems: a part number, else the name, a lone body or drawing its
//! owner's), and its items written by their single exports' commands: STEP,
//! 3MF with the bodies' colours, a drawing as PDF, a face's outline as DXF;
//! a Flat Pattern of a body that is not sheet metal fails partway through
//! and the items after it are still written; a file already in the folder
//! is left as it is unless the item replaces it; nothing is added to the
//! design. The real kernel's run over a project is `cli.drawing_pack`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::LengthUnit;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A plate (F1.b0) in the root, whose part number is P-100, with one
/// drawing; the component Bracket (part number BR-7) with a block, whose
/// body's uid comes back.
fn design() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [20, 10],
               "length": 100, "width": 60, "height": 3, "operation": "new_body"}}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    let bracket = made["component"].as_str().unwrap().to_owned();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 100],
               "length": 30, "width": 20, "height": 10, "operation": "new_body"}}),
    );
    let block = format!("{}.b0", added["uid"].as_str().unwrap());
    for (owner, number) in [("C0", "P-100"), (bracket.as_str(), "BR-7")] {
        command(
            &mut doc,
            json!({"cmd": "set_property", "owner": owner, "set": "Identity", "key": "Part number",
                   "value": number}),
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    (doc, block)
}

/// An error's words a person reads: before the line with its places and
/// the agents' detail.
fn shown(error: &Value) -> String {
    let text = error.as_str().unwrap_or_default();
    text.split("\n[placed: ")
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn row<'a>(items: &'a Value, key: &str, value: &str) -> &'a Value {
    items["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row[key] == value)
        .unwrap_or_else(|| panic!("no row with {key} {value}: {items}"))
}

#[test]
fn a_design_offers_its_items_named_by_part_numbers() {
    let (doc, block) = design();
    let items: Value =
        serde_json::from_str(&mitcad_model_api::pack_items(&doc, r#"{"name": "Plate"}"#).unwrap())
            .unwrap();
    assert_eq!(items["stem"], "P-100", "{items}");
    assert_eq!(items["units"], "mm");
    let whole = row(&items, "row", "design");
    assert_eq!(whole["step"], json!({"kind": "step", "stem": "P-100"}));
    assert_eq!(whole["3mf"]["kind"], "3mf");
    assert_eq!(
        whole["drawings"],
        json!([{"kind": "drawing", "drawing": "D1", "name": "Drawing1", "stem": "P-100"}])
    );
    // No sheet metal: no Flat Pattern, and why.
    assert_eq!(whole["flat_patterns"], json!([]));
    assert_eq!(
        whole["notes"]["flat_patterns"],
        "the design has no sheet-metal body"
    );
    // The component: its part number, the bodies it places; no drawing.
    let bracket = row(&items, "row", "component");
    assert_eq!(bracket["name"], "Bracket");
    assert_eq!(bracket["stem"], "BR-7");
    assert_eq!(bracket["step"]["bodies"], json!([block]));
    assert_eq!(
        bracket["notes"]["drawings"],
        "the component has no drawings"
    );
    // A lone body takes its owner's stem.
    let plate = row(&items, "body", "F1.b0");
    assert_eq!(plate["stem"], "P-100");
    assert_eq!(plate["component"], "C0");
    assert_eq!(plate["face_stem"], "P-100 face");
    assert_eq!(plate["step"]["bodies"], json!(["F1.b0"]));
    let block = row(&items, "body", &block);
    assert_eq!(block["stem"], "BR-7");
    assert_eq!(
        block["notes"]["flat_patterns"],
        "the body is not sheet metal"
    );
}

#[test]
fn a_pack_writes_its_items_and_goes_on_past_a_failure() {
    let (mut doc, block) = design();
    let depth = doc.undo_depth();
    let dir = mitcad_model::testing::unique_temp_dir("drawing-pack-3493");
    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    // A file already in the folder.
    std::fs::write(file("kept.pdf"), b"kept").unwrap();
    let mut colors = serde_json::Map::new();
    colors.insert("F1.b0".to_owned(), json!([1, 0, 0]));
    colors.insert(block.clone(), json!([0, 0, 1]));
    let request = json!({
        "title": "Plate",
        "colors": colors,
        "items": [
            {"kind": "step", "path": file("P-100.step"), "stem": "P-100"},
            {"kind": "3mf", "path": file("BR-7.3mf"), "bodies": [block]},
            {"kind": "drawing", "path": file("P-100.pdf"), "drawing": "D1"},
            {"kind": "flat_dxf", "path": file("BR-7.dxf"), "body": block},
            {"kind": "face_dxf", "path": file("P-100 face.dxf"), "body": "F1.b0", "face": "F1:top"},
            {"kind": "drawing", "path": file("kept.pdf"), "drawing": "D1"},
        ],
    });
    let answer: Value = serde_json::from_str(
        &mitcad_model_api::export_pack_items(&mut doc, &request.to_string()).unwrap(),
    )
    .unwrap();
    let items = answer["items"].as_array().unwrap();
    let written: Vec<bool> = items
        .iter()
        .map(|i| i["written"].as_bool().unwrap())
        .collect();
    assert_eq!(written, [true, true, true, false, true, false], "{answer}");
    assert_eq!(
        (answer["written"].as_u64(), answer["failed"].as_u64()),
        (Some(4), Some(2))
    );

    // STEP by the export command, in millimetres.
    assert!(
        doc.kernel()
            .written
            .borrow()
            .iter()
            .any(|(path, _, _)| *path == file("P-100.step")),
        "{answer}"
    );
    assert_eq!(
        doc.kernel().write_units.borrow().last(),
        Some(&LengthUnit::Millimeter)
    );
    // The 3MF file of the component's body, with its colour only.
    assert_eq!(items[1]["result"]["bodies"], json!([block]));
    let model = mitcad_3mf::read(&std::fs::read(file("BR-7.3mf")).unwrap()).unwrap();
    let looks: Vec<_> = model.parts.iter().map(|part| part.color).collect();
    assert_eq!(looks, [Some([0.0, 0.0, 1.0])]);
    // The drawing as PDF, the face's outline as DXF.
    let pdf = std::fs::read(file("P-100.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert_eq!(items[4]["result"]["outer"], 1);
    assert!(mitcad_dxf::read_file(file("P-100 face.dxf")).is_ok());
    // The failure in words, the file not written.
    // (the words a person reads, before the places and the detail for agents)
    let refused = shown(&items[3]["error"]);
    assert!(
        refused.contains("not a sheet-metal body") && !refused.contains(&block),
        "{refused}"
    );
    assert!(!std::path::Path::new(&file("BR-7.dxf")).exists());
    // The file in the folder is left as it was.
    assert_eq!(
        shown(&items[5]["error"]),
        "kept.pdf is already in the folder; it was left as it is"
    );
    assert_eq!(std::fs::read(file("kept.pdf")).unwrap(), b"kept");

    // Retried with replace: written over.
    let retry = json!({"items": [{"kind": "drawing", "path": file("kept.pdf"), "drawing": "D1",
                                  "replace": true}]});
    let answer: Value = serde_json::from_str(
        &mitcad_model_api::export_pack_items(&mut doc, &retry.to_string()).unwrap(),
    )
    .unwrap();
    assert_eq!(answer["written"], 1, "{answer}");
    assert!(
        std::fs::read(file("kept.pdf"))
            .unwrap()
            .starts_with(b"%PDF")
    );

    // Nothing was added to the design.
    assert_eq!(doc.undo_depth(), depth);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn an_item_without_what_its_kind_needs_is_that_item_s_error() {
    let (mut doc, _) = design();
    let request = json!({"items": [{"kind": "drawing", "path": "a.pdf"},
                                   {"kind": "plans", "path": "b.txt"}]});
    let answer: Value = serde_json::from_str(
        &mitcad_model_api::export_pack_items(&mut doc, &request.to_string()).unwrap(),
    )
    .unwrap();
    assert_eq!(
        shown(&answer["items"][0]["error"]),
        "a drawing item of the pack has no drawing"
    );
    assert_eq!(
        shown(&answer["items"][1]["error"]),
        "unknown kind of pack item “plans”"
    );
    assert_eq!(answer["failed"], 2);
    // A request that is not one is refused.
    assert!(mitcad_model_api::export_pack_items(&mut doc, "{}").is_err());
}
