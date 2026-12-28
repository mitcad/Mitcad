// SPDX-License-Identifier: MIT
//! The threads of a setup's bodies as the design has them (mitcad#7221), on
//! the mock kernel: CAM takes them from the resolver of the `threads` and
//! `interference` queries, by body and face.
//!
//! - A Thread feature's in a bore and on a boss, cosmetic and modelled; a
//!   linked plate's; a library part's made with options, whose hole feature
//!   has the number of another hole here; a pattern's copies at another size,
//!   with the size that suits or the reason why none does; a mirrored
//!   left-hand one; one on the pieces of a split wall.
//! - An operation's thread that is not the model's: told in words, with the
//!   change that takes the model's; undone.
//! - Out of date when the thread changes, here and in a linked design.
//! - A Same Thread saved before tells once what it finds now.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::file::MemoryStore;
use mitcad_model::kernel::{BoundingBox, Plane};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, FileFormat};

use crate::thread_mill_tests::{self as mill, BLIND, BOSS, LEFT, PLAIN, THROUGH, wall};
use crate::threading_2782_tests::{face_input, threaded};
use crate::v_carve_5836_tests::{command, query};

const LIBRARY_REV: &str = "3333333333333333333333333333333333333333";

/// Adds a feature that must build; its id.
fn add(doc: &mut Document<MockKernel>, definition: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": definition}));
    let uid = added["uid"].as_str().unwrap().to_owned();
    assert_eq!(
        doc.status(uid.parse().unwrap()),
        Some(&FeatureStatus::Ok),
        "{added}"
    );
    uid
}

/// A Thread feature on `face` of the plate.
fn thread_on(face: &str, thread: Value, more: Value) -> Value {
    let mut def = json!({"type": "thread", "faces": [{"body": "F1.b0", "face": face}],
                         "thread": thread});
    for (key, value) in more.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

/// The hole or boss found at a place of the work's X and Y.
fn found(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    let answer = query(doc, json!({"query": "cam_holes", "setup": 1}));
    let near = |h: &&Value| {
        (0..2).all(|i| (h["center"][i].as_f64().unwrap_or(f64::NAN) - at[i]).abs() < 1e-3)
    };
    answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .find(near)
        .unwrap_or_else(|| panic!("nothing at {at:?}: {answer:#}"))
        .clone()
}

/// The threads of the holes found on a body.
fn threads_of(doc: &Document<MockKernel>, body: &str) -> Vec<Value> {
    query(doc, json!({"query": "cam_holes", "setup": 1}))["holes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["body"] == body)
        .map(|h| h["thread"]["designation"].clone())
        .collect()
}

fn operations(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// The states of the operations once generated.
fn generated(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let answer = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = answer["setups"][0]["operations"].as_array().unwrap();
    ops.iter()
        .map(|op| {
            assert_eq!(op["state"], "up_to_date", "{op}");
            op["state"].clone()
        })
        .collect()
}

fn undo(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "undo"}));
}

#[test]
fn a_thread_features_thread_is_its_bores_and_its_bosss() {
    let mut doc = mill::plate_with(true);
    assert_eq!(found(&doc, PLAIN)["thread"], json!(null));
    add(
        &mut doc,
        thread_on(
            "F7:hole0.wall",
            json!({"designation": "M10x1.5", "class": "6H"}),
            json!({}),
        ),
    );
    add(
        &mut doc,
        thread_on(
            "F8:side0",
            json!({"designation": "M10x1.25", "class": "6g", "right_handed": false}),
            json!({}),
        ),
    );
    let bore = found(&doc, PLAIN);
    assert_eq!(bore["thread"]["designation"], "M10x1.5 - 6H", "{bore}");
    assert_eq!(bore["thread"]["hand"], "right");
    let boss = found(&doc, BOSS);
    assert_eq!(boss["kind"], "boss");
    assert_eq!(boss["thread"]["designation"], "M10x1.25 - 6g LH", "{boss}");
    // Make Hole Operations taps it with the holes tapped alike.
    let plan = query(&doc, json!({"query": "cam_hole_plan", "setup": 1}));
    let row = plan["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["holes"].as_array().unwrap().contains(&bore["id"]))
        .unwrap_or_else(|| panic!("{plan:#}"));
    assert_eq!(row["thread"], "M10x1.5 - 6H");
    assert_eq!(row["note"], "M10x1.5 - 6H: tap drill, then tapped.");
    // Thread Milling's own thread, outside too.
    let auto = mill::auto(&doc, mill::thread("F8:side0", 3, json!({})));
    let name = &auto["thread_name"];
    assert_eq!(name["value"], "M10x1.25 - 6g LH", "{auto}");
    assert_eq!(name["inside"], false);
    assert_eq!(name["left_hand"], true);
    mill::generate(&mut doc, mill::thread("F8:side0", 3, json!({}))).unwrap();
    // Without a thread the boss says so.
    let mut plain = mill::plate_with(true);
    let refused = mill::generate(&mut plain, mill::thread("F8:side0", 3, json!({}))).unwrap_err();
    assert!(
        refused.contains("A picked boss has no thread of its own"),
        "{refused}"
    );
}

/// A hole a pattern copied keeps its hand; so does a mirrored body's.
#[test]
fn a_mirrored_and_a_patterned_left_hand_thread_stay_left_handed() {
    let mut doc = mill::plate_with(false);
    let pattern = add(
        &mut doc,
        json!({"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F5"]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 8},
               "distance_type": "spacing"}),
    );
    let copied = format!("{pattern}:inst1(F5:hole0.wall)");
    let beside = [LEFT[0] + 8.0, LEFT[1]];
    wall(doc.kernel(), &copied, beside, [10.0, 20.0], 3.3, true);
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F1.b0"]},
               "plane": {"origin": [100, 0, 0], "normal": [1, 0, 0]}}),
    );
    let image = format!("{mirror}:inst1(F5:hole0.wall)");
    let across = [200.0 - LEFT[0], LEFT[1]];
    wall(doc.kernel(), &image, across, [10.0, 20.0], 3.3, true);
    for at in [LEFT, beside, across] {
        let hole = found(&doc, at);
        assert_eq!(hole["thread"]["designation"], "M4x0.7 LH", "{hole}");
        assert_eq!(hole["thread"]["hand"], "left");
    }
}

/// The wall in two faces with the thread on one of them.
#[test]
fn a_thread_on_a_piece_of_a_split_wall_is_the_holes() {
    let mut doc = mill::plate_with(false);
    doc.kernel()
        .split_faces
        .borrow_mut()
        .insert("F7:hole0.wall".into());
    // A slot that cuts the wall in two.
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [37, 5], "length": 2, "width": 20,
               "height": 30, "operation": "cut"}),
    );
    let pieces = ["F7:hole0.wall#0", "F7:hole0.wall#1"];
    for piece in pieces {
        wall(doc.kernel(), piece, PLAIN, [5.0, 20.0], 8.5, true);
        // Half of the turn each.
        let mut areas = doc.kernel().face_areas.borrow_mut();
        *areas.get_mut(piece).unwrap() /= 2.0;
    }
    add(
        &mut doc,
        thread_on(pieces[1], json!({"designation": "M10x1.5"}), json!({})),
    );
    let hole = found(&doc, PLAIN);
    assert_eq!(hole["faces"].as_array().unwrap().len(), 2, "{hole}");
    assert_eq!(hole["partial"], false);
    assert_eq!(hole["thread"]["designation"], "M10x1.5", "{hole}");
}

/// The kernel of [`tapped`] and of the designs it goes into: the bore and
/// the top of the plate.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.box_faces.set(true);
    kernel.measures_selections.set(true);
    kernel.side_planes.borrow_mut().insert(
        "F1:top".into(),
        Plane {
            origin: [0.0, 0.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    wall(&kernel, "F2:hole0.wall", [5.0, 5.0], [0.0, 10.0], 6.8, true);
    kernel
}

/// A 10 mm cube with a through hole tapped with `thread`: F1 and F2.
fn tapped(thread: Value) -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "10 mm",
               "min": "5 mm", "max": "30 mm", "step": "5 mm"}),
    );
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": "Length", "width": 10,
               "height": 10, "operation": "new_body"}),
    );
    add(
        &mut doc,
        json!({"type": "hole", "diameter": 6.8, "extent": {"type": "through_all"},
               "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                             "points": [[5, 5, 10]]},
               "thread": thread}),
    );
    doc
}

fn with_setup(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!([
            {"cmd": "cam_machine_put", "machine": mill::machine()},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies"}}},
        ]),
    );
}

/// Saves the plate tapped with `designation` as the design that is linked.
fn save(designation: &str, dir: &Path) {
    tapped(json!({"designation": designation, "class": "6H"}))
        .save_file(&dir.join("plate.mitcad"), FileFormat::Auto)
        .unwrap();
}

/// The linked body and the round face of its bore, measured.
fn linked_bore(doc: &Document<MockKernel>) -> (String, String) {
    let body = doc.bodies()[0].uid;
    let Some(FeatureDef::Base(base)) = doc.feature(body.feature).map(|entry| &entry.def) else {
        panic!("a linked body is a base feature's");
    };
    let source = base.bodies[0].source.as_ref().unwrap();
    let place = source.threads.as_ref().unwrap().cosmetic[0].faces[0];
    let face = format!("{}:import({place})", body.feature);
    wall(doc.kernel(), &face, [5.0, 5.0], [0.0, 10.0], 6.8, true);
    (body.to_string(), face)
}

#[test]
fn a_linked_plates_threads_are_read_and_a_change_of_them_is_out_of_date() {
    let dir = mitcad_model::testing::unique_temp_dir("cam-linked-threads");
    std::fs::create_dir_all(&dir).unwrap();
    let base = dir.to_string_lossy().into_owned();
    save("M8x1.25", &dir);
    let mut doc = Document::new(kernel());
    let inserted = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "plate.mitcad", "base": base, "link": true}),
    );
    with_setup(&mut doc);
    let (body, face) = linked_bore(&doc);
    let answer = query(&doc, json!({"query": "cam_holes", "setup": 1}));
    let hole = answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["body"] == *body)
        .unwrap_or_else(|| panic!("{answer:#}"));
    assert_eq!(hole["thread"]["designation"], "M8x1.25 - 6H", "{hole}");
    // (No Hole feature of this design made it.)
    assert_eq!(hole.get("feature"), None, "{hole}");
    let mut pick = json!({"kind": "point", "at": {"body": body, "face": face}});
    if let Some(occurrence) = hole.get("occurrence") {
        pick["occurrence"] = occurrence.clone();
    }
    // Make Hole Operations drills and taps it.
    let plan = query(&doc, json!({"query": "cam_hole_plan", "setup": 1}));
    let names: Vec<&str> = plan["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|op| op["name"].as_str())
        .collect();
    assert!(names.contains(&"Tap M8x1.25 - 6H"), "{plan:#}");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "thread_mill", "already_drilled": true}, "tool": 8, "inputs": [pick]}}),
    );
    generated(&mut doc);
    // The source's hole is tapped otherwise and read again.
    save("M8x1", &dir);
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": inserted["component"], "base": base}),
    );
    linked_bore(&doc);
    assert_eq!(threads_of(&doc, &body), ["M8x1 - 6H"]);
    assert_eq!(operations(&doc)[0]["state"], "out_of_date");
    undo(&mut doc);
    assert_eq!(threads_of(&doc, &body), ["M8x1.25 - 6H"]);
    assert_eq!(operations(&doc)[0]["state"], "up_to_date");
}

/// A library with the tapped plate at one version.
struct Library(String);

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.rev != LIBRARY_REV {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.0.clone(),
            store: MemoryStore::new(),
            rev: LIBRARY_REV.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-plates".to_owned(),
            url: "https://example.org/plates.git".to_owned(),
            library_name: "Test plates".to_owned(),
            component: request.component.clone(),
            authors: vec!["Plate makers".to_owned()],
            path: "plates/plate.mitcad".to_owned(),
            name: "Plate".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Plate {Length}".to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// The part's hole is its design's F2, and so is another hole here: each has
/// its own thread. (CAM looked the number up here, and tapped the part with
/// this design's thread.) A Same Thread saved then found both holes, and says
/// that it finds one now (mitcad#7351).
#[test]
fn a_library_parts_hole_never_has_the_thread_of_a_hole_here_of_its_number() {
    let mut part = tapped(json!({"designation": "M8x1", "class": "6H"}));
    command(
        &mut part,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Length"], "default": "Standard",
            "rows": [{"name": "Standard", "values": {"Length": "10 mm"}, "designation": "Plate"}],
            "rules": []}}),
    );
    let mut doc = tapped(json!({"designation": "M8x1.25", "class": "6H"}));
    doc.set_link_resolver(Some(Arc::new(Library(part.to_json()))));
    command(
        &mut doc,
        json!({"cmd": "insert_component", "library": {"id": "test-plates",
               "url": "https://example.org/plates.git", "rev": LIBRARY_REV, "component": "plate"},
               "parameters": {"Length": "15 mm"}}),
    );
    let body = doc
        .bodies()
        .iter()
        .map(|b| b.uid.to_string())
        .find(|uid| uid != "F1.b0")
        .expect("the part's body");
    let feature = body.split('.').next().unwrap();
    let face = format!("{feature}:part(F2:hole0.wall)");
    wall(doc.kernel(), &face, [5.0, 5.0], [0.0, 10.0], 6.8, true);
    with_setup(&mut doc);
    assert_eq!(threads_of(&doc, "F1.b0"), ["M8x1.25 - 6H"]);
    assert_eq!(threads_of(&doc, &body), ["M8x1 - 6H"]);
    let holes = query(&doc, json!({"query": "cam_holes", "setup": 1}));
    for hole in holes["holes"].as_array().unwrap() {
        // Only this design's hole names a Hole feature of this design.
        assert_eq!(hole.get("feature").is_some(), hole["body"] == "F1.b0");
    }
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill", "holes": {"mode": "same_thread"}}, "tool": 1,
            "inputs": [mill::at("F2:hole0.wall")]}}),
    );
    let mut saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    without(&mut saved, "threads_told");
    let mut old = Document::from_json(&saved.to_string(), kernel()).unwrap();
    old.set_link_resolver(doc.link_resolver());
    old.recompute();
    wall(old.kernel(), &face, [5.0, 5.0], [0.0, 10.0], 6.8, true);
    let op = operations(&old)[0].clone();
    assert_eq!(
        op["holes_notice"],
        json!({"message": "Same Thread now finds 1 hole, 2 before: check it before you generate.",
               "before": 2, "after": 1}),
        "{op}"
    );
}

#[test]
fn a_scaled_copy_has_the_size_that_suits_it_or_says_why_it_has_none() {
    let mut doc = tapped(json!({"designation": "M8x1.25", "class": "6H"}));
    let scaled = |factor: f64| {
        json!({"type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": ["F1.b0"]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 30},
               "distance_type": "spacing", "scale": factor, "scale_center": {"type": "origin"}})
    };
    let mut copies = Vec::new();
    for factor in [0.5, 0.05] {
        let pattern = add(&mut doc, scaled(factor));
        let face = format!("{pattern}:inst1(F2:hole0.wall)");
        let at = [30.0 + 5.0 * factor, 5.0 * factor];
        wall(
            doc.kernel(),
            &face,
            at,
            [0.0, 10.0 * factor],
            6.8 * factor,
            true,
        );
        copies.push((format!("{pattern}.b0"), face));
    }
    with_setup(&mut doc);
    assert_eq!(threads_of(&doc, "F1.b0"), ["M8x1.25 - 6H"]);
    assert_eq!(threads_of(&doc, &copies[0].0), ["M4x0.7 - 6H"]);
    assert_eq!(threads_of(&doc, &copies[1].0), [json!(null)]);
    let holes = query(&doc, json!({"query": "cam_holes", "setup": 1}));
    let none = holes["holes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["body"] == copies[1].0)
        .unwrap();
    assert_eq!(
        none["thread_problem"],
        "This copy has another size, and no size of its thread's series suits it: it has no thread."
    );
    let refused = mill::generate(
        &mut doc,
        json!({"kind": {"type": "thread_mill", "already_drilled": true}, "tool": 8,
               "inputs": [{"kind": "point", "at": {"body": copies[1].0, "face": copies[1].1}}]}),
    )
    .unwrap_err();
    assert!(refused.contains("copy at another size"), "{refused}");
}

/// A modelled thread wider than its bore leaves no face of the bore: the
/// hole is still found, at the bore it was cut into, with its thread.
#[test]
fn a_modelled_threads_hole_is_found_at_its_bore() {
    let mut doc = tapped(
        json!({"designation": "M8x1.25", "class": "6H", "modeled": true,
                                "radial_clearance": 0.1}),
    );
    // The bore is empty: three boxes that hold its round.
    for (x, y) in [(3.4, 1.5), (2.5, 2.5), (1.5, 3.4)] {
        doc.kernel().hollows.borrow_mut().push(BoundingBox {
            min: [5.0 - x, 5.0 - y, -1.0],
            max: [5.0 + x, 5.0 + y, 11.0],
        });
    }
    with_setup(&mut doc);
    let hole = found(&doc, [5.0, 5.0]);
    assert_eq!(hole["kind"], "hole");
    assert_eq!(hole["diameter"], 6.8, "{hole}");
    assert_eq!(hole["thread"]["designation"], "M8x1.25 - 6H", "{hole}");
    assert_eq!(hole["thread"]["modelled"], true);
    assert_eq!(hole["end"], "through");
}

#[test]
fn a_changed_thread_feature_puts_what_reads_it_out_of_date() {
    let mut doc = mill::plate_with(true);
    let on_boss =
        |designation: &str| thread_on("F8:side0", json!({"designation": designation}), json!({}));
    let uid = add(&mut doc, on_boss("M10x1.5"));
    mill::generate(&mut doc, mill::thread("F8:side0", 3, json!({}))).unwrap();
    generated(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": on_boss("M10x1.25")}),
    );
    assert_eq!(operations(&doc)[0]["state"], "out_of_date");
    undo(&mut doc);
    assert_eq!(operations(&doc)[0]["state"], "up_to_date");
}

/// Threading on a shaft whose Thread is M36x2 in the model.
#[test]
fn a_picked_shaft_gives_its_thread_and_another_one_is_told_with_its_change() {
    let mut doc = threaded("fanuc_turning");
    let face = face_input()["face"].as_str().unwrap().to_owned();
    wall(doc.kernel(), &face, [20.0, 15.0], [0.0, 10.0], 36.0, false);
    add(
        &mut doc,
        json!({"type": "thread", "faces": [{"body": "F2.b0", "face": face}],
               "length": 6,
               "thread": {"designation": "M36x2", "class": "6g", "right_handed": false}}),
    );
    let picked = query(
        &doc,
        json!({"query": "cam_turn_face", "setup": 1, "input": face_input()}),
    );
    let thread = &picked["thread"];
    assert_eq!(thread["standard"], "iso_metric", "{picked}");
    assert_eq!(thread["designation"], "M36x2");
    assert_eq!(thread["words"], "M36x2 LH");
    assert_eq!(thread["hand"], "left");
    assert_eq!(thread["inside"], false);
    assert_eq!(thread["pitch"], 2.0);
    let number = |key: &str| thread[key].as_f64().unwrap();
    assert!((number("diameter") - 36.0).abs() < 1e-6, "{thread}");
    // The thread's own length, not the face's.
    assert!(number("z_start").abs() < 1e-6, "{thread}");
    assert!((number("z_end") + 6.0).abs() < 1e-6, "{thread}");

    let threading = |size: &str, pitch: f64, spindle: &str| {
        json!({"kind": {"type": "turn_thread", "pitch": pitch, "diameter": 36, "z_start": 0,
                        "z_end": -6, "thread": {"standard": "iso_metric", "designation": size}},
               "tool": 1, "spindle": spindle, "inputs": [face_input()]})
    };
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": threading("M36x3", 3.0, "ccw")}),
    );
    let told = |doc: &Document<MockKernel>| operations(doc)[0].get("thread_notice").cloned();
    let notice = told(&doc).expect("told");
    assert_eq!(
        notice["message"],
        "The thread is M36x3 LH in the operation and M36x2 LH in the model."
    );
    // The panel has it for what is typed.
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "changes": threading("M36x2", 2.0, "cw")}),
    );
    assert_eq!(
        auto["values"]["thread_notice"]["message"],
        "The thread is M36x2 in the operation and M36x2 LH in the model."
    );
    // The user's thread stays; the change takes the model's.
    assert_eq!(
        operations(&doc)[0]["kind"]["thread"]["designation"],
        "M36x3"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": added["operation"],
               "changes": notice["changes"]}),
    );
    let op = &operations(&doc)[0];
    assert_eq!(op["kind"]["thread"]["designation"], "M36x2", "{op}");
    assert_eq!(op["kind"]["pitch"], 2.0);
    assert_eq!(op["spindle"], "ccw");
    assert_eq!(told(&doc), None);
    undo(&mut doc);
    assert_eq!(told(&doc), Some(notice));
}

/// Thread Milling with a thread chosen that is not the hole's.
#[test]
fn a_milled_thread_that_is_not_the_holes_is_told_and_taken_back() {
    let mut doc = mill::plate_with(false);
    let chosen = |size: &str, left: bool| {
        mill::thread(
            "F2:hole0.wall",
            3,
            json!({"thread": {"standard": "iso_metric", "designation": size}, "left_hand": left}),
        )
    };
    let auto = mill::auto(&doc, chosen("M10x1.25", false));
    assert_eq!(
        auto["thread_notice"]["message"],
        "The thread is M10x1.25 in the operation and M10x1.5 in the model."
    );
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": chosen("M10x1.5", true)}),
    );
    let notice = operations(&doc)[0]["thread_notice"].clone();
    assert_eq!(
        notice["message"],
        "The thread is M10x1.5 LH in the operation and M10x1.5 in the model."
    );
    let sheet = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}));
    let html = sheet["html"].as_str().unwrap();
    assert!(html.contains("<br>M10x1.5 LH</td>"), "{html}");
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(
        posted["warnings"]
            .to_string()
            .contains("The thread is M10x1.5 LH in the operation and M10x1.5 in the model."),
        "{posted:#}"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": added["operation"],
               "changes": notice["changes"]}),
    );
    let op = &operations(&doc)[0];
    assert_eq!(op["kind"].get("thread"), None, "{op}");
    assert_eq!(op.get("thread_notice"), None, "{op}");
    // The hole's own size chosen: nothing to tell.
    let auto = mill::auto(&doc, chosen("M10x1.5", false));
    assert_eq!(auto.get("thread_notice"), None, "{auto}");
}

/// The keys `name` of a saved design's objects left out.
fn without(value: &mut Value, name: &str) {
    match value {
        Value::Object(fields) => {
            fields.remove(name);
            fields.values_mut().for_each(|v| without(v, name));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| without(v, name)),
        _ => {}
    }
}

/// A Same Thread of before mitcad#7221 did not find a Thread feature's hole:
/// told, with the numbers, until it is generated.
#[test]
fn a_saved_same_thread_tells_once_what_it_finds_now() {
    let mut doc = mill::plate_with(false);
    add(
        &mut doc,
        thread_on(
            "F7:hole0.wall",
            json!({"designation": "M10x1.5", "class": "6H"}),
            json!({}),
        ),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill", "holes": {"mode": "same_thread"}}, "tool": 1,
            "inputs": [mill::at("F2:hole0.wall")], "depths": {"bottom": -15}}}),
    );
    let made = operations(&doc)[0].clone();
    assert_eq!(made.get("holes_notice"), None, "one made now has seen it");
    assert_eq!(made.get("threads_told"), None, "nothing for the answer");
    let mut saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    without(&mut saved, "threads_told");
    let mut old = Document::from_json(&saved.to_string(), mill::kernel()).unwrap();
    old.recompute();
    let op = operations(&old)[0].clone();
    assert_eq!(
        op["holes_notice"],
        json!({"message": "Same Thread now finds 3 holes, 2 before: check them before you generate.",
               "before": 2, "after": 3}),
        "{op}"
    );
    // The operation itself is as it was saved.
    assert_eq!(op["kind"], made["kind"]);
    assert_eq!(op["inputs"], made["inputs"]);
    generated(&mut old);
    assert_eq!(operations(&old)[0].get("holes_notice"), None);
    let drilled = query(
        &old,
        json!({"query": "cam_holes", "setup": 1, "operation": op["id"], "changes": {}}),
    )["drilled"]
        .clone();
    let holes = |key: &str| drilled[key].as_array().unwrap().len();
    assert_eq!(holes("picked") + holes("added"), 3, "{drilled}");
    for at in [BLIND, THROUGH, PLAIN] {
        assert_eq!(found(&old, at)["thread"]["designation"], "M10x1.5 - 6H");
    }
}
