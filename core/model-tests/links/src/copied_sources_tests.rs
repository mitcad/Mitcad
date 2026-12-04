// SPDX-License-Identifier: MIT
//! A copy of another design brings the library sources of its derived parts
//! (mitcad#2676): a frame design with a board from a library in memory,
//! sized by the frame's parameter, inserted as a copy into a new design and
//! into a design that already has the board's source. Before, the copy left
//! the sources behind: its derived parts failed ("library source S1 is not
//! in the design") and the design saved could not be opened again.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::build::SourceId;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::FeatureUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "2222222222222222222222222222222222222222";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// A board `width` wide, 20 mm thick and `Length` long, Length an option
/// (300 mm to 2000 mm by 10 mm).
fn board(width: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "W", "expression": width}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "1200 mm",
               "min": "300 mm", "max": "2000 mm", "step": "10 mm"}),
    )
    .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("W".into()),
            &ValueInput::Number(20.0),
        )
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": "Length"}, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Length"],
            "default": "Standard",
            "rows": [{"name": "Standard", "values": {"Length": "1200 mm"},
                      "designation": "Board standard"}],
            "rules": []}}),
    )
    .unwrap();
    doc
}

/// The library in memory: the board 200 mm wide at one version.
struct Library {
    text: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.rev != V1 {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-boards".to_owned(),
            url: "https://example.org/boards.git".to_owned(),
            library_name: "Test boards".to_owned(),
            component: request.component.clone(),
            authors: vec!["Board makers".to_owned()],
            path: "boards/board.mitcad".to_owned(),
            name: "Board".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Board {Length}".to_owned(),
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

/// A frame: the parameter Span (800 mm) and the board from the library,
/// Span - 40 mm long (a derived part of the source S1).
fn frame() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library {
        text: board("200 mm").to_json(),
    })));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Span", "expression": "800 mm"}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "insert_component", "library": {"id": "test-boards",
               "url": "https://example.org/boards.git", "rev": V1, "component": "board"},
               "parameters": {"Length": "Span - 40 mm"}}),
    )
    .unwrap();
    doc
}

/// The derived parts in timeline order: their uid and source.
fn derived_parts(doc: &Document<MockKernel>) -> Vec<(FeatureUid, SourceId)> {
    doc.features()
        .filter_map(|f| match &f.def {
            FeatureDef::DerivedPart(part) => Some((f.uid, part.source)),
            _ => None,
        })
        .collect()
}

/// The errors of the design's derived parts.
fn part_errors(doc: &Document<MockKernel>) -> Vec<String> {
    derived_parts(doc)
        .iter()
        .filter_map(|(uid, _)| {
            doc.status(*uid)
                .and_then(|s| s.error().map(|e| e.to_string()))
        })
        .collect()
}

#[test]
fn a_copy_of_a_design_brings_the_sources_of_its_derived_parts() {
    let dir = mitcad_model::testing::unique_temp_dir("2676-sources");
    let original = frame();
    assert_eq!(original.state().library_sources.0.len(), 1);
    std::fs::write(dir.join("frame.mitcad"), original.to_json()).unwrap();

    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "frame.mitcad", "base": dir.to_string_lossy(),
               "link": false, "name": "Frame copy"}),
    )
    .unwrap();
    let sources: Vec<SourceId> = doc.state().library_sources.iter().map(|s| s.id).collect();
    assert_eq!(sources, [SourceId(1)]);
    let parts = derived_parts(&doc);
    assert_eq!(parts.len(), 1, "{parts:?}");
    assert_eq!(parts[0].1, SourceId(1));
    assert_eq!(part_errors(&doc), Vec::<String>::new());

    // Saved and opened again, without the library.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.state().library_sources.0.len(), 1);
    assert_eq!(part_errors(&reopened), Vec::<String>::new());

    // One undo takes the copy and its source out.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert!(doc.state().library_sources.is_empty());
    assert!(derived_parts(&doc).is_empty());
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_copy_uses_the_source_the_design_has_and_adds_another_under_a_free_id() {
    let dir = mitcad_model::testing::unique_temp_dir("2676-shared-sources");
    let mut doc = frame();
    let saved = doc.to_json();
    std::fs::write(dir.join("frame.mitcad"), &saved).unwrap();
    // The same frame whose source is another design (the board 300 mm
    // wide) under the same id.
    let mut wide: Value = serde_json::from_str(&saved).unwrap();
    wide["library_sources"][0]["design"] = json!({"text": board("300 mm").to_json()});
    std::fs::write(dir.join("wide.mitcad"), wide.to_string()).unwrap();

    for file in ["frame.mitcad", "wide.mitcad"] {
        command(
            &mut doc,
            json!({"cmd": "insert_component", "path": file, "base": dir.to_string_lossy(),
                   "link": false}),
        )
        .unwrap();
    }
    // The design's own part and the frame's copy share S1; the wide
    // frame's source is added as S2.
    let sources: Vec<SourceId> = doc.state().library_sources.iter().map(|s| s.id).collect();
    assert_eq!(sources, [SourceId(1), SourceId(2)]);
    let parts: Vec<SourceId> = derived_parts(&doc).iter().map(|(_, s)| *s).collect();
    assert_eq!(parts, [SourceId(1), SourceId(1), SourceId(2)]);
    assert_eq!(part_errors(&doc), Vec::<String>::new());
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(part_errors(&reopened), Vec::<String>::new());
    mitcad_model::testing::remove_temp(&dir);
}
