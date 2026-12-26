// SPDX-License-Identifier: MIT
//! An importer's commands as one undo step while they are made
//! (`Document::merge_undo_as_made`, mitcad#5976): the newest command can
//! still be taken back alone (mitcad#6475), as an importer takes back a
//! feature that failed; before, that undo took back the whole import.

use crate::Document;
use crate::ids::ComponentUid;
use crate::testing::MockKernel;
use crate::transform::Transform;

fn add(doc: &mut Document<MockKernel>) {
    doc.add_component(None, ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
}

fn placed(doc: &Document<MockKernel>) -> usize {
    doc.assembly().occurrences.len()
}

#[test]
fn the_newest_of_the_merged_commands_is_taken_back_alone() {
    let mut doc = Document::new(MockKernel::default());
    // The user's own step before the import.
    add(&mut doc);
    let depth = doc.undo_depth();
    doc.merge_undo_as_made(Some((depth, "Import")));
    for _ in 0..20 {
        add(&mut doc);
        assert!(doc.undo_depth() <= depth + 2);
    }
    assert_eq!(placed(&doc), 21);
    doc.undo();
    assert_eq!(placed(&doc), 20);
    // It goes on after it, and ends as one step.
    add(&mut doc);
    add(&mut doc);
    doc.merge_undo_as_made(None);
    assert_eq!(placed(&doc), 22);
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Import"));
    // The commands after it are steps of their own again.
    add(&mut doc);
    assert_eq!(doc.undo_depth(), depth + 2);
    doc.undo();
    doc.undo();
    assert_eq!(placed(&doc), 1);
    assert_eq!(doc.undo_depth(), depth);
}
