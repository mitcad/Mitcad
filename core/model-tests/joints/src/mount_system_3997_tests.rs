// SPDX-License-Identifier: MIT
//! Systems on mount frames and grid boards placed edge to edge
//! (mitcad#3997) with the mock kernel and a library in memory: wall boards
//! of 28 mm cells in the systems openGrid Lite (4 mm thick), openGrid
//! (6.8 mm) and openGrid Heavy (13.8 mm), and their snaps.
//!
//! - A grid's `system` and a foot's `systems`: a Lite snap is refused on an
//!   openGrid board, an openGrid snap fits openGrid and Heavy boards, a
//!   foot without systems fits any grid and a grid without a system takes
//!   any foot of its pitch; a grid's system that follows a text parameter.
//! - Place Component's click on the edge side face of a board beside a
//!   board with a grid of its pitch: the new board's facing edge frame on
//!   the target's, the target's orientation kept, on the cell clicked;
//!   fronts flush, the pitch going on across the seam, touching without
//!   overlap; on every edge, on a target turned in its assembly, and
//!   following the target's columns. A frame, a turn chosen by hand and a
//!   click on the front face place as before.
//!
//! The boards' front face is at z = 0, their body from -thickness to 0;
//! the grid frame at the origin, z out of the front; the edge frames face
//! frames at the front face at the first edge cell's centre, z out of the
//! side: LeftEdge (0, 14), BottomEdge (14, 0), RightEdge (28 x cols, 14),
//! TopEdge (14, 28 x rows); a Back frame on the back face.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::FeatureDef;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const PITCH: f64 = 28.0;
const HEAVY: f64 = 13.8;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = query.to_string();
    match doc.query(&text) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

fn assert_near(a: Vec3, b: Vec3) {
    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-6), "{a:?} != {b:?}");
}

/// The mock kernel with boxes whose sides are planes.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_face_outlines.set(true);
    kernel
}

/// A board's features in the active component: a box of `cols` x `rows`
/// cells (names of parameters or numbers) of 28 mm and `thickness`, behind
/// the front face at z = 0, its grid (of `system` when given) and its
/// frames. The box's uid.
fn board_features(
    doc: &mut Document<MockKernel>,
    cols: &str,
    rows: &str,
    thickness: f64,
    system: Option<&str>,
) -> FeatureUid {
    board_features_of(doc, cols, rows, thickness, system, [PITCH, PITCH])
}

/// [`board_features`] with cells of `pitch` along x and y.
fn board_features_of(
    doc: &mut Document<MockKernel>,
    cols: &str,
    rows: &str,
    thickness: f64,
    system: Option<&str>,
    pitch: [f64; 2],
) -> FeatureUid {
    let [px, py] = pitch;
    let (hx, hy) = (px / 2.0, py / 2.0);
    let made = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box",
            "plane": {"origin": [0, 0, -thickness], "normal": [0, 0, 1]}, "corner": [0, 0],
            "length": format!("{cols} * {px} mm"), "width": format!("{rows} * {py} mm"),
            "height": thickness, "operation": "new_body"}}),
    );
    let mut grid = json!({"name": "openGrid", "kind": "grid", "pitch": [px, py],
                          "cells": [cols, rows]});
    if let Some(system) = system {
        grid["system"] = json!(system);
    }
    let fixed = |origin: Vec3, normal: Vec3, x: Vec3| json!({"origin": origin, "normal": normal, "x_axis": x});
    let left = fixed([0.0, hy, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let bottom = fixed([hx, 0.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]);
    for def in [
        json!({"type": "joint_origin", "geometry": "xy", "mount": grid}),
        json!({"type": "joint_origin", "geometry": left,
               "mount": {"name": "LeftEdge", "kind": "face"}}),
        json!({"type": "joint_origin", "geometry": bottom,
               "mount": {"name": "BottomEdge", "kind": "face"}}),
        // The origin's YZ plane (z +X, y +Y) at the columns' end.
        json!({"type": "joint_origin", "geometry": "yz", "offset": format!("{cols} * {px} mm"),
               "frame_override": {"shift": [0.0, hy, 0.0]},
               "mount": {"name": "RightEdge", "kind": "face"}}),
        // The origin's XZ plane (x +X, z +Y) at the rows' end.
        json!({"type": "joint_origin", "geometry": "xz", "offset": format!("{rows} * {py} mm"),
               "frame_override": {"shift": [hx, 0.0, 0.0]},
               "mount": {"name": "TopEdge", "kind": "face"}}),
        json!({"type": "joint_origin",
               "geometry": fixed([0.0, 0.0, -thickness], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
               "mount": {"name": "Back", "kind": "face"}}),
    ] {
        command(doc, json!({"cmd": "add_feature", "def": def}));
    }
    made["uid"].as_str().unwrap().parse().unwrap()
}

/// A library board's design: 3 x 2 cells of its parameters.
fn board(thickness: f64, system: Option<&str>) -> String {
    let mut doc = Document::new(kernel());
    for name in ["Cols", "Rows"] {
        let value = if name == "Cols" { "3" } else { "2" };
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value, "unit": ""}),
        );
    }
    board_features(&mut doc, "Cols", "Rows", thickness, system);
    doc.to_json()
}

/// A library board's design of cells not square: `cols` x `rows` cells of
/// `pitch`, 6.8 mm thick, of no system.
fn board_of(pitch: [f64; 2], cols: &str, rows: &str) -> String {
    let mut doc = Document::new(kernel());
    for (name, value) in [("Cols", cols), ("Rows", rows)] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value, "unit": ""}),
        );
    }
    board_features_of(&mut doc, "Cols", "Rows", 6.8, None, pitch);
    doc.to_json()
}

/// A snap: a block 20 x 20 x 5 standing on a cell by its foot, fitting
/// `systems` (any grid when none).
fn snap(systems: Option<&[&str]>) -> String {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-10, -10],
            "length": 20, "width": 20, "height": 5, "operation": "new_body"}}),
    );
    let mut foot =
        json!({"name": "Snap", "kind": "foot", "footprint": [1, 1], "pitch": [PITCH, PITCH]});
    if let Some(systems) = systems {
        foot["systems"] = json!(systems);
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
            "mount": foot}}),
    );
    doc.to_json()
}

/// A Gridfinity-like baseplate (mitcad#3997): 3 x 2 cells of 42 mm, 5 mm
/// thick, its grid on its top, of the system Gridfinity.
fn baseplate() -> String {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
            "length": 126, "width": 84, "height": 5, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [0, 0, 5], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "mount": {"name": "grid", "kind": "grid", "pitch": [42, 42], "cells": [3, 2],
                      "system": "Gridfinity"}}}),
    );
    doc.to_json()
}

/// A Gridfinity-like bin of 2 x 1 cells standing by its foot in the middle
/// of its bottom (mitcad#3997), fitting the system Gridfinity.
fn bin2x1() -> String {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
            "length": 84, "width": 42, "height": 21, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [42, 21, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
            "mount": {"name": "foot", "kind": "foot", "footprint": [2, 1], "pitch": [42, 42],
                      "systems": ["Gridfinity"]}}}),
    );
    doc.to_json()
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
            library: "test-boards".to_owned(),
            url: "https://example.org/boards.git".to_owned(),
            library_name: "Test boards".to_owned(),
            component: request.component.clone(),
            authors: vec!["Board makers".to_owned()],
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

fn library() -> Arc<Parts> {
    let mut designs = BTreeMap::new();
    let mut add = |id: &str, name: &str, text: String| {
        designs.insert(id.to_owned(), (name.to_owned(), text));
    };
    add(
        "board-lite",
        "Lite board",
        board(4.0, Some("openGrid Lite")),
    );
    add("board-full", "Full board", board(6.8, Some("openGrid")));
    add(
        "board-heavy",
        "Heavy board",
        board(HEAVY, Some("openGrid Heavy")),
    );
    add("board-plain", "Plain board", board(6.8, None));
    add("baseplate", "Baseplate", baseplate());
    add("bin2x1", "Bin 2x1", bin2x1());
    // 2 x 3 cells of 42 x 28 mm: 84 x 84.
    add(
        "board-rect",
        "Rect board",
        board_of([42.0, PITCH], "2", "3"),
    );
    add("snap-lite", "Lite snap", snap(Some(&["openGrid Lite"])));
    add(
        "snap-full",
        "Full snap",
        snap(Some(&["openGrid", "OPENGRID HEAVY"])),
    );
    add("snap-any", "Any snap", snap(None));
    Arc::new(Parts { designs })
}

fn library_part(component: &str) -> Value {
    json!({"id": "test-boards", "url": "https://example.org/boards.git", "rev": V1,
           "component": component})
}

/// The `world` of a preview: the new occurrence's placement in the design.
fn world(preview: &Value) -> Transform {
    let w = &preview["world"];
    let at = |r: usize, c: usize| {
        w[r][c]
            .as_f64()
            .unwrap_or_else(|| panic!("no world in {preview}"))
    };
    Transform {
        linear: std::array::from_fn(|r| std::array::from_fn(|c| at(r, c))),
        translation: std::array::from_fn(|r| at(r, 3)),
    }
}

/// A design with the library and a 10 x 2 Heavy board `Target:1` (its
/// columns and rows the design's parameters TargetCols and TargetRows),
/// grounded at `placement`; the root is active.
struct Bench {
    doc: Document<MockKernel>,
    body: BodyUid,
    placement: Transform,
}

fn bench(placement: Transform) -> Bench {
    let mut doc = Document::new(kernel());
    doc.set_link_resolver(Some(library()));
    for (name, value) in [("TargetCols", "10"), ("TargetRows", "2")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value, "unit": ""}),
        );
    }
    let (_, at) = doc
        .create_component(Some("Target"), placement, true)
        .unwrap();
    let uid = board_features(
        &mut doc,
        "TargetCols",
        "TargetRows",
        HEAVY,
        Some("openGrid Heavy"),
    );
    doc.set_occurrence_grounded(at, true).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Bench {
        doc,
        body: BodyUid::new(uid, 0),
        placement,
    }
}

impl Bench {
    /// A face of the target's box by its role (`side1`: +x, `side2`: +y,
    /// `side0`: -y, `side3`: -x, `top`: the front).
    fn face(&self, role: &str) -> Value {
        let face = self
            .doc
            .body_shape(self.body)
            .unwrap()
            .faces
            .iter()
            .find(|f| f.role == role)
            .unwrap_or_else(|| panic!("no face {role}"))
            .to_string();
        json!({"body": self.body, "face": face})
    }

    /// Place Component's `mount` of a click at `point` (the target's own
    /// coordinates) on its face `role`, in the design's coordinates.
    fn at(&self, role: &str, point: Vec3) -> Value {
        json!({"at": {"occurrence": "Target:1", "geometry": self.face(role),
                      "point": self.placement.apply_point(point)}})
    }

    fn preview(&self, component: &str, mount: Value) -> Value {
        let preview = query(
            &self.doc,
            json!({"query": "mount_preview", "library": library_part(component), "mount": mount}),
        );
        assert_eq!(preview["problems"], json!([]), "{preview}");
        preview
    }

    fn insert(&mut self, component: &str, mount: Value) -> Value {
        command(
            &mut self.doc,
            json!({"cmd": "insert_component", "library": library_part(component), "mount": mount}),
        )
    }

    fn placed(&self, occurrence: &Value) -> Transform {
        let uid: OccurrenceUid = occurrence.as_str().unwrap().parse().unwrap();
        self.doc.placement(uid).unwrap()
    }

    fn solved(&self, joint: &Value) -> Value {
        let joints = query(&self.doc, json!({"query": "joints"}));
        joints["joints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["uid"] == *joint)
            .map(|j| j["solved"].clone())
            .unwrap_or_else(|| panic!("no joint {joint} in {joints}"))
    }

    /// Whether `placed` puts a 3 x 2 board `thickness` thick at `local` in
    /// the target's coordinates (a translation; the target's orientation):
    /// its corners where the target's placement takes them.
    fn assert_board_at(&self, placed: &Transform, local: Vec3, thickness: f64) {
        for corner in [
            [0.0, 0.0, 0.0],
            [84.0, 0.0, 0.0],
            [0.0, 56.0, 0.0],
            [0.0, 0.0, -thickness],
            [84.0, 56.0, -thickness],
        ] {
            let wanted = std::array::from_fn(|i| corner[i] + local[i]);
            assert_near(
                placed.apply_point(corner),
                self.placement.apply_point(wanted),
            );
        }
    }
}

#[test]
fn systems_decide_which_snaps_fit_which_boards() {
    let mut doc = Document::new(kernel());
    doc.set_link_resolver(Some(library()));
    // The boards dropped in side by side, their grids joint origins.
    let mut boards = BTreeMap::new();
    for (i, id) in ["board-full", "board-heavy", "board-lite", "board-plain"]
        .into_iter()
        .enumerate()
    {
        let x = 200.0 * i as f64;
        let placed = command(
            &mut doc,
            json!({"cmd": "insert_component", "library": library_part(id),
                   "transform": {"translation": [x, 0, 0]}}),
        );
        boards.insert(id, (placed, x));
    }
    let (full, _) = &boards["board-full"];
    assert_eq!(full["frames"][0]["system"], "openGrid", "{full}");
    let listed = query(
        &doc,
        json!({"query": "mount_frames", "occurrence": boards["board-heavy"].0["occurrence"]}),
    );
    assert_eq!(listed["frames"][0]["system"], "openGrid Heavy", "{listed}");
    // A snap on a board's cell `cell` along x.
    let on = |board: &str, cell: f64| {
        let (placed, x) = &boards[board];
        json!({"at": {"occurrence": placed["occurrence"],
                      "geometry": placed["frames"][0]["feature"],
                      "point": [x + 14.0 + PITCH * cell, 14.0, 0.0]}})
    };
    let place = |snap: &str, mount: Value| json!({"cmd": "insert_component", "library": library_part(snap), "mount": mount});

    // A Lite snap is refused on an openGrid board and on a Heavy one, in
    // words; its preview says so.
    for board in ["board-full", "board-heavy"] {
        let error = refused(&mut doc, place("snap-lite", on(board, 0.0)));
        assert!(
            error.contains(
                "This component is made for another grid system than the grid it is placed on."
            ) && !error.contains("Lite snap"),
            "{error}"
        );
    }
    let preview = query(
        &doc,
        json!({"query": "mount_preview", "library": library_part("snap-lite"),
               "mount": on("board-full", 0.0)}),
    );
    assert!(
        preview["problems"][0]
            .as_str()
            .unwrap_or_default()
            .contains("is made for another grid system"),
        "{preview}"
    );
    // An openGrid snap fits openGrid and Heavy boards (its systems written
    // in another case), not a Lite one.
    let fits = command(&mut doc, place("snap-full", on("board-full", 0.0)));
    assert_eq!(fits["mount"]["grid"]["cell"], json!([0, 0]));
    assert_eq!(
        fits["frames"][0]["systems"],
        json!(["openGrid", "OPENGRID HEAVY"])
    );
    let fits = command(&mut doc, place("snap-full", on("board-heavy", 0.0)));
    assert_eq!(fits["mount"]["grid"]["cell"], json!([0, 0]));
    let error = refused(&mut doc, place("snap-full", on("board-lite", 0.0)));
    assert!(error.contains("made for another grid system"), "{error}");
    // The Lite snap on the Lite board.
    command(&mut doc, place("snap-lite", on("board-lite", 0.0)));
    // A foot without systems fits any grid.
    for board in ["board-full", "board-heavy", "board-lite", "board-plain"] {
        let fits = command(&mut doc, place("snap-any", on(board, 1.0)));
        assert_eq!(fits["mount"]["grid"]["cell"], json!([1, 0]), "{board}");
    }
    // A grid without a system takes any foot of its pitch.
    for snap in ["snap-lite", "snap-full"] {
        let cell = if snap == "snap-lite" { 0.0 } else { 2.0 };
        command(&mut doc, place(snap, on("board-plain", cell)));
    }
}

#[test]
fn a_grids_system_follows_a_text_parameter() {
    let mut doc = Document::new(kernel());
    doc.set_link_resolver(Some(library()));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "System", "unit": "Text", "expression": "'openGrid'",
               "values": ["'openGrid Lite'", "'openGrid'", "'openGrid Heavy'"]}),
    );
    doc.create_component(Some("Board"), Transform::IDENTITY, true)
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Cols", "expression": "3", "unit": ""}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Rows", "expression": "2", "unit": ""}),
    );
    // A plain string that names the text parameter follows it.
    board_features(&mut doc, "Cols", "Rows", 6.8, Some("System"));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let frames = query(
        &doc,
        json!({"query": "mount_frames", "occurrence": "Board:1"}),
    );
    let grid = frames["frames"][0].clone();
    assert_eq!(grid["system"], "openGrid", "{frames}");
    // The file keeps the parameter.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let uid: FeatureUid = grid["feature"].as_str().unwrap().parse().unwrap();
    let saved = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(uid))
        .map(|f| f["mount"]["system"].clone());
    assert_eq!(saved, Some(json!({"param": "System"})));
    let FeatureDef::JointOrigin(def) = &doc.feature(uid).unwrap().def else {
        panic!("a joint origin");
    };
    assert!(def.mount.as_ref().unwrap().has_params());

    let on = json!({"at": {"occurrence": "Board:1", "geometry": grid["feature"],
                           "point": [14, 14, 0]}});
    let snap = |doc: &Document<MockKernel>, id: &str| {
        query(
            doc,
            json!({"query": "mount_preview", "library": library_part(id), "mount": on}),
        )["problems"]
            .clone()
    };
    assert_eq!(snap(&doc, "snap-full"), json!([]));
    assert_ne!(snap(&doc, "snap-lite"), json!([]));
    // Lite: the grid's system follows, and so do the snaps that fit.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "System", "expression": "'openGrid Lite'"}),
    );
    let frames = query(
        &doc,
        json!({"query": "mount_frames", "occurrence": "Board:1"}),
    );
    assert_eq!(frames["frames"][0]["system"], "openGrid Lite", "{frames}");
    assert_eq!(snap(&doc, "snap-lite"), json!([]));
    assert_ne!(snap(&doc, "snap-full"), json!([]));
    // A name that names no parameter stays a name; a frame other than a
    // grid's or a foot's has no system.
    let named = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
            "mount": {"name": "Other", "kind": "grid", "pitch": [28, 28], "cells": [1, 1],
                      "system": "Gridfinity"}}}),
    );
    let uid: FeatureUid = named["uid"].as_str().unwrap().parse().unwrap();
    let FeatureDef::JointOrigin(def) = &doc.feature(uid).unwrap().def else {
        panic!("a joint origin");
    };
    assert_eq!(
        def.mount.as_ref().unwrap().system_name(),
        Some("Gridfinity")
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
            "mount": {"name": "Wrong", "kind": "face", "system": "openGrid"}}}),
    );
    assert!(error.contains("a face frame has no system"), "{error}");
}

#[test]
fn a_board_goes_beside_the_target_on_the_clicked_cell_of_its_long_side() {
    let mut b = bench(Transform::IDENTITY);
    // The target's top edge (y = 56), its first and fifth cells, a click in
    // the middle of its thickness.
    let first = b.preview("board-lite", b.at("side2", [10.0, 56.0, -HEAVY / 2.0]));
    let fifth = b.preview("board-lite", b.at("side2", [127.0, 56.0, -HEAVY / 2.0]));
    for (preview, cell) in [(&first, 0), (&fifth, 4)] {
        assert_eq!(preview["frame"], "BottomEdge", "{preview}");
        assert_eq!(preview["kind"], "face");
        assert_eq!(preview["joint"], "rigid");
        assert_eq!(preview["edge"]["frame"], "TopEdge", "{preview}");
        assert_eq!(preview["edge"]["cell"], cell, "{preview}");
        assert_eq!(preview["edge"]["cells"], 10);
        assert_eq!(preview["grid"], Value::Null);
    }
    // 112 mm (four cells) further along the edge.
    let (one, five) = (world(&first), world(&fifth));
    assert_near(
        five.translation,
        std::array::from_fn(|i| one.translation[i] + [112.0, 0.0, 0.0][i]),
    );
    // Beside the target, touching it, fronts flush (the Lite board's front
    // at z = 0 as the Heavy one's), its cells on the target's pitch.
    b.assert_board_at(&one, [0.0, 56.0, 0.0], 4.0);
    b.assert_board_at(&five, [112.0, 56.0, 0.0], 4.0);

    // Placed: where the preview showed it, rigidly on the target's edge
    // frame (a mount frame of the target), its joint solved.
    let placed = b.insert("board-lite", b.at("side2", [127.0, 56.0, -HEAVY / 2.0]));
    assert_eq!(placed["mount"]["frame"], "BottomEdge");
    assert_eq!(placed["mount"]["edge"]["frame"], "TopEdge");
    let target = &placed["mount"]["target"];
    assert_eq!(
        target["geometry"], placed["mount"]["edge"]["feature"],
        "{placed}"
    );
    assert_eq!(
        target["frame_override"]["shift"][0],
        json!(112.0),
        "{placed}"
    );
    assert_eq!(b.solved(&placed["joint"]), true);
    let at = b.placed(&placed["occurrence"]);
    b.assert_board_at(&at, [112.0, 56.0, 0.0], 4.0);
    assert_near(at.translation, five.translation);
    // No overlap: the new board's lowest y is the target's highest.
    assert!((at.apply_point([42.0, 0.0, -2.0])[1] - 56.0).abs() < 1e-6);
}

#[test]
fn boards_go_beside_the_other_edges_too() {
    let b = bench(Transform::IDENTITY);
    // (face, click, the new board's frame, the target's frame, the cell, where the
    // new board's origin goes).
    let cases: [(&str, Vec3, &str, &str, u64, Vec3); 3] = [
        // The right edge (x = 280, two rows): its second row.
        (
            "side1",
            [280.0, 45.0, -3.0],
            "LeftEdge",
            "RightEdge",
            1,
            [280.0, 28.0, 0.0],
        ),
        // The bottom edge (y = 0): its third column.
        (
            "side0",
            [70.0, 0.0, -3.0],
            "TopEdge",
            "BottomEdge",
            2,
            [56.0, -56.0, 0.0],
        ),
        // The left edge (x = 0): its first row.
        (
            "side3",
            [0.0, 3.0, -3.0],
            "RightEdge",
            "LeftEdge",
            0,
            [-84.0, 0.0, 0.0],
        ),
    ];
    for (face, click, own, target, cell, local) in cases {
        let preview = b.preview("board-full", b.at(face, click));
        assert_eq!(preview["frame"], own, "{face}: {preview}");
        assert_eq!(preview["edge"]["frame"], target, "{face}: {preview}");
        assert_eq!(preview["edge"]["cell"], cell, "{face}: {preview}");
        b.assert_board_at(&world(&preview), local, 6.8);
    }
    // A click past the edge's last cell takes the last.
    let past = b.preview("board-full", b.at("side2", [400.0, 56.0, -3.0]));
    assert_eq!(past["edge"]["cell"], 9, "{past}");
    b.assert_board_at(&world(&past), [252.0, 56.0, 0.0], 6.8);
}

#[test]
fn a_board_goes_beside_a_target_turned_in_its_assembly() {
    // Turned so that its x is the design's z and its front faces -y, and
    // moved.
    let turned = Transform {
        linear: [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]],
        translation: [500.0, 100.0, 30.0],
    };
    let mut b = bench(turned);
    for (cell, x) in [(0, 20.0), (4, 130.0)] {
        let preview = b.preview("board-lite", b.at("side2", [x, 56.0, -5.0]));
        assert_eq!(preview["edge"]["cell"], cell, "{preview}");
        b.assert_board_at(&world(&preview), [PITCH * cell as f64, 56.0, 0.0], 4.0);
    }
    let placed = b.insert("board-lite", b.at("side1", [280.0, 10.0, -5.0]));
    assert_eq!(placed["mount"]["edge"]["frame"], "RightEdge", "{placed}");
    assert_eq!(b.solved(&placed["joint"]), true);
    b.assert_board_at(&b.placed(&placed["occurrence"]), [280.0, 0.0, 0.0], 4.0);
}

#[test]
fn a_board_on_the_right_edge_follows_the_targets_columns() {
    let mut b = bench(Transform::IDENTITY);
    let placed = b.insert("board-heavy", b.at("side1", [280.0, 14.0, -7.0]));
    assert_eq!(placed["mount"]["edge"]["frame"], "RightEdge", "{placed}");
    b.assert_board_at(&b.placed(&placed["occurrence"]), [280.0, 0.0, 0.0], HEAVY);
    // Twelve columns: the right edge at 336, the board with it.
    command(
        &mut b.doc,
        json!({"cmd": "set_parameter", "name": "TargetCols", "expression": "12"}),
    );
    assert_eq!(b.solved(&placed["joint"]), true);
    b.assert_board_at(&b.placed(&placed["occurrence"]), [336.0, 0.0, 0.0], HEAVY);
}

#[test]
fn a_frame_chosen_by_hand_and_a_click_on_the_front_place_as_before() {
    let b = bench(Transform::IDENTITY);
    // The grid frame chosen by hand on the right edge's face: face to face
    // as before (the board turned onto the face), no edge placement.
    let mut mount = b.at("side1", [280.0, 14.0, -7.0]);
    mount["frame"] = json!("openGrid");
    let by_hand = b.preview("board-lite", mount);
    assert_eq!(by_hand["frame"], "openGrid");
    assert_eq!(by_hand["edge"], Value::Null, "{by_hand}");
    assert_near(
        world(&by_hand).apply_vector([0.0, 0.0, 1.0]),
        [-1.0, 0.0, 0.0],
    );
    // An edge frame chosen by hand goes by it as any face frame does.
    let mut mount = b.at("side1", [280.0, 14.0, -7.0]);
    mount["frame"] = json!("LeftEdge");
    let by_hand = b.preview("board-lite", mount);
    assert_eq!(by_hand["frame"], "LeftEdge");
    assert_eq!(by_hand["edge"], Value::Null, "{by_hand}");
    // A turn chosen by hand also leaves the edge placement off.
    let mut mount = b.at("side1", [280.0, 14.0, -7.0]);
    mount["rotate"] = json!("90 deg");
    let turned = b.preview("board-lite", mount);
    assert_eq!(turned["edge"], Value::Null, "{turned}");
    assert_eq!(turned["frame"], "openGrid");
    // A board clicked on the target's front: its grid frame on the face, as
    // before.
    let front = b.preview("board-lite", b.at("top", [100.0, 30.0, 0.0]));
    assert_eq!(front["edge"], Value::Null, "{front}");
    assert_eq!(front["frame"], "openGrid");
    // A snap clicked on the front stands on the cell under the click.
    let snap = b.preview("snap-full", b.at("top", [70.0, 42.0, 0.0]));
    assert_eq!(snap["frame"], "Snap");
    assert_eq!(snap["grid"]["cell"], json!([2, 1]), "{snap}");
    assert_eq!(snap["edge"], Value::Null);
    // A part with no grid (a snap) clicked on the edge's face goes as
    // before: no edge placement.
    let side = b.preview("snap-any", b.at("side1", [280.0, 14.0, -7.0]));
    assert_eq!(side["edge"], Value::Null, "{side}");
}

#[test]
fn the_edge_frames_own_grid_counts_not_another_under_the_target() {
    let mut doc = Document::new(kernel());
    doc.set_link_resolver(Some(library()));
    for (name, value) in [("TargetCols", "10"), ("TargetRows", "2")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value, "unit": ""}),
        );
    }
    let (target, at) = doc
        .create_component(Some("Target"), Transform::IDENTITY, true)
        .unwrap();
    // Inside the target, before its own grid in the timeline, a component
    // with a grid of the same pitch across the edge frames: one cell, away
    // from the board. Its cells are not the edge's.
    doc.create_component(Some("Insert"), Transform::IDENTITY, true)
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [0, 0, 50], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "mount": {"name": "Shelf", "kind": "grid", "pitch": [PITCH, PITCH], "cells": [1, 1]}}}),
    );
    doc.activate_component(target).unwrap();
    let uid = board_features(&mut doc, "TargetCols", "TargetRows", HEAVY, None);
    doc.set_occurrence_grounded(at, true).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let b = Bench {
        doc,
        body: BodyUid::new(uid, 0),
        placement: Transform::IDENTITY,
    };
    // The right edge's second row: the board's own grid of two rows.
    let preview = b.preview("board-lite", b.at("side1", [280.0, 45.0, -3.0]));
    assert_eq!(preview["edge"]["frame"], "RightEdge", "{preview}");
    assert_eq!(preview["edge"]["cell"], 1, "{preview}");
    assert_eq!(preview["edge"]["cells"], 2, "{preview}");
    b.assert_board_at(&world(&preview), [280.0, 28.0, 0.0], 4.0);
}

#[test]
fn a_board_of_cells_not_square_goes_beside_turned_a_quarter() {
    let mut doc = Document::new(kernel());
    doc.set_link_resolver(Some(library()));
    for (name, value) in [("RectCols", "3"), ("RectRows", "2")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value, "unit": ""}),
        );
    }
    // The target: 3 x 2 cells of 28 x 42 mm (84 x 84), its right edge's
    // frame at (84, 21).
    let (_, at) = doc
        .create_component(Some("Target"), Transform::IDENTITY, true)
        .unwrap();
    let uid = board_features_of(&mut doc, "RectCols", "RectRows", 6.8, None, [PITCH, 42.0]);
    doc.set_occurrence_grounded(at, true).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let b = Bench {
        doc,
        body: BodyUid::new(uid, 0),
        placement: Transform::IDENTITY,
    };
    // A board of 42 x 28 mm cells fits the edge's 42 mm cells only turned
    // a quarter: its x along the target's y, by its TopEdge, which then
    // faces the target's RightEdge.
    let preview = b.preview("board-rect", b.at("side1", [84.0, 10.0, -3.0]));
    assert_eq!(preview["frame"], "TopEdge", "{preview}");
    assert_eq!(preview["edge"]["frame"], "RightEdge", "{preview}");
    assert_eq!(preview["edge"]["cell"], 0, "{preview}");
    let placed = world(&preview);
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]);
    assert_near(placed.apply_point([0.0, 0.0, 0.0]), [168.0, 0.0, 0.0]);
    assert_near(placed.apply_point([84.0, 0.0, 0.0]), [168.0, 84.0, 0.0]);
    assert_near(placed.apply_point([0.0, 84.0, -6.8]), [84.0, 0.0, -6.8]);
    // Its second cell along the edge, 42 mm further.
    let second = b.preview("board-rect", b.at("side1", [84.0, 60.0, -3.0]));
    assert_eq!(second["edge"]["cell"], 1, "{second}");
    assert_near(
        world(&second).apply_point([0.0, 0.0, 0.0]),
        [168.0, 42.0, 0.0],
    );
}

#[test]
fn editing_a_frame_whose_system_is_an_expression_again_adds_no_parameter() {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "System", "unit": "Text",
               "expression": "'openGrid'"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
            "mount": {"name": "openGrid", "kind": "grid", "pitch": [28, 28], "cells": [3, 2],
                      "system": "System & ' Heavy'"}}}),
    );
    let uid = added["uid"].clone();
    let parameters = |doc: &Document<MockKernel>| query(doc, json!({"query": "parameters"}));
    let count = parameters(&doc).as_array().unwrap().len();
    let system = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "mount_frames"}))["frames"][0]["system"].clone()
    };
    assert_eq!(system(&doc), "openGrid Heavy");
    for _ in 0..2 {
        // As Joint Origin's panel loads the frame and sends it back: its
        // own dimension as its expression, a parameter it borrows by name
        // (CommandContext::valueText).
        let mut def = query(&doc, json!({"query": "feature", "uid": uid}))["def"].clone();
        let param = def["mount"]["system"]["param"]
            .as_str()
            .unwrap_or_else(|| panic!("no parameter in {def}"))
            .to_owned();
        let listed = parameters(&doc);
        let entry = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == param.as_str())
            .cloned()
            .unwrap();
        let shown = if entry["owner"] == uid {
            entry["expression"].clone()
        } else {
            json!(param)
        };
        assert_eq!(shown, "System & ' Heavy'");
        def["mount"]["system"] = shown;
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": uid, "def": def}),
        );
        assert_eq!(parameters(&doc).as_array().unwrap().len(), count);
        assert_eq!(system(&doc), "openGrid Heavy");
    }
}

#[test]
fn a_pick_of_the_targets_edge_frame_itself_places_as_its_face_does() {
    // The edge frame's joint origin lies in the side face: a click there
    // may take the frame instead of the face (every other click took it in
    // the owner's test); it places by the edge as the face does.
    let b = bench(Transform::IDENTITY);
    let frames = query(
        &b.doc,
        json!({"query": "mount_frames", "occurrence": "Target:1"}),
    );
    let right = frames["frames"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "RightEdge")
        .map(|f| f["feature"].clone())
        .unwrap_or_else(|| panic!("no RightEdge in {frames}"));
    let by_face = b.preview("board-lite", b.at("side1", [280.0, 45.0, -3.0]));
    let by_frame = b.preview(
        "board-lite",
        json!({"at": {"occurrence": "Target:1", "geometry": right, "point": [280.0, 45.0, 0.0]}}),
    );
    for preview in [&by_face, &by_frame] {
        assert_eq!(preview["frame"], "LeftEdge", "{preview}");
        assert_eq!(preview["edge"]["frame"], "RightEdge", "{preview}");
        assert_eq!(preview["edge"]["cell"], 1, "{preview}");
        b.assert_board_at(&world(preview), [280.0, 28.0, 0.0], 4.0);
    }
    // Without a click point: the frame's own cell.
    let at_frame = b.preview(
        "board-lite",
        json!({"at": {"occurrence": "Target:1", "geometry": right}}),
    );
    assert_eq!(at_frame["edge"]["cell"], 0, "{at_frame}");
    // A frame chosen by hand on the frame's plane goes as on any plane.
    let by_hand = b.preview(
        "board-lite",
        json!({"at": {"occurrence": "Target:1", "geometry": right, "point": [280.0, 45.0, 0.0]},
               "frame": "openGrid"}),
    );
    assert_eq!(by_hand["edge"], Value::Null, "{by_hand}");
}

#[test]
fn an_edge_placement_tells_where_the_edges_cells_are() {
    // The zones Place Component draws: the first cell's centre at the
    // frame's height, the ways along the edge and into the board, the pitch.
    let b = bench(Transform::IDENTITY);
    let top = b.preview("board-lite", b.at("side2", [127.0, 56.0, -3.0]));
    let edge = &top["edge"];
    let vec = |key: &str| -> Vec3 {
        std::array::from_fn(|i| edge[key][i].as_f64().unwrap_or_else(|| panic!("{edge}")))
    };
    assert_near(vec("start"), [14.0, 56.0, 0.0]);
    assert_near(vec("along"), [1.0, 0.0, 0.0]);
    assert_near(vec("across"), [0.0, 0.0, -1.0]);
    assert_eq!(edge["pitch"], json!(PITCH));
    assert_eq!(edge["cells"], 10);
    // On a target turned in its assembly, in the design's coordinates.
    let turned = Transform {
        linear: [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]],
        translation: [500.0, 100.0, 30.0],
    };
    let b = bench(turned);
    let right = b.preview("board-lite", b.at("side1", [280.0, 45.0, -3.0]));
    let edge = &right["edge"];
    let vec = |key: &str| -> Vec3 {
        std::array::from_fn(|i| edge[key][i].as_f64().unwrap_or_else(|| panic!("{edge}")))
    };
    assert_near(vec("start"), turned.apply_point([280.0, 14.0, 0.0]));
    assert_near(vec("along"), turned.apply_vector([0.0, 1.0, 0.0]));
    assert_near(vec("across"), turned.apply_vector([0.0, 0.0, -1.0]));
    assert_eq!(edge["cells"], 2);
}

#[test]
fn a_library_components_origins_are_hidden_for_it_alone_unless_asked() {
    use mitcad_model::Folder;
    let mut b = bench(Transform::IDENTITY);
    let component =
        |placed: &Value| -> ComponentUid { placed["component"].as_str().unwrap().parse().unwrap() };
    // Placed from the library: its origin and mount frames hidden, in the
    // insert's own undo step; its frames still place and join.
    let hidden = b.insert("board-lite", b.at("side1", [280.0, 14.0, -7.0]));
    let lite = component(&hidden);
    assert!(!b.doc.folder_shown(lite, Folder::Origins));
    let document = query(&b.doc, json!({"query": "document"}));
    assert_eq!(
        document["display"]["folders"][lite.to_string()]["origins"],
        false,
        "{document}"
    );
    assert_eq!(b.solved(&hidden["joint"]), true);
    // The target, made in the design, and the root keep theirs shown.
    for c in b.doc.assembly().components.iter().filter(|c| c.uid != lite) {
        assert!(b.doc.folder_shown(c.uid, Folder::Origins), "{}", c.uid);
    }
    // Undo takes the component and its setting away; redo brings both.
    b.doc.undo();
    assert!(b.doc.assembly().component(lite).is_none());
    b.doc.redo();
    assert!(!b.doc.folder_shown(lite, Folder::Origins));
    // Shown again from its menu: a command of its own, undone as one.
    command(
        &mut b.doc,
        json!({"cmd": "set_folder_visible", "component": lite.to_string(), "folder": "origins",
               "visible": true}),
    );
    assert!(b.doc.folder_shown(lite, Folder::Origins));
    b.doc.undo();
    assert!(!b.doc.folder_shown(lite, Folder::Origins));
    // Saved and opened: kept.
    let reopened = Document::from_json(&b.doc.to_json(), kernel()).unwrap();
    assert!(!reopened.folder_shown(lite, Folder::Origins));

    // Asked for (Place Component's Show Origins): shown.
    let shown = command(
        &mut b.doc,
        json!({"cmd": "insert_component", "library": library_part("board-full"),
               "show_origins": true, "transform": {"translation": [0, 300, 0]}}),
    );
    assert!(b.doc.folder_shown(component(&shown), Folder::Origins));
    // A design without the setting shows every component's, as before.
    let mut plain = Document::new(kernel());
    plain
        .create_component(Some("Board"), Transform::IDENTITY, true)
        .unwrap();
    let opened = Document::from_json(&plain.to_json(), kernel()).unwrap();
    for c in opened.assembly().components.iter() {
        assert!(opened.folder_shown(c.uid, Folder::Origins));
    }
}

/// Asked for the frame that fits (mitcad#7310), the target still chooses: the
/// edge frame of a board, a foot on a grid, and the first frame on a front.
#[test]
fn boards_and_feet_go_by_the_same_frames_when_the_fitting_one_is_asked_for() {
    let b = bench(Transform::IDENTITY);
    for (component, role, point, frame) in [
        (
            "board-lite",
            "side2",
            [127.0, 56.0, -HEAVY / 2.0],
            "BottomEdge",
        ),
        ("board-lite", "top", [70.0, 14.0, 0.0], "openGrid"),
        ("snap-full", "top", [70.0, 14.0, 0.0], "Snap"),
        ("snap-full", "side2", [127.0, 56.0, -HEAVY / 2.0], "Snap"),
    ] {
        let mount = b.at(role, point);
        let mut fitting = mount.clone();
        fitting["frame_choice"] = json!("fit");
        let before = b.preview(component, mount);
        let mut asked = b.preview(component, fitting);
        assert_eq!(asked["frame"], frame, "{component} on {role}: {asked}");
        assert_eq!(asked["frame_choice"], json!({"by": "kind"}), "{asked}");
        asked.as_object_mut().unwrap().remove("frame_choice");
        assert_eq!(asked, before, "{component} on {role}");
    }
}

#[test]
fn a_foot_takes_the_cell_its_pick_looks_at_on_the_grids_plane() {
    // A snap aimed through the Heavy board (a click on its back face, as
    // through a hole) along the way towards the viewer: the cell where that
    // way meets the grid's plane, not the one under the click.
    let b = bench(Transform::IDENTITY);
    let through = |toward: Option<Vec3>| {
        let mut mount = b.at("bottom", [20.0, 14.0, -HEAVY]);
        if let Some(toward) = toward {
            mount["at"]["toward"] = json!(toward);
        }
        b.preview("snap-full", mount)
    };
    let seen = through(Some([0.8, 0.0, 0.6]));
    assert_eq!(seen["grid"]["cell"], json!([1, 0]), "{seen}");
    assert_eq!(seen["zones"]["cell"], json!([1, 0]), "{seen}");
    assert_eq!(seen["zones"]["cells"], json!([10, 2]), "{seen}");
    assert_eq!(seen["zones"]["problem"], Value::Null, "{seen}");
    assert_eq!(seen["zones"]["fits_system"], true, "{seen}");
    let zones_origin: Vec3 = std::array::from_fn(|i| seen["zones"]["origin"][i].as_f64().unwrap());
    assert_near(zones_origin, [0.0, 0.0, 0.0]);
    // Without the way: the cell under the click, as before.
    let under = through(None);
    assert_eq!(under["grid"]["cell"], json!([0, 0]), "{under}");
}

#[test]
fn the_grids_zones_tell_taken_cells_and_why_a_foot_does_not_fit() {
    let mut b = bench(Transform::IDENTITY);
    let on = |b: &Bench, x: f64| b.at("top", [x, 14.0, 0.0]);
    // A snap on cell (2, 0).
    b.insert("snap-full", on(&b, 70.0));
    // Another aimed at it: refused, the zones still drawn with the cell
    // taken and the reason.
    let preview = query(
        &b.doc,
        json!({"query": "mount_preview", "library": library_part("snap-full"),
               "mount": on(&b, 70.0)}),
    );
    assert_ne!(preview["problems"], json!([]), "{preview}");
    let zones = &preview["zones"];
    assert_eq!(zones["taken"], json!([[2, 0]]), "{preview}");
    assert_eq!(zones["cell"], json!([2, 0]), "{preview}");
    assert!(
        zones["problem"]
            .as_str()
            .unwrap_or_default()
            .contains("is taken by"),
        "{preview}"
    );
    // A free cell beside it fits, the taken one still marked.
    let free = b.preview("snap-full", on(&b, 100.0));
    assert_eq!(free["zones"]["taken"], json!([[2, 0]]), "{free}");
    assert_eq!(free["zones"]["problem"], Value::Null, "{free}");
    // A Lite snap: the grid of another system, dimmed, with the reason.
    let lite = query(
        &b.doc,
        json!({"query": "mount_preview", "library": library_part("snap-lite"),
               "mount": on(&b, 100.0)}),
    );
    assert_eq!(lite["zones"]["fits_system"], false, "{lite}");
    assert_eq!(
        lite["zones"]["problem"],
        "This component is made for another grid system than the grid it is placed on.",
        "{lite}"
    );
    // A board (no foot) has no grid zones.
    let board = b.preview("board-lite", b.at("side1", [280.0, 14.0, -7.0]));
    assert_eq!(board["zones"], Value::Null, "{board}");
}

#[test]
fn a_bin_of_two_cells_turned_shows_its_footprint_on_a_baseplate() {
    let mut doc = Document::new(kernel());
    doc.set_link_resolver(Some(library()));
    let plate = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("baseplate")}),
    );
    let grid = plate["frames"][0]["feature"].clone();
    let preview = query(
        &doc,
        json!({"query": "mount_preview", "library": library_part("bin2x1"),
               "mount": {"at": {"occurrence": plate["occurrence"], "geometry": grid,
                                "point": [63, 42, 5], "toward": [0, 0, 1]},
                         "rotate": "90 deg"}}),
    );
    assert_eq!(preview["problems"], json!([]), "{preview}");
    let zones = &preview["zones"];
    assert_eq!(zones["footprint"], json!([1, 2]), "{preview}");
    assert_eq!(zones["cell"], json!([1, 0]), "{preview}");
    assert_eq!(zones["cells"], json!([3, 2]), "{preview}");
    assert_eq!(zones["pitch"], json!([42.0, 42.0]), "{preview}");
    assert_eq!(preview["grid"]["footprint"], json!([1, 2]), "{preview}");
    assert_eq!(preview["grid"]["cell"], json!([1, 0]), "{preview}");
    let origin: Vec3 = std::array::from_fn(|i| zones["origin"][i].as_f64().unwrap());
    assert_near(origin, [0.0, 0.0, 5.0]);
}
