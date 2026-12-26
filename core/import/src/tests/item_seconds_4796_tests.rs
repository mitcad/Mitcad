// SPDX-License-Identifier: MIT
//! Each replayed item's time in the report (mitcad#4796): a design that
//! slows down shows which items did, in its JSON report and in the
//! `f3d.corpus_designs` lines.

use super::*;
// (Reports compared without the times measured, mitcad#5060.)
use super::support::{unmeasured, unmeasured_report};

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

/// The part of an item's time its definitions took to evaluate
/// (mitcad#5048) is to the hundredth, never more than the item's whole
/// time, and in the JSON report as `evaluated_seconds` only when there is
/// one: the extrusion's here, whose kernel call takes 30 ms, not the
/// sketch's.
#[test]
fn the_definitions_part_of_an_items_time_stays_within_it() {
    wall_clock();
    let kernel = replay_kernel();
    *kernel.on_call.borrow_mut() = Some((
        "extrude_feature",
        Box::new(|_: &MockKernel| std::thread::sleep(std::time::Duration::from_millis(30))),
    ));
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &block_dump(),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(report.items.len(), 2, "{}", report.text());
    let evaluated = report.items[1].evaluated_seconds;
    assert!(
        evaluated.is_some_and(|s| s >= 0.02),
        "{evaluated:?}: {}",
        report.text()
    );
    for item in &report.items {
        let Some(evaluated) = item.evaluated_seconds else {
            continue;
        };
        let seconds = item.seconds.unwrap_or_default();
        assert!(
            evaluated > 0.0 && evaluated <= seconds + 0.01,
            "{}: {evaluated} s of {seconds} s",
            item.name
        );
        assert!(
            ((evaluated * 100.0).round() - evaluated * 100.0).abs() < 1e-6,
            "{}: {evaluated} is not to the hundredth",
            item.name
        );
    }
    let json: Value = serde_json::to_value(&report).unwrap();
    for (item, written) in report.items.iter().zip(json["items"].as_array().unwrap()) {
        assert_eq!(
            written.get("evaluated_seconds").is_some(),
            item.evaluated_seconds.is_some(),
            "{written}"
        );
    }
}

/// Two reports compared as the tests compare whole reports (mitcad#5060)
/// are the same when only the times measured differ, at any depth, and
/// differ when anything the import produced does.
#[test]
fn reports_compared_without_their_times_differ_only_in_what_was_imported() {
    let mut doc = Document::new(MockKernel::default());
    let plain = import(&mut doc, &block_dump());
    assert!(
        plain.items.iter().all(|i| i.seconds.is_some()),
        "{}",
        plain.text()
    );
    let mut slower = plain.clone();
    for item in &mut slower.items {
        item.seconds = Some(item.seconds.unwrap_or_default() + 0.01);
        item.evaluated_seconds = Some(item.evaluated_seconds.unwrap_or_default() + 0.01);
    }
    assert_ne!(
        serde_json::to_value(&slower).unwrap(),
        serde_json::to_value(&plain).unwrap()
    );
    assert_eq!(unmeasured_report(&slower), unmeasured_report(&plain));
    let mut other = plain.clone();
    other.items[1].outcome = match plain.items[1].outcome {
        Outcome::Skipped => Outcome::Fallback,
        _ => Outcome::Skipped,
    };
    assert_ne!(unmeasured_report(&other), unmeasured_report(&plain));
    let mut other = plain.clone();
    other.items[1].note = Some("another note".into());
    assert_ne!(unmeasured_report(&other), unmeasured_report(&plain));
    // A referenced document's time, deeper in the report, goes too.
    let nested = |seconds: f64| {
        unmeasured(json!({"references": [{"document": "a", "seconds": seconds,
            "references": [{"document": "b", "seconds": seconds}]}]}))
    };
    assert_eq!(nested(0.5), nested(0.51));
    assert_eq!(
        nested(0.5),
        json!({"references": [{"document": "a", "references": [{"document": "b"}]}]})
    );
}
