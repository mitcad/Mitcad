// SPDX-License-Identifier: MIT
//! What names a body of a component linked with options means the same
//! body of its design when a value takes another body away or brings it
//! back (mitcad#6305), with the mock kernel. The source is a pipe flange
//! with the bodies Flange, Gasket and Bolt, of different heights, and the
//! option Seal: the Gasket is suppressed while Seal is 'No'. In the
//! assembly each body can have a name of its own, a mass override, a
//! Combine that cuts a block of the assembly with it, and a place in a
//! selection set.
//!
//! - A parameter of the assembly that Seal uses takes the Gasket away and
//!   brings it back: what names the Bolt means the Bolt, what names the
//!   Gasket takes no other body and is the Gasket's again; undo, redo,
//!   saving and opening keep it.
//! - The value itself changed with `set_component_parameters`, the
//!   Gasket shown only later, a name given by a formula.
//! - A design saved before the link recorded which body is which.
//! - Convert to Features while the Gasket is away.
//! - A design file replaced by one made anew numbers its bodies by their
//!   places, as before.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, MassTarget};
use mitcad_model_api::DocumentApi;

const FILE: &str = "flange.mitcad";
/// The source's bodies in its timeline's order, with their heights.
const BODIES: [(&str, f64); 3] = [("Flange", 11.0), ("Gasket", 3.0), ("Bolt", 47.0)];

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

/// A body: a rectangle of its own sketch extruded; the extrusion.
fn block(doc: &mut Document<MockKernel>, corner: [f64; 2], height: f64) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, corner, &num(100.0), &num(20.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], height, "new_body", &[]), None)
        .unwrap()
        .uid
}

/// The flange (see the module docs) after `sketches` empty sketches, which
/// give its bodies other ids, its Bolt of a material when `material`.
fn flange(sketches: usize, material: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Seal", "expression": "'Yes'"}),
    );
    for _ in 0..sketches {
        doc.add_sketch(SketchPlane::Xy).unwrap();
    }
    for (i, (name, height)) in BODIES.into_iter().enumerate() {
        let feature = block(&mut doc, [0.0, 50.0 * i as f64], height);
        let body = BodyUid::new(feature, 0);
        doc.rename_body(body, name).unwrap();
        if name == "Gasket" {
            run(
                &mut doc,
                json!({"cmd": "suppress_feature", "uid": feature, "expression": "Seal == 'No'"}),
            );
        }
        if name == "Bolt" && material {
            doc.set_body_material(body, Some("steel")).unwrap();
        }
    }
    doc
}

/// An assembly with the parameter Sealed and the flange linked with
/// options from a folder of its own.
struct Assembly {
    doc: Document<MockKernel>,
    source: Document<MockKernel>,
    component: ComponentUid,
    occurrence: OccurrenceUid,
    dir: PathBuf,
}

/// What names one body of the component in the assembly.
struct Uses {
    body: BodyUid,
    name: String,
    /// The block of the assembly it cuts, and the Combine.
    target: BodyUid,
    combine: FeatureUid,
    /// The block's history when the Combine works.
    cut: String,
    set: String,
}

impl Assembly {
    fn new(folder: &str, source: Document<MockKernel>, sealed: &str, seal: &str) -> Self {
        let dir = mitcad_model::testing::unique_temp_dir(folder);
        std::fs::write(dir.join(FILE), source.to_json()).unwrap();
        let mut doc = Document::new(MockKernel::default());
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "Sealed",
                   "expression": format!("'{sealed}'")}),
        );
        let reply = run(
            &mut doc,
            json!({"cmd": "insert_component", "path": FILE, "link": true,
                   "base": dir.to_string_lossy(), "parameters": {"Seal": seal}}),
        );
        Self {
            component: reply["component"].as_str().unwrap().parse().unwrap(),
            occurrence: reply["occurrence"].as_str().unwrap().parse().unwrap(),
            doc,
            source,
            dir,
        }
    }

    /// The bodies the component shows, each by the name of the body of
    /// the source its faces are named after, by their numbers.
    fn bodies(&self) -> Vec<(String, BodyUid)> {
        let mut found = self.doc.component_bodies(self.component);
        found.sort();
        found
            .into_iter()
            .map(|body| {
                let face = self.doc.body_shape(body).unwrap().faces[0].to_string();
                let from = self
                    .source
                    .component_bodies(ComponentUid::ROOT)
                    .into_iter()
                    .find(|b| face.starts_with(&format!("{}:part({}:", body.feature, b.feature)))
                    .unwrap_or_else(|| panic!("{face} is of no body of the source"));
                (self.source.body_name(from), body)
            })
            .collect()
    }

    fn shown(&self) -> Vec<String> {
        self.bodies().into_iter().map(|(name, _)| name).collect()
    }

    fn body(&self, name: &str) -> BodyUid {
        self.bodies()
            .into_iter()
            .find(|(body, _)| body == name)
            .unwrap_or_else(|| panic!("{name} is not shown"))
            .1
    }

    fn seal(&mut self, sealed: &str) {
        run(
            &mut self.doc,
            json!({"cmd": "set_parameter", "name": "Sealed",
                   "expression": format!("'{sealed}'")}),
        );
    }

    /// Names the body `body` of the source in every way (see [`Uses`]),
    /// its mass `mass`, at its placement too.
    fn use_body(&mut self, body: &str, mass: f64) -> Uses {
        let uid = self.body(body);
        let name = format!("Own {body}");
        self.doc.rename_body(uid, &name).unwrap();
        for occurrence in [None, Some(self.occurrence)] {
            let mut command = json!({"cmd": "override_mass_properties", "body": uid,
                                     "mass": mass});
            if let Some(occurrence) = occurrence {
                command["occurrence"] = json!(occurrence.to_string());
            }
            run(&mut self.doc, command);
        }
        let target = BodyUid::new(block(&mut self.doc, [0.0, 0.0], 200.0), 0);
        let reply = run(
            &mut self.doc,
            json!({"cmd": "add_feature", "def": {"type": "combine", "target": target,
                   "tools": [{"body": uid, "occurrence": self.occurrence.to_string()}],
                   "operation": "cut", "keep_tools": true}}),
        );
        let set = format!("Set of {body}");
        run(
            &mut self.doc,
            json!({"cmd": "add_selection_set", "name": set, "members": [
                {"body": uid, "occurrence": self.occurrence.to_string()}]}),
        );
        let cut = self.doc.body_shape(target).unwrap().history.clone();
        let tool = self.doc.body_shape(uid).unwrap().history.clone();
        assert!(cut.starts_with("cut(") && cut.contains(&tool), "{cut}");
        Uses {
            body: uid,
            name,
            target,
            combine: reply["uid"].as_str().unwrap().parse().unwrap(),
            cut,
            set,
        }
    }

    /// What names a body names it still: the name, the overrides and the
    /// set say its id, and `there` or not, no other body has it.
    fn check(&self, body: &str, uses: &Uses, mass: f64, there: bool) {
        let doc = &self.doc;
        let of: Vec<String> = self
            .bodies()
            .into_iter()
            .filter(|(_, uid)| *uid == uses.body)
            .map(|(name, _)| name)
            .collect();
        let expected: &[&str] = if there { &[body] } else { &[] };
        assert_eq!(of, expected);
        // The name, on that body only.
        assert_eq!(doc.body_name(uses.body), uses.name);
        for (other, uid) in self.bodies() {
            assert_eq!(
                doc.body_name(uid) == uses.name,
                other == body,
                "{other} is named {}",
                doc.body_name(uid)
            );
            // The measured mass likewise.
            let applied = doc
                .applied_mass_override(uid, &[self.occurrence], 0)
                .map(|applied| applied.value.mass);
            assert_eq!(applied == Some(mass), other == body, "{other}: {applied:?}");
            let own = doc.mass_override(&MassTarget::Body(uid)).map(|m| m.mass);
            assert_eq!(own == Some(mass), other == body, "{other}: {own:?}");
        }
        // The Combine cuts with that body, or fails with the reason.
        let status = doc.status(uses.combine).unwrap();
        let block = &doc.body_shape(uses.target).unwrap().history;
        if there {
            assert!(status.is_ok(), "{status:?}");
            let tool = &doc.body_shape(uses.body).unwrap().history;
            assert!(block.starts_with("cut(") && block.contains(tool), "{block}");
        } else {
            assert_eq!(
                status.failure().map(|e| e.message.as_str()),
                Some("a body it uses is not in the linked component with the options it has now")
            );
            assert!(!block.starts_with("cut("), "{block}");
        }
        // The selection set keeps it.
        let members: Vec<Value> = doc
            .selection_sets()
            .iter()
            .filter(|set| set.name == uses.set)
            .flat_map(|set| &set.members)
            .map(|member| serde_json::to_value(member).unwrap())
            .collect();
        assert_eq!(
            members,
            [json!({"body": uses.body, "occurrence": self.occurrence.to_string()})]
        );
    }

    fn finish(self) {
        mitcad_model::testing::remove_temp(&self.dir);
    }
}

const ALL: [&str; 3] = ["Flange", "Gasket", "Bolt"];
const LEFT: [&str; 2] = ["Flange", "Bolt"];

#[test]
fn what_names_a_body_means_it_while_a_parameter_takes_another_away() {
    let mut a = Assembly::new("6305-parameter", flange(0, false), "Yes", "Sealed");
    assert_eq!(a.shown(), ALL);
    let gasket = a.use_body("Gasket", 0.25);
    let bolt = a.use_body("Bolt", 0.75);
    assert_ne!(gasket.cut, bolt.cut);
    let before = a.doc.to_json();
    let check = |a: &Assembly, sealed: bool| {
        let shown: &[&str] = if sealed { &ALL } else { &LEFT };
        assert_eq!(a.shown(), shown);
        a.check("Bolt", &bolt, 0.75, true);
        a.check("Gasket", &gasket, 0.25, sealed);
    };
    check(&a, true);

    a.seal("No");
    check(&a, false);
    a.doc.undo().unwrap();
    check(&a, true);
    a.doc.redo().unwrap();
    check(&a, false);

    // Saved and opened again without the Gasket.
    let mut opened = Document::from_json(&a.doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    a.doc = opened;
    check(&a, false);

    // Back: everything is as it was.
    a.seal("Yes");
    check(&a, true);
    for uses in [&gasket, &bolt] {
        assert_eq!(a.doc.body_shape(uses.target).unwrap().history, uses.cut);
    }
    assert_eq!(a.doc.to_json(), before);
    a.finish();
}

#[test]
fn a_body_shown_later_takes_a_number_no_other_body_has() {
    let mut a = Assembly::new("6305-later", flange(0, true), "No", "'No'");
    assert_eq!(a.shown(), LEFT);
    let bolt = a.use_body("Bolt", 0.75);
    // A formula's name follows its body too.
    a.doc
        .rename_body_by_formula(bolt.body, "'Bolt ' & Sealed")
        .unwrap();
    let set = |a: &mut Assembly, value: &str| {
        let component = a.component.to_string();
        run(
            &mut a.doc,
            json!({"cmd": "set_component_parameters", "component": component,
                   "parameters": {"Seal": value}}),
        );
    };
    let numbers = |a: &Assembly| -> Vec<(String, u32)> {
        a.bodies()
            .into_iter()
            .map(|(name, uid)| (name, uid.index))
            .collect()
    };
    let numbered = |of: &[(&str, u32)]| -> Vec<(String, u32)> {
        of.iter()
            .map(|(name, n)| ((*name).to_owned(), *n))
            .collect()
    };
    set(&mut a, "'Yes'");
    let all = numbered(&[("Flange", 0), ("Bolt", 1), ("Gasket", 2)]);
    assert_eq!(numbers(&a), all);
    a.seal("Maybe");
    assert_eq!(a.doc.body_name(bolt.body), "Bolt Maybe");
    assert_eq!(a.doc.body_shape(bolt.target).unwrap().history, bolt.cut);
    // The Bolt's material of its design is on the Bolt.
    let materials: Vec<Option<String>> = a
        .bodies()
        .into_iter()
        .map(|(_, uid)| a.doc.body_attributes(uid).material)
        .collect();
    assert_eq!(materials, [None, Some("steel".to_owned()), None]);
    set(&mut a, "'No'");
    assert_eq!(numbers(&a), numbered(&[("Flange", 0), ("Bolt", 1)]));
    set(&mut a, "'Yes'");
    assert_eq!(numbers(&a), all);
    a.finish();
}

#[test]
fn a_design_saved_before_keeps_its_bodies_numbers() {
    let mut a = Assembly::new("6305-before", flange(0, true), "Yes", "Sealed");
    let gasket = a.use_body("Gasket", 0.25);
    let bolt = a.use_body("Bolt", 0.75);
    // As a link that does not say which body is which.
    let mut old = a.doc.state().clone();
    for c in &mut old.assembly.components {
        for look in c.link.iter_mut().flat_map(|link| &mut link.given) {
            assert!(look.body.take().is_some());
        }
    }
    a.doc = Document::from_state(MockKernel::default(), old);
    a.doc.recompute();
    for sealed in ["No", "Yes"] {
        a.seal(sealed);
        a.check("Bolt", &bolt, 0.75, true);
        a.check("Gasket", &gasket, 0.25, sealed == "Yes");
    }
    a.finish();
}

#[test]
fn converted_to_features_while_a_body_is_away_the_others_stay_themselves() {
    let mut a = Assembly::new("6305-convert", flange(0, false), "Yes", "Sealed");
    let bolt = a.use_body("Bolt", 0.75);
    a.seal("No");
    let reply = run(
        &mut a.doc,
        json!({"cmd": "convert_derived_part", "component": a.component.to_string()}),
    );
    let made: BodyUid = reply["bodies"][bolt.body.to_string()]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .parse()
        .unwrap();
    assert_eq!(a.doc.body_name(made), bolt.name);
    let status = a.doc.status(bolt.combine).unwrap();
    assert!(status.is_ok(), "{status:?}");
    let tool = a.doc.body_shape(made).unwrap().history.clone();
    let cut = &a.doc.body_shape(bolt.target).unwrap().history;
    assert!(cut.starts_with("cut(") && cut.contains(&tool), "{cut}");
    a.finish();
}

#[test]
fn a_design_made_anew_numbers_its_bodies_by_their_places() {
    // Its bodies have none of the ids there were: with a material, which
    // the update asks the design for, and without.
    for material in [true, false] {
        let mut a = Assembly::new("6305-anew", flange(0, material), "Yes", "Sealed");
        let numbers: Vec<BodyUid> = a.bodies().into_iter().map(|(_, uid)| uid).collect();
        let bolt = a.use_body("Bolt", 0.75);
        a.source = flange(1, material);
        std::fs::write(a.dir.join(FILE), a.source.to_json()).unwrap();
        let dir = a.dir.clone();
        a.doc.update_link(Some(a.component), Some(&dir)).unwrap();
        assert_eq!(a.shown(), ALL);
        let now: Vec<BodyUid> = a.bodies().into_iter().map(|(_, uid)| uid).collect();
        assert_eq!(now, numbers);
        a.check("Bolt", &bolt, 0.75, true);
        // And keep them from then on.
        a.seal("No");
        assert_eq!(a.shown(), LEFT);
        a.check("Bolt", &bolt, 0.75, true);
        a.finish();
    }
}
