// SPDX-License-Identifier: MIT
//! The flat patterns a file keeps in assets of their own (mitcad#4318):
//! each sheet-metal component's developed blank with a history of its own.
//! They are no bodies of the design: the stored geometry leaves them out
//! of its states and final bodies, and the report counts them.

use super::*;

/// No history; the block is the stored design's one body; four flat
/// patterns beside it.
struct WithFlatPatterns;

impl StoredGeometry<MockShape> for WithFlatPatterns {
    fn state_count(&mut self) -> usize {
        0
    }
    fn state(&mut self, index: usize) -> Result<Vec<StoredBody<MockShape>>, String> {
        Err(format!("there is no history state {index}"))
    }
    fn final_bodies(&mut self) -> Result<Vec<StoredBody<MockShape>>, String> {
        Ok(Vec::new())
    }
    fn flat_patterns(&mut self) -> usize {
        4
    }
}

/// The block design replays as before; the report says how many flat
/// patterns the file keeps (in its history part, with the states), and a
/// design without any says nothing of them.
#[test]
fn the_flat_patterns_are_counted_and_kept_out_of_the_bodies() {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &timeline_dump(items.clone()),
        &mut WithFlatPatterns,
        &Options::default(),
    );
    let text = report.text();
    assert_eq!(report.history.flat_patterns, 4, "{text}");
    assert!(
        report.items.iter().all(|i| i.outcome != Outcome::Fallback),
        "{text}"
    );
    assert_eq!(doc.bodies().len(), 1, "{text}");
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["history"]["flat_patterns"], 4, "{text}");
    // Without flat patterns the report has no such entry.
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let json = serde_json::to_value(&report).unwrap();
    assert!(json["history"].get("flat_patterns").is_none(), "{json}");
}
