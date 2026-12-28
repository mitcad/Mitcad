// SPDX-License-Identifier: MIT
//! A feature that fails to change a sheet metal body blocks its sheet, and
//! so its Flat Pattern, whatever its type (mitcad#6463): the body keeps its
//! shape without the change, which a pattern given as valid would hide. The
//! features that change bodies in ways of their own, with the mock kernel.

use mitcad_model::features::{Brep, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, Transform};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

/// The kernel's operations the features here use: with a face that is not
/// on the body, each feature fails in one way or the other.
const OPERATIONS: [&str; 11] = [
    "cut",
    "join",
    "extrude",
    "transform",
    "primitive",
    "insertion_prism",
    "move_faces",
    "dogbone",
    "unstitch",
    "thicken",
    "wrap_body",
];

fn add_rules(doc: &mut Document<MockKernel>) -> FeatureUid {
    let rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    doc.add_feature(&def(rules), None).unwrap().uid
}

/// A flat sheet 40 x 20 x 1 and its profile.
fn add_sheet(doc: &mut Document<MockKernel>, rules: FeatureUid) -> (BodyUid, Value) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    let profile = json!({"sketch": sketch, "region": region});
    let face = json!({"type":"sheet_face","rules":rules,"profiles":[profile]});
    let uid = doc.add_feature(&def(face), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    (BodyUid::new(uid, 0), profile)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn status(doc: &Document<MockKernel>, body: BodyUid) -> Value {
    query(doc, json!({"query":"sheet_state","body":body}))["status"].clone()
}

fn fail_operations(doc: &Document<MockKernel>) {
    doc.kernel().fail.borrow_mut().extend(OPERATIONS);
}

#[test]
fn a_failed_change_of_any_type_blocks_the_sheets_it_changes_and_no_others() {
    let mut doc = Document::new(MockKernel::default());
    let rules = add_rules(&mut doc);
    let (a, profile) = add_sheet(&mut doc, rules);
    let (b, _) = add_sheet(&mut doc, rules);
    let (c, _) = add_sheet(&mut doc, rules);
    // A face and an edge of the third sheet: on neither of the others.
    let face = format!("{}:sheet_front(0)", c.feature);
    let back = format!("{}:sheet_back(0)", c.feature);
    let edge = format!("E{{{back}|{face}}}");
    let on_a = json!({"body": a, "face": face});
    let brep = serde_json::to_value(Brep::new(b"6 box".to_vec())).unwrap();
    fail_operations(&doc);
    let cases = [
        (
            json!({"type":"move_face","body":a,"faces":[face],
                   "transform":{"type":"translate_xyz","x":0,"y":0,"z":1}}),
            vec![a],
        ),
        (json!({"type":"dogbone","body":a,"faces":[face]}), vec![a]),
        (
            json!({"type":"kerf_cuts","body":a,"face":face,"from_face":back,"distance":5,
                   "radius":30,"angle":"90 deg","kerf_width":1,"min_thickness":0.2,
                   "kerfs_close":"glue_gap"}),
            vec![a],
        ),
        (
            json!({"type":"router_edge","body":a,"face":face,"edges":[edge],
                   "profile":"chamfer","diameter":30,"bearing":10,"depth":4}),
            vec![a],
        ),
        (
            json!({"type":"keep_pieces","body":a,"faces":[face]}),
            vec![a],
        ),
        (
            json!({"type":"thread_conversion","body":a,"faces":[face],"origin":[0,0,0],
                   "direction":[0,0,1],"length":9,"diameter":4.9,"groove_diameter":6}),
            vec![a],
        ),
        (
            json!({"type":"knurl","faces":[on_a],"form":"straight","pitch":1}),
            vec![a],
        ),
        (
            json!({"type":"wrap_body","bodies":[a, b],
                   "neutral":{"origin":[0,0,0],"normal":[0,0,1]},
                   "axis":{"origin":[0,0,-50],"direction":[0,1,0]}}),
            vec![a, b],
        ),
        // The margin takes the whole bed.
        (
            json!({"type":"split_for_bed","body":a,"bed_x":10,"bed_y":10,"margin":5}),
            vec![a],
        ),
        (json!({"type":"finger_joint","bodies":[a, b]}), vec![a, b]),
        (
            json!({"type":"t_nut_slot","body":a,"face":face,"mating_body":b,
                   "screw_diameter":3,"slot_length":12,"nut_width":5.5,"nut_thickness":2.4,
                   "nut_distance":6}),
            vec![a, b],
        ),
        (
            json!({"type":"cell_grid","profiles":[profile],"size":8,"web":2,"depth":4,
                   "targets":[a]}),
            vec![a],
        ),
        // Without targets the cells are cut from every body.
        (
            json!({"type":"cell_grid","profiles":[profile],"size":8,"web":2,"depth":4}),
            vec![a, b, c],
        ),
        (
            json!({"type":"living_hinge","profiles":[profile],"slit_length":8,"gap":2,
                   "pitch":1.5,"slit_width":0.2,"through_all":true,"targets":[a]}),
            vec![a],
        ),
        (
            json!({"type":"mortise_tenon","body":a,"face":face,"mortise_body":b,
                   "width":40,"thickness":8,"length":25}),
            vec![a, b],
        ),
        (
            json!({"type":"wood_joint","kind":"dado","body":a,"face":face,"other":b,
                   "depth":6}),
            vec![a, b],
        ),
        (
            json!({"type":"shaft_spline","body":a,"face":face,"standard":"iso_4156",
                   "module":2.5,"teeth":24}),
            vec![a],
        ),
        (
            json!({"type":"end_cap","face":on_a,"thickness":3,"direction":"inward"}),
            vec![a],
        ),
        // An outward cap is a plate beside the body.
        (
            json!({"type":"end_cap","face":on_a,"thickness":3}),
            Vec::new(),
        ),
        (
            json!({"type":"weld","kind":"groove","body":a,"other":b,"size":1}),
            vec![a, b],
        ),
        // Only a solid groove weld prepares its parts.
        (
            json!({"type":"weld","kind":"groove","body":a,"other":b,"size":1,
                   "bead":"cosmetic"}),
            Vec::new(),
        ),
        (
            json!({"type":"weld","kind":"fillet","body":a,"other":b,"size":1}),
            Vec::new(),
        ),
        (
            json!({"type":"panelize","body":a,"faces":[face],"thickness":3}),
            vec![a],
        ),
        // Plates too thick for the box.
        (
            json!({"type":"flat_pack","body":a,"thickness":0.6}),
            vec![a],
        ),
        (json!({"type":"unstitch","body":a,"faces":[face]}), vec![a]),
        (
            json!({"type":"thicken","bodies":[c],"thickness":2,"operation":"join",
                   "participants":[a]}),
            vec![a],
        ),
        (
            json!({"type":"base","bodies":[{"brep":brep}],"operation":"join",
                   "participants":[a]}),
            vec![a],
        ),
        (
            json!({"type":"base","bodies":[{"brep":brep}],"operation":"join"}),
            vec![a, b, c],
        ),
        // A raceway cut into the body.
        (
            json!({"type":"printable_bearing","size":"608","groove":on_a,
                   "operation":"new_body"}),
            vec![a],
        ),
    ];
    // Every case is tried, so that one run names each type that is wrong.
    let mut wrong = Vec::new();
    for (definition, blocked) in cases {
        let name = definition["type"].as_str().unwrap().to_owned();
        let added = match doc.add_feature(&def(definition), None) {
            Ok(added) => added.uid,
            Err(error) => {
                wrong.push(format!("{name}: refused: {error}"));
                continue;
            }
        };
        if !matches!(doc.status(added), Some(FeatureStatus::Failed(_))) {
            wrong.push(format!("{name}: not failed: {:?}", doc.status(added)));
        }
        for body in [a, b, c] {
            let expected = if blocked.contains(&body) {
                "blocked"
            } else {
                "valid"
            };
            let found = status(&doc, body);
            if found != expected {
                wrong.push(format!("{name}: {body} is {found}, not {expected}"));
            }
        }
        doc.undo();
        for body in [a, b, c] {
            assert_eq!(status(&doc, body), "valid", "{name} undone: {body}");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_failed_dogbone_blocks_the_flat_pattern_and_is_named_there() {
    let mut doc = Document::new(MockKernel::default());
    let rules = add_rules(&mut doc);
    let (body, _) = add_sheet(&mut doc, rules);
    doc.command(&json!({"cmd":"set_flat_pattern","body":body}).to_string())
        .unwrap();
    let flat = |doc: &Document<MockKernel>| query(doc, json!({"query":"flat_pattern","body":body}));
    assert_eq!(flat(&doc)["status"], "valid");
    fail_operations(&doc);
    let face = format!("{}:sheet_front(0)", body.feature);
    let dogbone = json!({"type":"dogbone","body":body,"faces":[face]});
    let failed = doc.add_feature(&def(dogbone), None).unwrap().uid;
    assert!(matches!(doc.status(failed), Some(FeatureStatus::Failed(_))));
    let blocked = flat(&doc);
    assert_eq!(blocked["status"], "blocked", "{blocked}");
    assert_eq!(
        blocked["diagnostics"][0],
        "this body's sheet metal is blocked: Dogbone1 failed on it"
    );
    // Suppressed, it is no failure any more.
    doc.set_suppressed(failed, true).unwrap();
    assert_eq!(flat(&doc)["status"], "valid");
}

#[test]
fn a_failed_pocket_insert_blocks_the_target_in_its_component() {
    let mut doc = Document::new(MockKernel::default());
    let rules = add_rules(&mut doc);
    let (other, _) = add_sheet(&mut doc, rules);
    let (holder, at) = doc
        .create_component(Some("Holder"), Transform::IDENTITY, true)
        .unwrap();
    let (target, _) = add_sheet(&mut doc, rules);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, part_at) = doc
        .create_component(
            Some("Part"),
            Transform::translation([200.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let block = json!({"type":"box","plane":"xy","corner":[0, 0],"length":4,"width":4,
                       "height":2,"operation":"new_body"});
    let part = doc.add_feature(&def(block), None).unwrap().uid;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    fail_operations(&doc);
    let insert = json!({
        "type": "pocket_insert",
        "context": {"component": "C0", "occurrence": ""},
        "target": {"component": holder, "occurrence": at.to_string(), "body": target},
        "target_axis": {"origin": [4.0, 5.0, 0.0], "direction": [0, 0, 1]},
        "target_face": {"body": target, "face": format!("{}:sheet_front(0)", target.feature)},
        "exit_face": {"body": target, "face": format!("{}:sheet_back(0)", target.feature)},
        "part_occurrence": part_at.to_string(),
        "part_face": {"body": BodyUid::new(part, 0), "face": format!("{part}:bottom")},
        "part_axis": "z",
    });
    let failed = doc.add_feature(&def(insert), None).unwrap().uid;
    assert!(matches!(doc.status(failed), Some(FeatureStatus::Failed(_))));
    assert_eq!(status(&doc, target), "blocked");
    assert_eq!(status(&doc, other), "valid");
    doc.undo();
    assert_eq!(status(&doc, target), "valid");
}
