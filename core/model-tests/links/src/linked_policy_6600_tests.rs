// SPDX-License-Identifier: MIT
//! The design policy through linked designs (mitcad#6600) with the mock
//! kernel: a design with the general defaults (Hybrid) is linked, then its
//! policy is set to Component (`part`) and saved. Update Link and opening
//! the holding design give the linked component the new policy; undo gives
//! the old one back.
//!
//! - The policy is the source's root's, or its one component's for a new
//!   design's shape, linked plainly, with its components, with options, by
//!   chosen parts, by its envelope, for its sketches only, and from a
//!   library at another version; `movement` and `drawing_only` come too.
//! - A policy set on the linked component here stays until a changed file is
//!   read. A link saved before it took policies takes its unchanged file's
//!   once. A policy goes on through a design that links the source.
//! - What a link brings is no violation of the policy it brings, so an
//!   update or an insert of a design that breaks its own policy is not
//!   refused.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::expr::LengthUnit;
use mitcad_model::features::{SketchPlane, ValueInput};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::policy::{DesignPreset, Movement, Policy};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryChange, LibraryPart};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222";

/// The line of a link that takes the policy of its unchanged design.
const TAKES: &str = "takes the design policy of";

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    doc.command(&text)
        .map(|reply| serde_json::from_str(&reply).unwrap())
        .unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The preset the `policy` query gives for a component.
fn preset(doc: &Document<MockKernel>, component: ComponentUid) -> Value {
    query(
        doc,
        json!({"query": "policy", "component": component.to_string()}),
    )["policy"]["preset"]
        .clone()
}

/// A block of 10 × 10 × 5 at the origin in the active component.
fn block(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// The option of a design linked with options.
fn depth(doc: &mut Document<MockKernel>) {
    run(
        doc,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
    );
}

/// A component `name` of the root with a block; the root active again.
fn child(doc: &mut Document<MockKernel>, name: &str) {
    run(doc, json!({"cmd": "create_component", "name": name}));
    block(doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
}

/// A block in the design's root.
fn root_block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    depth(&mut doc);
    block(&mut doc);
    doc
}

/// A new design's shape: an empty root and Component1 with a block.
fn one_component() -> Document<MockKernel> {
    let mut doc = Document::new_design(MockKernel::default());
    depth(&mut doc);
    block(&mut doc);
    doc
}

/// A block in the root and the component Child with another.
fn with_child() -> Document<MockKernel> {
    let mut doc = root_block();
    child(&mut doc, "Child");
    doc
}

/// A Lid that turns on a Base: a library keeps its components.
fn hinge() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    depth(&mut doc);
    child(&mut doc, "Base");
    child(&mut doc, "Lid");
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": "Base:1"}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute", "name": "Hinge",
               "a": {"occurrence": "Lid:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 0]}}}),
    );
    doc
}

/// A linked design: what makes it, and the component whose policy the
/// component linking it has.
#[derive(Clone, Copy)]
struct Source {
    make: fn() -> Document<MockKernel>,
    owner: &'static str,
}

const ROOT: Source = Source {
    make: root_block,
    owner: "C0",
};
const ONE: Source = Source {
    make: one_component,
    owner: "Component1",
};
const CHILD: Source = Source {
    make: with_child,
    owner: "C0",
};

impl Source {
    /// The design with its policy set to `preset`.
    fn design(self, preset: &str) -> Document<MockKernel> {
        let mut doc = (self.make)();
        run(
            &mut doc,
            json!({"cmd": "set_policy", "component": self.owner, "preset": preset}),
        );
        doc
    }

    /// The design saved as `part.mitcad` with its policy set to `preset`.
    fn save(self, dir: &Path, preset: &str) {
        save(dir, "part.mitcad", &self.design(preset));
    }
}

fn save(dir: &Path, file: &str, doc: &Document<MockKernel>) {
    std::fs::write(dir.join(file), doc.to_json()).unwrap();
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// `file` linked into a design, with more fields of the command.
fn link(doc: &mut Document<MockKernel>, dir: &Path, file: &str, more: &Value) -> ComponentUid {
    let mut cmd = json!({"cmd": "insert_component", "path": file, "base": base(dir),
                         "link": true});
    for (key, value) in more.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    run(doc, cmd)["component"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

fn holder() -> Document<MockKernel> {
    Document::new(MockKernel::default())
}

fn update_link(doc: &mut Document<MockKernel>, dir: &Path, component: ComponentUid) -> Value {
    run(
        doc,
        json!({"cmd": "update_link", "component": component.to_string(), "base": base(dir)}),
    )
}

/// The design `text` opened from `dir` as the application opens it.
fn open(dir: &Path, text: &str) -> (Document<MockKernel>, Vec<String>) {
    let path = dir.join("holder.mitcad");
    std::fs::write(&path, text).unwrap();
    let mut doc = Document::from_json_at(text, &path, MockKernel::default()).unwrap();
    let messages = doc.update_links(Some(dir)).unwrap();
    doc.recompute();
    (doc, messages)
}

/// The same design as one saved before its links took policies: its links
/// do not say they did, and its linked components have `policy`.
fn before_6600(doc: &Document<MockKernel>, policy: Option<Policy>) -> Document<MockKernel> {
    let mut state = doc.state().clone();
    for c in &mut state.assembly.components {
        if let Some(link) = c.link.as_mut() {
            assert!(link.policy, "{} took its design's policy", c.name);
            link.policy = false;
            if let Some(policy) = policy {
                c.policy = policy;
            }
        }
    }
    let mut old = Document::from_state(MockKernel::default(), state);
    old.recompute();
    old
}

fn temp(name: &str) -> PathBuf {
    mitcad_model::testing::unique_temp_dir(name)
}

/// Hybrid linked with `more`, the source set to `part` and saved: Update
/// Link gives `part` in one undo step, and so does opening the design.
fn follows(name: &str, source: Source, more: &Value) {
    let dir = temp(name);
    source.save(&dir, "hybrid");
    let mut doc = holder();
    let linked = link(&mut doc, &dir, "part.mitcad", more);
    assert_eq!(preset(&doc, linked), "hybrid", "{name}: linked");
    let saved = doc.to_json();

    // Only the policy changes in the source.
    source.save(&dir, "part");
    let depth = doc.undo_depth();
    let done = update_link(&mut doc, &dir, linked);
    assert_eq!(done["updated"], json!([linked.to_string()]), "{done}");
    assert_eq!(preset(&doc, linked), "part", "{name}: updated");
    assert_eq!(doc.undo_depth(), depth + 1, "{name}: one undo step");
    doc.undo().unwrap();
    assert_eq!(preset(&doc, linked), "hybrid", "{name}: undone");
    doc.redo().unwrap();
    assert_eq!(preset(&doc, linked), "part", "{name}: redone");

    let (opened, messages) = open(&dir, &saved);
    assert_eq!(messages.len(), 1, "{name}: {messages:?}");
    assert_eq!(preset(&opened, linked), "part", "{name}: opened");
    assert_eq!(opened.undo_depth(), 0, "{name}: no undo step");
    mitcad_model::testing::remove_temp(&dir);
}

fn options() -> Value {
    json!({"parameters": {"Depth": "8 mm"}})
}

#[test]
fn a_source_with_its_policy_in_the_root_is_followed() {
    follows("6600-root", ROOT, &json!({}));
    follows("6600-root-options", ROOT, &options());
}

#[test]
fn a_source_of_one_component_is_followed_by_that_components_policy() {
    follows("6600-one", ONE, &json!({}));
    follows("6600-one-options", ONE, &options());
}

#[test]
fn a_source_linked_with_its_components_is_followed() {
    follows("6600-child", CHILD, &json!({}));
    follows("6600-child-options", CHILD, &options());
}

#[test]
fn chosen_parts_and_a_sketch_only_design_follow_the_policy() {
    let parts = json!({"parts": {"occurrences": ["Child:1"]}});
    follows("6600-parts", CHILD, &parts);
    let sketch = Source {
        make: || {
            let mut doc = Document::new(MockKernel::default());
            let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
            doc.add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
                .unwrap();
            doc
        },
        owner: "C0",
    };
    follows("6600-sketch", sketch, &json!({}));
}

#[test]
fn every_setting_comes_with_the_policy() {
    let dir = temp("6600-settings");
    ROOT.save(&dir, "hybrid");
    let mut doc = holder();
    let linked = link(&mut doc, &dir, "part.mitcad", &json!({}));
    // One setting off and a movement: no preset.
    let own = Policy {
        reference_others: false,
        movement: Movement::Joints,
        ..Policy::GENERAL
    };
    let mut source = root_block();
    source.set_policy(ComponentUid::ROOT, own).unwrap();
    save(&dir, "part.mitcad", &source);
    update_link(&mut doc, &dir, linked);
    assert_eq!(doc.policy(linked), own);
    // Drawing Only on a design that holds a body, as its design holds it.
    ROOT.save(&dir, "drawing");
    update_link(&mut doc, &dir, linked);
    assert_eq!(doc.policy(linked), Policy::DRAWING_ONLY);

    // And off again, from a design that began as Drawing Only.
    let preset = DesignPreset::DrawingOnly;
    let mut sheets =
        Document::new_design_from_preset(MockKernel::default(), LengthUnit::Millimetre, preset);
    save(&dir, "sheets.mitcad", &sheets);
    let sheets_linked = link(&mut doc, &dir, "sheets.mitcad", &json!({}));
    assert_eq!(doc.policy(sheets_linked), Policy::DRAWING_ONLY);
    run(
        &mut sheets,
        json!({"cmd": "set_policy", "component": "C0", "preset": "hybrid"}),
    );
    save(&dir, "sheets.mitcad", &sheets);
    update_link(&mut doc, &dir, sheets_linked);
    assert_eq!(doc.policy(sheets_linked), Policy::GENERAL);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_policy_set_here_stays_until_a_changed_file_is_read() {
    let dir = temp("6600-own");
    ROOT.save(&dir, "hybrid");
    let mut doc = holder();
    let linked = link(&mut doc, &dir, "part.mitcad", &json!({}));
    run(
        &mut doc,
        json!({"cmd": "set_policy", "component": linked.to_string(), "preset": "assembly"}),
    );
    // The file is the one read: nothing to take, also on opening.
    update_link(&mut doc, &dir, linked);
    assert_eq!(preset(&doc, linked), "assembly");
    let (opened, messages) = open(&dir, &doc.to_json());
    assert_eq!(messages, Vec::<String>::new());
    assert_eq!(preset(&opened, linked), "assembly");
    ROOT.save(&dir, "part");
    update_link(&mut doc, &dir, linked);
    assert_eq!(preset(&doc, linked), "part");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_changed_file_read_by_other_commands_gives_its_policy() {
    let dir = temp("6600-others");
    CHILD.save(&dir, "hybrid");
    let mut doc = holder();
    let linked = link(&mut doc, &dir, "part.mitcad", &json!({}));
    let saved = doc.to_json();
    CHILD.save(&dir, "part");
    // Choose Linked Parts.
    run(
        &mut doc,
        json!({"cmd": "set_link_parts", "component": linked.to_string(), "base": base(&dir),
               "parts": {"occurrences": ["Child:1"]}}),
    );
    assert_eq!(preset(&doc, linked), "part");
    // Edit in Place, taken back.
    let path = dir.join("holder.mitcad");
    let mut doc = Document::from_json_at(&saved, &path, MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(preset(&doc, linked), "hybrid");
    doc.take_in_place_edit(linked, Some(&dir)).unwrap();
    assert_eq!(preset(&doc, linked), "part");

    // Show as Envelope and in full, and Update Link of an envelope.
    ROOT.save(&dir, "hybrid");
    let mut doc = holder();
    let linked = link(&mut doc, &dir, "part.mitcad", &json!({}));
    let placed = doc.assembly().occurrences_of(linked).next().unwrap().uid;
    ROOT.save(&dir, "part");
    run(
        &mut doc,
        json!({"cmd": "set_link_envelope", "occurrence": placed.to_string(), "detail": 4,
               "base": base(&dir)}),
    );
    assert_eq!(preset(&doc, linked), "part");
    ROOT.save(&dir, "assembly");
    update_link(&mut doc, &dir, linked);
    assert_eq!(preset(&doc, linked), "assembly");
    ROOT.save(&dir, "hybrid");
    run(
        &mut doc,
        json!({"cmd": "set_link_envelope", "occurrence": placed.to_string(),
               "envelope": false, "base": base(&dir)}),
    );
    assert_eq!(preset(&doc, linked), "hybrid");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_policy_goes_on_through_a_design_that_links_the_source() {
    let dir = temp("6600-nested");
    save(&dir, "c.mitcad", &ROOT.design("hybrid"));
    let mut b = holder();
    let c_in_b = link(&mut b, &dir, "c.mitcad", &json!({}));
    save(&dir, "b.mitcad", &b);
    let mut a = holder();
    let b_in_a = link(&mut a, &dir, "b.mitcad", &json!({}));
    let tree = a.assembly().component(b_in_a).unwrap().link.clone();
    let c_in_a = tree.unwrap().tree.unwrap().components[0].component;
    assert_eq!(preset(&a, c_in_a), "hybrid");

    // C changes; B is updated and saved; A's update shows C's policy.
    save(&dir, "c.mitcad", &ROOT.design("part"));
    update_link(&mut b, &dir, c_in_b);
    assert_eq!(preset(&b, c_in_b), "part");
    save(&dir, "b.mitcad", &b);
    update_link(&mut a, &dir, b_in_a);
    assert_eq!(preset(&a, c_in_a), "part");
    // B's own policy is its root's.
    assert_eq!(preset(&a, b_in_a), "hybrid");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn what_a_link_brings_does_not_break_the_policy_it_brings() {
    let dir = temp("6600-refusal");
    CHILD.save(&dir, "hybrid");
    let mut doc = holder();
    let linked = link(&mut doc, &dir, "part.mitcad", &json!({}));
    // The source gets a second component and then a policy that takes none.
    let mut source = with_child();
    child(&mut source, "Second");
    run(
        &mut source,
        json!({"cmd": "set_policy", "component": "C0", "preset": "part"}),
    );
    save(&dir, "part.mitcad", &source);
    update_link(&mut doc, &dir, linked);
    assert_eq!(preset(&doc, linked), "part");
    assert_eq!(doc.assembly().children(linked).count(), 2);
    // Inserted again it is not refused either, nor is a design with a body
    // whose policy takes no features, linked with options.
    link(&mut doc, &dir, "part.mitcad", &json!({}));
    ROOT.save(&dir, "assembly");
    let part = link(&mut doc, &dir, "part.mitcad", &options());
    assert_eq!(preset(&doc, part), "assembly");
    let report = query(&doc, json!({"query": "policies"}));
    for owner in report.as_array().unwrap() {
        assert_eq!(owner["violations"], json!(0), "{report}");
    }
    mitcad_model::testing::remove_temp(&dir);
}

/// A component's name and what makes its document.
type MadeDesign = (&'static str, fn() -> Document<MockKernel>);

/// A library of the components `block` and `hinge`: Hybrid at v1.0.0,
/// their roots `part` at v1.1.0.
struct Library {
    texts: BTreeMap<(String, &'static str), String>,
}

impl Library {
    fn new() -> Arc<Self> {
        let designs: [MadeDesign; 2] = [("block", root_block), ("hinge", hinge)];
        let mut texts = BTreeMap::new();
        for (name, make) in designs {
            let source = Source { make, owner: "C0" };
            for (rev, preset) in [(V1, "hybrid"), (V2, "part")] {
                texts.insert((name.to_owned(), rev), source.design(preset).to_json());
            }
        }
        Arc::new(Self { texts })
    }
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let (rev, label) = match request.rev.as_str() {
            "v1.1.0" | V2 => (V2, "v1.1.0"),
            _ => (V1, "v1.0.0"),
        };
        let text = self
            .texts
            .get(&(request.component.clone(), rev))
            .cloned()
            .ok_or_else(|| format!("no component {}", request.component))?;
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: rev.to_owned(),
            label: label.to_owned(),
            library: "test-parts".to_owned(),
            url: "https://example.org/parts.git".to_owned(),
            library_name: "Test parts".to_owned(),
            component: request.component.clone(),
            authors: vec!["Part makers".to_owned()],
            path: format!("parts/{}.mitcad", request.component),
            name: request.component.clone(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn library_part(component: &str, rev: &str) -> LibraryPart {
    LibraryPart {
        library: "test-parts".to_owned(),
        url: "https://example.org/parts.git".to_owned(),
        rev: rev.to_owned(),
        component: component.to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    }
}

/// The block and the hinge of the library at `rev`, each as it is and with
/// options.
fn library_parts(doc: &mut Document<MockKernel>, rev: &str) -> Vec<ComponentUid> {
    let with_options = InsertOptions {
        parameters: Some(BTreeMap::from([(
            "Depth".to_owned(),
            ValueInput::Name("8 mm".to_owned()),
        )])),
        ..InsertOptions::default()
    };
    let mut made = Vec::new();
    for component in ["block", "hinge"] {
        for options in [&InsertOptions::default(), &with_options] {
            let (linked, _) = doc
                .insert_library_component(&library_part(component, rev), options)
                .unwrap();
            made.push(linked);
        }
    }
    made
}

#[test]
fn a_library_part_has_the_policy_of_its_version() {
    let mut doc = holder();
    doc.set_link_resolver(Some(Library::new()));
    for (i, linked) in library_parts(&mut doc, "v1.0.0").into_iter().enumerate() {
        assert_eq!(preset(&doc, linked), "hybrid", "part {i}");
        doc.update_library_parts(&[LibraryChange {
            component: linked,
            rev: Some("v1.1.0".to_owned()),
            config: None,
        }])
        .unwrap();
        assert_eq!(preset(&doc, linked), "part", "part {i}");
        doc.undo().unwrap();
        assert_eq!(preset(&doc, linked), "hybrid", "part {i}");
    }
    // Placed at the later version, it has that one's.
    for linked in library_parts(&mut doc, "v1.1.0") {
        assert_eq!(preset(&doc, linked), "part");
    }
}

#[test]
fn a_link_made_stale_before_takes_the_policy_once() {
    let dir = temp("6600-stale");
    save(&dir, "root.mitcad", &ROOT.design("part"));
    save(&dir, "one.mitcad", &ONE.design("part"));
    save(&dir, "child.mitcad", &CHILD.design("part"));
    let library = Library::new();
    let mut doc = holder();
    doc.set_link_resolver(Some(library.clone()));
    let mut linked = Vec::new();
    for file in ["root.mitcad", "one.mitcad", "child.mitcad"] {
        for more in [json!({}), options()] {
            linked.push(link(&mut doc, &dir, file, &more));
        }
    }
    linked.extend(library_parts(&mut doc, "v1.1.0"));

    // The files are the ones the links read, the policies the old ones.
    let mut old = before_6600(&doc, Some(Policy::GENERAL));
    old.set_link_resolver(Some(library.clone()));
    for c in &linked {
        assert_eq!(preset(&old, *c), "hybrid");
    }
    let depth = old.undo_depth();
    let messages = old.update_links(Some(&dir)).unwrap();
    let takes = |messages: &[String]| messages.iter().filter(|m| m.contains(TAKES)).count();
    assert_eq!(takes(&messages), linked.len(), "{messages:?}");
    for c in &linked {
        assert_eq!(preset(&old, *c), "part", "{}", old.assembly().name(*c));
    }
    assert_eq!(old.undo_depth(), depth);
    // Once: a policy set here afterwards stays.
    run(
        &mut old,
        json!({"cmd": "set_policy", "component": linked[0].to_string(), "preset": "hybrid"}),
    );
    let messages = old.update_links(Some(&dir)).unwrap();
    assert_eq!(takes(&messages), 0, "{messages:?}");
    assert_eq!(preset(&old, linked[0]), "hybrid");

    // Update Link does it too, as one undo step.
    let mut old = before_6600(&doc, Some(Policy::GENERAL));
    old.set_link_resolver(Some(library.clone()));
    for c in &linked[..6] {
        let depth = old.undo_depth();
        let done = update_link(&mut old, &dir, *c);
        assert_eq!(done["updated"], json!([c.to_string()]), "{done}");
        assert_eq!(preset(&old, *c), "part");
        assert_eq!(old.undo_depth(), depth + 1);
        old.undo().unwrap();
        assert_eq!(preset(&old, *c), "hybrid");
    }

    // A link that has its design's policy already only records it: the
    // design opens unchanged.
    let mut same = before_6600(&doc, None);
    same.set_link_resolver(Some(library));
    let revision = same.revision();
    let messages = same.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    assert_eq!(same.revision(), revision);
    for c in &linked {
        let c = same.assembly().component(*c).unwrap();
        assert!(c.link.as_ref().unwrap().policy, "{}", c.name);
    }
    mitcad_model::testing::remove_temp(&dir);
}
