// SPDX-License-Identifier: MIT
//! The print appearance of inserted components (mitcad#6169) with the mock
//! kernel: a block with a hole and a print appearance is inserted from a
//! library and from a file, linked and as a copy. The inserted body has the
//! depth, the face without relief and what the source's features made (its
//! hole stays smooth, though the holding design has no Hole feature). One
//! set on it in the holding design stays when the link is read again.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat, InsertOptions, LibraryPart, PrintSmooth};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const V1: &str = "1111111111111111111111111111111111111111";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&text).unwrap()
}

/// The source: a block 20 x 20 x 10 (F2.b0) with a hole (F3), its relief
/// `depth` deep on all faces but its bottom.
fn source(depth: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "hole",
              "placement": {"type": "face", "body": "F2.b0", "face": format!("F2:end({R})"),
                            "points": [[10, 10, 10]]},
              "diameter": 6, "extent": {"type": "through_all"}}},
            {"cmd": "set_print_appearance", "uid": "F2.b0", "setting":
              {"depth": depth, "detail": 0.5, "faces": [format!("F2:start({R})")],
               "exclude": ["holes"]}},
        ]),
    );
    doc
}

fn body(doc: &Document<MockKernel>, component: ComponentUid) -> BodyUid {
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    bodies[0]
}

/// The depth, how many faces are without relief as picked, and how many a
/// Hole feature made.
fn taken(doc: &Document<MockKernel>, body: BodyUid) -> Option<(f64, usize, usize)> {
    let (setting, inherited) = doc.print_appearance(body)?;
    let faces = doc
        .print_appearance_faces(body, setting, inherited)
        .unwrap();
    let holes = faces
        .kinds
        .iter()
        .filter(|kinds| kinds.contains(&PrintSmooth::Holes))
        .count();
    let off = faces.picked.iter().filter(|picked| !**picked).count();
    Some((setting.depth, off, holes))
}

/// The hole's faces in the source.
fn hole_faces() -> usize {
    let doc = source(0.5);
    let shape = doc.body_shape("F2.b0".parse().unwrap()).unwrap();
    let faces = doc.kernel().faces(shape).unwrap();
    let count = faces
        .iter()
        .filter(|f| f.names[0].starts_with("F3:"))
        .count();
    assert!(count > 0);
    count
}

struct Library;

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: source(0.5).to_json(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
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

#[test]
fn a_library_part_prints_as_its_design_says() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library)));
    let part = LibraryPart {
        library: "test-plates".to_owned(),
        url: "https://example.org/plates.git".to_owned(),
        rev: "v1.0.0".to_owned(),
        component: "plate".to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    };
    for link in [true, false] {
        let options = InsertOptions {
            link,
            ..InsertOptions::default()
        };
        let (component, _) = doc.insert_library_component(&part, &options).unwrap();
        assert_eq!(
            taken(&doc, body(&doc, component)),
            Some((0.5, 1, hole_faces())),
            "linked: {link}"
        );
    }
}

#[test]
fn a_linked_design_follows_its_source_until_one_is_set_here() {
    let dir = mitcad_model::testing::unique_temp_dir("inserted-print-appearance");
    let save = |depth: f64| {
        source(depth)
            .save_file(&dir.join("plate.mitcad"), FileFormat::Auto)
            .unwrap();
    };
    save(0.5);
    let options = || InsertOptions {
        link: true,
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let mut doc = Document::new(MockKernel::default());
    let (first, _) = doc.insert_component("plate.mitcad", &options()).unwrap();
    let (first, holes) = (body(&doc, first), hole_faces());
    assert_eq!(taken(&doc, first), Some((0.5, 1, holes)));
    save(0.8);
    doc.update_links(Some(&dir)).unwrap();
    assert_eq!(taken(&doc, first), Some((0.8, 1, holes)));
    // One set here stays, and still knows the source's hole.
    command(
        &mut doc,
        json!({"cmd": "set_print_appearance", "uid": first.to_string(), "setting": {"depth": 0.3}}),
    );
    save(0.6);
    doc.update_links(Some(&dir)).unwrap();
    assert_eq!(taken(&doc, first), Some((0.3, 0, holes)));
    // Taken away here, the source's does not come back.
    command(
        &mut doc,
        json!({"cmd": "set_print_appearance", "uid": first.to_string(), "setting": {"depth": 0}}),
    );
    assert_eq!(taken(&doc, first), None);
    save(0.7);
    doc.update_links(Some(&dir)).unwrap();
    assert_eq!(taken(&doc, first), None);
    mitcad_model::testing::remove_temp(&dir);
}
