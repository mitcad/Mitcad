// SPDX-License-Identifier: MIT
//! Mount frames whose values follow the design's parameters (mitcad#2691)
//! with the mock kernel and a library in memory: a cable tray whose grid
//! of slots is `Cols` x `Rows` cells of `Pitch`, a divider placed on a
//! slot that stays there when the tray grows and the new slots that take
//! dividers, cells that are no whole number refused (and failing the
//! frame when a parameter change brings them in), a linked tray whose
//! frame has the cells of its row, a frame of numbers read and saved as
//! before, and a placement's preview of a part inserted with options whose
//! frame has the cells of those options.
//!
//! The mock's blocks are boxes from their sketch's corner.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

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

/// A box `size` from the origin in the active component.
fn block(doc: &mut Document<MockKernel>, size: [f64; 3]) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], size[2], "new_body", &[]), None)
        .unwrap();
}

/// A joint origin on a fixed plane with a mount; its uid.
fn frame(doc: &mut Document<MockKernel>, origin: Vec3, normal: Vec3, mount: Value) -> Value {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": origin, "normal": normal, "x_axis": [1, 0, 0]},
            "mount": mount}}),
    )["uid"]
        .clone()
}

/// The tray's parameters: 3 x 2 slots of 20 mm.
fn tray_parameters(doc: &mut Document<MockKernel>) {
    for parameter in [
        json!({"cmd": "add_parameter", "name": "Cols", "expression": "3", "unit": ""}),
        json!({"cmd": "add_parameter", "name": "Rows", "expression": "2", "unit": ""}),
        json!({"cmd": "add_parameter", "name": "Pitch", "expression": "20 mm"}),
    ] {
        command(doc, parameter);
    }
}

/// The tray's grid: `Cols` x `Rows` slots of `Pitch` on its top.
fn slots() -> Value {
    json!({"name": "slots", "kind": "grid", "pitch": ["Pitch", "Pitch"], "cells": ["Cols", "Rows"]})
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
            library: "test-trays".to_owned(),
            url: "https://example.org/trays.git".to_owned(),
            library_name: "Test trays".to_owned(),
            component: request.component.clone(),
            authors: vec!["Tray makers".to_owned()],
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

fn library_part(component: &str) -> Value {
    json!({"id": "test-trays", "url": "https://example.org/trays.git", "rev": V1,
           "component": component})
}

/// A divider standing on one slot of 20 mm: a block 20 x 20 x 30, its
/// foot in the middle of its bottom.
fn divider() -> String {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, [20.0, 20.0, 30.0]);
    frame(
        &mut doc,
        [10.0, 10.0, 0.0],
        [0.0, 0.0, -1.0],
        json!({"name": "foot", "kind": "foot", "footprint": [1, 1], "pitch": [20, 20]}),
    );
    doc.to_json()
}

/// A tray whose slots follow `Cols` in two rows of a configuration
/// (`narrow`: 3, `wide`: 5).
fn configured_tray() -> String {
    let mut doc = Document::new(MockKernel::default());
    tray_parameters(&mut doc);
    block(&mut doc, [100.0, 40.0, 5.0]);
    frame(&mut doc, [0.0, 0.0, 5.0], [0.0, 0.0, 1.0], slots());
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "selectors": ["Width"], "parameters": ["Cols"], "default": "narrow",
            "rows": [{"name": "narrow", "select": {"Width": "3"}, "values": {"Cols": "3"}},
                     {"name": "wide", "select": {"Width": "5"}, "values": {"Cols": "5"}}]}}),
    );
    doc.to_json()
}

/// A tray of no configuration whose slots follow its parameters, 3 x 2.
fn plain_tray() -> String {
    let mut doc = Document::new(MockKernel::default());
    tray_parameters(&mut doc);
    block(&mut doc, [60.0, 40.0, 5.0]);
    frame(&mut doc, [0.0, 0.0, 5.0], [0.0, 0.0, 1.0], slots());
    doc.to_json()
}

fn library() -> Arc<Parts> {
    let mut designs = BTreeMap::new();
    designs.insert("divider".to_owned(), ("Divider".to_owned(), divider()));
    designs.insert("tray".to_owned(), ("Tray".to_owned(), configured_tray()));
    designs.insert(
        "plain_tray".to_owned(),
        ("Plain tray".to_owned(), plain_tray()),
    );
    Arc::new(Parts { designs })
}

/// A design with the tray's parameters and a component `Tray` (`Tray:1`, a
/// block 60 x 40 x 5) whose grid follows them; the root is active.
struct Bench {
    doc: Document<MockKernel>,
    grid: Value,
}

fn bench() -> Bench {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library()));
    tray_parameters(&mut doc);
    doc.create_component(Some("Tray"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, [60.0, 40.0, 5.0]);
    let grid = frame(&mut doc, [0.0, 0.0, 5.0], [0.0, 0.0, 1.0], slots());
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Bench { doc, grid }
}

impl Bench {
    fn on(&self, point: Vec3) -> Value {
        json!({"occurrence": "Tray:1", "geometry": self.grid, "point": point})
    }

    fn tray_frame(&self) -> Value {
        let listed = query(
            &self.doc,
            json!({"query": "mount_frames", "occurrence": "Tray:1"}),
        );
        listed["frames"][0].clone()
    }

    fn placement(&self, occurrence: &Value) -> Transform {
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

    /// A divider placed by its foot where `point` is on the tray's grid.
    fn place(&mut self, point: Vec3) -> Result<Value, String> {
        let at = self.on(point);
        let command = json!({"cmd": "insert_component", "library": library_part("divider"),
                             "mount": {"at": at}});
        match self.doc.command(&command.to_string()) {
            Ok(result) => Ok(serde_json::from_str(&result).unwrap()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&mut self, name: &str, expression: &str) {
        command(
            &mut self.doc,
            json!({"cmd": "set_parameter", "name": name, "expression": expression}),
        );
    }
}

#[test]
fn a_trays_grid_follows_its_parameters_and_its_dividers_stay_on_their_slots() {
    let mut b = bench();
    let listed = b.tray_frame();
    assert_eq!(listed["name"], "slots");
    assert_eq!(listed["cells"], json!([3, 2]));
    assert_eq!(listed["pitch"], json!([20.0, 20.0]));

    // A divider clicked on slot (1, 0).
    let first = b.place([30.0, 10.0, 5.0]).unwrap();
    assert_eq!(first["mount"]["grid"]["cell"], json!([1, 0]));
    assert_eq!(first["mount"]["grid"]["cells"], json!([3, 2]));
    let at = b.placement(&first["occurrence"]).translation;
    assert_near(at, [20.0, 0.0, 5.0]);
    // A click past the last of 3 slots takes the last one, (2, 0).
    let past = json!({"query": "mount_preview", "library": library_part("divider"),
                      "mount": {"at": b.on([70.0, 10.0, 5.0])}});
    assert_eq!(query(&b.doc, past.clone())["grid"]["cell"], json!([2, 0]));

    // Four columns: the frame has them, the divider stays on its slot and
    // its joint holds, the new slot (3, 0) takes a divider, (1, 0) is
    // still taken.
    b.set("Cols", "4");
    assert_eq!(b.tray_frame()["cells"], json!([4, 2]));
    assert_eq!(b.solved(&first["joint"]), true);
    let at = b.placement(&first["occurrence"]).translation;
    assert_near(at, [20.0, 0.0, 5.0]);
    let preview = query(&b.doc, past);
    assert_eq!(preview["grid"]["cell"], json!([3, 0]), "{preview}");
    assert_eq!(preview["grid"]["cells"], json!([4, 2]), "{preview}");
    let error = b.place([30.0, 10.0, 5.0]).unwrap_err();
    assert!(
        error.contains("the cell (2, 1) of Tray:1's grid is taken by Divider:1"),
        "{error}"
    );
    let last = b.place([70.0, 10.0, 5.0]).unwrap();
    assert_eq!(last["mount"]["grid"]["cell"], json!([3, 0]));
    let at = b.placement(&last["occurrence"]).translation;
    assert_near(at, [60.0, 0.0, 5.0]);

    // Another pitch: the frame has it, and a divider of 20 mm no longer
    // fits the slots.
    b.set("Pitch", "25 mm");
    assert_eq!(b.tray_frame()["pitch"], json!([25.0, 25.0]));
    let preview = query(
        &b.doc,
        json!({"query": "mount_preview", "library": library_part("divider"),
               "mount": {"at": b.on([60.0, 35.0, 5.0])}}),
    );
    assert!(
        preview["problems"][0]
            .as_str()
            .unwrap_or_default()
            .contains("Divider stands on a grid of 20 × 20 mm; Tray:1's grid is 25 × 25 mm"),
        "{preview}"
    );
}

#[test]
fn cells_that_are_no_whole_number_are_refused_and_fail_the_frame_when_they_come() {
    let mut b = bench();
    let add = |mount: Value| {
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
               "mount": mount}})
    };
    // A number, and an expression that gives none.
    let error = refused(
        &mut b.doc,
        add(json!({"name": "half", "kind": "grid", "pitch": [20, 20], "cells": [2.5, 1]})),
    );
    assert!(
        error.contains("a grid's cells along x must be a whole number, got 2.5"),
        "{error}"
    );
    let error = refused(
        &mut b.doc,
        add(json!({"name": "half", "kind": "grid", "pitch": [20, 20], "cells": ["Cols / 2", 1]})),
    );
    assert!(
        error.contains("a grid's cells along x must be a whole number, got 1.5")
            && error.contains("floor(…) or round(…)"),
        "{error}"
    );
    let error = refused(
        &mut b.doc,
        add(json!({"name": "feet", "kind": "foot", "footprint": [1, "Rows - 2"]})),
    );
    assert!(
        error.contains("a foot covers at least one cell each way"),
        "{error}"
    );
    // A length is no count.
    let error = refused(
        &mut b.doc,
        add(json!({"name": "half", "kind": "grid", "pitch": [20, 20], "cells": ["Pitch", 1]})),
    );
    assert!(error.contains("parameter Pitch is a length"), "{error}");
    // Made whole, it is taken.
    command(
        &mut b.doc,
        add(json!({"name": "half", "kind": "grid", "pitch": [20, 20],
                   "cells": ["floor(Cols / 2)", 1]})),
    );

    // A parameter change that gives cells of 2.5 fails the tray's frame
    // with the reason; the frame is not listed until they are whole again.
    let grid: FeatureUid = b.grid.as_str().unwrap().parse().unwrap();
    b.set("Cols", "2.5");
    let error = b
        .doc
        .status(grid)
        .and_then(|s| s.error())
        .unwrap_or_default()
        .to_owned();
    assert!(
        error.contains("mount: a grid's cells along x must be a whole number, got 2.5"),
        "{error}"
    );
    let listed = query(
        &b.doc,
        json!({"query": "mount_frames", "occurrence": "Tray:1"}),
    );
    assert_eq!(listed["frames"], json!([]), "{listed}");
    b.set("Cols", "5");
    assert!(b.doc.status(grid).unwrap().is_ok());
    assert_eq!(b.tray_frame()["cells"], json!([5, 2]));
}

#[test]
fn a_frame_of_numbers_reads_and_saves_as_before_and_one_of_parameters_keeps_their_names() {
    let mut doc = Document::new(MockKernel::default());
    tray_parameters(&mut doc);
    // As a design from before mitcad#2691 has it.
    let numbers = json!({"name": "grid", "kind": "grid", "pitch": [20.0, 20.0], "cells": [3, 2]});
    let plain = frame(&mut doc, [0.0; 3], [0.0, 0.0, 1.0], numbers.clone());
    let named = frame(&mut doc, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0], slots());
    let mount = |text: &str, uid: &Value| -> Value {
        let file: Value = serde_json::from_str(text).unwrap();
        file["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["uid"] == *uid)
            .map(|f| f["mount"].clone())
            .unwrap_or_else(|| panic!("no feature {uid}"))
    };
    let text = doc.to_json();
    assert_eq!(mount(&text, &plain), numbers);
    assert_eq!(mount(&text, &named), slots());

    // Opened and saved again: the same.
    let mut reopened = Document::from_json(&text, MockKernel::default()).unwrap();
    let again = reopened.to_json();
    assert_eq!(mount(&again, &plain), numbers);
    assert_eq!(mount(&again, &named), slots());
    let uid: FeatureUid = plain.as_str().unwrap().parse().unwrap();
    let FeatureDef::JointOrigin(def) = &reopened.feature(uid).unwrap().def else {
        panic!("a joint origin");
    };
    let spec = def.mount.clone().unwrap();
    assert_eq!(spec.cell_counts(), Some([3, 2]));
    assert_eq!(spec.pitch_mm(), Some([20.0, 20.0]));
    assert!(!spec.has_params());

    // The reopened frame still follows its parameters.
    command(
        &mut reopened,
        json!({"cmd": "set_parameter", "name": "Rows", "expression": "3"}),
    );
    let listed = query(&reopened, json!({"query": "mount_frames"}));
    let frames = listed["frames"].as_array().unwrap();
    let cells = |name: &str| {
        frames
            .iter()
            .find(|f| f["name"] == name)
            .map(|f| f["cells"].clone())
    };
    assert_eq!(cells("grid"), Some(json!([3, 2])), "{listed}");
    assert_eq!(cells("slots"), Some(json!([3, 3])), "{listed}");
}

#[test]
fn a_linked_trays_frame_has_the_cells_of_its_row() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library()));
    let tray = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("tray")}),
    );
    assert_eq!(tray["frames"][0]["name"], "slots");
    assert_eq!(tray["frames"][0]["cells"], json!([3, 2]), "{tray}");
    command(
        &mut doc,
        json!({"cmd": "update_library_parts", "changes": [
            {"component": tray["component"], "config": "wide"}]}),
    );
    // By its uid: the update may name the component after its new row.
    let listed = query(
        &doc,
        json!({"query": "mount_frames", "occurrence": tray["occurrence"]}),
    );
    assert_eq!(listed["frames"][0]["cells"], json!([5, 2]), "{listed}");
    // Its joint origin has the numbers, not the source's parameters.
    let uid: FeatureUid = tray["frames"][0]["feature"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let FeatureDef::JointOrigin(def) = &doc.feature(uid).unwrap().def else {
        panic!("a joint origin");
    };
    let spec = def.mount.clone().unwrap();
    assert!(!spec.has_params());
    assert_eq!(spec.cell_counts(), Some([5, 2]));
}

#[test]
fn a_placements_preview_of_a_part_with_options_has_the_frames_of_those_options() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library()));
    let cells = |doc: &Document<MockKernel>, fields: Value| {
        let mut request = fields;
        request["query"] = json!("mount_preview");
        let preview = query(doc, request);
        assert_eq!(preview["problems"], json!([]), "{preview}");
        preview["frames"][0]["cells"].clone()
    };
    // As the source has it, and with the options an insert gives it (the
    // fields Place Component sends: insert_component's).
    assert_eq!(
        cells(&doc, json!({"library": library_part("plain_tray")})),
        json!([3, 2])
    );
    let with_options = json!({"library": library_part("plain_tray"), "link": true,
                              "parameters": {"Cols": "4", "Rows": "3"}});
    assert_eq!(cells(&doc, with_options), json!([4, 3]));
    // An option bound to this design's parameters reads them now.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Across", "expression": "5", "unit": ""}),
    );
    assert_eq!(
        cells(
            &doc,
            json!({"library": library_part("plain_tray"), "parameters": {"Cols": "Across"}})
        ),
        json!([5, 2])
    );
    // A library part's row is its own, with options or without.
    let mut wide = library_part("tray");
    wide["config"] = json!("wide");
    assert_eq!(cells(&doc, json!({"library": wide.clone()})), json!([5, 2]));
    assert_eq!(
        cells(&doc, json!({"library": wide, "parameters": {}})),
        json!([5, 2])
    );
    // The component inserted has the frame the preview showed.
    let tray = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("plain_tray"),
               "parameters": {"Cols": "4", "Rows": "3"}}),
    );
    assert_eq!(tray["frames"][0]["cells"], json!([4, 3]), "{tray}");
    // A name the part has no parameter of is refused, as by the insert.
    let preview = doc.query(
        &json!({"query": "mount_preview", "library": library_part("plain_tray"),
                "parameters": {"Nope": "1"}})
        .to_string(),
    );
    let error = preview.expect_err("an unknown parameter");
    assert!(
        error.to_string().contains("has no parameter Nope"),
        "{error}"
    );
}
