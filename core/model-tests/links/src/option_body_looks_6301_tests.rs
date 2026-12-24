// SPDX-License-Identifier: MIT
//! The materials, appearances and painted faces of the bodies of a
//! component linked with options when a value alone takes a body away
//! (mitcad#6301), with the mock kernel. The source is a pipe flange with
//! the bodies Flange, Gasket and Bolt, each of its own material and
//! appearance, a face of the Bolt painted, and the options Size and Seal:
//! the Gasket is suppressed while Seal is 'No'.
//!
//! - Seal changed with `set_component_parameters`, and a parameter of this
//!   design that Seal uses changed: each body left has its own looks, and
//!   undo brings back all three.
//! - What was set on a body here by hand stays on that body while another
//!   goes and comes back, waits for a body that went, also through saving
//!   and opening, and needs no materials in the source.
//! - A component saved before the link recorded which body is which takes
//!   the right looks, also one saved while its bodies showed others'.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const FILE: &str = "flange.mitcad";
/// The source's bodies in its timeline's order: the name, the material and
/// its density, the appearance.
const BODIES: [(&str, &str, f64, &str); 3] = [
    ("Flange", "Test steel", 7.81, "Test grey"),
    ("Gasket", "Test rubber", 1.13, "Test black"),
    ("Bolt", "Test brass", 8.41, "Test yellow"),
];

/// A body as the tests compare it: which body of the source it is, its
/// material, its appearance, and how many of its faces show a look of
/// their own.
type Look = (&'static str, Option<String>, Option<String>, usize);

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

/// The id of a material or an appearance made by its name: `test_steel`.
fn id(name: &str) -> String {
    name.to_lowercase().replace(' ', "_")
}

fn create_material(doc: &mut Document<MockKernel>, name: &str, density: f64) {
    run(
        doc,
        json!({"cmd": "create_material", "id": id(name), "name": name, "density": density}),
    );
}

/// The flange (see the module docs), its bodies without materials,
/// appearances and paint unless `looks`.
fn flange(looks: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("Size", "100 mm"), ("Seal", "'Yes'")] {
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    for (i, (name, material, density, look)) in BODIES.into_iter().enumerate() {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(
                sketch,
                [0.0, 50.0 * i as f64],
                &ValueInput::Name("Size".into()),
                &num(20.0),
            )
            .unwrap()
            .region;
        let feature = doc
            .add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
            .unwrap()
            .uid;
        let body = BodyUid::new(feature, 0);
        doc.rename_body(body, name).unwrap();
        if looks {
            create_material(&mut doc, material, density);
            run(
                &mut doc,
                json!({"cmd": "create_appearance", "id": id(look), "name": look,
                       "base_color": [0.2 * (i + 1) as f64, 0.5, 0.1]}),
            );
            doc.set_body_material(body, Some(&id(material))).unwrap();
            doc.set_body_appearance(body, Some(&id(look))).unwrap();
            if name == "Bolt" {
                let face = doc.body_shape(body).unwrap().faces[2].to_string();
                doc.set_face_appearance(body, &[face], Some(&id("Test grey")))
                    .unwrap();
            }
        }
        if name == "Gasket" {
            run(
                &mut doc,
                json!({"cmd": "suppress_feature", "uid": feature, "expression": "Seal == 'No'"}),
            );
        }
    }
    doc
}

/// A design with the parameter Sealed ('Yes') and the flange of a new
/// folder linked with `parameters`: the design, the component, and the
/// folder to remove.
fn linked(
    name: &str,
    source: &Document<MockKernel>,
    parameters: &Value,
) -> (Document<MockKernel>, ComponentUid, PathBuf) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::write(dir.join(FILE), source.to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Sealed", "expression": "'Yes'"}),
    );
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": FILE, "link": true,
               "base": dir.to_string_lossy(), "parameters": parameters}),
    );
    let component = reply["component"].as_str().unwrap().parse().unwrap();
    (doc, component, dir)
}

/// The bodies of the component, by their numbers, each with the body of
/// the source its faces are named after.
fn bodies(
    doc: &Document<MockKernel>,
    source: &Document<MockKernel>,
    component: ComponentUid,
) -> Vec<(&'static str, BodyUid)> {
    let mut found = doc.component_bodies(component);
    found.sort();
    found
        .into_iter()
        .map(|body| {
            let face = doc.body_shape(body).unwrap().faces[0].to_string();
            let from = source
                .component_bodies(ComponentUid::ROOT)
                .into_iter()
                .find(|b| face.starts_with(&format!("{}:part({}:", body.feature, b.feature)))
                .unwrap_or_else(|| panic!("{face} is of no body of the source"));
            let name = source.body_name(from);
            let (name, ..) = BODIES.into_iter().find(|b| b.0 == name).unwrap();
            (name, body)
        })
        .collect()
}

fn looks(
    doc: &Document<MockKernel>,
    source: &Document<MockKernel>,
    component: ComponentUid,
) -> Vec<Look> {
    bodies(doc, source, component)
        .into_iter()
        .map(|(name, body)| {
            let attributes = doc.body_attributes(body);
            let material = attributes
                .material
                .map(|id| doc.material(&id).unwrap().name.clone());
            let look = attributes
                .appearance
                .map(|id| doc.appearance(&id).unwrap().name.clone());
            let painted = doc
                .face_appearances(body)
                .iter()
                .map(|assigned| assigned.faces.len())
                .sum();
            (name, material, look, painted)
        })
        .collect()
}

/// The bodies `names` as the source gives them, those in `own` of the
/// material set here instead.
fn given(names: &[&str], own: &[(&str, &str)]) -> Vec<Look> {
    BODIES
        .into_iter()
        .filter(|(name, ..)| names.contains(name))
        .map(|(name, material, _, look)| {
            let material = own
                .iter()
                .find(|(body, _)| *body == name)
                .map_or(material, |(_, own)| *own);
            (
                name,
                Some(material.to_owned()),
                Some(look.to_owned()),
                usize::from(name == "Bolt"),
            )
        })
        .collect()
}

const ALL: [&str; 3] = ["Flange", "Gasket", "Bolt"];
const LEFT: [&str; 2] = ["Flange", "Bolt"];

fn seal(doc: &mut Document<MockKernel>, sealed: &str) {
    run(
        doc,
        json!({"cmd": "set_parameter", "name": "Sealed", "expression": format!("'{sealed}'")}),
    );
}

#[test]
fn a_changed_option_that_takes_a_body_away_leaves_the_others_their_looks() {
    let source = flange(true);
    let (mut doc, component, dir) = linked("6301-option", &source, &json!({"Seal": "'Yes'"}));
    assert_eq!(looks(&doc, &source, component), given(&ALL, &[]));
    let set = |value: &str| {
        json!({"cmd": "set_component_parameters", "component": component.to_string(),
               "parameters": {"Seal": value}})
    };
    run(&mut doc, set("'No'"));
    assert_eq!(looks(&doc, &source, component), given(&LEFT, &[]));
    doc.undo().unwrap();
    assert_eq!(looks(&doc, &source, component), given(&ALL, &[]));
    doc.redo().unwrap();
    assert_eq!(looks(&doc, &source, component), given(&LEFT, &[]));
    // And back by the value.
    run(&mut doc, set("'Yes'"));
    assert_eq!(looks(&doc, &source, component), given(&ALL, &[]));
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_changed_parameter_of_the_assembly_leaves_the_other_bodies_their_looks() {
    let source = flange(true);
    let (mut doc, component, dir) = linked("6301-parameter", &source, &json!({"Seal": "Sealed"}));
    assert_eq!(looks(&doc, &source, component), given(&ALL, &[]));
    seal(&mut doc, "No");
    assert_eq!(looks(&doc, &source, component), given(&LEFT, &[]));
    // The looks are of the parameter's own undo step.
    doc.undo().unwrap();
    assert_eq!(looks(&doc, &source, component), given(&ALL, &[]));
    doc.redo().unwrap();
    assert_eq!(looks(&doc, &source, component), given(&LEFT, &[]));
    seal(&mut doc, "Yes");
    assert_eq!(looks(&doc, &source, component), given(&ALL, &[]));
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_material_set_here_stays_on_its_body_and_waits_for_one_that_went() {
    let source = flange(true);
    let (mut doc, component, dir) = linked("6301-own", &source, &json!({"Seal": "Sealed"}));
    let own = [("Gasket", "Own cork"), ("Bolt", "Own nylon")];
    for (name, material) in own {
        create_material(&mut doc, material, 0.51);
        let (_, body) = bodies(&doc, &source, component)
            .into_iter()
            .find(|(body, _)| *body == name)
            .unwrap();
        doc.set_body_material(body, Some(&id(material))).unwrap();
    }
    assert_eq!(looks(&doc, &source, component), given(&ALL, &own));
    // The Bolt keeps its own, and does not take the Gasket's.
    seal(&mut doc, "No");
    assert_eq!(looks(&doc, &source, component), given(&LEFT, &own));

    // Saved and opened again, the Gasket's waits for it.
    let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    again.recompute();
    assert_eq!(looks(&again, &source, component), given(&LEFT, &own));
    seal(&mut again, "Yes");
    assert_eq!(looks(&again, &source, component), given(&ALL, &own));
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_material_set_here_stays_on_its_body_when_the_source_gives_none() {
    let source = flange(false);
    let (mut doc, component, dir) = linked("6301-none", &source, &json!({"Seal": "Sealed"}));
    create_material(&mut doc, "Own nylon", 1.14);
    let (name, bolt) = bodies(&doc, &source, component)[2];
    assert_eq!(name, "Bolt");
    doc.set_body_material(bolt, Some("own_nylon")).unwrap();
    let nylon = Some("Own nylon".to_owned());
    seal(&mut doc, "No");
    let left: [Look; 2] = [("Flange", None, None, 0), ("Bolt", nylon.clone(), None, 0)];
    assert_eq!(looks(&doc, &source, component), left);
    seal(&mut doc, "Yes");
    let all: [Look; 3] = [
        ("Flange", None, None, 0),
        ("Gasket", None, None, 0),
        ("Bolt", nylon, None, 0),
    ];
    assert_eq!(looks(&doc, &source, component), all);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_component_saved_before_takes_the_looks_of_its_own_bodies() {
    let source = flange(true);
    let (mut doc, component, dir) = linked("6301-before", &source, &json!({"Seal": "Sealed"}));
    // As a link that does not say which body is which.
    let mut old = doc.state().clone();
    for c in &mut old.assembly.components {
        for look in c.link.iter_mut().flat_map(|link| &mut link.given) {
            assert!(look.body.take().is_some());
        }
    }
    let mut before = Document::from_state(MockKernel::default(), old.clone());
    before.recompute();
    seal(&mut before, "No");
    assert_eq!(looks(&before, &source, component), given(&LEFT, &[]));

    // As one saved after the value took the Gasket away, when the Bolt
    // stayed with the Gasket's looks: the next edit of it puts them right.
    seal(&mut doc, "No");
    let mut stale = doc.state().clone();
    stale.assembly = old.assembly;
    stale.body_attributes = old.body_attributes;
    let mut stale = Document::from_state(MockKernel::default(), stale);
    stale.recompute();
    let (name, material, ..) = looks(&stale, &source, component)[1].clone();
    assert_eq!((name, material.as_deref()), ("Bolt", Some("Test rubber")));
    run(
        &mut stale,
        json!({"cmd": "set_component_parameters", "component": component.to_string(),
               "parameters": {"Size": "120 mm"}}),
    );
    assert_eq!(looks(&stale, &source, component), given(&LEFT, &[]));
    mitcad_model::testing::remove_temp(&dir);
}
