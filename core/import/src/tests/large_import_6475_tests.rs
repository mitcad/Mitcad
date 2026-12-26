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

/// How many sketches, components and items the larger designs have.
const MANY: usize = 60;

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

/// The light bulbs the file has off are set by a command each after the
/// timeline: as few undo steps held for sixty as for three, and the import
/// is one step.
#[test]
fn the_commands_after_the_timeline_keep_few_undo_steps() {
    let held = |count: usize| {
        let items: Vec<Value> = (0..count as i64)
            .map(|index| {
                let mut sketch = circle_sketch(index);
                sketch["props"] = json!({"isLightBulbOn": false});
                sketch
            })
            .collect();
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &one_step(),
        );
        let text = report.text();
        assert_eq!(report.light_bulbs.bulbs_set, count, "{text}");
        assert_eq!(doc.undo_depth(), 1, "{text}");
        report.undo_steps_held
    };
    let (few, many) = (held(3), held(MANY));
    assert!(
        many <= few,
        "{few} undo steps held with 3 light bulbs, {many} with {MANY}"
    );
}

/// One captured position that places a pin in each of many holders, a
/// feature in each: as few undo steps held for sixty as for three.
#[test]
fn a_captured_position_in_many_components_keeps_few_undo_steps() {
    let held = |count: u64| {
        let mut components =
            vec![json!({"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}})];
        let mut occurrences = Vec::new();
        let mut placed = Vec::new();
        for k in 0..count {
            let (holder, pin) = (format!("Holder{k}"), format!("Pin{k}"));
            components.push(json!({"name": holder, "_f3d": {"object_id": 1000 + k}}));
            components.push(json!({"name": pin, "_f3d": {"object_id": 2000 + k}}));
            occurrences.push(json!({
                "component": holder, "transform": along_x(0.0),
                "_f3d": {"component_object": 1000 + k, "object_id": 3000 + k},
                "children": [{
                    "component": pin, "transform": along_x(0.0), "children": [],
                    "_f3d": {"component_object": 2000 + k, "object_id": 4000 + k}}]
            }));
            placed.push((vec![3000 + k, 4000 + k], k as f64 + 1.0));
        }
        let mut value =
            serde_json::to_value(timeline_dump(vec![position(0, "Position1", &placed)])).unwrap();
        value["document"] = json!({"root_component": "Assembly"});
        value["components"] = json!(components);
        value["occurrences"] = json!(occurrences);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &dump(value), &mut NoGeometry, &one_step());
        let text = report.text();
        assert_eq!(report.items[0].outcome, Outcome::Parametric, "{text}");
        assert_eq!(report.items[0].features.len(), count as usize, "{text}");
        assert_eq!(doc.undo_depth(), 1, "{text}");
        report.undo_steps_held
    };
    let (few, many) = (held(3), held(MANY as u64));
    assert!(
        many <= few,
        "{few} undo steps held for a captured position in 3 components, {many} in {MANY}"
    );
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
