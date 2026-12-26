// SPDX-License-Identifier: MIT
//! Which lines drawn in a view refer back to themselves is found for all of
//! them in one pass per draw (mitcad#6825): a file's chain of lines, each
//! with both ends on the ends of the one before, is looked at in proportion
//! to its length, also when its first line refers to its last one's end and
//! every line of it is in one loop.

use std::collections::HashMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::drawn_lines_looked_at;

use super::view_sketch_follow_tests::{
    Line, WIDE, at, command, on, origin, plate, point, referenced_line, set_geometry, sheet,
};

/// The lines of the chain: walked again for each of them, they would be
/// looked at some 20000 times.
const LINES: u64 = 200;

/// The design with the line `first` made the first of a chain of [`LINES`]
/// in its file, each other line from the second end of the one before to its
/// first, and opened again; `back`: the first line's second end refers to
/// the last line's.
fn chain_opened(doc: &Document<MockKernel>, first: u64, back: bool) -> Document<MockKernel> {
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let items = file["drawings"][0]["sheets"][0]["views"][0]["sketch"]
        .as_array_mut()
        .unwrap();
    assert_eq!(items.len(), 1, "{items:?}");
    let model = items[0].clone();
    let end = |line: u64, point: &str| {
        json!({"body": model["to_ref"]["body"], "edge": model["to_ref"]["edge"], "point": point,
               "drawn": {"kind": "view_line", "line": line}})
    };
    for i in 1..LINES {
        let before = &items[items.len() - 1];
        let mut line = model.clone();
        line["id"] = json!(first + i);
        line["from"] = before["to"].clone();
        line["to"] = before["from"].clone();
        line["from_ref"] = end(first + i - 1, "end");
        line["to_ref"] = end(first + i - 1, "start");
        items.push(line);
    }
    if back {
        items[0]["to_ref"] = end(first + LINES - 1, "end");
    }
    let mut opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    opened.kernel().measures_selections.set(true);
    command(&mut opened, json!({"cmd": "recompute"}));
    opened.kernel().lists_geometry.set(true);
    // The plate made 60 long since the lines were drawn.
    command(
        &mut opened,
        json!({"cmd": "set_parameter", "name": "length", "value": 60}),
    );
    set_geometry(&opened, 60.0, [20.0, 15.0]);
    opened
}

/// The lines a drawn sheet draws, by their annotation's number.
fn lines_of(sheet: &Value) -> HashMap<u64, Line> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|g| {
            let id = g["id"].as_str()?.strip_prefix('A')?.parse().ok()?;
            let line = &g["items"][0]["line"];
            line.is_array()
                .then(|| (id, (point(&line[0]), point(&line[1]))))
        })
        .collect()
}

/// The entries of a drawn sheet's annotations, by their number.
fn entries_of(sheet: &Value) -> HashMap<u64, &Value> {
    sheet["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| Some((a["id"].as_u64()?, a)))
        .collect()
}

/// Draws the sheet: every line of the chain between the sheet's points `a`
/// and `b`, broken when `broken`, and the lines looked at for loops at most
/// twice the chain's.
fn assert_drawn(doc: &Document<MockKernel>, first: u64, [a, b]: [[f64; 2]; 2], broken: bool) {
    let before = drawn_lines_looked_at();
    let drawn = sheet(doc);
    let looked_at = drawn_lines_looked_at() - before;
    let (lines, entries) = (lines_of(&drawn), entries_of(&drawn));
    for i in 0..LINES {
        let (from, to) = lines[&(first + i)];
        let (p, q) = if i % 2 == 0 { (a, b) } else { (b, a) };
        assert!(at(from, p) && at(to, q), "line {i}: {from:?} {to:?}");
        let entry = entries[&(first + i)];
        assert_eq!(entry["broken"], broken, "{entry}");
        if broken {
            // The first line's second end is on the loop, the others' both.
            let end = if i == 0 { "second end" } else { "first end" };
            let error = entry["error"].as_str().unwrap();
            let words = "refers back to itself, directly or through other lines; it is drawn \
                         where it was placed";
            assert!(error.contains(end) && error.contains(words), "{error}");
        }
    }
    assert!(
        (LINES..=2 * LINES).contains(&looked_at),
        "{looked_at} lines looked at in a chain of {LINES}"
    );
}

#[test]
fn a_long_chain_is_looked_at_once_for_loops_also_when_it_is_one() {
    let mut doc = plate(false);
    let o = origin(&doc);
    // From the plate's corner to its edge's middle, on the model.
    let (first, _, _) = referenced_line(&mut doc);
    let corner = on(o, [0.0, WIDE]);

    // Every line follows the edge's middle to where it is now.
    let opened = chain_opened(&doc, first, false);
    assert_drawn(&opened, first, [corner, on(o, [30.0, 0.0])], false);

    // The first line on the last one's end: each drawn where it was placed.
    let opened = chain_opened(&doc, first, true);
    assert_drawn(&opened, first, [corner, on(o, [20.0, 0.0])], true);
}
