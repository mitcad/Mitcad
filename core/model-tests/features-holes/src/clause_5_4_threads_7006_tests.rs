// SPDX-License-Identifier: MIT
//! The finer ISO metric pitches of ISO 261's clause 5.4 (mitcad#7006) and the
//! rest of its table (mitcad#7866), with
//! the mock kernel: the `thread_sizes` query that fills the Thread, Hole and
//! Turn Threading panels lists them, each size's first designation as before,
//! and not the sizes past the clause's limits; a diameter without a coarse
//! pitch says so. The whole set and its rule:
//! `core/model-leaves/src/features/thread_table.rs`'s tests.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

#[test]
fn the_panels_size_table_lists_the_finer_pitches_last() {
    let doc = Document::new(MockKernel::default());
    let table = query(
        &doc,
        json!({"query": "thread_sizes", "standard": "iso_metric"}),
    );
    let sizes = table["standards"][0]["sizes"].as_array().unwrap();
    let count: usize = sizes
        .iter()
        .map(|s| s["designations"].as_array().unwrap().len())
        .sum();
    assert_eq!(count, 428);
    for (name, wanted) in [
        ("10", "M10x1.5 M10x1.25 M10x1 M10x0.75 M10x0.5"),
        ("12", "M12x1.75 M12x1.5 M12x1.25 M12x1 M12x0.75 M12x0.5"),
        ("24", "M24x3 M24x2 M24x1.5 M24x1 M24x0.75"),
        ("35", "M35x1.5"),
        ("36", "M36x4 M36x3 M36x2 M36x1.5 M36x1"),
        ("38", "M38x1.5 M38x1"),
        ("50", "M50x3 M50x2 M50x1.5 M50x1 M50x0.75"),
        ("65", "M65x4 M65x3 M65x2 M65x1.5"),
        ("155", "M155x6 M155x4 M155x3"),
        ("160", "M160x6 M160x4 M160x3 M160x2 M160x8"),
        ("220", "M220x6 M220x4 M220x3 M220x8"),
    ] {
        let size = sizes.iter().find(|s| s["size"] == name).unwrap();
        let wanted: Vec<&str> = wanted.split(' ').collect();
        assert_eq!(size["designations"], json!(wanted), "{size}");
        let bare = size.get("pitch_required").is_none();
        assert_eq!(bare, !["65", "155"].contains(&name), "{size}");
    }
}
