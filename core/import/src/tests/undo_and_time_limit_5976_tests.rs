// SPDX-License-Identifier: MIT
//! A large assembly's import keeps one undo step as it goes, and the
//! import's time limit ends the walk over its timeline (mitcad#5976), on
//! synthetic designs of many occurrences and many items with the mock
//! kernel.
//!
//! Before, every command of the replay kept an undo step until the import
//! merged them at its end, each a copy of the whole definition: a reported
//! package's root design of 3174 occurrences went from 4.9 GiB to 17.3 GiB
//! while its occurrences were made, and grew by some 3 MiB per timeline
//! item after. And once the time limit was over, every item left was still
//! walked one by one, taking its own history state: 17 minutes past a
//! limit of 300 s.

use super::*;

/// How many occurrences and items the larger designs have.
const MANY: usize = 60;

/// The import's options as the application's: the import is one undo step.
fn one_step() -> Options {
    Options {
        undo_label: Some("Import test.f3d".to_owned()),
        ..Options::default()
    }
}

/// An assembly whose root places `count` occurrences of one component of
/// another document, which is not given: an empty component stands for it
/// (mitcad#75), placed `count` times.
fn occurrences_dump(count: usize) -> Dump {
    let occurrence = |k: usize| {
        json!({
            "transform": [[1.0, 0.0, 0.0, k as f64], [0.0, 1.0, 0.0, 0.0],
                          [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
            "isReferencedComponent": true,
            "children": [],
            "_f3d": {"object_id": 100 + k, "component_object": 1,
                     "external_key": "00000000000000aa",
                     "external_document": "urn:mitcad.test:fs.file:vf.part?version=1",
                     "guids": [format!("c0ffee00-0000-4000-8000-{k:012}")]}
        })
    };
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "assembly.f3d"},
        "document": {"name": "Assembly", "root_component": "Assembly"},
        "components": [{"name": "Assembly", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": (0..count).map(occurrence).collect::<Vec<_>>(),
        "timeline": {"items": []},
        "_f3d": {"external_documents": [{"key": "00000000000000aa",
                 "urn": "urn:mitcad.test:fs.file:vf.part?version=1", "version": 1}]}
    }))
}

/// The occurrences are made in one undo step as they go: the import held
/// the state before them and the state now, not a copy per occurrence, and
/// it is still one step that takes them all back.
#[test]
fn occurrences_made_keep_one_undo_step() {
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &occurrences_dump(MANY),
        &mut NoGeometry,
        &one_step(),
    );
    let text = report.text();
    assert_eq!(doc.assembly().occurrences.len(), MANY, "{text}");
    assert!(
        report.undo_steps_held <= 2,
        "{} undo steps held for {MANY} occurrences\n{text}",
        report.undo_steps_held
    );
    assert_eq!(doc.undo_depth(), 1, "{text}");
    assert!(doc.undo().is_some(), "{text}");
    assert!(doc.assembly().occurrences.is_empty(), "{text}");
}

/// Items replayed one by one keep the undo steps of one item at most, as
/// many for sixty items as for three: the memory per item does not grow
/// with the items before it.
#[test]
fn items_replayed_keep_one_items_undo_steps() {
    let held = |count: usize| {
        let items: Vec<Value> = (0..count as i64).map(circle_sketch).collect();
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &one_step(),
        );
        let text = report.text();
        assert_eq!(report.items.len(), count, "{text}");
        assert!(doc.features().count() >= count, "{text}");
        assert_eq!(doc.undo_depth(), 1, "{text}");
        report.undo_steps_held
    };
    let (few, many) = (held(3), held(MANY));
    assert!(
        many <= few,
        "{few} undo steps held with 3 items, {many} with {MANY}"
    );
}

/// With the time limit over, the items are not walked: none has a time of
/// its own, every one says the limit was reached, the sketch comes in
/// skipped and the modelling items take the file's last history state
/// together, one base feature for all of them.
#[test]
fn after_the_time_limit_the_items_left_take_the_last_state_at_once() {
    wall_clock();
    let (mut items, mut geometry) = block_history(Vec::new());
    // Many more modelling items after the block's: each was walked, taking
    // its own state, before.
    for k in 0..MANY as i64 {
        items.push(extrude(3 + k, 0, "JoinFeatureOperation", "d2"));
    }
    let mut doc = Document::new(TestKernel::default());
    let options = Options {
        time_limit: Some(0.0),
        ..one_step()
    };
    let report = import_design(&mut doc, &timeline_dump(items), &mut geometry, &options);
    let text = report.text();
    assert_eq!(report.items.len(), MANY + 3, "{text}");
    for item in &report.items {
        assert_eq!(item.seconds, None, "{} was walked\n{text}", item.name);
        let note = item.note.as_deref().unwrap_or_default();
        assert!(
            note.contains(TIME_LIMIT_REACHED),
            "{}: {note}\n{text}",
            item.name
        );
    }
    assert_eq!(report.items[0].outcome, Outcome::Skipped, "{text}");
    assert!(
        report.items[1..]
            .iter()
            .all(|i| i.outcome == Outcome::Fallback),
        "{text}"
    );
    let bases: Vec<String> = doc.features().map(|f| f.name.clone()).collect();
    assert_eq!(bases.len(), 1, "{bases:?}\n{text}");
    assert_eq!(doc.bodies().len(), 1, "{text}");
    assert!(report.undo_steps_held <= 2, "{text}");
    assert_eq!(doc.undo_depth(), 1, "{text}");
}
