// SPDX-License-Identifier: MIT
//! A joint BUILD placed a part with keeps BUILD's name `<part> on <target>`
//! (mitcad#2088) while joints are named after their type (mitcad#5485):
//! an edit of its kind with `follow_kind` does not rename it, and it still
//! follows its parts' names.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

const P30: &str = "Profile 30x30 B8";

fn joint_of(answer: &Value) -> FeatureUid {
    answer["joint"].as_str().unwrap().parse().unwrap()
}

fn joint_name(doc: &Document<MockKernel>, answer: &Value) -> String {
    doc.feature(joint_of(answer)).unwrap().name.clone()
}

#[test]
fn a_build_joint_keeps_its_name_when_its_kind_is_edited() {
    let mut doc = design();
    // A grounded upright 1000 long and a profile 500 long on its x+ slot.
    let t = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let tp = derived(&doc, component(&t));
    let arm = place(
        &mut doc,
        json!({"part": {"source": "S1"},
               "at": {"occurrence": t["occurrence"], "geometry": {"mount": format!("{tp}:mount(slot_x+_1)")},
                      "offset": 100.0},
               "length": 500}),
    );
    all_ok(&doc);
    let built = format!("{P30} L=500 on {P30} L=1000");
    assert_eq!(joint_name(&doc, &arm), built);

    // Its kind edited, asked to follow: BUILD's name is not a kind's name.
    let answer = query(&doc, json!({"query": "feature", "uid": arm["joint"]}));
    let mut def = answer["def"].clone();
    for key in ["position", "limits", "start"] {
        def.as_object_mut().unwrap().remove(key);
    }
    let kind = if def["kind"] == "rigid" {
        "revolute"
    } else {
        "rigid"
    };
    def["kind"] = json!(kind);
    // A slot joint is a slider; its slide fields are for sliders only.
    for key in ["slide_axis", "slide_direction", "slide_reverse"] {
        def.as_object_mut().unwrap().remove(key);
    }
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": arm["joint"], "def": def, "follow_kind": true}),
    )
    .unwrap();
    assert_eq!(joint_name(&doc, &arm), built);

    // It still follows the parts' names.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": t["component"], "length": 700}),
    )
    .unwrap();
    assert_eq!(
        joint_name(&doc, &arm),
        format!("{P30} L=500 on {P30} L=700")
    );
}
