// SPDX-License-Identifier: MIT
//! A chain of lines drawn in a view, each with both ends on the ends of the
//! one before (mitcad#6724): every line follows the model, and a draw of the
//! sheet works each line out once for where it is drawn and once as what the
//! next one refers to, not twice as often with every line of the chain.

use serde_json::{Value, json};

use mitcad_model_api::drawn_lines_found;

use super::view_sketch_follow_tests::{
    Line, WIDE, added, at, command, edge_names, on, origin, plate, point, referenced_line,
    set_geometry, sheet,
};

/// The lines of the chain.
const LINES: usize = 40;

/// The line the group `A<id>` of a drawn sheet draws.
fn line_of(sheet: &Value, id: u64) -> Line {
    let name = format!("A{id}");
    let group = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == name.as_str())
        .unwrap_or_else(|| panic!("no group {name}"));
    let line = &group["items"][0]["line"];
    (point(&line[0]), point(&line[1]))
}

/// The entry of the annotation `id` of a drawn sheet.
fn entry_of(sheet: &Value, id: u64) -> &Value {
    sheet["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// That a drawn sheet has the chain between `a` and `b`, the first line from
/// `a` to `b` and each other one from the second end of the one before to
/// its first.
fn assert_chain(sheet: &Value, chain: &[u64], a: [f64; 2], b: [f64; 2]) {
    for (i, id) in chain.iter().enumerate() {
        let (from, to) = line_of(sheet, *id);
        let (p, q) = if i % 2 == 0 { (a, b) } else { (b, a) };
        assert!(at(from, p) && at(to, q), "line {i}: {from:?} {to:?}");
    }
}

#[test]
fn a_chain_of_forty_lines_follows_the_model_each_line_found_once() {
    let mut doc = plate(false);
    let o = origin(&doc);
    // From the plate's corner to its edge's middle, on the model.
    let (first, corner, middle) = referenced_line(&mut doc);
    let mut chain = vec![first];
    while chain.len() < LINES {
        let before = chain[chain.len() - 1];
        let end = |point: &str| {
            json!({"body": middle["pick"]["body"], "edge": middle["pick"]["edge"],
                   "point": point, "drawn": {"kind": "view_line", "line": before}})
        };
        let (from, to) = if chain.len() % 2 == 1 {
            (&middle["at"], &corner["at"])
        } else {
            (&corner["at"], &middle["at"])
        };
        let line = added(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
                   "points": [from, to], "refs": [end("end"), end("start")]}),
        );
        chain.push(line);
    }

    // The plate made 60 long: every line from the corner to the edge's new
    // middle, or back.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "length", "value": 60}),
    );
    set_geometry(&doc, 60.0, [20.0, 15.0]);
    let before = drawn_lines_found();
    let drawn = sheet(&doc);
    let found = drawn_lines_found() - before;
    assert_chain(&drawn, &chain, on(o, [0.0, WIDE]), on(o, [30.0, 0.0]));
    for id in &chain {
        let entry = entry_of(&drawn, *id);
        assert_eq!(entry["broken"], false, "{entry}");
    }
    // Each once for where it is drawn and once as what the next refers to.
    let lines = LINES as u64;
    assert!(
        (lines..=2 * lines).contains(&found),
        "{found} times for {lines} lines"
    );

    // The edge along y 0 gone: the first line, on it, is drawn where it was
    // placed, broken in words; the others follow it there.
    let side = edge_names(&doc)
        .iter()
        .find_map(|n| {
            n.trim_start_matches("E{")
                .trim_end_matches('}')
                .split('|')
                .find(|f| f.contains("side(c1["))
                .map(str::to_owned)
        })
        .expect("the side along y 0");
    doc.kernel().lose.borrow_mut().push(side.parse().unwrap());
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "length", "value": 61}),
    );
    set_geometry(&doc, 61.0, [20.0, 15.0]);
    let before = drawn_lines_found();
    let drawn = sheet(&doc);
    let found = drawn_lines_found() - before;
    assert_chain(&drawn, &chain, on(o, [0.0, WIDE]), on(o, [20.0, 0.0]));
    let entry = entry_of(&drawn, first);
    assert_eq!(entry["broken"], true, "{entry}");
    let error = entry["error"].as_str().unwrap();
    assert!(
        error.contains("second end") && error.contains("no longer in the view"),
        "{error}"
    );
    for id in &chain[1..] {
        let entry = entry_of(&drawn, *id);
        assert_eq!(entry["broken"], false, "{entry}");
    }
    assert!(found <= 2 * lines, "{found} times for {lines} lines");
}
