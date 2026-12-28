// SPDX-License-Identifier: MIT
//! A wing copied together with its Wing Structure (mitcad#7391,
//! `docs/wings.md`), with the mock kernel: pasted with a body of the
//! structure it is only a reference, so that the mass and the parts list
//! count the structure alone; pasted alone, or with bodies that are not its
//! structure's, it is a body as any other. Both after saving and opening,
//! undo and redo, when the pasted bodies are copied once more, and from a
//! linked design, where the wing of one placement does not stand for the
//! structure of another. A copy kept from before the mark has none.
//!
//! The copies that Mirror, a pattern, Move/Copy with Copy and Derive make go
//! by the same rule, instance by instance, and so does Paste New of a
//! component that is pasted as its bodies.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const WING: &str = "Outer Wing";
const SPAR: &str = "Main Spar";
const SOURCE: &str = "wing.mitcad";

#[track_caller]
fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

#[track_caller]
fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn set_up(doc: &Document<MockKernel>) {
    doc.kernel().stitch_closes.set(true);
    doc.kernel().physical.set(true);
}

fn empty() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    set_up(&doc);
    doc
}

fn reopened(saved: &str) -> Document<MockKernel> {
    let mut opened = Document::from_json(saved, MockKernel::default()).unwrap();
    set_up(&opened);
    opened.recompute();
    opened
}

/// The wing F1, its structure F2 of a rib at each end and a rod, and a cube
/// F3 beside them.
#[track_caller]
fn built() -> Document<MockKernel> {
    let mut doc = empty();
    for def in [
        json!({"type": "wing", "plane": "xy", "root_chord": "200 mm",
               "root_profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
                                "camber_position_ratio": "40 %", "thickness_ratio": "12 %"},
               "sections": [{"id": "p1", "span": "600 mm", "chord": "200 mm"}],
               "operation": "new_body"}),
        json!({"type": "wing_structure", "source": "F1",
               "ribs": [{"id": "r1", "distribution": {"type": "count", "count": 2},
                         "thickness": "2 mm", "material": "wood_balsa"}],
               "spars": [{"id": "s1", "name": SPAR,
                          "section": {"type": "rod", "diameter": "6 mm"},
                          "start": {"panel": "p1", "at_ratio": "0 %", "chord_ratio": "30 %"},
                          "end": {"panel": "p1", "at_ratio": "100 %", "chord_ratio": "30 %"},
                          "clearance": "0.1 mm", "material": "carbon_fiber"}]}),
        json!({"type": "box", "plane": "xy", "corner": [300, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}),
    ] {
        let added = command(&mut doc, json!({"cmd": "add_feature", "def": def}));
        let made = query(&doc, json!({"query": "feature", "uid": added["uid"]}));
        assert_eq!(made["status"], "ok", "{made}");
    }
    doc.rename_body("F1.b0".parse().unwrap(), WING).unwrap();
    doc.rename_body("F3.b0".parse().unwrap(), "Cube").unwrap();
    doc
}

/// The bodies of these names, each where it is first placed within the
/// occurrence `within` (empty: anywhere), as text on a clipboard and read
/// again.
#[track_caller]
fn copied(doc: &Document<MockKernel>, names: &[(&str, &str)]) -> Value {
    let placed = query(doc, json!({"query": "instances"}));
    let bodies: Vec<Value> = names
        .iter()
        .map(|(name, within)| {
            let row = placed
                .as_array()
                .unwrap()
                .iter()
                .find(|row| {
                    row["name"] == *name && (within.is_empty() || row["path"][0] == *within)
                })
                .unwrap_or_else(|| panic!("no {name}: {placed}"));
            let path: Vec<&str> = row["path"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            json!({"body": row["body"], "occurrence": path.join("/")})
        })
        .collect();
    let answer = query(doc, json!({"query": "copy_bodies", "bodies": bodies}));
    serde_json::from_str(&answer.to_string()).unwrap()
}

/// The bodies pasted, in the copy's order.
#[track_caller]
fn paste(doc: &mut Document<MockKernel>, copy: &Value) -> Vec<Value> {
    let answer = command(
        doc,
        json!({"cmd": "paste_bodies", "bodies": copy["bodies"], "source": copy["source"]}),
    );
    answer["bodies"].as_array().unwrap().clone()
}

fn names(rows: &Value) -> BTreeSet<String> {
    rows.as_array()
        .into_iter()
        .flatten()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// The mass and the parts list have the bodies `counted`, and the mass tells
/// that it leaves the bodies `left` out.
#[track_caller]
fn counts(doc: &Document<MockKernel>, counted: &[&str], left: &[&str]) {
    let mass = query(doc, json!({"query": "properties"}));
    assert_eq!(names(&mass["bodies"]), set(counted), "{mass}");
    assert_eq!(names(&mass["left_out"]), set(left), "{mass}");
    let listed: BTreeSet<String> = query(doc, json!({"query": "parts_list"}))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| Some(doc.body_name(row["body"].as_str()?.parse().unwrap())))
        .collect();
    assert_eq!(listed, set(counted));
}

/// Pasted into a design of its own, the copy counts so, and as well after
/// saving and opening, and after undo and redo. The design pasted into.
#[track_caller]
fn pasted(copy: &Value, counted: &[&str], left: &[&str]) -> Document<MockKernel> {
    let mut doc = empty();
    let before = doc.to_json();
    paste(&mut doc, copy);
    counts(&doc, counted, left);
    let saved = doc.to_json();
    let opened = reopened(&saved);
    counts(&opened, counted, left);
    assert_eq!(opened.to_json(), saved);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert!(doc.reference_wing_bodies().is_empty());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), saved);
    counts(&doc, counted, left);
    doc
}

/// With its whole structure or a rib of it the wing is a reference, and so
/// it is when the pasted bodies are copied once more.
#[test]
fn a_wing_pasted_with_its_structure_is_a_reference() {
    let doc = built();
    let parts = ["Rib 1", "Rib 2", SPAR];
    let whole = copied(
        &doc,
        &[(WING, ""), ("Rib 1", ""), ("Rib 2", ""), (SPAR, "")],
    );
    let first = pasted(&whole, &parts, &[WING]);
    let one = copied(&doc, &[("Rib 2", ""), ("Cube", ""), (WING, "")]);
    pasted(&one, &["Rib 2", "Cube"], &[WING]);

    let again = copied(&first, &[(WING, ""), (SPAR, "")]);
    pasted(&again, &[SPAR], &[WING]);
    let alone = copied(&first, &[(WING, "")]);
    pasted(&alone, &[WING], &[]);
}

/// Alone or with a body that is not its structure's the wing is a body as
/// any other, and so it stays when it is copied once more.
#[test]
fn a_wing_pasted_without_its_structure_is_physical() {
    let doc = built();
    let alone = pasted(&copied(&doc, &[(WING, "")]), &[WING], &[]);
    pasted(&copied(&alone, &[(WING, "")]), &[WING], &[]);
    pasted(
        &copied(&doc, &[(WING, ""), ("Cube", "")]),
        &[WING, "Cube"],
        &[],
    );
    // The structure without the wing.
    pasted(&copied(&doc, &[(SPAR, "")]), &[SPAR], &[]);
}

/// Pasted into the design it was copied from, the wing beside a spar is one
/// more reference; the next paste of the wing alone is none.
#[test]
fn pastes_into_one_design_are_told_apart() {
    let mut doc = built();
    let both = copied(&doc, &[(WING, ""), (SPAR, "")]);
    let alone = copied(&doc, &[(WING, "")]);
    let first = paste(&mut doc, &both);
    assert_eq!(doc.reference_wing_bodies().len(), 2);
    paste(&mut doc, &alone);
    assert_eq!(doc.reference_wing_bodies().len(), 2);
    // A third wing and spar, and the wing of the one paste with the spar of
    // the other.
    let third = paste(&mut doc, &both);
    assert_eq!(doc.reference_wing_bodies().len(), 3);
    let mixed = query(
        &doc,
        json!({"query": "copy_bodies", "bodies": [{"body": first[0]}, {"body": third[1]}]}),
    );
    let mut target = empty();
    paste(&mut target, &mixed);
    assert!(target.reference_wing_bodies().is_empty(), "{mixed}");
}

/// Only what is given to Paste counts: without the structure's bodies the
/// copied wing is physical, and so it is in a copy that has no marks.
#[test]
fn a_paste_goes_by_the_bodies_it_is_given() {
    let doc = built();
    let whole = copied(&doc, &[(WING, ""), (SPAR, "")]);
    assert_eq!(whole["bodies"][0]["reference"], true, "{whole}");
    assert_eq!(whole["bodies"][0]["wing"], whole["bodies"][1]["wing"]);
    assert!(whole["bodies"][1].get("reference").is_none(), "{whole}");

    let mut part = whole.clone();
    part["bodies"].as_array_mut().unwrap().pop();
    pasted(&part, &[WING], &[]);

    let mut old = whole;
    for body in old["bodies"].as_array_mut().unwrap() {
        let body = body.as_object_mut().unwrap();
        body.remove("reference");
        body.remove("wing");
    }
    pasted(&old, &[WING, SPAR], &[]);
}

/// Copied out of a link the wing goes by the structure of its own
/// placement.
#[test]
fn a_wing_of_a_linked_design_goes_by_its_own_placement() {
    let dir = unique_temp_dir("7391-linked");
    std::fs::write(dir.join(SOURCE), built().to_json()).unwrap();
    let mut doc = empty();
    let occurrence = |answer: &Value| answer["occurrence"].as_str().unwrap().to_owned();
    let linked = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": SOURCE, "link": true,
               "base": dir.to_string_lossy()}),
    );
    let first = occurrence(&linked);
    let placed = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first,
               "transform": {"translation": [0, 500, 0]}}),
    );
    let second = occurrence(&placed);
    for within in [first.as_str(), second.as_str()] {
        let copy = copied(&doc, &[(WING, within), (SPAR, within)]);
        pasted(&copy, &[SPAR], &[WING]);
    }
    let across = copied(&doc, &[(WING, first.as_str()), (SPAR, second.as_str())]);
    pasted(&across, &[WING, SPAR], &[]);
    remove_temp(&dir);
}

/// The body of this name.
#[track_caller]
fn uid(doc: &Document<MockKernel>, name: &str) -> String {
    let rows = query(doc, json!({"query": "bodies"}));
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == name)
        .unwrap_or_else(|| panic!("no {name}: {rows}"));
    row["uid"].as_str().unwrap().to_owned()
}

/// The copies that the feature `made` has: those the mass leaves out, and
/// those that it and the parts list count.
#[track_caller]
fn copies(doc: &Document<MockKernel>, made: &str) -> [BTreeSet<String>; 2] {
    let own = |rows: &Value, key: &str| -> BTreeSet<String> {
        rows.as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| row[key].as_str())
            .filter(|uid| uid.starts_with(&format!("{made}.")))
            .map(str::to_owned)
            .collect()
    };
    let mass = query(doc, json!({"query": "properties"}));
    let counted = own(&mass["bodies"], "uid");
    let listed = query(doc, json!({"query": "parts_list"}));
    assert_eq!(own(&listed["rows"], "body"), counted);
    [own(&mass["left_out"], "body"), counted]
}

/// Adds the feature `def`. Of its copies those with the numbers `wings` are
/// references and those with the numbers `counted` are not, also after undo
/// and redo and after saving and opening. The feature.
#[track_caller]
fn copying(doc: &mut Document<MockKernel>, def: Value, wings: &[u32], counted: &[u32]) -> String {
    let made = command(doc, json!({"cmd": "add_feature", "def": def}));
    let made = made["uid"].as_str().unwrap().to_owned();
    let of = |numbers: &[u32]| -> BTreeSet<String> {
        numbers.iter().map(|n| format!("{made}.b{n}")).collect()
    };
    let expected = [of(wings), of(counted)];
    assert_eq!(copies(doc, &made), expected, "{def}");
    command(doc, json!({"cmd": "undo"}));
    command(doc, json!({"cmd": "redo"}));
    assert_eq!(copies(doc, &made), expected, "{def}");
    assert_eq!(copies(&reopened(&doc.to_json()), &made), expected, "{def}");
    made
}

fn mirror(bodies: &[&str]) -> Value {
    json!({"type": "mirror", "objects": {"type": "bodies", "bodies": bodies},
           "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1]}})
}

/// `quantity` instances 100 mm apart, the first one the bodies themselves.
fn pattern(objects: Value, axis: &str, quantity: u32) -> Value {
    json!({"type": "rectangular_pattern", "objects": objects,
           "direction1": {"axis": axis, "quantity": quantity, "distance": 100},
           "distance_type": "spacing"})
}

fn move_copy(bodies: &[&str]) -> Value {
    json!({"type": "move", "bodies": bodies, "copy": true,
           "transform": {"type": "translate_xyz", "x": 0, "y": 900, "z": 0}})
}

/// Each instance has one structure and its reference, whatever the order of
/// the bodies; the copies of a pattern's copies too.
#[test]
fn copies_of_a_wing_with_its_structure_are_references() {
    let mut doc = built();
    let (wing, spar, rib) = (uid(&doc, WING), uid(&doc, SPAR), uid(&doc, "Rib 1"));
    let (wing, spar, rib) = (wing.as_str(), spar.as_str(), rib.as_str());
    copying(&mut doc, mirror(&[wing, rib, spar]), &[0], &[1, 2]);
    copying(&mut doc, move_copy(&[spar, wing]), &[1], &[0]);
    let derive = json!({"type": "derive", "bodies": [wing, rib]});
    copying(&mut doc, derive, &[0], &[1]);
    let bodies = json!({"type": "bodies", "bodies": [wing, spar]});
    let row = copying(&mut doc, pattern(bodies, "x", 3), &[0, 2], &[1, 3]);

    // Of the copies: the wing and the spar of one instance, then of two.
    let copy = |number: u32| format!("{row}.b{number}");
    copying(&mut doc, mirror(&[&copy(2), &copy(3)]), &[0], &[1]);
    copying(&mut doc, mirror(&[&copy(0), &copy(3)]), &[], &[0, 1]);
    copying(&mut doc, mirror(&[&copy(0), spar]), &[], &[0, 1]);

    // The pattern repeated: as many wings as spars.
    let rows = pattern(json!({"type": "features", "features": [row]}), "y", 2);
    let rows = command(&mut doc, json!({"cmd": "add_feature", "def": rows}));
    let [left, counted] = copies(&doc, rows["uid"].as_str().unwrap());
    assert!(!left.is_empty());
    assert_eq!(left.len(), counted.len(), "{left:?} {counted:?}");
}

/// The wing copied alone, or with a body that is not its structure's.
#[test]
fn copies_of_a_wing_alone_are_physical() {
    let mut doc = built();
    let (wing, cube) = (uid(&doc, WING), uid(&doc, "Cube"));
    let (wing, cube) = (wing.as_str(), cube.as_str());
    copying(&mut doc, mirror(&[wing]), &[], &[0]);
    copying(&mut doc, move_copy(&[wing, cube]), &[], &[0, 1]);
    let bodies = json!({"type": "bodies", "bodies": [cube, wing]});
    copying(&mut doc, pattern(bodies, "x", 3), &[], &[0, 1, 2, 3]);
    assert_eq!(doc.reference_wing_bodies().len(), 1);
}

/// The copies follow what the wing is now, and are copied on as the others.
#[test]
fn a_copied_wing_follows_its_source() {
    let mut doc = built();
    let (wing, spar) = (uid(&doc, WING), uid(&doc, SPAR));
    let made = copying(&mut doc, mirror(&[&wing, &spar]), &[0], &[1]);
    let bodies = json!([{"body": format!("{made}.b0")}, {"body": format!("{made}.b1")}]);
    let copy = query(&doc, json!({"query": "copy_bodies", "bodies": bodies}));
    let mut target = empty();
    paste(&mut target, &copy);
    assert_eq!(target.reference_wing_bodies().len(), 1, "{copy}");

    for (use_, wings) in [("physical", 0), ("reference", 1)] {
        let mut def = query(&doc, json!({"query": "feature", "uid": "F2"}))["def"].clone();
        def["source_use"] = json!(use_);
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": "F2", "def": def}),
        );
        assert_eq!(copies(&doc, &made)[0].len(), wings, "{use_}");
    }
}

/// Paste New of a linked component is a copy of its bodies with the
/// structure; of a component made from the wing's body alone, without.
#[test]
fn paste_new_goes_by_the_bodies_of_the_component() {
    let dir = unique_temp_dir("7391-paste-new");
    std::fs::write(dir.join(SOURCE), built().to_json()).unwrap();
    let mut doc = empty();
    let linked = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": SOURCE, "link": true,
               "base": dir.to_string_lossy()}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "paste_new", "occurrence": linked["occurrence"]}),
    );
    let component = made["component"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.component_bodies(component).len(), 5);
    assert_eq!(doc.physical_component_bodies(component).len(), 4);
    remove_temp(&dir);

    let mut doc = built();
    doc.components_from_bodies(&["F1.b0".parse().unwrap()])
        .unwrap();
    assert_eq!(doc.reference_wing_bodies().len(), 1);
    let placed = query(&doc, json!({"query": "instances"}));
    let row = placed
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["body"] == "F1.b0")
        .unwrap();
    let made = command(
        &mut doc,
        json!({"cmd": "paste_new", "occurrence": row["path"][0]}),
    );
    let component = made["component"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.physical_component_bodies(component).len(), 1);
    assert_eq!(doc.reference_wing_bodies().len(), 1);
}
