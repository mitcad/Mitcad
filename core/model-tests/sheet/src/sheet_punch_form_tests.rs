// SPDX-License-Identifier: MIT
//! Punch's forms of the user's own and vertices as points (mitcad#3265) on
//! the mock kernel: a form made as a library component with options (a
//! square boss `W` wide and `H` high, from a library in memory) placed at
//! four sketch points of a plate, kept with its box and outline in the
//! sheet's state, saved and reopened, and following when the component's
//! option changes; the Flat Pattern drawing it formed (its outline), as
//! its footprint and as marks; a dimple at a vertex of the plate without a
//! sketch; the refusals in words. The solids are checked with OCCT by the
//! CLI test `cli.sheet_punch_form`.

use std::sync::Arc;

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::VertexName;
use mitcad_model::{Document, FeatureStatus, ValueInput};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

const V1: &str = "1111111111111111111111111111111111111111";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The form's design: a boss `W` square (8 mm) from (-4, -4) on XY and
/// `H` (2 mm) high along Z, with the options W and H.
fn boss() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("W", "8 mm"), ("H", "2 mm")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [-4.0, -4.0],
            &ValueInput::Name("W".into()),
            &ValueInput::Name("W".into()),
        )
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": "H"}, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["W", "H"],
            "default": "Standard",
            "rows": [{"name": "Standard", "values": {"W": "8 mm", "H": "2 mm"}}]}}),
    );
    doc
}

/// The library in memory: the boss at one version.
struct Forms {
    text: String,
}

impl LinkResolver for Forms {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.rev != V1 {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-forms".to_owned(),
            url: "https://example.org/forms.git".to_owned(),
            library_name: "Test forms".to_owned(),
            component: request.component.clone(),
            authors: vec!["Form makers".to_owned()],
            path: "forms/boss.mitcad".to_owned(),
            name: "Boss".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Boss {W}".to_owned(),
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
}

/// A 120 x 80 plate (t 1, r 2, front reference on XY), the kernel
/// measuring, with the forms' library.
fn plate() -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Forms {
        text: boss().to_json(),
    })));
    let rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(120.0), &num(80.0))
        .unwrap()
        .region;
    let face =
        json!({"type":"sheet_face","rules":rules,"profiles":[{"sketch":sketch,"region":region}]});
    let uid = doc.add_feature(&def(face), None).unwrap().uid;
    doc.kernel().measures.set(true);
    (doc, BodyUid::new(uid, 0))
}

/// The boss inserted from the library with its option W; its component
/// and its body.
fn insert_boss(doc: &mut Document<MockKernel>, w: &str) -> (ComponentUid, BodyUid) {
    let answer = command(
        doc,
        json!({"cmd": "insert_component", "library": {"id": "test-forms",
               "url": "https://example.org/forms.git", "rev": V1, "component": "boss"},
               "parameters": {"W": w}}),
    );
    let component: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    (component, bodies[0])
}

/// A new sketch on `plane` with a point at each of `at`.
fn points_sketch(doc: &mut Document<MockKernel>, plane: &str, at: &[[f64; 2]]) -> FeatureUid {
    let made = command(doc, json!({"cmd":"sketch.create","plane":plane}));
    let sketch: FeatureUid = serde_json::from_value(made["uid"].clone()).unwrap();
    for p in at {
        command(
            doc,
            json!({"cmd":"sketch.add_point","sketch":sketch,"at":p}),
        );
    }
    sketch
}

const FOUR: [[f64; 2]; 4] = [[30.0, 20.0], [90.0, 20.0], [30.0, 60.0], [90.0, 60.0]];

/// Whether a text carries an internal feature id (`F26`).
fn has_feature_id(text: &str) -> bool {
    text.as_bytes()
        .windows(2)
        .any(|w| w[0] == b'F' && w[1].is_ascii_digit())
}

fn pair(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

#[test]
fn a_form_of_a_library_component_is_placed_at_four_points_and_follows_its_option() {
    let (mut doc, body) = plate();
    let (boss, tool) = insert_boss(&mut doc, "8 mm");
    let sketch = points_sketch(&mut doc, "xy", &FOUR);
    let punch = json!({"type":"sheet_punch","body":body,"sketch":sketch,
        "points":["p1","p2","p3","p4"],"form":"component","tool":tool});
    let uid = doc.add_feature(&def(punch.clone()), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let state = query(&doc, json!({"query":"sheet_state","body":body}));
    assert_eq!(state["status"], "valid", "{state}");
    let overlay = &state["overlays"][0];
    assert_eq!(overlay["type"], "punch", "{overlay}");
    assert_eq!(overlay["points"], json!(FOUR));
    assert_eq!(overlay["shape"]["form"], "component");
    assert_eq!(overlay["shape"]["tool"], json!(tool));
    assert!(overlay["shape"].get("cutter").is_none(), "{overlay}");
    // The boss's box grown by the thickness.
    assert_eq!(pair(&overlay["shape"]["min"]), [-5.0, -5.0]);
    assert_eq!(pair(&overlay["shape"]["max"]), [5.0, 5.0]);
    // Its outline where it meets the face: the four sides of its square.
    assert_eq!(overlay["outline"].as_array().unwrap().len(), 4, "{overlay}");

    // Saved and reopened: the same punch.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.kernel().measures.set(true);
    opened.recompute();
    assert_eq!(opened.status(uid), Some(&FeatureStatus::Ok));
    let again = query(&opened, json!({"query":"sheet_state","body":body}));
    assert_eq!(again["overlays"][0], *overlay);

    // The component's option W changes: the forms follow.
    command(
        &mut doc,
        json!({"cmd":"set_component_parameters","component":boss,"parameters":{"W":"10 mm"}}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let state = query(&doc, json!({"query":"sheet_state","body":body}));
    assert_eq!(pair(&state["overlays"][0]["shape"]["min"]), [-5.0, -5.0]);
    assert_eq!(pair(&state["overlays"][0]["shape"]["max"]), [7.0, 7.0]);

    // The Flat Pattern draws the forms formed (their outlines), as their
    // footprints and as marks.
    command(&mut doc, json!({"cmd":"set_flat_pattern","body":body}));
    let flat = query(&doc, json!({"query":"flat_pattern","body":body}));
    assert_eq!(flat["status"], "valid", "{flat}");
    assert_eq!(flat["area"], 9600.0);
    let form = &flat["forms"][0];
    assert_eq!(form["form"], "component");
    assert_eq!(form["flat"], "formed");
    assert_eq!(form["curves"].as_array().unwrap().len(), 4 * 4);
    for (way, count) in [("footprint", 4 * 4), ("mark", 4 * 2)] {
        let mut edited = punch.clone();
        edited["flat"] = json!(way);
        doc.edit_feature(uid, &def(edited)).unwrap();
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        let flat = query(&doc, json!({"query":"flat_pattern","body":body}));
        assert_eq!(flat["forms"][0]["flat"], way);
        assert_eq!(
            flat["forms"][0]["curves"].as_array().unwrap().len(),
            count,
            "{way}"
        );
    }
    // A mark: a cross 2.5 mm a side about each point.
    let flat = query(&doc, json!({"query":"flat_pattern","body":body}));
    assert_eq!(
        flat["forms"][0]["curves"][0],
        json!({"type":"line","start":[-27.5,20.0],"end":[-32.5,20.0]})
    );
}

#[test]
fn a_vertex_on_the_face_is_a_point_without_a_sketch() {
    let (mut doc, body) = plate();
    let f = body.feature;
    // Named by faces the mock's plate has (its front and back), so that
    // they are found as they are named.
    let vertex = |roles: &[&str]| {
        VertexName::new(
            roles
                .iter()
                .map(|role| format!("{f}:{role}(0)").parse().unwrap()),
        )
        .unwrap()
        .to_string()
    };
    let on_face = vertex(&["sheet_front", "sheet_back"]);
    let off_face = vertex(&["sheet_front"]);
    // Where the mock kernel finds them: one on the plate's top face, one
    // above it.
    doc.kernel().vertex_points.borrow_mut().extend([
        (on_face.clone(), [60.0, 40.0, 0.0]),
        (off_face.clone(), [60.0, 40.0, 5.0]),
    ]);
    let dimple = |vertex: &str| {
        json!({"type":"sheet_punch","body":body,
            "vertices":[{"body":body,"vertex":vertex}],
            "form":"dimple","diameter":12,"depth":3})
    };
    let uid = doc.add_feature(&def(dimple(&on_face)), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let state = query(&doc, json!({"query":"sheet_state","body":body}));
    let overlay = &state["overlays"][0];
    assert_eq!(overlay["points"], json!([[60.0, 40.0]]));
    assert_eq!(overlay["side"], "front");
    // Turned from the face's own x axis.
    assert_eq!(overlay["u_axis"], json!([1.0, 0.0]));
    assert_eq!(overlay["shape"]["form"], "dimple");
    // Saved and reopened: the same punch.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.kernel().measures.set(true);
    opened
        .kernel()
        .vertex_points
        .borrow_mut()
        .insert(on_face.clone(), [60.0, 40.0, 0.0]);
    opened.recompute();
    assert_eq!(opened.status(uid), Some(&FeatureStatus::Ok));
    let again = query(&opened, json!({"query":"sheet_state","body":body}));
    assert_eq!(again["overlays"][0], *overlay);

    // A vertex off the face is refused in words.
    let off = doc.add_feature(&def(dimple(&off_face)), None).unwrap().uid;
    let Some(FeatureStatus::Failed(error)) = doc.status(off) else {
        panic!("not refused: {:?}", doc.status(off));
    };
    assert!(
        error.message.contains("vertices must lie on a flat face"),
        "{}",
        error.message
    );
    assert!(!has_feature_id(&error.message), "{}", error.message);
}

#[test]
fn forms_of_components_that_cannot_be_placed_are_refused_in_words() {
    let (mut doc, body) = plate();
    let (_, tool) = insert_boss(&mut doc, "8 mm");
    let sketch = points_sketch(&mut doc, "xy", &FOUR);
    let invalid = |doc: &mut Document<MockKernel>, def_: Value, part: &str| {
        let error = match doc.add_feature(&def(def_), None) {
            Ok(_) => panic!("not refused: {part}"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains(part), "{error}");
        assert!(!has_feature_id(&error), "{error}");
    };
    let base = json!({"type":"sheet_punch","body":body,"sketch":sketch,
        "points":["p1","p2","p3","p4"],"form":"component"});
    // No tool body.
    invalid(
        &mut doc,
        base.clone(),
        "a form of a component needs the component's tool body",
    );
    // The sheet itself as its tool.
    let mut own = base.clone();
    own["tool"] = json!(body);
    invalid(&mut doc, own, "the sheet cannot be the form's own tool");
    // A size of the built-in forms.
    let mut sized = base.clone();
    sized["tool"] = json!(tool);
    sized["diameter"] = json!(10);
    invalid(
        &mut doc,
        sized,
        "takes its sizes from the component's options",
    );
    // A tool body given to a built-in form.
    invalid(
        &mut doc,
        json!({"type":"sheet_punch","body":body,"sketch":sketch,"points":["p1"],
            "form":"dimple","diameter":12,"depth":3,"tool":tool}),
        "only a form of a component has a tool or cutting body",
    );
    // Forms too large for the plate's edges: refused when evaluated.
    let near = points_sketch(&mut doc, "xy", &[[3.0, 40.0]]);
    let uid = doc
        .add_feature(
            &def(json!({"type":"sheet_punch","body":body,"sketch":near,
                "points":["p1"],"form":"component","tool":tool})),
            None,
        )
        .unwrap()
        .uid;
    let Some(FeatureStatus::Failed(error)) = doc.status(uid) else {
        panic!("not refused: {:?}", doc.status(uid));
    };
    assert!(
        error.message.contains("runs off its face"),
        "{}",
        error.message
    );
    assert!(!has_feature_id(&error.message), "{}", error.message);
}
