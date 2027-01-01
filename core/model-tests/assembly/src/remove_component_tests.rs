// SPDX-License-Identifier: MIT
//! Remove Component (mitcad#8216) with the mock kernel: a step on the
//! timeline ends one placement of a component. What was made from the
//! component before goes on following it; the tree, the placed bodies, the
//! counts and the destinations leave the placement out from the step on, and
//! only from there.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::exchange::{ExportFormat, ExportOptions, ExportPlacement};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{BomView, Document};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

/// The area of a sketch with one rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Doc, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

#[track_caller]
fn run(doc: &mut Doc, value: Value) -> Value {
    let answer = command(doc, value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
    assert!(answer["failed_features"].is_null(), "{value}: {answer}");
    answer
}

fn query(doc: &Doc, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn components(doc: &Doc) -> Value {
    query(doc, json!({"query": "components"}))
}

/// The occurrence rows of the browser, each by its path of names.
fn rows(doc: &Doc) -> Vec<String> {
    fn add(level: &Value, out: &mut Vec<String>) {
        for row in level.as_array().unwrap() {
            out.push(row["path"].as_str().unwrap().to_owned());
            add(&row["children"], out);
        }
    }
    let mut out = Vec::new();
    add(&components(doc)["occurrences"], &mut out);
    out
}

/// The placed bodies: each by its occurrence path's name, with its box in
/// the design.
fn placed(doc: &Doc) -> Vec<(String, BodyUid, BoundingBox)> {
    doc.instances()
        .into_iter()
        .map(|i| {
            let shape = doc.body_shape(i.body).unwrap();
            let moved = doc
                .kernel()
                .transform_shape(shape, &i.transform, None)
                .unwrap();
            (i.path_name, i.body, moved.bounds.unwrap())
        })
        .collect()
}

/// A 10 x 10 block in the active component, as high as `height` says.
fn block(doc: &mut Doc, height: &str) -> BodyUid {
    let sketch = run(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    run(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 10, "height": 10}),
    );
    let made = run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": height},
               "operation": "new_body"}}),
    );
    BodyUid::new(made["uid"].as_str().unwrap().parse().unwrap(), 0)
}

/// Source at (100, 0, 0) with a block of the height `Height`, 5 mm, and
/// active, and an empty Target at (0, 50, 0). The body goes into Target,
/// with its history or alone.
fn moved_out(with_history: bool) -> (Doc, BodyUid) {
    let mut doc = Document::new(MockKernel::default());
    let (target, target_at) = doc
        .create_component(
            Some("Target"),
            Transform::translation([0.0, 50.0, 0.0]),
            false,
        )
        .unwrap();
    let (source, _) = doc
        .create_component(
            Some("Source"),
            Transform::translation([100.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let body = block(&mut doc, "Height = 5");
    let to = json!({"kind": "existing", "component": target, "occurrence": target_at});
    if with_history {
        run(
            &mut doc,
            json!({"cmd": "move_to_component", "component": source, "destination": to}),
        );
    } else {
        run(
            &mut doc,
            json!({"cmd": "transfer_bodies", "bodies": [body],
                   "destination": {"component": target, "occurrence": target_at}}),
        );
    }
    (doc, body)
}

#[test]
fn a_component_whose_bodies_moved_out_leaves_and_they_follow_its_features() {
    for with_history in [false, true] {
        let (mut doc, body) = moved_out(with_history);
        let before = placed(&doc);
        assert_eq!(rows(&doc), ["Target:1", "Source:1"], "{with_history}");
        run(
            &mut doc,
            json!({"cmd": "activate_component", "component": "Source"}),
        );
        let removed = run(
            &mut doc,
            json!({"cmd": "remove_component", "occurrence": "Source:1"}),
        );
        assert_eq!(removed["name"], "RemoveComponent1");
        assert_eq!(doc.undo_label(), Some("Remove Source:1"));
        assert_eq!(rows(&doc), ["Target:1"], "{with_history}");
        assert_eq!(placed(&doc), before, "{with_history}");
        // New features do not go into what the design no longer shows.
        assert_eq!(doc.assembly().active, ComponentUid::ROOT);
        assert!(
            command(
                &mut doc,
                json!({"cmd": "activate_component", "component": "Source"})
            )
            .unwrap_err()
            .contains("is removed at this point of the timeline")
        );
        // An earlier dimension reaches the body, and a later feature works
        // on it.
        run(
            &mut doc,
            json!({"cmd": "set_parameter", "name": "Height", "value": 8}),
        );
        let after = placed(&doc);
        assert_eq!(after.len(), 1, "{with_history}");
        assert_eq!(after[0].0, "Target:1", "{with_history}");
        assert!((after[0].2.max[2] - 8.0).abs() < 1e-9, "{after:?}");
        assert!((after[0].2.min[0] - 100.0).abs() < 1e-9, "{after:?}");
        run(
            &mut doc,
            json!({"cmd": "add_feature", "component": "Target",
                   "def": {"type": "move", "bodies": [body],
                           "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 7}}}),
        );
        assert!((placed(&doc)[0].2.min[2] - 7.0).abs() < 1e-9);
    }
}

#[test]
fn a_removal_holds_from_its_step_on_and_only_while_it_is_active() {
    let (mut doc, body) = moved_out(false);
    let tree = components(&doc)["occurrences"].clone();
    let step = doc.features().count();
    let removed = run(
        &mut doc,
        json!({"cmd": "remove_component", "occurrence": "Source:1"}),
    );
    let uid = removed["uid"].clone();
    let with = |doc: &Doc| components(doc)["occurrences"] == tree;
    assert!(!with(&doc));
    // The marker before the step and after it.
    doc.set_marker(step).unwrap();
    assert!(with(&doc));
    doc.set_marker(step + 1).unwrap();
    assert!(!with(&doc));
    // Suppressed, and not.
    for suppressed in [true, false] {
        run(
            &mut doc,
            json!({"cmd": "suppress_feature", "uid": uid, "suppressed": suppressed}),
        );
        assert_eq!(with(&doc), suppressed);
    }
    // Deleted, the deletion undone, and the removal itself.
    run(&mut doc, json!({"cmd": "delete_feature", "uid": uid}));
    assert!(with(&doc));
    doc.undo();
    assert!(!with(&doc));
    // Saved and opened again.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(rows(&opened), ["Target:1"]);
    assert_eq!(placed(&opened), placed(&doc));
    // Before the transfer the body is in the source, at the same place.
    opened.set_marker(step - 1).unwrap();
    assert_eq!(rows(&opened), ["Target:1", "Source:1"]);
    assert_eq!(opened.instances()[0].path_name, "Source:1");
    assert_eq!(opened.instances()[0].body, body);
    // Undo and Redo of the removal, after what followed it.
    let (mut doc, _) = moved_out(false);
    run(
        &mut doc,
        json!({"cmd": "remove_component", "occurrence": "Source:1"}),
    );
    doc.undo();
    assert!(with(&doc));
    doc.redo();
    assert!(!with(&doc));
}

/// Arm, a block with a Pin placed in it, placed twice.
fn two_arms() -> (Doc, BodyUid, [OccurrenceUid; 2], OccurrenceUid) {
    let mut doc = Document::new(MockKernel::default());
    let (arm, first) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, true)
        .unwrap();
    let body = block(&mut doc, "5");
    let (_, pin) = doc
        .create_component(Some("Pin"), Transform::translation([0.0, 0.0, 5.0]), true)
        .unwrap();
    assert_eq!(doc.assembly().occurrence(pin).unwrap().parent, arm);
    block(&mut doc, "3");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .copy_occurrence(first, Some(Transform::translation([40.0, 0.0, 0.0])))
        .unwrap();
    (doc, body, [first, second], pin)
}

/// The parts-only Bill of Materials: name and quantity.
fn parts(doc: &Doc) -> Vec<(String, usize)> {
    doc.bom_view(BomView::Parts)
        .rows
        .iter()
        .map(|row| (doc.assembly().name(row.component), row.quantity))
        .collect()
}

#[test]
fn removing_one_placement_leaves_the_other_with_all_that_is_in_it() {
    let (mut doc, body, [first, second], _) = two_arms();
    let all = placed(&doc);
    assert_eq!(all.len(), 4);
    let kept: Vec<_> = all
        .iter()
        .filter(|(path, _, _)| path.starts_with("Arm:2"))
        .cloned()
        .collect();
    run(
        &mut doc,
        json!({"cmd": "remove_component", "occurrence": first}),
    );
    assert_eq!(rows(&doc), ["Arm:2", "Arm:2/Pin:1"]);
    assert_eq!(placed(&doc), kept);
    assert_eq!(parts(&doc), [("Arm".to_owned(), 1), ("Pin".to_owned(), 1)]);
    // Hidden and shown, it stays out.
    for visible in [false, true] {
        doc.set_occurrence_visible(first, visible).unwrap();
        assert_eq!(placed(&doc), kept);
    }
    // Nothing is offered there, and the other placement takes new work.
    let places: Vec<_> = doc
        .transfer_destinations(&[body])
        .unwrap()
        .into_iter()
        .map(|d| d.occurrence)
        .collect();
    assert!(places.iter().all(|path| path.first() != Some(&first)));
    assert!(places.contains(&vec![second]));
    let again = command(
        &mut doc,
        json!({"cmd": "remove_component", "occurrence": first}),
    )
    .unwrap_err();
    assert!(again.contains("Arm:1 is removed already"), "{again}");
    // The other one removed too, beside a block of the root: what takes the
    // whole design leaves the Arm's and the Pin's bodies out, and does not
    // take them at their own coordinates.
    let own = block(&mut doc, "2");
    doc.kernel().physical.set(true);
    // Each measured placement: its occurrence, its body and its center.
    let measured = |doc: &Doc| -> Vec<(String, Value, Value)> {
        let mut rows: Vec<_> = query(doc, json!({"query": "properties"}))["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["occurrence"].as_str().unwrap_or_default().to_owned(),
                    row["uid"].clone(),
                    row["center_of_mass"].clone(),
                )
            })
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows
    };
    // The kept placements where they stand, and the root's block.
    let mut standing = placed(&doc);
    standing.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(standing.len(), kept.len() + 1);
    assert!(kept.iter().all(|one| standing.contains(one)));
    let expected: Vec<_> = standing
        .iter()
        .map(|(path, uid, at)| {
            let center: [f64; 3] = std::array::from_fn(|i| (at.min[i] + at.max[i]) / 2.0);
            (path.clone(), json!(uid), json!(center))
        })
        .collect();
    assert_eq!(measured(&doc), expected);
    let of_the_root = expected[0].clone();
    assert_eq!(of_the_root.1, json!(own));
    run(
        &mut doc,
        json!({"cmd": "remove_component", "occurrence": second}),
    );
    assert_eq!(measured(&doc), [of_the_root]);
    let plates = query(&doc, json!({"query": "print_plates"}));
    let to_print: Vec<_> = plates["unplaced"].as_array().unwrap().iter().collect();
    assert_eq!(to_print.len(), 1, "{plates}");
    assert_eq!(to_print[0]["body"], json!(own));
    let written = doc
        .export_bodies(
            "/out/arms.step",
            &[],
            &ExportOptions::new(ExportFormat::Step),
            &BTreeMap::new(),
            &ExportPlacement::default(),
        )
        .unwrap();
    assert_eq!(written.bodies, [own]);
    // Asked for by name, a body is still measured.
    let named = query(&doc, json!({"query": "properties", "bodies": [body]}));
    assert_eq!(named["bodies"][0]["uid"], json!(body));
}

#[test]
fn a_part_removed_in_one_placement_of_its_parent_stays_in_the_others() {
    let (mut doc, _, [first, second], pin) = two_arms();
    // The occurrence alone does not say which of the two is meant.
    let which = command(
        &mut doc,
        json!({"cmd": "remove_component", "occurrence": pin}),
    )
    .unwrap_err();
    assert!(which.contains("is placed 2 times"), "{which}");
    run(
        &mut doc,
        json!({"cmd": "remove_component", "occurrence": format!("{first}/{pin}")}),
    );
    assert_eq!(rows(&doc), ["Arm:1", "Arm:2", "Arm:2/Pin:1"]);
    let paths: Vec<_> = doc.instances().into_iter().map(|i| i.path).collect();
    assert_eq!(paths, [vec![first], vec![second], vec![second, pin]]);
    // The two arms weigh differently: a row of its own each.
    assert_eq!(
        parts(&doc),
        [
            ("Arm".to_owned(), 1),
            ("Arm".to_owned(), 1),
            ("Pin".to_owned(), 1)
        ]
    );
}
