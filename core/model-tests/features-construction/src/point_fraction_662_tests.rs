// SPDX-License-Identifier: MIT
//! A construction point along a path in an inch document (mitcad#662): its
//! fraction of the path is a number without a unit, its physical distance
//! a length.

use serde_json::json;

use mitcad_model::expr::{LengthUnit, Unit};
use mitcad_model::test_support::{block, def};

#[test]
fn a_construction_point_s_fraction_is_unitless() {
    let mut b = block();
    b.doc.set_units(LengthUnit::Inch).unwrap();
    let path = json!({"type": "sketch_curve", "sketch": "F1", "curve": "c1"});
    let added = b
        .doc
        .add_feature(
            &def(json!({"type": "construction_point", "definition":
                {"type": "along_path", "path": path, "distance": 0.5}})),
            None,
        )
        .unwrap();
    let params = b.doc.parameters();
    let fraction = params
        .get(params.find(&added.parameters[0]).unwrap())
        .unwrap();
    assert!(fraction.unit().is_unitless());
    assert_eq!(fraction.expression(), "0.5");
    assert_eq!(fraction.comment(), "Point1 fraction");
    let created = b
        .doc
        .edit_feature(
            added.uid,
            &def(json!({"type": "construction_point", "definition":
                {"type": "along_path", "path": path, "distance": 25.4, "physical": true}})),
        )
        .unwrap();
    let params = b.doc.parameters();
    let length = params.get(params.find(&created[0]).unwrap()).unwrap();
    assert_eq!(length.unit(), Unit::IN);
    assert!((length.value() - 25.4).abs() < 1e-6, "{}", length.value());
}
