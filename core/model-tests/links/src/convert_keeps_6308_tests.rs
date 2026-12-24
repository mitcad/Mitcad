// SPDX-License-Identifier: MIT
//! Convert to Features keeps what the design says of a part's body
//! (mitcad#6308), with the mock kernel: a component of two bodies linked
//! with options and placed twice, its second body with a measured mass,
//! another at its second placement, a name given by a formula and places in
//! a selection set. Converted, the new body has all four, saved and opened
//! too, and undo gives them back to the part's body.

use serde_json::{Value, json};

use mitcad_model::features::{OccurrencePath, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, MassOverride, MassTarget, SetMember};

use super::purchased_inserted_tests::{base, place_again};
use super::purchased_items_tests::command;

const FILE: &str = "clamp.mitcad";

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A clamp of two bodies, each a rectangle extruded, with the option Finish.
fn clamp() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Finish", "expression": "'Raw'"}),
    );
    for (y, height) in [(0.0, 11.0), (50.0, 47.0)] {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, y], &num(100.0), &num(20.0))
            .unwrap()
            .region;
        doc.add_feature(&extrude(sketch, &[&region], height, "new_body", &[]), None)
            .unwrap();
    }
    doc
}

/// What the design says of the bodies of the clamp.
#[derive(Debug, PartialEq)]
struct Kept {
    /// The name and the formula it follows.
    name: String,
    formula: Option<String>,
    /// The overrides of the body and of it at the second placement.
    mass: Option<MassOverride>,
    mass_there: Option<MassOverride>,
}

fn kept(doc: &Document<MockKernel>, body: BodyUid, there: OccurrenceUid) -> Kept {
    let formula = doc.body_name_formula(body);
    // The name is the formula's value.
    assert_eq!(formula.as_ref().and_then(|f| f.problem.clone()), None);
    Kept {
        name: doc.body_name(body),
        formula: formula.map(|f| f.formula),
        mass: doc.mass_override(&MassTarget::Body(body)).copied(),
        mass_there: doc
            .mass_override(&MassTarget::BodyAt(body, vec![there]))
            .copied(),
    }
}

/// The mass that counts for a body at a placement.
fn weighs(doc: &Document<MockKernel>, body: BodyUid, at: OccurrenceUid) -> Option<f64> {
    doc.applied_mass_override(body, &[at], 0)
        .map(|applied| applied.value.mass)
}

#[test]
fn a_converted_body_keeps_its_masses_its_name_formula_and_its_places_in_sets() {
    let dir = mitcad_model::testing::unique_temp_dir("6308-convert");
    std::fs::write(dir.join(FILE), clamp().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Coat", "expression": "'Zinc'"}),
    );
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": FILE, "link": true,
               "base": base(&dir), "parameters": {"Finish": "Coat"}}),
    );
    let component: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    place_again(&mut doc, component);
    let placed: Vec<OccurrenceUid> = doc
        .assembly()
        .occurrences_of(component)
        .map(|o| o.uid)
        .collect();
    let [here, there] = placed[..] else {
        panic!("{placed:?}");
    };
    let mut bodies = doc.component_bodies(component);
    bodies.sort();
    let [plate, screw] = bodies[..] else {
        panic!("{bodies:?}");
    };

    // All four on the second body, and a mass of its own on the first.
    let mass = MassOverride {
        mass: 0.75,
        center: Some([50.0, 60.0, 20.0]),
        inertia: Some(MassOverride::tensor([400.0, 500.0, 600.0, 1.0, 2.0, 3.0])),
    };
    let only = |mass: f64| MassOverride {
        mass,
        center: None,
        inertia: None,
    };
    for (target, value) in [
        (MassTarget::Body(screw), mass),
        (MassTarget::BodyAt(screw, vec![there]), only(0.8)),
        (MassTarget::Body(plate), only(2.5)),
    ] {
        assert!(doc.set_mass_override(target, Some(value)).unwrap());
    }
    doc.rename_body_by_formula(screw, "'Screw ' & Coat")
        .unwrap();
    // The set in an order of its own: both placements of the body around
    // the component's first occurrence and the other body.
    let member = |body: BodyUid, at: OccurrenceUid| SetMember::Body {
        body,
        occurrence: OccurrencePath(vec![at]),
    };
    let members = |plate: BodyUid, screw: BodyUid| {
        vec![
            member(screw, there),
            SetMember::Occurrence {
                occurrence: OccurrencePath(vec![here]),
            },
            member(plate, here),
            member(screw, here),
        ]
    };
    doc.add_selection_set(Some("Weighed"), members(plate, screw))
        .unwrap();

    let of_plate = kept(&doc, plate, there);
    let of_screw = kept(&doc, screw, there);
    assert_eq!(
        of_screw,
        Kept {
            name: "Screw Zinc".to_owned(),
            formula: Some("'Screw ' & Coat".to_owned()),
            mass: Some(mass),
            mass_there: Some(only(0.8)),
        }
    );
    let before = doc.to_json();

    let reply = run(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": component.to_string()}),
    );
    let made = |old: BodyUid| -> BodyUid {
        reply["bodies"][old.to_string()]
            .as_str()
            .unwrap_or_else(|| panic!("{old}: {reply}"))
            .parse()
            .unwrap()
    };
    let (new_plate, new_screw) = (made(plate), made(screw));
    assert_ne!(new_screw.feature, screw.feature);
    let check = |doc: &Document<MockKernel>| {
        assert_eq!(kept(doc, new_screw, there), of_screw);
        assert_eq!(kept(doc, new_plate, there), of_plate);
        // Nothing is left on the part's bodies, nor given twice.
        assert_eq!(doc.mass_overrides().len(), 3);
        assert_eq!(doc.name_formulas().bodies.len(), 1);
        assert_eq!(weighs(doc, new_screw, here), Some(0.75));
        assert_eq!(weighs(doc, new_screw, there), Some(0.8));
        let sets = doc.selection_sets();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].members, members(new_plate, new_screw));
    };
    check(&doc);
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    check(&opened);

    // The name follows its formula still.
    run(
        &mut opened,
        json!({"cmd": "set_parameter", "name": "Coat", "expression": "'Nickel'"}),
    );
    assert_eq!(opened.body_name(new_screw), "Screw Nickel");

    // One step back: the part's body has them again.
    assert_eq!(doc.undo().as_deref(), Some("Convert to Features"));
    assert_eq!(kept(&doc, screw, there), of_screw);
    assert_eq!(kept(&doc, plate, there), of_plate);
    assert_eq!(doc.selection_sets()[0].members, members(plate, screw));
    assert_eq!(doc.to_json(), before);
    doc.redo().unwrap();
    check(&doc);
    mitcad_model::testing::remove_temp(&dir);
}
