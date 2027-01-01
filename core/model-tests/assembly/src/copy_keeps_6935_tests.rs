// SPDX-License-Identifier: MIT
//! What a copied component keeps besides its features (mitcad#6935), with the
//! mock kernel. A Case whose block a cut leaves in three pieces, which an edit
//! brought in another order, one piece painted and filleted, one named by a
//! formula and one with a generated name; and a Lid with a canvas, a decal, an
//! annotation, a measured mass, a construction set, a timeline group, a
//! sketch of nested blocks, a Named Place and a pinned page with links and a
//! to-do (mitcad#8137). Inserted as a copy, pasted new and made unique,
//! saved and opened again, the copy has all of it. Then a copy of chosen
//! parts, a design's one component, datum labels whose letters are in use, and
//! a design saved with an instance of a block it does not have.

use std::path::{Path, PathBuf};

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::sketch::EntityKind;
use mitcad_model::sketch::edit::PointInput;
use mitcad_model::sketch::modify::Item;
use mitcad_model::sketch::tools::SlotMode;
use mitcad_model::test_support::{corner, def, extrude, num};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, MassTarget, TimelineEntryKind};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The three pieces the Case's cut leaves of its block, moved `dx`: the
/// main one and two slivers.
fn pieces(dx: f64) -> [BoundingBox; 3] {
    [
        ([dx, 0.0, 0.0], [50.0 + dx, 40.0, 20.0]),
        ([54.0 + dx, 0.0, 0.0], [55.0 + dx, 1.0, 20.0]),
        ([57.0 + dx, 39.0, 0.0], [58.0 + dx, 40.0, 20.0]),
    ]
    .map(|(min, max)| BoundingBox { min, max })
}

/// A kernel whose cuts leave the pieces as they are after the Case's edit:
/// the second sliver first, then the main piece, then the first sliver.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.measures.set(true);
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_face_outlines.set(true);
    kernel.measures_selections.set(true);
    kernel.lists_geometry.set(true);
    let [main, a, b] = pieces(1.0);
    kernel.piece_boxes.replace(Some(vec![b, main, a]));
    kernel
}

/// Which piece of a cut, in the kernel's order, a body holds.
fn piece_of(doc: &Doc, body: BodyUid) -> Option<usize> {
    let history = &doc.body_shape(body)?.history;
    let digits: String = history[history.find('#')? + 1..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn sketch_def(doc: &Doc, sketch: FeatureUid) -> SketchDef {
    match &doc.feature(sketch).expect("a feature").def {
        FeatureDef::Sketch(def) => def.clone(),
        _ => panic!("not a sketch"),
    }
}

fn everything(doc: &Doc, sketch: FeatureUid) -> Vec<Item> {
    let def = sketch_def(doc, sketch);
    def.entities
        .iter()
        .map(|e| Item::Entity(e.as_ref()))
        .collect()
}

fn add_circle(doc: &mut Doc, sketch: FeatureUid, center: [f64; 2]) {
    doc.edit_sketch(sketch, "Circle", |edit| {
        let center = edit.add_point(center);
        Ok(edit.add_curve(EntityKind::Circle {
            center,
            radius: 4.0,
            start: 0.0,
        }))
    })
    .unwrap();
}

/// A sketch of the block Pair, which holds the block Slot and a circle.
fn sketch_of_blocks(doc: &mut Doc) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.edit_sketch(sketch, "Slot", |edit| {
        edit.slot(
            SlotMode::CenterToCenter {
                a: PointInput::At([0.0, 0.0]),
                b: PointInput::At([20.0, 0.0]),
            },
            6.0,
            false,
        )
    })
    .unwrap();
    let items = everything(doc, sketch);
    doc.add_sketch_block(sketch, &items, Some("Slot"), [10.0, 0.0], 0.0)
        .unwrap();
    add_circle(doc, sketch, [40.0, 0.0]);
    let items = everything(doc, sketch);
    doc.add_sketch_block(sketch, &items, Some("Pair"), [0.0, 0.0], 0.0)
        .unwrap();
    sketch
}

/// A 24-bit BMP file of 4 x 2 grey pixels, base64.
fn bmp_data() -> String {
    let (width, height, pixels) = (4u32, 2u32, 24u32);
    let mut bytes = b"BM".to_vec();
    bytes.extend_from_slice(&(54 + pixels).to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 24, 0]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&pixels.to_le_bytes());
    bytes.extend_from_slice(&4000u32.to_le_bytes());
    bytes.extend_from_slice(&4000u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 8]);
    bytes.resize(bytes.len() + pixels as usize, 0x80);
    mitcad_model::internal::base64::encode(&bytes)
}

fn new_box(size: [f64; 3]) -> Value {
    json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": size[0], "width": size[1],
           "height": size[2], "operation": "new_body"})
}

/// The face `role` of a box seen through the path `at`.
fn face(of: FeatureUid, role: &str, at: &str) -> Value {
    json!({"body": BodyUid::new(of, 0), "face": format!("{of}:{role}"), "occurrence": at})
}

fn path_text(path: &[OccurrenceUid]) -> String {
    let parts: Vec<String> = path.iter().map(ToString::to_string).collect();
    parts.join("/")
}

/// The Case and the Lid in `parent`, which `above` leads to; the Lid's
/// occurrence and its box.
fn build(
    doc: &mut Doc,
    parent: ComponentUid,
    above: &[OccurrenceUid],
) -> (OccurrenceUid, FeatureUid) {
    run(
        doc,
        json!({"cmd": "add_parameter", "name": "Width", "value": "60 mm"}),
    );
    doc.activate_component(parent).unwrap();
    doc.create_component(Some("Case"), Transform::IDENTITY, true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let shell = BodyUid::new(block, 0);
    let round = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let circle = doc
        .add_circle(round, [30.0, 20.0], &num(10.0))
        .unwrap()
        .region;
    doc.kernel().piece_boxes.replace(Some(pieces(0.0).to_vec()));
    let cut = doc
        .add_feature(&extrude(round, &[&circle], 30.0, "cut", &[shell]), None)
        .unwrap()
        .uid;
    let rib = BodyUid::new(cut, 0);
    doc.rename_body(shell, "Shell").unwrap();
    run(
        doc,
        json!({"cmd": "rename_body", "uid": rib, "formula": "'Rib ' & Width"}),
    );
    doc.set_body_appearance(rib, Some("paint_green")).unwrap();
    doc.add_feature(
        &def(
            json!({"type": "fillet", "body": rib, "edges": [corner(block, 1, 0)],
                    "radius": 0.25}),
        ),
        None,
    )
    .unwrap();
    // An edit moves the pieces a little and brings them in another order.
    let [main, a, b] = pieces(1.0);
    doc.kernel().piece_boxes.replace(Some(vec![b, main, a]));
    doc.set_parameter("d3", 25.0).unwrap();
    assert_eq!(
        [shell, rib, BodyUid::new(cut, 1)].map(|body| piece_of(doc, body)),
        [Some(1), Some(2), Some(0)]
    );

    doc.activate_component(parent).unwrap();
    let placed = Transform::translation([0.0, 0.0, 100.0]);
    let (lid, lid_at) = doc.create_component(Some("Lid"), placed, true).unwrap();
    let cover = doc
        .add_feature(&def(new_box([40.0, 40.0, 10.0])), None)
        .unwrap()
        .uid;
    let body = BodyUid::new(cover, 0);
    doc.rename_body(body, "Cover").unwrap();
    run(
        doc,
        json!({"cmd": "add_construction_set", "name": "Guides", "component": lid}),
    );
    let plane = doc
        .add_feature(
            &def(json!({"type": "construction_plane",
                        "definition": {"type": "offset", "plane": "xy", "distance": 5}})),
            None,
        )
        .unwrap()
        .uid;
    run(doc, json!({"cmd": "deactivate_construction_set"}));
    doc.group_features(&[cover, plane], Some("Top")).unwrap();
    sketch_of_blocks(doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();

    let mut path = above.to_vec();
    path.push(lid_at);
    let at = path_text(&path);
    let top = face(cover, "top", &at);
    run(
        doc,
        json!({"cmd": "insert_image_reference", "data": bmp_data(), "file_name": "plan.bmp",
               "plane": {"body": body, "face": top["face"]}, "occurrence": at,
               "center": [5, 5], "width": 4}),
    );
    run(
        doc,
        json!({"cmd": "insert_decal", "data": bmp_data(),
               "face": {"body": body, "face": top["face"]}, "occurrence": at,
               "center": [5, 5], "width": 4}),
    );
    run(
        doc,
        json!({"cmd": "add_annotation", "kind": "distance", "a": face(cover, "bottom", &at),
               "b": top}),
    );
    run(
        doc,
        json!({"cmd": "override_mass_properties", "body": body, "mass": 2}),
    );
    let seat = json!({"body": body, "face": top["face"]});
    run(
        doc,
        json!({"cmd": "add_named_place", "name": "Seat", "target": seat}),
    );
    let page = run(
        doc,
        json!({"cmd": "add_page", "component": lid, "name": "Assembly notes", "folder": "Notes",
               "text": "Keep [[Cover]] flat.\n\n- [ ] Grind [[Seat]]"}),
    );
    run(
        doc,
        json!({"cmd": "pin_page", "id": page["id"], "target": {"item": seat}, "shows": "title"}),
    );
    run(
        doc,
        json!({"cmd": "set_notebook_pins_visible", "component": lid, "visible": false}),
    );
    (lid_at, cover)
}

/// The occurrence of `parent` whose component is `name` or a numbered
/// name of it.
fn child(doc: &Doc, parent: ComponentUid, name: &str) -> (OccurrenceUid, ComponentUid) {
    let a = doc.assembly();
    let found: Vec<_> = a
        .children(parent)
        .filter(|o| a.name(o.component).starts_with(name))
        .map(|o| (o.uid, o.component))
        .collect();
    assert_eq!(found.len(), 1, "{name}: {found:?}");
    found[0]
}

/// What the Case and the Lid placed in `parent`, which `above` leads to,
/// have, in terms that are the same for the source and a copy of it.
/// `drawn`: with the items drawn on the Lid there.
fn has(doc: &Doc, parent: ComponentUid, above: &[OccurrenceUid], drawn: bool) -> Value {
    let (_, case) = child(doc, parent, "Case");
    let (lid_at, lid) = child(doc, parent, "Lid");
    for f in doc.features() {
        if f.component == case || f.component == lid {
            assert_eq!(doc.status(f.uid), Some(&FeatureStatus::Ok), "{}", f.name);
        }
    }
    let bodies = |component| -> Vec<Value> {
        doc.component_bodies(component)
            .into_iter()
            .map(|body| {
                let name = doc.body_name(body);
                let generated = name
                    .strip_prefix("Body")
                    .is_some_and(|n| n.parse::<u32>().is_ok());
                let name = if generated {
                    "generated"
                } else {
                    name.as_str()
                };
                let filleted = doc.body_shape(body).unwrap().history.starts_with("fillet");
                json!([
                    name,
                    piece_of(doc, body),
                    doc.body_appearance(body),
                    filleted
                ])
            })
            .collect()
    };
    let inside = |feature: &FeatureUid| doc.feature(*feature).unwrap().component == lid;
    let feature_name = |feature: &FeatureUid| doc.feature(*feature).unwrap().name.clone();
    let groups: Vec<Vec<String>> = doc
        .timeline_groups()
        .iter()
        .filter(|g| g.features.iter().all(inside))
        .map(|g| g.features.iter().map(feature_name).collect())
        .collect();
    let sets: Vec<usize> = doc
        .construction_sets()
        .iter()
        .filter(|s| s.component == lid)
        .map(|s| {
            assert!(!s.active, "{s:?}");
            s.members.len()
        })
        .collect();
    // The blocks its sketch holds, the nested one in brackets, by the names
    // they had.
    let base = |name: &str| name.split(" (").next().unwrap_or_default().to_owned();
    let block = |number: u32| {
        let block = doc.sketch_blocks().iter().find(|b| b.id == number);
        block.unwrap_or_else(|| panic!("no block {number}")).clone()
    };
    let blocks: Vec<Value> = doc
        .features()
        .filter(|f| f.component == lid)
        .filter_map(|f| match &f.def {
            FeatureDef::Sketch(def) => Some(def.blocks.clone()),
            _ => None,
        })
        .flatten()
        .map(|instance| {
            let outer = block(instance.block);
            let inner: Vec<String> = outer
                .instances
                .iter()
                .map(|nested| base(&block(nested.block).name))
                .collect();
            json!([base(&outer.name), inner])
        })
        .collect();
    let cover = doc.component_bodies(lid)[0];
    let mass = doc.mass_override(&MassTarget::Body(cover)).map(|m| m.mass);
    let mut path = above.to_vec();
    path.push(lid_at);
    let at = json!(path_text(&path));
    let there = |store: &str, fields: &[&str]| -> Vec<Value> {
        // A list names an annotation's occurrence at its picks.
        query(doc, json!({"query": store}))
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["occurrence"] == at || item["a"]["occurrence"] == at)
            .map(|item| {
                assert_eq!(item["error"], Value::Null, "{item}");
                fields.iter().map(|field| item[*field].clone()).collect()
            })
            .collect()
    };
    // Its Notebook: each link, pin and Named Place on its own body.
    let own = |target: &Value| target["item"]["body"] == json!(cover);
    let notebook = query(doc, json!({"query": "notebook", "component": lid}));
    let mut pages = Vec::new();
    for listed in notebook["pages"].as_array().unwrap() {
        let page = query(doc, json!({"query": "notebook_page", "id": listed["id"]}));
        let links = page["links"].as_array().unwrap().iter();
        let links: Vec<Value> = links
            .map(|l| json!([l["name"], l["state"], l["kind"]]))
            .collect();
        let todos = page["todos"].as_array().unwrap().iter();
        let todos: Vec<Value> = todos
            .map(|t| {
                let record = doc.comment(t["id"].as_str().unwrap()).unwrap();
                assert_eq!(json!(record.text), t["text"]);
                json!([t["status"], t["text"]])
            })
            .collect();
        assert!(own(&page["links"][0]["target"]), "{page}");
        assert!(own(&page["pin"]["target"]), "{page}");
        pages.push(json!([
            page["name"],
            page["folder"],
            page["pin"]["shows"],
            page["pin"]["lost"],
            links,
            todos
        ]));
    }
    let places: Vec<Value> = notebook["places"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            assert_eq!(p["target"]["body"], json!(cover), "{p}");
            json!([p["name"], p["lost"]])
        })
        .collect();
    let pins_hidden = doc.notebook().hidden_pins.contains(&lid);
    let mut found = json!({
        "case": bodies(case), "lid": bodies(lid), "groups": groups, "sets": sets,
        "blocks": blocks, "mass": mass, "pages": pages, "places": places,
        "pins_hidden": pins_hidden,
    });
    if drawn {
        found["images"] = json!(there("image_references", &["corners"]));
        found["decals"] = json!(there("decals", &["corners"]));
        found["annotations"] = json!(there("annotations", &["kind", "value"]));
        for store in ["images", "decals", "annotations"] {
            assert_eq!(found[store].as_array().map(Vec::len), Some(1), "{found}");
        }
    }
    found
}

/// The document saved and opened again.
fn reopened(doc: &Doc) -> Doc {
    let json = doc.to_json();
    let mut opened = Document::from_json(&json, kernel()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), json);
    opened
}

/// The Case and the Lid in the root of a design of their own, in a file.
struct Source {
    doc: Doc,
    folder: PathBuf,
    lid: (OccurrenceUid, FeatureUid),
}

const FILE: &str = "box.mitcad";

impl Source {
    fn new() -> Self {
        let mut doc = Document::new(kernel());
        let lid = build(&mut doc, ComponentUid::ROOT, &[]);
        Self {
            doc,
            folder: unique_temp_dir("6935-copy"),
            lid,
        }
    }

    fn write(&self) {
        std::fs::write(self.folder.join(FILE), self.doc.to_json()).unwrap();
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The file of `folder` inserted as a copy, `parts` of it unless null: the
/// new component and its occurrence, and what the insert says.
fn insert(doc: &mut Doc, folder: &Path, parts: Value) -> (ComponentUid, OccurrenceUid, Value) {
    let mut command = json!({"cmd": "insert_component", "path": FILE, "link": false,
                             "base": folder.to_string_lossy()});
    if !parts.is_null() {
        command["parts"] = parts;
    }
    let steps = doc.undo_depth();
    let answer = run(doc, command);
    assert_eq!(doc.undo_depth(), steps + 1, "one step");
    let uid = |field: &str| answer[field].as_str().unwrap().to_owned();
    (
        uid("component").parse().unwrap(),
        uid("occurrence").parse().unwrap(),
        answer["link_messages"].clone(),
    )
}

fn block_names(doc: &Doc) -> Vec<(u32, &str)> {
    doc.sketch_blocks()
        .iter()
        .map(|b| (b.id, b.name.as_str()))
        .collect()
}

#[test]
fn a_design_inserted_as_a_copy_keeps_what_its_components_have() {
    let source = Source::new();
    source.write();
    let was = has(&source.doc, ComponentUid::ROOT, &[], true);
    assert_eq!(
        was["case"],
        json!([
            ["Shell", 1, null, false],
            ["Rib 60 mm", 2, "paint_green", true],
            ["generated", 0, null, false]
        ]),
        "{was}"
    );
    assert_eq!(was["lid"][0][0], "Cover", "{was}");
    assert_eq!(was["blocks"], json!([["Pair", ["Slot"]]]), "{was}");
    assert_eq!(was["mass"], 2.0, "{was}");
    assert_eq!(
        was["pages"],
        json!([[
            "Assembly notes",
            "Notes",
            "title",
            false,
            [["Cover", "found", "body"], ["Seat", "found", "place"]],
            [["open", "Grind [[Seat]]"]]
        ]]),
        "{was}"
    );
    assert_eq!(was["places"], json!([["Seat", false]]), "{was}");
    assert_eq!(was["pins_hidden"], true, "{was}");

    // The design has a parameter and a block of the same names, the block of
    // the same number too, that are not the file's.
    let mut doc = Document::new(kernel());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "value": "5 mm"}),
    );
    let own = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    add_circle(&mut doc, own, [0.0, 0.0]);
    let items = everything(&doc, own);
    doc.add_sketch_block(own, &items, Some("Slot"), [0.0, 0.0], 0.0)
        .unwrap();
    let before = doc.to_json();

    let (first, first_at, said) = insert(&mut doc, &source.folder, Value::Null);
    assert_eq!(said, Value::Null, "nothing is left out");
    assert_eq!(has(&doc, first, &[first_at], true), was);
    // The entries of the Case and the Lid stay with the design they were
    // made in: the insert has its own (mitcad#6671).
    let entries = |doc: &Doc| -> Vec<_> {
        let entries = doc.timeline_entries();
        entries.iter().map(|e| (e.kind, e.occurrence)).collect()
    };
    assert_eq!(entries(&source.doc).len(), 2);
    let inserted = [(TimelineEntryKind::InsertComponent, first_at)];
    assert_eq!(entries(&doc), inserted);
    let blocks = [(1, "Slot"), (2, "Slot (2)"), (3, "Pair")];
    assert_eq!(block_names(&doc), blocks);
    // Saved and opened again it is the same.
    assert_eq!(has(&reopened(&doc), first, &[first_at], true), was);
    // One Undo takes everything back, Redo brings it.
    doc.undo().unwrap();
    assert_eq!(doc.to_json(), before);
    doc.redo().unwrap();
    assert_eq!(has(&doc, first, &[first_at], true), was);

    // Again: the blocks are the design's now, the names free in the new
    // component.
    let (second, second_at, _) = insert(&mut doc, &source.folder, Value::Null);
    assert_eq!(has(&doc, second, &[second_at], true), was);
    assert_eq!(block_names(&doc), blocks);

    // The formula reads the copy's own parameter.
    let case = child(&doc, first, "Case").1;
    let rib = doc.component_bodies(case)[1];
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "value": "6 mm"}),
    );
    assert_eq!(doc.body_name(rib), "Rib 60 mm");
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width_1", "value": "70 mm"}),
    );
    assert_eq!(doc.body_name(rib), "Rib 70 mm");
}

#[test]
fn paste_new_and_make_unique_keep_what_the_components_have() {
    let mut doc = Document::new(kernel());
    let (kit, kit_at) = doc
        .create_component(Some("Kit"), Transform::IDENTITY, true)
        .unwrap();
    build(&mut doc, kit, &[kit_at]);
    let was = has(&doc, kit, &[kit_at], true);
    assert_eq!(was["case"][1][0], "Rib 60 mm", "{was}");
    let without = has(&doc, kit, &[kit_at], false);

    let (pasted, pasted_at) = doc.paste_new(kit_at, Some(Transform::IDENTITY)).unwrap();
    assert_eq!(has(&doc, pasted, &[pasted_at], true), was);
    assert_eq!(has(&doc, kit, &[kit_at], true), was);
    assert_eq!(has(&reopened(&doc), pasted, &[pasted_at], true), was);
    // The design's blocks and parameters are the copy's too.
    assert_eq!(block_names(&doc), [(1, "Slot"), (2, "Pair")]);
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "value": "70 mm"}),
    );
    for component in [kit, pasted] {
        let now = has(&doc, component, &[], false);
        assert_eq!(now["case"][1][0], "Rib 70 mm", "{now}");
    }
    doc.undo().unwrap();
    doc.undo().unwrap();

    // Made unique, the first placement keeps the items drawn on it: they
    // are not copied. The other placement has the names, the pieces and
    // the rest as well.
    let other_at = doc
        .copy_occurrence(kit_at, Some(Transform::IDENTITY))
        .unwrap();
    let (unique, _) = doc.make_unique(kit_at).unwrap();
    assert_eq!(has(&doc, unique, &[kit_at], true), was);
    assert_eq!(has(&doc, kit, &[other_at], false), without);
    assert_eq!(doc.image_references().len(), 1);
    assert_eq!(doc.decals().len(), 1);
    assert_eq!(doc.annotations().len(), 1);
    assert_eq!(has(&reopened(&doc), unique, &[kit_at], true), was);
}

#[test]
fn a_copy_of_chosen_parts_keeps_theirs_and_says_what_is_left_out() {
    let mut source = Source::new();
    let (lid_at, cover) = source.lid;
    let at = lid_at.to_string();
    // Between the two components: neither has it alone.
    let (_, post_at) = source
        .doc
        .create_component(Some("Post"), Transform::IDENTITY, true)
        .unwrap();
    let made = source
        .doc
        .add_feature(&def(new_box([10.0, 10.0, 200.0])), None)
        .unwrap()
        .uid;
    source.doc.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut source.doc,
        json!({"cmd": "add_annotation", "kind": "distance", "a": face(cover, "top", &at),
               "b": face(made, "top", &post_at.to_string())}),
    );
    source.write();

    // The Lid alone keeps all that is its own.
    let mut doc = Document::new(kernel());
    let parts = json!({"occurrences": [at]});
    let (lid_only, _, said) = insert(&mut doc, &source.folder, parts);
    assert_eq!(
        said,
        json!([
            "an annotation of the inserted design is left out: it refers to geometry that is not \
             in the copy"
        ])
    );
    let (_, lid) = child(&doc, lid_only, "Lid");
    let body = doc.component_bodies(lid)[0];
    assert_eq!(doc.body_name(body), "Cover");
    assert_eq!(doc.annotations().len(), 1);
    assert_eq!(doc.image_references().len(), 1);
    assert_eq!(doc.decals().len(), 1);
    assert_eq!(doc.mass_overrides().len(), 1);
    assert_eq!(doc.notebook().places.len(), 1);
    assert_eq!(doc.construction_sets().len(), 1);
    assert_eq!(doc.timeline_groups().len(), 1);
    assert_eq!(doc.sketch_blocks().len(), 2);

    // The Case alone brings nothing of the Lid's.
    let mut doc = Document::new(kernel());
    let case_at = child(&source.doc, ComponentUid::ROOT, "Case").0;
    let parts = json!({"occurrences": [case_at]});
    let (case_only, _, said) = insert(&mut doc, &source.folder, parts);
    assert_eq!(said, Value::Null, "the items of the Lid go with it");
    let (_, case) = child(&doc, case_only, "Case");
    let names: Vec<String> = doc
        .component_bodies(case)
        .into_iter()
        .map(|b| doc.body_name(b))
        .collect();
    assert_eq!(names[..2], ["Shell", "Rib 60 mm"]);
    assert_eq!(doc.annotations().len(), 0);
    assert_eq!(doc.image_references().len(), 0);
    assert_eq!(doc.decals().len(), 0);
    assert_eq!(doc.mass_overrides().len(), 0);
    assert!(doc.notebook().pages.is_empty() && doc.notebook().places.is_empty());
    assert_eq!(doc.construction_sets().len(), 0);
    assert_eq!(doc.timeline_groups().len(), 0);
    assert_eq!(doc.sketch_blocks().len(), 0);
    let notebook = doc.notebook();
    assert!(notebook.folders.is_empty() && notebook.hidden_pins.is_empty());
    assert_eq!(doc.comments().len(), 0, "the to-do of the Lid's page");

    // A page of the Case that is pinned to the Lid comes without the pin.
    let (case_at, case) = child(&source.doc, ComponentUid::ROOT, "Case");
    let lid = child(&source.doc, ComponentUid::ROOT, "Lid").1;
    let page = run(
        &mut source.doc,
        json!({"cmd": "add_page", "component": case, "name": "Fit", "text": "- [ ] Try the lid"}),
    );
    run(
        &mut source.doc,
        json!({"cmd": "pin_page", "id": page["id"], "target": {"component": lid}}),
    );
    source.write();
    let mut doc = Document::new(kernel());
    let parts = json!({"occurrences": [case_at]});
    insert(&mut doc, &source.folder, parts);
    let pages = &doc.notebook().pages;
    assert_eq!(pages.len(), 1);
    assert_eq!((pages[0].name.as_str(), &pages[0].pin), ("Fit", &None));
    assert_eq!(doc.comments().len(), 1);
}

#[test]
fn an_image_on_the_origin_of_a_design_of_one_component_stays_in_place() {
    // The root holds the image and the one component, placed 30 up: the
    // copy is the component, and the image lies where the root's plane is.
    let folder = unique_temp_dir("6935-single");
    let mut source = Document::new(kernel());
    let placed = Transform::translation([0.0, 0.0, 30.0]);
    source.create_component(Some("Part"), placed, true).unwrap();
    source
        .add_feature(&def(new_box([40.0, 40.0, 10.0])), None)
        .unwrap();
    source.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut source,
        json!({"cmd": "insert_image_reference", "data": bmp_data(), "plane": "xy",
               "center": [5, 5], "width": 4}),
    );
    std::fs::write(folder.join(FILE), source.to_json()).unwrap();
    let corners =
        |doc: &Doc| query(doc, json!({"query": "image_references"}))[0]["corners"].clone();

    let mut doc = Document::new(kernel());
    let (_, _, said) = insert(&mut doc, &folder, Value::Null);
    assert_eq!(said, Value::Null);
    let near = |a: &Value, b: &Value| (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-9;
    let (now, was) = (corners(&doc), corners(&source));
    for i in 0..4 {
        for k in 0..3 {
            assert!(near(&now[i][k], &was[i][k]), "{now} is not {was}");
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn datum_labels_whose_letters_are_in_use_get_free_ones() {
    let mut doc = Document::new(kernel());
    let (_, plate_at) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate = doc
        .add_feature(&def(new_box([40.0, 40.0, 10.0])), None)
        .unwrap()
        .uid;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let at = plate_at.to_string();
    run(
        &mut doc,
        json!({"cmd": "add_annotation", "kind": "datum", "a": face(plate, "bottom", &at),
               "letter": "A"}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_annotation", "kind": "frame", "a": face(plate, "top", &at),
               "frame": {"characteristic": "parallelism", "value": 0.1, "datums": ["A"]}}),
    );
    doc.paste_new(plate_at, Some(Transform::translation([100.0, 0.0, 0.0])))
        .unwrap();
    let kept: Vec<(Option<&str>, Vec<String>)> = doc
        .annotations()
        .iter()
        .map(|a| {
            let datums = a.frame.as_ref().map(|f| f.datums.clone());
            (a.letter.as_deref(), datums.unwrap_or_default())
        })
        .collect();
    let datum = |letter: &str| vec![letter.to_owned()];
    assert_eq!(
        kept,
        [
            (Some("A"), vec![]),
            (None, datum("A")),
            (Some("B"), vec![]),
            (None, datum("B")),
        ]
    );
    reopened(&doc);
}

#[test]
fn a_design_with_an_instance_of_a_missing_block_opens_and_a_new_block_leaves_it() {
    // As a copy inserted before left it: the sketch's instance names a
    // block the design does not have.
    let mut doc = Document::new(kernel());
    let sketch = sketch_of_blocks(&mut doc);
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file.as_object_mut().unwrap().remove("sketch_blocks");
    let mut opened = Document::from_json(&file.to_string(), kernel()).unwrap();
    opened.recompute();
    assert_eq!(opened.status(sketch), Some(&FeatureStatus::Ok));
    assert!(opened.sketch_blocks().is_empty());
    let drawn = sketch_def(&opened, sketch);
    assert_eq!(drawn.entities, sketch_def(&doc, sketch).entities);
    let missing = drawn.blocks[0].block;

    // A block made now gets a number no sketch names.
    let other = opened.add_sketch(SketchPlane::Xy).unwrap().uid;
    add_circle(&mut opened, other, [0.0, 0.0]);
    let items = everything(&opened, other);
    let made = opened
        .add_sketch_block(other, &items, Some("Peg"), [0.0, 0.0], 0.0)
        .unwrap();
    assert!(made.block > missing, "{} and {missing}", made.block);
    assert_eq!(sketch_def(&opened, sketch), drawn);
}
