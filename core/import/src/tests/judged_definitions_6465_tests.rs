// SPDX-License-Identifier: MIT
//! Whichever way a definition that was built is taken for its history state,
//! the same is asked of it (mitcad#6465, `judging.rs` of the replay): an
//! approximate match taken again counts the bodies its join merged and not
//! the invalid bodies that were there before it, and
//! [`Options::validate`] holds for items without a state of their own and
//! for those with pending bodies too. (An extrusion's other profiles, for a
//! pattern's copies: `pattern_tests.rs`.)

use super::*;

/// The region of [`rectangle_sketch`]'s only profile.
const BLOCK: &str = "r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]}";

/// A kernel whose joins add 2000 mm³ (a quarter of what the block's prism
/// holds), so that a join's change is one the extrusion can make.
fn joining() -> MockKernel {
    MockKernel {
        join_adds: Some(2000.0),
        ..replay_kernel()
    }
}

/// A block and an extrusion of the same rectangle joined to it: the items,
/// and the file's bodies after each.
fn joined_block() -> (Vec<Value>, Vec<MockShape>, Vec<MockShape>) {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "JoinFeatureOperation", "d2"),
    ];
    let mut file = Document::new(joining());
    import_design(
        &mut file,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&file);
    add(
        &mut file,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": BLOCK}],
               "extent": {"type": "distance", "distance": "d2"}, "flip": false,
               "operation": "join"}),
    );
    let joined = shapes(&file);
    assert_eq!((block.len(), joined.len()), (1, 1));
    (items, block, joined)
}

fn outcomes(report: &DesignReport) -> Vec<Outcome> {
    report.items.iter().map(|i| i.outcome).collect()
}

/// A join whose result comes only within the tolerance of its state, which
/// keeps the block it merged beside the result, as the history does: held
/// while a closer definition is looked for, built again when there is none,
/// and matched without the block, which is no body of the design from then
/// on. (It was compared with the state and its two bodies then, and fell
/// back with its match in hand.)
#[test]
fn an_approximate_join_taken_again_leaves_out_the_body_it_merged() {
    let (items, block, joined) = joined_block();
    // Both joins: exact, taken as it matches, and approximate.
    for skew_joins in [false, true] {
        let after = [block.clone(), joined.clone()].concat();
        let mut geometry = TestGeometry {
            states: vec![Vec::new(), block.clone(), after],
            items: HashMap::from([(1, 1), (2, 2)]),
            // (The block is the same stored body in both states.)
            ids: true,
            ..TestGeometry::default()
        };
        let mut doc = Document::new(MockKernel {
            skew_joins,
            ..joining()
        });
        let report = import_design(
            &mut doc,
            &timeline_dump(items.clone()),
            &mut geometry,
            &Options::default(),
        );
        let text = report.text();
        assert_eq!(
            outcomes(&report),
            [Outcome::Partial, Outcome::Parametric, Outcome::Parametric],
            "approximate: {skew_joins}\n{text}"
        );
        assert_eq!(report.items[2].verified, Some(true), "{text}");
        // The result alone: the block stays in the history only.
        assert_eq!(doc.bodies().len(), 1, "{text}");
        assert_eq!(report.bodies.len(), 1, "{text}");
        assert!(report.extra_bodies.is_empty(), "{text}");
    }
}

/// An invalid body that was there before an item (the file's own, brought
/// in for an extrusion whose result is invalid) does not refuse the item's
/// approximate match when it is taken again: only what the item made or
/// changed is asked. (Every body was, the ones before it too.)
#[test]
fn an_approximate_match_taken_again_does_not_answer_for_bodies_before_it() {
    let items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let both = shapes(&reference(vec![extrusion_of(LARGE), extrusion_of(SMALL)]));
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), both[..1].to_vec(), both],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    // Every extrusion comes out 3e-4 larger than the file's; the first one's
    // body (the feature F2's prism) is invalid, the file's too.
    let mut doc = Document::new(MockKernel {
        skew: true,
        invalid: Some("prism(F2:"),
        ..replay_kernel()
    });
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options {
            validate: true,
            ..Options::default()
        },
    );
    let text = report.text();
    assert_eq!(
        outcomes(&report)[1..],
        [Outcome::Fallback, Outcome::Parametric],
        "{text}"
    );
    assert!(
        report.items[1]
            .note
            .as_deref()
            .is_some_and(|n| n.contains("checker finds")),
        "{text}"
    );
    assert_eq!(report.items[2].verified, Some(true), "{text}");
    assert_eq!(doc.bodies().len(), 2, "{text}");
}

/// An item the history names no state for finds its state among the next
/// ones; a definition that gives it with an invalid body is not taken
/// where the import asks for valid bodies.
#[test]
fn an_item_without_a_state_does_not_take_an_invalid_body() {
    let (items, block, joined) = joined_block();
    for validate in [false, true] {
        let mut geometry = TestGeometry {
            states: vec![Vec::new(), block.clone(), joined.clone()],
            items: HashMap::from([(1, 1)]),
            ..TestGeometry::default()
        };
        let mut doc = Document::new(MockKernel {
            invalid: Some("join("),
            ..joining()
        });
        let report = import_design(
            &mut doc,
            &timeline_dump(items.clone()),
            &mut geometry,
            &Options {
                validate,
                ..Options::default()
            },
        );
        let join = if validate {
            Outcome::Fallback
        } else {
            Outcome::Parametric
        };
        assert_eq!(
            outcomes(&report),
            [Outcome::Partial, Outcome::Parametric, join],
            "validated: {validate}\n{}",
            report.text()
        );
    }
}

/// An extrusion whose body is in one state with that of an item that could
/// not be replayed (a sweep): taken with the sweep's body as its fallback,
/// but not where its own body is invalid and the import asks for valid ones.
#[test]
fn an_item_with_pending_bodies_does_not_take_an_invalid_body() {
    let items = vec![
        two_rectangles(0),
        json!({"index": 1, "name": "Sweep1", "objectType": "SweepFeature"}),
        extrude(2, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut large = extrusion_of(LARGE);
    large["extent"]["distance"] = json!(5);
    let both = shapes(&reference(vec![large, extrusion_of(SMALL)]));
    for validate in [false, true] {
        let mut geometry = TestGeometry {
            states: vec![Vec::new(), both.clone()],
            ..TestGeometry::default()
        };
        let mut doc = Document::new(MockKernel {
            invalid: Some("prism("),
            ..replay_kernel()
        });
        let report = import_design(
            &mut doc,
            &timeline_dump(items.clone()),
            &mut geometry,
            &Options {
                validate,
                ..Options::default()
            },
        );
        let extrusion = if validate {
            Outcome::Fallback
        } else {
            Outcome::Parametric
        };
        let text = report.text();
        assert_eq!(
            outcomes(&report)[1..],
            [Outcome::Fallback, extrusion],
            "validated: {validate}\n{text}"
        );
        // The file's two bodies either way.
        assert_eq!(doc.bodies().len(), 2, "{text}");
    }
}
