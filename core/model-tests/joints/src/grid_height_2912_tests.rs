// SPDX-License-Identifier: MIT
//! A grid mount frame's free height (mitcad#2912) with the mock kernel and
//! a library in memory: a grid inside a case has a ceiling, and a part
//! placed by its foot that reaches higher is refused in words, in the
//! preview too. The part's height above its foot comes from its bodies'
//! bounds (with its row), or from its foot's own `height`.
//!
//! The mock's blocks are boxes from their sketch's corner: a bin 42 x 42 x
//! 63 with its foot in the middle of its bottom reaches 63 mm above it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::joint::MountKind;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::FeatureUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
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

/// A number of an answer, near `expected`.
fn assert_mm(value: &Value, expected: f64) {
    let got = value
        .as_f64()
        .unwrap_or_else(|| panic!("{value} is no number, {expected} mm expected"));
    assert!((got - expected).abs() < 1e-6, "{got} != {expected}");
}

/// A design of one box `size` from the origin and joint origins on fixed
/// planes, each `(origin, normal, mount)`.
fn part(size: [f64; 3], frames: &[(Vec3, Vec3, Value)]) -> String {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], size[2], "new_body", &[]), None)
        .unwrap();
    for (origin, normal, mount) in frames {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "joint_origin",
                "geometry": {"origin": origin, "normal": normal, "x_axis": [1, 0, 0]},
                "mount": mount}}),
        );
    }
    doc.to_json()
}

/// A 1 x 1 bin `height` tall, its foot in the middle of its bottom; the
/// foot's own mount fields added from `extra`.
fn bin(height: f64, extra: Value) -> String {
    let mut foot = json!({"name": "foot", "kind": "foot", "footprint": [1, 1],
                          "pitch": [42, 42]});
    if let (Value::Object(foot), Value::Object(extra)) = (&mut foot, extra) {
        foot.extend(extra);
    }
    part(
        [42.0, 42.0, height],
        &[([21.0, 21.0, 0.0], [0.0, 0.0, -1.0], foot)],
    )
}

/// A bin whose height is the parameter `h` (21 mm), in the rows `short`
/// (21 mm) and `tall` (63 mm).
fn bin_by_rows() -> String {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "h", "expression": "21 mm"}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(42.0), &num(42.0))
        .unwrap()
        .region;
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": sketch, "region": region}],
            "extent": {"type": "distance", "distance": "h"}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [21, 21, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
            "mount": {"name": "foot", "kind": "foot", "footprint": [1, 1], "pitch": [42, 42]}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "selectors": ["Units"], "parameters": ["h"], "default": "short",
            "rows": [{"name": "short", "select": {"Units": "3"}, "values": {"h": "21 mm"}},
                     {"name": "tall", "select": {"Units": "9"}, "values": {"h": "63 mm"}}]}}),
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
            library: "test-grid-height".to_owned(),
            url: "https://example.org/grid-height.git".to_owned(),
            library_name: "Test grid height".to_owned(),
            component: request.component.clone(),
            authors: vec!["Mount makers".to_owned()],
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

/// A case (a 3 x 2 grid of 42 mm on its floor at z 5, 42 mm of room above
/// it), a baseplate of the same grid without a ceiling, and bins: 21 and
/// 63 mm tall, one 63 mm tall whose foot says 40 mm, and one by rows.
fn library() -> Arc<Parts> {
    let mut designs = BTreeMap::new();
    let mut add = |id: &str, name: &str, text: String| {
        designs.insert(id.to_owned(), (name.to_owned(), text));
    };
    add(
        "case",
        "Case",
        part(
            [126.0, 84.0, 5.0],
            &[(
                [0.0, 0.0, 5.0],
                [0.0, 0.0, 1.0],
                json!({"name": "grid", "kind": "grid", "pitch": [42, 42], "cells": [3, 2],
                       "height": 42}),
            )],
        ),
    );
    add(
        "baseplate",
        "Baseplate",
        part(
            [126.0, 84.0, 5.0],
            &[(
                [0.0, 0.0, 5.0],
                [0.0, 0.0, 1.0],
                json!({"name": "grid", "kind": "grid", "pitch": [42, 42], "cells": [3, 2]}),
            )],
        ),
    );
    add("bin3", "Bin 1x1x3", bin(21.0, json!({})));
    add("bin9", "Bin 1x1x9", bin(63.0, json!({})));
    add(
        "declared",
        "Bin 1x1x9 declared",
        bin(63.0, json!({"height": 40})),
    );
    add("rows", "Bin by rows", bin_by_rows());
    Arc::new(Parts { designs })
}

fn library_part(component: &str) -> Value {
    json!({"id": "test-grid-height", "url": "https://example.org/grid-height.git", "rev": V1,
           "component": component})
}

/// A design with the library, the case and the baseplate inserted; the
/// case's and the baseplate's grid features.
fn bench() -> (Document<MockKernel>, Value, Value) {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library()));
    let case = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("case")}),
    );
    let plate = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("baseplate"),
               "transform": {"translation": [0, 200, 0]}}),
    );
    (
        doc,
        case["frames"][0]["feature"].clone(),
        plate["frames"][0]["feature"].clone(),
    )
}

fn on(occurrence: &str, grid: &Value, point: Value) -> Value {
    json!({"occurrence": occurrence, "geometry": grid, "point": point})
}

#[test]
fn a_grids_free_height_is_checked_and_kept_in_the_file() {
    let mut doc = Document::new(MockKernel::default());
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
            "mount": {"name": "grid", "kind": "grid", "pitch": [42, 42], "cells": [3, 2],
                      "height": 42}}}),
    );
    let text = doc.to_json();
    let mut reopened = Document::from_json(&text, MockKernel::default()).unwrap();
    // A file read is evaluated only by a recompute: the frames need the
    // joint origin's datum.
    reopened.recompute();
    let uid: FeatureUid = added["uid"].as_str().unwrap().parse().unwrap();
    let FeatureDef::JointOrigin(def) = &reopened.feature(uid).unwrap().def else {
        panic!("a joint origin");
    };
    let mount = def.mount.clone().unwrap();
    assert_eq!(mount.kind, MountKind::Grid);
    assert_eq!(mount.height_mm(), Some(42.0));
    // The frames query gives it.
    let frames = query(&reopened, json!({"query": "mount_frames"}));
    assert_eq!(frames["frames"][0]["kind"], "grid", "{frames}");
    assert_mm(&frames["frames"][0]["height"], 42.0);

    for (mount, expected) in [
        (
            json!({"name": "grid", "kind": "grid", "pitch": [42, 42], "cells": [3, 2],
                   "height": 0}),
            "the height is a length above 0",
        ),
        (
            json!({"name": "foot", "kind": "foot", "footprint": [1, 1], "height": -5}),
            "the height is a length above 0",
        ),
        (
            json!({"name": "base", "kind": "face", "height": 10}),
            "a face frame has no height (a grid's, a foot's or a shaft's)",
        ),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
                   "mount": mount}}),
        );
        assert!(error.contains(expected), "{mount}: {error}");
    }
}

#[test]
fn a_part_taller_than_a_grids_free_height_is_refused_in_words_and_in_the_preview() {
    let (mut doc, case, plate) = bench();

    // A bin 21 mm tall fits under the 42 mm: placed, the preview's grid
    // telling both heights.
    let low = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("bin3"),
               "mount": {"at": on("Case:1", &case, json!([21, 21, 5]))}}),
    );
    assert_eq!(low["mount"]["grid"]["cell"], json!([0, 0]));
    assert_mm(&low["mount"]["grid"]["height"], 42.0);
    assert_mm(&low["mount"]["grid"]["part_height"], 21.0);

    // A bin 63 mm tall is refused in words; the document is as it was.
    let before = doc.to_json();
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("bin9"),
               "mount": {"at": on("Case:1", &case, json!([63, 21, 5]))}}),
    );
    assert!(
        error.contains("Bin 1x1x9 is 63 mm tall; Case:1's grid has room for 42 mm"),
        "{error}"
    );
    assert_eq!(doc.to_json(), before);

    // The preview says so instead of failing.
    let preview = query(
        &doc,
        json!({"query": "mount_preview", "library": library_part("bin9"),
               "mount": {"at": on("Case:1", &case, json!([63, 21, 5]))}}),
    );
    let problems = preview["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{preview}");
    assert!(
        problems[0]
            .as_str()
            .unwrap()
            .contains("Bin 1x1x9 is 63 mm tall; Case:1's grid has room for 42 mm"),
        "{preview}"
    );
    assert!(preview.get("grid").is_none(), "{preview}");

    // A gap counts: 21 mm lifted 25 mm reaches 46 mm.
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("bin3"),
               "mount": {"at": on("Case:1", &case, json!([63, 21, 5])), "offset": "25 mm"}}),
    );
    assert!(
        error
            .contains("Bin 1x1x3 is 21 mm tall and lifted 25 mm; Case:1's grid has room for 42 mm"),
        "{error}"
    );

    // A foot that gives its height goes by it, not by its bounds.
    let declared = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("declared"),
               "mount": {"at": on("Case:1", &case, json!([63, 21, 5]))}}),
    );
    assert_mm(&declared["mount"]["grid"]["part_height"], 40.0);
    assert_eq!(declared["mount"]["grid"]["cell"], json!([1, 0]));

    // A grid without a height takes any bin.
    let tall = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("bin9"),
               "mount": {"at": on("Baseplate:1", &plate, json!([21, 221, 5]))}}),
    );
    assert_eq!(tall["mount"]["grid"]["height"], Value::Null);
    assert_mm(&tall["mount"]["grid"]["part_height"], 63.0);
}

#[test]
fn the_parts_height_follows_its_row() {
    let (mut doc, case, _) = bench();
    let rows = |config: &str| {
        let mut part = library_part("rows");
        part["config"] = json!(config);
        part
    };
    // The short row (h = 21 mm) fits.
    let short = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": rows("short"),
               "mount": {"at": on("Case:1", &case, json!([21, 21, 5]))}}),
    );
    assert_mm(&short["mount"]["grid"]["part_height"], 21.0);
    // The tall row (h = 63 mm) of the same part does not.
    let preview = query(
        &doc,
        json!({"query": "mount_preview", "library": rows("tall"),
               "mount": {"at": on("Case:1", &case, json!([63, 21, 5]))}}),
    );
    let problem = preview["problems"][0].as_str().unwrap_or_default();
    assert!(
        problem.contains("is 63 mm tall; Case:1's grid has room for 42 mm"),
        "{preview}"
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_component", "library": rows("tall"),
               "mount": {"at": on("Case:1", &case, json!([63, 21, 5]))}}),
    );
    assert!(error.contains("is 63 mm tall"), "{error}");
}
