// SPDX-License-Identifier: MIT
//! Constraint rows a later Move moves off, on linked occurrences
//! (mitcad#3763, after mitcad#3727): a design with two components, Base:1
//! at the origin and Key:1 at (0, 0, 10), each with a block, and a
//! constraint set of its own lining their xz planes up, is inserted linked
//! twice into the root (Slider:1 at the origin, its copy 300 higher), and
//! a design that is one block is inserted linked as Post:1 at x = 500. Two
//! sets of the root hold Post:1 on the Key of one placement: their xz
//! planes lined up, their yz planes 500 mm apart.
//!
//! A row reaches the Key through the linked occurrence that places it: a
//! Move of that occurrence across the rows marks both sets with it, the
//! linked occurrence the warning's place; a Move of the other placement of
//! the same design, or one along the direction the rows leave free, leaves
//! them healthy. A Move of the linked Post:1 marks the rows the same way,
//! with Post:1 its place. The linked design's own set has both its sides
//! in the moved occurrence and stays healthy.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

/// A 10 × 10 × 5 block at the origin in the active component.
fn block(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// The designs to link, written into a folder of their own:
/// `slider.mitcad`, Base:1 at the origin and Key:1 at (0, 0, 10) with a
/// block each and a constraint set of its root lining their xz planes up,
/// and `post.mitcad`, one block in its root.
fn designs(name: &str) -> std::path::PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let mut slider = Document::new(MockKernel::default());
    for (part, at) in [("Base", [0.0; 3]), ("Key", [0.0, 0.0, 10.0])] {
        slider
            .create_component(Some(part), Transform::translation(at), true)
            .unwrap();
        block(&mut slider);
        slider.activate_component(ComponentUid::ROOT).unwrap();
    }
    let own = run(
        &mut slider,
        json!({"cmd": "add_constraint_set",
               "rows": [{"type": "align", "flip": true, "offset": 0,
                         "a": {"occurrence": "Key:1", "geometry": "xz"},
                         "b": {"occurrence": "Base:1", "geometry": "xz"}}]}),
    );
    assert_eq!(own["solved"], true, "{own}");
    std::fs::write(dir.join("slider.mitcad"), slider.to_json()).unwrap();
    let mut post = Document::new(MockKernel::default());
    block(&mut post);
    std::fs::write(dir.join("post.mitcad"), post.to_json()).unwrap();
    dir
}

/// `file` of `dir` inserted linked into the root as `name` at `at`: its
/// component and occurrence.
fn insert(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    file: &str,
    name: &str,
    at: Vec3,
) -> (ComponentUid, OccurrenceUid) {
    let reply = run(
        doc,
        json!({"cmd": "insert_component", "path": file, "base": dir.to_string_lossy(),
               "name": name, "transform": {"translation": at}}),
    );
    (
        reply["component"].as_str().unwrap().parse().unwrap(),
        reply["occurrence"].as_str().unwrap().parse().unwrap(),
    )
}

/// The root with the linked occurrences and two sets of the root on the
/// Key of one placement.
struct Linked {
    doc: Document<MockKernel>,
    /// The linked design with its components, its component.
    slider: ComponentUid,
    /// Its two placements: Slider:1 at the origin, its copy at z = 300.
    first: OccurrenceUid,
    copy: OccurrenceUid,
    /// The Key inside it (one occurrence of the linked component, placed
    /// through each placement of it).
    key: OccurrenceUid,
    /// The linked block, Post:1 at x = 500.
    post: OccurrenceUid,
    /// The two sets of the root: lined up, 500 mm apart.
    sets: [String; 2],
}

/// A row aligning a plane of Post:1 with the same plane of the Key at
/// `key` (a path of uids from the root), the same way round, `offset`
/// above it.
fn row(post: OccurrenceUid, key: &str, plane: &str, offset: f64) -> Value {
    json!({"type": "align", "flip": true, "offset": offset,
           "a": {"occurrence": post.to_string(), "geometry": plane},
           "b": {"occurrence": key, "geometry": plane}})
}

/// The designs linked into the root; with `on_copy` the root's sets hold
/// Post:1 on the copy's Key, else on Slider:1's. Both sets hold where the
/// occurrences are, nothing moved by them.
fn linked(name: &str, on_copy: bool) -> Linked {
    let dir = designs(name);
    let mut doc = Document::new(MockKernel::default());
    let (slider, first) = insert(&mut doc, &dir, "slider.mitcad", "Slider", [0.0; 3]);
    let (_, post) = insert(&mut doc, &dir, "post.mitcad", "Post", [500.0, 0.0, 0.0]);
    let copy = doc
        .copy_occurrence(first, Some(Transform::translation([0.0, 0.0, 300.0])))
        .unwrap();
    let key = {
        let a = doc.assembly();
        a.children(slider)
            .find(|o| a.occurrence_name(o.uid) == "Key:1")
            .expect("the Key inside the linked design")
            .uid
    };
    let placed = if on_copy { copy } else { first };
    let path = format!("{placed}/{key}");
    let mut sets = Vec::new();
    for rows in [
        json!([row(post, &path, "xz", 0.0)]),
        json!([row(post, &path, "yz", 500.0)]),
    ] {
        let set = run(
            &mut doc,
            json!({"cmd": "add_constraint_set", "rows": rows, "component": "C0"}),
        );
        assert_eq!(set["solved"], true, "{set}");
        sets.push(set["uid"].as_str().unwrap().to_owned());
    }
    let l = Linked {
        doc,
        slider,
        first,
        copy,
        key,
        post,
        sets: [sets[0].clone(), sets[1].clone()],
    };
    assert_at(key_at(&l, l.first), [0.0, 0.0, 10.0], "Slider:1's Key");
    assert_at(key_at(&l, l.copy), [0.0, 0.0, 310.0], "the copy's Key");
    assert_at(at(&l.doc, l.post), [500.0, 0.0, 0.0], "Post:1");
    for set in &l.sets {
        assert_healthy(&l.doc, set, "as linked");
    }
    assert_healthy(&l.doc, &own_set(&l), "as linked");
    l
}

/// A Move in the root of `occurrence` by `by`.
fn move_occurrence(doc: &mut Document<MockKernel>, occurrence: OccurrenceUid, by: Vec3) -> Value {
    let moved = run(
        doc,
        json!({"cmd": "add_feature", "component": "C0",
               "def": {"type": "move_occurrence", "occurrences": [occurrence.to_string()],
                       "transform": {"type": "translate_xyz",
                                     "x": by[0], "y": by[1], "z": by[2]}}}),
    );
    assert_eq!(moved["error"], Value::Null, "{moved}");
    moved
}

fn at(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

/// Where the Key's origin is in the design through the linked occurrence
/// `placed`.
fn key_at(l: &Linked, placed: OccurrenceUid) -> Vec3 {
    l.doc.path_transform(&[placed, l.key]).apply_point([0.0; 3])
}

/// A constraint set of the `joints` query by its uid.
fn set_json(doc: &Document<MockKernel>, uid: &str) -> Value {
    let joints = query(doc, json!({"query": "joints"}));
    joints["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["uid"] == uid)
        .cloned()
        .unwrap_or_else(|| panic!("no constraint set {uid}: {joints}"))
}

/// The linked design's own constraint set (of the linked component).
fn own_set(l: &Linked) -> String {
    let joints = query(&l.doc, json!({"query": "joints"}));
    let own: Vec<&Value> = joints["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["component"] == l.slider.to_string())
        .collect();
    assert_eq!(own.len(), 1, "the linked design's set: {joints}");
    own[0]["uid"].as_str().unwrap().to_owned()
}

/// The set holds at the marker and warns about nothing.
fn assert_healthy(doc: &Document<MockKernel>, uid: &str, when: &str) {
    let set = set_json(doc, uid);
    assert_eq!(set["status"], "ok", "{when}: {set}");
    assert_eq!(set["solved"], true, "{when}: {set}");
    for row in set["rows"].as_array().unwrap() {
        assert_eq!(row["holds"], true, "{when}: {set}");
        assert_eq!(row["moved_off_by"], Value::Null, "{when}: {set}");
    }
    assert_eq!(set["notices"], Value::Null, "{when}: {set}");
}

/// The set's only row does not hold at the marker, marked with `by`, and
/// its set warns once, in words naming `by` and the row, with the moved
/// linked occurrence (`path` of uids from the root) its place.
fn assert_moved_off(doc: &Document<MockKernel>, uid: &str, by: &Value, path: &str, when: &str) {
    let set = set_json(doc, uid);
    assert_eq!(set["status"], "warning", "{when}: {set}");
    assert_eq!(set["solved"], false, "{when}: {set}");
    let row = &set["rows"][0];
    assert_eq!(row["holds"], false, "{when}: {set}");
    assert_eq!(row["moved_off_by"], by["uid"], "{when}: {set}");
    let notices = set["notices"].as_array().unwrap();
    assert_eq!(notices.len(), 1, "{when}: {set}");
    let notice = &notices[0];
    assert_eq!(notice["level"], "warning", "{when}: {set}");
    let message = notice["message"].as_str().unwrap();
    let name = by["name"].as_str().unwrap();
    assert_eq!(
        message,
        format!(
            "row 1 (align) no longer holds: {name}, later in the timeline, moves a component it \
             constrains, and a constraint does not follow the moves after it"
        ),
        "{when}"
    );
    // No component names and no coordinates in what a person reads.
    for word in ["Slider", "Key", "Post", "Base", "145", "200"] {
        assert!(!message.contains(word), "{when}: {message}");
    }
    assert_eq!(
        notice["places"],
        json!([{"kind": "occurrence", "path": path}]),
        "{when}: {set}"
    );
}

#[test]
fn a_move_of_the_linked_occurrence_marks_the_rows_on_the_component_inside_it() {
    let mut l = linked("3763-linked-across", false);
    let moved = move_occurrence(&mut l.doc, l.first, [145.0, -200.0, 0.0]);
    // The Move keeps its effect: the Key follows its linked occurrence,
    // Post:1 stays, nothing is moved back.
    assert_at(key_at(&l, l.first), [145.0, -200.0, 10.0], "the moved Key");
    assert_at(at(&l.doc, l.post), [500.0, 0.0, 0.0], "Post:1");
    // The place is the linked occurrence the Move moved, not the Key
    // inside it.
    let path = l.first.to_string();
    for set in &l.sets {
        assert_moved_off(&l.doc, set, &moved, &path, "after the Move");
    }
    // The linked design's own set moved whole with its occurrence.
    assert_healthy(&l.doc, &own_set(&l), "after the Move");

    // Moved back: the mark goes.
    move_occurrence(&mut l.doc, l.first, [-145.0, 200.0, 0.0]);
    for set in &l.sets {
        assert_healthy(&l.doc, set, "moved back");
    }
}

#[test]
fn a_move_along_the_free_direction_or_of_the_other_placement_leaves_the_rows_healthy() {
    let mut l = linked("3763-linked-free", false);
    // Neither row holds z: a Move of Slider:1 along it keeps both.
    move_occurrence(&mut l.doc, l.first, [0.0, 0.0, 40.0]);
    assert_at(key_at(&l, l.first), [0.0, 0.0, 50.0], "the lifted Key");
    for set in &l.sets {
        assert_healthy(&l.doc, set, "after a move along z");
    }
    // The copy places the same Key elsewhere; the rows are Slider:1's.
    move_occurrence(&mut l.doc, l.copy, [145.0, -200.0, 0.0]);
    assert_at(key_at(&l, l.copy), [145.0, -200.0, 310.0], "the copy's Key");
    assert_at(key_at(&l, l.first), [0.0, 0.0, 50.0], "Slider:1's Key");
    for set in &l.sets {
        assert_healthy(&l.doc, set, "after a move of the copy");
    }
    assert_healthy(&l.doc, &own_set(&l), "after a move of the copy");
}

#[test]
fn rows_on_the_copys_key_follow_the_copys_placement() {
    let mut l = linked("3763-linked-copy", true);
    // Slider:1 is not on these rows.
    move_occurrence(&mut l.doc, l.first, [145.0, -200.0, 0.0]);
    for set in &l.sets {
        assert_healthy(&l.doc, set, "after a move of Slider:1");
    }
    // Along x through the copy: the lined-up planes still hold, the
    // spacing does not, marked with the copy as its place.
    let along_x = move_occurrence(&mut l.doc, l.copy, [20.0, 0.0, 0.0]);
    assert_at(key_at(&l, l.copy), [20.0, 0.0, 310.0], "the copy's Key");
    assert_healthy(&l.doc, &l.sets[0], "after a move of the copy along x");
    assert_moved_off(
        &l.doc,
        &l.sets[1],
        &along_x,
        &l.copy.to_string(),
        "after a move of the copy along x",
    );
    assert_healthy(&l.doc, &own_set(&l), "after a move of the copy");
}

#[test]
fn a_move_of_the_linked_block_marks_the_rows_with_it() {
    let mut l = linked("3763-linked-post", false);
    // Along z, free: healthy.
    move_occurrence(&mut l.doc, l.post, [0.0, 0.0, 25.0]);
    for set in &l.sets {
        assert_healthy(&l.doc, set, "after lifting Post:1");
    }
    // Across y: the lined-up planes no longer hold, the spacing does.
    let across = move_occurrence(&mut l.doc, l.post, [0.0, 60.0, 0.0]);
    assert_at(at(&l.doc, l.post), [500.0, 60.0, 25.0], "Post:1");
    assert_moved_off(
        &l.doc,
        &l.sets[0],
        &across,
        &l.post.to_string(),
        "after a move of Post:1 across y",
    );
    assert_healthy(&l.doc, &l.sets[1], "after a move of Post:1 across y");
}
