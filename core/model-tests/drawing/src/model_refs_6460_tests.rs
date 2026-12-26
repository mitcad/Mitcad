// SPDX-License-Identifier: MIT
//! What a drawing's sheet and a cut sheet name of the model follows it
//! (mitcad#6460), on the mock kernel: the hatching chosen for a body and
//! for an occurrence, the edge a local section's depth is measured to, and
//! a cut sheet's part with its face and the sketch marked on it, when their
//! occurrence moves to another parent (or is refused where they would lose
//! it), when their component is copied with its drawings, when their
//! occurrence is made unique, when its history
//! is discarded or a link takes its place (its bodies and faces get new
//! names), and when another component replaces it. That no kind of
//! reference is left out is tested on every kind at once in
//! `core/model/src/drawing/model_refs.rs`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::def::Drawing;
use mitcad_model::ids::{BodyUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A component of the root with a block of its own (`sketch` its sketch's
/// uid to be) at `x`; its occurrence. The root is active afterwards.
fn block(doc: &mut Document<MockKernel>, name: &str, sketch: &str, x: i32) -> String {
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0],
             "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    made["occurrence"].as_str().unwrap().to_owned()
}

/// What the drawing D1 and the cut sheet D2 name of a component's block.
#[derive(Debug, Clone, PartialEq)]
struct Names {
    /// Where it is placed, from the drawings' component; None when it is
    /// that component's own.
    path: Option<String>,
    body: String,
    edge: String,
    face: String,
    /// The sketch marked on the cut sheet's part.
    sketch: String,
}

impl Names {
    /// The names of Plate's block (F1, F2) placed at `path`.
    fn of_plate(doc: &Document<MockKernel>, path: Option<&str>) -> Self {
        let body: BodyUid = "F2.b0".parse().unwrap();
        let shape = doc.body_shape(body).unwrap();
        let edges = doc.kernel().edges(shape).unwrap();
        Self {
            path: path.map(str::to_owned),
            body: body.to_string(),
            edge: edges.into_iter().find_map(|e| e.name).unwrap(),
            face: shape.faces[0].to_string(),
            sketch: "F1".to_owned(),
        }
    }

    /// The same names where the block's sketch and extrusion are `sketch`
    /// and `extrude`.
    fn renamed(&self, sketch: &str, extrude: &str) -> Self {
        let new = |name: &str| name.replace("F2:", &format!("{extrude}:"));
        Self {
            path: self.path.clone(),
            body: format!("{extrude}.b0"),
            edge: new(&self.edge),
            face: new(&self.face),
            sketch: sketch.to_owned(),
        }
    }

    /// Everything the two drawings below say of the block, as they keep it.
    fn kept(&self) -> Value {
        let path = &self.path;
        json!({
            "hatched": [self.body, path],
            "not_sectioned": path,
            "depth": [self.body, path, self.edge],
            "part": [self.body, path, self.face],
            "mark": self.sketch,
        })
    }
}

/// The drawing at this place in the design's list as the design keeps it.
fn stored(doc: &Document<MockKernel>, drawing: usize) -> Value {
    serde_json::to_value(&doc.drawings()[drawing]).unwrap()
}

/// What the drawings at these places in the design say of the block
/// ([`Names::kept`]).
fn kept(doc: &Document<MockKernel>, drawing: usize, cut_sheet: usize) -> Value {
    let sheet = &stored(doc, drawing)["sheets"][0];
    let hatches = &sheet["hatches"];
    let depth = &sheet["views"][0]["local_sections"][0]["depth_from"]["pick"];
    let part = &stored(doc, cut_sheet)["cut_sheet"]["parts"][0];
    json!({
        "hatched": [hatches[0]["body"], hatches[0]["occurrence"]],
        "not_sectioned": hatches[1]["occurrence"],
        "depth": [depth["body"], depth["occurrence"], depth["edge"]],
        "part": [part["body"], part["occurrence"], part["face"]],
        "mark": part["marks"][0]["sketch"],
    })
}

/// A drawing D1 of `component` (a front view and the one to its right) and
/// a cut sheet D2 of it that name the block `names`: its hatching and, where
/// an occurrence places it, that the occurrence is not sectioned; the depth
/// of a local section of the front view, by an edge of it; a part, with the
/// face it is seen along and its sketch engraved on it.
fn drawn(doc: &mut Document<MockKernel>, component: &str, names: &Names) {
    command(
        doc,
        json!([
            {"cmd": "add_drawing", "component": component, "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "at": [100, 120], "scale": "1:1"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
             "side": "right"},
            {"cmd": "add_cut_sheet", "component": component},
        ]),
    );
    let on = |mut fields: Value| {
        if let Some(path) = &names.path {
            fields["occurrence"] = json!(path);
        }
        fields
    };
    let mut hatches = vec![on(json!({"body": names.body, "angle": 135}))];
    if names.path.is_some() {
        hatches.push(on(json!({"sectioned": false})));
    }
    let mut value = stored(doc, 0);
    value["sheets"][0]["hatches"] = json!(hatches);
    value["sheets"][0]["views"][0]["local_sections"] = json!([{
        "boundary": [[0, 0], [10, 0], [10, 3], [0, 3]], "depth": 5,
        "depth_from": {"view": 2,
                       "pick": on(json!({"body": names.body, "edge": names.edge}))},
    }]);
    keep(doc, value);
    let mut value = stored(doc, 1);
    value["cut_sheet"]["parts"] = json!([on(json!({
        "id": 1, "body": names.body, "face": names.face, "place": [100, 100],
        "marks": [{"sketch": names.sketch, "kind": "engrave"}],
    }))]);
    keep(doc, value);
    assert_eq!(kept(doc, 0, 1), names.kept());
}

/// The drawing `value` is, kept as it says.
fn keep(doc: &mut Document<MockKernel>, value: Value) {
    let changed: Drawing = serde_json::from_value(value).unwrap();
    doc.set_drawing(changed.uid, format!("Edit {}", changed.name), changed)
        .unwrap();
}

/// Plate (O1, F1 and F2) and Holder (O2, F3 and F4) in the root, and the
/// root's drawings naming Plate's block.
fn plate_and_holder() -> (Document<MockKernel>, Names) {
    let mut doc = Document::new(MockKernel::default());
    assert_eq!(block(&mut doc, "Plate", "F1", 0), "O1");
    assert_eq!(block(&mut doc, "Holder", "F3", 100), "O2");
    let names = Names::of_plate(&doc, Some("O1"));
    drawn(&mut doc, "C0", &names);
    (doc, names)
}

/// The cut sheet's only part is found, not missing.
fn part_is_there(doc: &Document<MockKernel>, cut_sheet: &str) {
    let answer = doc
        .query(&json!({"query": "cut_sheet", "drawing": cut_sheet}).to_string())
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["parts"][0]["missing"], false, "{answer}");
}

#[test]
fn hatching_depths_and_cut_parts_follow_an_occurrence_to_another_parent() {
    let (mut doc, names) = plate_and_holder();
    part_is_there(&doc, "D2");
    let moved = command(
        &mut doc,
        json!({"cmd": "reparent_occurrence", "occurrence": "O1", "parent": "O2"}),
    );
    let there = Names {
        path: Some("O2/O1".to_owned()),
        ..names.clone()
    };
    assert_eq!(kept(&doc, 0, 1), there.kept());
    part_is_there(&doc, "D2");
    // Both drawings are said to have followed.
    for name in ["Drawing1", "CutSheet1"] {
        assert!(
            moved["updated"]
                .as_array()
                .unwrap()
                .iter()
                .any(|u| u == name),
            "{moved}"
        );
    }
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kept(&doc, 0, 1), names.kept());
}

#[test]
fn a_component_s_cut_sheet_refuses_a_move_of_its_part_out_of_it() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Assembly"}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "create_component", "name": "Plate"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
             "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
            {"cmd": "add_cut_sheet", "component": "Assembly"},
        ]),
    );
    // Assembly's cut sheet names Plate by its path from Assembly.
    let mut value = stored(&doc, 0);
    value["cut_sheet"]["parts"] =
        json!([{"id": 1, "body": "F2.b0", "occurrence": "O2", "place": [100, 100]}]);
    keep(&mut doc, value);
    let before = doc.to_json();
    let error = doc
        .command(
            &json!({"cmd": "reparent_occurrence", "occurrence": "O1/O2", "parent": ""}).to_string(),
        )
        .expect_err("the cut sheet would lose its part")
        .to_string();
    assert!(
        error.contains("CutSheet1 of Assembly: its parts lead through"),
        "{error}"
    );
    assert_eq!(doc.to_json(), before);
}

#[test]
fn a_copied_component_s_drawings_name_the_copy() {
    let mut doc = Document::new(MockKernel::default());
    let plate = block(&mut doc, "Plate", "F1", 0);
    let names = Names::of_plate(&doc, None);
    drawn(&mut doc, "Plate", &names);
    let copy = command(&mut doc, json!({"cmd": "paste_new", "occurrence": plate}));
    let component = copy["component"].as_str().unwrap();
    let uid = |kind: &str| {
        doc.features()
            .find(|f| f.component.to_string() == component && f.def.type_name() == kind)
            .unwrap_or_else(|| panic!("no {kind} in the copy"))
            .uid
            .to_string()
    };
    assert_eq!(doc.drawings().len(), 4);
    for drawing in &doc.drawings()[2..] {
        assert_eq!(drawing.component.to_string(), component);
    }
    assert_eq!(
        kept(&doc, 2, 3),
        names.renamed(&uid("sketch"), &uid("extrude")).kept()
    );
    // The source's own stay.
    assert_eq!(kept(&doc, 0, 1), names.kept());
}

/// The root's drawings name the copy that the occurrence they show places
/// from then on.
#[test]
fn hatching_depths_and_cut_parts_follow_an_occurrence_made_unique() {
    let (mut doc, names) = plate_and_holder();
    let plate: OccurrenceUid = "O1".parse().unwrap();
    let aside = Transform::translation([500.0, 0.0, 0.0]);
    doc.copy_occurrence(plate, Some(aside)).unwrap();
    let (component, _) = doc.make_unique(plate).unwrap();
    let uid = |kind: &str| {
        doc.features()
            .find(|f| f.component == component && f.def.type_name() == kind)
            .unwrap_or_else(|| panic!("no {kind} in the copy"))
            .uid
            .to_string()
    };
    let copied = names.renamed(&uid("sketch"), &uid("extrude"));
    assert_ne!(copied, names);
    assert_eq!(kept(&doc, 0, 1), copied.kept());
    part_is_there(&doc, "D2");
}

/// The drawings name the first body of Plate's base feature, and its
/// faces, where they named Plate's block.
fn name_the_base_feature(doc: &Document<MockKernel>) {
    let base = doc
        .features()
        .find(|f| f.def.type_name() == "base")
        .expect("a base feature")
        .uid;
    let body = BodyUid::new(base, 0).to_string();
    let now = kept(doc, 0, 1);
    assert_eq!(now["hatched"], json!([body, "O1"]), "{now}");
    assert_eq!(now["not_sectioned"], "O1", "{now}");
    for (what, name) in [("depth", "edge"), ("part", "face")] {
        assert_eq!(now[what][0], json!(body), "{now}");
        assert_eq!(now[what][1], "O1", "{now}");
        let text = now[what][2].as_str().unwrap();
        assert!(
            text.contains(&format!("{base}:import(")) && !text.contains("F2:"),
            "the {name} {text} of {now}"
        );
    }
    part_is_there(doc, "D2");
}

#[test]
fn hatching_depths_and_cut_parts_follow_a_discarded_history() {
    let (mut doc, names) = plate_and_holder();
    command(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Plate"}),
    );
    name_the_base_feature(&doc);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kept(&doc, 0, 1), names.kept());
}

#[test]
fn hatching_depths_and_cut_parts_follow_a_component_replaced_with_a_link() {
    let dir = unique_temp_dir("6460-link");
    let (mut doc, _) = plate_and_holder();
    let saved = command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Plate",
               "path": dir.join("Plate.mitcad"), "base": dir, "replace": true}),
    );
    assert_eq!(saved["replaced"], true, "{saved}");
    name_the_base_feature(&doc);
    remove_temp(&dir);
}

#[test]
fn hatching_depths_and_cut_parts_go_to_the_component_that_replaces_theirs() {
    let (mut doc, names) = plate_and_holder();
    let replaced = command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": "O1", "with": "Holder", "all": true}),
    );
    // Holder's sketch and extrusion, still where Plate was.
    assert_eq!(
        kept(&doc, 0, 1),
        names.renamed("F3", "F4").kept(),
        "{replaced}"
    );
    part_is_there(&doc, "D2");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kept(&doc, 0, 1), names.kept());
}
