// SPDX-License-Identifier: MIT
//! Each replayed item's time in the report (mitcad#4796): a design that
//! slows down shows which items did, in its JSON report and in the
//! `f3d.corpus_designs` lines.

use super::*;

/// Every item of a sketch and its extrusion has its time, to the
/// hundredth of a second, and the JSON report gives it as `seconds`.
#[test]
fn each_replayed_item_reports_its_time() {
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &block_dump());
    assert_eq!(report.items.len(), 2, "{}", report.text());
    for item in &report.items {
        let seconds = item
            .seconds
            .unwrap_or_else(|| panic!("{} has no time: {}", item.name, report.text()));
        assert!(
            seconds >= 0.0 && seconds.is_finite(),
            "{}: {seconds}",
            item.name
        );
        assert!(
            ((seconds * 100.0).round() - seconds * 100.0).abs() < 1e-6,
            "{}: {seconds} is not to the hundredth",
            item.name
        );
    }
    let json: Value = serde_json::to_value(&report).unwrap();
    for item in json["items"].as_array().unwrap() {
        assert!(item["seconds"].is_number(), "{item}");
    }
}
