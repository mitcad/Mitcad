// SPDX-License-Identifier: MIT
//! A body of a linked design that cannot be built, in a link of chosen
//! parts and in a design linked with options (mitcad#7200, the rest of
//! mitcad#6946, GitHub mitcad/Mitcad#1970), with the mock kernel.
//!
//! - A chosen occurrence with two bodies, one of which fails: Update Link,
//!   Update All Links and Finish Edit in Place name it with its feature and
//!   the reason, the other body stays, and a failed body outside the chosen
//!   parts is not named.
//! - A chosen body of the root whose feature fails keeps its saved shape and
//!   is named with the reason, not as gone from the design; Choose Linked
//!   Parts says the same. One whose feature is suppressed is gone as before,
//!   and one the design hides is not named.
//! - The same for chosen parts read in options, also when the options
//!   change.
//! - A design linked with options and no components names its failed body,
//!   whether or not it gives its bodies a material, from one evaluation.
//! - The line names the failed feature, as it does one that only changes
//!   a body (mitcad#7658; `links`' `source_failures_7658_tests.rs`).
//! - The other readings that take a linked design's bodies say the same:
//!   inserting a design file or a library part, a library part read again
//!   or taken to another version, in each form it is linked in, and Show as
//!   Envelope and in Full.
//! - A design linked with options and no components names the body that
//!   fails in them, inserted and when its options change, of each variant
//!   and of an occurrence that joins one (mitcad#7202).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane, ValueInput};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, InsertOptions, LibraryChange, LibraryPart};
use mitcad_model_api::{begin_edit_in_place, finish_edit_in_place};

use crate::edit_in_place_sheet_6946_tests::{
    FILE, Flange, block, command, could_not_be_read, lines, save,
};

const UPDATED: &str = "bracket is updated from bracket.mitcad";

/// An assembly that links the bracket in its folder.
struct Linked {
    dir: PathBuf,
    flange: Flange,
    holder: Document<MockKernel>,
    component: ComponentUid,
}

impl Linked {
    /// `design` (whose flange is `flange`) saved and inserted with the
    /// fields `with` (`parts`, `parameters`).
    fn new(name: &str, design: &mut Document<MockKernel>, flange: Flange, with: &Value) -> Self {
        let dir = unique_temp_dir(name);
        save(design, &dir.join(FILE));
        let mut holder = Document::new(flange.kernel());
        let mut insert = json!({"cmd": "insert_component", "path": FILE,
                                "base": dir.to_string_lossy()});
        for (key, value) in with.as_object().unwrap() {
            insert[key.as_str()] = value.clone();
        }
        let reply = command(&mut holder, insert);
        let component = reply["component"].as_str().unwrap().parse().unwrap();
        save(&mut holder, &dir.join("holder.mitcad"));
        Self {
            dir,
            flange,
            holder,
            component,
        }
    }

    fn design(&self) -> Document<MockKernel> {
        self.flange.open(&self.dir.join(FILE))
    }

    /// The design saved over its file, as another session does.
    fn write(&self, design: &mut Document<MockKernel>) {
        save(design, &self.dir.join(FILE));
    }

    /// Update Link of the component, or Update All Links.
    fn update(&mut self, all: bool) -> Value {
        let mut update = json!({"cmd": "update_link", "base": self.dir.to_string_lossy()});
        if !all {
            update["component"] = json!(self.component.to_string());
        }
        command(&mut self.holder, update)
    }

    fn bodies(&self) -> Vec<BodyUid> {
        self.holder.component_bodies(self.component)
    }

    /// The saved shapes of the component's own bodies.
    fn shapes(&self) -> Vec<Vec<u8>> {
        let link = self
            .holder
            .assembly()
            .component(self.component)
            .and_then(|c| c.link.clone())
            .unwrap();
        let FeatureDef::Base(base) = &self.holder.feature(link.feature).unwrap().def else {
            panic!("a linked component's bodies are a base feature");
        };
        base.bodies
            .iter()
            .map(|b| b.brep.data().unwrap().to_vec())
            .collect()
    }

    fn drop_files(self) {
        remove_temp(&self.dir);
    }
}

/// `said` holds `first` (when given) and then one line per feature of `named`,
/// each up to its reason and with one.
fn assert_named(said: &[&str], first: Option<&str>, named: &[String], case: &str) {
    let rest = match first {
        Some(first) => {
            assert_eq!(said.first(), Some(&first), "{case}: {said:?}");
            &said[1..]
        }
        None => said,
    };
    assert_eq!(rest.len(), named.len(), "{case}: {said:?}");
    for why in named {
        assert!(
            rest.iter()
                .any(|line| line.starts_with(why.as_str()) && line.len() > why.len()),
            "{case}: {why}: {said:?}"
        );
    }
}

/// How the assembly reads the design again.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Read {
    UpdateLink,
    UpdateAll,
    Finish,
}

#[test]
fn a_failed_body_of_a_chosen_occurrence_is_named_and_the_other_comes_in() {
    for read in [Read::UpdateLink, Read::UpdateAll, Read::Finish] {
        let case = format!("{read:?}");
        let mut design = Document::new(MockKernel::default());
        // Not chosen: its failure is no news to the assembly.
        let outside = Flange::add(&mut design);
        let (_, plate) = design
            .create_component(Some("Plate"), Transform::IDENTITY, true)
            .unwrap();
        block(&mut design);
        let flange = Flange::add(&mut design);
        design.activate_component(ComponentUid::ROOT).unwrap();
        let with = json!({"parts": {"occurrences": [plate.to_string()]}});
        let mut linked = Linked::new("7200-occurrence", &mut design, flange, &with);
        let component = linked.component;
        let before = linked.bodies();
        assert_eq!(before.len(), 2, "{case}");

        let mut design = linked.design();
        if read == Read::Finish {
            let request = json!({"component": component.to_string(), "holder": "holder.mitcad"});
            begin_edit_in_place(&mut design, &linked.holder, &request.to_string()).unwrap();
        }
        flange.fail(&mut design);
        outside.fail(&mut design);
        linked.write(&mut design);
        let why = could_not_be_read(&design, flange);
        let (done, first) = match read {
            Read::UpdateLink => (linked.update(false), UPDATED),
            Read::UpdateAll => (linked.update(true), UPDATED),
            Read::Finish => {
                let request = json!({"component": component.to_string(),
                                     "base": linked.dir.to_string_lossy()});
                let answer =
                    finish_edit_in_place(&mut linked.holder, &mut design, &request.to_string())
                        .unwrap();
                (
                    serde_json::from_str(&answer).unwrap(),
                    "bracket takes the edits made in place",
                )
            }
        };
        assert_eq!(done["updated"], json!([component]), "{case}: {done}");
        assert_named(&lines(&done), Some(first), &[why], &case);
        assert_eq!(linked.bodies(), before[..1], "{case}: {done}");

        // Built again, it is back under its id, with nothing to name.
        if read != Read::Finish {
            let mut design = linked.design();
            flange.widen(&mut design);
            linked.write(&mut design);
            let done = linked.update(false);
            assert_named(&lines(&done), Some(UPDATED), &[], &case);
            assert_eq!(linked.bodies(), before, "{case}: {done}");
        }
        linked.drop_files();
    }
}

#[test]
fn a_failed_chosen_root_body_keeps_its_saved_shape_and_is_named() {
    let mut design = Document::new(MockKernel::default());
    let flange = Flange::add(&mut design);
    let other = BodyUid::new(block(&mut design), 0);
    let with = json!({"parts": {"bodies": [flange.body().to_string()]}});
    let mut linked = Linked::new("7200-root", &mut design, flange, &with);
    let component = linked.component;
    let (before, shapes) = (linked.bodies(), linked.shapes());
    assert_eq!(before.len(), 1);

    let mut design = linked.design();
    let body = design.body_name(flange.body());
    flange.fail(&mut design);
    linked.write(&mut design);
    let why = could_not_be_read(&design, flange);
    let done = linked.update(false);
    assert_named(
        &lines(&done),
        Some(UPDATED),
        std::slice::from_ref(&why),
        "alone",
    );
    assert_eq!(linked.bodies(), before, "{done}");
    assert_eq!(linked.shapes(), shapes, "{done}");

    // Choose Linked Parts with the block too: the same line, both bodies.
    let set = command(
        &mut linked.holder,
        json!({"cmd": "set_link_parts", "component": component.to_string(),
               "base": linked.dir.to_string_lossy(),
               "parts": {"bodies": [flange.body().to_string(), other.to_string()]}}),
    );
    assert_eq!(set["changed"], json!(true), "{set}");
    assert_named(&lines(&set), None, &[why], "chosen again");
    let both = linked.bodies();
    assert_eq!(both.len(), 2, "{set}");
    assert_eq!(both[0], before[0], "{set}");
    assert_eq!(linked.shapes()[0], shapes[0], "{set}");

    // Suppressed, it is gone from the design, as before.
    let suppress = |suppressed: bool| json!({"cmd": "suppress_feature", "uid": flange.feature, "suppressed": suppressed});
    command(&mut design, suppress(true));
    linked.write(&mut design);
    let done = linked.update(false);
    let gone = format!("{body} is no longer in bracket.mitcad; its saved shape is kept");
    assert_eq!(lines(&done), [UPDATED, gone.as_str()], "{done}");
    assert_eq!(linked.bodies(), both, "{done}");

    // Hidden in the design, it is as any hidden body, built or not.
    command(&mut design, suppress(false));
    flange.repair(&mut design);
    design.set_body_visible(flange.body(), false).unwrap();
    flange.fail(&mut design);
    linked.write(&mut design);
    let done = linked.update(false);
    assert_named(&lines(&done), Some(UPDATED), &[], "hidden");
    assert_eq!(linked.bodies(), both[1..], "{done}");
    linked.drop_files();
}

/// Chosen parts read in options are linked with the components chosen
/// (mitcad#3958), so another way than the flat link above.
#[test]
fn failed_bodies_of_chosen_parts_in_options_are_named() {
    let mut design = Document::new(MockKernel::default());
    command(
        &mut design,
        json!({"cmd": "add_parameter", "name": "W", "expression": "10 mm"}),
    );
    let flange = Flange::add(&mut design);
    let other = BodyUid::new(block(&mut design), 0);
    let (_, plate) = design
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut design);
    let inside = Flange::add(&mut design);
    design.activate_component(ComponentUid::ROOT).unwrap();
    let with = json!({"parts": {"bodies": [flange.body().to_string(), other.to_string()],
                                "occurrences": [plate.to_string()]},
                      "parameters": {"W": "20 mm"}});
    let mut linked = Linked::new("7200-tree", &mut design, flange, &with);
    let (before, shapes) = (linked.bodies(), linked.shapes());
    assert_eq!(before.len(), 2);

    let mut design = linked.design();
    flange.fail(&mut design);
    inside.fail(&mut design);
    linked.write(&mut design);
    let whys = [
        could_not_be_read(&design, flange),
        could_not_be_read(&design, inside),
    ];
    let done = linked.update(false);
    assert_named(&lines(&done), Some(UPDATED), &whys, "update");
    assert_eq!(linked.bodies(), before, "{done}");
    assert_eq!(linked.shapes(), shapes, "{done}");

    // Other options of the same design: the same bodies are named.
    let changed = command(
        &mut linked.holder,
        json!({"cmd": "set_component_parameters", "component": linked.component.to_string(),
               "parameters": {"W": "30 mm"}}),
    );
    let said: Vec<&str> = changed["link_messages"]
        .as_array()
        .unwrap_or_else(|| panic!("{changed}"))
        .iter()
        .map(|line| line.as_str().unwrap())
        .collect();
    assert_named(&said, None, &whys, "options");
    assert_eq!(linked.bodies(), before, "{changed}");
    assert_eq!(linked.shapes(), shapes, "{changed}");
    linked.drop_files();
}

const V1: &str = "1111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222";

/// A library in memory of one component, its design at each version.
struct Library(Mutex<BTreeMap<String, String>>);

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let text = self.0.lock().unwrap().get(&request.rev).cloned();
        Ok(LibrarySource {
            text: text.ok_or("no such version")?,
            store: MemoryStore::new(),
            rev: request.rev.clone(),
            label: String::new(),
            library: "test-covers".to_owned(),
            url: "https://example.org/covers.git".to_owned(),
            library_name: "Test covers".to_owned(),
            component: request.component.clone(),
            authors: Vec::new(),
            path: "covers/cover.mitcad".to_owned(),
            name: "Cover".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// A block of 10 × 10 × 5 in the active component.
fn extruded(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// A block and a flange with the option W; `joined`, in two components
/// that a joint holds together, so that a library part keeps them.
fn cover(joined: bool) -> (Document<MockKernel>, Flange) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "W", "expression": "10 mm"}),
    );
    if !joined {
        extruded(&mut doc);
        let flange = Flange::add(&mut doc);
        return (doc, flange);
    }
    doc.create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    extruded(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Lid"), Transform::IDENTITY, true)
        .unwrap();
    let flange = Flange::add(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": "Base:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute", "name": "Hinge",
               "a": {"occurrence": "Lid:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 0]}}}),
    );
    (doc, flange)
}

/// Each form a library part is linked in: flat or with its components, as
/// it is or with options; inserted with the failed body, taken to a version
/// that has it, and read again from a commit that has it now.
#[test]
fn a_failed_body_of_a_library_part_is_named_whichever_way_it_is_read() {
    for (joined, options) in [(false, false), (true, false), (false, true), (true, true)] {
        let form = format!("joined {joined}, options {options}");
        let (mut design, flange) = cover(joined);
        let good = design.to_json();
        flange.fail(&mut design);
        let bad = design.to_json();
        let feature = design.feature(flange.feature).unwrap().name.clone();
        let library = Arc::new(Library(Mutex::new(BTreeMap::from([
            (V1.to_owned(), good),
            (V2.to_owned(), bad.clone()),
        ]))));
        let part = |rev: &str| LibraryPart {
            library: "test-covers".to_owned(),
            url: "https://example.org/covers.git".to_owned(),
            rev: rev.to_owned(),
            component: "cover".to_owned(),
            config: None,
            standard: String::new(),
            part: None,
        };
        let with = InsertOptions {
            parameters: options
                .then(|| BTreeMap::from([("W".to_owned(), ValueInput::Name("20 mm".to_owned()))])),
            ..InsertOptions::default()
        };
        let mut doc = Document::new(MockKernel::default());
        doc.set_link_resolver(Some(library.clone()));
        let named = |doc: &Document<MockKernel>, component: ComponentUid| {
            [format!("{}: {feature} in ", doc.assembly().name(component))]
        };

        // Another version.
        let (linked, _) = doc.insert_library_component(&part(V1), &with).unwrap();
        assert!(doc.take_link_messages().is_empty(), "{form}");
        let said = doc
            .update_library_parts(&[LibraryChange {
                component: linked,
                rev: Some(V2.to_owned()),
                config: None,
            }])
            .unwrap();
        let said: Vec<&str> = said.iter().map(String::as_str).collect();
        assert_named(&said[1..], None, &named(&doc, linked), &form);
        doc.undo().unwrap();

        // The commit's design is another now. With options the design keeps
        // its source and reads nothing.
        library.0.lock().unwrap().insert(V1.to_owned(), bad.clone());
        if !options {
            let said = doc.update_links(None).unwrap();
            let said: Vec<&str> = said.iter().map(String::as_str).collect();
            assert_named(&said[1..], None, &named(&doc, linked), &form);
        }

        // Inserted so.
        let (linked, _) = doc.insert_library_component(&part(V2), &with).unwrap();
        let said = doc.take_link_messages();
        let said: Vec<&str> = said.iter().map(String::as_str).collect();
        assert_named(&said, None, &named(&doc, linked), &form);
    }
}

/// A design file inserted linked, flat and with its components, whole and
/// with options, then shown by its envelope and in full.
#[test]
fn a_failed_body_is_named_when_a_design_is_inserted_and_shown_as_envelope() {
    for (joined, options) in [(false, false), (true, false), (true, true)] {
        let form = format!("joined {joined}, options {options}");
        let dir = unique_temp_dir("7200-insert");
        let (mut design, flange) = cover(joined);
        flange.fail(&mut design);
        let whys = [could_not_be_read(&design, flange)];
        save(&mut design, &dir.join(FILE));
        let mut doc = Document::new(MockKernel::default());
        let base = dir.to_string_lossy();
        let mut insert = json!({"cmd": "insert_component", "path": FILE, "base": base});
        if options {
            insert["parameters"] = json!({"W": "20 mm"});
        }
        let reply = command(&mut doc, insert);
        let said = |reply: &Value| -> Vec<String> {
            reply["link_messages"]
                .as_array()
                .unwrap_or_else(|| panic!("{form}: {reply}"))
                .iter()
                .map(|line| line.as_str().unwrap().to_owned())
                .collect()
        };
        let check = |reply: &Value| {
            let said = said(reply);
            let said: Vec<&str> = said.iter().map(String::as_str).collect();
            assert_named(&said, None, &whys, &form);
        };
        check(&reply);

        let mut show = json!({"cmd": "set_link_envelope", "base": base, "detail": 4,
                              "occurrence": reply["occurrence"]});
        check(&command(&mut doc, show.clone()));
        // With its components the design's bodies are still there: shown in
        // full, it is not read.
        if !joined {
            show["envelope"] = json!(false);
            show.as_object_mut().unwrap().remove("detail");
            check(&command(&mut doc, show));
        }
        remove_temp(&dir);
    }
}

/// A design file of two bodies, a block and a rib as long as the option
/// `Rib`, linked with options and no components: at 0 mm the rib cannot be
/// built. `Label` is kept per occurrence.
#[test]
fn a_body_that_fails_only_in_some_options_is_named_for_each_component_that_has_them() {
    let dir = unique_temp_dir("7202-options");
    let mut design = Document::new(MockKernel::default());
    for parameter in [
        json!({"cmd": "add_parameter", "name": "Rib", "expression": "5 mm", "published": true}),
        json!({"cmd": "add_parameter", "name": "Label", "expression": "'A'",
               "published": true, "per_occurrence": true}),
    ] {
        command(&mut design, parameter);
    }
    block(&mut design);
    let rib = command(
        &mut design,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "Rib", "width": 10, "height": 10, "operation": "new_body"}}),
    );
    let rib = design
        .feature(rib["uid"].as_str().unwrap().parse().unwrap())
        .unwrap()
        .name
        .clone();
    save(&mut design, &dir.join(FILE));

    let insert = |doc: &mut Document<MockKernel>, length: &str| -> Value {
        command(
            doc,
            json!({"cmd": "insert_component", "path": FILE, "base": dir.to_string_lossy(),
                   "parameters": {"Rib": length}}),
        )
    };
    let component =
        |answer: &Value| -> ComponentUid { answer["component"].as_str().unwrap().parse().unwrap() };
    // The answer names the rib for each of `components`, which have the
    // block alone, and nothing else.
    let check = |doc: &Document<MockKernel>, answer: &Value, components: &[ComponentUid]| {
        let said: Vec<&str> = answer["link_messages"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|line| line.as_str().unwrap())
            .collect();
        let named: Vec<String> = components
            .iter()
            .map(|c| {
                let name = doc.assembly().name(*c);
                format!("{name}: {rib} in bracket could not be built: ")
            })
            .collect();
        assert_named(&said, None, &named, &answer.to_string());
        for c in components {
            assert_eq!(doc.component_bodies(*c).len(), 1, "{answer}");
        }
    };

    // Inserted where it fails.
    let mut doc = Document::new(MockKernel::default());
    let failing = insert(&mut doc, "0 mm");
    check(&doc, &failing, &[component(&failing)]);

    // Two occurrences where it is built, the second with a label of its own.
    let mut doc = Document::new(MockKernel::default());
    let first = insert(&mut doc, "5 mm");
    let second = insert(&mut doc, "5 mm");
    let label = |text: &str| {
        json!({"cmd": "set_occurrence_parameters", "occurrence": second["occurrence"],
               "parameters": {"Label": text}})
    };
    let labelled = command(&mut doc, label("'B'"));
    let (first, variant) = (component(&first), component(&labelled));
    assert_ne!(first, variant, "{labelled}");
    for answer in [&second, &labelled] {
        check(&doc, answer, &[]);
    }
    assert_eq!(doc.component_bodies(first).len(), 2);

    // Edit Options reaches both, and both lose the rib.
    let changed = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": first.to_string(),
               "parameters": {"Rib": "0 mm"}}),
    );
    check(&doc, &changed, &[first, variant]);

    // The second takes the first's label: placed as the first, without the
    // rib as well.
    let joined = command(&mut doc, label("'A'"));
    assert_eq!(joined["reused"], json!(true), "{joined}");
    check(&doc, &joined, &[first]);
    remove_temp(&dir);
}
