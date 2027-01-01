// SPDX-License-Identifier: MIT
//! Split output by tool (mitcad#8006): the reported setup (a facing, two
//! Helical Bores and a contour with three tools) as three programs, on grbl
//! and on the TwoTrees TTC6050's post; when the files may run in another
//! order than the operations, and when no order works; one tool and a
//! suppressed operation.

use super::*;
use crate::cam_tests::{R, machined, operations};
use crate::post_selection_2806_tests::cutting_moves;

fn split(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_post_split", "setup": 1}))["files"]
        .as_array()
        .unwrap()
        .clone()
}

/// A file of the split as Post Process asks for it.
fn posted(doc: &Document<MockKernel>, file: &Value, dialect: &str) -> Value {
    query(
        doc,
        json!({"query": "cam_post", "setup": 1, "dialect": dialect,
               "operations": file["operations"], "after": file["after"]}),
    )
}

fn text(post: &Value) -> &str {
    post["text"].as_str().unwrap()
}

fn tools(files: &[Value]) -> Vec<u64> {
    files.iter().map(|f| f["tool"].as_u64().unwrap()).collect()
}

/// The plate of holes with the reporter's operations.
fn reported() -> Document<MockKernel> {
    let mut doc = plate_of_holes();
    for (number, diameter) in [(10, 10), (15, 6)] {
        command(
            &mut doc,
            json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
                "number": number, "shape": {"kind": "flat"}, "diameter": diameter,
                "flute_length": 18, "length": 30,
                "cutting": {"spindle_rpm": 12000, "feed": 1000, "plunge_feed": 300}}}),
        );
    }
    let mut first = bore(&["F2:side0"], json!({}));
    let mut second = bore(&["F4:side0"], json!({}));
    for (operation, name) in [
        (&mut first, "Helical Bore 1"),
        (&mut second, "Helical Bore 2"),
    ] {
        operation["name"] = json!(name);
        operation["tool"] = json!(15);
    }
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F8", "corner": [0, 0], "width": 80, "height": 60},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {
                "stock": {"kind": "around_bodies", "top": 1, "bottom": 1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Faceamento", "kind": {"type": "facing"}, "tool": 10,
                "depths": {"bottom": -1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": first},
            {"cmd": "cam_operation_add", "setup": 1, "operation": second},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Contorno externo", "kind": {"type": "contour", "side": "outside"}, "tool": 1,
                "inputs": [{"kind": "region", "sketch": "F8", "region": R}],
                "depths": {"bottom": -11}}},
        ]),
    );
    doc
}

#[test]
fn the_reported_setup_is_a_whole_program_for_each_tool() {
    let doc = reported();
    let files = split(&doc);
    assert_eq!(tools(&files), [10, 15, 1]);
    assert_eq!(
        files[1]["names"],
        json!(["Helical Bore 1", "Helical Bore 2"])
    );
    let whole = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let whole = text(&whole);
    assert_eq!(whole.matches("\nM0").count(), 2, "{whole}");
    let comments: Vec<String> = operations(&doc)
        .iter()
        .map(|o| format!("({})", o["name"].as_str().unwrap()))
        .collect();
    let mut found = Vec::new();
    for file in &files {
        let post = posted(&doc, file, "grbl");
        // Never the setup's last whole program.
        assert!(post.get("record").is_none(), "{post}");
        let g = text(&post);
        assert!(g.contains("\nG54\n"), "{g}");
        assert!(
            !g.lines().any(|l| l.starts_with("M0") || l.contains("M6")),
            "{g}"
        );
        let starts = g
            .lines()
            .filter(|l| l.starts_with('S') && l.ends_with(" M3"));
        assert_eq!(starts.count(), 1, "{g}");
        assert!(g.ends_with("\nM30\n") && !g.contains("G0 X0 Y0\n"), "{g}");
        let mut at = 0;
        for name in file["names"].as_array().unwrap() {
            let comment = format!("({})", name.as_str().unwrap());
            let here = g.find(&format!("{comment}\n")).unwrap();
            assert!(here > at, "{comment} in {g}");
            at = here;
            let moves = cutting_moves(g, &comment, &comments);
            assert!(!moves.is_empty(), "{comment} in {g}");
            assert_eq!(
                moves,
                cutting_moves(whole, &comment, &comments),
                "{comment}"
            );
            found.push(comment);
        }
        // The machine that cannot go on after M0: its post's own ending, once.
        let post = posted(&doc, file, "twotrees_ttc6050");
        let g = text(&post);
        assert!(g.ends_with("\nG0 X0 Y0\nM30\n"), "{g}");
        assert_eq!(g.matches("G0 X0 Y0\n").count(), 1, "{g}");
    }
    assert_eq!(found, comments);
}

/// `machined()` (Facing, Pocket and Contour with tool 1, Drill 1 with tool 2
/// at (20, 15)), then Small (tool 3) at `small` and Big (tool 2) at `big`.
fn drilled(small: [f64; 2], big: [f64; 2]) -> Document<MockKernel> {
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 3, "shape": {"kind": "drill", "point_angle": 118}, "diameter": 3,
            "flute_length": 12, "length": 25,
            "cutting": {"spindle_rpm": 10000, "feed": 300, "plunge_feed": 150}}}),
    );
    for (name, tool, at) in [("Small", 3, small), ("Big", 2, big)] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": name, "kind": {"type": "drill"}, "tool": tool,
                "inputs": [{"kind": "point", "at": {"point": [at[0], at[1], 10]}}],
                "depths": {"bottom": -5}}}),
        );
    }
    doc
}

#[test]
fn a_tool_used_again_shares_its_file_only_when_an_order_works() {
    // Big apart from Small: with Drill 1, before Small. Only what the files
    // before it cut is taken as cut, in its name and by the check.
    let doc = drilled([5.0, 5.0], [35.0, 25.0]);
    let files = split(&doc);
    assert_eq!(tools(&files), [1, 2, 3]);
    assert_eq!(files[1]["names"], json!(["Drill 1", "Big"]));
    assert_eq!(files[1]["after"], files[0]["operations"]);
    let post = posted(&doc, &files[1], "grbl");
    assert!(
        text(&post).contains("(Setup 1: Drill 1, Big only [after 3 earlier operations])"),
        "{post}"
    );
    let played = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "operations": files[1]["operations"],
               "after": files[1]["after"]}),
    );
    assert_eq!(played["selection"]["earlier"], files[0]["operations"]);
    // Big where Small cuts, Small apart from Drill 1: Small's file first.
    let doc = drilled([5.0, 5.0], [5.0, 5.0]);
    assert_eq!(tools(&split(&doc)), [1, 3, 2]);
    // All three in one place: Drill 1, Small, Big and no other order.
    let doc = drilled([20.0, 15.0], [20.0, 15.0]);
    let refused = doc
        .query(&json!({"query": "cam_post_split", "setup": 1}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains(
            "Small (T3) has to run after Drill 1 (T2), as both cut in the same place; Big (T2) has \
             to run after Small (T3), as both cut in the same place."
        ),
        "{refused}"
    );
}

#[test]
fn a_suppressed_operation_is_in_no_file_and_one_tool_is_the_whole_program() {
    let mut doc = drilled([20.0, 15.0], [20.0, 15.0]);
    let suppress = |doc: &mut Document<MockKernel>, name: &str| {
        let id = operations(doc)
            .iter()
            .find(|o| o["name"] == json!(name))
            .map(|o| o["id"].clone())
            .unwrap();
        command(
            doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"suppressed": true}}),
        );
    };
    // Without Small nothing stands between Drill 1 and Big.
    suppress(&mut doc, "Small");
    let files = split(&doc);
    assert_eq!(tools(&files), [1, 2]);
    assert_eq!(files[1]["names"], json!(["Drill 1", "Big"]));
    // Tool 1 alone: one file, the program that is posted without the split.
    suppress(&mut doc, "Drill 1");
    suppress(&mut doc, "Big");
    let files = split(&doc);
    assert_eq!(tools(&files), [1]);
    let whole = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(text(&posted(&doc, &files[0], "grbl")), text(&whole));
}
