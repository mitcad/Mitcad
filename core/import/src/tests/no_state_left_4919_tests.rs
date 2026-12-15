// SPDX-License-Identifier: MIT
//! Past the history's last state, an item after one that fell back
//! (mitcad#4919): no state is left that its definitions' results could be
//! checked against, so none is tried, and it falls back at once with the
//! items pending. Before, each such item evaluated definitions for its whole
//! time (a minute) and then fell back the same: three to five such items
//! put `.sldprt` parts with an imported body over their time limit.

use super::*;

/// The block, a fillet the decoder gives no edges of, then a join. The
/// history's last state is the block (as a `.sldprt` part's imported body):
/// the fillet after it cannot be replayed and is pending, and the join after
/// the fillet has no state left to be checked against.
fn run(states_may_end: bool) -> DesignReport {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        fillet_item(2),
        extrude(3, 0, "JoinFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(TestKernel::default());
    import_design(
        &mut reference,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference);
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), block],
        items: HashMap::from([(1, 1)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(TestKernel::default());
    let options = Options {
        states_may_end,
        ..Options::default()
    };
    import_design(&mut doc, &timeline_dump(items), &mut geometry, &options)
}

#[test]
fn after_a_fallback_past_the_last_state_an_item_is_not_tried() {
    let report = run(true);
    // The extrusion that made the block matched its state.
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(report.items[1].verified, Some(true), "{}", report.text());
    // The fillet, past the last state, keeps its own reason.
    assert_ne!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let fillet = report.items[2].note.clone().unwrap_or_default();
    assert!(!fillet.contains(NO_STATE_LEFT), "{}", report.text());
    // The join after it is not tried: it says why, in words, and no
    // definition's error or the item's time stands in for the reason.
    let join = &report.items[3];
    assert_ne!(join.outcome, Outcome::Parametric, "{}", report.text());
    let note = join.note.clone().unwrap_or_default();
    assert!(note.contains(NO_STATE_LEFT), "{}", report.text());
    assert!(!note.contains(NOT_IN_HISTORY), "{}", report.text());
    assert!(!note.contains(OUT_OF_TIME), "{}", report.text());
    assert!(!note.contains("gave up after"), "{}", report.text());
}

/// Where the history's states do not end before the timeline (the `.f3d`
/// import), an item after the last state is tried as before.
#[test]
fn where_the_states_do_not_end_the_item_is_tried_as_before() {
    let report = run(false);
    let join = &report.items[3];
    assert_ne!(join.outcome, Outcome::Parametric, "{}", report.text());
    let note = join.note.clone().unwrap_or_default();
    assert!(!note.contains(NO_STATE_LEFT), "{}", report.text());
}
