// SPDX-License-Identifier: MIT
//! The threads query on Size per Step copies of a tapped hole (mitcad#5684,
//! a follow-up of mitcad#5681), with the mock kernel: each scaled copy's
//! cosmetic thread is listed at the size the copy is built with (the size
//! of its series at or below the scaled major diameter, a custom thread's
//! major diameter scaled at its own pitch), with that size's designation,
//! diameters and pitch, so that a drawing's hole callout of the copy names
//! its size. The copies of a pattern with no scale are listed with the
//! hole's size, as before.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::thread_table::{ThreadStandard, lookup};
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

/// Hole1 (F3): a tapped hole into the block's top at (8, 20), Through
/// All, with `thread`.
fn tapped_hole(doc: &mut Document<MockKernel>, thread: Value) -> FeatureUid {
    add(
        doc,
        json!({"type": "hole",
            "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[8, 20, 20]]},
            "diameter": 6, "extent": {"type": "through_all"}, "thread": thread}),
    )
}

/// Pattern1 (F4): Hole1 four times along X, 14 apart, each copy
/// `size_step` % of the one before (none: no Size per Step).
fn pattern(doc: &mut Document<MockKernel>, size_step: Option<f64>) -> FeatureUid {
    let mut direction = json!({"axis": {"type": "origin", "axis": "x"}, "quantity": 4,
                               "distance": 14});
    if let Some(size_step) = size_step {
        direction["size_step"] = json!(size_step);
    }
    add(
        doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": ["F3"]},
               "direction1": direction, "distance_type": "spacing", "compute": "adjust"}),
    )
}

/// The wall of copy `k` (0: the hole's own).
fn wall(k: u32) -> String {
    match k {
        0 => "F3:hole0.wall".to_owned(),
        k => format!("F4:inst{k}(F3:hole0.wall)"),
    }
}

/// The cosmetic threads the threads query lists, by face.
fn listed(doc: &Document<MockKernel>) -> BTreeMap<String, Value> {
    let query = json!({"query": "threads", "cosmetic": true}).to_string();
    let threads: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    threads
        .as_array()
        .expect("a list")
        .iter()
        .map(|thread| (thread["face"].as_str().unwrap().to_owned(), thread.clone()))
        .collect()
}

fn near(thread: &Value, key: &str, wanted: f64) {
    let value = thread[key].as_f64().unwrap_or(f64::NAN);
    assert!(
        (value - wanted).abs() < 1e-6,
        "{key} {value}, wanted {wanted}: {thread}"
    );
}

/// Checks that copy `k`'s wall is listed with Hole1's thread at the ISO
/// metric size `designation`, class 6H.
fn check_size(threads: &BTreeMap<String, Value>, k: u32, designation: &str) {
    let face = wall(k);
    let thread = threads
        .get(&face)
        .unwrap_or_else(|| panic!("no thread on {face}: {threads:?}"));
    let size = lookup(ThreadStandard::IsoMetric, designation).unwrap();
    assert_eq!(thread["feature"], "F3", "{thread}");
    assert_eq!(thread["designation"], designation, "{thread}");
    assert_eq!(thread["class"], "6H", "{thread}");
    near(thread, "major_diameter", size.major);
    near(thread, "minor_diameter", size.minor);
    near(thread, "pitch", size.pitch);
}

#[test]
fn scaled_copies_of_a_tapped_hole_list_their_own_sizes() {
    let mut b = block();
    let doc = &mut b.doc;
    tapped_hole(doc, json!({"designation": "M10", "class": "6H"}));

    // 90 %: 9, 8.1 and 7.29 mm on the major diameter: M9, M8 and M7 at
    // their coarse pitch, as the copies are built.
    let uid = pattern(doc, Some(90.0));
    let threads = listed(doc);
    assert_eq!(threads.len(), 4, "{threads:?}");
    for (k, size) in [(0, "M10x1.5"), (1, "M9x1.25"), (2, "M8x1.25"), (3, "M7x1")] {
        check_size(&threads, k, size);
    }

    // 120 %: 12, 14.4 and 17.28 mm: M12, M14 and M17.
    doc.edit_feature(
        uid,
        &def(json!({"type": "rectangular_pattern",
                    "objects": {"type": "features", "features": ["F3"]},
                    "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 4,
                                   "distance": 14, "size_step": 120},
                    "distance_type": "spacing", "compute": "adjust"})),
    )
    .unwrap();
    let threads = listed(doc);
    assert_eq!(threads.len(), 4, "{threads:?}");
    for (k, size) in [
        (0, "M10x1.5"),
        (1, "M12x1.75"),
        (2, "M14x2"),
        (3, "M17x1.5"),
    ] {
        check_size(&threads, k, size);
    }
}

#[test]
fn copies_of_a_pattern_with_no_scale_keep_the_holes_size() {
    let mut b = block();
    let doc = &mut b.doc;
    tapped_hole(doc, json!({"designation": "M10", "class": "6H"}));
    pattern(doc, None);
    let threads = listed(doc);
    assert_eq!(threads.len(), 4, "{threads:?}");
    for k in 0..4 {
        check_size(&threads, k, "M10x1.5");
    }
    // At 100 % too.
    let mut b = block();
    let doc = &mut b.doc;
    tapped_hole(doc, json!({"designation": "M10", "class": "6H"}));
    pattern(doc, Some(100.0));
    let threads = listed(doc);
    assert_eq!(threads.len(), 4, "{threads:?}");
    for k in 0..4 {
        check_size(&threads, k, "M10x1.5");
    }
}

#[test]
fn a_scaled_copy_of_a_custom_thread_keeps_its_pitch() {
    let mut b = block();
    let doc = &mut b.doc;
    tapped_hole(
        doc,
        json!({"standard": "custom", "class": "6H",
               "custom": {"major": 10, "pitch": 0.5, "designation": "M10x0.5"}}),
    );
    pattern(doc, Some(90.0));
    let threads = listed(doc);
    assert_eq!(threads.len(), 4, "{threads:?}");
    // The hole's own keeps its designation; each copy has the major
    // diameter scaled at 0.5 pitch, named by that size (the designation
    // given names the hole's).
    for (k, designation) in [
        (0, "M10x0.5"),
        (1, "9x0.5"),
        (2, "8.1x0.5"),
        (3, "7.29x0.5"),
    ] {
        let thread = &threads[&wall(k)];
        assert_eq!(thread["designation"], designation, "{thread}");
        assert_eq!(thread["standard"], "custom", "{thread}");
        near(thread, "major_diameter", 10.0 * 0.9_f64.powi(k as i32));
        near(thread, "pitch", 0.5);
    }
}
