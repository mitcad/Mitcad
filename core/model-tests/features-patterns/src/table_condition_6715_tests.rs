// SPDX-License-Identifier: MIT
//! A table pattern whose feature's suppression condition reads another table
//! than the pattern's own follows a changed cell of it (mitcad#6715), with
//! the mock kernel: the tray of `table_pattern_rows_tests`, whose scoop is
//! left out of the compartments narrower than the table Limits says. The
//! design's own compartment (60 mm) is wide enough before and after, so that
//! only the rows tell the difference.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{def, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::{Document, FeatureStatus};

use crate::table_pattern_rows_tests::{
    assert_pockets, command, compartments, copy, scooped, status, three, tray,
};

/// `set_table` of a table of one length, in its column `Value`.
fn table(name: &str, mm: f64) -> Value {
    json!({"cmd": "set_table", "name": name, "table": {
        "columns": [{"name": "Value", "unit": "mm"}], "rows": [[mm]]}})
}

/// The tray with compartments of 60, 40 and 80 mm, and scoops only in those
/// of at least 50 mm (the table Limits); the table Spare nothing reads.
fn limited_tray() -> (Document<MockKernel>, FeatureUid, FeatureUid) {
    let (mut doc, scoop, pattern) = tray(compartments("", three()));
    command(&mut doc, table("Limits", 50.0));
    command(&mut doc, table("Spare", 1.0));
    doc.bind_suppressed(scoop, "Pocket_W < INDEX(Limits.Value; 1)")
        .unwrap();
    (doc, scoop, pattern)
}

/// The rows with a scoop are `rows`; every row has its pocket, the original
/// its scoop, and nothing warns.
fn assert_scoops(doc: &Document<MockKernel>, scoop: FeatureUid, pattern: FeatureUid, rows: &[u32]) {
    assert_eq!(status(doc, scoop), FeatureStatus::Ok);
    assert_eq!(status(doc, pattern), FeatureStatus::Ok);
    let warnings = doc.warnings(pattern);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_pockets(doc, pattern);
    assert_eq!(scooped(doc, scoop, pattern), rows);
}

#[test]
fn the_rows_follow_a_changed_cell_of_the_table_a_condition_reads() {
    let (mut doc, scoop, pattern) = limited_tray();
    assert_scoops(&doc, scoop, pattern, &[1, 3]);
    let before = doc.to_json();
    let depth = doc.undo_depth();

    // 40 mm is wide enough now: the second row gets its scoop, in the step
    // of the table's edit.
    command(&mut doc, table("Limits", 30.0));
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Edit Table Limits"));
    assert!(doc.stats().evaluated.contains(&pattern));
    assert_scoops(&doc, scoop, pattern, &[1, 2, 3]);

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_scoops(&doc, scoop, pattern, &[1, 3]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_scoops(&doc, scoop, pattern, &[1, 2, 3]);

    // The same by an import of the table's CSV.
    command(
        &mut doc,
        json!({"cmd": "import_table_csv", "name": "Limits", "csv": "Value [mm]\n50\n"}),
    );
    assert_eq!(doc.undo_depth(), depth + 2);
    assert_eq!(doc.undo_label(), Some("Import Table Limits"));
    assert_scoops(&doc, scoop, pattern, &[1, 3]);

    // The condition follows the table's new name, and so do the rows.
    doc.rename_table("Limits", "Widths").unwrap();
    assert_scoops(&doc, scoop, pattern, &[1, 3]);
    command(&mut doc, table("Widths", 30.0));
    assert_scoops(&doc, scoop, pattern, &[1, 2, 3]);
}

#[test]
fn a_cell_of_a_table_no_condition_reads_leaves_the_pattern_as_it_is() {
    let (mut doc, scoop, pattern) = limited_tray();
    // A fillet on the third row's scoop, as round as the table Rounds says.
    command(&mut doc, table("Rounds", 1.0));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Corner_R", "unit": "mm",
               "expression": "INDEX(Rounds.Value; 1)"}),
    );
    let corner = EdgeName::new(
        copy(pattern, 3, side(scoop, 1, 3)),
        copy(pattern, 3, side(scoop, 1, 0)),
    );
    let fillet = doc
        .add_feature(
            &def(json!({"type": "fillet", "body": "F2.b0", "edges": [corner],
                        "radius": "Corner_R"})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(status(&doc, fillet), FeatureStatus::Ok);

    // A table nothing reads: nothing is recomputed.
    let recomputes = doc.recompute_count();
    let versions = doc.versions();
    command(&mut doc, table("Spare", 5.0));
    assert_eq!(doc.undo_label(), Some("Edit Table Spare"));
    assert_eq!(doc.recompute_count(), recomputes);
    assert_eq!(doc.versions(), versions);

    // One that only the fillet's radius reads: the fillet is made again,
    // the pattern is not.
    command(&mut doc, table("Rounds", 2.0));
    assert!(doc.recompute_count() > recomputes);
    let evaluated = doc.stats().evaluated;
    assert!(evaluated.contains(&fillet), "{evaluated:?}");
    assert!(!evaluated.contains(&pattern), "{evaluated:?}");
    assert_scoops(&doc, scoop, pattern, &[1, 3]);
}
