// SPDX-License-Identifier: MIT
//! What a large package's import still held or ran into after mitcad#5976
//! (mitcad#6475), on synthetic designs with the mock kernel.
//!
//! The commands after the timeline (a light bulb, a body's name or
//! appearance) and those of one captured position that places the
//! occurrences of many components each kept a copy of the whole
//! definition: a linked design of the reported package grew by 1.7 GiB
//! after its last item, and by 1.2 GiB in one captured position. And an
//! import whose memory stayed low walked on over a thousand items until it
//! hung, and saved nothing.

use super::*;

/// The import's options as the application's: the import is one undo step.
fn one_step() -> Options {
    Options {
        undo_label: Some("Import test.f3d".to_owned()),
        ..Options::default()
    }
}

/// A placement `x` cm along X.
fn along_x(x: f64) -> Value {
    json!([
        [1.0, 0.0, 0.0, x],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0]
    ])
}

/// A captured position of the root (object 3) that puts each occurrence
/// (its path of object ids) `x` cm along X.
fn position(index: usize, name: &str, placed: &[(Vec<u64>, f64)]) -> Value {
    let positions: Vec<Value> = placed
        .iter()
        .map(|(path, x)| {
            json!({"occurrence": {"kind": "occurrence",
                                  "_f3d": {"path": path, "context_component": 3}},
                   "transform": along_x(*x)})
        })
        .collect();
    json!({"index": index, "name": name, "objectType": "Snapshot",
           "_f3d": {"component": 3}, "detail": {"positions": positions}})
}

/// The memory is low from the start and stays so: the walk over the
/// timeline ends after [`ITEMS_LOW_ON_MEMORY`] items, and the import ends
/// with what it has. The items left say why, the modeling items take the
/// file's last state, the report names the item it stopped at, and the
/// occurrence stands where the file's last captured position has it (the
/// one before it was replayed, the last one was not).
#[test]
fn an_import_whose_memory_stays_low_ends_with_what_it_has() {
    wall_clock();
    let (_, mut geometry) = block_history(Vec::new());
    let last_sketch = ITEMS_LOW_ON_MEMORY + 10;
    let mut items = vec![position(0, "Position1", &[(vec![100], 10.0)])];
    items.extend((1..=last_sketch as i64).map(circle_sketch));
    let first = last_sketch as i64 + 1;
    items.push(extrude(first, 1, "NewBodyFeatureOperation", "d2"));
    items.push(position(last_sketch + 2, "Position2", &[(vec![100], 20.0)]));
    items.push(extrude(first + 2, 1, "JoinFeatureOperation", "d2"));
    geometry.items = HashMap::from([(first, 1), (first + 2, 2)]);
    let count = items.len();
    let mut value = serde_json::to_value(timeline_dump(items)).unwrap();
    value["document"] = json!({"root_component": "Assembly"});
    value["components"] = json!([
        {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
        {"name": "Plate", "_f3d": {"object_id": 10}}]);
    value["occurrences"] = json!([
        {"component": "Plate", "transform": along_x(5.0), "children": [],
         "_f3d": {"component_object": 10, "object_id": 100}}]);

    let progress = Arc::new(crate::Progress::new());
    progress.low_memory("9.9 GiB of 10.0 GiB (test)");
    let options = Options {
        progress: Some(progress),
        ..one_step()
    };
    let mut doc = Document::new(replay_kernel());
    let report = import_design(&mut doc, &dump(value), &mut geometry, &options);
    let text = report.text();
    assert_eq!(report.items.len(), count, "{text}");
    assert_eq!(report.items[0].outcome, Outcome::Parametric, "{text}");
    for (k, item) in report.items.iter().enumerate() {
        let walked = k < ITEMS_LOW_ON_MEMORY;
        assert_eq!(item.seconds.is_some(), walked, "{}\n{text}", item.name);
        if walked {
            continue;
        }
        let note = item.note.as_deref().unwrap_or_default();
        assert!(note.contains(LOW_MEMORY), "{}: {note}\n{text}", item.name);
        let expected = if item.object_type == "ExtrudeFeature" {
            Outcome::Fallback
        } else {
            Outcome::Skipped
        };
        assert_eq!(item.outcome, expected, "{}\n{text}", item.name);
    }
    let low = report.low_memory.clone().expect("the report says so");
    assert_eq!(low.items, 2, "the modeling items\n{text}");
    let from = &report.items[ITEMS_LOW_ON_MEMORY].name;
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains(&format!("was not replayed from {from} on"))),
        "{text}"
    );
    // The file's last state is the design's body.
    assert_eq!(doc.bodies().len(), 1, "{text}");
    // The occurrence is where the file has it, by a captured position with
    // the last one's name.
    doc.recompute();
    let plate = doc.assembly().occurrences[0].uid;
    assert_eq!(
        doc.placement(plate).map(|t| t.translation),
        Some([200.0, 0.0, 0.0]),
        "{text}"
    );
    assert!(doc.features().any(|f| f.name == "Position2"), "{text}");
    assert!(
        !report.warnings.iter().any(|w| w.contains("not stand")),
        "{text}"
    );
    // One undo step takes the whole import back.
    assert_eq!(doc.undo_depth(), 1, "{text}");
    assert!(doc.undo().is_some(), "{text}");
    assert!(doc.assembly().occurrences.is_empty(), "{text}");
}
