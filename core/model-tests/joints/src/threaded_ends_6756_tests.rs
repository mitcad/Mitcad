// SPDX-License-Identifier: MIT
//! Joints of threaded ends (mitcad#6756) with the mock kernel: a plug (an
//! outside thread, its connection point at its free end, its shoulder at
//! its z = 0) and a socket (an inside thread, its connection point at the
//! thread's end, its rim at its z = 0), both with their lengths, sizes and
//! gaps from parameters. The distance from the rim to the shoulder is the
//! Gap whatever the two lengths are and after they change; the joint tells
//! when the threads do not meet, reach the bottom or do not fit; the Gap is
//! an expression, undone, saved and kept in a linked design; and library
//! parts placed on each other stand by their rows.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const EPS: f64 = 1e-6;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = query.to_string();
    match doc.query(&text) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn parameter(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    run(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression}),
    );
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    run(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

/// The parameters of an end: its thread, its usable length and its gap.
fn end_parameters(doc: &mut Document<MockKernel>, end: &str, thread: &str) {
    parameter(doc, &format!("{end}_Thread"), &format!("'{thread}'"));
    parameter(doc, &format!("{end}_L"), "10 mm");
    parameter(doc, &format!("{end}_Gap"), "0 mm");
}

/// The plug in the active component: a block and its connection point at
/// the thread's free end, z out of the part; its joint origin.
fn plug(doc: &mut Document<MockKernel>, more: Value) -> Value {
    run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-5, -5],
            "length": 10, "width": 10, "height": 8, "operation": "new_body"}}),
    );
    let mut thread = json!({"side": "outside", "designation": "Plug_Thread",
        "length": "Plug_L", "shoulder": "-Plug_L", "gap": "Plug_Gap"});
    for (key, value) in more.as_object().unwrap() {
        if value.is_null() {
            thread.as_object_mut().unwrap().remove(key);
        } else {
            thread[key] = value.clone();
        }
    }
    run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
            "offset": "-Plug_L", "flip": true,
            "mount": {"name": "end_a", "kind": "shaft", "thread": thread}}}),
    )["uid"]
        .clone()
}

/// The socket in the active component: a block and its connection point at
/// the thread's end; its joint origin.
fn socket(doc: &mut Document<MockKernel>) -> Value {
    run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-8, -8],
            "length": 16, "width": 16, "height": 3, "operation": "new_body"}}),
    );
    run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
            "offset": "-Socket_L",
            "mount": {"name": "end_a", "kind": "hole", "thread": {"side": "inside",
                "designation": "Socket_Thread", "length": "Socket_L", "rim": "Socket_L",
                "gap": "Socket_Gap"}}}}),
    )["uid"]
        .clone()
}

/// A design with the plug and the socket, the socket turned and moved off
/// the origin and grounded.
struct Rig {
    doc: Document<MockKernel>,
    plug: OccurrenceUid,
    socket: OccurrenceUid,
    a: Value,
    b: Value,
}

fn rig_with(more: Value) -> Rig {
    let mut doc = Document::new(MockKernel::default());
    end_parameters(&mut doc, "Plug", "R 1/2");
    end_parameters(&mut doc, "Socket", "Rp 1/2");
    let turned = Transform::translation([40.0, 5.0, 7.0])
        .after(&Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], 1.0).unwrap());
    let (_, on) = doc.create_component(Some("Socket"), turned, true).unwrap();
    let b = socket(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(on, true).unwrap();
    let (_, moving) = doc
        .create_component(Some("Plug"), Transform::IDENTITY, true)
        .unwrap();
    let a = plug(&mut doc, more);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Rig {
        a: json!({"occurrence": moving.to_string(), "geometry": a}),
        b: json!({"occurrence": on.to_string(), "geometry": b}),
        doc,
        plug: moving,
        socket: on,
    }
}

fn rig() -> Rig {
    rig_with(json!({}))
}

impl Rig {
    /// Joins the plug (origin A) and the socket; the joint's uid.
    fn join(&mut self, more: Value) -> Value {
        let mut joint = json!({"cmd": "add_joint", "kind": "rigid", "a": self.a, "b": self.b,
                               "flip": true});
        for (key, value) in more.as_object().unwrap() {
            joint[key] = value.clone();
        }
        run(&mut self.doc, joint)["uid"].clone()
    }

    /// From the socket's rim out to the plug's shoulder.
    fn open(&self) -> f64 {
        distance(&self.doc, self.plug, self.socket)
    }

    fn joint(&self) -> Value {
        query(&self.doc, json!({"query": "joints"}))["joints"][0].clone()
    }

    /// The notes of the joint's threads; the joint holds with each.
    fn notes(&self) -> Vec<String> {
        let joint = self.joint();
        assert_eq!(joint["solved"], true, "{joint}");
        let notes: Vec<Value> = joint["threads"]["notes"].as_array().unwrap().clone();
        for note in &notes {
            // As the joint's warnings, in words, with the joint as place.
            let said = joint["notices"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["message"] == note["message"])
                .unwrap_or_else(|| panic!("not told: {note}: {joint}"));
            assert_eq!(said["places"][0]["kind"], "joint", "{said}");
        }
        notes
            .iter()
            .map(|n| n["note"].as_str().unwrap().to_owned())
            .collect()
    }

    fn lengths(&mut self, plug: f64, socket: f64) {
        set(&mut self.doc, "Plug_L", &format!("{plug} mm"));
        set(&mut self.doc, "Socket_L", &format!("{socket} mm"));
    }
}

/// From the plane z = 0 of `on` to that of `plug` along `on`'s z, with both
/// on one axis: the rim to the shoulder.
fn distance(doc: &Document<MockKernel>, plug: OccurrenceUid, on: OccurrenceUid) -> f64 {
    let into = mitcad_model::assembly::inverse(&doc.placement(on).unwrap());
    let at = into.after(&doc.placement(plug).unwrap());
    let [x, y, z] = at.apply_point([0.0; 3]);
    assert!(x.abs() < EPS && y.abs() < EPS, "off the axis: {x}, {y}");
    let [_, _, up] = at.apply_vector([0.0, 0.0, 1.0]);
    assert!((up - 1.0).abs() < EPS, "tilted: {up}");
    z
}

#[test]
fn the_shoulder_stands_the_gap_off_the_rim_for_every_pair_of_lengths() {
    let mut rig = rig();
    let joint = rig.join(json!({}));
    for (outside, inside) in [(10.0, 10.0), (10.0, 13.0), (13.0, 10.0), (13.0, 13.0)] {
        // At the default gap, 0, then at one of its own.
        rig.lengths(outside, inside);
        assert!(
            rig.open().abs() < EPS,
            "{outside} in {inside}: {}",
            rig.open()
        );
        let own = json!({"cmd": "set_parameter", "name": "Plug_Gap", "expression": "2.5 mm"});
        run(&mut rig.doc, own);
        assert!((rig.open() - 2.5).abs() < EPS, "{outside} in {inside}");
        set(&mut rig.doc, "Plug_Gap", "0 mm");
    }
    // The ends the other way round: the socket goes onto the plug.
    run(&mut rig.doc, json!({"cmd": "delete_feature", "uid": joint}));
    std::mem::swap(&mut rig.a, &mut rig.b);
    rig.join(json!({"gap": 1}));
    assert_eq!(rig.joint()["threads"]["outside"], "b");
    for (outside, inside) in [(10.0, 13.0), (13.0, 10.0)] {
        rig.lengths(outside, inside);
        assert!((rig.open() - 1.0).abs() < EPS, "{outside} in {inside}");
    }
}

#[test]
fn an_end_without_a_shoulder_goes_in_by_the_smaller_of_the_two_lengths() {
    let mut rig = rig_with(json!({"shoulder": null}));
    rig.join(json!({}));
    for (outside, inside, goes_in) in [(10.0, 13.0, 10.0), (13.0, 10.0, 10.0), (13.0, 13.0, 13.0)] {
        rig.lengths(outside, inside);
        // The free end is `outside` below the plug's z = 0.
        let tip = rig.open() - outside;
        assert!((tip + goes_in).abs() < EPS, "{outside} in {inside}: {tip}");
        assert!(rig.notes().is_empty());
    }
}

#[test]
fn the_default_gap_is_the_outside_ends_and_the_joint_may_have_its_own() {
    let mut rig = rig();
    rig.lengths(10.0, 13.0);
    set(&mut rig.doc, "Socket_Gap", "1 mm");
    set(&mut rig.doc, "Plug_Gap", "2 mm");
    parameter(&mut rig.doc, "Open", "3 mm");
    let joint = rig.join(json!({}));
    assert!((rig.open() - 2.0).abs() < EPS);
    let threads = rig.joint()["threads"].clone();
    assert_eq!(threads["gap"], 2.0, "{threads}");
    assert_eq!(threads["default_gap"], 2.0, "{threads}");
    assert!((threads["engagement"].as_f64().unwrap() - 8.0).abs() < EPS);
    // Its own, by a parameter; undone, redone and saved.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": joint}))["def"].clone();
    assert!(def.get("gap").is_none(), "{def}");
    def["gap"] = json!("Open / 2");
    run(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint, "def": def}),
    );
    assert!((rig.open() - 1.5).abs() < EPS);
    set(&mut rig.doc, "Open", "5 mm");
    assert!((rig.open() - 2.5).abs() < EPS);
    run(&mut rig.doc, json!({"cmd": "undo"}));
    run(&mut rig.doc, json!({"cmd": "undo"}));
    assert!((rig.open() - 2.0).abs() < EPS, "the default again");
    run(&mut rig.doc, json!({"cmd": "redo"}));
    assert!((rig.open() - 1.5).abs() < EPS);
    let text = rig.doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), text);
    assert!((distance(&opened, rig.plug, rig.socket) - 1.5).abs() < EPS);
    // Not less than the shoulder against the rim.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": joint}))["def"].clone();
    def["gap"] = json!("-1 mm");
    let edit = json!({"cmd": "edit_feature", "uid": joint, "def": def});
    let error = rig.doc.command(&edit.to_string()).unwrap_err().to_string();
    assert!(error.contains("Gap must be 0 or more"), "{error}");
}

#[test]
fn the_joint_tells_when_the_threads_do_not_meet_reach_the_bottom_or_do_not_fit() {
    let mut rig = rig();
    rig.lengths(10.0, 13.0);
    rig.join(json!({}));
    assert_eq!(rig.notes(), Vec::<String>::new());
    // The gap as long as the threads.
    set(&mut rig.doc, "Plug_Gap", "10 mm");
    assert_eq!(rig.notes(), ["apart"]);
    // The long end to the bottom of the short one.
    set(&mut rig.doc, "Plug_Gap", "0 mm");
    rig.lengths(13.0, 10.0);
    assert_eq!(rig.notes(), ["bottom"]);
    set(&mut rig.doc, "Plug_Gap", "3 mm");
    assert_eq!(rig.notes(), Vec::<String>::new());
    // Another size, another pitch; G goes into Rp as R does.
    set(&mut rig.doc, "Plug_Thread", "'R 3/4'");
    assert_eq!(rig.notes(), ["size"]);
    set(&mut rig.doc, "Plug_Thread", "'G 1/2'");
    assert_eq!(rig.notes(), Vec::<String>::new());
    set(&mut rig.doc, "Plug_Thread", "'M10x1'");
    set(&mut rig.doc, "Socket_Thread", "'M10x1.5'");
    assert_eq!(rig.notes(), ["pitch"]);
}

#[test]
fn a_joint_of_other_origins_has_no_gap_and_stands_as_before() {
    // The plug's own origin plane instead of its connection point.
    let mut rig = rig();
    rig.a["geometry"] = json!("xy");
    rig.join(json!({"gap": 4, "flip": false}));
    // On the socket's frame, at its thread's end.
    assert!((rig.open() + 10.0).abs() < EPS, "{}", rig.open());
    assert!(rig.joint().get("threads").is_none());
    let sides = json!({"query": "joint_gap", "a": rig.a, "b": rig.b});
    assert_eq!(query(&rig.doc, sides), json!({"threads": null}));
}

#[test]
fn the_offset_goes_on_from_the_gap_and_its_snaps_know_it() {
    let mut rig = rig();
    rig.lengths(10.0, 13.0);
    set(&mut rig.doc, "Plug_Gap", "2 mm");
    let sides = json!({"query": "joint_gap", "a": rig.a, "b": rig.b, "flip": true});
    let threads = query(&rig.doc, sides)["threads"].clone();
    assert_eq!(threads["default_gap"], 2.0, "{threads}");
    assert_eq!(threads["outside"], "a", "{threads}");
    rig.join(json!({"offset": 0.5}));
    assert!((rig.open() - 2.5).abs() < EPS);
    assert!((rig.joint()["threads"]["open"].as_f64().unwrap() - 2.5).abs() < EPS);
    // The frames alone would stand end to end: the seat is what the gap
    // adds to that, 13 - 10 + 2.
    let snaps = query(
        &rig.doc,
        json!({"query": "joint_offset_snaps", "a": rig.a, "b": rig.b, "field": "offset",
               "flip": true}),
    );
    assert!(
        (snaps["shift"].as_f64().unwrap() - 5.0).abs() < EPS,
        "{snaps}"
    );
}

#[test]
fn a_threaded_end_takes_its_size_from_the_first_feature_not_suppressed() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    parameter(&mut doc, "Size", "'M6'");
    let block = run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
            "length": 40, "width": 20, "height": 20, "operation": "new_body"}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let body: mitcad_model::ids::BodyUid = format!("{block}.b0").parse().unwrap();
    let top = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == "top")
        .unwrap()
        .to_string();
    let mut holes = Vec::new();
    for (size, x) in [("M6x1", 10), ("M10x1.5", 30)] {
        let hole = run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "hole",
                "placement": {"type": "face", "body": body, "face": top, "points": [[x, 10, 20]]},
                "diameter": 5, "extent": {"type": "distance", "depth": 12},
                "thread": {"designation": size}}}),
        )["uid"]
            .clone();
        holes.push(hole);
    }
    let frame = |doc: &mut Document<MockKernel>, thread: Value| {
        doc.command(
            &json!({"cmd": "add_feature", "def": {"type": "joint_origin",
                "geometry": {"origin": [10, 10, 20], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                "mount": {"name": "tap", "kind": "hole", "thread": thread}}})
            .to_string(),
        )
        .map_err(|e| e.to_string())
    };
    frame(
        &mut doc,
        json!({"side": "inside", "features": holes, "length": 10}),
    )
    .unwrap();
    let size = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "mount_frames"}))["frames"][0]["thread"]["designation"].clone()
    };
    assert_eq!(size(&doc), "M6x1");
    run(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": holes[0], "suppressed": true}),
    );
    assert_eq!(size(&doc), "M10x1.5");
    // What it cannot be is refused in words.
    for (thread, wanted) in [
        (
            json!({"side": "inside", "features": [block], "length": 10}),
            "takes its size from has no thread",
        ),
        (
            json!({"side": "inside", "designation": "M7x9", "length": 10}),
            "no thread standard has the size",
        ),
        (
            json!({"side": "outside", "designation": "M10x1.5", "length": 10}),
            "a hole's inside",
        ),
        (
            json!({"side": "inside", "designation": "M10x1.5", "length": 10, "shoulder": 1}),
            "an inside thread has no shoulder",
        ),
        (
            json!({"side": "inside", "designation": "M10x1.5", "length": 10, "gap": -1}),
            "0 or more",
        ),
    ] {
        let error = frame(&mut doc, thread).unwrap_err();
        assert!(error.contains(wanted), "{error}");
    }
    // Its features gone with the design's history, it keeps the size.
    run(&mut doc, json!({"cmd": "discard_history"}));
    let timeline = query(&doc, json!({"query": "timeline"}));
    let features = timeline["features"].as_array().unwrap();
    assert!(features.iter().all(|f| f["type"] != "hole"), "{timeline}");
    assert_eq!(size(&doc), "M10x1.5");
}

#[test]
fn a_size_from_a_parameter_is_looked_up_by_its_text() {
    // Taken from the text parameter when the frame is made ...
    let mut rig = rig();
    let failed = |doc: &Document<MockKernel>| -> Vec<Value> {
        let timeline = query(doc, json!({"query": "timeline"}));
        timeline["features"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["type"] == "joint_origin" && f["status"] == "error")
            .cloned()
            .collect()
    };
    assert!(failed(&rig.doc).is_empty());
    // ... and one that no table has fails the frame in words, until the
    // text is a size again.
    set(&mut rig.doc, "Plug_Thread", "'R 77'");
    let wrong = failed(&rig.doc);
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    assert_eq!(wrong[0]["uid"], rig.a["geometry"], "{wrong:?}");
    let said = wrong[0]["error"].to_string();
    assert!(
        said.contains("no thread standard has the size R 77"),
        "{said}"
    );
    set(&mut rig.doc, "Plug_Thread", "'R 3/4'");
    assert!(failed(&rig.doc).is_empty());
}

#[test]
fn a_linked_design_keeps_the_depth_of_its_threaded_joint() {
    let mut source = rig();
    source.lengths(10.0, 13.0);
    source.join(json!({"gap": 2}));
    let dir = mitcad_model::testing::unique_temp_dir("6756-linked-tree");
    std::fs::write(dir.join("pair.mitcad"), source.doc.to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "pair.mitcad",
               "base": dir.to_string_lossy(), "name": "Pair"}),
    );
    let named = |doc: &Document<MockKernel>, name: &str| {
        let a = doc.assembly();
        a.occurrences
            .iter()
            .map(|o| o.uid)
            .find(|o| a.occurrence_name(*o) == name)
            .unwrap()
    };
    let (plug, socket) = (named(&doc, "Plug:1"), named(&doc, "Socket:1"));
    assert!((distance(&doc, plug, socket) - 2.0).abs() < EPS);
}

/// The library in memory: a design and a name per component.
struct Parts {
    designs: BTreeMap<String, (String, String)>,
}

impl LinkResolver for Parts {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let (name, text) = self
            .designs
            .get(&request.component)
            .cloned()
            .ok_or_else(|| format!("the library has no {}", request.component))?;
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-pipes".to_owned(),
            url: "https://example.org/pipes.git".to_owned(),
            library_name: "Test pipes".to_owned(),
            component: request.component.clone(),
            authors: vec!["Pipe makers".to_owned()],
            path: format!("parts/{}.mitcad", request.component),
            name,
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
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

fn part(component: &str, config: &str) -> Value {
    json!({"id": "test-pipes", "url": "https://example.org/pipes.git", "rev": V1,
           "component": component, "config": config})
}

/// A design of one end whose table gives its thread, its length and its
/// gap by row.
fn table(end: &str, rows: [(&str, &str, f64, f64); 2]) -> String {
    let mut doc = Document::new(MockKernel::default());
    parameter(&mut doc, "Size", &format!("'{}'", rows[0].0));
    end_parameters(&mut doc, end, rows[0].1);
    if end == "Plug" {
        plug(&mut doc, json!({}));
    } else {
        socket(&mut doc);
    }
    let columns = ["Thread", "L", "Gap"].map(|c| format!("{end}_{c}"));
    let rows: Vec<Value> = rows
        .iter()
        .map(|(size, thread, length, gap)| {
            let mut values = json!({"Size": format!("'{size}'")});
            values[&columns[0]] = json!(format!("'{thread}'"));
            values[&columns[1]] = json!(format!("{length} mm"));
            values[&columns[2]] = json!(format!("{gap} mm"));
            json!({"name": size, "values": values})
        })
        .collect();
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {"options": ["Size"],
            "closed": true, "parameters": columns, "default": rows[0]["name"], "rows": rows}}),
    );
    doc.to_json()
}

#[test]
fn library_parts_placed_on_each_other_stand_by_their_rows() {
    let designs = BTreeMap::from([
        (
            "plug".to_owned(),
            (
                "Plug".to_owned(),
                table(
                    "Plug",
                    [("1/2", "R 1/2", 13.0, 2.0), ("3/4", "R 3/4", 15.0, 3.0)],
                ),
            ),
        ),
        (
            "socket".to_owned(),
            (
                "Socket".to_owned(),
                table(
                    "Socket",
                    [("1/2", "Rp 1/2", 15.0, 0.0), ("3/4", "Rp 3/4", 17.0, 0.0)],
                ),
            ),
        ),
    ]);
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Parts { designs })));
    let on = run(
        &mut doc,
        json!({"cmd": "insert_component", "library": part("socket", "1/2"),
               "transform": [[1, 0, 0, 30], [0, 1, 0, 0], [0, 0, 1, 12]]}),
    );
    let place = json!({"library": part("plug", "1/2"),
        "mount": {"at": {"occurrence": on["occurrence"], "frame": "end_a"}}});
    let mut preview = place.clone();
    preview["query"] = json!("mount_preview");
    let shown = query(&doc, preview);
    let mut insert = place;
    insert["cmd"] = json!("insert_component");
    let placed = run(&mut doc, insert);
    let uid =
        |value: &Value| -> OccurrenceUid { value["occurrence"].as_str().unwrap().parse().unwrap() };
    // At the plug's default, as the preview showed it.
    assert!((distance(&doc, uid(&placed), uid(&on)) - 2.0).abs() < EPS);
    assert_eq!(shown["threads"]["gap"], 2.0, "{shown}");
    let at = doc.placement(uid(&placed)).unwrap().translation;
    let ghost = &shown["placement"];
    assert!(
        (ghost[2][3].as_f64().unwrap() - at[2]).abs() < EPS,
        "{ghost} is not at {at:?}"
    );
    let notes = |doc: &Document<MockKernel>| {
        let joints = query(doc, json!({"query": "joints"}));
        joints["joints"][0]["threads"]["notes"].clone()
    };
    assert_eq!(notes(&doc), json!([]));
    // Another row of one, then of both.
    run(
        &mut doc,
        json!({"cmd": "update_library_parts", "changes": [
            {"component": placed["component"], "config": "3/4"}]}),
    );
    assert!((distance(&doc, uid(&placed), uid(&on)) - 3.0).abs() < EPS);
    assert_eq!(notes(&doc)[0]["note"], "size");
    run(
        &mut doc,
        json!({"cmd": "update_library_parts", "changes": [
            {"component": on["component"], "config": "3/4"}]}),
    );
    assert!((distance(&doc, uid(&placed), uid(&on)) - 3.0).abs() < EPS);
    assert_eq!(notes(&doc), json!([]));
}

/// A taper thread's cone takes the whole face it is cut from, also on the
/// body of a part made of the design's row: the interference check knows
/// the thread there by its cone.
#[test]
fn a_part_of_a_row_has_the_taper_thread_whose_cone_took_its_face() {
    // (The side's radius is told: the part's design is evaluated on a
    // kernel of its own.)
    let document = || {
        let doc = Document::new(MockKernel::default());
        doc.kernel().taper_takes_whole_face.set(true);
        doc.kernel()
            .hole_radii
            .borrow_mut()
            .insert("F1:side0".to_owned(), 11.0);
        doc
    };
    let mut design = document();
    parameter(&mut design, "Size", "'1/2'");
    parameter(&mut design, "L", "13 mm");
    run(
        &mut design,
        json!({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy",
            "center": [0, 0], "diameter": 22, "height": "L", "operation": "new_body"}}),
    );
    run(
        &mut design,
        json!({"cmd": "add_feature", "def": {"type": "thread",
            "faces": [{"body": "F1.b0", "face": "F1:side0"}],
            "thread": {"standard": "iso_taper", "designation": "R 1/2", "class": "Standard"},
            "taper": true}}),
    );
    run(
        &mut design,
        json!({"cmd": "set_configurations", "configurations": {"options": ["Size"],
            "closed": true, "parameters": ["L"], "default": "1/2",
            "rows": [{"name": "1/2", "values": {"Size": "'1/2'", "L": "13 mm"}},
                     {"name": "3/4", "values": {"Size": "'3/4'", "L": "15 mm"}}]}}),
    );
    let designs = BTreeMap::from([("tail".to_owned(), ("Tail".to_owned(), design.to_json()))]);
    let mut doc = document();
    doc.set_link_resolver(Some(Arc::new(Parts { designs })));
    run(
        &mut doc,
        json!({"cmd": "insert_component", "library": part("tail", "3/4")}),
    );
    let bodies: BTreeSet<BodyUid> = doc.bodies().iter().map(|body| body.uid).collect();
    assert_eq!(bodies.len(), 1);
    let known = doc.mating_threads_on(&bodies);
    for body in bodies {
        assert_eq!(known.problems(body).count(), 0);
        let threads: Vec<_> = known.of(body).collect();
        assert_eq!(threads.len(), 1, "{threads:?}");
        assert!(threads[0].tapers && !threads[0].internal, "{threads:?}");
        let length = mitcad_vec3::distance(threads[0].start, threads[0].end);
        assert!((length - 15.0).abs() < EPS, "{threads:?}");
    }
}
