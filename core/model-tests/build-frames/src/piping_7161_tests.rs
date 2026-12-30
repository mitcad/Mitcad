// SPDX-License-Identifier: MIT
//! Piping (mitcad#7161) with the mock kernel: a library in memory of press
//! pipes, elbows and tees, welded pipes, flanges, a gasket, bolts and nuts.
//! The end of a component (`mount.port`) is read, evaluated by row, copied
//! with its component and saved; only components whose end fits are offered
//! at an end; a line's components stand where the lengths and depths put
//! them; the angle starts on the component's axes and goes in whole bolt
//! holes between flanges; a pipe runs to an end or a face and follows it;
//! an edit keeps what is joined and names what no longer fits; a flange
//! brings its other half, the gasket and the bolts, in one undo step; a weld
//! seam joins two copies of one component and follows the edits of the root
//! gap, the wall and the shape (mitcad#7511).

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::fasteners::Fastener;
use mitcad_model::file::{MemoryStore, load_state};
use mitcad_model::library::{
    InstalledComponent, InstalledLibrary, LibraryRequest, LibrarySource, LinkResolver,
};
use mitcad_model::modeled_threads::DesignThreads;
use mitcad_model::piping_parts::{PipeCut, PipingBlock, PipingPart, design_ends, part_sizes};
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::{V1, command, query};

pub(crate) const ID: &str = "test-pipes";
pub(crate) const URL: &str = "https://example.org/pipes.git";
const EPS: f64 = 1e-6;

pub(crate) fn run(doc: &mut Document<MockKernel>, step: Value) -> Value {
    command(doc, step.clone()).unwrap_or_else(|e| panic!("{step}: {e}"))
}

fn refused(doc: &mut Document<MockKernel>, step: Value) -> String {
    command(doc, step.clone()).expect_err(&step.to_string())
}

// --- The library -----------------------------------------------------------

/// A design: its parameters (a text in quotes), a block and what is given
/// after it, and its table.
pub(crate) fn made(parameters: &[(&str, &str)], more: Vec<Value>, table: Value) -> String {
    made_high(parameters, json!(10), more, table)
}

/// [`made`] with a block of another height.
fn made_high(parameters: &[(&str, &str)], height: Value, more: Vec<Value>, table: Value) -> String {
    let steps = parameters.iter().map(|(name, expression)| {
        let mut step = json!({"cmd": "add_parameter", "name": name, "expression": expression});
        if expression.starts_with('\'') {
            step["unit"] = json!("Text");
        }
        step
    });
    made_of_high(steps.collect(), height, more, table)
}

/// As [`made`], its parameters as the commands that add them.
pub(crate) fn made_of(parameters: Vec<Value>, more: Vec<Value>, table: Value) -> String {
    made_of_high(parameters, json!(10), more, table)
}

fn made_of_high(parameters: Vec<Value>, height: Value, more: Vec<Value>, table: Value) -> String {
    let mut doc = Document::new(MockKernel::default());
    for step in parameters {
        run(&mut doc, step);
    }
    let block = json!({"type": "box", "plane": "xy", "corner": [-5, -5], "length": 10,
                       "width": 10, "height": height, "operation": "new_body"});
    for def in [block].into_iter().chain(more) {
        run(&mut doc, json!({"cmd": "add_feature", "def": def}));
    }
    if !table.is_null() {
        run(
            &mut doc,
            json!({"cmd": "set_configurations", "configurations": table}),
        );
    }
    doc.to_json()
}

/// An end: a mount frame `offset` from the origin along `normal`.
pub(crate) fn end(
    name: &str,
    kind: &str,
    normal: [f64; 3],
    x: [f64; 3],
    offset: Value,
    port: Value,
) -> Value {
    json!({"type": "joint_origin",
        "geometry": {"origin": [0, 0, 0], "normal": normal, "x_axis": x}, "offset": offset,
        "mount": {"name": name, "kind": kind, "port": port}})
}

pub(crate) const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
pub(crate) const UP: [f64; 3] = [0.0, 0.0, 1.0];
pub(crate) const ALONG: [f64; 3] = [1.0, 0.0, 0.0];

/// The rows of the press components: the pipe's diameter, how deep it goes
/// in and how far a fitting's rims are from its centre.
pub(crate) fn sizes(columns: &[&str], open: bool) -> Value {
    let rows: Vec<Value> = [("22", 22, 21, 37), ("28", 28, 23, 42)]
        .iter()
        .map(|(size, d, depth, reach)| {
            let mut values = json!({"Size": format!("'{size}'")});
            for (name, value) in [("D", d), ("Depth", depth), ("Reach", reach)] {
                if columns.contains(&name) {
                    values[name] = json!(format!("{value} mm"));
                }
            }
            json!({"name": size, "values": values})
        })
        .collect();
    let mut table = json!({"options": ["Size"], "closed": true, "parameters": columns,
                           "rows": rows});
    if open {
        table["options"] = json!(["Size", "L"]);
        table["open"] = json!(["L"]);
    }
    table
}

pub(crate) fn press_pipe() -> String {
    let port = json!({"joint": "press", "side": "outside", "size": "Size", "diameter": "D"});
    made(
        &[("Size", "'22'"), ("D", "22 mm"), ("L", "500 mm")],
        vec![
            end("end_a", "shaft", DOWN, ALONG, json!(0), port.clone()),
            end("end_b", "shaft", UP, ALONG, json!("L"), port),
        ],
        sizes(&["D"], true),
    )
}

/// A fitting with a socket per end.
fn press_fitting(ends: &[(&str, [f64; 3], [f64; 3])]) -> String {
    let port = json!({"joint": "press", "side": "inside", "size": "Size", "diameter": "D",
                      "depth": "Depth"});
    made(
        &[
            ("Size", "'22'"),
            ("D", "22 mm"),
            ("Depth", "21 mm"),
            ("Reach", "37 mm"),
        ],
        ends.iter()
            .map(|(name, normal, x)| end(name, "hole", *normal, *x, json!("Reach"), port.clone()))
            .collect(),
        sizes(&["D", "Depth", "Reach"], false),
    )
}

pub(crate) fn weld_port() -> Value {
    json!({"joint": "butt_weld", "size": "DN 50", "diameter": 60.3, "wall": 2.9, "gap": 2})
}

fn flange_port() -> Value {
    json!({"joint": "flange", "size": "DN 50", "class": "PN 16", "standard": "EN 1092-1",
           "gap": 2, "bolts": {"count": 4, "circle": 125, "size": "M16", "thickness": 18}})
}

pub(crate) fn seat(kind: &str, normal: [f64; 3]) -> Value {
    json!({"type": "joint_origin", "geometry": {"origin": [0, 0, 0], "normal": normal,
           "x_axis": ALONG}, "mount": {"name": "seat", "kind": kind}})
}

pub(crate) struct Component {
    name: &'static str,
    text: String,
    piping: Option<Value>,
    standard: &'static str,
}

impl Component {
    pub(crate) fn piping(name: &'static str, text: String, block: Value) -> Self {
        Self {
            name,
            text,
            piping: Some(block),
            standard: "",
        }
    }

    /// A bolt, a nut or a washer, by its standard.
    pub(crate) fn fastener(name: &'static str, text: String, standard: &'static str) -> Self {
        Self {
            name,
            text,
            piping: None,
            standard,
        }
    }
}

/// The library: its components by their ids.
pub(crate) struct Pipes {
    components: BTreeMap<&'static str, Component>,
    parts: Arc<Vec<PipingPart>>,
}

impl Pipes {
    fn new() -> Arc<Self> {
        let press = |name: &str, side: &str| json!({"name": name, "joint": "press", "side": side});
        let bare = |name: &str, joint: &str| json!({"name": name, "joint": joint});
        let steel = "Steel";
        let stainless = "Stainless steel";
        let length = json!({"parameter": "L", "min": "30 mm", "max": "6 m"});
        let free_length = json!({"options": ["L"]});
        let piping = Component::piping;
        let bolts: Vec<Value> = [50, 55, 60]
            .iter()
            .map(|l| {
                json!({"name": format!("M16x{l}"),
                       "values": {"Size": format!("'M16x{l}'"), "Length": format!("{l} mm")}})
            })
            .collect();
        let components = BTreeMap::from([
            (
                "pipe",
                piping(
                    "Press pipe",
                    press_pipe(),
                    json!({"shape": "pipe", "material": stainless, "length": length.clone(),
                           "ends": [press("end_a", "outside"), press("end_b", "outside")]}),
                ),
            ),
            (
                "elbow",
                piping(
                    "Press elbow",
                    press_fitting(&[("end_a", DOWN, ALONG), ("end_b", ALONG, UP)]),
                    json!({"shape": "elbow_90", "material": stainless,
                           "ends": [press("end_a", "inside"), press("end_b", "inside")]}),
                ),
            ),
            (
                "tee",
                piping(
                    "Press tee",
                    press_fitting(&[
                        ("end_a", DOWN, ALONG),
                        ("end_b", UP, ALONG),
                        ("end_c", ALONG, UP),
                    ]),
                    json!({"shape": "tee", "material": stainless,
                           "ends": [press("end_a", "inside"), press("end_b", "inside"),
                                    press("end_c", "inside")]}),
                ),
            ),
            (
                "weld-pipe",
                piping(
                    "Welded pipe",
                    made(
                        &[("L", "500 mm")],
                        vec![
                            end("end_a", "face", DOWN, ALONG, json!(0), weld_port()),
                            end("end_b", "face", UP, ALONG, json!("L"), weld_port()),
                        ],
                        free_length,
                    ),
                    json!({"shape": "pipe", "material": steel, "length": length,
                           "ends": [bare("end_a", "butt_weld"), bare("end_b", "butt_weld")]}),
                ),
            ),
            (
                "flange",
                piping(
                    "Flange",
                    made(
                        &[],
                        vec![
                            end("end_a", "face", DOWN, ALONG, json!(45), weld_port()),
                            end("face", "face", UP, ALONG, json!(0), flange_port()),
                        ],
                        Value::Null,
                    ),
                    json!({"shape": "flange", "material": steel,
                           "ends": [bare("end_a", "butt_weld"), bare("face", "flange")]}),
                ),
            ),
            (
                "gasket",
                piping(
                    "Gasket",
                    made(
                        &[],
                        vec![
                            end("end_a", "face", DOWN, ALONG, json!(0), flange_port()),
                            end("end_b", "face", UP, ALONG, json!(2), flange_port()),
                        ],
                        Value::Null,
                    ),
                    json!({"shape": "gasket", "material": "Fibre",
                           "ends": [bare("end_a", "flange"), bare("end_b", "flange")]}),
                ),
            ),
            (
                "iso4017",
                Component::fastener(
                    "Hexagon head screw",
                    made(
                        &[("Size", "'M16x60'"), ("Length", "60 mm")],
                        vec![seat("shaft", DOWN)],
                        json!({"options": ["Size"], "closed": true, "parameters": ["Length"],
                               "rows": bolts}),
                    ),
                    "ISO 4017",
                ),
            ),
            (
                "iso4032",
                Component::fastener(
                    "Hexagon nut",
                    made(
                        &[("Size", "'M16'")],
                        vec![seat("hole", UP)],
                        json!({"options": ["Size"], "closed": true,
                               "rows": [{"name": "M16", "values": {"Size": "'M16'"}}]}),
                    ),
                    "ISO 4032",
                ),
            ),
        ]);
        Self::of(components)
    }

    /// A library of these components.
    pub(crate) fn of(components: BTreeMap<&'static str, Component>) -> Arc<Self> {
        let parts = components
            .iter()
            .filter_map(|(id, component)| {
                let block = PipingBlock::of(component.piping.as_ref()?).unwrap();
                assert_eq!(block.problems(), Vec::<String>::new(), "{id}");
                let (state, _) = load_state(&component.text).unwrap();
                let length = block.length.as_ref().map(|l| l.parameter.as_str());
                let ends = design_ends(&state, component.name, length).unwrap();
                Some(PipingPart {
                    library: ID.to_owned(),
                    library_name: "Test pipes".to_owned(),
                    url: URL.to_owned(),
                    rev: V1.to_owned(),
                    access: "everyone".to_owned(),
                    component: (*id).to_owned(),
                    name: component.name.to_owned(),
                    length: PipeCut::of(&block),
                    sizes: part_sizes(&block, ends, &|_, _| (Vec::new(), Vec::new())),
                    offered: None,
                    order: state.configurations.options.clone(),
                    threads: DesignThreads::offered(&state),
                })
            })
            .collect();
        Arc::new(Self {
            components,
            parts: Arc::new(parts),
        })
    }
}

impl LinkResolver for Pipes {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let component = self
            .components
            .get(request.component.as_str())
            .ok_or_else(|| format!("the library has no {}", request.component))?;
        Ok(LibrarySource {
            text: component.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: ID.to_owned(),
            url: URL.to_owned(),
            library_name: "Test pipes".to_owned(),
            component: request.component.clone(),
            authors: vec!["Pipe makers".to_owned()],
            path: format!("parts/{}.mitcad", request.component),
            name: component.name.to_owned(),
            standard: component.standard.to_owned(),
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

    fn installed_libraries(&self) -> Result<Vec<InstalledLibrary>, String> {
        let bolts = self
            .components
            .iter()
            .filter(|(_, component)| !component.standard.is_empty());
        Ok(vec![InstalledLibrary {
            id: ID.to_owned(),
            url: URL.to_owned(),
            rev: V1.to_owned(),
            components: bolts
                .map(|(id, component)| {
                    let (state, _) = load_state(&component.text).unwrap();
                    InstalledComponent {
                        id: (*id).to_owned(),
                        fastener: Fastener::of([component.standard], &state),
                        ..InstalledComponent::default()
                    }
                })
                .collect(),
            ..InstalledLibrary::default()
        }])
    }

    fn piping_parts(&self) -> Result<Vec<Arc<Vec<PipingPart>>>, String> {
        Ok(vec![self.parts.clone()])
    }

    fn library_piping(&self, request: &LibraryRequest) -> Option<Value> {
        self.components
            .get(request.component.as_str())?
            .piping
            .clone()
    }
}

// --- What the tests ask ----------------------------------------------------

pub(crate) fn design() -> Document<MockKernel> {
    design_with(Pipes::new())
}

/// A design with the library installed.
pub(crate) fn design_with(library: Arc<Pipes>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library));
    doc
}

pub(crate) fn at(occurrence: &Value, frame: &str) -> Value {
    json!({"occurrence": occurrence, "frame": frame})
}

/// Places the shape at an end of what an earlier answer is of.
pub(crate) fn on(
    doc: &mut Document<MockKernel>,
    shape: &str,
    placed: &Value,
    frame: &str,
    more: Value,
) -> Value {
    let mut step = json!({"cmd": "build_piping", "choice": {"shape": shape},
                          "at": at(&placed["occurrence"], frame)});
    for (key, value) in more.as_object().unwrap() {
        step[key] = value.clone();
    }
    run(doc, step)
}

/// A press pipe of a size and a length, from the origin up.
pub(crate) fn first_pipe(doc: &mut Document<MockKernel>, size: &str, length: f64) -> Value {
    run(
        doc,
        json!({"cmd": "build_piping", "length": length,
               "choice": {"material": "Stainless steel", "joint": "press", "shape": "pipe",
                          "size": size}}),
    )
}

fn ends(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "build_piping_ends"}))["ends"]
        .as_array()
        .unwrap()
        .clone()
}

pub(crate) fn end_of(doc: &Document<MockKernel>, placed: &Value, frame: &str) -> Value {
    ends(doc)
        .into_iter()
        .find(|end| end["occurrence"] == placed["occurrence"] && end["frame"] == frame)
        .unwrap()
}

fn vector(value: &Value) -> [f64; 3] {
    serde_json::from_value(value.clone()).unwrap()
}

#[track_caller]
fn stands(doc: &Document<MockKernel>, placed: &Value, frame: &str, origin: [f64; 3], z: [f64; 3]) {
    let end = end_of(doc, placed, frame);
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < EPS);
    assert!(
        near(vector(&end["at"]["origin"]), origin) && near(vector(&end["at"]["z_axis"]), z),
        "{frame}: {} is not at {origin:?} pointing {z:?}",
        end["at"]
    );
}

pub(crate) fn part(doc: &Document<MockKernel>, placed: &Value) -> Value {
    query(
        doc,
        json!({"query": "build_piping_part", "occurrence": placed["occurrence"]}),
    )
}

#[track_caller]
fn assert_near(value: &Value, expected: f64) {
    let number = value.as_f64().unwrap_or(f64::NAN);
    assert!((number - expected).abs() < EPS, "{value} is not {expected}");
}

// --- The tests -------------------------------------------------------------

#[test]
fn an_ends_port_is_read_by_row_copied_and_saved() {
    let mut doc = design();
    let small = first_pipe(&mut doc, "22", 500.0);
    let large = first_pipe(&mut doc, "28", 300.0);
    let port = |doc: &Document<MockKernel>, placed: &Value| {
        let frames = query(
            doc,
            json!({"query": "mount_frames", "occurrence": placed["occurrence"]}),
        );
        frames["frames"][1]["port"].clone()
    };
    for (placed, size, diameter) in [(&small, "22", 22.0), (&large, "28", 28.0)] {
        let port = port(&doc, placed);
        assert_eq!(port["joint"], "press", "{port}");
        assert_eq!(
            (&port["side"], &port["size"]),
            (&json!("outside"), &json!(size))
        );
        assert_near(&port["diameter"], diameter);
    }
    // Another place of the same component has its ends, both free.
    let copy = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": large["occurrence"]}),
    );
    let of_copy: Vec<Value> = ends(&doc)
        .into_iter()
        .filter(|end| end["occurrence"] == copy["occurrence"])
        .collect();
    assert_eq!(of_copy.len(), 2);
    assert!(
        of_copy
            .iter()
            .all(|end| end["free"] == true && end["size"] == "28" && end["shape"] == "pipe")
    );
    // Saved and opened, without the library.
    let before = ends(&doc);
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), text);
    assert_eq!(ends(&opened), before);
}

#[test]
fn a_port_that_cannot_be_is_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let port = json!({"joint": "press", "side": "inside", "size": "22", "diameter": 22});
    let wrong = end("end_a", "hole", UP, ALONG, json!(0), port);
    let why = refused(&mut doc, json!({"cmd": "add_feature", "def": wrong}));
    assert!(why.contains("a socket gives its insertion depth"), "{why}");
}

#[test]
fn a_lines_components_stand_where_the_lengths_put_them() {
    let mut doc = design();
    let pipe = first_pipe(&mut doc, "22", 500.0);
    assert_eq!(pipe["joint"], Value::Null);
    assert_eq!(pipe["next"], at(&pipe["occurrence"], "end_b"));
    let undo = doc.undo_depth();
    let elbow = on(&mut doc, "elbow_90", &pipe, "end_b", json!({}));
    assert_eq!(doc.undo_depth(), undo + 1, "one undo step");
    // 21 into the socket whose rim is 37 from the centre; 0 degrees is
    // along X on an upright line.
    stands(&doc, &elbow, "end_b", [37.0, 0.0, 516.0], ALONG);
    let second = on(&mut doc, "pipe", &elbow, "end_b", json!({"length": 300}));
    stands(&doc, &second, "end_b", [316.0, 0.0, 516.0], ALONG);
    // On a level line 0 degrees is up; the line goes on from a tee's run.
    let tee = on(&mut doc, "tee", &second, "end_b", json!({}));
    stands(&doc, &tee, "end_c", [332.0, 0.0, 553.0], UP);
    assert_eq!(tee["next"], at(&tee["occurrence"], "end_b"));
    // A depth of one's own, and an angle.
    let last = on(
        &mut doc,
        "elbow_90",
        &pipe,
        "end_a",
        json!({"depth": 10, "rotate": "90 deg"}),
    );
    let out = end_of(&doc, &last, "end_b");
    assert_near(&out["at"]["origin"][2], 10.0 - 37.0);
    assert_near(&json!(vector(&out["at"]["z_axis"])[1].abs()), 1.0);
    // What is joined is no longer free, and takes nothing more.
    assert_eq!(end_of(&doc, &pipe, "end_b")["free"], false);
    let why = refused(
        &mut doc,
        json!({"cmd": "build_piping", "choice": {"shape": "elbow_90"},
               "at": at(&pipe["occurrence"], "end_b")}),
    );
    assert!(why.contains("joined to this end already"), "{why}");
}

#[test]
fn only_what_fits_an_end_is_offered_there() {
    let mut doc = design();
    let pipe = first_pipe(&mut doc, "28", 500.0);
    let choices = |doc: &Document<MockKernel>, placed: &Value, choice: Value| {
        query(
            doc,
            json!({"query": "build_piping_choices", "choice": choice,
                   "at": at(&placed["occurrence"], "end_b")}),
        )
    };
    // The end's material, joint and size, whatever was used last.
    let last = json!({"material": "Steel", "joint": "welded", "shape": "elbow_90",
                      "size": "22"});
    let answer = choices(&doc, &pipe, last);
    assert_eq!(answer["sizes"], json!(["28"]));
    assert_eq!(answer["choice"]["material"], "Stainless steel");
    assert_eq!(answer["choice"]["joint"], "press");
    assert_eq!(answer["picked"]["config"], "28");
    assert_eq!(answer["problem"], Value::Null);
    assert_near(&answer["rotate"]["step"], FRAC_PI_4);
    assert_near(&answer["rotate"]["fine"], 5f64.to_radians());
    assert_eq!(answer["depth"]["kind"], "insertion_depth");
    assert_near(&answer["depth"]["default"], 23.0);
    // Chosen by hand it stays, and what does not fit is said.
    let answer = choices(
        &doc,
        &pipe,
        json!({"material": "Steel", "shape": "pipe", "by_hand": ["material"]}),
    );
    assert_eq!(answer["picked"], Value::Null);
    let why = answer["problem"].as_str().unwrap();
    assert!(why.contains("joined in different ways"), "{why}");
    let why = refused(
        &mut doc,
        json!({"cmd": "build_piping", "at": at(&pipe["occurrence"], "end_b"),
               "choice": {"material": "Steel", "shape": "pipe", "by_hand": ["material"]}}),
    );
    assert!(why.contains("joined in different ways"), "{why}");
    // A pipe on a pipe: both go in, so the shapes offer no pipe and another
    // takes its place; the command places no other shape than it was asked.
    let answer = choices(&doc, &pipe, json!({"shape": "pipe"}));
    assert_eq!(answer["problem"], Value::Null);
    assert_eq!(answer["moved"], json!(["shape"]));
    assert_ne!(answer["choice"]["shape"], "pipe");
    let shapes = answer["shapes"].as_array().unwrap();
    let pipes = shapes.iter().find(|s| s["name"] == "pipe").unwrap();
    assert_eq!(pipes["possible"], false);
    let why = refused(
        &mut doc,
        json!({"cmd": "build_piping", "at": at(&pipe["occurrence"], "end_b"),
               "choice": {"shape": "pipe"}}),
    );
    assert!(why.contains("Both ends go into a fitting"), "{why}");
}

/// A component placed without options has its material from its library.
#[test]
fn an_end_placed_without_options_gives_its_material() {
    let mut doc = design();
    let library = json!({"id": ID, "url": URL, "rev": V1, "component": "elbow", "config": "22"});
    let elbow = run(
        &mut doc,
        json!({"cmd": "insert_component", "library": library}),
    );
    let answer = query(
        &doc,
        json!({"query": "build_piping_choices",
               "choice": {"material": "Steel", "joint": "welded", "shape": "pipe"},
               "at": at(&elbow["occurrence"], "end_b")}),
    );
    assert_eq!(answer["choice"]["material"], "Stainless steel");
    assert_eq!(answer["choice"]["joint"], "press");
    assert_eq!(answer["picked"]["config"], "22");
}

#[test]
fn a_pipe_runs_to_an_end_and_follows_it() {
    let mut doc = design();
    let pipe = first_pipe(&mut doc, "22", 500.0);
    let elbow = on(&mut doc, "elbow_90", &pipe, "end_b", json!({}));
    // An elbow facing it from 600 off: its rim 37 nearer.
    let turned = |x: f64| json!([[0, 0, 1, x], [0, 1, 0, 0], [-1, 0, 0, 516]]);
    let library = json!({"id": ID, "url": URL, "rev": V1, "component": "elbow", "config": "22"});
    let far = run(
        &mut doc,
        json!({"cmd": "insert_component", "library": library, "transform": turned(600.0)}),
    );
    let to = |to: Value| {
        json!({"cmd": "build_piping", "choice": {"shape": "pipe"},
               "at": at(&elbow["occurrence"], "end_b"), "to": to})
    };
    let why = refused(&mut doc, to(at(&pipe["occurrence"], "end_a")));
    assert!(why.contains("not on one axis"), "{why}");
    let undo = doc.undo_depth();
    let between = run(&mut doc, to(at(&far["occurrence"], "end_a")));
    assert_eq!(doc.undo_depth(), undo + 1, "one undo step");
    // From 16 to 600 - 37 + 21.
    assert_near(&part(&doc, &between)["length"], 568.0);
    assert_eq!(end_of(&doc, &far, "end_a")["free"], false);
    assert_eq!(end_of(&doc, &between, "end_b")["free"], false);
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": far["occurrence"],
               "transform": turned(700.0)}),
    );
    assert_near(&part(&doc, &between)["length"], 668.0);
    // A length typed in an edit ends the run.
    let choice = part(&doc, &between)["choice"].clone();
    run(
        &mut doc,
        json!({"cmd": "build_piping_edit", "occurrence": between["occurrence"], "length": 200,
               "choice": choice}),
    );
    let now = part(&doc, &between);
    assert_near(&now["length"], 200.0);
    assert_eq!(now["to"], Value::Null);
    assert_eq!(end_of(&doc, &far, "end_a")["free"], true);
}

/// An end off the pipe's axis: the pipe goes straight there, its joints take
/// the angle, and both follow the end when it moves.
#[test]
fn a_pipe_runs_to_an_end_aside_within_the_allowed_angle() {
    let mut doc = design();
    let pipe = first_pipe(&mut doc, "22", 500.0);
    let elbow = on(&mut doc, "elbow_90", &pipe, "end_b", json!({}));
    let beside = |y: f64| json!([[0, 0, 1, 600], [0, 1, 0, y], [-1, 0, 0, 516]]);
    let library = json!({"id": ID, "url": URL, "rev": V1, "component": "elbow", "config": "22"});
    let far = run(
        &mut doc,
        json!({"cmd": "insert_component", "library": library, "transform": beside(20.0)}),
    );
    let step = |more: Value| {
        let mut step = json!({"cmd": "build_piping", "choice": {"shape": "pipe"},
                              "at": at(&elbow["occurrence"], "end_b"),
                              "to": at(&far["occurrence"], "end_a")});
        for (key, value) in more.as_object().unwrap() {
            step[key] = value.clone();
        }
        step
    };
    let why = refused(&mut doc, step(json!({})));
    assert!(why.contains("20 mm off the pipe's axis (Y 20 mm)"), "{why}");
    let move_to = |doc: &mut Document<MockKernel>, y: f64| {
        run(
            doc,
            json!({"cmd": "set_occurrence_transform", "occurrence": far["occurrence"],
                   "transform": beside(y)}),
        )
    };
    move_to(&mut doc, 5.0);
    let why = refused(&mut doc, step(json!({"allowed_angle": 0})));
    assert!(why.contains("not on one axis"), "{why}");
    // From rim to rim 526 along and 5 aside, and 21 into each.
    let between = run(&mut doc, step(json!({})));
    let long = |y: f64| 526_f64.hypot(y) + 42.0;
    let points = |doc: &Document<MockKernel>, y: f64| {
        let way = 526_f64.hypot(y);
        let z = [526.0 / way, y / way, 0.0];
        let into = 526.0_f64.hypot(y) + 21.0;
        let end = [53.0 - 16.0 + z[0] * into, z[1] * into, 516.0];
        stands(doc, &between, "end_b", end, z);
    };
    assert_near(&part(&doc, &between)["length"], long(5.0));
    points(&doc, 5.0);
    let told = |doc: &Document<MockKernel>| query(doc, json!({"query": "document"})).to_string();
    assert!(!told(&doc).contains("in its joints"));
    move_to(&mut doc, 8.0);
    assert_near(&part(&doc, &between)["length"], long(8.0));
    points(&doc, 8.0);
    // Past the limit it still runs there, and the joint says so.
    move_to(&mut doc, 20.0);
    assert_near(&part(&doc, &between)["length"], long(20.0));
    let joints = query(&doc, json!({"query": "joints"})).to_string();
    let warned = "The pipe stands at 2.18° in its joints, and 1° is allowed.";
    assert!(
        joints.contains(warned) || told(&doc).contains(warned),
        "{joints}"
    );
    // Without the far end the pipe stands square again.
    run(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": far["occurrence"]}),
    );
    let end = end_of(&doc, &between, "end_b");
    assert_near(&end["at"]["z_axis"][0], 1.0);
}

/// Each placed component is one cell of the timeline with all that was
/// placed with it, and goes with it.
#[test]
fn a_placed_component_is_one_cell_and_goes_whole() {
    let mut doc = design();
    let pipe = first_pipe(&mut doc, "22", 500.0);
    let elbow = on(&mut doc, "elbow_90", &pipe, "end_b", json!({}));
    let turned = json!([[0, 0, 1, 600], [0, 1, 0, 0], [-1, 0, 0, 516]]);
    let before_far = doc.features().count();
    let library = json!({"id": ID, "url": URL, "rev": V1, "component": "elbow", "config": "22"});
    let far = run(
        &mut doc,
        json!({"cmd": "insert_component", "library": library, "transform": turned}),
    );
    // (One inserted as any other component keeps its own cells.)
    let inserted = doc.features().count() - before_far;
    let to = json!({"to": at(&far["occurrence"], "end_a")});
    let between = on(&mut doc, "pipe", &elbow, "end_b", to);
    let cells = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "build_piping_cells"}))["cells"]
            .as_array()
            .unwrap()
            .clone()
    };
    let features = |doc: &Document<MockKernel>| doc.features().count();
    let all = cells(&doc);
    let of: Vec<&Value> = all.iter().map(|cell| &cell["occurrence"]).collect();
    assert!(!of.contains(&&far["occurrence"]), "{all:?}");
    for placed in [&pipe, &elbow, &between] {
        assert!(of.contains(&&placed["occurrence"]), "{all:?}");
    }
    let run_cell = all
        .iter()
        .find(|cell| cell["occurrence"] == between["occurrence"])
        .unwrap();
    assert_eq!(run_cell["head"], run_cell["joint"]);
    assert!(run_cell["joint"].is_string() && run_cell["bound_length"].is_string());
    // Every other feature of the design is in a cell, and in one only.
    let mut held: Vec<String> = Vec::new();
    for cell in &all {
        for key in ["joint", "bound_length"] {
            held.extend(cell[key].as_str().map(str::to_owned));
        }
        let own = cell["component_features"].as_array().unwrap();
        held.extend(own.iter().map(|f| f.as_str().unwrap().to_owned()));
    }
    held.sort_unstable();
    let count = held.len();
    held.dedup();
    let others = features(&doc) - inserted;
    assert_eq!((held.len(), count), (others, others), "{all:?}");

    let (undo, before) = (doc.undo_depth(), features(&doc));
    run(
        &mut doc,
        json!({"cmd": "build_piping_remove", "occurrence": between["occurrence"]}),
    );
    assert_eq!(doc.undo_depth(), undo + 1, "one undo step");
    assert_eq!(cells(&doc).len(), all.len() - 1);
    assert_eq!(end_of(&doc, &far, "end_a")["free"], true);
    assert!(
        doc.features()
            .all(|entry| entry.def.type_name() != "bound_length"),
        "the length went with it"
    );
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(features(&doc), before);
    let why = refused(
        &mut doc,
        json!({"cmd": "build_piping_remove", "occurrence": "O99"}),
    );
    assert!(!why.is_empty());
}

#[test]
fn a_pipe_runs_to_a_face_and_follows_it() {
    let mut doc = design();
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Wall", "expression": "400 mm"}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "yz", "distance": "Wall"}}}),
    );
    let pipe = first_pipe(&mut doc, "22", 500.0);
    let elbow = on(&mut doc, "elbow_90", &pipe, "end_b", json!({}));
    let to = json!({"to": {"occurrence": "", "geometry": "F1"}});
    let between = on(&mut doc, "pipe", &elbow, "end_b", to);
    assert_near(&part(&doc, &between)["length"], 384.0);
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wall", "expression": "450 mm"}),
    );
    assert_near(&part(&doc, &between)["length"], 434.0);
    stands(&doc, &between, "end_b", [450.0, 0.0, 516.0], ALONG);
    // Shorter than the library's shortest.
    let mut short = json!({"cmd": "build_piping", "choice": {"shape": "pipe"}, "length": 20});
    short["at"] = at(&pipe["occurrence"], "end_a");
    short["choice"]["material"] = json!("Stainless steel");
    let why = refused(&mut doc, short);
    assert!(why.contains("Both ends go into a fitting"), "{why}");
    let why = refused(
        &mut doc,
        json!({"cmd": "build_piping", "length": 20,
               "choice": {"material": "Stainless steel", "joint": "press", "shape": "pipe"}}),
    );
    assert!(why.contains("not made shorter than 30 mm"), "{why}");
}

#[test]
fn an_edit_keeps_what_is_joined_and_names_what_no_longer_fits() {
    let mut doc = design();
    let pipe = first_pipe(&mut doc, "22", 500.0);
    let elbow = on(&mut doc, "elbow_90", &pipe, "end_b", json!({}));
    let second = on(&mut doc, "pipe", &elbow, "end_b", json!({"length": 300}));
    let now = part(&doc, &elbow);
    assert_eq!(now["choice"]["size"], "22");
    assert_eq!(now["depth"], Value::Null);
    assert_near(&now["rotate"], 0.0);
    // Another shape, turned: the second pipe goes with the end of its name.
    let mut choice = now["choice"].clone();
    choice["shape"] = json!("tee");
    let undo = doc.undo_depth();
    let edited = run(
        &mut doc,
        json!({"cmd": "build_piping_edit", "occurrence": elbow["occurrence"],
               "choice": choice, "rotate": "90 deg"}),
    );
    assert_eq!(doc.undo_depth(), undo + 1, "one undo step");
    assert_eq!(edited["misfits"], json!([]), "{edited}");
    let now = part(&doc, &elbow);
    assert_eq!(now["shape"], "tee");
    assert_near(&now["rotate"], FRAC_PI_2);
    // The tee's run goes up from the pipe; 16 above its centre the second
    // one begins.
    stands(&doc, &second, "end_b", [0.0, 0.0, 516.0 + 16.0 + 300.0], UP);
    // Another size: both pipes are named, and stay joined.
    let mut choice = now["choice"].clone();
    choice["size"] = json!("28");
    choice["by_hand"] = json!(["size"]);
    let sizes = query(
        &doc,
        json!({"query": "build_piping_choices", "occurrence": elbow["occurrence"],
               "choice": choice}),
    );
    assert!(
        sizes["problem"].is_string(),
        "its own end no longer fits: {sizes}"
    );
    let edited = run(
        &mut doc,
        json!({"cmd": "build_piping_edit", "occurrence": pipe["occurrence"], "length": 400,
               "choice": {"material": "Stainless steel", "joint": "press", "shape": "pipe",
                          "size": "28"}}),
    );
    let misfits = edited["misfits"].as_array().unwrap();
    assert_eq!(misfits.len(), 1, "{edited}");
    assert!(
        misfits[0]["problem"]
            .as_str()
            .unwrap()
            .contains("different outside diameters"),
        "{edited}"
    );
    let joints = query(&doc, json!({"query": "joints"}));
    assert_eq!(joints["joints"].as_array().unwrap().len(), 2);
    run(&mut doc, json!({"cmd": "undo"}));
    assert_near(&part(&doc, &pipe)["length"], 500.0);
}

#[test]
fn a_flange_brings_its_other_half_the_gasket_and_the_bolts() {
    let mut doc = design();
    let pipe = run(
        &mut doc,
        json!({"cmd": "build_piping", "length": 200,
               "choice": {"material": "Steel", "joint": "welded", "shape": "pipe"}}),
    );
    let undo = doc.undo_depth();
    let flange = on(
        &mut doc,
        "flange",
        &pipe,
        "end_b",
        json!({"flange_set": true}),
    );
    assert_eq!(doc.undo_depth(), undo + 1, "one undo step");
    let mut roles: Vec<&str> = flange["set"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["role"].as_str().unwrap())
        .collect();
    roles.sort_unstable();
    let bolted = ["bolt"; 4].into_iter().chain(["flange", "gasket"]);
    assert_eq!(roles, bolted.chain(["nut"; 4]).collect::<Vec<_>>());
    assert_eq!(flange["warnings"], json!([]));
    // The root gap 2, a flange 45, the gasket 2 and the other flange.
    stands(&doc, &flange, "face", [0.0, 0.0, 247.0], UP);
    let next = json!({"occurrence": flange["next"]["occurrence"]});
    assert_eq!(flange["next"]["frame"], "end_a");
    stands(&doc, &next, "end_a", [0.0, 0.0, 294.0], UP);
    // The heads on the first flange's back, in its holes.
    // (Each asked by itself: the frames of the whole design are those of
    // each component once.)
    let of = |role: &str| -> Vec<[f64; 3]> {
        flange["set"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["role"] == role)
            .map(|item| {
                let asked = json!({"query": "mount_frames", "occurrence": item["occurrence"]});
                let seat = &query(&doc, asked)["frames"][0];
                assert_eq!(seat["name"], "seat", "{item}");
                vector(&seat["frame"]["origin"])
            })
            .collect()
    };
    let hole = 62.5 * std::f64::consts::FRAC_1_SQRT_2;
    for (role, height) in [("bolt", 229.0), ("nut", 267.0)] {
        let places = of(role);
        assert_eq!(places.len(), 4, "{role}");
        // One in each hole: on each side of both axes.
        let mut sides: Vec<(bool, bool)> =
            places.iter().map(|p| (p[0] > 0.0, p[1] > 0.0)).collect();
        sides.sort_unstable();
        sides.dedup();
        assert_eq!(sides.len(), 4, "{role}s at {places:?}");
        for place in places {
            assert!(
                (place[0].abs() - hole).abs() < EPS
                    && (place[1].abs() - hole).abs() < EPS
                    && (place[2] - height).abs() < EPS,
                "{role} at {place:?}"
            );
        }
    }
    // The shortest screw through 18 + 2 + 18 and the nut.
    let names = query(&doc, json!({"query": "components"})).to_string();
    assert!(names.contains("M16x55"), "{names}");
    // Its bolts and nuts are in its cell; the gasket and the other flange
    // have their own.
    let cells = query(&doc, json!({"query": "build_piping_cells"}));
    let cells = cells["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 4, "{cells:?}");
    let own = cells
        .iter()
        .find(|cell| cell["occurrence"] == flange["occurrence"])
        .unwrap();
    let held: usize = cells
        .iter()
        .flat_map(|cell| cell["fasteners"].as_array().unwrap())
        .map(|f| f["occurrences"].as_array().unwrap().len())
        .sum();
    assert_eq!(held, 8, "{own}");
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(ends(&doc).len(), 2, "all of it in one step");

    // On a flange that is there the angle goes in whole bolt holes, and
    // only what is missing comes.
    let plain = on(&mut doc, "flange", &pipe, "end_b", json!({}));
    assert_eq!(plain["set"], json!([]));
    let choices = query(
        &doc,
        json!({"query": "build_piping_choices", "choice": {"shape": "flange"},
               "rotate": "100 deg", "at": at(&plain["occurrence"], "face")}),
    );
    assert_near(&choices["rotate"]["value"], FRAC_PI_2);
    assert_near(&choices["rotate"]["step"], FRAC_PI_2);
    assert_eq!(choices["depth"]["kind"], "gasket");
    let other = on(
        &mut doc,
        "flange",
        &plain,
        "face",
        json!({"flange_set": true}),
    );
    assert_eq!(other["set"].as_array().unwrap().len(), 9, "{other}");
    stands(&doc, &other, "face", [0.0, 0.0, 249.0], DOWN);
}

#[test]
fn a_weld_seam_without_a_root_gap_is_left_out() {
    let mut doc = design();
    let pipe = run(
        &mut doc,
        json!({"cmd": "build_piping", "length": 200,
               "choice": {"material": "Steel", "joint": "welded", "shape": "pipe"}}),
    );
    let flange = on(
        &mut doc,
        "flange",
        &pipe,
        "end_b",
        json!({"weld_seam": true, "depth": 0}),
    );
    // The flange is placed, end to end with the pipe, and the seam told.
    stands(&doc, &flange, "face", [0.0, 0.0, 245.0], UP);
    assert_eq!(flange["welds"], json!([]));
    assert_eq!(
        flange["warnings"],
        json!(["The welded ends have no root gap for a weld seam to fill, so it is left out."])
    );
}

#[test]
fn pipes_are_in_the_parts_list_and_the_cut_list() {
    let mut doc = design();
    let pipe = first_pipe(&mut doc, "22", 500.0);
    on(&mut doc, "elbow_90", &pipe, "end_b", json!({}));
    let parts = query(&doc, json!({"query": "parts_list"})).to_string();
    // The library's designation says the size: it is not repeated.
    assert!(
        parts.contains("\"Press pipe 22, Stainless steel, 500 mm\""),
        "{parts}"
    );
    let cut = query(&doc, json!({"query": "build_cut_list"}));
    let rows = cut["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{cut}");
    assert_near(&rows[0]["length"], 500.0);
    assert_eq!(rows[0]["quantity"], 1);
}

// --- Weld seams (mitcad#7511) ----------------------------------------------

/// Boxes measured by their bounds, so that their faces are welded.
fn measured() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.copies_by_bounds.set(true);
    kernel
}

/// Square welded bars 10 x 10 as pipes, with walls of 3 or, thin, 2, and a
/// coupling 40 long with a wall of 1: each a block from end to end.
fn bars() -> Document<MockKernel> {
    let ends = |far: Value, size: &str, wall: Value| {
        let port = json!({"joint": "butt_weld", "size": size, "diameter": 10, "wall": wall,
                          "gap": 2});
        vec![
            end("end_a", "face", DOWN, ALONG, json!(0), port.clone()),
            end("end_b", "face", UP, ALONG, far, port),
        ]
    };
    let rows: Vec<Value> = [("DN 10", "3 mm"), ("DN 10 thin", "2 mm")]
        .iter()
        .map(|(size, wall)| {
            json!({"name": size, "values": {"Size": format!("'{size}'"), "Wall": wall}})
        })
        .collect();
    let joints = json!([{"name": "end_a", "joint": "butt_weld"},
                        {"name": "end_b", "joint": "butt_weld"}]);
    let components = BTreeMap::from([
        (
            "bar",
            Component::piping(
                "Bar",
                made_high(
                    &[("Size", "'DN 10'"), ("Wall", "3 mm"), ("L", "100 mm")],
                    json!("L"),
                    ends(json!("L"), "Size", json!("Wall")),
                    json!({"options": ["Size", "L"], "closed": true, "open": ["L"],
                           "parameters": ["Wall"], "rows": rows}),
                ),
                json!({"shape": "pipe", "material": "Steel", "ends": joints,
                       "length": {"parameter": "L"}}),
            ),
        ),
        (
            "coupling",
            Component::piping(
                "Coupling",
                made_high(
                    &[],
                    json!(40),
                    ends(json!(40), "DN 10", json!(1)),
                    Value::Null,
                ),
                json!({"shape": "coupling", "material": "Steel", "ends": joints}),
            ),
        ),
    ]);
    let mut doc = Document::new(measured());
    doc.set_link_resolver(Some(Pipes::of(components)));
    doc
}

/// Two bars 100 long, one after the other, with a weld seam between them.
fn welded_bars(doc: &mut Document<MockKernel>) -> (Value, Value) {
    let choice = json!({"material": "Steel", "joint": "welded", "shape": "pipe", "size": "DN 10"});
    let first = run(
        doc,
        json!({"cmd": "build_piping", "length": 100, "choice": choice}),
    );
    let second = on(
        doc,
        "pipe",
        &first,
        "end_b",
        json!({"length": 100, "weld_seam": true, "choice": choice}),
    );
    assert_eq!(second["warnings"], json!([]));
    assert_eq!(second["welds"].as_array().unwrap().len(), 1, "{second}");
    (first, second)
}

/// Edits a placed bar as the panel does: its choices as they are but for
/// `choice`, with the fields `more`.
fn edit(doc: &mut Document<MockKernel>, placed: &Value, choice: Value, more: Value) -> Value {
    let now = part(doc, placed);
    let mut step = json!({"cmd": "build_piping_edit", "occurrence": placed["occurrence"],
                          "choice": now["choice"]});
    for (into, from) in [("choice", choice), ("", more)] {
        for (key, value) in from.as_object().unwrap() {
            let fields = if into.is_empty() {
                &mut step
            } else {
                &mut step[into]
            };
            fields[key] = value.clone();
        }
    }
    run(doc, step)
}

/// The one seam is made, along an edge of the bars and `section` mm2.
#[track_caller]
fn seam_is(doc: &Document<MockKernel>, section: f64) {
    let welds = query(doc, json!({"query": "welds"}));
    assert_eq!(welds["count"], 1, "{welds}");
    let row = &welds["welds"][0];
    assert_eq!(row["status"], "ok", "{row}");
    assert_near(&row["length"], 10.0);
    assert_near(&row["section"], section);
}

#[test]
fn a_seam_joins_two_copies_of_one_component() {
    let mut doc = bars();
    let (first, second) = welded_bars(&mut doc);
    assert_eq!(first["component"], second["component"]);
    stands(&doc, &second, "end_b", [0.0, 0.0, 202.0], UP);
    // The wall by the root gap.
    seam_is(&doc, 3.0 * 2.0);
    // Each part keeps its place in the file.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, measured()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), text);
    seam_is(&opened, 3.0 * 2.0);
}

#[test]
fn a_seam_follows_an_edit_of_the_root_gap() {
    let mut doc = bars();
    let (_, second) = welded_bars(&mut doc);
    for gap in [1.0, 4.0] {
        let edited = edit(&mut doc, &second, json!({}), json!({"depth": gap}));
        assert_eq!(edited["warnings"], json!([]));
        seam_is(&doc, 3.0 * gap);
    }
    // No gap: told by the seam's name, and there again with the next gap.
    let edited = edit(&mut doc, &second, json!({}), json!({"depth": 0}));
    let row = query(&doc, json!({"query": "welds"}))["welds"][0].clone();
    let name = row["name"].as_str().unwrap();
    assert_eq!(
        edited["warnings"],
        json!([format!(
            "The weld seam {name} cannot be made: the welded ends have no root gap for it to fill."
        )])
    );
    assert_eq!(row["status"], "error", "{row}");
    edit(&mut doc, &second, json!({}), json!({"depth": 2}));
    seam_is(&doc, 3.0 * 2.0);
}

#[test]
fn a_seam_follows_an_edit_of_the_size_and_the_shape() {
    let mut doc = bars();
    let (first, second) = welded_bars(&mut doc);
    let undo = doc.undo_depth();
    // A thinner wall in one of the two copies: the seam as thick as that.
    let edited = edit(&mut doc, &second, json!({"size": "DN 10 thin"}), json!({}));
    assert_ne!(edited["component"], first["component"]);
    assert_eq!(doc.undo_depth(), undo + 1, "one undo step");
    seam_is(&doc, 2.0 * 2.0);
    // Another shape at the seam's other side; the bar goes with it.
    edit(&mut doc, &first, json!({"shape": "coupling"}), json!({}));
    stands(&doc, &second, "end_b", [0.0, 0.0, 142.0], UP);
    seam_is(&doc, 1.0 * 2.0);
    // And a bar as the one beside it.
    let thin = json!({"shape": "pipe", "size": "DN 10 thin"});
    edit(&mut doc, &first, thin, json!({"length": 100}));
    stands(&doc, &second, "end_b", [0.0, 0.0, 202.0], UP);
    seam_is(&doc, 2.0 * 2.0);
}
