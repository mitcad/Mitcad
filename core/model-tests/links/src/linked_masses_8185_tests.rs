// SPDX-License-Identifier: MIT
//! The manual masses of linked designs (mitcad#8185, GitHub #2184) with the
//! mock kernel, whose bodies are as large as their boxes.
//!
//! - The reported case: a part calculated at 1 kg with a manual mass of 2 kg
//!   is linked twice in a subassembly, and that in a design. Each placement
//!   weighs 2 kg there, also in the design opened again, in its parts list
//!   and its property sets; one entered on a placement there goes before it
//!   until it is restored; a changed one and one taken away come with
//!   Update Link.
//! - Every way to link a design brings its overrides, of a body, of a
//!   component inside two others and of an occurrence, each once, with the
//!   given centers and moments turned as the design places them.
//! - A design saved before its links kept them takes them once.
//! - A linked part converted to features keeps them, and so does a copy of
//!   it that has no link.
//! - Given centers follow the options of a part that place its components.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::transform::Transform;
use mitcad_model::{
    BomView, Document, FileFormat, InsertOptions, LibraryChange, LibraryPart, LinkPartsInput,
    SaveComponentOptions, ValueInput,
};
use mitcad_model_api::DocumentApi;

use super::skeleton_parameters_6566_tests::set;

const V1: &str = "1111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222";

/// A kernel that measures, and gives a linked body the size it has in its
/// design.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.physical.set(true);
    kernel.measures.set(true);
    kernel.data_holds_bounds.set(true);
    kernel
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A block at the origin of the active component.
fn block(doc: &mut Document<MockKernel>, size: [f64; 3]) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0; 2], &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    let made = doc
        .add_feature(&extrude(sketch, &[&region], size[2], "new_body", &[]), None)
        .unwrap();
    BodyUid::new(made.uid, 0)
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), kernel()).unwrap();
    opened.recompute();
    opened
}

/// Thousandths of a number of an answer; 0 where it has none.
fn thousandths(value: &Value) -> i64 {
    (value.as_f64().unwrap_or(0.0) * 1000.0).round() as i64
}

/// The reported part: 100 × 100 × 100 mm of 1 g/cm³ in the design's one
/// component, whose manual mass is `mass`.
fn save_part(dir: &Path, mass: Option<f64>) {
    let mut doc = Document::new(kernel());
    doc.create_component(Some("Part"), Transform::IDENTITY, true)
        .unwrap();
    let body = block(&mut doc, [100.0; 3]);
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "test_water", "name": "Test water", "density": 1.0}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": body, "material": "test_water"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    if let Some(mass) = mass {
        command(
            &mut doc,
            json!({"cmd": "override_mass_properties", "component": "Part", "mass": mass}),
        );
        let grams = thousandths(&json!(mass));
        assert_eq!(weights(&doc), (vec![grams], grams));
    }
    doc.save_file(&dir.join("part.mitcad"), FileFormat::Single)
        .unwrap();
}

/// What each placed body weighs as a part, and the design's total, in
/// grams.
fn weights(doc: &Document<MockKernel>) -> (Vec<i64>, i64) {
    let answer = query(doc, json!({"query": "properties"}));
    let mut each: Vec<i64> = answer["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|body| match body["covered_by"].as_u64() {
            Some(at) => {
                let group = &answer["overrides"][usize::try_from(at).unwrap()];
                assert_eq!(group["bodies"], 1, "{answer}");
                thousandths(&group["mass"])
            }
            None => thousandths(&body["mass"]),
        })
        .collect();
    each.sort_unstable();
    (each, thousandths(&answer["total"]["mass"]))
}

/// The mass that the property sets of a component show.
fn shown_mass(doc: &Document<MockKernel>, component: ComponentUid) -> i64 {
    let answer = query(
        doc,
        json!({"query": "property_sets", "component": component.to_string(), "computed": true}),
    );
    let sets = answer["levels"][0]["sets"].as_array().unwrap();
    let mass = sets
        .iter()
        .filter(|set| set["name"] == "Computed")
        .flat_map(|set| set["properties"].as_array().unwrap())
        .find(|p| p["key"] == "Mass")
        .unwrap_or_else(|| panic!("{answer}"));
    thousandths(&mass["value"])
}

#[test]
fn a_parts_manual_mass_counts_at_every_placement_and_follows_its_design() {
    let dir = mitcad_model::testing::unique_temp_dir("linked-masses");
    let from_dir = InsertOptions {
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    save_part(&dir, Some(2.0));
    let mut sub = Document::new(kernel());
    let (_, placed) = sub.insert_component("part.mitcad", &from_dir).unwrap();
    command(
        &mut sub,
        json!({"cmd": "copy_occurrence", "occurrence": placed.to_string(),
               "transform": {"translation": [200, 0, 0]}}),
    );
    assert_eq!(weights(&sub), (vec![2000, 2000], 4000));
    let sub_file = dir.join("sub.mitcad");
    sub.save_file(&sub_file, FileFormat::Single).unwrap();

    let mut main = Document::new(kernel());
    main.insert_component("sub.mitcad", &from_dir).unwrap();
    for doc in [&main, &reopened(&main)] {
        assert_eq!(weights(doc), (vec![2000, 2000], 4000));
        let marker = query(doc, json!({"query": "center_of_mass"}));
        assert_eq!(thousandths(&marker["mass"]), 4000, "{marker}");
        let list = doc.bom_view(BomView::Structured);
        assert_eq!(thousandths(&json!(list.mass)), 4000, "{list:?}");
        assert_eq!(shown_mass(doc, doc.instances()[0].component), 2000);
    }

    // Weighed otherwise at one placement here.
    let path: Vec<String> = main.instances()[1]
        .path
        .iter()
        .map(ToString::to_string)
        .collect();
    let one = path.join("/");
    command(
        &mut main,
        json!({"cmd": "override_mass_properties", "occurrence": one, "mass": 3}),
    );
    let mut main = reopened(&main);
    assert_eq!(weights(&main), (vec![2000, 3000], 5000));

    // The part's design changes, and the subassembly takes it.
    let follow = |main: &mut Document<MockKernel>, mass: Option<f64>| {
        save_part(&dir, mass);
        let text = std::fs::read_to_string(&sub_file).unwrap();
        let mut sub = Document::from_json_at(&text, &sub_file, kernel()).unwrap();
        sub.update_links(Some(&dir)).unwrap();
        sub.recompute();
        sub.save_file(&sub_file, FileFormat::Single).unwrap();
        main.update_links(Some(&dir)).unwrap();
    };
    follow(&mut main, Some(2.5));
    assert_eq!(weights(&main), (vec![2500, 3000], 5500));
    command(
        &mut main,
        json!({"cmd": "restore_mass_properties", "occurrence": one}),
    );
    assert_eq!(weights(&main), (vec![2500, 2500], 5000));
    follow(&mut main, None);
    assert_eq!(weights(&main), (vec![1000, 1000], 2000));
    mitcad_model::testing::remove_temp(&dir);
}

/// A quarter-turn about `axis`, with a move.
fn quarter(axis: [f64; 3]) -> Transform {
    let mut turn = Transform::rotation([0.0; 3], axis, std::f64::consts::FRAC_PI_2).unwrap();
    turn.translation = [50.0, 7.0, 100.0];
    turn
}

const ABOUT_X: [f64; 3] = [1.0, 0.0, 0.0];
const ABOUT_Z: [f64; 3] = [0.0, 0.0, 1.0];

/// The mass of the component Board in kg, and once its design has changed.
const BOARD: f64 = 2.0;
const CHANGED: f64 = 2.5;

/// The designs linked. No body has a material.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    /// Two blocks in Board, turned in Frame, which is turned in the root,
    /// beside a block of the root with a mass of its own and Foot, whose
    /// occurrence has one until the design changes.
    Nested,
    /// The same with Frame held to Foot by a joint: a library part of it
    /// keeps its components.
    Joined,
    /// The same with a mesh body in Foot.
    Scan,
    /// The blocks in the design's one component, turned in its root.
    Single,
    /// A block in Board, three times along x, ten times Depth apart.
    Row,
}

/// Gives `target` a mass with a center and moments of its own.
fn weigh(doc: &mut Document<MockKernel>, target: (&str, String), mass: f64) {
    let mut asked = json!({"cmd": "override_mass_properties", "mass": mass, "center": [1, 2, 3],
                           "inertia": {"ixx": 3, "iyy": 4, "izz": 5}});
    asked[target.0] = json!(target.1);
    command(doc, asked);
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Self::Nested => "nested",
            Self::Joined => "joined",
            Self::Scan => "scan",
            Self::Single => "single",
            Self::Row => "row",
        }
    }

    fn design(self, board: f64) -> Document<MockKernel> {
        if self == Self::Single {
            let mut doc = Document::new_design(kernel());
            block(&mut doc, [40.0, 10.0, 5.0]);
            block(&mut doc, [10.0, 10.0, 30.0]);
            let only = doc
                .assembly()
                .children(ComponentUid::ROOT)
                .next()
                .unwrap()
                .clone();
            doc.set_occurrence_transform(only.uid, quarter(ABOUT_X), false)
                .unwrap();
            weigh(&mut doc, ("component", only.component.to_string()), board);
            return doc;
        }
        let mut doc = Document::new(kernel());
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
        );
        if self == Self::Row {
            let (_, placed) = doc
                .create_component(Some("Board"), Transform::IDENTITY, true)
                .unwrap();
            block(&mut doc, [10.0; 3]);
            doc.activate_component(ComponentUid::ROOT).unwrap();
            command(
                &mut doc,
                json!({"cmd": "add_feature", "def": {"type": "rectangular_pattern",
                       "objects": {"type": "components", "occurrences": [placed.to_string()]},
                       "direction1": {"axis": "x", "quantity": 3, "distance": "Depth * 10"},
                       "distance_type": "spacing"}}),
            );
            weigh(&mut doc, ("component", "Board".to_owned()), board);
            return doc;
        }
        let plain = block(&mut doc, [10.0; 3]);
        doc.create_component(Some("Frame"), quarter(ABOUT_X), true)
            .unwrap();
        doc.create_component(Some("Board"), quarter(ABOUT_Z), true)
            .unwrap();
        block(&mut doc, [40.0, 10.0, 5.0]);
        block(&mut doc, [10.0, 10.0, 30.0]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        doc.create_component(Some("Foot"), quarter(ABOUT_Z), true)
            .unwrap();
        if self == Self::Scan {
            let mut shape = MockShape::imported("mesh triangles", 4);
            shape.bounds = Some(BoundingBox {
                min: [0.0; 3],
                max: [20.0; 3],
            });
            doc.add_base_feature(BaseInput::new(vec![ImportBody {
                name: Some("Scan".to_owned()),
                color: None,
                shape,
                face_colors: Vec::new(),
            }]))
            .unwrap();
        } else {
            block(&mut doc, [20.0; 3]);
        }
        doc.activate_component(ComponentUid::ROOT).unwrap();
        if self == Self::Joined {
            command(
                &mut doc,
                json!({"cmd": "add_as_built_joint", "kind": "rigid", "a": "Frame:1", "b": "Foot:1"}),
            );
        }
        weigh(&mut doc, ("body", plain.to_string()), 0.5);
        weigh(&mut doc, ("component", "Board".to_owned()), board);
        if board == BOARD {
            weigh(&mut doc, ("occurrence", "Foot:1".to_owned()), 0.7);
        }
        doc
    }
}

/// A library of the designs, by their names, changed at v1.1.0.
struct Library;

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let (rev, label, board) = match request.rev.as_str() {
            "v1.1.0" | V2 => (V2, "v1.1.0", CHANGED),
            _ => (V1, "v1.0.0", BOARD),
        };
        let source = [Source::Nested, Source::Joined, Source::Scan, Source::Row]
            .into_iter()
            .find(|source| source.name() == request.component)
            .ok_or("no such part")?;
        Ok(LibrarySource {
            text: source.design(board).to_json(),
            store: MemoryStore::new(),
            rev: rev.to_owned(),
            label: label.to_owned(),
            library: "test-boards".to_owned(),
            url: "https://example.org/boards.git".to_owned(),
            library_name: "Test boards".to_owned(),
            component: request.component.clone(),
            authors: vec!["Board makers".to_owned()],
            path: format!("boards/{}.mitcad", request.component),
            name: "Boards".to_owned(),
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

/// A way to link a design.
#[derive(Debug, Clone, Copy)]
struct Way {
    source: Source,
    library: bool,
    options: bool,
    chosen: bool,
}

/// The ways, each with whether it is from a library, with options and of
/// the component Board alone.
fn ways() -> [Way; 9] {
    [
        (Source::Nested, false, false, false),
        (Source::Nested, false, false, true),
        (Source::Nested, false, true, false),
        (Source::Single, false, false, false),
        (Source::Nested, true, false, false),
        (Source::Nested, true, true, false),
        (Source::Joined, true, false, false),
        (Source::Joined, true, true, false),
        (Source::Scan, true, false, false),
    ]
    .map(|(source, library, options, chosen)| Way {
        source,
        library,
        options,
        chosen,
    })
}

impl Way {
    fn file(&self) -> String {
        format!("{}.mitcad", self.source.name())
    }

    fn save_source(&self, dir: &Path, board: f64) {
        let file = dir.join(self.file());
        std::fs::write(file, self.source.design(board).to_json()).unwrap();
    }

    /// Linked into a new design, a quarter-turn about z.
    fn linked(&self, dir: &Path) -> (Document<MockKernel>, ComponentUid) {
        let mut doc = Document::new(kernel());
        doc.set_link_resolver(Some(Arc::new(Library)));
        let options = InsertOptions {
            transform: quarter(ABOUT_Z),
            base: (!self.library).then(|| dir.to_path_buf()),
            parameters: self.options.then(|| {
                BTreeMap::from([("Depth".to_owned(), ValueInput::Name("8 mm".to_owned()))])
            }),
            parts: self.chosen.then(|| LinkPartsInput {
                occurrences: vec!["Frame:1/Board:1".to_owned()],
                bodies: Vec::new(),
            }),
            ..InsertOptions::default()
        };
        let (component, _) = if self.library {
            let part = LibraryPart {
                library: "test-boards".to_owned(),
                url: "https://example.org/boards.git".to_owned(),
                rev: "v1.0.0".to_owned(),
                component: self.source.name().to_owned(),
                config: None,
                standard: String::new(),
                part: None,
            };
            doc.insert_library_component(&part, &options).unwrap()
        } else {
            doc.insert_component(&self.file(), &options).unwrap()
        };
        (doc, component)
    }

    /// What the linked design weighs in its own file, turned as it is
    /// placed.
    fn expected(&self, board: f64) -> Vec<Vec<i64>> {
        let mut parts = weighed(&self.source.design(board), &quarter(ABOUT_Z));
        if self.chosen {
            parts.retain(|part| part[0] == thousandths(&json!(board)));
        }
        parts
    }
}

/// Everything that weighs something in the design, as `turn` turns it: its
/// mass, its center and its moments in thousandths, in their order. The
/// total counts each once.
fn weighed(doc: &Document<MockKernel>, turn: &Transform) -> Vec<Vec<i64>> {
    let answer = query(doc, json!({"query": "properties"}));
    let bodies = answer["bodies"].as_array().unwrap().iter();
    let own = bodies.filter(|b| b.get("covered_by").is_none() && b.get("mass").is_some());
    let groups = answer["overrides"].as_array().into_iter().flatten();
    let point = |value: &Value| -> [f64; 3] {
        std::array::from_fn(|i| value[i].as_f64().unwrap_or_else(|| panic!("{answer}")))
    };
    let mut total = 0;
    let mut parts: Vec<Vec<i64>> = groups
        .chain(own)
        .map(|part| {
            let mass = thousandths(&part["mass"]);
            total += mass;
            let center = turn.apply_point(point(&part["center_of_mass"]));
            // R I Rᵀ, a symmetric tensor: its rows turned, then its columns.
            let rows: [[f64; 3]; 3] =
                std::array::from_fn(|i| turn.apply_vector(point(&part["inertia"][i])));
            let turned: [[f64; 3]; 3] =
                std::array::from_fn(|j| turn.apply_vector(std::array::from_fn(|i| rows[i][j])));
            let numbers = center.into_iter().chain(turned.into_iter().flatten());
            std::iter::once(mass)
                .chain(numbers.map(|n| (n * 1000.0).round() as i64))
                .collect()
        })
        .collect();
    parts.sort();
    let shown = &answer["total"];
    let counted = shown.get("mass").or_else(|| shown.get("known_mass"));
    assert_eq!(counted.map_or(0, thousandths), total, "{answer}");
    parts
}

#[test]
fn every_way_to_link_a_design_brings_its_manual_masses_once_each() {
    for way in ways() {
        let dir = mitcad_model::testing::unique_temp_dir("linked-masses-ways");
        way.save_source(&dir, BOARD);
        let (doc, component) = way.linked(&dir);
        let parts = way.expected(BOARD);
        let here = |doc: &Document<MockKernel>| weighed(doc, &Transform::IDENTITY);
        assert_eq!(here(&doc), parts, "{way:?}");
        let mut doc = reopened(&doc);
        assert_eq!(here(&doc), parts, "{way:?} opened again");

        // One another, and one gone.
        doc.set_link_resolver(Some(Arc::new(Library)));
        way.save_source(&dir, CHANGED);
        if way.library {
            doc.update_library_parts(&[LibraryChange {
                component,
                rev: Some("v1.1.0".to_owned()),
                config: None,
            }])
            .unwrap();
        } else {
            doc.update_link(Some(component), Some(&dir)).unwrap();
        }
        assert_eq!(here(&doc), way.expected(CHANGED), "{way:?} changed");
        mitcad_model::testing::remove_temp(&dir);
    }
}

#[test]
fn a_design_saved_before_its_links_kept_manual_masses_takes_them_once() {
    for way in ways() {
        let dir = mitcad_model::testing::unique_temp_dir("linked-masses-old");
        way.save_source(&dir, BOARD);
        let (doc, _) = way.linked(&dir);
        let mut state = doc.state().clone();
        for component in &mut state.assembly.components {
            if let Some(link) = component.link.as_mut() {
                link.masses.clear();
            }
        }
        let mut old = Document::from_state(kernel(), state);
        old.set_link_resolver(Some(Arc::new(Library)));
        old.recompute();
        let here = |doc: &Document<MockKernel>| weighed(doc, &Transform::IDENTITY);
        assert!(here(&old).is_empty(), "{way:?}");

        let messages = old.update_links(Some(&dir)).unwrap();
        assert_eq!(messages.len(), 1, "{way:?}: {messages:?}");
        assert_eq!(here(&old), way.expected(BOARD), "{way:?}");
        let messages = old.update_links(Some(&dir)).unwrap();
        assert_eq!(messages, Vec::<String>::new(), "{way:?}");
        mitcad_model::testing::remove_temp(&dir);
    }
}

/// A copy has no link to look a mass up through (W-995): Paste New of a
/// linked part, a design that links it inserted as a copy, and an assembly
/// around it made unique weigh what they did.
#[test]
fn a_copy_of_a_linked_part_keeps_its_manual_mass() {
    let dir = mitcad_model::testing::unique_temp_dir("linked-masses-copied");
    let from_dir = |link: bool| InsertOptions {
        link,
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    save_part(&dir, Some(2.0));
    let mut sub = Document::new(kernel());
    let (part, placed) = sub
        .insert_component("part.mitcad", &from_dir(true))
        .unwrap();
    command(
        &mut sub,
        json!({"cmd": "copy_occurrence", "occurrence": placed.to_string(),
               "transform": {"translation": [200, 0, 0]}}),
    );
    sub.save_file(&dir.join("sub.mitcad"), FileFormat::Single)
        .unwrap();

    let mut main = Document::new(kernel());
    main.insert_component("sub.mitcad", &from_dir(false))
        .unwrap();
    assert_eq!(main.take_link_messages(), Vec::<String>::new());
    for doc in [&main, &reopened(&main)] {
        assert_eq!(weights(doc), (vec![2000, 2000], 4000));
    }

    sub.paste_new(placed, None).unwrap();
    assert_eq!(sub.take_link_messages(), Vec::<String>::new());
    assert_eq!(weights(&sub), (vec![2000, 2000, 2000], 6000));
    // The value entered here goes before the design's.
    command(
        &mut sub,
        json!({"cmd": "override_mass_properties", "component": part.to_string(), "mass": 3}),
    );
    sub.paste_new(placed, None).unwrap();
    assert_eq!(weights(&sub), (vec![2000, 3000, 3000, 3000], 11000));

    let mut kit = Document::new(kernel());
    let (_, first) = kit
        .create_component(Some("Kit"), Transform::IDENTITY, true)
        .unwrap();
    kit.insert_component("part.mitcad", &from_dir(true))
        .unwrap();
    kit.activate_component(ComponentUid::ROOT).unwrap();
    let second = kit.copy_occurrence(first, None).unwrap();
    kit.make_unique(second).unwrap();
    assert_eq!(weights(&kit), (vec![2000, 2000], 4000));
    // Only the copy's is the design's own: the linked one still follows.
    assert_eq!(kit.mass_overrides().len(), 1);
    mitcad_model::testing::remove_temp(&dir);
}

/// Every way to link a design, then each way to copy the linked component
/// into one without the link. The mass of Board stands for two of the four
/// bodies of a library part without components: the copy cannot keep it, and
/// says so.
#[test]
fn a_copy_of_a_design_linked_in_any_way_keeps_its_manual_masses() {
    for way in ways() {
        let dir = mitcad_model::testing::unique_temp_dir("linked-masses-copies");
        way.save_source(&dir, BOARD);
        let (mut doc, component) = way.linked(&dir);
        let flat = way.library && way.source != Source::Joined;
        let mut parts = way.expected(BOARD);
        if flat {
            parts.retain(|part| part[0] != thousandths(&json!(BOARD)));
        }
        let kept = |doc: &mut Document<MockKernel>, how: &str| {
            let said = doc.take_link_messages();
            assert_eq!(said.len(), usize::from(flat), "{way:?} {how}: {said:?}");
            assert_eq!(weighed(doc, &Transform::IDENTITY), parts, "{way:?} {how}");
        };
        doc.take_link_messages();

        let file = dir.join("holder.mitcad");
        std::fs::write(&file, doc.to_json()).unwrap();
        let mut other = Document::new(kernel());
        other.set_link_resolver(Some(Arc::new(Library)));
        let copied = InsertOptions {
            link: false,
            base: Some(dir.clone()),
            ..InsertOptions::default()
        };
        other.insert_component("holder.mitcad", &copied).unwrap();
        kept(&mut other, "inserted as a copy");

        let placed = doc.assembly().occurrences_of(component).next().unwrap().uid;
        let taken = doc.copy_components(&[vec![placed]]).unwrap();
        let mut other = Document::new(kernel());
        other.set_link_resolver(Some(Arc::new(Library)));
        other.paste_components(&taken).unwrap();
        kept(&mut other, "copied into another design");

        // The components in it are shared until the linked one goes.
        doc.paste_new(placed, None).unwrap();
        doc.delete_occurrence(placed).unwrap();
        kept(&mut doc, "Paste New");
        mitcad_model::testing::remove_temp(&dir);
    }
}

/// A component of a linked design saved as a design leaves the link that
/// gives what is in it its mass.
#[test]
fn a_component_of_a_linked_design_saved_as_a_design_keeps_the_masses_in_it() {
    let dir = mitcad_model::testing::unique_temp_dir("linked-masses-saved");
    let way = ways()[0];
    way.save_source(&dir, BOARD);
    let (mut doc, _) = way.linked(&dir);
    let frame = doc
        .assembly()
        .components
        .iter()
        .find(|c| c.name == "Frame")
        .unwrap()
        .uid;
    let file = dir.join("frame.mitcad");
    doc.save_component_as_design(frame, &file, &SaveComponentOptions::default())
        .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let mut saved = Document::from_json_at(&text, &file, kernel()).unwrap();
    saved.recompute();
    assert_eq!(weighed(&saved, &Transform::IDENTITY)[0][0], 2000);
    mitcad_model::testing::remove_temp(&dir);
}

/// Convert to Features makes a linked part's bodies the design's own: each
/// weighs what it weighed, by its design or by a value entered here.
#[test]
fn a_part_converted_to_features_keeps_its_manual_mass() {
    let dir = mitcad_model::testing::unique_temp_dir("linked-masses-converted");
    let mut source = Document::new(kernel());
    command(
        &mut source,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
    );
    let body = block(&mut source, [40.0, 10.0, 5.0]);
    weigh(&mut source, ("body", body.to_string()), 0.5);
    source
        .save_file(&dir.join("plate.mitcad"), FileFormat::Single)
        .unwrap();
    for here in [None, Some(0.9)] {
        let mut doc = Document::new(kernel());
        let options = InsertOptions {
            base: Some(dir.clone()),
            parameters: Some(BTreeMap::from([(
                "Depth".to_owned(),
                ValueInput::Name("8 mm".to_owned()),
            )])),
            ..InsertOptions::default()
        };
        let (component, _) = doc.insert_component("plate.mitcad", &options).unwrap();
        if let Some(mass) = here {
            let linked = doc.instances()[0].body.to_string();
            weigh(&mut doc, ("body", linked), mass);
        }
        let before = weighed(&doc, &Transform::IDENTITY);
        assert_eq!(before[0][0], here.map_or(500, |_| 900));
        command(
            &mut doc,
            json!({"cmd": "convert_derived_part", "component": component.to_string()}),
        );
        assert_eq!(weighed(&doc, &Transform::IDENTITY), before, "{here:?}");
    }
    mitcad_model::testing::remove_temp(&dir);
}

/// A library part with options whose component is repeated along x at a
/// spacing its option Depth gives: the given centers of the component's mass
/// are where its placements are, in the values it is inserted with and in
/// others.
#[test]
fn given_centers_follow_the_options_that_place_their_components() {
    let way = Way {
        source: Source::Row,
        library: true,
        options: true,
        chosen: false,
    };
    let (mut doc, component) = way.linked(Path::new(""));
    for depth in ["8 mm", "20 mm"] {
        command(
            &mut doc,
            json!({"cmd": "set_component_parameters", "component": component.to_string(),
                   "parameters": {"Depth": depth}}),
        );
        let mut source = Source::Row.design(BOARD);
        set(&mut source, "Depth", depth);
        let parts = weighed(&source, &quarter(ABOUT_Z));
        assert_eq!(parts.len(), 3, "{parts:?}");
        assert_eq!(weighed(&doc, &Transform::IDENTITY), parts, "{depth}");
    }
}
