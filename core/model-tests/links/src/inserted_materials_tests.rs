// SPDX-License-Identifier: MIT
//! The materials of inserted components (mitcad#1921) with the mock kernel:
//! a design of two blocks, one made of a material of the design's own
//! with an appearance of its own, the other of the design's default
//! material, one brought from a material library (its `reference`), is
//! inserted from a file and from a library, linked and as a copy. Each
//! inserted body is made of its source's material, and its mass follows
//! from that material's density; a linked one follows a later change of
//! its source (`update_links`, another version of a library part), unless
//! its material was set on it by hand or by a material binding. A body
//! whose source names no material has none of its own: the design's
//! default, where the design names one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions, LibraryChange, LibraryPart};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = doc.command(&command.to_string()).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// The bodies of a component, in the order of their ids.
fn bodies(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<BodyUid> {
    let mut bodies = doc.component_bodies(component);
    bodies.sort();
    bodies
}

/// The source design: two blocks; the first made of `own` (a material of
/// the design's own, `Test oak` at 0.71 g/cm³ or `Test ash` at
/// 0.67 g/cm³) and shown in the design's own appearance `Test red`, the
/// second of the design's default material `Test birch` (0.63 g/cm³), a
/// material library's.
fn source(own: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, 0.0);
    block(&mut doc, 20.0);
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "test_oak", "name": "Test oak", "density": 0.71}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "test_ash", "name": "Test ash", "density": 0.67}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "test_birch", "name": "Test birch",
               "density": 0.63,
               "reference": {"source": "Test material library", "material": "Birch"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "test_red", "name": "Test red",
               "base_color": [0.8, 0.1, 0.1]}),
    );
    let blocks = bodies(&doc, ComponentUid::ROOT);
    assert_eq!(blocks.len(), 2, "{blocks:?}");
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": blocks[0].to_string(), "material": own}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": blocks[0].to_string(),
               "appearance": "test_red"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "test_birch"}),
    );
    doc
}

/// A design to insert into, whose bodies the mock kernel measures.
fn holder() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().physical.set(true);
    doc
}

/// The name and density of what `body` is made of, and its mass and
/// volume, as the `properties` query gives them; the name None for no
/// material.
fn made_of(doc: &Document<MockKernel>, body: BodyUid) -> (Option<String>, f64, f64) {
    let answer = query(doc, json!({"query": "properties"}));
    let entry = answer["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == body.to_string())
        .unwrap_or_else(|| panic!("no {body} in {answer}"))
        .clone();
    let volume = entry["volume"].as_f64().unwrap();
    assert!(volume > 0.0, "{entry}");
    let Some(id) = entry["material"].as_str() else {
        assert_eq!(entry.get("mass"), None, "{entry}");
        return (None, 0.0, 0.0);
    };
    let name = doc.material(id).unwrap().name.clone();
    let density = entry["density"].as_f64().unwrap();
    let mass = entry["mass"].as_f64().unwrap();
    // g/cm³ × mm³: grams / 1000; the mass is in kg.
    let expected = density * volume / 1e6;
    assert!(
        (mass - expected).abs() <= 1e-9 * expected.max(1.0),
        "{entry}"
    );
    (Some(name), density, mass)
}

/// Checks that the two inserted bodies are made of `first` and `Test
/// birch`, the first shown in `Test red`.
fn check_bodies(doc: &Document<MockKernel>, inserted: &[BodyUid], first: (&str, f64)) {
    assert_eq!(inserted.len(), 2, "{inserted:?}");
    let (name, density, _) = made_of(doc, inserted[0]);
    assert_eq!(name.as_deref(), Some(first.0));
    assert!((density - first.1).abs() < 1e-12, "{density}");
    let look = doc
        .body_look(inserted[0], None)
        .and_then(|id| doc.appearance(id))
        .map(|a| a.name.clone());
    assert_eq!(look.as_deref(), Some("Test red"));
    let (name, density, _) = made_of(doc, inserted[1]);
    assert_eq!(name.as_deref(), Some("Test birch"));
    assert!((density - 0.63).abs() < 1e-12, "{density}");
}

/// A folder with the source design saved as `parts/block.mitcad`.
fn saved_source(name: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    save_source(&dir, "test_oak");
    dir
}

fn save_source(dir: &Path, own: &str) {
    source(own)
        .save_file(&dir.join("parts").join("block.mitcad"), FileFormat::Auto)
        .unwrap();
}

fn from(dir: &Path, link: bool) -> InsertOptions {
    InsertOptions {
        link,
        base: Some(dir.to_path_buf()),
        ..InsertOptions::default()
    }
}

#[test]
fn a_linked_file_brings_its_materials_and_follows_them() {
    let dir = saved_source("inserted-materials-linked");
    let mut doc = holder();
    let (first, _) = doc
        .insert_component("parts/block.mitcad", &from(&dir, true))
        .unwrap();
    let first = bodies(&doc, first);
    check_bodies(&doc, &first, ("Test oak", 0.71));
    // The source's own materials and appearance are copied in once: a
    // second and third insert find them again.
    let (second, _) = doc
        .insert_component("parts/block.mitcad", &from(&dir, true))
        .unwrap();
    let (third, _) = doc
        .insert_component("parts/block.mitcad", &from(&dir, true))
        .unwrap();
    let second = bodies(&doc, second);
    let third = bodies(&doc, third);
    check_bodies(&doc, &second, ("Test oak", 0.71));
    let names: Vec<&str> = doc
        .custom_materials()
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(names, ["Test oak", "Test birch"]);
    // The library's material keeps its reference.
    let birch = doc
        .custom_materials()
        .iter()
        .find(|m| m.name == "Test birch")
        .unwrap();
    assert_eq!(
        birch.reference.as_ref().map(|r| r.source.as_str()),
        Some("Test material library")
    );
    let reds = query(&doc, json!({"query": "appearances"}));
    assert_eq!(
        reds.to_string().matches("\"Test red").count(),
        1,
        "the appearance is copied once: {reds}"
    );
    // A material set by hand, and one bound to an expression, stay.
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": second[0].to_string(),
               "material": "aluminum"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": third[0].to_string(),
               "expression": "'aluminum'"}),
    );

    // The source's first block is made of ash now: the link follows.
    save_source(&dir, "test_ash");
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 3, "{messages:?}");
    check_bodies(&doc, &first, ("Test ash", 0.67));
    let (name, ..) = made_of(&doc, second[0]);
    assert_eq!(
        doc.body_attributes(second[0]).material.as_deref(),
        Some("aluminum")
    );
    assert_ne!(name.as_deref(), Some("Test ash"));
    assert_eq!(
        doc.body_attributes(third[0]).material.as_deref(),
        Some("aluminum")
    );
    assert!(doc.body_attributes(third[0]).material_expr.is_some());
    // Their other body follows the source as it did.
    let (name, ..) = made_of(&doc, second[1]);
    assert_eq!(name.as_deref(), Some("Test birch"));

    // Saved and opened again, the link keeps what the source gave it.
    let saved = dir.join("holder.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    again.kernel().physical.set(true);
    let messages = again.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    again.recompute();
    check_bodies(&again, &first, ("Test ash", 0.67));
}

#[test]
fn a_copy_of_a_file_brings_its_materials() {
    let dir = saved_source("inserted-materials-copy");
    let mut doc = holder();
    let (copy, _) = doc
        .insert_component("parts/block.mitcad", &from(&dir, false))
        .unwrap();
    check_bodies(&doc, &bodies(&doc, copy), ("Test oak", 0.71));
    // The copy's component takes the source's default material.
    let birch = doc.component_material(copy).unwrap().to_owned();
    assert_eq!(doc.material(&birch).unwrap().name, "Test birch");
}

#[test]
fn a_body_whose_source_names_no_material_takes_the_designs_default() {
    let dir = mitcad_model::testing::unique_temp_dir("inserted-materials-none");
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    let mut plain = Document::new(MockKernel::default());
    block(&mut plain, 0.0);
    plain
        .save_file(&dir.join("parts").join("block.mitcad"), FileFormat::Auto)
        .unwrap();
    let mut doc = holder();
    let (linked, _) = doc
        .insert_component("parts/block.mitcad", &from(&dir, true))
        .unwrap();
    let body = bodies(&doc, linked)[0];
    assert_eq!(doc.body_attributes(body).material, None);
    // No material anywhere: none, and no mass (mitcad#1817).
    let (name, ..) = made_of(&doc, body);
    assert_eq!(name, None);
    // The design's default material, named as such.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "aluminum"}),
    );
    let (name, ..) = made_of(&doc, body);
    assert_eq!(
        name.as_deref(),
        Some(doc.material("aluminum").unwrap().name.as_str())
    );
    let (_, source) = doc.body_material(body, None);
    assert_eq!(
        source,
        mitcad_model::MaterialSource::Component(ComponentUid::ROOT)
    );
}

/// A library of the source design: at V1 its first block is oak, at V2
/// ash.
struct Library {
    versions: Mutex<BTreeMap<String, String>>,
    /// The parts' `build` block.
    build: Option<Value>,
}

impl Library {
    fn new() -> Arc<Self> {
        Self::of(source)
    }

    /// The library of the designs `make` makes, with oak at V1 and ash at
    /// V2.
    fn of(make: fn(&str) -> Document<MockKernel>) -> Arc<Self> {
        Self::built(make, None)
    }

    /// [`Library::of`] with the parts' `build` block.
    fn built(make: fn(&str) -> Document<MockKernel>, build: Option<Value>) -> Arc<Self> {
        let versions = BTreeMap::from([
            (V1.to_owned(), make("test_oak").to_json()),
            (V2.to_owned(), make("test_ash").to_json()),
        ]);
        Arc::new(Self {
            versions: Mutex::new(versions),
            build,
        })
    }
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let rev = match request.rev.as_str() {
            "v1.0.0" => V1,
            "v1.1.0" => V2,
            other => other,
        };
        let text = self
            .versions
            .lock()
            .unwrap()
            .get(rev)
            .cloned()
            .ok_or_else(|| format!("version {rev} is not in the library's copy here"))?;
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: rev.to_owned(),
            label: if rev == V1 { "v1.0.0" } else { "v1.1.0" }.to_owned(),
            library: "test-blocks".to_owned(),
            url: "https://example.org/blocks.git".to_owned(),
            library_name: "Test blocks".to_owned(),
            component: request.component.clone(),
            authors: vec!["Block makers".to_owned()],
            path: "blocks/block.mitcad".to_owned(),
            name: "Two blocks".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: self.build.clone(),
            rows: BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn part(rev: &str) -> LibraryPart {
    LibraryPart {
        library: "test-blocks".to_owned(),
        url: "https://example.org/blocks.git".to_owned(),
        rev: rev.to_owned(),
        component: "block".to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    }
}

#[test]
fn a_library_part_brings_its_materials_linked_and_as_a_copy() {
    let mut doc = holder();
    doc.set_link_resolver(Some(Library::new()));
    let (linked, _) = doc
        .insert_library_component(&part("v1.0.0"), &InsertOptions::default())
        .unwrap();
    let linked_bodies = bodies(&doc, linked);
    check_bodies(&doc, &linked_bodies, ("Test oak", 0.71));
    let copy_options = InsertOptions {
        link: false,
        ..InsertOptions::default()
    };
    let (copy, _) = doc
        .insert_library_component(&part("v1.0.0"), &copy_options)
        .unwrap();
    check_bodies(&doc, &bodies(&doc, copy), ("Test oak", 0.71));

    // Another version, whose first block is ash: the linked part follows.
    doc.update_library_parts(&[LibraryChange {
        component: linked,
        rev: Some("v1.1.0".to_owned()),
        config: None,
    }])
    .unwrap();
    check_bodies(&doc, &linked_bodies, ("Test ash", 0.67));
    // Undone, it is oak again.
    doc.undo().unwrap();
    check_bodies(&doc, &linked_bodies, ("Test oak", 0.71));
}

// Components inserted with options (mitcad#1923): a derived part makes
// their bodies from the source at evaluation time; they take the source's
// materials as a linked design's bodies do. And links made before
// mitcad#1921 take them once on their next `update_links`.

/// The source design with the user parameter Depth (5 mm), so that it can
/// be inserted with options.
fn options_source(own: &str) -> Document<MockKernel> {
    let mut doc = source(own);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
    );
    doc
}

/// Linked with the option Depth = 8 mm.
fn with_options(base: Option<&Path>) -> InsertOptions {
    with_depth(base, "8 mm")
}

/// Linked with the option Depth: another value makes another component
/// (the same values reuse one, mitcad#2691).
fn with_depth(base: Option<&Path>, depth: &str) -> InsertOptions {
    InsertOptions {
        base: base.map(Path::to_path_buf),
        parameters: Some(BTreeMap::from([(
            "Depth".to_owned(),
            mitcad_model::ValueInput::Name(depth.to_owned()),
        )])),
        ..InsertOptions::default()
    }
}

#[test]
fn a_library_part_with_options_brings_its_materials_and_follows_them() {
    let mut doc = holder();
    doc.set_link_resolver(Some(Library::of(options_source)));
    let (first, _) = doc
        .insert_library_component(&part("v1.0.0"), &with_options(None))
        .unwrap();
    assert!(doc.component_options(first).is_some());
    let first = bodies(&doc, first);
    check_bodies(&doc, &first, ("Test oak", 0.71));
    // A second one (other options: the same would reuse the first)
    // finds the materials and the appearance brought in.
    let (second_uid, _) = doc
        .insert_library_component(&part("v1.0.0"), &with_depth(None, "9 mm"))
        .unwrap();
    let second = bodies(&doc, second_uid);
    check_bodies(&doc, &second, ("Test oak", 0.71));
    let names: Vec<&str> = doc
        .custom_materials()
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(names, ["Test oak", "Test birch"]);
    let reds = query(&doc, json!({"query": "appearances"}));
    assert_eq!(reds.to_string().matches("\"Test red").count(), 1, "{reds}");
    // A copy has the design's own parameters: options are refused, and a
    // copy brings its materials (mitcad#1921).
    let copy = InsertOptions {
        link: false,
        ..with_options(None)
    };
    assert!(
        doc.insert_library_component(&part("v1.0.0"), &copy)
            .is_err()
    );
    let (copied, _) = doc
        .insert_library_component(
            &part("v1.0.0"),
            &InsertOptions {
                link: false,
                ..InsertOptions::default()
            },
        )
        .unwrap();
    check_bodies(&doc, &bodies(&doc, copied), ("Test oak", 0.71));
    // A material set by hand stays.
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": second[0].to_string(),
               "material": "aluminum"}),
    );

    // Another version, whose first block is ash: the parts follow it.
    let linked: Vec<ComponentUid> = doc
        .assembly()
        .components
        .iter()
        .filter(|c| doc.component_options(c.uid).is_some())
        .map(|c| c.uid)
        .collect();
    assert_eq!(linked.len(), 2);
    let changes: Vec<LibraryChange> = linked
        .iter()
        .map(|c| LibraryChange {
            component: *c,
            rev: Some("v1.1.0".to_owned()),
            config: None,
        })
        .collect();
    doc.update_library_parts(&changes).unwrap();
    check_bodies(&doc, &first, ("Test ash", 0.67));
    assert_eq!(
        doc.body_attributes(second[0]).material.as_deref(),
        Some("aluminum")
    );
    let (name, ..) = made_of(&doc, second[1]);
    assert_eq!(name.as_deref(), Some("Test birch"));
    // Undone, it is oak again.
    doc.undo().unwrap();
    check_bodies(&doc, &first, ("Test oak", 0.71));
}

#[test]
fn a_linked_file_with_options_brings_its_materials_and_follows_them() {
    let dir = mitcad_model::testing::unique_temp_dir("inserted-materials-options");
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    let path = dir.join("parts").join("block.mitcad");
    options_source("test_oak")
        .save_file(&path, FileFormat::Auto)
        .unwrap();
    let mut doc = holder();
    let (linked, _) = doc
        .insert_component("parts/block.mitcad", &with_options(Some(&dir)))
        .unwrap();
    assert!(doc.component_options(linked).is_some());
    let inserted = bodies(&doc, linked);
    check_bodies(&doc, &inserted, ("Test oak", 0.71));

    // The file's first block is ash now: the part follows.
    options_source("test_ash")
        .save_file(&path, FileFormat::Auto)
        .unwrap();
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 1, "{messages:?}");
    check_bodies(&doc, &inserted, ("Test ash", 0.67));
    // Read again with nothing changed: nothing more to do.
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_design_saved_before_its_links_took_materials_gets_them_once() {
    let dir = mitcad_model::testing::unique_temp_dir("inserted-materials-before");
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("options")).unwrap();
    save_source(&dir, "test_oak");
    options_source("test_oak")
        .save_file(&dir.join("options").join("block.mitcad"), FileFormat::Auto)
        .unwrap();
    let library = Library::of(options_source);
    let mut doc = holder();
    doc.set_link_resolver(Some(library.clone()));
    // A linked file, one with options, a library part and one with
    // options.
    let components = [
        doc.insert_component("parts/block.mitcad", &from(&dir, true))
            .unwrap()
            .0,
        doc.insert_component("options/block.mitcad", &with_options(Some(&dir)))
            .unwrap()
            .0,
        doc.insert_library_component(&part("v1.0.0"), &InsertOptions::default())
            .unwrap()
            .0,
        doc.insert_library_component(&part("v1.0.0"), &with_options(None))
            .unwrap()
            .0,
    ];
    let inserted: Vec<Vec<BodyUid>> = components.iter().map(|c| bodies(&doc, *c)).collect();
    for bodies in &inserted {
        check_bodies(&doc, bodies, ("Test oak", 0.71));
    }

    // The same design as one saved before its links brought materials:
    // its links did not take them, nor record them, and it has none of
    // its own; one body has a material set by hand.
    let mut state = doc.state().clone();
    for c in &mut state.assembly.components {
        if let Some(link) = c.link.as_mut() {
            link.looks = false;
            link.given.clear();
        }
    }
    for f in &mut state.features {
        if let FeatureDef::Base(base) = &mut Arc::make_mut(f).def {
            for body in &mut base.bodies {
                body.material = None;
                body.appearance = None;
            }
        }
    }
    for attributes in state.body_attributes.values_mut() {
        attributes.material = None;
        attributes.appearance = None;
    }
    state.materials.clear();
    state.appearances.clear();
    let by_hand = inserted[1][1];
    state.body_attributes.entry(by_hand).or_default().material = Some("aluminum".to_owned());
    let mut old = Document::from_state(MockKernel::default(), state);
    old.kernel().physical.set(true);
    old.set_link_resolver(Some(library));
    old.recompute();
    let (name, ..) = made_of(&old, inserted[0][0]);
    assert_eq!(name, None);

    // Its next update gives them, though no source changed.
    let messages = old.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 4, "{messages:?}");
    assert!(
        messages.iter().all(|m| m.contains("takes the materials")),
        "{messages:?}"
    );
    for (i, bodies) in inserted.iter().enumerate() {
        if i == 1 {
            let (name, density, _) = made_of(&old, bodies[0]);
            assert_eq!(name.as_deref(), Some("Test oak"));
            assert!((density - 0.71).abs() < 1e-12);
            assert_eq!(
                old.body_attributes(by_hand).material.as_deref(),
                Some("aluminum")
            );
        } else {
            check_bodies(&old, bodies, ("Test oak", 0.71));
        }
    }
    // Once: the next update has nothing to do.
    let messages = old.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    mitcad_model::testing::remove_temp(&dir);
}

// Faces painted in the source design (mitcad#2926): a linked component's
// faces show the appearances painted on them there, and follow a changed
// or cleared paint when the link is read again; a face painted in the
// assembly keeps its own.

/// Makes the design's own appearances `Test blue` and `Test green`.
fn face_looks(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "create_appearance", "id": "test_blue", "name": "Test blue",
               "base_color": [0.1, 0.2, 0.8]}),
    );
    command(
        doc,
        json!({"cmd": "create_appearance", "id": "test_green", "name": "Test green",
               "base_color": [0.1, 0.7, 0.2]}),
    );
}

/// Paints faces of `blocks`: each (block, the face's place among the
/// block's faces, appearance id).
fn paint(doc: &mut Document<MockKernel>, blocks: &[BodyUid], paints: &[(usize, usize, &str)]) {
    for (block, face, look) in paints {
        let body = blocks[*block];
        let name = doc.body_shape(body).unwrap().faces[*face].to_string();
        command(
            doc,
            json!({"cmd": "set_face_appearance", "uid": body.to_string(),
                   "faces": [name], "appearance": look}),
        );
    }
}

/// The source design (`source`, its first block of oak in `Test red`)
/// with its blocks' faces painted as `paints` says (see [`paint`]).
fn painted_source(paints: &[(usize, usize, &str)]) -> Document<MockKernel> {
    let mut doc = source("test_oak");
    face_looks(&mut doc);
    let blocks = bodies(&doc, ComponentUid::ROOT);
    paint(&mut doc, &blocks, paints);
    doc
}

/// The faces of `body` that show an appearance of their own: each face's
/// place among the body's faces with the appearance's name, in order.
fn painted(doc: &Document<MockKernel>, body: BodyUid) -> Vec<(usize, String)> {
    let faces: Vec<String> = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    let mut found = Vec::new();
    for assigned in doc.face_appearances(body) {
        let name = doc
            .appearance(&assigned.appearance)
            .map_or_else(|| assigned.appearance.clone(), |a| a.name.clone());
        for face in &assigned.faces {
            let at = faces
                .iter()
                .position(|f| f == face)
                .unwrap_or_else(|| panic!("{face} is no face of {body}: {faces:?}"));
            found.push((at, name.clone()));
        }
    }
    found.sort();
    found
}

fn look(face: usize, name: &str) -> (usize, String) {
    (face, name.to_owned())
}

#[test]
fn a_linked_file_brings_its_painted_faces_and_follows_them() {
    let dir = mitcad_model::testing::unique_temp_dir("inserted-painted-faces");
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    let path = dir.join("parts").join("block.mitcad");
    painted_source(&[(0, 2, "test_blue"), (1, 4, "test_green")])
        .save_file(&path, FileFormat::Auto)
        .unwrap();
    let mut doc = holder();
    let (first, _) = doc
        .insert_component("parts/block.mitcad", &from(&dir, true))
        .unwrap();
    let (second, _) = doc
        .insert_component("parts/block.mitcad", &from(&dir, true))
        .unwrap();
    let first = bodies(&doc, first);
    let second = bodies(&doc, second);
    for inserted in [&first, &second] {
        assert_eq!(painted(&doc, inserted[0]), [look(2, "Test blue")]);
        // The second block's faces are numbered after the first's.
        assert_eq!(painted(&doc, inserted[1]), [look(4, "Test green")]);
        // The other faces show the body's look.
        check_bodies(&doc, inserted, ("Test oak", 0.71));
    }
    // The source's own appearances are brought in once.
    let looks = query(&doc, json!({"query": "appearances"})).to_string();
    assert_eq!(looks.matches("\"Test blue").count(), 1, "{looks}");
    assert_eq!(looks.matches("\"Test green").count(), 1, "{looks}");

    // The assembly paints the second's first block by hand: a face the
    // source paints and one it does not.
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "test_yellow", "name": "Test yellow",
               "base_color": [0.9, 0.8, 0.1]}),
    );
    paint(
        &mut doc,
        &second,
        &[(0, 2, "test_yellow"), (0, 5, "test_yellow")],
    );

    // The source paints its face otherwise, paints another and clears the
    // second block's: the links follow, the faces painted by hand stay.
    painted_source(&[(0, 2, "test_green"), (0, 3, "test_blue")])
        .save_file(&path, FileFormat::Auto)
        .unwrap();
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(
        painted(&doc, first[0]),
        [look(2, "Test green"), look(3, "Test blue")]
    );
    assert_eq!(painted(&doc, first[1]), []);
    assert_eq!(
        painted(&doc, second[0]),
        [
            look(2, "Test yellow"),
            look(3, "Test blue"),
            look(5, "Test yellow")
        ]
    );
    assert_eq!(painted(&doc, second[1]), []);
    check_bodies(&doc, &first, ("Test oak", 0.71));
    check_bodies(&doc, &second, ("Test oak", 0.71));

    // Saved and opened again, the faces keep what the source gave them:
    // nothing to update.
    let saved = dir.join("holder.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    let messages = again.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    again.recompute();
    assert_eq!(
        painted(&again, first[0]),
        [look(2, "Test green"), look(3, "Test blue")]
    );

    // The source paints no face any more: the faces show the body's look
    // again but for those painted by hand.
    painted_source(&[])
        .save_file(&path, FileFormat::Auto)
        .unwrap();
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(painted(&doc, first[0]), []);
    assert_eq!(
        painted(&doc, second[0]),
        [look(2, "Test yellow"), look(5, "Test yellow")]
    );
    check_bodies(&doc, &first, ("Test oak", 0.71));
    mitcad_model::testing::remove_temp(&dir);
}

/// A design of two blocks, painted as `paints` says (see [`paint`]): with
/// `in_root`, the first in the root and the second in the component Part;
/// else both in Part, the design's one component (a new design's shape,
/// linked as that component, mitcad#2429).
fn design_with_part(paints: &[(usize, usize, &str)], in_root: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    if in_root {
        block(&mut doc, 0.0);
    }
    let (part, _) = doc
        .create_component(Some("Part"), Transform::IDENTITY, true)
        .unwrap();
    if !in_root {
        block(&mut doc, 0.0);
    }
    block(&mut doc, 20.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    face_looks(&mut doc);
    let blocks: Vec<BodyUid> = bodies(&doc, ComponentUid::ROOT)
        .into_iter()
        .chain(bodies(&doc, part))
        .collect();
    assert_eq!(blocks.len(), 2, "{blocks:?}");
    paint(&mut doc, &blocks, paints);
    doc
}

/// Every painted face of a design: its place among its body's faces and
/// its appearance's name, in order.
fn all_painted(doc: &Document<MockKernel>) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = doc
        .assembly()
        .components
        .iter()
        .flat_map(|c| bodies(doc, c.uid))
        .flat_map(|body| painted(doc, body))
        .collect();
    found.sort();
    found
}

#[test]
fn a_design_linked_with_its_components_brings_its_painted_faces() {
    for in_root in [true, false] {
        let dir = mitcad_model::testing::unique_temp_dir("inserted-painted-tree");
        let path = dir.join("design.mitcad");
        design_with_part(&[(0, 2, "test_blue"), (1, 4, "test_green")], in_root)
            .save_file(&path, FileFormat::Auto)
            .unwrap();
        let mut doc = holder();
        let (linked, _) = doc
            .insert_component("design.mitcad", &from(&dir, true))
            .unwrap();
        assert!(
            doc.assembly()
                .component(linked)
                .is_some_and(|c| c.link.as_ref().is_some_and(|l| l.tree.is_some())),
            "linked with its components ({in_root})"
        );
        assert_eq!(
            all_painted(&doc),
            [look(2, "Test blue"), look(4, "Test green")],
            "{in_root}"
        );

        // Painted otherwise in the source: the link follows.
        design_with_part(&[(1, 3, "test_blue")], in_root)
            .save_file(&path, FileFormat::Auto)
            .unwrap();
        let messages = doc.update_links(Some(&dir)).unwrap();
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert_eq!(all_painted(&doc), [look(3, "Test blue")], "{in_root}");
        mitcad_model::testing::remove_temp(&dir);
    }
}

// Faces painted in the source of a component linked with options
// (mitcad#2940): the derived part names each face of the source's bodies
// after the face there (`<part>:part(<name>)`), so a painted face shows its
// appearance on that face of the part, and follows a changed or cleared
// paint when the link is read again; a face painted in the assembly keeps
// its own.

/// The painted source (see [`painted_source`]) with the user parameter
/// Depth (5 mm), so that it can be inserted with options.
fn painted_options_source(paints: &[(usize, usize, &str)]) -> Document<MockKernel> {
    let mut doc = painted_source(paints);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
    );
    doc
}

/// The name of face `face` (its place among the block's faces) of block
/// `block` in the source.
fn source_face(block: usize, face: usize) -> String {
    let doc = painted_options_source(&[]);
    let blocks = bodies(&doc, ComponentUid::ROOT);
    doc.body_shape(blocks[block]).unwrap().faces[face].to_string()
}

/// The face of a derived part's body made from the source's face `name`.
fn part_face(body: BodyUid, name: &str) -> String {
    format!("{}:part({name})", body.feature)
}

/// The faces of `body`, a derived part's, that show an appearance of their
/// own: each face's name in the source with the appearance's name, in
/// order. Each must be a face of the body at the marker, named after the
/// source's face.
fn painted_part(doc: &Document<MockKernel>, body: BodyUid) -> Vec<(String, String)> {
    let prefix = format!("{}:part(", body.feature);
    let mut found = Vec::new();
    for assigned in doc.face_appearances(body) {
        let name = doc
            .appearance(&assigned.appearance)
            .map_or_else(|| assigned.appearance.clone(), |a| a.name.clone());
        assert!(
            !assigned.faces.is_empty(),
            "{} finds no face of {body}",
            assigned.face
        );
        for face in &assigned.faces {
            let source = face
                .strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(')'))
                .unwrap_or_else(|| panic!("{face} is not named after a source's face"));
            found.push((source.to_owned(), name.clone()));
        }
    }
    found.sort();
    found
}

/// The source's face `face` of block `block` with the appearance `name`,
/// sorted as [`painted_part`] lists them.
fn part_looks(looks: &[(usize, usize, &str)]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = looks
        .iter()
        .map(|(block, face, name)| (source_face(*block, *face), (*name).to_owned()))
        .collect();
    found.sort();
    found
}

#[test]
fn a_linked_file_with_options_brings_its_painted_faces_and_follows_them() {
    let dir = mitcad_model::testing::unique_temp_dir("inserted-painted-options");
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    let path = dir.join("parts").join("block.mitcad");
    painted_options_source(&[(0, 2, "test_blue"), (1, 4, "test_green")])
        .save_file(&path, FileFormat::Auto)
        .unwrap();
    let mut doc = holder();
    let (first, _) = doc
        .insert_component("parts/block.mitcad", &with_options(Some(&dir)))
        .unwrap();
    // A second one of other options (the same would reuse the first,
    // mitcad#2691): a component of its own to paint by hand.
    let (second, _) = doc
        .insert_component("parts/block.mitcad", &with_depth(Some(&dir), "9 mm"))
        .unwrap();
    assert_ne!(first, second);
    assert!(doc.component_options(first).is_some());
    let first = bodies(&doc, first);
    let second = bodies(&doc, second);
    for inserted in [&first, &second] {
        assert_eq!(
            painted_part(&doc, inserted[0]),
            part_looks(&[(0, 2, "Test blue")])
        );
        assert_eq!(
            painted_part(&doc, inserted[1]),
            part_looks(&[(1, 4, "Test green")])
        );
        check_bodies(&doc, inserted, ("Test oak", 0.71));
    }
    let looks = query(&doc, json!({"query": "appearances"})).to_string();
    assert_eq!(looks.matches("\"Test blue").count(), 1, "{looks}");
    assert_eq!(looks.matches("\"Test green").count(), 1, "{looks}");

    // The assembly paints the second's first block by hand: a face the
    // source paints and one it does not.
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "test_yellow", "name": "Test yellow",
               "base_color": [0.9, 0.8, 0.1]}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": second[0].to_string(),
               "faces": [part_face(second[0], &source_face(0, 2)),
                         part_face(second[0], &source_face(0, 5))],
               "appearance": "test_yellow"}),
    );

    // The source paints its face otherwise, paints another and clears the
    // second block's: the parts follow, the faces painted by hand stay.
    painted_options_source(&[(0, 2, "test_green"), (0, 3, "test_blue")])
        .save_file(&path, FileFormat::Auto)
        .unwrap();
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(
        painted_part(&doc, first[0]),
        part_looks(&[(0, 2, "Test green"), (0, 3, "Test blue")])
    );
    assert_eq!(painted_part(&doc, first[1]), []);
    assert_eq!(
        painted_part(&doc, second[0]),
        part_looks(&[
            (0, 2, "Test yellow"),
            (0, 3, "Test blue"),
            (0, 5, "Test yellow")
        ])
    );
    assert_eq!(painted_part(&doc, second[1]), []);
    check_bodies(&doc, &first, ("Test oak", 0.71));
    check_bodies(&doc, &second, ("Test oak", 0.71));

    // Saved and opened again, the link keeps what the source gave: nothing
    // to update.
    let saved = dir.join("holder.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    let messages = again.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    again.recompute();
    assert_eq!(
        painted_part(&again, first[0]),
        part_looks(&[(0, 2, "Test green"), (0, 3, "Test blue")])
    );

    // The source paints no face any more: the faces show the body's look
    // again but for those painted by hand.
    painted_options_source(&[])
        .save_file(&path, FileFormat::Auto)
        .unwrap();
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(painted_part(&doc, first[0]), []);
    assert_eq!(
        painted_part(&doc, second[0]),
        part_looks(&[(0, 2, "Test yellow"), (0, 5, "Test yellow")])
    );
    check_bodies(&doc, &first, ("Test oak", 0.71));
    mitcad_model::testing::remove_temp(&dir);
}

/// A design of no materials whose first block's faces are painted: `Test
/// blue` on its third face with `own` oak, `Test green` on its fifth with
/// ash (as [`Library::of`] makes its versions), with the user parameter
/// Depth.
fn only_painted(own: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, 0.0);
    block(&mut doc, 20.0);
    face_looks(&mut doc);
    let blocks = bodies(&doc, ComponentUid::ROOT);
    let paints: &[(usize, usize, &str)] = if own == "test_oak" {
        &[(0, 2, "test_blue")]
    } else {
        &[(0, 4, "test_green")]
    };
    paint(&mut doc, &blocks, paints);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
    );
    doc
}

#[test]
fn a_library_part_with_options_brings_painted_faces_of_a_design_of_no_materials() {
    // A design that gives its bodies no material and no appearance is still
    // evaluated for its painted faces.
    let mut doc = holder();
    doc.set_link_resolver(Some(Library::of(only_painted)));
    let (linked, _) = doc
        .insert_library_component(&part("v1.0.0"), &with_options(None))
        .unwrap();
    let inserted = bodies(&doc, linked);
    assert_eq!(
        painted_part(&doc, inserted[0]),
        [(source_face(0, 2), "Test blue".to_owned())]
    );
    assert_eq!(painted_part(&doc, inserted[1]), []);
    let (name, ..) = made_of(&doc, inserted[0]);
    assert_eq!(name, None);

    // Another version paints another face.
    doc.update_library_parts(&[LibraryChange {
        component: linked,
        rev: Some("v1.1.0".to_owned()),
        config: None,
    }])
    .unwrap();
    assert_eq!(
        painted_part(&doc, inserted[0]),
        [(source_face(0, 4), "Test green".to_owned())]
    );
}

/// A part cut to length (the library's `build` block names Depth its
/// length): one block 10 × 10 × Depth whose end face, at z = Depth, is
/// painted `Test blue` with `own` oak and `Test green` with ash.
fn cut_to_length(own: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(
        &mitcad_model::test_support::def(json!({
            "type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
            "extent": {"type": "distance", "distance": "Depth"}, "operation": "new_body"})),
        None,
    )
    .unwrap();
    face_looks(&mut doc);
    let block = bodies(&doc, ComponentUid::ROOT)[0];
    let end = doc
        .body_shape(block)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == "end")
        .expect("the block's end face")
        .to_string();
    let look = if own == "test_oak" {
        "test_blue"
    } else {
        "test_green"
    };
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": block.to_string(), "faces": [end],
               "appearance": look}),
    );
    doc
}

#[test]
fn a_part_cut_to_length_shows_its_painted_end_face() {
    let mut doc = holder();
    doc.set_link_resolver(Some(Library::built(
        cut_to_length,
        Some(json!({"length": {"parameter": "Depth"}})),
    )));
    let (linked, _) = doc
        .insert_library_component(&part("v1.0.0"), &with_options(None))
        .unwrap();
    let body = bodies(&doc, linked)[0];
    // The part names its square ends' faces after its ends: the painted
    // end face is its end B.
    let end_b = format!("{}:end_b", body.feature);
    let shape = doc.body_shape(body).unwrap();
    assert!(
        shape.faces.iter().any(|f| f.to_string() == end_b),
        "{:?}",
        shape.faces
    );
    let painted: Vec<(String, String, usize)> = doc
        .face_appearances(body)
        .into_iter()
        .map(|a| (a.face, a.appearance, a.faces.len()))
        .collect();
    assert_eq!(painted, [(end_b.clone(), "test_blue".to_owned(), 1)]);

    // Another version paints it green: the part follows.
    doc.update_library_parts(&[LibraryChange {
        component: linked,
        rev: Some("v1.1.0".to_owned()),
        config: None,
    }])
    .unwrap();
    let painted: Vec<(String, String)> = doc
        .face_appearances(body)
        .into_iter()
        .map(|a| (a.face, a.appearance))
        .collect();
    assert_eq!(painted, [(end_b, "test_green".to_owned())]);
}

// A library screw's Finish (mitcad#6003): the source design binds its
// body's appearance to an option, so a changed option alone, in the same
// row, gives the inserted part's body the other look.

/// The options source whose first block's appearance follows the text
/// option Finish: `Test red` for Red (the default), `Test grey` for Grey.
fn finish_source(own: &str) -> Document<MockKernel> {
    let mut doc = options_source(own);
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "test_grey", "name": "Test grey",
               "base_color": [0.5, 0.5, 0.5]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Finish", "unit": "Text", "expression": "'Red'",
               "values": ["'Red'", "'Grey'"]}),
    );
    let blocks = bodies(&doc, ComponentUid::ROOT);
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": blocks[0].to_string(),
               "expression": "switch(Finish; 'Grey'; 'test_grey'; 'test_red')"}),
    );
    doc
}

/// The name of the appearance `body` shows.
fn look_name(doc: &Document<MockKernel>, body: BodyUid) -> Option<String> {
    doc.body_look(body, None)
        .and_then(|id| doc.appearance(id))
        .map(|a| a.name.clone())
}

#[test]
fn a_changed_option_that_binds_the_look_gives_the_part_its_new_look() {
    let mut doc = holder();
    doc.set_link_resolver(Some(Library::of(finish_source)));
    let (part_uid, _) = doc
        .insert_library_component(&part("v1.0.0"), &with_options(None))
        .unwrap();
    let inserted = bodies(&doc, part_uid);
    assert_eq!(look_name(&doc, inserted[0]).as_deref(), Some("Test red"));
    // Finish alone changes: the part's row stays, its body turns grey.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": part_uid.to_string(),
               "parameters": {"Finish": "'Grey'"}}),
    );
    assert_eq!(look_name(&doc, inserted[0]).as_deref(), Some("Test grey"));
    // Undone, it is red again.
    doc.undo().unwrap();
    assert_eq!(look_name(&doc, inserted[0]).as_deref(), Some("Test red"));
}

/// [`finish_source`] with a closed table of the rows Red (the default)
/// and Grey, as the parts library's screws choose their Finish by rows.
fn finish_rows_source(own: &str) -> Document<MockKernel> {
    let mut doc = finish_source(own);
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Finish"], "closed": true, "default": "Red",
            "rows": [{"name": "Red", "values": {"Finish": "'Red'"}},
                     {"name": "Grey", "values": {"Finish": "'Grey'"}}]}}),
    );
    doc
}

#[test]
fn a_library_part_in_a_row_shows_the_look_its_row_binds() {
    let mut doc = holder();
    doc.set_link_resolver(Some(Library::of(finish_rows_source)));
    let grey = LibraryPart {
        config: Some("Grey".to_owned()),
        ..part("v1.0.0")
    };
    let (linked, _) = doc
        .insert_library_component(&grey, &InsertOptions::default())
        .unwrap();
    let inserted = bodies(&doc, linked);
    assert_eq!(look_name(&doc, inserted[0]).as_deref(), Some("Test grey"));
    // Another row: the part follows its binding.
    doc.update_library_parts(&[LibraryChange {
        component: linked,
        rev: None,
        config: Some("Red".to_owned()),
    }])
    .unwrap();
    assert_eq!(look_name(&doc, inserted[0]).as_deref(), Some("Test red"));
}

// A material of one name and density whose strengths differ (mitcad#6283):
// S355J2 of a thin part yields at 355 MPa, of a thick one at 295. Each
// inserted body keeps its own part's strength.

/// The yield and tensile strength (MPa) of S355J2 in a thin and in a thick
/// part.
const THIN: (f64, f64) = (355.0, 470.0);
const THICK: (f64, f64) = (295.0, 450.0);

/// A part of one block made of S355J2 of the strengths `strength`, with the
/// user parameter Depth so that it can be inserted with options.
fn steel_part(strength: (f64, f64)) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, 0.0);
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "s355j2", "name": "S355J2", "density": 7.85,
               "class": "metal",
               "properties": {"youngs_modulus": 210000, "poissons_ratio": 0.3,
                              "yield_strength": strength.0, "tensile_strength": strength.1}}),
    );
    let body = bodies(&doc, ComponentUid::ROOT)[0];
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": body.to_string(), "material": "s355j2"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
    );
    doc
}

fn save_steel(dir: &Path, file: &str, strength: (f64, f64)) {
    steel_part(strength)
        .save_file(&dir.join(file), FileFormat::Auto)
        .unwrap();
}

/// A folder with the parts `tee.mitcad` (thin), `bar.mitcad` (thick) and
/// `flat.mitcad` (thin).
fn steel_parts(name: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::create_dir_all(&dir).unwrap();
    save_steel(&dir, "tee.mitcad", THIN);
    save_steel(&dir, "bar.mitcad", THICK);
    save_steel(&dir, "flat.mitcad", THIN);
    dir
}

/// The name and the yield and tensile strength of what the one body of
/// `component` is made of.
fn steel_of(doc: &Document<MockKernel>, component: ComponentUid) -> (String, (f64, f64)) {
    let inserted = bodies(doc, component);
    assert_eq!(inserted.len(), 1, "{inserted:?}");
    let (material, source) = doc.body_material(inserted[0], None);
    assert_eq!(source, mitcad_model::MaterialSource::Body);
    assert_eq!(material.density, 7.85);
    (
        material.name.clone(),
        (
            material.properties.yield_strength.unwrap(),
            material.properties.tensile_strength.unwrap(),
        ),
    )
}

fn steel(name: &str, strength: (f64, f64)) -> (String, (f64, f64)) {
    (name.to_owned(), strength)
}

/// The three ways Insert Component makes a component of a file: linked, as
/// a copy and linked with options.
fn ways(dir: &Path) -> [(&'static str, InsertOptions); 3] {
    [
        ("linked", from(dir, true)),
        ("copy", from(dir, false)),
        ("options", with_options(Some(dir))),
    ]
}

#[test]
fn parts_of_one_material_name_keep_their_own_strengths_in_both_orders() {
    let dir = steel_parts("inserted-strengths-orders");
    for (way, options) in ways(&dir) {
        for [first, second] in [
            [("tee.mitcad", THIN), ("bar.mitcad", THICK)],
            [("bar.mitcad", THICK), ("tee.mitcad", THIN)],
        ] {
            let mut doc = holder();
            let (a, _) = doc.insert_component(first.0, &options).unwrap();
            let (b, _) = doc.insert_component(second.0, &options).unwrap();
            assert_eq!(steel_of(&doc, a), steel("S355J2", first.1), "{way}");
            assert_eq!(steel_of(&doc, b), steel("S355J2 (2)", second.1), "{way}");
            assert_eq!(doc.custom_materials().len(), 2, "{way}");
        }
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn parts_of_a_material_the_same_in_every_value_share_it() {
    let dir = steel_parts("inserted-strengths-same");
    for (way, options) in ways(&dir) {
        let mut doc = holder();
        // Two thin parts of two files with a thick one between them, and
        // the thick one's material found again under its numbered name.
        let (tee, _) = doc.insert_component("tee.mitcad", &options).unwrap();
        let (bar, _) = doc.insert_component("bar.mitcad", &options).unwrap();
        let (flat, _) = doc.insert_component("flat.mitcad", &options).unwrap();
        let (copy, _) = doc
            .insert_component("bar.mitcad", &from(&dir, false))
            .unwrap();
        assert_eq!(steel_of(&doc, tee), steel("S355J2", THIN), "{way}");
        assert_eq!(steel_of(&doc, flat), steel("S355J2", THIN), "{way}");
        assert_eq!(steel_of(&doc, bar), steel("S355J2 (2)", THICK), "{way}");
        assert_eq!(steel_of(&doc, copy), steel("S355J2 (2)", THICK), "{way}");
        assert_eq!(doc.custom_materials().len(), 2, "{way}");
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn an_updated_link_takes_its_sources_changed_strength() {
    for with_values in [false, true] {
        let dir = steel_parts("inserted-strengths-update");
        let options = if with_values {
            with_options(Some(&dir))
        } else {
            from(&dir, true)
        };
        let mut doc = holder();
        let (tee, _) = doc.insert_component("tee.mitcad", &options).unwrap();
        let (flat, _) = doc.insert_component("flat.mitcad", &options).unwrap();
        assert_eq!(steel_of(&doc, flat), steel("S355J2", THIN));
        // The flat's file has the strength of a thick part now.
        save_steel(&dir, "flat.mitcad", THICK);
        let messages = doc.update_links(Some(&dir)).unwrap();
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert_eq!(steel_of(&doc, flat), steel("S355J2 (2)", THICK));
        assert_eq!(steel_of(&doc, tee), steel("S355J2", THIN));
        // And back: the first material is found again.
        save_steel(&dir, "flat.mitcad", THIN);
        doc.update_links(Some(&dir)).unwrap();
        assert_eq!(steel_of(&doc, flat), steel("S355J2", THIN));
        assert_eq!(doc.custom_materials().len(), 2);
        mitcad_model::testing::remove_temp(&dir);
    }
}

#[test]
fn a_replacement_brings_its_own_strength() {
    let dir = steel_parts("inserted-strengths-replace");
    let mut doc = holder();
    let (tee, _) = doc
        .insert_component("tee.mitcad", &from(&dir, true))
        .unwrap();
    let (_, occurrence) = doc
        .insert_component("flat.mitcad", &from(&dir, true))
        .unwrap();
    for (file, expected) in [
        ("bar.mitcad", steel("S355J2 (2)", THICK)),
        ("flat.mitcad", steel("S355J2", THIN)),
    ] {
        let reply = command(
            &mut doc,
            json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
                   "path": file, "base": dir.to_string_lossy()}),
        );
        let new: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
        assert_eq!(steel_of(&doc, new), expected, "{file}");
        assert_eq!(steel_of(&doc, tee), steel("S355J2", THIN), "{file}");
    }
    mitcad_model::testing::remove_temp(&dir);
}

/// The library's part: a thin part's steel at V1, a thick one's at V2.
fn steel_versions(own: &str) -> Document<MockKernel> {
    steel_part(if own == "test_oak" { THIN } else { THICK })
}

#[test]
fn a_library_part_made_again_takes_its_versions_strength() {
    for options in [InsertOptions::default(), with_options(None)] {
        let mut doc = holder();
        doc.set_link_resolver(Some(Library::of(steel_versions)));
        let (part_uid, _) = doc
            .insert_library_component(&part("v1.0.0"), &options)
            .unwrap();
        assert_eq!(steel_of(&doc, part_uid), steel("S355J2", THIN));
        for (rev, expected) in [
            ("v1.1.0", steel("S355J2 (2)", THICK)),
            ("v1.0.0", steel("S355J2", THIN)),
        ] {
            doc.update_library_parts(&[LibraryChange {
                component: part_uid,
                rev: Some(rev.to_owned()),
                config: None,
            }])
            .unwrap();
            assert_eq!(steel_of(&doc, part_uid), expected, "{rev}");
        }
        assert_eq!(doc.custom_materials().len(), 2);
    }
}

#[test]
fn a_design_whose_parts_shared_a_strength_opens_as_it_was() {
    let dir = steel_parts("inserted-strengths-before");
    let mut doc = holder();
    let (tee, _) = doc
        .insert_component("tee.mitcad", &from(&dir, true))
        .unwrap();
    let (bar, _) = doc
        .insert_component("bar.mitcad", &from(&dir, true))
        .unwrap();
    // As it was saved before: the bar took the tee's material.
    let shared = doc.body_attributes(bodies(&doc, tee)[0]).material.clone();
    let bar_body = bodies(&doc, bar)[0];
    let mut state = doc.state().clone();
    state.materials.truncate(1);
    state.body_attributes.get_mut(&bar_body).unwrap().material = shared.clone();
    for f in &mut state.features {
        if f.uid == bar_body.feature
            && let FeatureDef::Base(base) = &mut Arc::make_mut(f).def
        {
            base.bodies[0].material = shared.clone();
        }
    }
    let mut old = Document::from_state(MockKernel::default(), state);
    old.recompute();
    let saved = dir.join("holder.mitcad");
    old.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut opened = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    opened.recompute();
    // Opened, and its unchanged links read: nothing is renamed or added.
    let messages = opened.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    assert_eq!(opened.custom_materials(), old.custom_materials());
    assert_eq!(steel_of(&opened, tee), steel("S355J2", THIN));
    assert_eq!(steel_of(&opened, bar), steel("S355J2", THIN));
    // The bar's file changed: it takes its own strength then.
    let mut changed = steel_part(THICK);
    block(&mut changed, 20.0);
    changed
        .save_file(&dir.join("bar.mitcad"), FileFormat::Auto)
        .unwrap();
    opened.update_links(Some(&dir)).unwrap();
    let (material, _) = opened.body_material(bar_body, None);
    assert_eq!(material.name, "S355J2 (2)");
    assert_eq!(material.properties.yield_strength, Some(THICK.0));
    assert_eq!(steel_of(&opened, tee), steel("S355J2", THIN));
    mitcad_model::testing::remove_temp(&dir);
}

/// mitcad#6646: steels that agree in all but their S-N curve, one of them
/// without a curve, are materials of their own, so that a fatigue study of
/// each component takes its own curve.
#[test]
fn components_of_another_sn_curve_bring_a_material_of_their_own() {
    let dir = mitcad_model::testing::unique_temp_dir("inserted-sn-curves");
    std::fs::create_dir_all(&dir).unwrap();
    let parts = [
        ("smooth.mitcad", vec![[1e3, 420.0], [1e6, 235.0]]),
        ("rough.mitcad", vec![[1e3, 420.0], [1e6, 190.0]]),
        ("untested.mitcad", Vec::new()),
    ];
    for (file, curve) in &parts {
        let mut doc = steel_part(THIN);
        command(
            &mut doc,
            json!({"cmd": "edit_material", "id": "s355j2", "properties": {"sn_curve": curve}}),
        );
        doc.save_file(&dir.join(file), FileFormat::Auto).unwrap();
    }
    for (way, options) in ways(&dir) {
        let mut doc = holder();
        // Each is found again by a second insert.
        for _ in 0..2 {
            for ((file, curve), name) in parts.iter().zip(["S355J2", "S355J2 (2)", "S355J2 (3)"]) {
                let (component, _) = doc.insert_component(file, &options).unwrap();
                assert_eq!(steel_of(&doc, component), steel(name, THIN), "{way} {file}");
                let (material, _) = doc.body_material(bodies(&doc, component)[0], None);
                assert_eq!(&material.properties.sn_curve, curve, "{way} {file}");
            }
        }
        assert_eq!(doc.custom_materials().len(), 3, "{way}");
    }
    mitcad_model::testing::remove_temp(&dir);
}
