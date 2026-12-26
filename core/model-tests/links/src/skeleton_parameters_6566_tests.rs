// SPDX-License-Identifier: MIT
//! The user parameters of a linked skeleton design in the design that
//! links it (mitcad#6566, cloud report #2431), with the mock kernel:
//! skeletons with the user parameters Width (400 mm) and Height (300 mm)
//! and a construction plane, linked whole.
//!
//! - A part and an assembly have both by name, read only, with their unit,
//!   comment and group; an extrusion `Height / 2` and another component's
//!   option follow the skeleton on Update Link, one undo step, and when
//!   the design is opened.
//! - A rename there is followed; one deleted there stays while it is used,
//!   said each time the links are read; a name taken here gets the linked
//!   component's before it; a value that cannot be used here is refused
//!   with a line and taken once it can.
//! - Without the skeleton's file the design opens and builds. When the
//!   link goes, or is replaced by a design without the parameter, one that
//!   is used becomes a user parameter.
//! - Linked designs that are not skeletons, designs linked with options
//!   and copies are as before.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::{DocumentApi, begin_edit_in_place, finish_edit_in_place};

pub(super) fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

pub(super) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The refusal of a command.
fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|answer| panic!("{command} was taken: {answer}"))
        .unwrap_err()
        .to_string()
}

/// The lines about links in a command's answer.
fn link_lines(answer: &Value) -> Vec<String> {
    answer["link_messages"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .map(|l| l.as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn has(lines: &[String], text: &str) -> bool {
    lines.iter().any(|line| line.contains(text))
}

/// The `parameters` query's row of the parameter `name`.
fn row(doc: &Document<MockKernel>, name: &str) -> Option<Value> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
}

pub(super) fn field(doc: &Document<MockKernel>, name: &str, key: &str) -> Value {
    row(doc, name).unwrap_or_else(|| panic!("no parameter {name}"))[key].clone()
}

/// The names of the parameters of one kind, in their order.
pub(super) fn names(doc: &Document<MockKernel>, kind: &str) -> Vec<String> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == kind)
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

pub(super) fn add(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression}),
    );
}

pub(super) fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

/// A design without bodies: the user parameters `parameters` and a
/// construction plane `offset` above XY, whose distance is its d1.
pub(super) fn skeleton(parameters: &[(&str, &str)]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in parameters {
        add(&mut doc, name, expression);
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 7}}}),
    );
    doc
}

/// Width = 400 mm and Height = 300 mm.
pub(super) fn common() -> Document<MockKernel> {
    skeleton(&[("Width", "400 mm"), ("Height", "300 mm")])
}

/// A block 40 × 20 mm of the height `height` in the active component.
pub(super) fn block(doc: &mut Document<MockKernel>, height: &str) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": height}, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
}

/// The length along z of the one body of a component.
fn length(doc: &Document<MockKernel>, component: ComponentUid) -> f64 {
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let shape = doc.body_shape(bodies[0]).unwrap();
    if let Some(bounds) = shape.bounds {
        return bounds.max[2] - bounds.min[2];
    }
    let at = shape.history.find("prism(").unwrap();
    let range = &shape.history[at..];
    let range = &range[range.find(':').unwrap() + 1..range.find(')').unwrap()];
    let (start, end) = range.split_once("..").unwrap();
    end.parse::<f64>().unwrap() - start.parse::<f64>().unwrap()
}

pub(super) fn is_long(doc: &Document<MockKernel>, component: ComponentUid, expected: f64) {
    let found = length(doc, component);
    assert!((found - expected).abs() < 1e-6, "{found}, not {expected}");
}

pub(super) fn all_built(doc: &Document<MockKernel>) {
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }
}

/// A folder of designs.
pub(super) struct Folder(PathBuf);

impl Folder {
    pub(super) fn new(name: &str) -> Self {
        Self(mitcad_model::testing::unique_temp_dir(name))
    }

    pub(super) fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub(super) fn save(&self, doc: &Document<MockKernel>, name: &str) {
        doc.save_file(&self.file(name), FileFormat::Single).unwrap();
    }

    /// The design `name` read from its file, its links not followed.
    pub(super) fn read(&self, name: &str) -> Document<MockKernel> {
        let path = self.file(name);
        let text = std::fs::read_to_string(&path).unwrap();
        Document::from_json_at(&text, &path, MockKernel::default()).unwrap()
    }

    /// The design `name` opened as the application opens it, with its
    /// lines.
    pub(super) fn open(&self, name: &str) -> (Document<MockKernel>, Vec<String>) {
        let mut doc = self.read(name);
        let lines = doc.update_links(Some(&self.0)).unwrap();
        doc.recompute();
        (doc, lines)
    }

    /// The design `name` linked whole into the active component, through
    /// `insert_component`: the component, its occurrence and the lines.
    pub(super) fn insert(
        &self,
        doc: &mut Document<MockKernel>,
        name: &str,
    ) -> (ComponentUid, OccurrenceUid, Vec<String>) {
        self.insert_with(doc, name, json!({}))
    }

    /// [`Self::insert`] with more of the command.
    pub(super) fn insert_with(
        &self,
        doc: &mut Document<MockKernel>,
        name: &str,
        more: Value,
    ) -> (ComponentUid, OccurrenceUid, Vec<String>) {
        let mut insert = json!({"cmd": "insert_component", "path": name,
                                "base": self.0.to_string_lossy()});
        for (key, value) in more.as_object().unwrap() {
            insert[key] = value.clone();
        }
        let answer = command(doc, insert);
        (
            answer["component"].as_str().unwrap().parse().unwrap(),
            answer["occurrence"].as_str().unwrap().parse().unwrap(),
            link_lines(&answer),
        )
    }

    /// Update Link of one component: its lines.
    pub(super) fn update(
        &self,
        doc: &mut Document<MockKernel>,
        component: ComponentUid,
    ) -> Vec<String> {
        doc.update_link(Some(component), Some(&self.0))
            .unwrap()
            .messages
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        mitcad_model::testing::remove_temp(&self.0);
    }
}

#[test]
fn a_skeletons_parameters_drive_a_part_and_an_assembly() {
    let folder = Folder::new("6566-drive");
    let mut source = common();
    add(&mut source, "Finish", "'Oiled oak'");
    command(
        &mut source,
        json!({"cmd": "set_parameter", "name": "Width", "comment": "Frame width"}),
    );
    command(
        &mut source,
        json!({"cmd": "set_parameter_group", "names": ["Width"], "group": "Frame"}),
    );
    folder.save(&source, "Common.mitcad");

    // The part: both by name, the skeleton's d1 left behind.
    let mut part = Document::new(MockKernel::default());
    let (linked, _, lines) = folder.insert(&mut part, "Common.mitcad");
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(names(&part, "linked"), ["Width", "Height", "Finish"]);
    let width = row(&part, "Width").unwrap();
    assert_eq!(width["text"], "400 mm");
    assert_eq!(width["unit"], "mm");
    assert_eq!(width["comment"], "Frame width");
    assert_eq!(width["group"], "Common/Frame");
    assert_eq!(width["source_component"], "Common");
    assert_eq!(width["source_parameter"], "Width");
    assert!(width.get("source_gone").is_none(), "{width}");
    assert_eq!(field(&part, "Height", "group"), "Common");
    assert_eq!(field(&part, "Finish", "text"), "Oiled oak");
    // The part's own groups stay its own.
    let groups = query(&part, json!({"query": "parameter_groups"}));
    assert_eq!(groups["groups"], json!([]), "{groups}");

    // Read only.
    for refused in [
        json!({"cmd": "set_parameter", "name": "Height", "expression": "1 mm"}),
        json!({"cmd": "set_parameter", "name": "Height", "comment": "Mine"}),
        json!({"cmd": "rename_parameter", "name": "Height", "new_name": "Rise"}),
        json!({"cmd": "delete_parameter", "name": "Height"}),
        json!({"cmd": "set_parameter_group", "names": ["Height"], "group": "Mine"}),
    ] {
        let reason = refusal(&mut part, refused);
        assert!(reason.contains("is a linked design's"), "{reason}");
    }

    // An extrusion, a formula and a text use them.
    block(&mut part, "Height / 2");
    is_long(&part, ComponentUid::ROOT, 150.0);
    add(&mut part, "Half", "Width / 2");
    assert_eq!(field(&part, "Half", "text"), "200 mm");
    assert_eq!(names(&part, "user"), ["Half"]);
    assert_eq!(
        field(&part, "Width", "used_by").as_array().unwrap().len(),
        1
    );
    folder.save(&part, "Part.mitcad");

    // The assembly: a component of its own as high as the skeleton says.
    let mut assembly = Document::new(MockKernel::default());
    folder.insert(&mut assembly, "Common.mitcad");
    let housing: ComponentUid = command(
        &mut assembly,
        json!({"cmd": "create_component", "name": "Housing"}),
    )["component"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assembly.activate_component(housing).unwrap();
    block(&mut assembly, "Height");
    assembly.activate_component(ComponentUid::ROOT).unwrap();
    is_long(&assembly, housing, 300.0);
    folder.save(&assembly, "Assembly.mitcad");

    // Height is 500 mm: Update Link, one undo step.
    set(&mut source, "Height", "500 mm");
    folder.save(&source, "Common.mitcad");
    let steps = part.undo_depth();
    let updated = part.update_link(Some(linked), Some(&folder.0)).unwrap();
    assert_eq!(updated.updated, [linked], "{:?}", updated.messages);
    assert_eq!(part.undo_depth(), steps + 1);
    assert_eq!(field(&part, "Height", "text"), "500 mm");
    is_long(&part, ComponentUid::ROOT, 250.0);
    all_built(&part);
    part.undo();
    assert_eq!(field(&part, "Height", "text"), "300 mm");
    is_long(&part, ComponentUid::ROOT, 150.0);
    part.redo();
    assert_eq!(field(&part, "Height", "text"), "500 mm");
    is_long(&part, ComponentUid::ROOT, 250.0);

    // The assembly takes it when it is opened, without an undo step; and
    // once it is saved, opening it again changes nothing.
    let (assembly, _) = folder.open("Assembly.mitcad");
    assert_eq!(field(&assembly, "Height", "text"), "500 mm");
    is_long(&assembly, housing, 500.0);
    assert_eq!(assembly.undo_depth(), 0);
    all_built(&assembly);
    folder.save(&assembly, "Assembly.mitcad");
    let (assembly, lines) = folder.open("Assembly.mitcad");
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(names(&assembly, "linked"), ["Width", "Height", "Finish"]);

    // Update All Links too.
    let (mut part, _) = folder.open("Part.mitcad");
    set(&mut source, "Height", "600 mm");
    folder.save(&source, "Common.mitcad");
    part.update_link(None, Some(&folder.0)).unwrap();
    is_long(&part, ComponentUid::ROOT, 300.0);
}

/// A board `Length` long, its sketch used by its body and so not shown.
pub(super) fn board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "Length", "1200 mm");
    block(&mut doc, "Length");
    doc
}

#[test]
fn another_components_option_and_an_edit_in_place_follow_the_skeleton() {
    let folder = Folder::new("6566-options");
    let mut source = common();
    folder.save(&source, "Common.mitcad");
    folder.save(&board(), "Board.mitcad");
    let mut doc = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut doc, "Common.mitcad");
    let (shelf, _, _) = folder.insert_with(
        &mut doc,
        "Board.mitcad",
        json!({"parameters": {"Length": "Width / 4"}}),
    );
    is_long(&doc, shelf, 100.0);
    // Its own parameters are its options: none comes in.
    assert_eq!(names(&doc, "linked"), ["Width", "Height"]);

    set(&mut source, "Width", "800 mm");
    folder.save(&source, "Common.mitcad");
    folder.update(&mut doc, linked);
    is_long(&doc, shelf, 200.0);
    folder.save(&doc, "Cabinet.mitcad");

    // Edited in place, the skeleton gives its values at Finish.
    let (mut edited, _) = folder.open("Common.mitcad");
    edited.mark_saved();
    let request = json!({"component": linked.to_string(), "holder": "Cabinet.mitcad"});
    begin_edit_in_place(&mut edited, &doc, &request.to_string()).unwrap();
    set(&mut edited, "Width", "1200 mm");
    folder.save(&edited, "Common.mitcad");
    edited.mark_saved();
    let request = json!({"component": linked.to_string(), "base": folder.0.to_string_lossy()});
    finish_edit_in_place(&mut doc, &mut edited, &request.to_string()).unwrap();
    assert_eq!(field(&doc, "Width", "text"), "1200 mm");
    is_long(&doc, shelf, 300.0);
}

#[test]
fn a_rename_in_the_skeleton_is_followed_by_what_uses_it() {
    let folder = Folder::new("6566-rename");
    let mut source = skeleton(&[("Spare", "1 mm"), ("Width", "400 mm"), ("Height", "300 mm")]);
    folder.save(&source, "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    block(&mut part, "Height / 2");
    add(&mut part, "Half", "Width / 2");
    command(
        &mut part,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity",
               "key": "Description", "value": "{param:Width} wide"}),
    );

    // The parameter before it goes there and the file is opened again: the
    // numbers of the others stay, so the renames are known.
    source.delete_parameter("Spare").unwrap();
    folder.save(&source, "Common.mitcad");
    let mut source = folder.read("Common.mitcad");
    command(
        &mut source,
        json!({"cmd": "rename_parameter", "name": "Width", "new_name": "Breadth"}),
    );
    set(&mut source, "Breadth", "420 mm");
    folder.save(&source, "Common.mitcad");
    let lines = folder.update(&mut part, linked);
    assert!(!has(&lines, "no longer has"), "{lines:?}");
    assert_eq!(names(&part, "linked"), ["Breadth", "Height"]);
    assert_eq!(field(&part, "Half", "expression"), "Breadth / 2");
    assert_eq!(field(&part, "Half", "text"), "210 mm");
    let text = part.to_json();
    assert!(text.contains("{param:Breadth} wide"));
    assert!(!text.contains("{param:Width}"));
    is_long(&part, ComponentUid::ROOT, 150.0);

    // One undo step.
    part.undo();
    assert_eq!(field(&part, "Half", "expression"), "Width / 2");
    assert_eq!(field(&part, "Half", "text"), "200 mm");
    assert!(part.to_json().contains("{param:Width} wide"));
}

#[test]
fn a_parameter_the_skeleton_drops_stays_while_it_is_used() {
    let folder = Folder::new("6566-gone");
    folder.save(&common(), "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    add(&mut part, "Half", "Height / 2");

    // Both go there: Height, used here, keeps its last value; Width goes.
    let without = skeleton(&[]);
    folder.save(&without, "Common.mitcad");
    const GONE: &str = "Common: its design no longer has the parameter Height, which this design \
                        uses; it keeps its last value until nothing uses it";
    let lines = folder.update(&mut part, linked);
    assert!(has(&lines, GONE), "{lines:?}");
    assert!(!has(&lines, "Width"), "{lines:?}");
    assert_eq!(names(&part, "linked"), ["Height"]);
    assert_eq!(field(&part, "Height", "source_gone"), true);
    assert_eq!(field(&part, "Half", "text"), "150 mm");

    // Said each time the links are read, the file unchanged too.
    let lines = folder.update(&mut part, linked);
    assert!(has(&lines, GONE), "{lines:?}");
    folder.save(&part, "Part.mitcad");
    let (mut part, lines) = folder.open("Part.mitcad");
    assert!(has(&lines, GONE), "{lines:?}");
    assert_eq!(field(&part, "Half", "text"), "150 mm");

    // The skeleton has it again: followed as before.
    folder.save(&skeleton(&[("Height", "320 mm")]), "Common.mitcad");
    let lines = folder.update(&mut part, linked);
    assert!(!has(&lines, "no longer has"), "{lines:?}");
    assert_eq!(field(&part, "Half", "text"), "160 mm");
    assert!(row(&part, "Height").unwrap().get("source_gone").is_none());

    // Gone again, and nothing uses it any more: it goes with the edit.
    folder.save(&without, "Common.mitcad");
    folder.update(&mut part, linked);
    set(&mut part, "Half", "10 mm");
    assert!(names(&part, "linked").is_empty());
    let lines = folder.update(&mut part, linked);
    assert!(!has(&lines, "no longer has"), "{lines:?}");
}

#[test]
fn a_name_taken_here_gets_the_linked_components_name_before_it() {
    let folder = Folder::new("6566-clash");
    let mut source = common();
    folder.save(&source, "Common.mitcad");
    folder.save(
        &skeleton(&[("Height", "77 mm"), ("Depth", "50 mm")]),
        "Base frame.mitcad",
    );
    let mut part = Document::new(MockKernel::default());
    add(&mut part, "Width", "10 mm");
    let (linked, _, lines) = folder.insert(&mut part, "Common.mitcad");
    assert_eq!(
        lines,
        [
            "Common: its parameter Width is named Common_Width in this design, which has another \
             Width"
        ]
    );
    assert_eq!(names(&part, "linked"), ["Common_Width", "Height"]);
    assert_eq!(field(&part, "Width", "text"), "10 mm");
    assert_eq!(field(&part, "Common_Width", "text"), "400 mm");
    assert_eq!(field(&part, "Common_Width", "source_parameter"), "Width");
    // Another linked skeleton's.
    let (_, _, lines) = folder.insert(&mut part, "Base frame.mitcad");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        has(&lines, "Height is named Base_frame_Height"),
        "{lines:?}"
    );
    assert_eq!(
        names(&part, "linked"),
        ["Common_Width", "Height", "Base_frame_Height", "Depth"]
    );

    // The names stay through updates, also when the other one goes.
    part.delete_parameter("Width").unwrap();
    set(&mut source, "Width", "450 mm");
    folder.save(&source, "Common.mitcad");
    let lines = folder.update(&mut part, linked);
    assert!(!has(&lines, "is named"), "{lines:?}");
    assert_eq!(field(&part, "Common_Width", "text"), "450 mm");

    // Renamed there to a name that is taken here.
    command(
        &mut source,
        json!({"cmd": "rename_parameter", "name": "Height", "new_name": "Depth"}),
    );
    folder.save(&source, "Common.mitcad");
    let lines = folder.update(&mut part, linked);
    assert!(has(&lines, "Depth is named Common_Depth"), "{lines:?}");
    assert_eq!(field(&part, "Common_Depth", "text"), "300 mm");
    assert_eq!(field(&part, "Depth", "text"), "50 mm");
}

#[test]
fn a_design_opens_and_builds_without_the_skeletons_file() {
    let folder = Folder::new("6566-missing");
    let mut source = common();
    folder.save(&source, "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    block(&mut part, "Height / 2");
    folder.save(&part, "Part.mitcad");

    std::fs::rename(folder.file("Common.mitcad"), folder.file("Moved.mitcad")).unwrap();
    const KEPT: &str = "Common: its design could not be read, so its parameters keep their last \
                        values";
    let (mut part, lines) = folder.open("Part.mitcad");
    assert!(has(&lines, KEPT), "{lines:?}");
    assert_eq!(names(&part, "linked"), ["Width", "Height"]);
    is_long(&part, ComponentUid::ROOT, 150.0);
    all_built(&part);
    let lines = folder.update(&mut part, linked);
    assert!(has(&lines, KEPT), "{lines:?}");

    // The file back, with another value.
    set(&mut source, "Height", "500 mm");
    folder.save(&source, "Common.mitcad");
    let lines = folder.update(&mut part, linked);
    assert!(!has(&lines, KEPT), "{lines:?}");
    is_long(&part, ComponentUid::ROOT, 250.0);
}

#[test]
fn a_value_this_design_cannot_use_is_refused_with_a_line_and_taken_later() {
    let folder = Folder::new("6566-refused");
    let mut source = common();
    folder.save(&source, "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    command(
        &mut part,
        json!({"cmd": "add_parameter", "name": "Share", "unit": "",
               "expression": "100 mm / (Height - 500 mm)"}),
    );
    set(&mut source, "Height", "500 mm");
    set(&mut source, "Width", "450 mm");
    folder.save(&source, "Common.mitcad");
    let lines = folder.update(&mut part, linked);
    assert!(
        has(
            &lines,
            "Common: its parameter Height has a new value that this design cannot use"
        ),
        "{lines:?}"
    );
    assert_eq!(field(&part, "Height", "text"), "300 mm");
    assert_eq!(field(&part, "Width", "text"), "450 mm");

    // What refused it allows it now: the unchanged file is read for it.
    set(&mut part, "Share", "2");
    let lines = folder.update(&mut part, linked);
    assert!(!has(&lines, "cannot use"), "{lines:?}");
    assert_eq!(field(&part, "Height", "text"), "500 mm");
}

#[test]
fn a_used_parameter_becomes_a_user_parameter_when_the_link_goes() {
    let folder = Folder::new("6566-delete");
    folder.save(&common(), "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (_, occurrence, _) = folder.insert(&mut part, "Common.mitcad");
    block(&mut part, "Height / 2");
    let answer = command(
        &mut part,
        json!({"cmd": "delete_occurrence", "occurrence": occurrence.to_string()}),
    );
    assert_eq!(
        link_lines(&answer),
        [
            "Height no longer follows a linked design: it is a user parameter of this design now, \
             with its last value"
        ]
    );
    assert!(names(&part, "linked").is_empty());
    assert_eq!(names(&part, "user"), ["Height"]);
    assert_eq!(field(&part, "Height", "text"), "300 mm");
    assert!(
        row(&part, "Height")
            .unwrap()
            .get("source_component")
            .is_none()
    );
    is_long(&part, ComponentUid::ROOT, 150.0);
    set(&mut part, "Height", "100 mm");
    is_long(&part, ComponentUid::ROOT, 50.0);

    // The deletion undone, both follow the skeleton again.
    part.undo();
    part.undo();
    assert_eq!(names(&part, "linked"), ["Width", "Height"]);
    assert!(names(&part, "user").is_empty());
}

#[test]
fn a_replaced_skeleton_hands_its_parameters_to_the_replacement() {
    let folder = Folder::new("6566-replace");
    folder.save(&common(), "Common.mitcad");
    let mut other = skeleton(&[("Width", "640 mm")]);
    folder.save(&other, "Wide.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (_, occurrence, _) = folder.insert(&mut part, "Common.mitcad");
    block(&mut part, "Height / 2");
    add(&mut part, "Half", "Width / 2");
    let answer = command(
        &mut part,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Wide.mitcad", "base": folder.0.to_string_lossy()}),
    );
    let lines = link_lines(&answer);
    assert!(has(&lines, "Height no longer follows"), "{answer}");
    assert!(!has(&lines, "Width"), "{answer}");
    assert_eq!(names(&part, "linked"), ["Width"]);
    assert_eq!(field(&part, "Half", "expression"), "Width / 2");
    assert_eq!(field(&part, "Half", "text"), "320 mm");
    assert_eq!(field(&part, "Height", "kind"), "user");
    assert_eq!(field(&part, "Height", "text"), "300 mm");
    is_long(&part, ComponentUid::ROOT, 150.0);

    // It follows the replacement's file from now on.
    set(&mut other, "Width", "700 mm");
    folder.save(&other, "Wide.mitcad");
    part.update_link(None, Some(&folder.0)).unwrap();
    assert_eq!(field(&part, "Half", "text"), "350 mm");
}

#[test]
fn only_a_skeleton_link_brings_parameters() {
    let folder = Folder::new("6566-others");
    folder.save(&common(), "Common.mitcad");
    folder.save(&board(), "Board.mitcad");

    // A design that is no skeleton: its bodies, no parameter.
    let mut doc = Document::new(MockKernel::default());
    let (plain, _, lines) = folder.insert(&mut doc, "Board.mitcad");
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(doc.component_bodies(plain).len(), 1);
    assert!(names(&doc, "linked").is_empty() && names(&doc, "user").is_empty());

    // A copy of a skeleton has the parameters its features use as this
    // design's own, the others stay behind.
    let mut copied = common();
    command(
        &mut copied,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": "Width"}}}),
    );
    folder.save(&copied, "Copied.mitcad");
    let options = InsertOptions {
        base: Some(folder.0.clone()),
        link: false,
        ..InsertOptions::default()
    };
    doc.insert_component("Copied.mitcad", &options).unwrap();
    assert!(names(&doc, "linked").is_empty());
    assert_eq!(names(&doc, "user"), ["Width"]);
    set(&mut doc, "Width", "1 mm");

    // A subassembly with a body links the skeleton: linked whole into a
    // design, it gives none of them. A skeleton that links the skeleton
    // gives them with its own.
    let mut sub = Document::new(MockKernel::default());
    folder.insert(&mut sub, "Common.mitcad");
    block(&mut sub, "Height / 2");
    folder.save(&sub, "Sub.mitcad");
    let mut top = Document::new(MockKernel::default());
    folder.insert(&mut top, "Sub.mitcad");
    assert!(names(&top, "linked").is_empty());

    let mut second = skeleton(&[("Depth", "50 mm")]);
    folder.insert(&mut second, "Common.mitcad");
    folder.save(&second, "Second.mitcad");
    let mut top = Document::new(MockKernel::default());
    folder.insert(&mut top, "Second.mitcad");
    assert_eq!(names(&top, "linked"), ["Depth", "Width", "Height"]);
    assert_eq!(field(&top, "Depth", "group"), "Second");
    assert_eq!(field(&top, "Width", "group"), "Second/Common");
}

#[test]
fn a_skeleton_with_bodies_gives_its_parameters_with_its_sketches() {
    let folder = Folder::new("6566-bodies");
    let mut source = common();
    block(&mut source, "Height");
    folder.save(&source, "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    assert_eq!(part.component_bodies(linked).len(), 1);
    assert_eq!(names(&part, "linked"), ["Width", "Height"]);
    add(&mut part, "Half", "Height / 2");
    set(&mut source, "Height", "500 mm");
    folder.save(&source, "Common.mitcad");
    // (The mock kernel gives every linked body the same box; what it was
    // made from is in its history.)
    let made = |part: &Document<MockKernel>| {
        let body = part.component_bodies(linked)[0];
        part.body_shape(body).unwrap().history.clone()
    };
    assert!(made(&part).contains(":0..300)"), "{}", made(&part));
    folder.update(&mut part, linked);
    assert!(made(&part).contains(":0..500)"), "{}", made(&part));
    assert_eq!(field(&part, "Half", "text"), "250 mm");
}

/// Takes out of a saved design what mitcad#6566 added for its links.
fn as_saved_before(value: &mut Value) {
    match value {
        Value::Array(list) => {
            list.retain(|v| {
                v["kind"] != "linked" && v.get("linked").is_none_or(|l| !l.is_object())
            });
            list.iter_mut().for_each(as_saved_before);
        }
        Value::Object(map) => {
            if let Some(Value::Object(references)) = map.get_mut("references") {
                references.remove("parameters");
            }
            map.remove("next_parameter");
            map.values_mut().for_each(as_saved_before);
        }
        _ => {}
    }
}

#[test]
fn a_link_made_before_takes_the_parameters_from_the_unchanged_file() {
    let folder = Folder::new("6566-before");
    folder.save(&common(), "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    folder.save(&part, "Part.mitcad");
    let text = std::fs::read_to_string(folder.file("Part.mitcad")).unwrap();
    let mut saved: Value = serde_json::from_str(&text).unwrap();
    as_saved_before(&mut saved);
    std::fs::write(folder.file("Part.mitcad"), saved.to_string()).unwrap();

    let before = folder.read("Part.mitcad");
    assert!(names(&before, "linked").is_empty());
    let mut updated = folder.read("Part.mitcad");
    updated.recompute();
    let (opened, _) = folder.open("Part.mitcad");
    assert_eq!(names(&opened, "linked"), ["Width", "Height"]);
    // By Update Link too, and once taken not again.
    folder.update(&mut updated, linked);
    assert_eq!(names(&updated, "linked"), ["Width", "Height"]);
    folder.save(&opened, "Part.mitcad");
    let (_, lines) = folder.open("Part.mitcad");
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn a_parameters_number_stays_through_saving() {
    // Another one deleted, the others keep their numbers; the number of the
    // last one, deleted, is not given again.
    let mut doc = skeleton(&[("A", "1 mm"), ("B", "2 mm"), ("C", "3 mm")]);
    doc.delete_parameter("A").unwrap();
    let number = |doc: &Document<MockKernel>, name: &str| doc.parameters().find(name).unwrap();
    let (b, c) = (number(&doc, "B"), number(&doc, "C"));
    let text = doc.to_json();
    let mut doc = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!((number(&doc, "B"), number(&doc, "C")), (b, c));
    add(&mut doc, "D", "4 mm");
    let d = number(&doc, "D");
    doc.delete_parameter("D").unwrap();
    let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    add(&mut doc, "Next", "5 mm");
    assert_ne!(number(&doc, "Next"), d);

    // Parameters without gaps are saved without numbers.
    let mut plain = Document::new(MockKernel::default());
    add(&mut plain, "A", "1 mm");
    add(&mut plain, "B", "2 mm");
    let plain = plain.to_json();
    assert!(!plain.contains("next_parameter"), "{plain}");
}
