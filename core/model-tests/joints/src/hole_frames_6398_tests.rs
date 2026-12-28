// SPDX-License-Identifier: MIT
//! A pin placed on another part's hole (mitcad#6398), with the mock kernel
//! and a library in memory: a `shaft` mount frame goes on a `hole` mount
//! frame, by its joint origin, by its name and by a click on the hole's
//! rim; the axes meet, the pin starts at the hole's face, turned over with
//! `flip` and lifted by `offset`; it follows the hole's part moved and made
//! one size larger; By Diameter takes the pin's size from the hole's, and
//! says in words when there is none.
//!
//! The clevis is a block 40 x 30 x W with its hole frame `pin` in its top
//! (z = W, z out of it), in the sizes 8 (W 20) and 10 (W 24). The pin's
//! frame `outside` is at its first end, z along it to its tip, in the sizes
//! 6, 8 and 10 of the lengths 20 and 30 (10 only 30 long).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::{Document, GeomRef};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const EPS: f64 = 1e-6;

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

/// The pin's design: its rows `<size>x<length>`.
fn pin() -> String {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("Size", "'6'"), ("Length", "20 mm"), ("Pin_D", "6 mm")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-3, -3],
            "length": "Pin_D", "width": "Pin_D", "height": "Length", "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
            "mount": {"name": "outside", "kind": "shaft", "diameter": "Pin_D"}}}),
    );
    let rows: Vec<Value> = [(6, 20), (6, 30), (8, 20), (8, 30), (10, 30)]
        .iter()
        .map(|(d, l)| {
            json!({"name": format!("{d}x{l}"), "values": {"Size": format!("'{d}'"),
                   "Length": format!("{l} mm"), "Pin_D": format!("{d} mm")}})
        })
        .collect();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {"options": ["Size", "Length"],
            "closed": true, "parameters": ["Pin_D"], "default": "6x20", "rows": rows}}),
    );
    doc.to_json()
}

/// The clevis' design (see the module documentation), with a face frame
/// `base` in its bottom beside its hole frame.
fn clevis() -> String {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("Size", "'8'"), ("Hole_D", "8 mm"), ("W", "20 mm")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-20, -15],
            "length": 40, "width": 30, "height": "W", "operation": "new_body"}}),
    );
    let top = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
            "definition": {"type": "offset", "plane": "xy", "distance": "W"}}}),
    )["uid"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": top,
            "mount": {"name": "pin", "kind": "hole", "diameter": "Hole_D"}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy", "flip": true,
            "mount": {"name": "base", "kind": "face"}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {"options": ["Size"],
            "closed": true, "parameters": ["Hole_D", "W"], "default": "8", "rows": [
                {"name": "8", "values": {"Size": "'8'", "Hole_D": "8 mm", "W": "20 mm"}},
                {"name": "10", "values": {"Size": "'10'", "Hole_D": "10 mm", "W": "24 mm"}}]}}),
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
            library: "test-pins".to_owned(),
            url: "https://example.org/pins.git".to_owned(),
            library_name: "Test pins".to_owned(),
            component: request.component.clone(),
            authors: vec!["Pin makers".to_owned()],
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

fn part(component: &str, config: &str) -> Value {
    json!({"id": "test-pins", "url": "https://example.org/pins.git", "rev": V1,
           "component": component, "config": config})
}

/// A design with the clevis of size `size`, turned so that its hole points
/// along the design's x and moved off the origin.
struct Bench {
    doc: Document<MockKernel>,
    clevis: Value,
}

fn bench(size: &str) -> Bench {
    let mut designs = BTreeMap::new();
    designs.insert("pin".to_owned(), ("Pin".to_owned(), pin()));
    designs.insert("clevis".to_owned(), ("Clevis".to_owned(), clevis()));
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Parts { designs })));
    let clevis = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": part("clevis", size),
               "transform": [[0, 0, 1, 100], [0, 1, 0, 50], [-1, 0, 0, 7]]}),
    );
    Bench { doc, clevis }
}

fn vec3(value: &Value) -> Vec3 {
    let xyz: Vec<f64> = value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    [xyz[0], xyz[1], xyz[2]]
}

impl Bench {
    /// The joint origin of the clevis' frame `name`.
    fn frame(&self, name: &str) -> Value {
        self.clevis["frames"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .unwrap_or_else(|| panic!("no frame {name}: {}", self.clevis))["feature"]
            .clone()
    }

    /// Where the clevis' hole frame is now in the design: on its face, and
    /// the way out of it.
    fn hole(&self) -> (Vec3, Vec3) {
        let frames = query(
            &self.doc,
            json!({"query": "mount_frames", "occurrence": self.clevis["occurrence"]}),
        );
        let hole = frames["frames"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == "pin")
            .unwrap()
            .clone();
        (
            vec3(&hole["frame"]["origin"]),
            vec3(&hole["frame"]["z_axis"]),
        )
    }

    /// `mount` on the hole frame with `more` fields.
    fn mount(&self, more: Value) -> Value {
        let mut mount = json!({"at": {"occurrence": self.clevis["occurrence"], "frame": "pin"}});
        for (key, value) in more.as_object().unwrap() {
            mount[key] = value.clone();
        }
        mount
    }

    fn place(&mut self, config: &str, mount: Value) -> Value {
        command(
            &mut self.doc,
            json!({"cmd": "insert_component", "library": part("pin", config), "mount": mount}),
        )
    }

    /// The pin's first end is `lift` off the hole's face along the way it
    /// comes from, on the hole's axis at both ends, and its way is into the
    /// hole (out of it when `flipped`).
    fn check(&self, pin: &Value, lift: f64, flipped: bool) {
        let uid: OccurrenceUid = pin["occurrence"].as_str().unwrap().parse().unwrap();
        let at = self.doc.placement(uid).unwrap();
        let (face, out) = self.hole();
        let from = if flipped { -1.0 } else { 1.0 };
        for along in [0.0, 20.0] {
            let have = at.apply_point([0.0, 0.0, along]);
            let want: Vec3 = std::array::from_fn(|i| face[i] + out[i] * from * (lift - along));
            assert!(
                (0..3).all(|i| (have[i] - want[i]).abs() < EPS),
                "{along} mm along the pin: {have:?}, not {want:?}"
            );
        }
        let joints = query(&self.doc, json!({"query": "joints"}));
        let joint = joints["joints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["uid"] == pin["joint"])
            .unwrap_or_else(|| panic!("no joint {}: {joints}", pin["joint"]))
            .clone();
        assert_eq!(joint["solved"], true, "{joint}");
    }
}

#[test]
fn a_pin_goes_on_a_clevis_hole_frame_and_follows_it() {
    for (lift, flipped) in [(0.0, false), (2.5, false), (0.0, true), (2.5, true)] {
        let mut b = bench("8");
        let mount = b.mount(json!({"offset": lift, "flip": flipped}));
        let pin = b.place("8x20", mount);
        // One undo step, on the hole's frame.
        assert_eq!(b.doc.undo_label(), Some("Insert Pin 8x20"));
        assert_eq!(pin["mount"]["target"]["geometry"], b.frame("pin"), "{pin}");
        assert_eq!(pin["mount"]["target"]["frame"], "pin", "{pin}");
        assert_eq!(pin["mount"]["target"]["diameter"], 8.0, "{pin}");
        let (face, out) = b.hole();
        assert!((face[0] - 120.0).abs() < EPS && (out[0] - 1.0).abs() < EPS);
        b.check(&pin, lift, flipped);
        // The clevis moved and turned.
        command(
            &mut b.doc,
            json!({"cmd": "set_occurrence_transform", "occurrence": b.clevis["occurrence"],
                   "transform": [[0, -1, 0, -30], [1, 0, 0, 12], [0, 0, 1, 3]]}),
        );
        let (face, _) = b.hole();
        assert!((face[2] - 23.0).abs() < EPS, "{face:?}");
        b.check(&pin, lift, flipped);
        // Its hole one size larger: the frame goes with the wider clevis.
        command(
            &mut b.doc,
            json!({"cmd": "update_library_parts", "changes": [
                {"component": b.clevis["component"], "config": "10"}]}),
        );
        let frames = query(
            &b.doc,
            json!({"query": "mount_frames", "occurrence": b.clevis["occurrence"]}),
        );
        assert_eq!(frames["frames"][0]["diameter"], 10.0, "{frames}");
        // The clevis is 24 thick now, moved 3 up.
        let (face, _) = b.hole();
        assert!((face[2] - 27.0).abs() < EPS, "{face:?}");
        b.check(&pin, lift, flipped);
    }
}

#[test]
fn the_frame_is_picked_by_its_joint_origin_and_other_frames_are_refused() {
    let mut b = bench("8");
    let hole = b.frame("pin");
    let mount = json!({"at": {"occurrence": b.clevis["occurrence"], "geometry": hole}});
    let pin = b.place("8x20", mount);
    b.check(&pin, 0.0, false);
    let clevis = b.clevis["occurrence"].clone();
    let base = b.frame("base");
    for (at, expected) in [
        (
            json!({"occurrence": clevis, "geometry": base}),
            "goes into a hole: the mount frame picked is no hole's",
        ),
        (
            json!({"occurrence": clevis, "frame": "eye"}),
            "has no mount frame eye (its frames: pin and base)",
        ),
        (
            json!({"occurrence": clevis}),
            "a mount frame named by `frame`: give one of them",
        ),
        (
            json!({"occurrence": clevis, "geometry": hole, "frame": "pin"}),
            "a mount frame named by `frame`: give one of them",
        ),
    ] {
        let error = refused(
            &mut b.doc,
            json!({"cmd": "insert_component", "library": part("pin", "8x20"), "mount": {"at": at}}),
        );
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn a_click_on_the_rim_finds_the_holes_frame() {
    // A block of the design itself with a rim on its top and its frame there.
    let mut b = bench("8");
    command(
        &mut b.doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(40.0))
        .unwrap()
        .region;
    let block = b
        .doc
        .add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let frame = command(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [20, 20, 10], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "mount": {"name": "bore", "kind": "hole"}}}),
    )["uid"]
        .clone();
    command(
        &mut b.doc,
        json!({"cmd": "activate_component", "component": "Root"}),
    );
    let body = BodyUid::new(block, 0);
    let shape = b.doc.body_shape(body).unwrap().clone();
    let (x, y) = &shape.edges[0];
    let rim = format!("E{{{x}|{y}}}")
        .parse::<EdgeName>()
        .unwrap()
        .to_string();
    b.doc.kernel().edge_curves.borrow_mut().insert(
        rim.clone(),
        CurveGeometry::Circle {
            center: [20.0, 20.0, 10.0],
            normal: [0.0, 0.0, -1.0],
            radius: 4.0,
            start: [24.0, 20.0, 10.0],
            end: [24.0, 20.0, 10.0],
        },
    );
    let edge = json!({"body": body, "edge": rim});
    let preview = |doc: &Document<MockKernel>, toward: Value, size: Value| {
        query(
            doc,
            json!({"query": "mount_preview", "library": part("pin", "6x30"),
                   "mount": {"at": {"occurrence": "Plate:1", "geometry": edge, "toward": toward},
                             "size": size}}),
        )
    };
    // From above: the frame, and the rim's diameter as it gives none.
    let above = preview(&b.doc, json!([0, 0, 1]), Value::Null);
    assert_eq!(above["problems"], json!([]), "{above}");
    assert_eq!(above["target"]["geometry"], frame, "{above}");
    assert_eq!(above["target"]["frame"], "bore", "{above}");
    assert_eq!(above["target"]["diameter"], 8.0, "{above}");
    assert_eq!(above["at"]["origin"], json!([20.0, 20.0, 10.0]));
    assert_eq!(above["at"]["z_axis"], json!([0.0, 0.0, 1.0]));
    assert_eq!(above["size"], Value::Null, "{above}");
    // From below the pin goes in the other way: the rim as before.
    let below = preview(&b.doc, json!([0, 0, -1]), Value::Null);
    assert_eq!(below["target"]["geometry"], edge, "{below}");
    assert_eq!(below["target"]["frame"], Value::Null, "{below}");
    assert_eq!(below["at"]["z_axis"], json!([0.0, 0.0, -1.0]));
    // By Diameter reads the rim's.
    let sized = preview(&b.doc, json!([0, 0, 1]), json!("by_diameter"));
    assert_eq!(sized["size"]["config"], "8x30", "{sized}");
    let pin = command(
        &mut b.doc,
        json!({"cmd": "insert_component", "library": part("pin", "8x20"),
               "mount": {"at": {"occurrence": "Plate:1", "geometry": edge,
                                "toward": [0, 0, 1]}}}),
    );
    let uid: OccurrenceUid = pin["occurrence"].as_str().unwrap().parse().unwrap();
    let tip = b.doc.placement(uid).unwrap().apply_point([0.0, 0.0, 20.0]);
    assert!((0..3).all(|i| (tip[i] - [20.0, 20.0, -10.0][i]).abs() < EPS));
    // The joint is to the frame's joint origin.
    let uid: FeatureUid = pin["joint"].as_str().unwrap().parse().unwrap();
    let mitcad_model::features::FeatureDef::Joint(joint) = &b.doc.feature(uid).unwrap().def else {
        panic!("a joint");
    };
    assert_eq!(json!(joint.b.geometry), frame);
    assert!(matches!(joint.b.geometry, GeomRef::Datum(_)));
}

#[test]
fn by_diameter_takes_the_pins_size_from_the_hole() {
    // The hole of 8 mm: the pin of 8 in the length asked for.
    let mut b = bench("8");
    let by_diameter = b.mount(json!({"size": "by_diameter"}));
    let pin = b.place("6x20", by_diameter.clone());
    let mut size = pin["mount"]["size"].clone();
    // Which hole it was (mitcad#6920): the frame's.
    assert_eq!(size["from"]["name"], "pin", "{pin}");
    size.as_object_mut().unwrap().remove("from");
    assert_eq!(
        size,
        json!({"by": "diameter", "hole": 8.0, "diameter": 8.0, "config": "8x20",
               "options": {"Size": "8"}}),
        "{pin}"
    );
    let row = |doc: &Document<MockKernel>, pin: &Value| {
        let component: mitcad_model::ids::ComponentUid =
            pin["component"].as_str().unwrap().parse().unwrap();
        doc.assembly()
            .component(component)
            .unwrap()
            .library
            .as_ref()
            .unwrap()
            .config
            .clone()
    };
    assert_eq!(row(&b.doc, &pin).as_deref(), Some("8x20"));
    b.check(&pin, 0.0, false);
    // With the options as the card sends them: Size follows, Length stays.
    let options = command(
        &mut b.doc,
        json!({"cmd": "insert_component", "library": part("pin", "6x30"),
               "parameters": {"Size": "'6'", "Length": "30 mm"}, "mount": by_diameter.clone()}),
    );
    assert_eq!(options["mount"]["size"]["config"], "8x30", "{options}");
    assert_eq!(options["frames"][0]["diameter"], 8.0, "{options}");
    // The larger hole: no pin of 10 is 20 long; 30 long there is one.
    let mut b = bench("10");
    let by_diameter = b.mount(json!({"size": "by_diameter"}));
    let steps = b.doc.undo_label().map(str::to_owned);
    let error = refused(
        &mut b.doc,
        json!({"cmd": "insert_component", "library": part("pin", "8x20"),
               "mount": by_diameter.clone()}),
    );
    assert!(
        error.contains("Pin has a size for this hole, but not with the other options chosen"),
        "{error}"
    );
    assert_eq!(b.doc.undo_label().map(str::to_owned), steps);
    let pin = b.place("6x30", by_diameter);
    assert_eq!(pin["mount"]["size"]["config"], "10x30", "{pin}");
}

#[test]
fn a_hole_without_a_matching_size_is_said_in_words() {
    let mut b = bench("8");
    // A frame of 7 mm: 6 is a millimetre too small, 8 too large; and one
    // without a diameter.
    for (name, more) in [("seven", json!({"diameter": 7})), ("bare", json!({}))] {
        let mut mount = json!({"name": name, "kind": "hole"});
        for (key, value) in more.as_object().unwrap() {
            mount[key] = value.clone();
        }
        command(
            &mut b.doc,
            json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": "xy",
                                                 "mount": mount}}),
        );
    }
    for (frame, expected) in [
        (
            "seven",
            "no size of Pin fits the hole, which is 7 mm in diameter",
        ),
        ("bare", "the hole's diameter is not known"),
    ] {
        let mount = json!({"at": {"frame": frame}, "size": "by_diameter"});
        let preview = query(
            &b.doc,
            json!({"query": "mount_preview", "library": part("pin", "6x20"), "mount": mount}),
        );
        let problem = preview["problems"][0].as_str().unwrap_or_default();
        assert!(problem.contains(expected), "{preview}");
        let error = refused(
            &mut b.doc,
            json!({"cmd": "insert_component", "library": part("pin", "6x20"), "mount": mount}),
        );
        assert!(error.contains(expected), "{error}");
    }
}
