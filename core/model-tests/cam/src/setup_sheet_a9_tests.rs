// SPDX-License-Identifier: MIT
//! The setup sheet (idea A9): the plate of `holes_h1a_tests` drilled with
//! a note on the operation: the sheet names the machine, the stock, the
//! tool with its stick-out, the operation with its note (as text, not
//! HTML), and the cycle time.

use super::*;

#[test]
fn the_setup_sheet_names_the_tools_operations_and_notes() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Holes", "kind": {"type": "drill"}, "tool": 2,
            "notes": "Check the <vise> & clamps",
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
            "depths": {"bottom": -11}}}),
    );
    let sheet = query(
        &doc,
        json!({"query": "cam_setup_sheet", "setup": 1, "design": "Plate"}),
    );
    let html = sheet["html"].as_str().unwrap();
    assert_eq!(sheet["title"], json!("Plate - Setup 1"));
    assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
    for words in [
        "<h1>Plate - Setup 1</h1>",
        "<th>Work offset</th><td>G54</td>",
        "<th>Stock</th><td>X ",
        "<td>T2</td>",
        "<td>Holes</td>",
        "Check the &lt;vise&gt; &amp; clamps",
        "<th>Cycle time</th>",
    ] {
        assert!(html.contains(words), "{words}: {html}");
    }
    assert!(!html.contains("<vise>"), "{html}");
}
