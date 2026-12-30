// SPDX-License-Identifier: MIT
//! A loft's Tangent Edges (mitcad#2162) in documents with the mock kernel:
//! `merge` reaches the kernel. The geometry of a merged side is checked in
//! `geometry.loft_tangent_edges` and `cli.f3_loft_tangent_edges`.

use serde_json::{Value, json};

use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// The specs of the lofts the kernel was asked for.
fn loft_specs(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|spec| spec.starts_with("loft ") || spec.starts_with("loft_sheet("))
        .cloned()
        .collect()
}

/// The block's top face to a circle on a sketch of its own (F3), the
/// loft's own fields added.
fn loft(extra: Value) -> Value {
    let mut value = json!({"type": "loft", "sections": [
        {"type": "profile", "sketch": "F3", "region": "r{c1}"},
        {"type": "profile", "sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
        "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn with_circle() -> Document<MockKernel> {
    let mut b = block();
    command(&mut b.doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut b.doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 10}),
    );
    b.doc
}

#[test]
fn merge_reaches_the_kernel_and_keep_is_the_field_left_out() {
    let mut doc = with_circle();
    let merged = doc
        .add_feature(&def(loft(json!({"tangent_edges": "merge"}))), None)
        .unwrap()
        .uid;
    assert_eq!(doc.status(merged), Some(&FeatureStatus::Ok));
    let specs = loft_specs(&doc);
    assert!(
        specs.last().unwrap().ends_with(" tangent_edges merge"),
        "{specs:?}"
    );
    // Without the field, and with `keep`: as before, the field left out of
    // the definition.
    for extra in [json!({}), json!({"tangent_edges": "keep"})] {
        let uid = doc.add_feature(&def(loft(extra)), None).unwrap().uid;
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        let specs = loft_specs(&doc);
        assert!(
            !specs.last().unwrap().contains("tangent_edges"),
            "{specs:?}"
        );
        let answer = query(&doc, json!({"query": "feature", "uid": uid.to_string()}));
        assert!(answer["def"].get("tangent_edges").is_none(), "{answer}");
    }
    let answer = query(&doc, json!({"query": "feature", "uid": merged.to_string()}));
    assert_eq!(answer["def"]["tangent_edges"], "merge", "{answer}");
    // Anything else is refused.
    let refused = json!({"cmd": "add_feature", "def": loft(json!({"tangent_edges": "smooth"}))});
    assert!(doc.command(&refused.to_string()).is_err());
}
