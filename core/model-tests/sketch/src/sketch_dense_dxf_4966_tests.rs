// SPDX-License-Identifier: MIT
//! A dense drawing inserted into a new sketch (mitcad#4966, after
//! mitcad#4885, GitHub mitcad/Mitcad#1285): an R12 drawing of closed
//! polylines with 22 000 vertices in all, as the reported one, becomes
//! 22 000 lines and points (each segment its own line, nothing fitted or
//! joined). The insert's answer counts the profiles (`region_count`), so
//! that the window need not read the whole sketch for its log line, and
//! the `sketch` query's regions, whose projected curves were looked up per
//! segment through every entity, are the ring and the disk, neither of
//! them projected. The drawing is generated.

use std::f64::consts::TAU;
use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// `n` points around the origin at radius `r(angle)`.
fn around(n: usize, r: impl Fn(f64) -> f64) -> Vec<[f64; 2]> {
    (0..n)
        .map(|k| {
            let a = k as f64 / n as f64 * TAU;
            [r(a) * a.cos(), r(a) * a.sin()]
        })
        .collect()
}

/// A closed R12 POLYLINE through `points`, with its VERTEX records.
fn polyline(text: &mut String, points: &[[f64; 2]]) {
    text.push_str("0\nPOLYLINE\n8\n0\n66\n1\n70\n1\n10\n0\n20\n0\n30\n0\n");
    for [x, y] in points {
        text.push_str(&format!("0\nVERTEX\n8\n0\n10\n{x}\n20\n{y}\n30\n0\n"));
    }
    text.push_str("0\nSEQEND\n8\n0\n");
}

/// A wavy outline of 20 000 vertices (radius 50 ± 5, twelve waves) round a
/// circle of 2 000 (radius 20).
fn write_drawing(path: &Path) {
    let mut text = String::from("0\nSECTION\n2\nENTITIES\n");
    polyline(
        &mut text,
        &around(20_000, |a| 50.0 + 5.0 * (12.0 * a).sin()),
    );
    polyline(&mut text, &around(2_000, |_| 20.0));
    text.push_str("0\nENDSEC\n0\nEOF\n");
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_dense_drawing_comes_in_with_its_profiles_counted() {
    let dir = unique_temp_dir("4966-dense-dxf");
    let path = dir.join("dense.dxf");
    write_drawing(&path);
    let mut doc = Document::new(MockKernel::default());
    let created = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let sketch = created["uid"].as_str().unwrap().to_owned();
    let inserted = command(
        &mut doc,
        json!({"cmd": "sketch.import_dxf", "sketch": sketch,
               "path": path.to_str().unwrap(), "unit": "mm"}),
    );
    // Each segment a line of its own, its vertices shared points.
    assert_eq!(inserted["curves"], 22_000, "{}", inserted["warnings"]);
    assert_eq!(inserted["points"], 22_000, "{}", inserted["warnings"]);
    assert_eq!(inserted["region_count"], 2, "{}", inserted["warnings"]);
    let answer = query(&doc, json!({"query": "sketch", "uid": sketch}));
    assert_eq!(answer["solved"], true, "{}", answer["error"]);
    let regions = answer["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 2);
    let mut loops: Vec<Vec<usize>> = regions
        .iter()
        .map(|r| {
            let mut sizes: Vec<usize> = r["loops"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l.as_array().unwrap().len())
                .collect();
            sizes.sort();
            sizes
        })
        .collect();
    loops.sort();
    // The disk, and the ring with the circle as its hole: a segment each.
    assert_eq!(loops, vec![vec![2_000], vec![2_000, 20_000]]);
    for region in regions {
        assert!(region.get("projected").is_none(), "{}", region["key"]);
    }
    remove_temp(&dir);
}
