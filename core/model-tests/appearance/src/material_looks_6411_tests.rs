// SPDX-License-Identifier: MIT
//! A material's look is used while a body shows it (mitcad#6411, GitHub
//! mitcad/Mitcad#1906): a body made of Steel or Brass with another
//! appearance saves without the fetched set of the material's own look,
//! whatever names the material, and Optimize Design agrees. A body that
//! shows the look on at least one face keeps the set, also through its
//! component, a linked design, a machined occurrence or a face that keeps
//! the look of the body it came from. A material's other offered looks are
//! used only where something names them. Not known, or while a body's
//! material follows an expression, the materials' names count.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat, InsertOptions, Transform};
use mitcad_model_api::DocumentApi;

const PURPLE: &str = "filament_purple";
const RED: &str = "paint_red";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A small PNG file's first bytes, told apart by `tag`.
fn png(tag: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', tag, 2, 3]);
    bytes
}

/// Embeds a fetched set for a library look, its images told apart by
/// `first`.
fn embed(doc: &mut Document<MockKernel>, look: &str, first: u8) {
    let data = |tag: u8| mitcad_model::internal::base64::encode(&png(tag));
    let answer = command(
        doc,
        json!({"cmd": "embed_library_texture", "appearance": look, "texture": {
            "path": format!("{look}_diff_2k.jpg"), "size": [500, 500], "projection": "box",
            "data": data(first),
            "normal": {"path": format!("{look}_nor_gl_2k.jpg"), "data": data(first + 1)},
            "source": {"id": "ambientcg", "asset": "Metal009", "resolution": "2k",
                       "license": "CC0-1.0"}}}),
    );
    assert_eq!(answer["changed"], true, "{answer}");
}

/// A cube of `size` at `corner` in the active component: its body.
fn cube(doc: &mut Document<MockKernel>, corner: [f64; 2], size: f64) -> String {
    let feature = doc
        .add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": corner, "length": size,
                        "width": size, "height": size, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    BodyUid::new(feature, 0).to_string()
}

/// A new design of one cube.
fn one_cube() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    let body = cube(&mut doc, [0.0, 0.0], 10.0);
    (doc, body)
}

fn set_material(doc: &mut Document<MockKernel>, body: &str, material: &str) {
    command(
        doc,
        json!({"cmd": "set_body_material", "uid": body, "material": material}),
    );
}

/// Sets a body's appearance (None: its material's).
fn paint(doc: &mut Document<MockKernel>, body: &str, look: Option<&str>) {
    command(
        doc,
        json!({"cmd": "set_body_appearance", "uid": body, "appearance": look}),
    );
}

fn paint_faces(doc: &mut Document<MockKernel>, body: &str, faces: &[String]) {
    command(
        doc,
        json!({"cmd": "set_face_appearance", "uid": body, "faces": faces, "appearance": RED}),
    );
}

/// The first name of each face of a body.
fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let uid: BodyUid = body.parse().unwrap();
    let shape = doc.body_shape(uid).expect("the body");
    doc.kernel()
        .faces(shape)
        .unwrap()
        .into_iter()
        .map(|face| face.names[0].clone())
        .collect()
}

/// The looks whose sets a saved design file keeps, sorted.
fn kept_sets(doc: &Document<MockKernel>) -> Vec<String> {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mut looks: Vec<String> = file
        .get("library_textures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|set| set["appearance"].as_str().unwrap().to_owned())
        .collect();
    looks.sort();
    looks
}

fn unused(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "unused_resources"}))
}

/// The save leaves the set of `look` out and Optimize Design agrees: it
/// lists nothing (the file does not hold the set) and does not find the
/// set in use.
fn left_out(doc: &mut Document<MockKernel>, look: &str) {
    assert!(!kept_sets(doc).iter().any(|kept| kept == look), "{look}");
    assert_eq!(unused(doc), json!({"kinds": [], "bytes": 0}), "{look}");
    command(
        doc,
        json!({"cmd": "remove_unused_resources",
               "items": [{"kind": "library_texture", "id": look}]}),
    );
    command(doc, json!({"cmd": "undo"}));
}

/// The save keeps the set of `look` and Optimize Design finds it in use.
fn in_use(doc: &mut Document<MockKernel>, look: &str) {
    assert!(kept_sets(doc).iter().any(|kept| kept == look), "{look}");
    let remove = json!({"cmd": "remove_unused_resources",
                        "items": [{"kind": "library_texture", "id": look}]});
    match doc.command(&remove.to_string()) {
        Ok(result) => panic!("{look} was removed: {result}"),
        Err(e) => assert!(
            e.to_string().contains("is in use: nothing was removed."),
            "{e}"
        ),
    }
}

/// The reported steps, for Steel and Brass and for other materials with a
/// textured look (copper, cast iron and oak have a look of the material's
/// own id).
#[test]
fn a_body_with_another_appearance_leaves_its_materials_look_out() {
    for (material, look) in [
        ("steel", "steel_satin"),
        ("brass", "brass_polished"),
        ("titanium", "steel_satin"),
        ("aluminum", "aluminum_anodized"),
        ("copper", "copper"),
        ("cast_iron", "cast_iron"),
        ("wood_oak", "wood_oak"),
    ] {
        // Material > Steel: the body shows Steel - Satin, whose set is
        // fetched.
        let (mut doc, body) = one_cube();
        set_material(&mut doc, &body, material);
        embed(&mut doc, look, 1);
        in_use(&mut doc, look);
        // Appearance > Filament - Purple: the file is what it would be
        // without the set ever fetched.
        paint(&mut doc, &body, Some(PURPLE));
        assert!(kept_sets(&doc).is_empty(), "{material}");
        assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}), "{material}");
        let (mut never, other) = one_cube();
        set_material(&mut never, &other, material);
        paint(&mut never, &other, Some(PURPLE));
        assert_eq!(doc.to_json(), never.to_json(), "{material}");
        assert_eq!(doc.recovery_state(None).to_json(), doc.to_json());
        // The open design keeps the set: Undo shows the texture again, and
        // the save keeps it.
        command(&mut doc, json!({"cmd": "undo"}));
        let looks = query(&doc, json!({"query": "appearances", "ids": [look]}));
        assert_eq!(looks[0]["online_texture"]["embedded"], true, "{looks}");
        in_use(&mut doc, look);
        // The look of the material alone, named by nothing but the
        // material, is shown too.
        paint(&mut doc, &body, None);
        in_use(&mut doc, look);
        // Another material, whose look has no fetched set: gone.
        set_material(&mut doc, &body, "stainless_steel");
        left_out(&mut doc, look);
    }
}

#[test]
fn one_face_that_shows_the_materials_look_keeps_its_set() {
    let (mut doc, body) = one_cube();
    set_material(&mut doc, &body, "brass");
    paint(&mut doc, &body, None);
    embed(&mut doc, "brass_polished", 1);
    let faces = faces(&doc, &body);
    paint_faces(&mut doc, &body, &faces[1..]);
    in_use(&mut doc, "brass_polished");
    paint_faces(&mut doc, &body, &faces[..1]);
    assert!(kept_sets(&doc).is_empty());
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    command(&mut doc, json!({"cmd": "undo"}));
    in_use(&mut doc, "brass_polished");
}

#[test]
fn the_designs_own_material_uses_a_look_only_where_a_body_shows_it() {
    let (mut doc, body) = one_cube();
    embed(&mut doc, "brass_polished", 1);
    embed(&mut doc, "wood_walnut", 3);
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "own_brass", "name": "Own brass",
               "based_on": "brass", "appearances": ["brass_polished", "wood_walnut"]}),
    );
    // Nothing is made of it yet: the file keeps the unused material with
    // the looks it lists, and Optimize Design lists them together.
    assert_eq!(kept_sets(&doc), ["brass_polished", "wood_walnut"]);
    let listed = unused(&doc);
    assert_eq!(listed["kinds"][0]["kind"], "library_texture", "{listed}");
    let sets = listed["kinds"][0]["items"].as_array().unwrap();
    assert_eq!(sets.len(), 2, "{listed}");
    for set in sets {
        assert_eq!(
            set["freed_by"],
            json!([{"kind": "material", "id": "own_brass"}])
        );
    }
    // A body made of it shows its look; the other one it offers is named
    // by nothing else.
    set_material(&mut doc, &body, "own_brass");
    paint(&mut doc, &body, None);
    in_use(&mut doc, "brass_polished");
    left_out(&mut doc, "wood_walnut");
    paint(&mut doc, &body, Some(RED));
    left_out(&mut doc, "brass_polished");
    left_out(&mut doc, "wood_walnut");
    // The body names the other one: used.
    paint(&mut doc, &body, Some("wood_walnut"));
    in_use(&mut doc, "wood_walnut");
    left_out(&mut doc, "brass_polished");

    // A design's copy in a built-in material's place, whose id is that of
    // its look too.
    let (mut doc, body) = one_cube();
    embed(&mut doc, "copper", 1);
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "copper", "based_on": "copper"}),
    );
    set_material(&mut doc, &body, "copper");
    in_use(&mut doc, "copper");
    paint(&mut doc, &body, Some(RED));
    left_out(&mut doc, "copper");
}

#[test]
fn a_components_material_counts_while_a_body_in_it_shows_its_look() {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Arm"), Transform::IDENTITY, true)
        .unwrap();
    let own = cube(&mut doc, [0.0, 0.0], 10.0);
    doc.create_component(Some("Pin"), Transform::IDENTITY, true)
        .unwrap();
    let nested = cube(&mut doc, [20.0, 0.0], 10.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "Arm", "material": "brass"}),
    );
    embed(&mut doc, "brass_polished", 1);
    in_use(&mut doc, "brass_polished");
    // The body of the component inside is made of brass by its place.
    paint(&mut doc, &own, Some(RED));
    in_use(&mut doc, "brass_polished");
    paint(&mut doc, &nested, Some(RED));
    left_out(&mut doc, "brass_polished");
    // Another appearance of the component covers the material's look.
    paint(&mut doc, &own, None);
    in_use(&mut doc, "brass_polished");
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "Arm", "material": "brass",
               "appearance_id": RED}),
    );
    left_out(&mut doc, "brass_polished");
}

#[test]
fn a_linked_body_counts_by_the_look_it_shows() {
    let dir = mitcad_model::testing::unique_temp_dir("material-looks-linked");
    let (mut source, body) = one_cube();
    set_material(&mut source, &body, "brass");
    paint(&mut source, &body, None);
    source
        .save_file(&dir.join("part.mitcad"), FileFormat::Auto)
        .unwrap();
    let mut doc = Document::new(MockKernel::default());
    let options = InsertOptions {
        link: true,
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let (component, _) = doc.insert_component("part.mitcad", &options).unwrap();
    embed(&mut doc, "brass_polished", 1);
    let linked = doc.component_bodies(component)[0];
    assert_eq!(
        doc.body_attributes(linked).material.as_deref(),
        Some("brass")
    );
    in_use(&mut doc, "brass_polished");
    paint(&mut doc, &linked.to_string(), Some(RED));
    left_out(&mut doc, "brass_polished");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_machined_piece_shows_its_materials_look_on_the_cut_faces() {
    let kernel = MockKernel::default();
    kernel.cuts_by_bounds.set(true);
    let mut doc = Document::new(kernel);
    let (plate, occurrence) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let body = cube(&mut doc, [0.0, 0.0], 10.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // Placed twice: a cut changes a component placed once in its definition.
    let second = doc
        .copy_occurrence(occurrence, Some(Transform::translation([100.0, 0.0, 0.0])))
        .unwrap();
    set_material(&mut doc, &body, "brass");
    paint(&mut doc, &body, None);
    embed(&mut doc, "brass_polished", 1);
    let faces = faces(&doc, &body);
    paint_faces(&mut doc, &body, &faces);
    left_out(&mut doc, "brass_polished");
    // A cut made in the assembly machines the first plate there: the faces
    // it makes have no appearance of their own. The second plate shows the
    // definition, painted on every face.
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    doc.add_feature(
        &def(json!({"type": "extrude",
            "profiles": [{"sketch": sketch, "region": region}],
            "extent": {"type": "distance", "distance": 20}, "operation": "cut",
            "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                "targets": {"type": "explicit", "included": [
                    {"component": plate, "occurrence": occurrence.to_string()}]}}})),
        None,
    )
    .unwrap();
    assert!(doc.machined_occurrences().at(&[occurrence]).is_some());
    assert!(doc.machined_occurrences().at(&[second]).is_none());
    in_use(&mut doc, "brass_polished");
    paint(&mut doc, &body, Some(RED));
    left_out(&mut doc, "brass_polished");
}

#[test]
fn a_face_that_keeps_the_look_of_a_consumed_body_keeps_its_set() {
    for keep in [true, false] {
        let (mut doc, target) = one_cube();
        paint(&mut doc, &target, Some(RED));
        let tool = cube(&mut doc, [5.0, 5.0], 10.0);
        set_material(&mut doc, &tool, "brass");
        paint(&mut doc, &tool, None);
        embed(&mut doc, "brass_polished", 1);
        in_use(&mut doc, "brass_polished");
        // The tool is consumed: only the faces it leaves can show brass.
        let mut combine = json!({"type": "combine", "target": target, "tools": [tool],
                                 "operation": "cut"});
        if keep {
            combine["keep_appearances"] = json!(true);
        }
        command(&mut doc, json!({"cmd": "add_feature", "def": combine}));
        if keep {
            in_use(&mut doc, "brass_polished");
        } else {
            left_out(&mut doc, "brass_polished");
        }
    }
}

#[test]
fn a_named_material_keeps_its_look_while_it_is_not_known_what_the_bodies_show() {
    // A body after the timeline marker may show the look once the marker
    // passes it.
    let (mut doc, body) = one_cube();
    set_material(&mut doc, &body, "brass");
    paint(&mut doc, &body, Some(RED));
    embed(&mut doc, "brass_polished", 1);
    cube(&mut doc, [20.0, 0.0], 10.0);
    left_out(&mut doc, "brass_polished");
    command(&mut doc, json!({"cmd": "set_marker", "position": 1}));
    in_use(&mut doc, "brass_polished");
    command(&mut doc, json!({"cmd": "set_marker", "position": 2}));
    left_out(&mut doc, "brass_polished");

    // A file of an earlier version that holds the set opens with it, and
    // the save leaves it out once the design is evaluated: made here with
    // a body name that quotes the look, then changed.
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": body, "name": "Bob's 'Brass - Polished' cube"}),
    );
    assert_eq!(kept_sets(&doc), ["brass_polished"]);
    let carried = doc
        .to_json()
        .replace("Bob's 'Brass - Polished' cube", "Cube");
    let mut loaded = Document::from_json(&carried, MockKernel::default()).unwrap();
    assert_eq!(loaded.library_looks().len(), 1);
    assert_eq!(kept_sets(&loaded), ["brass_polished"]);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert!(kept_sets(&loaded).is_empty());
    assert_eq!(unused(&loaded), json!({"kinds": [], "bytes": 0}));
}

#[test]
fn a_material_an_expression_can_give_a_body_keeps_its_look() {
    let (mut doc, body) = one_cube();
    embed(&mut doc, "steel_satin", 1);
    embed(&mut doc, "brass_polished", 3);
    embed(&mut doc, "aluminum_anodized", 5);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Stock", "expression": "'Brass'"}),
    );
    // The body's material follows an expression: brass now, steel when the
    // parameter says so.
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": body,
               "expression": "if(Stock = 'Brass'; 'brass'; 'steel')"}),
    );
    paint(&mut doc, &body, Some(RED));
    assert_eq!(kept_sets(&doc), ["brass_polished", "steel_satin"]);
    in_use(&mut doc, "brass_polished");
    in_use(&mut doc, "steel_satin");
    // A material set by hand ends that: the parameter's text gives no body
    // a material any more.
    set_material(&mut doc, &body, "aluminum");
    paint(&mut doc, &body, Some(RED));
    assert!(kept_sets(&doc).is_empty());
}
