// SPDX-License-Identifier: MIT
//! Casework (mitcad#2604, step 3) through the JSON api with the mock
//! kernel: a casework whose sizes do not hold its panels, or with a field
//! its type does not use, is refused in words and leaves nothing (no
//! component, parameter, feature or undo step), even when the refusal comes
//! after its component and parameters were made. What a casework plans
//! (its panels, their expressions and joints) is tested in
//! `core/model-api/src/casework.rs`; the panels and joints with OCCT, with
//! exact volumes and a size changed afterwards, in `cli.casework`
//! (`tools/cli/tests/casework.json`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The refusal of a command in a new design without libraries, which it
/// must leave as it was.
fn refused(value: Value) -> String {
    refused_in(&mut Document::new(MockKernel::default()), value)
}

/// The refusal of a command, which must leave the design as it was.
fn refused_in(doc: &mut Document<MockKernel>, value: Value) -> String {
    let (features, components, depth) = (
        doc.features().count(),
        doc.assembly().components.len(),
        doc.undo_depth(),
    );
    let parameters = doc.parameters().len();
    let error = doc
        .command(&value.to_string())
        .expect_err("refused")
        .to_string();
    assert_eq!(doc.features().count(), features, "{error}");
    assert_eq!(doc.assembly().components.len(), components, "{error}");
    assert_eq!(doc.parameters().len(), parameters, "{error}");
    assert_eq!(doc.undo_depth(), depth, "{error}");
    error
}

#[test]
fn sizes_that_do_not_hold_the_panels_are_refused_and_leave_nothing() {
    for (value, words) in [
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 30, "depth": 300,
                   "height": 600}),
            "the cabinet must be wider than its two sides are thick",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 80, "shelves": 3}),
            "the cabinet is too low for its top, bottom and shelves",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 600, "joint_depth": 18}),
            "the joints must be shallower than the panels are thick",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 150, "shelf_joint": "pins", "shelves": 1}),
            "the cabinet is too low for rows of shelf pins",
        ),
        (
            json!({"cmd": "add_casework", "type": "box", "width": 200, "depth": 15,
                   "height": 80}),
            "the box must be deeper than its front and back are thick",
        ),
        (
            json!({"cmd": "add_casework", "type": "box", "width": 200, "depth": 120,
                   "height": 16, "lid": "sliding"}),
            "the sliding lid's groove meets the bottom: make the box higher",
        ),
        (
            json!({"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450,
                   "height": 150, "slide_clearance": -1}),
            "the room for the slides must not be negative",
        ),
        (
            json!({"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450,
                   "height": 150, "lid": "sliding"}),
            "a drawer does not use the field lid",
        ),
        // Four drawers in 100 mm: each box (100 - 36) / 4 - 10 = 6 high,
        // too low for its bottom in a groove (mitcad#2604, step 3).
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 100, "drawers": 4}),
            "the drawer is too low for its bottom",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 600, "drawers": 2, "door_gap": -1}),
            "the gap round the drawer fronts must not be negative",
        ),
    ] {
        let error = refused(value.clone());
        assert!(
            error.contains(words),
            "{value}: expected {words:?}, got {error:?}"
        );
    }
}

#[test]
fn a_casework_reads_its_type_and_sizes() {
    let error = refused(
        json!({"cmd": "add_casework", "type": "wardrobe", "width": 1,
                               "depth": 1, "height": 1}),
    );
    assert!(error.contains("unknown variant `wardrobe`"), "{error}");
    let error = refused(json!({"cmd": "add_casework", "type": "box", "width": 200,
                               "height": 80}));
    assert!(error.contains("missing field `depth`"), "{error}");
}

// Hinges and drawer slides from a library (mitcad#2604, step 3).

const V1: &str = "1111111111111111111111111111111111111111";

/// A part of one box `size` from the origin with one mount frame: its
/// origin, z and x, and its `mount`.
fn hardware_part(size: [f64; 3], origin: [f64; 3], z: [f64; 3], mount: Value) -> String {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], size[2], "new_body", &[]), None)
        .unwrap();
    doc.command(
        &json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": origin, "normal": z, "x_axis": [1, 0, 0]}, "mount": mount}})
        .to_string(),
    )
    .unwrap();
    doc.to_json()
}

/// A library in memory with a hinge (its frame `door` at its origin, z
/// into the door, x along its arm) and a slide (its frame `side` at its
/// origin, z towards the cabinet's side, x along the slide), as the
/// library's generic parts have them.
struct Hardware {
    designs: BTreeMap<String, (String, String)>,
}

impl LinkResolver for Hardware {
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
            library: "test-hardware".to_owned(),
            url: "https://example.org/hardware.git".to_owned(),
            library_name: "Test hardware".to_owned(),
            component: request.component.clone(),
            authors: vec!["Hardware makers".to_owned()],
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

fn hardware_design() -> Document<MockKernel> {
    let mut designs = BTreeMap::new();
    designs.insert(
        "hinge".to_owned(),
        (
            "Hinge".to_owned(),
            hardware_part(
                [52.0, 16.0, 11.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, -1.0],
                json!({"name": "door", "kind": "face"}),
            ),
        ),
    );
    designs.insert(
        "slide".to_owned(),
        (
            "Slide".to_owned(),
            hardware_part(
                [450.0, 12.7, 45.0],
                [0.0, 0.0, 0.0],
                [0.0, -1.0, 0.0],
                json!({"name": "side", "kind": "face"}),
            ),
        ),
    );
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Hardware { designs })));
    // Boxes with their faces on their bounds and the sides' rectangles as
    // their outlines, so that the casework's Wood Joints find their end
    // faces (wood_joint_tests' boards).
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    doc
}

fn hardware_ref(component: &str) -> Value {
    json!({"id": "test-hardware", "url": "https://example.org/hardware.git", "rev": "v1.0.0",
           "component": component})
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

/// Where an inserted part's occurrence is placed: its translation, and
/// where its x and z axes point.
fn placed(doc: &Document<MockKernel>, part: &Value) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let uid: OccurrenceUid = part["occurrence"].as_str().unwrap().parse().unwrap();
    let placement = doc.placement(uid).unwrap();
    (
        placement.translation,
        placement.apply_vector([1.0, 0.0, 0.0]),
        placement.apply_vector([0.0, 0.0, 1.0]),
    )
}

fn part_named<'a>(result: &'a Value, place: &str) -> &'a Value {
    result["hardware"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["place"] == place)
        .unwrap_or_else(|| panic!("no {place} in {result}"))
}

/// A cabinet 600 wide and 720 high with two doors (2 mm gaps, 716 mm high):
/// two hinges on each door's back, 22.5 mm in from its hinged edge and
/// 100 mm from its ends, the cup into the door and the arm towards the
/// side it hinges on; they follow the cabinet's height; one undo takes the
/// casework and its hinges back.
#[test]
fn a_cabinets_doors_get_their_hinges_by_the_hinges_mount_frame() {
    let mut doc = hardware_design();
    let components = doc.assembly().components.len();
    let result: Value = serde_json::from_str(
        &doc.command(
            &json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                    "height": 720, "shelves": 1, "doors": 2, "hinges": hardware_ref("hinge")})
            .to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    let hinges = result["hardware"].as_array().unwrap();
    assert_eq!(hinges.len(), 4, "{result}");
    assert!(hinges.iter().all(|h| h["kind"] == "hinge"), "{result}");
    // The left door's lower hinge: the cup's centre on the door's back
    // (y = 0), the hinge's z (into the door) along -y, its arm along -x.
    let (at, x, z) = placed(&doc, part_named(&result, "Left Door Hinge 1"));
    assert!(near(at, [24.5, 0.0, 102.0]), "{at:?}");
    assert!(near(x, [-1.0, 0.0, 0.0]), "{x:?}");
    assert!(near(z, [0.0, 1.0, 0.0]), "{z:?}");
    // The right door's upper hinge, its arm towards the right side.
    let (at, x, _) = placed(&doc, part_named(&result, "Right Door Hinge 2"));
    assert!(near(at, [575.5, 0.0, 618.0]), "{at:?}");
    assert!(near(x, [1.0, 0.0, 0.0]), "{x:?}");
    // A higher cabinet: the upper hinges go up with the doors' tops.
    doc.command(
        &json!({"cmd": "set_parameter", "name": "Cabinet1_Height", "value": 900}).to_string(),
    )
    .unwrap();
    let (at, _, _) = placed(&doc, part_named(&result, "Right Door Hinge 2"));
    assert!(near(at, [575.5, 0.0, 798.0]), "{at:?}");
    // One undo each: the height, then the casework with its hinges.
    doc.command(&json!({"cmd": "undo"}).to_string()).unwrap();
    doc.command(&json!({"cmd": "undo"}).to_string()).unwrap();
    assert_eq!(doc.assembly().components.len(), components);
}

/// A drawer 400 wide and 150 high: a slide on each side at its front,
/// halfway up, its frame on the plane of the slide's outer face (12.7 mm
/// out), facing the side it mounts on, running to the back.
#[test]
fn a_drawers_slides_go_on_both_sides_by_the_slides_mount_frame() {
    let mut doc = hardware_design();
    let result: Value = serde_json::from_str(
        &doc.command(
            &json!({"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450,
                    "height": 150, "corner": "butt", "slides": hardware_ref("slide")})
            .to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(result["hardware"].as_array().unwrap().len(), 2, "{result}");
    let left = part_named(&result, "Drawer Left Slide");
    let uid: OccurrenceUid = left["occurrence"].as_str().unwrap().parse().unwrap();
    let placement = doc.placement(uid).unwrap();
    assert!(
        near(placement.translation, [-12.7, 0.0, 75.0]),
        "{placement:?}"
    );
    // Along the slide to the back; its frame's z (the slide's -y) towards
    // the left.
    assert!(near(
        placement.apply_vector([1.0, 0.0, 0.0]),
        [0.0, 1.0, 0.0]
    ));
    assert!(near(
        placement.apply_vector([0.0, -1.0, 0.0]),
        [-1.0, 0.0, 0.0]
    ));
    let right = part_named(&result, "Drawer Right Slide");
    let uid: OccurrenceUid = right["occurrence"].as_str().unwrap().parse().unwrap();
    let placement = doc.placement(uid).unwrap();
    assert!(
        near(placement.translation, [412.7, 0.0, 75.0]),
        "{placement:?}"
    );
    assert!(near(
        placement.apply_vector([0.0, -1.0, 0.0]),
        [1.0, 0.0, 0.0]
    ));

    // A cabinet's drawers: a pair for each, on the sides' inside faces.
    let mut doc = hardware_design();
    let result: Value = serde_json::from_str(
        &doc.command(
            &json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 500,
                    "height": 600, "drawers": 2, "slides": hardware_ref("slide")})
            .to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(result["hardware"].as_array().unwrap().len(), 4, "{result}");
    // Drawer 2: its share of the opening from 18 + 282 up, 282 high.
    let (at, _, _) = placed(&doc, part_named(&result, "Drawer 2 Right Slide"));
    assert!(near(at, [582.0, 0.0, 441.0]), "{at:?}");
}

/// Hardware the casework has no place for, a field that names no library
/// part, a part where no library is set up and a part the library does not
/// have are refused in words and leave nothing.
#[test]
fn hardware_without_a_place_or_a_part_is_refused() {
    for (value, words) in [
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 720, "hinges": hardware_ref("hinge")}),
            "a cabinet without doors does not use the field hinges",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 720, "slides": hardware_ref("slide")}),
            "a cabinet without drawers does not use the field slides",
        ),
        (
            json!({"cmd": "add_casework", "type": "box", "width": 200, "depth": 120,
                   "height": 80, "hinges": hardware_ref("hinge")}),
            "a box does not use the field hinges",
        ),
        (
            json!({"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450,
                   "height": 150, "slides": "slide"}),
            "the field slides names a library's part",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 150, "shelves": 0, "doors": 1, "hinges": hardware_ref("hinge")}),
            "the doors are too low for their hinges",
        ),
        (
            json!({"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450,
                   "height": 150, "corner": "butt", "slides": hardware_ref("slide")}),
            "the casework's slides could not be placed",
        ),
    ] {
        let error = refused(value.clone());
        assert!(
            error.contains(words),
            "{value}: expected {words:?}, got {error:?}"
        );
    }
    // A library that is set up, without the part asked for.
    let error = refused_in(
        &mut hardware_design(),
        json!({"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450,
               "height": 150, "corner": "butt", "slides": hardware_ref("rail")}),
    );
    assert!(
        error.contains("the casework's slides could not be placed")
            && error.contains("the library has no rail"),
        "{error}"
    );
}

/// Shop drawings (mitcad#2604, step 5): a plywood box with plain corners
/// (its sides, front, back and bottom) gets a sheet per panel, each named
/// after it with a base view and the views right of it and above it, and
/// notes of its size; one undo step; a design without wooden parts is
/// refused in words.
#[test]
fn shop_drawings_have_a_sheet_per_wooden_part() {
    let mut doc = hardware_design();
    doc.command(
        &json!({"cmd": "add_casework", "type": "box", "width": 200, "depth": 120, "height": 80,
                "corner": "butt", "material": "plywood_birch"})
        .to_string(),
    )
    .unwrap();
    let made: Value = serde_json::from_str(
        &doc.command(&json!({"cmd": "add_shop_drawings", "name": "Box parts"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(made["name"], "Box parts", "{made}");
    let sheets = made["sheets"].as_array().unwrap();
    let names: BTreeSet<&str> = sheets.iter().filter_map(|s| s["name"].as_str()).collect();
    assert_eq!(
        names,
        BTreeSet::from(["Left Side", "Right Side", "Front", "Back", "Bottom"]),
        "{made}"
    );
    for sheet in sheets {
        assert_eq!(sheet["views"].as_array().unwrap().len(), 3, "{sheet}");
        let notes = sheet["notes"].as_array().unwrap();
        assert_eq!(notes[0], sheet["name"], "{sheet}");
        assert!(
            notes
                .iter()
                .any(|n| n.as_str().unwrap().starts_with("Size: ")),
            "{sheet}"
        );
    }
    assert_eq!(doc.undo_label(), Some("Shop Drawings Box parts"));
    // Only the bodies given.
    let left = sheets.iter().find(|s| s["name"] == "Left Side").unwrap()["body"].clone();
    let made: Value = serde_json::from_str(
        &doc.command(&json!({"cmd": "add_shop_drawings", "bodies": [left]}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(made["sheets"].as_array().unwrap().len(), 1, "{made}");
    let error = refused(json!({"cmd": "add_shop_drawings"}));
    assert!(
        error.contains("the design has no panels or parts joined by wood joints to draw"),
        "{error}"
    );
}
