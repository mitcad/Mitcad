// SPDX-License-Identifier: MIT
//! A rounding that failed in the file, skipped without its definitions
//! evaluated (mitcad#5288): its operation in the file's history left every
//! body as it was, which no rounding does where it builds, so the kernel
//! is not asked for it (nor on the file's state exactly afterwards), and
//! the item is skipped as failed in the file as before. A rounding the
//! history shows changing its body is evaluated as before.

use super::*;
use crate::AcceptDeviations;
use std::sync::atomic::AtomicUsize;

/// How the file's history tells Fillet1's operation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InFile {
    /// It left every body as it was.
    Unchanged,
    /// It names the extrusion's operation: the history holds none of its own.
    Shared,
    /// It made a state of its own (here the block as it was, which the
    /// rounding does not give).
    Own,
}

/// The block, then Fillet1 rounding one of its edges, found by its names
/// in the file; the history's state after Fillet1 is the block. Imported
/// with `options`: the report and how many roundings the kernel was asked
/// for.
fn run(in_file: InFile, options: &Options) -> (DesignReport, usize) {
    let block_items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(TestKernel::default());
    import_design(
        &mut reference,
        &timeline_dump(block_items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference);
    let (a, b) = block[0].edges[0].clone();
    let p = edge_point(&a, &b);
    let names = json!([[{"tag": "3", "kind": 0, "ops": [301]}],
                       [{"tag": "4", "kind": 0, "ops": [301]}]]);
    let edge = json!({"kind": "edge", "length": 0.1,
        "mid_point": [p[0] / 10.0, p[1] / 10.0, p[2] / 10.0],
        "_f3d": {"found": "BREP.x.smbh before state 2", "recipe": "edge", "entities": names}});
    let set = json!({"radius": param("d5", "2 mm", 0.2, "mm"), "edges": [edge]});
    let mut items = block_items;
    items.push(
        json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
                      "detail": {"edgeSets": [set]}}),
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), block.clone(), block],
        items: HashMap::from([(1, 1), (2, if in_file == InFile::Shared { 1 } else { 2 })]),
        unchanged: if in_file == InFile::Unchanged {
            vec![2]
        } else {
            Vec::new()
        },
        shared: if in_file == InFile::Shared {
            vec![2]
        } else {
            Vec::new()
        },
        ..TestGeometry::default()
    };
    let kernel = TestKernel {
        edge_points: true,
        ..TestKernel::default()
    };
    let roundings = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&roundings);
    *kernel.on_call.borrow_mut() = Some((
        "fillet",
        Box::new(move |_: &MockKernel| {
            counted.fetch_add(1, Ordering::Relaxed);
        }),
    ));
    let mut doc = Document::new(kernel);
    let report = import_design(&mut doc, &timeline_dump(items), &mut geometry, options);
    (report, roundings.load(Ordering::Relaxed))
}

#[test]
fn a_rounding_that_left_every_body_as_it_was_is_skipped_unevaluated() {
    let (report, roundings) = run(InFile::Unchanged, &Options::default());
    let text = report.text();
    let fillet = &report.items[2];
    assert_eq!(fillet.outcome, Outcome::Skipped, "{text}");
    assert!(
        fillet
            .note
            .as_deref()
            .is_some_and(|n| n.starts_with("failed in the file")),
        "{text}"
    );
    // Neither evaluated nor tried again on the file's state exactly.
    assert_eq!(roundings, 0, "{text}");
    assert!(fillet.exact_retry.is_none(), "{text}");
    assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
}

#[test]
fn a_rounding_naming_an_earlier_operation_is_skipped_unevaluated() {
    let (report, roundings) = run(InFile::Shared, &Options::default());
    let text = report.text();
    let fillet = &report.items[2];
    assert_eq!(fillet.outcome, Outcome::Skipped, "{text}");
    assert!(
        fillet
            .note
            .as_deref()
            .is_some_and(|n| n.starts_with("failed in the file") && n.contains("none of its own")),
        "{text}"
    );
    assert_eq!(roundings, 0, "{text}");
}

#[test]
fn a_rounding_with_a_state_of_its_own_is_evaluated_as_before() {
    // The history does not say it failed: its definition is evaluated
    // (and gives a body the state does not have).
    let (report, roundings) = run(InFile::Own, &Options::default());
    let text = report.text();
    assert!(roundings > 0, "{text}");
    let note = report.items[2].note.as_deref().unwrap_or_default();
    assert!(!note.starts_with("failed in the file"), "{text}");
}

#[test]
fn where_deviating_results_are_kept_or_fallbacks_are_off_the_rounding_is_evaluated() {
    // A deviating result the user keeps is kept parametric where it builds;
    // without fallbacks the note is the definitions' error.
    let kept = Options {
        accept_deviations: AcceptDeviations::All,
        ..Options::default()
    };
    let (report, roundings) = run(InFile::Unchanged, &kept);
    assert!(roundings > 0, "{}", report.text());
    let no_fallback = Options {
        fallback: false,
        ..Options::default()
    };
    let (report, roundings) = run(InFile::Unchanged, &no_fallback);
    assert!(roundings > 0, "{}", report.text());
}
