// SPDX-License-Identifier: MIT
//! A pattern's run of cuts whose tools the kernel cannot unite
//! (mitcad#2756): two crossing coil cuts of a knurl repeated by a Circular
//! Pattern failed Identical and Optimized with the union's refusal; the
//! places are now cut one after another, as the run stands for.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// A 5 mm hole at (x, 10) cut through all the block, in a sketch of its
/// own (its circle c1).
fn hole(doc: &mut Document<MockKernel>, x: f64) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc.add_circle(sketch, [x, 10.0], &num(5.0)).unwrap().region;
    add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "through_all"}, "operation": "cut"}),
    )
}

fn faces(doc: &Document<MockKernel>) -> Vec<String> {
    let uid: BodyUid = "F2.b0".parse().unwrap();
    doc.body_shape(uid)
        .expect("the block")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_run_of_cuts_whose_tools_cannot_be_united_is_cut_place_by_place() {
    for compute in ["identical", "optimized"] {
        let mut b = block();
        let first = hole(&mut b.doc, 10.0);
        let second = hole(&mut b.doc, 20.0);
        let pattern = |compute: &str, distance: f64| {
            json!({"type": "rectangular_pattern",
                   "objects": {"type": "features", "features": [first, second]},
                   "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 2,
                                  "distance": distance},
                   "distance_type": "spacing", "compute": compute})
        };
        // As before: both holes' copies (one each, so nothing is united
        // per place) in one cut with their union as the tool.
        let cuts = b.doc.kernel().count("cut");
        let together = add(&mut b.doc, pattern(compute, 30.0));
        assert_eq!(
            b.doc.status(together),
            Some(&FeatureStatus::Ok),
            "{compute}"
        );
        assert_eq!(b.doc.kernel().count("cut") - cuts, 1, "{compute}");
        b.doc.undo();
        // The union refused: each hole's copy cut in turn, the block the
        // same holes, the pattern without an error. (Another spacing: the
        // same definition again would take the result computed above.)
        b.doc.kernel().fail.borrow_mut().insert("unite");
        let cuts = b.doc.kernel().count("cut");
        let apart = add(&mut b.doc, pattern(compute, 25.0));
        assert_eq!(b.doc.status(apart), Some(&FeatureStatus::Ok), "{compute}");
        assert_eq!(b.doc.kernel().count("cut") - cuts, 2, "{compute}");
        let names = faces(&b.doc);
        for name in [
            format!("{apart}:inst1({first}:side(c1))"),
            format!("{apart}:inst1({second}:side(c1))"),
        ] {
            assert!(names.contains(&name), "{compute}: {name} in {names:?}");
        }
    }
}

#[test]
fn a_run_of_cuts_whose_union_runs_out_of_memory_fails() {
    let mut b = block();
    let first = hole(&mut b.doc, 10.0);
    let second = hole(&mut b.doc, 20.0);
    b.doc.kernel().out_of_memory.borrow_mut().insert("unite");
    let pattern = add(
        &mut b.doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": [first, second]},
               "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 2,
                              "distance": 30},
               "distance_type": "spacing", "compute": "identical"}),
    );
    match b.doc.status(pattern) {
        Some(FeatureStatus::Failed(error)) => {
            assert!(format!("{error:?}").contains("out of memory"), "{error:?}");
        }
        other => panic!("expected the pattern to fail, got {other:?}"),
    }
}
