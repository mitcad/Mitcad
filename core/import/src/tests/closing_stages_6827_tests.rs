// SPDX-License-Identifier: MIT
//! The end of a large import (mitcad#6827), on synthetic designs with the
//! mock kernel.
//!
//! A reported package's import lost its whole assembly after its last
//! item: each of its 3000 bodies was hidden and given its appearance by
//! commands of its own that recomputed the design, which made no progress
//! for the hang limit, and the timeline was replayed twice more, the last
//! time without it. And its last items went on for their whole time after
//! the import's time limit.

use super::appearance_tests::{BlobGeometry, appearance_data};
use super::*;

/// The appearances, materials and light bulbs of the bodies come in
/// without a recompute for each: twelve bodies take as many as two.
#[test]
fn the_bodies_looks_recompute_nothing_however_many_there_are() {
    let recomputes = |count: usize| {
        let mut reference = Document::new(replay_kernel());
        import_design(
            &mut reference,
            &timeline_dump(vec![rectangle_sketch(0)]),
            &mut NoGeometry,
            &Options::default(),
        );
        let region = "r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]}";
        for k in 0..count {
            add(
                &mut reference,
                json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
                       "extent": {"type": "distance", "distance": format!("{} mm", 5 + k)},
                       "flip": false, "operation": "new_body"}),
            );
        }
        let mut geometry = BlobGeometry(TestGeometry {
            states: vec![Vec::new(), shapes(&reference)],
            ..TestGeometry::default()
        });
        // A record for each body, every other one hidden in the file.
        let mut data = appearance_data([0.0; 3]);
        let mut record = data["bodies"][0].clone();
        record.as_object_mut().unwrap().remove("faces");
        data["bodies"] = (0..count)
            .map(|k| {
                let mut body = record.clone();
                body["entity"] = json!(300 + k);
                body["record"] = json!(7 + k);
                body["light_bulb"] = json!(k % 2 == 0);
                body
            })
            .collect();
        let mut source = serde_json::to_value(timeline_dump(Vec::new())).unwrap();
        source["_f3d"] = json!({"appearance": data});
        let mut doc = Document::new(replay_kernel());
        let report = import_design(&mut doc, &dump(source), &mut geometry, &Options::default());
        let text = report.text();
        let a = &report.appearances;
        assert_eq!((a.bodies_set, a.materials_set), (count, count), "{text}");
        assert_eq!(a.hidden_set, count / 2, "{text}");
        let hidden = doc
            .bodies()
            .iter()
            .filter(|b| !doc.body_attributes(b.uid).visible)
            .count();
        assert_eq!((doc.bodies().len(), hidden), (count, count / 2), "{text}");
        doc.recompute_count()
    };
    assert_eq!(recomputes(12), recomputes(2));
}

/// An item whose extrusions of the file's profile would take 30 s each, in
/// either direction, ends with the import's time limit (0.5 s) and not its
/// own time (20 s). It says so and is not remembered as one whose
/// definitions gave no state, whatever a definition tried after those that
/// gave way at their share of the time ended with.
#[test]
fn the_item_being_tried_ends_with_the_time_limit() {
    wall_clock();
    let progress = Arc::new(crate::Progress::new());
    let slow = SlowExtrusions {
        // (The mock kernel is slow for exactly this set of regions.)
        regions: &[LARGE],
        along: false,
        against: false,
        seconds: 30.0,
        deaf: false,
    };
    let (report, _, slow, elapsed) = slow_profile_import(
        true,
        (LARGE, 10.0, true),
        slow,
        Options {
            time_limit: Some(0.5),
            item_seconds: 20.0,
            progress: Some(progress.clone()),
            ..Options::default()
        },
    );
    let text = report.text();
    assert!(slow > 0, "no slow extrusion was tried: {text}");
    let item = &report.items[1];
    assert_eq!(item.outcome, Outcome::Fallback, "{text}");
    let note = item.note.as_deref().unwrap_or_default();
    assert!(note.contains(TIME_LIMIT_REACHED), "{text}");
    assert!(progress.failed_items().is_empty(), "{text}");
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the item's 20 s.
    assert!(elapsed < 10.0, "{elapsed} s");
}

/// Memory that recovers while the import waits for it after
/// [`ITEMS_LOW_ON_MEMORY`] items does not end the walk over the timeline:
/// every item is replayed, none left out for want of memory.
#[test]
fn memory_that_recovers_late_does_not_end_the_import() {
    wall_clock();
    let (_, mut geometry) = block_history(Vec::new());
    let sketches = ITEMS_LOW_ON_MEMORY as i64 + 5;
    let mut items: Vec<Value> = (0..sketches).map(circle_sketch).collect();
    items.push(extrude(sketches, 0, "NewBodyFeatureOperation", "d2"));
    geometry.items = HashMap::from([(sketches, 1)]);
    let progress = Arc::new(crate::Progress::new());
    progress.low_memory("9.9 GiB of 10.0 GiB (test)");
    // The memory guard's part: recovered soon after the last of those items.
    let guard = {
        let progress = progress.clone();
        std::thread::spawn(move || {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while progress.item.load(Ordering::Relaxed) < ITEMS_LOW_ON_MEMORY as i64 - 1
                && std::time::Instant::now() < until
            {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            progress.memory_recovered();
        })
    };
    let options = Options {
        progress: Some(progress),
        ..Options::default()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(&mut doc, &timeline_dump(items), &mut geometry, &options);
    guard.join().unwrap();
    let text = report.text();
    assert_eq!(report.items.len() as i64, sketches + 1, "{text}");
    for item in &report.items {
        assert!(item.seconds.is_some(), "{} was left out\n{text}", item.name);
    }
    let last = report.items.last().unwrap();
    let note = last.note.as_deref().unwrap_or_default();
    assert!(!note.contains(LOW_MEMORY), "{note}\n{text}");
}
