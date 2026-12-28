// SPDX-License-Identifier: MIT
//! Library parts placed on shaft grooves (mitcad#6397) with the mock kernel
//! and a library in memory: a retaining ring whose frame names its groove
//! (`groove`: DIN 471, its size the option `Size`) takes the size the
//! groove found, sits against the groove's far wall and follows the shaft
//! to another size; a key takes its keyway's size and length; a part made
//! for another standard is refused, and an option given with the insert
//! stays.
//!
//! The mock's parts are boxes: only their options and places are checked.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::features::{SketchPlane, ValueInput};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, SegmentKey};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = query.to_string();
    match doc.query(&text) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn assert_near(a: Vec3, b: Vec3) {
    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-6), "{a:?} != {b:?}");
}

/// A part with the length parameters `options`, a box of `size` from the
/// origin and one mount frame.
fn part(
    options: &[(&str, &str)],
    size: [f64; 3],
    origin: Vec3,
    normal: Vec3,
    mount: Value,
) -> String {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in options {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], size[2], "new_body", &[]), None)
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": origin, "normal": normal, "x_axis": [1, 0, 0]},
            "mount": mount}}),
    );
    doc.to_json()
}

/// A ring 1.2 thick for the grooves of `standard`, its frame on the face
/// that bears on the groove's far wall.
fn ring(standard: &str) -> String {
    part(
        &[("Size", "20 mm")],
        [10.0, 10.0, 1.2],
        [0.0, 0.0, 1.2],
        [0.0, 0.0, 1.0],
        json!({"name": "groove", "kind": "shaft", "joint": "rigid",
               "groove": {"standard": standard, "size": "Size"}}),
    )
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
            library: "test-rings".to_owned(),
            url: "https://example.org/rings.git".to_owned(),
            library_name: "Test rings".to_owned(),
            component: request.component.clone(),
            authors: vec!["Ring makers".to_owned()],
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
    json!({"id": "test-rings", "url": "https://example.org/rings.git", "rev": V1,
           "component": component})
}

/// A shaft of the diameter `shaft_d` (25 mm), 60 long up z, and a library
/// of a ring, an E-clip and a key: the design, the shaft's body and side.
fn bench() -> (Document<MockKernel>, String, String) {
    let mut designs = BTreeMap::new();
    for (id, name, text) in [
        ("ring", "Ring", ring("din_471")),
        ("clip", "Clip", ring("din_6799")),
        (
            "key",
            "Key",
            part(
                &[("Size", "5 mm"), ("Length", "20 mm")],
                [20.0, 5.0, 5.0],
                [10.0, 2.5, 0.0],
                [0.0, 0.0, -1.0],
                json!({"name": "groove", "kind": "face", "joint": "rigid",
                       "groove": {"standard": "din_6885_1", "size": "Size", "length": "Length"}}),
            ),
        ),
    ] {
        designs.insert(id.to_owned(), (name.to_owned(), text));
    }
    let mut doc = Document::new(MockKernel::default());
    // The mock's round faces are as wide as the bounds.
    doc.kernel().cuts_keep_bounds.set(true);
    doc.set_link_resolver(Some(Arc::new(Parts { designs })));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "shaft_d", "expression": "25 mm"}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let added = doc
        .add_circle(sketch, [0.0, 0.0], &ValueInput::Name("shaft_d".into()))
        .unwrap();
    let shaft = doc
        .add_feature(
            &extrude(sketch, &[&added.region], 60.0, "new_body", &[]),
            None,
        )
        .unwrap()
        .uid;
    let side = FaceName::side(shaft, SegmentKey::closed(added.curves[0]));
    (doc, format!("{shaft}.b0"), side.to_string())
}

fn groove(doc: &mut Document<MockKernel>, body: &str, face: &str, extra: Value) -> FeatureUid {
    let mut value = json!({"type": "shaft_groove", "body": body, "face": face});
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    let added = command(doc, json!({"cmd": "add_feature", "def": value}));
    let uid = added["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    uid
}

/// A retaining ring's groove in the shaft, its bottom a cylinder about z:
/// the mock knows no cylinder of a groove, and a groove without a standard
/// of its own is a shaft's or a bore's by its bottom.
fn ring_groove(doc: &mut Document<MockKernel>, body: &str, face: &str) -> FeatureUid {
    let uid = groove(doc, body, face, json!({"kind": "retaining_ring"}));
    doc.kernel().face_cylinders.borrow_mut().insert(
        format!("{uid}:bottom"),
        Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, 1.7],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 23.9 / 2.0,
            length: 1.3,
            internal: false,
        },
    );
    uid
}

/// A part placed on the bottom of a groove.
fn on(component: &str, body: &str, groove: FeatureUid) -> Value {
    json!({"library": library_part(component),
           "mount": {"at": {"geometry": {"body": body, "face": format!("{groove}:bottom")},
                            "point": [12, 0, 2]}}})
}

fn with(request: &Value, key: &str, name: &str) -> Value {
    let mut request = request.clone();
    request[key] = json!(name);
    request
}

/// An option of a placed part: as it is written and its value, mm.
fn option(doc: &Document<MockKernel>, made: &Value, name: &str) -> (String, f64) {
    let component: ComponentUid = made["component"].as_str().unwrap().parse().unwrap();
    let options = doc.component_options(component).expect("its options");
    let state = &options.configured.expect("made").state;
    let id = state.parameters.find(name).unwrap();
    (
        options.parameters[name].clone(),
        state.parameters.value(id).unwrap(),
    )
}

/// Where a placed part's point is in the design.
fn place(doc: &Document<MockKernel>, made: &Value, point: Vec3) -> Vec3 {
    let uid: OccurrenceUid = made["occurrence"].as_str().unwrap().parse().unwrap();
    doc.placement(uid).unwrap().apply_point(point)
}

#[test]
fn a_ring_takes_its_grooves_size_and_follows_the_shaft() {
    let (mut doc, shaft, side) = bench();
    let cut = ring_groove(&mut doc, &shaft, &side);
    let request = on("ring", &shaft, cut);
    let preview = query(&doc, with(&request, "query", "mount_preview"));
    assert_eq!(preview["problems"], json!([]), "{preview}");
    assert_eq!(
        preview["groove"],
        json!({"feature": cut, "name": "ShaftGroove1", "standard": "din_471", "size": 25.0,
               "length": null}),
        "{preview}"
    );
    // By Diameter (mitcad#6398) has nothing to choose: the groove gives the
    // size, not its bottom's diameter.
    let mut by_diameter = with(&request, "query", "mount_preview");
    by_diameter["mount"]["size"] = json!("by_diameter");
    assert_eq!(query(&doc, by_diameter), preview);
    // Nor has the end that fits (mitcad#7310): the groove takes its frame.
    let mut fitting = with(&request, "query", "mount_preview");
    fitting["mount"]["frame_choice"] = json!("fit");
    let mut asked = query(&doc, fitting);
    assert_eq!(asked["frame_choice"], json!({"by": "kind"}), "{asked}");
    asked.as_object_mut().unwrap().remove("frame_choice");
    assert_eq!(asked, preview);
    let made = command(&mut doc, with(&request, "cmd", "insert_component"));
    assert_eq!(made["mount"]["groove"]["size"], 25.0, "{made}");
    assert_eq!(
        option(&doc, &made, "Size"),
        ("ring_size1".to_owned(), 25.0),
        "{made}"
    );
    // Against the far wall, 1.7 + 1.3 from the shaft's end, in the groove.
    assert_near(place(&doc, &made, [0.0, 0.0, 1.2]), [0.0, 0.0, 3.0]);
    assert_near(place(&doc, &made, [0.0, 0.0, 0.0]), [0.0, 0.0, 1.8]);

    // The shaft made 30: the ring for 30, at its groove's far wall.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "shaft_d", "expression": "30 mm"}),
    );
    assert_eq!(doc.status(cut), Some(&FeatureStatus::Ok));
    assert_eq!(option(&doc, &made, "Size").1, 30.0);
    assert_near(place(&doc, &made, [0.0, 0.0, 1.2]), [0.0, 0.0, 3.7]);

    // A size given with the insert is the part's own.
    let mut own = with(&request, "cmd", "insert_component");
    own["parameters"] = json!({"Size": "28 mm"});
    let made = command(&mut doc, own);
    assert_eq!(option(&doc, &made, "Size"), ("28 mm".to_owned(), 28.0));
}

#[test]
fn a_key_takes_its_keyways_size_and_length() {
    let (mut doc, shaft, side) = bench();
    let cut = groove(
        &mut doc,
        &shaft,
        &side,
        json!({"kind": "keyway", "offset": 5, "length": 32}),
    );
    let made = command(
        &mut doc,
        with(&on("key", &shaft, cut), "cmd", "insert_component"),
    );
    assert_eq!(option(&doc, &made, "Size"), ("key_size1".to_owned(), 8.0));
    assert_eq!(
        option(&doc, &made, "Length"),
        ("key_length1".to_owned(), 32.0)
    );
    // The middle of its bottom on the keyway's, 8.5 from the axis, its top
    // out of the shaft.
    let bottom = place(&doc, &made, [10.0, 2.5, 0.0]);
    let top = place(&doc, &made, [10.0, 2.5, 5.0]);
    assert_near(bottom, [8.5, 0.0, 21.0]);
    assert_near(top, [13.5, 0.0, 21.0]);
}

#[test]
fn a_part_for_another_standard_is_refused() {
    let (mut doc, shaft, side) = bench();
    let cut = ring_groove(&mut doc, &shaft, &side);
    let request = on("clip", &shaft, cut);
    let expected = "is made for a groove of DIN 6799, and this groove is of DIN 471: select a \
                    groove of its standard";
    let preview = query(&doc, with(&request, "query", "mount_preview"));
    assert!(
        preview["problems"][0]
            .as_str()
            .unwrap_or_default()
            .contains(expected),
        "{preview}"
    );
    let before = doc.to_json();
    let refused = doc
        .command(&with(&request, "cmd", "insert_component").to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains(expected), "{refused}");
    assert_eq!(doc.to_json(), before);
}
