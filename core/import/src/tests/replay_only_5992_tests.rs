// SPDX-License-Identifier: MIT
//! Only some timeline items replayed (mitcad#5992, `Options::replay_only`):
//! the modelling items outside the ranges take the file's bodies without
//! being tried, those in a row as one base feature, and an item replayed
//! after them starts from the file's state before it. For tests that check
//! some items of a long timeline.

use super::*;

/// The design's extrusions, each a body of its own: items 1 to 4.
const BODIES: i64 = 4;

/// A sketch, then four blocks extruded from it, and the file's states: the
/// bodies after each block. The bodies after item `base_after` are made on
/// that item's stored bodies in a base feature, as the replay has them
/// there after items left out (the test kernel tells a body by how it was
/// made).
fn design(base_after: Option<i64>) -> (Vec<Value>, TestGeometry) {
    let mut items = vec![rectangle_sketch(0)];
    items.extend((1..=BODIES).map(|i| extrude(i, 0, "NewBodyFeatureOperation", "d2")));
    // The sketch alone; the bodies are added to it.
    let sketched = || {
        let mut doc = Document::new(TestKernel::default());
        import_design(
            &mut doc,
            &timeline_dump(items[..1].to_vec()),
            &mut NoGeometry,
            &Options::default(),
        );
        doc
    };
    let mut reference = sketched();
    let mut states: Vec<Vec<MockShape>> = vec![Vec::new()];
    for item in 1..=BODIES {
        if base_after == Some(item - 1) {
            let stored = states[states.len() - 1].iter();
            let bodies = stored
                .map(|shape| ImportBody {
                    name: None,
                    color: None,
                    shape: shape.clone(),
                    face_colors: Vec::new(),
                })
                .collect();
            reference = sketched();
            reference.add_base_feature(BaseInput::new(bodies)).unwrap();
        }
        let region = "r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]}";
        add(
            &mut reference,
            json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
                   "extent": {"type": "distance", "distance": 10.0}, "flip": false,
                   "operation": "new_body"}),
        );
        states.push(shapes(&reference));
    }
    let geometry = TestGeometry {
        states,
        items: (1..=BODIES).map(|i| (i, i as usize)).collect(),
        ..TestGeometry::default()
    };
    (items, geometry)
}

fn run(
    replay_only: Option<Vec<(i64, i64)>>,
    base_after: Option<i64>,
) -> (DesignReport, Document<TestKernel>) {
    let (items, mut geometry) = design(base_after);
    let mut doc = Document::new(TestKernel::default());
    let options = Options {
        replay_only,
        ..Options::default()
    };
    let report = import_design(&mut doc, &timeline_dump(items), &mut geometry, &options);
    (report, doc)
}

fn note(report: &DesignReport, i: usize) -> String {
    report.items[i].note.clone().unwrap_or_default()
}

fn base_features(doc: &Document<TestKernel>) -> usize {
    doc.features()
        .filter(|f| matches!(f.def, FeatureDef::Base(_)))
        .count()
}

const WARNING: &str = "only the timeline items asked for were replayed";

#[test]
fn the_items_left_out_before_an_item_replayed_come_in_as_one_base_feature() {
    let (report, doc) = run(Some(vec![(3, 4)]), Some(2));
    // The first two blocks are not tried, and say why.
    for i in [1, 2] {
        assert_eq!(
            report.items[i].outcome,
            Outcome::Fallback,
            "{}",
            report.text()
        );
        assert!(note(&report, i).contains(LEFT_OUT), "{}", report.text());
    }
    // The two blocks after them are replayed from the file's state before
    // them, and give their own states.
    for i in [3, 4] {
        assert_eq!(
            report.items[i].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
        assert_eq!(report.items[i].verified, Some(true), "{}", report.text());
    }
    assert_eq!(base_features(&doc), 1, "{}", report.text());
    assert_eq!(doc.bodies().len(), 4, "{}", report.text());
    assert!(
        report.warnings.iter().any(|w| w.contains(WARNING)),
        "{}",
        report.text()
    );
    // It is no stop.
    assert_eq!(report.stopped, None);
}

#[test]
fn the_items_left_out_at_the_end_take_the_files_last_state() {
    let (report, doc) = run(Some(vec![(0, 2)]), None);
    let outcomes: Vec<_> = report.items[1..].iter().map(|i| i.outcome).collect();
    assert_eq!(
        outcomes,
        [
            Outcome::Parametric,
            Outcome::Parametric,
            Outcome::Fallback,
            Outcome::Fallback
        ],
        "{}",
        report.text()
    );
    assert!(note(&report, 4).contains(LEFT_OUT), "{}", report.text());
    assert_eq!(base_features(&doc), 1, "{}", report.text());
    assert_eq!(doc.bodies().len(), 4, "{}", report.text());
}

#[test]
fn without_ranges_every_item_is_replayed() {
    let (report, doc) = run(None, None);
    assert!(
        report.items[1..]
            .iter()
            .all(|i| i.outcome == Outcome::Parametric),
        "{}",
        report.text()
    );
    assert_eq!(base_features(&doc), 0, "{}", report.text());
    assert!(
        !report.warnings.iter().any(|w| w.contains(WARNING)),
        "{}",
        report.text()
    );
}
