// SPDX-License-Identifier: MIT
//! A component pattern with thousands of occurrences (mitcad#3721): its
//! evaluation and [`Document::instances`] find the occurrences through
//! the assembly's indexes, so that the occurrences their lookups read grow
//! with the occurrences, not with their square. The count is the
//! assembly's operation counter ([`Assembly::lookups`]): one for a lookup
//! by uid the index answers, every occurrence for a search of the whole
//! list. Searched as before, the walk of `instances()` read every
//! occurrence for each occurrence placed (4 000 000 for 2000), and the
//! placements of the copies each searched the list for its occurrence
//! (2 000 000 and more).
//!
//! [`Assembly::lookups`]: mitcad_model::assembly::Assembly::lookups

use std::collections::BTreeSet;

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use serde_json::{Value, json};

/// The occurrences of the pattern: the source and its copies.
const OCCURRENCES: u32 = 2000;

/// How many occurrences the lookups may read per occurrence of the design
/// while a feature is added or edited, and while the instances are listed:
/// a few reads each, far below the square.
const EVALUATION_READS: u64 = 200;
const INSTANCES_READS: u64 = 20;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

/// A Rectangular Pattern of `source` along x: `quantity` occurrences
/// 10 mm apart, the source the first.
fn row(source: OccurrenceUid, quantity: u32) -> Value {
    json!({"type":"rectangular_pattern",
        "objects":{"type":"components","occurrences":[source.to_string()]},
        "direction1":{"axis":"x","quantity":quantity,
            "distance":10.0 * f64::from(quantity - 1)},
        "distance_type":"extent"})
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

/// Each body is listed among the bodies of the component it belongs to,
/// and of no other (the result's index of the bodies by component).
fn assert_bodies_by_component(doc: &Document<MockKernel>, components: &[ComponentUid]) {
    for c in components {
        let listed: BTreeSet<BodyUid> = doc.component_bodies(*c).into_iter().collect();
        let owned: BTreeSet<BodyUid> = doc
            .bodies()
            .iter()
            .map(|b| b.uid)
            .filter(|b| doc.body_component(*b) == Some(*c))
            .collect();
        assert_eq!(listed, owned, "{c}");
    }
}

#[test]
fn a_component_pattern_of_2000_occurrences_reads_them_a_few_times_each() {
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
    let n = u64::from(OCCURRENCES);

    // The evaluation: the copies placed in the definition and their
    // placements worked out.
    let before = lookups(&doc);
    let pattern = add(&mut doc, row(source, OCCURRENCES));
    let evaluation = lookups(&doc) - before;
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    assert!(
        evaluation <= EVALUATION_READS * n,
        "adding the pattern read {evaluation} occurrences, more than {} for {n}",
        EVALUATION_READS * n
    );
    assert_eq!(doc.assembly().occurrences.len(), OCCURRENCES as usize);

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
    assert_eq!(copies.len(), OCCURRENCES as usize);
    let names: BTreeSet<&str> = copies.iter().map(|i| i.path_name.as_str()).collect();
    assert_eq!(
        names.len(),
        OCCURRENCES as usize,
        "every copy has a name of its own"
    );
    assert!(names.contains("Part:1") && names.contains("Part:2000"));
    let wanted: Vec<i64> = (0..i64::from(OCCURRENCES)).map(|k| 10 * k).collect();
    assert_eq!(places(&doc, part), wanted);
    assert_bodies_by_component(&doc, &[ComponentUid::ROOT, part]);

    // Half the copies go: those kept keep their occurrences, and the
    // lookups again read each occurrence a few times.
    let kept: BTreeSet<OccurrenceUid> = doc
        .assembly()
        .occurrences
        .iter()
        .filter(|o| {
            o.pattern
                .as_ref()
                .and_then(|p| p.step)
                .is_some_and(|step| step[0] < 1000)
        })
        .map(|o| o.uid)
        .collect();
    assert_eq!(kept.len(), 999);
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
    let wanted: Vec<i64> = (0..1000).map(|k| 10 * k).collect();
    assert_eq!(places(&doc, part), wanted);
    for uid in &kept {
        let found = doc.assembly().occurrence(*uid).map(|o| o.uid);
        assert_eq!(found, Some(*uid), "the index finds {uid} after the edit");
    }
    assert_bodies_by_component(&doc, &[ComponentUid::ROOT, part]);
}
