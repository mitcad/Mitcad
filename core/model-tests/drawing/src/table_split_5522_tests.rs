// SPDX-License-Identifier: MIT
//! A long drawing table split into blocks side by side (mitcad#5522, cloud
//! report #2119): a bill of materials of an assembly's view on the mock
//! kernel split after a number of rows, each block beside the one before
//! it to the left or the right, a gap apart, with its header or without;
//! with the header row at the bottom; a column's width in every block; the
//! header row switched keeping the first block's corner; undone and redone,
//! saved and read again; the reporter's 84 rows at the sheet's top right
//! split after 50 staying on the sheet; and a table without the new keys
//! drawn and saved as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The texts of a table's group on the sheet, with where they are.
fn table_texts(doc: &Document<MockKernel>, id: u64) -> Vec<(String, [f64; 2])> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == format!("A{id}"))
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| {
            let text = i["text"].as_str()?.to_owned();
            Some((
                text,
                [i["at"][0].as_f64().unwrap(), i["at"][1].as_f64().unwrap()],
            ))
        })
        .collect()
}

/// A block of a table as its entry gives it: its columns' borders, its
/// bottom and its top, sheet mm.
#[derive(Debug, Clone, PartialEq)]
struct Block {
    x: Vec<f64>,
    bottom: f64,
    top: f64,
}

impl Block {
    fn of(grid: &Value) -> Self {
        Self {
            x: grid["x"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect(),
            bottom: grid["bottom"].as_f64().unwrap(),
            top: grid["top"].as_f64().unwrap(),
        }
    }

    fn left(&self) -> f64 {
        self.x[0]
    }

    fn right(&self) -> f64 {
        self.x[self.x.len() - 1]
    }

    fn high(&self) -> f64 {
        self.top - self.bottom
    }
}

/// A table's blocks, the first block's first: its entry's `grid.blocks`,
/// or its one `grid` when it is drawn in one block.
fn blocks(doc: &Document<MockKernel>, id: u64) -> Vec<Block> {
    let grid = annotation(doc, id)["grid"].clone();
    match grid.get("blocks").and_then(Value::as_array) {
        Some(blocks) => {
            // The entry's grid is the first block's.
            assert_eq!(Block::of(&blocks[0]), Block::of(&grid));
            blocks.iter().map(Block::of).collect()
        }
        None => vec![Block::of(&grid)],
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn edit(id: u64, table: Value) -> Value {
    json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id, "table": table})
}

/// A component of one block, placed in the design.
fn add_component(doc: &mut Document<MockKernel>, name: &str, corner: [f64; 2]) {
    command(doc, json!({"cmd": "create_component", "name": name}));
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": 10,
               "height": 10}),
    );
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

/// `count` components P01, P02, … on a 420 x 297 mm drawing's top view
/// with a bill of materials of item, quantity and name, its upper left
/// corner at `at`: one row per component.
fn bom(count: usize, at: [f64; 2]) -> (Document<MockKernel>, u64) {
    let mut doc = Document::new(MockKernel::default());
    for i in 1..=count {
        let (column, row) = ((i - 1) % 10, (i - 1) / 10);
        add_component(
            &mut doc,
            &format!("P{i:02}"),
            [column as f64 * 15.0, row as f64 * 15.0],
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": {"width": 420, "height": 297}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [100, 150], "scale": "1:5"}),
    );
    let list = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": at, "table": {"columns": ["item", "quantity", "name"]}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    (doc, list)
}

#[test]
fn thirty_rows_split_after_ten_are_three_blocks_beside_each_other() {
    let (mut doc, list) = bom(30, [300.0, 280.0]);
    let saved_before = doc.to_json();
    for key in ["split_rows", "repeat_header", "split_side", "split_gap"] {
        assert!(!saved_before.contains(key), "{key}: {saved_before}");
    }
    // Not split: one grid, no blocks in the entry, a header and 30 rows.
    let entry = annotation(&doc, list);
    assert!(entry["grid"].get("blocks").is_none(), "{entry}");
    let label = entry["label"].clone();
    let whole = blocks(&doc, list).remove(0);
    let width = whole.right() - whole.left();
    let row = whole.high() / 31.0;
    let texts_before = table_texts(&doc, list);
    assert_eq!(texts_before.iter().filter(|t| t.0 == "ITEM").count(), 1);

    // Split After Rows 10, one step: three blocks of 10 with their
    // headers, each to the left of the one before it, sharing its border.
    command(&mut doc, edit(list, json!({"split_rows": 10})));
    let entry = annotation(&doc, list);
    assert_eq!(entry["table"]["split_rows"], 10, "{entry}");
    assert_eq!(entry["label"], label, "the same rows and numbers");
    let three = blocks(&doc, list);
    assert_eq!(three.len(), 3, "{three:?}");
    assert_eq!(three[0].x, whole.x, "the first block at the table's place");
    for (k, block) in three.iter().enumerate() {
        assert!(
            close(block.left(), whole.left() - k as f64 * width),
            "{three:?}"
        );
        assert!(close(block.right() - block.left(), width));
        // The same columns in every block.
        for (a, b) in block.x.windows(2).zip(whole.x.windows(2)) {
            assert!(close(a[1] - a[0], b[1] - b[0]), "{block:?}");
        }
        assert!(
            close(block.top, whole.top),
            "hanging from the first one's top"
        );
        assert!(close(block.high(), 11.0 * row), "{block:?}");
    }
    let texts = table_texts(&doc, list);
    assert_eq!(texts.iter().filter(|t| t.0 == "ITEM").count(), 3);
    assert_eq!(
        texts.iter().filter(|t| t.0 == "BILL OF MATERIALS").count(),
        1
    );
    // P11, item 11, opens the second block at the height of P01.
    let at = |texts: &[(String, [f64; 2])], text: &str| {
        texts
            .iter()
            .find(|t| t.0 == text)
            .unwrap_or_else(|| panic!("no {text}: {texts:?}"))
            .1
    };
    assert!(close(at(&texts, "P11")[1], at(&texts, "P01")[1]));
    assert!(at(&texts, "P11")[0] < three[0].left() && at(&texts, "P11")[0] > three[1].left());
    assert!(at(&texts, "P21")[0] > three[2].left() && at(&texts, "P21")[0] < three[2].right());

    // A gap of 3 mm, one step; undone and redone.
    command(&mut doc, edit(list, json!({"split_gap": 3})));
    let gapped = blocks(&doc, list);
    assert!(
        close(gapped[1].right(), gapped[0].left() - 3.0),
        "{gapped:?}"
    );
    assert!(
        close(gapped[2].right(), gapped[1].left() - 3.0),
        "{gapped:?}"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(blocks(&doc, list), three);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(blocks(&doc, list), vec![whole.clone()]);
    assert_eq!(table_texts(&doc, list), texts_before);
    command(&mut doc, json!({"cmd": "redo"}));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(blocks(&doc, list), gapped);

    // Right: each next block to the right of the one before it.
    command(&mut doc, edit(list, json!({"split_side": "right"})));
    let right = blocks(&doc, list);
    assert_eq!(right[0], gapped[0]);
    assert!(close(right[1].left(), right[0].right() + 3.0), "{right:?}");
    assert!(close(right[2].left(), right[1].right() + 3.0), "{right:?}");

    // Repeat Header off: the header in the first block only, the others'
    // first rows at the first block's top.
    command(&mut doc, edit(list, json!({"repeat_header": false})));
    let bare = blocks(&doc, list);
    assert!(close(bare[0].high(), 11.0 * row));
    for block in &bare[1..] {
        assert!(close(block.top, bare[0].top) && close(block.high(), 10.0 * row));
    }
    let texts = table_texts(&doc, list);
    assert_eq!(texts.iter().filter(|t| t.0 == "ITEM").count(), 1);
    assert!(close(at(&texts, "P11")[1], at(&texts, "ITEM")[1]));
    command(&mut doc, edit(list, json!({"repeat_header": true})));

    // A column's width typed: that column in every block.
    command(
        &mut doc,
        edit(list, json!({"column_formats": {"name": {"width": 40}}})),
    );
    for block in blocks(&doc, list) {
        assert!(close(block.x[3] - block.x[2], 40.0), "{block:?}");
    }
    command(&mut doc, json!({"cmd": "undo"}));

    // Header Row Bottom: the first block's lower left corner stays, every
    // block stands on its bottom line, the header the lowest row in each.
    let before = blocks(&doc, list);
    command(&mut doc, edit(list, json!({"header_row": "bottom"})));
    let low = blocks(&doc, list);
    assert!(close(low[0].left(), before[0].left()) && close(low[0].bottom, before[0].bottom));
    for block in &low {
        assert!(close(block.bottom, low[0].bottom), "{low:?}");
    }
    let texts = table_texts(&doc, list);
    let headers: Vec<[f64; 2]> = texts
        .iter()
        .filter(|t| t.0 == "ITEM")
        .map(|t| t.1)
        .collect();
    assert_eq!(headers.len(), 3);
    assert!(headers.iter().all(|h| close(h[1], headers[0][1])));
    assert!(at(&texts, "P01")[1] > headers[0][1]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(blocks(&doc, list), before);

    // Saved and read again as it is.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0]["table"];
    assert_eq!(kept["split_rows"], 10, "{kept}");
    assert_eq!(kept["split_side"], "right", "{kept}");
    assert_eq!(kept["split_gap"], 3.0, "{kept}");
    assert!(kept.get("repeat_header").is_none(), "on: left out, {kept}");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // Refused in words.
    let wrong = refused(&mut doc, edit(list, json!({"split_rows": 0})));
    assert!(wrong.contains("one row at least"), "{wrong}");
    let wrong = refused(&mut doc, edit(list, json!({"split_gap": -1})));
    assert!(wrong.contains("gap"), "{wrong}");
    let wrong = refused(&mut doc, edit(list, json!({"split_side": "up"})));
    assert!(
        wrong.contains("split_side") || wrong.contains("variant"),
        "{wrong}"
    );

    // Not split again: drawn as before it was split; the other settings
    // kept for the next split.
    command(&mut doc, edit(list, json!({"split_rows": null})));
    assert_eq!(blocks(&doc, list), vec![whole]);
    assert_eq!(table_texts(&doc, list), texts_before);
    assert!(annotation(&doc, list)["grid"].get("blocks").is_none());
    let saved = doc.to_json();
    assert!(!saved.contains("split_rows"), "{saved}");
}

#[test]
fn the_reporter_s_84_rows_split_after_50_stay_on_the_sheet() {
    // The 84 rows placed at the sheet's top right, inside its 10 mm
    // border: one block runs past the sheet's bottom edge.
    let (mut doc, list) = bom(84, [300.0, 287.0]);
    let whole = blocks(&doc, list).remove(0);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "move": [410.0 - whole.right(), 0.0]}),
    );
    let whole = blocks(&doc, list).remove(0);
    assert!(close(whole.right(), 410.0), "{whole:?}");
    assert!(whole.bottom < 0.0, "off the sheet: {whole:?}");
    let row = whole.high() / 85.0;

    // Split after 50 with the defaults (Left, no gap, Repeat Header): two
    // blocks, the second to the left of the first, both on the sheet.
    command(&mut doc, edit(list, json!({"split_rows": 50})));
    let two = blocks(&doc, list);
    assert_eq!(two.len(), 2, "{two:?}");
    assert_eq!(two[0].x, whole.x);
    assert!(
        close(two[1].right(), two[0].left()),
        "sharing a border: {two:?}"
    );
    assert!(close(two[0].high(), 51.0 * row) && close(two[1].high(), 35.0 * row));
    for block in &two {
        assert!(block.left() >= 0.0 && block.right() <= 420.0, "{block:?}");
        assert!(block.bottom >= 0.0 && block.top <= 297.0, "{block:?}");
    }
    let texts = table_texts(&doc, list);
    for (text, at) in &texts {
        assert!(
            (0.0..=420.0).contains(&at[0]) && (0.0..=297.0).contains(&at[1]),
            "{text} at {at:?}"
        );
    }
    // Every component once, P51 the second block's first row.
    for i in 1..=84 {
        let name = format!("P{i:02}");
        assert_eq!(texts.iter().filter(|t| t.0 == name).count(), 1, "{name}");
    }
    let p51 = texts.iter().find(|t| t.0 == "P51").unwrap().1;
    let p01 = texts.iter().find(|t| t.0 == "P01").unwrap().1;
    assert!(close(p51[1], p01[1]) && p51[0] < two[0].left());
}
