// SPDX-License-Identifier: MIT
//! What a component shows while it is placed and once it is placed
//! (mitcad#6717), with the mock kernel and two libraries in memory. The
//! first library's block is of two materials, Steel and Brass, each with an
//! appearance of the library's own, the appearance following the option
//! Finish; one of its faces is painted. The second library's block has an
//! appearance of the same id as the first one's steel, in another colour.
//!
//! - `insert_component`, one after another: each component's body names an
//!   appearance whose colour is its library's, also after the next
//!   components came and after a save and an open.
//! - `mount_preview` with `looks`: before each insert, the same colours; an
//!   appearance of the library's own with its image; none without `looks`;
//!   nothing in the design changes.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::BodyUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const REV: &str = "1111111111111111111111111111111111111111";

const STEEL: [f64; 3] = [0.1, 0.2, 0.8];
const BRASS: [f64; 3] = [0.8, 0.7, 0.1];
const PAINT: [f64; 3] = [0.9, 0.1, 0.1];
/// The second library's appearance of the first one's id.
const OTHER_STEEL: [f64; 3] = [0.1, 0.7, 0.2];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap_or(Value::Null)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = query.to_string();
    let reply = doc.query(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

/// A block with the option Finish, its looks `steel` and brass by it, and
/// with `painted` a red face and a second body in the default look.
fn block(steel: [f64; 3], painted: bool) -> String {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Finish", "unit": "Text",
               "expression": "'Steel'", "values": ["'Steel'", "'Brass'"]}),
    );
    for (id, color) in [
        ("finish_steel", steel),
        ("finish_brass", BRASS),
        ("mark_red", PAINT),
    ] {
        command(
            &mut doc,
            json!({"cmd": "create_appearance", "id": id, "name": id, "base_color": color}),
        );
    }
    let bodies = if painted { 2 } else { 1 };
    for i in 0..bodies {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 50.0 * f64::from(i)], &num(20.0), &num(20.0))
            .unwrap()
            .region;
        let feature = doc
            .add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
            .unwrap()
            .uid;
        if i > 0 {
            continue;
        }
        let body = BodyUid::new(feature, 0);
        command(
            &mut doc,
            json!({"cmd": "set_body_appearance", "uid": body,
                   "expression": "switch(Finish; 'Steel'; 'finish_steel'; 'finish_brass')"}),
        );
        if painted {
            let face = doc.body_shape(body).unwrap().faces[2].to_string();
            doc.set_face_appearance(body, &[face], Some("mark_red"))
                .unwrap();
        }
    }
    doc.to_json()
}

/// The two libraries, `test-first` and `test-second`, a block each.
struct Libraries;

impl LinkResolver for Libraries {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let text = match request.library.as_str() {
            "test-first" => block(STEEL, true),
            "test-second" => block(OTHER_STEEL, false),
            other => return Err(format!("no library {other} here")),
        };
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: REV.to_owned(),
            label: "v1.0.0".to_owned(),
            library: request.library.clone(),
            url: format!("https://example.org/{}.git", request.library),
            library_name: request.library.clone(),
            component: request.component.clone(),
            authors: vec!["Test makers".to_owned()],
            path: "blocks/block.mitcad".to_owned(),
            name: "Block".to_owned(),
            standard: String::new(),
            license: "MIT".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: std::collections::BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Libraries)));
    doc
}

/// `insert_component`'s fields of a library's block in a finish.
fn fields(library: &str, finish: &str) -> Value {
    json!({"library": {"id": library, "url": format!("https://example.org/{library}.git"),
                       "rev": REV, "component": "block"},
           "link": true, "parameters": {"Finish": format!("'{finish}'")}})
}

fn insert(doc: &mut Document<MockKernel>, library: &str, finish: &str) -> String {
    let mut asked = fields(library, finish);
    asked["cmd"] = json!("insert_component");
    command(doc, asked)["component"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn preview(doc: &Document<MockKernel>, library: &str, finish: &str, looks: bool) -> Value {
    let mut asked = fields(library, finish);
    asked["query"] = json!("mount_preview");
    if looks {
        asked["looks"] = json!(true);
    }
    query(doc, asked)
}

/// A colour as the tests compare it, in thousandths.
fn rounded(color: &Value) -> [i64; 3] {
    let color = color.as_array().unwrap();
    std::array::from_fn(|i| (color[i].as_f64().unwrap() * 1000.0).round() as i64)
}

fn thousandths(color: [f64; 3]) -> [i64; 3] {
    color.map(|c| (c * 1000.0).round() as i64)
}

/// What a body shows: its colour, and its painted faces' with how many
/// faces there are; None for the default look.
type Shown = (Option<[i64; 3]>, Vec<([i64; 3], usize)>);

/// What the component's bodies show, as the application reads it: the
/// `bodies` query's appearance ids, their colours from the `appearances`
/// query asked for those ids.
fn shown(doc: &Document<MockKernel>, component: &str) -> Vec<Shown> {
    let bodies = query(doc, json!({"query": "bodies"}));
    let color = |id: &Value| {
        let listed = query(doc, json!({"query": "appearances", "ids": [id]}));
        assert_eq!(listed.as_array().unwrap().len(), 1, "{id}: {listed}");
        rounded(&listed[0]["display_color"])
    };
    let own = doc.component_bodies(component.parse().unwrap());
    bodies
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| own.iter().any(|uid| json!(uid) == b["uid"]))
        .map(|b| {
            let faces = b["face_appearances"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| {
                    (
                        color(&f["appearance"]),
                        f["faces"].as_array().unwrap().len(),
                    )
                })
                .collect();
            (b["appearance"].as_str().map(|id| color(&json!(id))), faces)
        })
        .collect()
}

/// The same of a preview's `looks`.
fn previewed(answer: &Value) -> Vec<Shown> {
    answer["looks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|look| {
            let faces = look["faces"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| {
                    (
                        rounded(&f["appearance"]["display_color"]),
                        f["faces"].as_array().unwrap().len(),
                    )
                })
                .collect();
            let own = &look["appearance"];
            (
                (!own.is_null()).then(|| rounded(&own["display_color"])),
                faces,
            )
        })
        .collect()
}

/// The first library's block in `color`: its red face, its second body in
/// the default look.
fn first(color: [f64; 3]) -> Vec<Shown> {
    vec![
        (Some(thousandths(color)), vec![(thousandths(PAINT), 1)]),
        (None, Vec::new()),
    ]
}

fn second(color: [f64; 3]) -> Vec<Shown> {
    vec![(Some(thousandths(color)), Vec::new())]
}

#[test]
fn each_component_shows_its_own_librarys_colours_before_and_after_it_is_placed() {
    let mut doc = design();
    let steps = [
        ("test-first", "Steel", first(STEEL)),
        ("test-second", "Steel", second(OTHER_STEEL)),
        ("test-first", "Brass", first(BRASS)),
        ("test-second", "Brass", second(BRASS)),
    ];
    let mut placed: Vec<(String, Vec<Shown>)> = Vec::new();
    for (library, finish, looks) in steps {
        let before = doc.to_json();
        let answer = preview(&doc, library, finish, true);
        assert_eq!(previewed(&answer), looks, "{library} {finish} previewed");
        assert_eq!(doc.to_json(), before, "a preview changes nothing");
        let component = insert(&mut doc, library, finish);
        placed.push((component, looks));
        // Those placed before keep theirs.
        for (component, looks) in &placed {
            assert_eq!(
                shown(&doc, component),
                *looks,
                "{component} after {library}"
            );
        }
        // Previewed again with the appearance in the design now.
        let answer = preview(&doc, library, finish, true);
        assert_eq!(previewed(&answer), placed.last().unwrap().1);
    }

    // The two libraries' appearances of one id are two in the design, and
    // the equal brasses one.
    let ids: Vec<Value> = placed
        .iter()
        .map(|(component, _)| {
            let own = doc.component_bodies(component.parse().unwrap());
            json!(doc.body_attributes(own[0]).appearance)
        })
        .collect();
    assert_eq!(ids[0], "finish_steel");
    assert_ne!(ids[1], ids[0]);
    assert_eq!(ids[2], ids[3]);

    // Saved and opened again.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.set_link_resolver(Some(Arc::new(Libraries)));
    // Reading a file builds nothing yet.
    let stats = opened.recompute();
    assert!(stats.error.is_none(), "{:?}", stats.error);
    for (component, looks) in &placed {
        assert_eq!(shown(&opened, component), *looks, "{component} opened");
    }
}

#[test]
fn another_material_of_a_placed_component_changes_its_own_look_alone() {
    let mut doc = design();
    let changed = insert(&mut doc, "test-first", "Steel");
    let kept = insert(&mut doc, "test-second", "Steel");
    let answer = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": changed,
               "parameters": {"Finish": "'Brass'"}}),
    );
    let changed = answer["component"].as_str().map_or(changed, str::to_owned);
    assert_eq!(shown(&doc, &changed), first(BRASS));
    assert_eq!(shown(&doc, &kept), second(OTHER_STEEL));
}

#[test]
fn a_preview_gives_the_looks_only_when_asked() {
    let doc = design();
    let answer = preview(&doc, "test-first", "Steel", false);
    assert!(answer.get("looks").is_none(), "{answer}");
    // The rest of the answer is the same with them.
    let mut with = preview(&doc, "test-first", "Steel", true);
    let looks = with.as_object_mut().unwrap().remove("looks").unwrap();
    assert_eq!(with, answer);
    // The painted face by its place among the body's faces.
    assert_eq!(looks[0]["faces"][0]["faces"], json!([2]));
}

#[test]
fn a_look_not_in_the_design_brings_its_embedded_image() {
    // The smallest PNG header the model takes as an image.
    let png = mitcad_model::internal::base64::encode(b"\x89PNG\r\n\x1a\n");
    let dir = mitcad_model::testing::unique_temp_dir("placed_looks_6717");
    let mut source = Document::new(MockKernel::default());
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = source
        .add_rectangle(sketch, [0.0, 0.0], &num(20.0), &num(20.0))
        .unwrap()
        .region;
    let feature = source
        .add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    command(
        &mut source,
        json!({"cmd": "create_appearance", "id": "grain", "name": "Grain",
               "base_color": [0.5, 0.4, 0.3], "texture": {"path": "grain.png", "data": png, "size": [50, 50]}}),
    );
    source
        .set_body_appearance(BodyUid::new(feature, 0), Some("grain"))
        .unwrap();
    std::fs::write(dir.join("board.mitcad"), source.to_json()).unwrap();
    let doc = Document::new(MockKernel::default());
    let answer = query(
        &doc,
        json!({"query": "mount_preview", "path": "board.mitcad",
               "base": dir.to_string_lossy(), "looks": true}),
    );
    let look = &answer["looks"][0]["appearance"];
    assert_eq!(look["images"]["base_color"], png, "{look}");
    assert_eq!(look["texture"]["embedded"], true);
    assert!(look["texture"].get("data").is_none(), "{look}");
    std::fs::remove_dir_all(dir).unwrap();
}
