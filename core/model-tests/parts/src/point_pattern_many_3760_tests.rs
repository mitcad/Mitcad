// SPDX-License-Identifier: MIT
//! A Pattern at Points of components with thousands of points
//! (mitcad#3760, the follow-up of mitcad#3721): its sync in the definition
//! and its evaluation find the copies by their sources and targets, so
//! that the occurrences their lookups read grow with the occurrences, not
//! with their square. The count is the assembly's operation counter
//! ([`Assembly::lookups`]): one for a lookup by uid the index answers,
//! every occurrence for a search of the whole list. Searched as before,
//! the sync read the list once per target and placed each new copy after
//! a search of the component's occurrences for its number (4 000 000 and
//! more for 2000 points).
//!
//! [`Assembly::lookups`]: mitcad_model::assembly::Assembly::lookups

use std::collections::BTreeSet;

use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, GeomRef};
use serde_json::{Value, json};

/// The points the copies stand at.
const POINTS: u32 = 2000;

/// How many occurrences the lookups may read per occurrence of the design
/// while the pattern is added or edited, and while the instances are
/// listed: a few reads each, far below the square (the bounds of the
/// component pattern's test, mitcad#3721).
const EVALUATION_READS: u64 = 200;
const INSTANCES_READS: u64 = 20;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn point(x: f64) -> Value {
    json!({"point":{"point":[x, 0.0, 0.0]}})
}

/// A Pattern at Points of `source` at x = 10, 20, … 10 × `points` mm, the
/// anchor at the origin, where the source stands.
fn row(source: OccurrenceUid, points: u32) -> Value {
    let targets: Vec<Value> = (1..=points).map(|k| point(10.0 * f64::from(k))).collect();
    json!({"type":"pattern_at_points",
        "objects":{"type":"components","occurrences":[source.to_string()]},
        "targets":targets,
        "anchor":point(0.0)})
}

/// The occurrences the design's lookups have read so far.
fn lookups(doc: &Document<MockKernel>) -> u64 {
    doc.assembly().lookups()
}

/// The x of every instance of `part`, sorted, in whole millimetres.
fn places(doc: &Document<MockKernel>, part: ComponentUid) -> Vec<i64> {
    let mut xs: Vec<i64> = doc
        .instances()
        .into_iter()
        .filter(|i| i.component == part)
        .map(|i| i.transform.translation[0].round() as i64)
        .collect();
    xs.sort_unstable();
    xs
}

#[test]
fn a_pattern_at_2000_points_reads_the_occurrences_a_few_times_each() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source) = doc
        .create_component(Some("Part"), Transform::IDENTITY, true)
        .unwrap();
    add(
        &mut doc,
        json!({"type":"box", "plane":"xy", "corner":[0.0, 0.0], "length":5.0,
            "width":5.0, "height":5.0, "operation":"new_body"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // The occurrences: the source and a copy at each point.
    let occurrences = POINTS as usize + 1;
    let n = u64::from(POINTS) + 1;

    // The copies placed in the definition and their placements worked out.
    let before = lookups(&doc);
    let pattern = add(&mut doc, row(source, POINTS));
    let evaluation = lookups(&doc) - before;
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    assert!(
        evaluation <= EVALUATION_READS * n,
        "adding the pattern read {evaluation} occurrences, more than {} for {n}",
        EVALUATION_READS * n
    );
    assert_eq!(doc.assembly().occurrences.len(), occurrences);

    // The instances: one per occurrence, 10 mm apart, each named by an
    // occurrence of its own.
    let before = lookups(&doc);
    let instances = doc.instances();
    let listing = lookups(&doc) - before;
    assert!(
        listing <= INSTANCES_READS * n,
        "listing the instances read {listing} occurrences, more than {} for {n}",
        INSTANCES_READS * n
    );
    let copies: Vec<_> = instances.iter().filter(|i| i.component == part).collect();
    assert_eq!(copies.len(), occurrences);
    let names: BTreeSet<&str> = copies.iter().map(|i| i.path_name.as_str()).collect();
    assert_eq!(names.len(), occurrences, "every copy has a name of its own");
    assert!(names.contains("Part:1") && names.contains("Part:2001"));
    let wanted: Vec<i64> = (0..=i64::from(POINTS)).map(|k| 10 * k).collect();
    assert_eq!(places(&doc, part), wanted);

    // The points past the first 1000 go: the copies at those kept keep
    // their occurrences, and the lookups again read each occurrence a few
    // times.
    let kept: BTreeSet<OccurrenceUid> = doc
        .assembly()
        .occurrences
        .iter()
        .filter(|o| {
            o.pattern
                .as_ref()
                .and_then(|p| p.target.as_ref())
                .is_some_and(|t| matches!(t.point, GeomRef::FixedPoint(p) if p[0] <= 10_000.0))
        })
        .map(|o| o.uid)
        .collect();
    assert_eq!(kept.len(), 1000);
    let before = lookups(&doc);
    doc.edit_feature(pattern, &def(row(source, 1000))).unwrap();
    let edit = lookups(&doc) - before;
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    assert!(
        edit <= EVALUATION_READS * n,
        "editing the pattern read {edit} occurrences, more than {} for {n}",
        EVALUATION_READS * n
    );
    let copies: BTreeSet<OccurrenceUid> = doc
        .assembly()
        .occurrences
        .iter()
        .filter(|o| o.pattern.is_some())
        .map(|o| o.uid)
        .collect();
    assert_eq!(copies, kept);
    let wanted: Vec<i64> = (0..=1000).map(|k| 10 * k).collect();
    assert_eq!(places(&doc, part), wanted);
    for uid in &kept {
        let found = doc.assembly().occurrence(*uid).map(|o| o.uid);
        assert_eq!(found, Some(*uid), "the index finds {uid} after the edit");
    }

    // Points added again: new copies, numbered on from those kept.
    let before = lookups(&doc);
    doc.edit_feature(pattern, &def(row(source, POINTS)))
        .unwrap();
    let edit = lookups(&doc) - before;
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    assert!(
        edit <= EVALUATION_READS * n,
        "adding the points again read {edit} occurrences, more than {} for {n}",
        EVALUATION_READS * n
    );
    assert_eq!(doc.assembly().occurrences.len(), occurrences);
    let wanted: Vec<i64> = (0..=i64::from(POINTS)).map(|k| 10 * k).collect();
    assert_eq!(places(&doc, part), wanted);
    let numbers: BTreeSet<u32> = doc
        .assembly()
        .occurrences
        .iter()
        .map(|o| o.number)
        .collect();
    assert_eq!(
        numbers.len(),
        occurrences,
        "every copy has a number of its own"
    );
}
