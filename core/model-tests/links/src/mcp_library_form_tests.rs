// SPDX-License-Identifier: MIT
//! A configurable library component through MCP's model form (mitcad#2691)
//! with the mock kernel and a library in memory: a cable box with the
//! options Width, Height and Lid (a boolean), found with the
//! `installed_libraries` query, read with the `configure` query and
//! `mount_preview` before it is inserted, inserted with `parameters`
//! (one bound to the design's parameters, one constant, a boolean written
//! false), changed with `set_component_parameters` and read again with
//! `configure` and `form`.
//! Each call is checked first as the MCP servers check it
//! (`core/ffi/src/mcp.rs`): of the model's class in its form and its
//! library installed. A design file and a library not installed are
//! refused. The Build commands that take a part, `build_preview` and
//! `replace_component` follow the same rule (mitcad#7465).

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{
    InstalledComponent, InstalledLibrary, LibraryRequest, LibrarySource, LinkResolver,
};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;
use mitcad_model_api::classes::{self, ApiClass};
use mitcad_model_tests_support::test_library::{LIBRARY, TestLibrary};

const V1: &str = "2222222222222222222222222222222222222222";

fn run(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// A cable box `Width` wide, 80 mm deep and `Height` high, with the
/// options Width (60 mm to 200 mm by 10 mm), Height and Lid (1 or 0), and
/// the row Standard (100 mm, 50 mm, 1).
fn cable_box() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "100 mm",
               "min": "60 mm", "max": "200 mm", "step": "10 mm"}),
    )
    .unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Height", "expression": "50 mm"}),
    )
    .unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Lid", "expression": "1"}),
    )
    .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("Width".into()),
            &ValueInput::Number(80.0),
        )
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": "Height"}, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Width", "Height", "Lid"],
            "default": "Standard",
            "rows": [{"name": "Standard",
                      "values": {"Width": "100 mm", "Height": "50 mm", "Lid": "1"}}]}}),
    )
    .unwrap();
    doc
}

/// The installed library: `test-boxes` at one version (v1.0.0, also its
/// newest), the cable box its component `cable_box`.
struct Installed {
    text: String,
}

impl LinkResolver for Installed {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.library != "test-boxes" {
            return Err(format!(
                "library {} is not on this computer",
                request.library
            ));
        }
        if !matches!(request.rev.as_str(), "" | V1 | "v1.0.0") {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-boxes".to_owned(),
            url: "https://example.org/boxes.git".to_owned(),
            library_name: "Test boxes".to_owned(),
            component: request.component.clone(),
            authors: vec!["Box makers".to_owned()],
            path: "boxes/cable-box.mitcad".to_owned(),
            name: "Cable box".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Cable box {Width}".to_owned(),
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
        Ok(vec![InstalledLibrary {
            id: "test-boxes".to_owned(),
            name: "Test boxes".to_owned(),
            url: "https://example.org/boxes.git".to_owned(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            license: "MIT".to_owned(),
            access: "everyone".to_owned(),
            needs_mitcad: None,
            newer_needs_mitcad: None,
            components: vec![InstalledComponent {
                id: "cable_box".to_owned(),
                name: "Cable box".to_owned(),
                category: "boxes".to_owned(),
                options: ["Width", "Height", "Lid"].map(str::to_owned).to_vec(),
                rows: vec!["Standard".to_owned()],
                default_row: Some("Standard".to_owned()),
                published: Vec::new(),
                threads: None,
                fastener: None,
            }],
        }])
    }
}

/// A design with the library installed and the parameter Shelf_W (150 mm).
fn shelf() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Installed {
        text: cable_box().to_json(),
    })));
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Shelf_W", "expression": "150 mm"}),
    )
    .unwrap();
    doc
}

/// The refusal MCP gives a command before it runs, as the servers check
/// it; None when it runs.
fn mcp_refusal(doc: &Document<MockKernel>, request: &Value) -> Option<String> {
    if classes::command_class_in(doc, request) != Some(ApiClass::Model) {
        return Some("not the model's class".to_owned());
    }
    classes::uninstalled_library(doc.link_resolver().as_deref(), request)
        .map(|library| format!("the library {library} is not installed"))
}

/// A command run as MCP runs it.
fn mcp_command(doc: &mut Document<MockKernel>, request: Value) -> Value {
    assert_eq!(mcp_refusal(doc, &request), None, "{request}");
    run(doc, request).unwrap()
}

/// A query run as MCP runs it.
fn mcp_query(doc: &Document<MockKernel>, request: Value) -> Value {
    assert_eq!(
        classes::query_class_with(&request),
        Some(ApiClass::Model),
        "{request}"
    );
    assert_eq!(
        classes::uninstalled_library(doc.link_resolver().as_deref(), &request),
        None,
        "{request}"
    );
    serde_json::from_str(&doc.query(&request.to_string()).unwrap()).unwrap()
}

/// An option of a `configure` answer by its name.
fn option<'a>(answer: &'a Value, name: &str) -> &'a Value {
    answer["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|option| option["name"] == name)
        .unwrap_or_else(|| panic!("no option {name}: {answer}"))
}

/// An option's value in a `configure` answer, mm.
fn value(answer: &Value, name: &str) -> f64 {
    option(answer, name)["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{name} has no number: {answer}"))
}

/// The height of a component's body along z.
fn height(doc: &Document<MockKernel>, component: ComponentUid) -> f64 {
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let shape = doc.body_shape(bodies[0]).unwrap();
    if let Some(bounds) = shape.bounds {
        return bounds.max[2] - bounds.min[2];
    }
    let at = shape.history.find("prism(").unwrap();
    let range = &shape.history[at..];
    let range = &range[range.find(':').unwrap() + 1..range.find(')').unwrap()];
    let (start, end) = range.split_once("..").unwrap();
    end.parse::<f64>().unwrap() - start.parse::<f64>().unwrap()
}

fn library() -> Value {
    json!({"id": "test-boxes", "rev": "v1.0.0", "component": "cable_box"})
}

#[test]
fn a_configurable_library_component_is_inserted_and_configured_through_the_model_form() {
    let mut doc = shelf();
    // What is installed: the library's id and newest version, the
    // component and its options.
    let installed = mcp_query(
        &doc,
        json!({"query": "installed_libraries", "search": "cable", "detail": true}),
    );
    let listed = &installed["libraries"][0];
    assert_eq!(listed["id"], "test-boxes", "{installed}");
    assert_eq!(listed["rev"], V1);
    assert_eq!(listed["components"][0]["id"], "cable_box");
    assert_eq!(listed["components"][0]["configurable"], true);
    assert_eq!(listed["components"][0]["rows"], json!(["Standard"]));
    // Its options before it is inserted, with a value tried; nothing
    // changes.
    let before = mcp_query(
        &doc,
        json!({"query": "configure", "library": library(), "values": {"Width": 90}}),
    );
    assert!((value(&before, "Width") - 90.0).abs() < 1e-9, "{before}");
    assert_eq!(before["library"], "test-boxes");
    assert_eq!(before["rev"], V1);
    assert_eq!(before["refused"], Value::Null);
    let preview = mcp_query(
        &doc,
        json!({"query": "mount_preview", "library": library()}),
    );
    assert!(
        preview["name"]
            .as_str()
            .is_some_and(|name| name.starts_with("Cable box")),
        "{preview}"
    );
    // Inserted with options: Width bound to the design's parameters,
    // Height a constant.
    let inserted = mcp_command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(),
               "parameters": {"Width": "Shelf_W - 30 mm", "Height": 40, "Lid": false},
               "name": "Cable box", "transform": {"translation": [0, 0, 10]}}),
    );
    assert_eq!(inserted["refused"], Value::Null, "{inserted}");
    let component: ComponentUid = inserted["component"].as_str().unwrap().parse().unwrap();
    assert!((height(&doc, component) - 40.0).abs() < 1e-6);
    let options = mcp_query(
        &doc,
        json!({"query": "configure", "component": "Cable box"}),
    );
    assert!(value(&options, "Lid").abs() < 1e-9, "{options}");
    // Changed and read again.
    mcp_command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": "Cable box",
               "parameters": {"Height": 60, "Lid": true}}),
    );
    assert!((height(&doc, component) - 60.0).abs() < 1e-6);
    let options = mcp_query(
        &doc,
        json!({"query": "configure", "component": "Cable box"}),
    );
    assert!((value(&options, "Height") - 60.0).abs() < 1e-9, "{options}");
    assert!((value(&options, "Width") - 120.0).abs() < 1e-9, "{options}");
    assert!((value(&options, "Lid") - 1.0).abs() < 1e-9, "{options}");
    assert_eq!(option(&options, "Width")["bound"], true, "{options}");
    // The design's own form follows its published parameter.
    mcp_command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Shelf_W", "published": true}),
    );
    let form = mcp_query(&doc, json!({"query": "form"}));
    assert!(
        form["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|field| field["name"] == "Shelf_W"),
        "{form}"
    );
    // The newest installed version when none is asked for.
    let newest = mcp_command(
        &mut doc,
        json!({"cmd": "insert_component",
               "library": {"id": "test-boxes", "component": "cable_box"}}),
    );
    assert!(newest["component"].is_string(), "{newest}");
}

#[test]
fn a_design_file_and_a_library_not_installed_are_refused() {
    let doc = shelf();
    for file in [
        json!({"cmd": "insert_component", "path": "boxes/cable-box.mitcad"}),
        json!({"cmd": "insert_component", "library": library(), "base": "/designs"}),
        json!({"cmd": "insert_component", "library": library(), "copy_into_project": true}),
    ] {
        assert_eq!(
            mcp_refusal(&doc, &file).as_deref(),
            Some("not the model's class"),
            "{file}"
        );
    }
    assert_eq!(
        classes::query_class_with(&json!({"query": "mount_preview", "path": "box.mitcad"})),
        Some(ApiClass::FileIo)
    );
    // Not on this computer, or not at that version: refused before it
    // runs, with the library as the client named it.
    let other = json!({"cmd": "insert_component",
                       "library": {"id": "test-cables", "rev": "v2.0.0", "component": "tray"}});
    assert_eq!(
        mcp_refusal(&doc, &other).as_deref(),
        Some("the library test-cables v2.0.0 is not installed")
    );
    let version = json!({"query": "configure", "library": {"id": "test-boxes",
                         "rev": "v9.0.0", "component": "cable_box"}});
    let missing = classes::uninstalled_library(doc.link_resolver().as_deref(), &version);
    assert_eq!(missing.as_deref(), Some("test-boxes v9.0.0"));
    // A design without libraries (the headless server's) has none.
    let bare = Document::new(MockKernel::default());
    let none = mcp_query(&bare, json!({"query": "installed_libraries"}));
    assert_eq!(none["libraries"], json!([]));
    let insert = json!({"cmd": "insert_component", "library": library()});
    assert_eq!(
        mcp_refusal(&bare, &insert).as_deref(),
        Some("the library test-boxes v1.0.0 is not installed")
    );
    // The configure query of a library's component takes values, not an
    // inserted component's fields.
    let mixed = json!({"query": "configure", "library": library(), "component": "Cable box"});
    assert!(doc.query(&mixed.to_string()).is_err());
}

/// A library of 1,000 components beside one of three.
struct Large;

impl LinkResolver for Large {
    fn library_source(&self, _: &LibraryRequest) -> Result<LibrarySource, String> {
        Err("not read here".to_owned())
    }

    fn installed_libraries(&self) -> Result<Vec<InstalledLibrary>, String> {
        let library =
            |id: &str, name: &str, components: Vec<InstalledComponent>| InstalledLibrary {
                id: id.to_owned(),
                name: name.to_owned(),
                url: format!("https://example.org/{id}.git"),
                rev: V1.to_owned(),
                label: "v1.0.0".to_owned(),
                components,
                ..InstalledLibrary::default()
            };
        let part = |id: String, name: String, category: &str| InstalledComponent {
            id,
            name,
            category: category.to_owned(),
            options: ["L", "Finish"].map(str::to_owned).to_vec(),
            rows: (0..40).map(|row| format!("{row} mm")).collect(),
            ..InstalledComponent::default()
        };
        Ok(vec![
            library(
                "large-profiles",
                "Large profiles",
                (0..1000)
                    .map(|i| {
                        let category = if i % 4 == 0 { "Tubes" } else { "Slot profiles" };
                        part(format!("p{i}"), format!("Profile {i} B8"), category)
                    })
                    .collect(),
            ),
            library(
                "small-parts",
                "Small parts",
                ["Hinge", "Handle", "Profile cap"]
                    .map(|name| {
                        part(
                            name.to_lowercase().replace(' ', "-"),
                            name.to_owned(),
                            "Fittings",
                        )
                    })
                    .to_vec(),
            ),
        ])
    }
}

/// `installed_libraries` answers what fits an agent's context
/// (mitcad#7465): the libraries alone without fields, else the components
/// a search, a library or a category chooses, in pages.
#[test]
fn the_installed_libraries_are_searched_and_read_in_pages() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Large)));
    let ask = |fields: Value| {
        let mut request = fields;
        request["query"] = json!("installed_libraries");
        mcp_query(&doc, request)
    };
    let listed = |answer: &Value| -> Vec<String> {
        answer["libraries"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|library| library["components"].as_array().unwrap())
            .map(|component| component["id"].as_str().unwrap().to_owned())
            .collect()
    };
    // Without fields: how many of what, no component.
    let all = ask(json!({}));
    assert_eq!(all["total"], 1003, "{all}");
    assert_eq!(all["libraries"][0]["component_count"], 1000);
    assert_eq!(
        all["libraries"][0]["categories"],
        json!({"Slot profiles": 750, "Tubes": 250})
    );
    assert_eq!(all["libraries"][0].get("components"), None);
    assert!(all.to_string().len() < 2000, "{all}");
    // A search that finds most of them stays short, and pages on.
    let found = ask(json!({"search": "PROFILE b8"}));
    assert_eq!(found["total"], 1000);
    let first = listed(&found);
    assert_eq!(first.len(), 50);
    assert!(found.to_string().len() < 20_000);
    assert_eq!(found["libraries"][0]["components"][0].get("rows"), None);
    let next = ask(json!({"search": "profile b8", "offset": 50, "limit": 3}));
    assert_eq!(listed(&next), ["p50", "p51", "p52"]);
    // Every word, anywhere: a name, a category, the library.
    assert_eq!(
        listed(&ask(json!({"search": "small profile"}))),
        ["profile-cap"]
    );
    assert_eq!(
        ask(json!({"library": "Large profiles", "category": "tubes"}))["total"],
        250
    );
    assert_eq!(ask(json!({"search": "no such part"}))["total"], 0);
    // A page over two libraries.
    let over = ask(json!({"offset": 999, "limit": 2}));
    assert_eq!(listed(&over), ["p999", "hinge"]);
    let detail = ask(json!({"search": "hinge", "detail": true}));
    let hinge = &detail["libraries"][0]["components"][0];
    assert_eq!(hinge["options"], json!(["L", "Finish"]));
    assert_eq!(hinge["rows"].as_array().unwrap().len(), 40);
}

/// The library of profiles, and that of the fasteners its connectors
/// take, on this computer and no other (mitcad#7465).
struct Profiles(Arc<TestLibrary>);

impl LinkResolver for Profiles {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if !matches!(request.library.as_str(), LIBRARY | "test-fasteners") {
            return Err(format!(
                "library {} is not on this computer",
                request.library
            ));
        }
        self.0.library_source(request)
    }
}

/// A Build part of the profiles' library as an agent names it: by the ids
/// alone, the newest version installed.
fn profile(component: &str) -> Value {
    json!({"library": LIBRARY, "component": component})
}

/// A placed part's frame.
fn frame_at(answer: &Value, frame: &str) -> Value {
    let part = answer["part"].as_str().unwrap();
    assert!(
        answer["mounts"].as_array().unwrap().contains(&json!(frame)),
        "{answer}"
    );
    json!({"occurrence": answer["occurrence"],
           "geometry": {"mount": format!("{part}:mount({frame})")}})
}

/// Every Build command that takes a part, `build_preview` and
/// `replace_component` run with an installed library's part (mitcad#7465).
#[test]
fn build_parts_of_an_installed_library_are_placed_and_changed_through_the_model_form() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Profiles(TestLibrary::new()))));
    let bottom = mcp_command(
        &mut doc,
        json!({"cmd": "build_place", "part": profile("p30"),
               "at": {"geometry": "yz", "point": [0, 0, 0]}, "length": 400}),
    );
    let beside = |x: f64| json!({"cmd": "build_place", "part": profile("p30"), "at": {"point": [x, 0.0, 0.0]}, "length": 300});
    mcp_command(
        &mut doc,
        json!({"cmd": "build_place", "part": profile("p30"),
               "at": {"geometry": "yz", "point": [0, 0, 300]}, "length": 400}),
    );
    mcp_command(&mut doc, beside(-15.0));
    let right = mcp_command(&mut doc, beside(415.0));
    // A panel in their slots, previewed first.
    let mut at = frame_at(&bottom, "slot_x-_1");
    at["point"] = json!([200, 0, 15]);
    let preview = mcp_query(
        &doc,
        json!({"query": "build_preview", "part": profile("panel"), "at": at}),
    );
    assert_eq!(preview["fits"], true, "{preview}");
    let panel = mcp_command(
        &mut doc,
        json!({"cmd": "build_panel", "part": profile("panel"), "at": at}),
    );
    assert_eq!(panel["fits"], true, "{panel}");
    // A rung on the outer side of the right one, a bracket between them and
    // its nut taken for another.
    let mut side = frame_at(&right, "slot_x+_1");
    side["offset"] = json!(150);
    let rung = mcp_command(
        &mut doc,
        json!({"cmd": "build_place", "part": profile("p30"), "at": side, "length": 200}),
    );
    let junctions = mcp_query(&doc, json!({"query": "build_junctions"}));
    let ends_at = format!("{}:end_a", rung["component"].as_str().unwrap());
    let junction = junctions["junctions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["id"].as_str().unwrap().contains(&ends_at))
        .unwrap_or_else(|| panic!("no junction of the rung: {junctions}"))["id"]
        .clone();
    let bracket = mcp_command(
        &mut doc,
        json!({"cmd": "build_connect", "junction": junction, "part": profile("bracket30")}),
    );
    let parts = mcp_query(&doc, json!({"query": "build_parts"}));
    let nut = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p.to_string().contains("T-nut"))
        .unwrap_or_else(|| panic!("no nut of {bracket}: {parts}"))["component"]
        .clone();
    let swapped = mcp_command(
        &mut doc,
        json!({"cmd": "build_swap_fasteners", "fasteners": [nut], "part": profile("tnut8")}),
    );
    assert_eq!(swapped["count"], 1, "{swapped}");
    // Another profile for one, then for one by Replace Component.
    let source = |doc: &Document<MockKernel>, answer: &Value| {
        let component: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
        doc.part_info(component).unwrap().def.unwrap().source
    };
    let before = source(&doc, &rung);
    let edited = mcp_command(
        &mut doc,
        json!({"cmd": "build_edit", "component": rung["component"], "part": profile("p60")}),
    );
    assert_eq!(edited["changed"], json!(["part"]), "{edited}");
    let now = source(&doc, &rung);
    assert_ne!(now, before);
    let replaced = mcp_command(
        &mut doc,
        json!({"cmd": "replace_component", "component": rung["component"],
               "library": {"id": LIBRARY, "component": "p30x60"}}),
    );
    assert_eq!(replaced["build_part"], true, "{replaced}");
    assert_ne!(source(&doc, &rung), now);
}

/// A library that is not on this computer, or not at that version, and a
/// design file by its path are refused before the command runs.
#[test]
fn build_parts_of_a_library_not_installed_and_of_a_path_are_refused() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Profiles(TestLibrary::new()))));
    let missing =
        |request: &Value| classes::uninstalled_library(doc.link_resolver().as_deref(), request);
    for command in [
        "build_place",
        "build_connect",
        "build_panel",
        "build_edit",
        "build_swap_fasteners",
    ] {
        let with = |part: Value| json!({"cmd": command, "component": "C1", "part": part});
        let other = with(json!({"library": "other-profiles", "component": "p30"}));
        assert_eq!(
            mcp_refusal(&doc, &other).as_deref(),
            Some("the library other-profiles is not installed"),
            "{command}"
        );
        let version = with(json!({"library": LIBRARY, "rev": "v9.0.0", "component": "p30"}));
        assert_eq!(
            mcp_refusal(&doc, &version).as_deref(),
            Some("the library test-profiles v9.0.0 is not installed"),
            "{command}"
        );
        assert_eq!(mcp_refusal(&doc, &with(profile("p30"))), None, "{command}");
        assert_eq!(
            mcp_refusal(&doc, &with(json!({"source": "S1"}))),
            None,
            "{command}"
        );
        // A path is no library's part: by its class, or for build_edit by
        // the field it does not have.
        let path = with(json!({"path": "parts/p30.mitcad"}));
        if command == "build_edit" {
            let error = Document::new(MockKernel::default())
                .command(&path.to_string())
                .unwrap_err()
                .to_string();
            assert!(error.contains("unknown field `path`"), "{error}");
        } else {
            assert_eq!(
                mcp_refusal(&doc, &path).as_deref(),
                Some("not the model's class"),
                "{command}"
            );
        }
    }
    let preview =
        |part: Value| json!({"query": "build_preview", "part": part, "at": {"point": [0, 0, 0]}});
    let other = preview(json!({"library": "other-profiles", "component": "p30"}));
    assert_eq!(missing(&other).as_deref(), Some("other-profiles"));
    assert_eq!(missing(&preview(profile("p30"))), None);
    assert!(
        doc.query(&preview(json!({"path": "parts/p30.mitcad"})).to_string())
            .is_err()
    );
    let replace = |fields: Value| {
        let mut request = fields;
        request["cmd"] = json!("replace_component");
        request["component"] = json!("C1");
        mcp_refusal(&doc, &request)
    };
    assert_eq!(
        replace(json!({"library": {"id": "other-profiles", "component": "p30"}})).as_deref(),
        Some("the library other-profiles is not installed")
    );
    assert_eq!(
        replace(json!({"library": {"id": LIBRARY, "component": "p30"}})),
        None
    );
    assert_eq!(replace(json!({"with": "C2"})), None);
    for file in [
        json!({"path": "parts/p30.mitcad"}),
        json!({"library": {"id": LIBRARY, "component": "p30"}, "base": "/designs"}),
    ] {
        assert_eq!(
            replace(file.clone()).as_deref(),
            Some("not the model's class"),
            "{file}"
        );
    }
}
