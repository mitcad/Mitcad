// SPDX-License-Identifier: MIT
//! The fine pitches of optics in the ISO metric thread table (mitcad#3869),
//! with the mock kernel: the `thread_sizes` query that fills the Thread and
//! Hole panels lists M30x1, M42x1 and M50x0.75 (and M42x0.75, M48x0.75,
//! M52x0.75, M55x0.75) with each size's coarse pitch still first.

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

#[test]
fn the_panels_size_table_lists_the_fine_pitches_of_optics_after_the_coarse_ones() {
    let doc = Document::new(MockKernel::default());
    let table = query(
        &doc,
        json!({"query": "thread_sizes", "standard": "iso_metric"}),
    );
    let sizes = table["standards"][0]["sizes"].as_array().unwrap().clone();
    let size = |name: &str| {
        sizes
            .iter()
            .find(|s| s["size"] == name)
            .unwrap_or_else(|| panic!("no size {name}"))
            .clone()
    };
    assert_eq!(
        size("30")["designations"],
        json!(["M30x3.5", "M30x3", "M30x2", "M30x1.5", "M30x1", "M30x0.75"])
    );
    assert_eq!(
        size("42")["designations"],
        json!([
            "M42x4.5", "M42x4", "M42x3", "M42x2", "M42x1.5", "M42x1", "M42x0.75"
        ])
    );
    assert_eq!(
        size("50")["designations"],
        json!(["M50x3", "M50x2", "M50x1.5", "M50x1", "M50x0.75"])
    );
    // M36x1 (mitcad#3908) comes after size 36's coarse pitches. Of the sizes
    // beside it 38 has the 1 mm of ISO 261's clause 5.4 too, finer than its
    // table's 1.5 mm; 35 is left out of the clause (mitcad#7006).
    assert_eq!(
        size("36")["designations"],
        json!(["M36x4", "M36x3", "M36x2", "M36x1.5", "M36x1"])
    );
    assert_eq!(size("35")["designations"], json!(["M35x1.5"]));
    assert_eq!(size("38")["designations"], json!(["M38x1.5", "M38x1"]));
    for (name, first, last) in [
        ("48", "M48x5", "M48x0.75"),
        ("52", "M52x5", "M52x0.75"),
        ("55", "M55x4", "M55x0.75"),
    ] {
        let entry = size(name);
        let designations = entry["designations"].as_array().unwrap();
        assert_eq!(designations.first().unwrap(), first, "{entry}");
        assert_eq!(designations.last().unwrap(), last, "{entry}");
    }
    // No size was added: the sizes around them are as before.
    let names: Vec<&str> = sizes.iter().filter_map(|s| s["size"].as_str()).collect();
    let at = names.iter().position(|n| *n == "42").unwrap();
    assert_eq!(
        names[at - 1..at + 6],
        ["40", "42", "45", "48", "50", "52", "55"]
    );
    let at = names.iter().position(|n| *n == "36").unwrap();
    assert_eq!(names[at - 2..at + 3], ["33", "35", "36", "38", "39"]);
    assert_eq!(table["standards"][0]["default_class_internal"], "6H");
    assert_eq!(table["standards"][0]["default_class_external"], "6g");
}
