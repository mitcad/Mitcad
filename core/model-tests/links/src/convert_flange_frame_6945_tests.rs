// SPDX-License-Identifier: MIT
//! Convert to Features of a part whose mount frame a flange runs to
//! (mitcad#6945), with the mock kernel and its bent sheets. A derived part in
//! a component of the design, whose component can hold sheets beside it (one
//! inserted as a linked component changes only with its file), its frames
//! slanting both to the walls and to the edges of those sheets. A flange
//! reads a frame as a point, its origin, and a joint origin as its plane, and
//! these reach a wall and cross an edge at different places.
//!
//! - A flange whose length runs to the frame, and one whose width runs
//!   between the frame and a point, have the same length and width once the
//!   joint origin stands for the frame, in the design opened from its file
//!   too.
//! - Flanges made to a joint origin at the same place still read its plane.
//! - A contour flange's width between the frame and a point stays on its
//!   edge, which the joint origin's plane would leave.
//! - Undo gives the old state back.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::*;

use super::purchased_items_tests::command;

const V1: &str = "1111111111111111111111111111111111111111";

fn kernel() -> MockKernel {
    MockKernel {
        bent_sheets: true,
        ..MockKernel::default()
    }
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> FeatureUid {
    let made = run(doc, json!({"cmd": "add_feature", "def": def}));
    made["uid"].as_str().unwrap().parse().unwrap()
}

/// A joint origin whose z axis leans from +Z towards +X.
fn slanted(origin: [f64; 3]) -> Value {
    json!({"type": "joint_origin",
           "geometry": {"origin": origin, "normal": [0.6, 0, 0.8], "x_axis": [0.8, 0, -0.6]}})
}

const END_A: [f64; 3] = [80.0, -5.0, 30.0];
const END_B: [f64; 3] = [120.0, -5.0, 30.0];

/// A block `Height` high, its option, with the frames `end_a` and `end_b`.
fn fitting() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Height", "expression": "40 mm"}),
    );
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [-60, -60], "length": 20, "width": 20,
               "height": "Height", "operation": "new_body"}),
    );
    for (name, origin) in [("end_a", END_A), ("end_b", END_B)] {
        let mut frame = slanted(origin);
        frame["mount"] = json!({"name": name, "kind": "face"});
        add(&mut doc, frame);
    }
    doc
}

/// A 100 x 80 sheet, 1 mm thick, of its own: its body and its edge y = 0.
fn sheet(doc: &mut Document<MockKernel>, rules: FeatureUid) -> (BodyUid, Value) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(100.0), &num(80.0))
        .unwrap()
        .region;
    let face = add(
        doc,
        json!({"type": "sheet_face", "rules": rules,
               "profiles": [{"sketch": sketch, "region": region}]}),
    );
    let edge = json!({"panel": {"feature": face, "slot": 0},
                      "curve": {"type": "sketch", "sketch": sketch, "segment": "c1[c4,c2]"}});
    (BodyUid::new(face, 0), edge)
}

/// A flange square to a sheet of its own.
struct Flange {
    body: BodyUid,
    uid: FeatureUid,
}

impl Flange {
    fn new(
        doc: &mut Document<MockKernel>,
        rules: FeatureUid,
        length: Value,
        width: Option<Value>,
    ) -> Self {
        let (body, edge) = sheet(doc, rules);
        let mut def = json!({"type": "sheet_flange", "body": body, "boundary": edge,
                             "angle": std::f64::consts::FRAC_PI_2, "length": length,
                             "position": "edge"});
        if let Some(width) = width {
            def["width"] = width;
        }
        let uid = add(doc, def);
        Self { body, uid }
    }

    /// Its length runs to `pick`.
    fn long(doc: &mut Document<MockKernel>, rules: FeatureUid, pick: &Value) -> Self {
        let length = json!({"mode": "tangent", "value": 10, "to": pick});
        Self::new(doc, rules, length, None)
    }

    /// Its width runs between `pick` and a point 10 mm past the edge's end.
    fn wide(doc: &mut Document<MockKernel>, rules: FeatureUid, pick: &Value) -> Self {
        let length = json!({"mode": "tangent", "value": 15});
        let width = json!({"type": "between", "from": pick, "to": {"point": [-10, 0, 0]}});
        Self::new(doc, rules, length, Some(width))
    }

    /// The wall's length and width, as the sheet has it.
    fn wall(&self, doc: &Document<MockKernel>, what: &str) -> [f64; 2] {
        assert_eq!(doc.status(self.uid), Some(&FeatureStatus::Ok), "{what}");
        let asked = json!({"query": "sheet_state", "body": self.body}).to_string();
        let state: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
        assert_eq!(state["status"], "valid", "{what}: {state}");
        let own = json!(self.uid);
        let wall = state["panels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"]["feature"] == own)
            .unwrap_or_else(|| panic!("{what}: {state}"));
        let ends: Vec<[f64; 2]> = wall["region"]["loops"][0]["segments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| std::array::from_fn(|i| s["geometry"]["start"][i].as_f64().unwrap()))
            .collect();
        std::array::from_fn(|i| {
            let along = ends.iter().map(|p| p[i]);
            along.clone().fold(f64::NEG_INFINITY, f64::max) - along.fold(f64::INFINITY, f64::min)
        })
    }
}

fn assert_near(got: [f64; 2], want: [f64; 2], what: &str) {
    assert!(
        got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-6),
        "{what}: {got:?}, not {want:?}"
    );
}

/// A feature's definition as the `feature` query writes it.
fn written(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    answer["def"].clone()
}

/// What the mock kernel stops a contour flange with once its section and
/// width are read: it cuts no panel back.
fn reaches_the_kernel(doc: &Document<MockKernel>, uid: FeatureUid, what: &str) {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => assert!(
            error
                .message
                .contains("does not support sheet domain trimming"),
            "{what}: {}",
            error.message
        ),
        other => panic!("{what}: {other:?}"),
    }
}

/// The library of the fitting.
struct Fittings;

impl LinkResolver for Fittings {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: fitting().to_json(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-fittings".to_owned(),
            url: "https://example.org/fittings.git".to_owned(),
            library_name: "Test fittings".to_owned(),
            component: request.component.clone(),
            authors: vec!["Fitting makers".to_owned()],
            path: "parts/fitting.mitcad".to_owned(),
            name: "Fitting".to_owned(),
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

/// A design with a component of its own, active, that holds a derived part
/// made from the source an inserted fitting left in the design; the
/// component, the part, and sheet rules in the component.
fn inserted() -> (Document<MockKernel>, ComponentUid, FeatureUid, FeatureUid) {
    let mut doc = Document::new(kernel());
    doc.set_link_resolver(Some(Arc::new(Fittings)));
    run(
        &mut doc,
        json!({"cmd": "insert_component", "name": "Fitting",
               "library": {"id": "test-fittings", "url": "https://example.org/fittings.git",
                           "rev": V1, "component": "fitting"},
               "parameters": {"Height": "41 mm"}}),
    );
    let source = doc.state().library_sources.iter().next().unwrap().id;
    let (component, _) = doc
        .create_component(Some("Bracket"), Transform::translation([0.0; 3]), true)
        .unwrap();
    let part = add(
        &mut doc,
        json!({"type": "derived_part", "source": source, "parameters": {"Height": "42 mm"}}),
    );
    assert_eq!(doc.derived_part_of(component), Some(part));
    let rules = add(
        &mut doc,
        json!({"type": "sheet_rules", "thickness": 1, "bend_radius": 1,
               "allowance": {"type": "k_factor", "k": 0.44}, "reference_side": "front",
               "bend_relief": {"type": "rectangular", "width": 1, "depth": 2},
               "corner_relief": {"type": "tear", "width": 1, "depth": 2}}),
    );
    (doc, component, part, rules)
}

fn convert(doc: &mut Document<MockKernel>, component: ComponentUid, part: FeatureUid) {
    let answer = run(
        doc,
        json!({"cmd": "convert_derived_part", "component": component.to_string()}),
    );
    assert!(doc.feature(part).is_none(), "{answer}");
}

#[test]
fn flanges_to_a_slanted_frame_keep_their_size_and_those_to_a_joint_origin_theirs() {
    let (mut doc, component, part, rules) = inserted();
    let frame = json!({"mount": format!("{part}:mount(end_b)")});
    let origin = json!(add(&mut doc, slanted(END_B)));

    let long = Flange::long(&mut doc, rules, &frame);
    let wide = Flange::wide(&mut doc, rules, &frame);
    let long_origin = Flange::long(&mut doc, rules, &origin);
    let wide_origin = Flange::wide(&mut doc, rules, &origin);

    // The bend's outer surface ends 2 mm above the sheet's front, the frame
    // is 30 mm above it and 20 mm past the edge's other end.
    let to_plane = long_origin.wall(&doc, "a length to a joint origin");
    let between_planes = wide_origin.wall(&doc, "a width to a joint origin");
    let check = |doc: &Document<MockKernel>, what: &str| {
        assert_near(long.wall(doc, what), [28.0, 100.0], what);
        assert_near(wide.wall(doc, what), [15.0, 130.0], what);
        assert_near(long_origin.wall(doc, what), to_plane, what);
        assert_near(wide_origin.wall(doc, what), between_planes, what);
    };
    check(&doc, "before");
    // The plane is reached elsewhere, so a wrong reading shows.
    assert!((to_plane[0] - 28.0).abs() > 1.0, "{to_plane:?}");
    assert!(
        (between_planes[1] - 130.0).abs() > 1.0,
        "{between_planes:?}"
    );
    let before = doc.to_json();
    let kept = [long_origin.uid, wide_origin.uid].map(|uid| written(&doc, uid));

    convert(&mut doc, component, part);
    check(&doc, "converted");
    // The joint origin that stands for the frame is read as a point; the
    // definitions that named one before are as they were.
    let length = written(&doc, long.uid)["length"].clone();
    assert!(length["to"].is_string(), "{length}");
    assert_eq!(length["to_point"], true, "{length}");
    let width = written(&doc, wide.uid)["width"].clone();
    assert_eq!(width["from"], length["to"], "{width}");
    assert_eq!(width["from_point"], true, "{width}");
    assert!(width.get("to_point").is_none(), "{width}");
    assert_eq!(
        [long_origin.uid, wide_origin.uid].map(|uid| written(&doc, uid)),
        kept
    );

    let mut opened = Document::from_json(&doc.to_json(), kernel()).unwrap();
    opened.recompute();
    check(&opened, "opened");

    assert_eq!(doc.undo().as_deref(), Some("Convert to Features"));
    assert_eq!(doc.to_json(), before);
    check(&doc, "undone");
}

#[test]
fn a_contour_flange_between_a_slanted_frame_and_a_point_stays_on_its_edge() {
    let (mut doc, component, part, rules) = inserted();
    let frame = json!({"mount": format!("{part}:mount(end_a)")});
    let origin = json!(add(&mut doc, slanted(END_A)));

    // The section: one line up from the edge's corner on the sheet's front,
    // in the plane x = 0 (its sketch's x is -z).
    let section = doc.add_sketch(SketchPlane::Yz).unwrap().uid;
    run(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": section, "start": [0, 0], "end": [-20, 0]}),
    );
    let mut contour = |extent: Value| {
        let (body, edge) = sheet(&mut doc, rules);
        add(
            &mut doc,
            json!({"type": "sheet_contour_flange", "body": body, "boundary": edge,
                   "sketch": section, "curves": ["c1"], "extent": extent}),
        )
    };
    let point = json!({"point": [10, 0, 0]});
    let between = contour(json!({"type": "between", "from": point, "to": frame}));
    let from = contour(json!({"type": "width", "width": 12, "from": frame}));
    // The plane of a joint origin there crosses the edge's line past its end.
    let past = contour(json!({"type": "between", "from": point, "to": origin}));

    let check = |doc: &Document<MockKernel>, what: &str| {
        reaches_the_kernel(doc, between, what);
        reaches_the_kernel(doc, from, what);
        match doc.status(past) {
            Some(FeatureStatus::Failed(error)) => assert!(
                error.message.contains("runs past an end of its edge"),
                "{what}: {}",
                error.message
            ),
            other => panic!("{what}: {other:?}"),
        }
    };
    check(&doc, "before");
    convert(&mut doc, component, part);
    check(&doc, "converted");
    let extent = written(&doc, between)["extent"].clone();
    assert!(extent["to"].is_string(), "{extent}");
    assert_eq!(extent["to_point"], true, "{extent}");
    assert!(extent.get("from_point").is_none(), "{extent}");
    let extent = written(&doc, from)["extent"].clone();
    assert!(extent["from"].is_string(), "{extent}");
    assert_eq!(extent["from_point"], true, "{extent}");
    let extent = written(&doc, past)["extent"].clone();
    assert!(extent.get("to_point").is_none(), "{extent}");
}
