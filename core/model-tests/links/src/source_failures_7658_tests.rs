// SPDX-License-Identifier: MIT
//! Features of a placed part's or linked design's source that fail while
//! other geometry of it remains (mitcad#7658, GitHub mitcad/Mitcad#2064),
//! with the mock kernel: the report's three cylinders in a row, where Right
//! touches only Bridge and Bridge is suppressed while the option `a` is
//! above 0. Right's failure is a warning of the component's feature, in the
//! command's answer and in the `components` query, whether the design is
//! placed with options (Edit Options, an option bound to a parameter, two
//! components of the same values) or as a plain link (inserted, updated,
//! saved and opened without its file). A suppressed feature is none, and a
//! design left without a body fails as before.
//!
//! The answers of the other readings are in `api`'s
//! `linked_failed_bodies_7200_tests.rs`; the report's star knob, whose lobes
//! need real cylinders, in `cli.source_failures_reported`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const FILE: &str = "three-cylinders.mitcad";
const RIGHT: &str = "Right in three-cylinders could not be built: ";

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.joins_by_bounds.set(true);
    kernel
}

/// The report's design (its cylinders 20 mm across, as the mock's boxes
/// start at a cylinder's centre) with `a`, in millimetres; Left goes too
/// above 2 mm. `right`: Right is suppressed.
fn cylinders(a: f64, right: bool) -> String {
    let cylinder = |uid: &str, name: &str, x: f64, operation: &str| {
        json!({"uid": uid, "name": name, "type": "cylinder", "plane": "xy", "center": [x, 0.0],
               "diameter": "D", "height": "h", "operation": operation})
    };
    let mut features = [
        cylinder("F1", "Left", 0.0, "new_body"),
        cylinder("F2", "Bridge", 8.0, "join"),
        cylinder("F3", "Right", 16.0, "join"),
    ];
    features[0]["suppressed_when"] = json!("a > 2 mm");
    features[1]["suppressed_when"] = json!("a > 0 mm");
    if right {
        features[2]["suppressed"] = json!(true);
    }
    let length = |name: &str, value: f64| {
        json!({"name": name, "expression": format!("{value} mm"), "unit": "mm",
               "value": value, "comment": ""})
    };
    json!({"format": "mitcad", "version": 2, "units": {"length": "mm", "angle": "deg"},
           "parameters": [length("a", a), length("D", 20.0), length("h", 5.0)],
           "features": features,
           "bodies": [{"uid": "F1.b0", "name": "Body1"}],
           "configurations": {"options": ["a"], "rows": []}})
    .to_string()
}

/// A design file in a folder of its own and an assembly that places it.
struct Assembly {
    dir: PathBuf,
    doc: Document<MockKernel>,
}

impl Assembly {
    fn new(name: &str, source: &str) -> Self {
        let dir = unique_temp_dir(name);
        std::fs::write(dir.join(FILE), source).unwrap();
        Self {
            dir,
            doc: Document::new(kernel()),
        }
    }

    fn run(&mut self, command: Value) -> Value {
        let text = command.to_string();
        match self.doc.command(&text) {
            Ok(answer) => serde_json::from_str(&answer).unwrap(),
            Err(e) => panic!("{text}: {e}"),
        }
    }

    fn query(&self, query: &Value) -> Value {
        serde_json::from_str(&self.doc.query(&query.to_string()).unwrap()).unwrap()
    }

    fn insert(&mut self, parameters: Option<Value>) -> Value {
        let mut insert = json!({"cmd": "insert_component", "path": FILE, "link": true,
                                "base": self.dir.to_string_lossy()});
        if let Some(parameters) = parameters {
            insert["parameters"] = parameters;
        }
        self.run(insert)
    }

    fn update(&mut self) -> Value {
        let base = self.dir.to_string_lossy().into_owned();
        self.run(json!({"cmd": "update_link", "base": base}))
    }

    /// What failed in the source of `component` by the `components` query,
    /// which the warnings of the feature it names must say too, in the
    /// `timeline` query; and the shape of its body.
    fn state(&self, component: &str) -> (Vec<String>, String) {
        let components = self.query(&json!({"query": "components"}));
        let row = components["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["uid"] == component)
            .unwrap_or_else(|| panic!("{components}"));
        let failed: Vec<String> = row["source_failures"]["failures"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let source = row["source_failures"]["source"].as_str().unwrap();
                let (feature, message) = (&f["feature"], &f["message"]);
                format!(
                    "{} in {source} could not be built: {}",
                    feature.as_str().unwrap(),
                    message.as_str().unwrap()
                )
            })
            .collect();
        let timeline = self.query(&json!({"query": "timeline"}));
        let warned: Vec<&Value> = timeline["features"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["component"] == component && !warnings(f).is_empty())
            .collect();
        if failed.is_empty() {
            assert!(warned.is_empty(), "{warned:?}");
        } else {
            assert_eq!(warned.len(), 1, "{timeline}");
            assert_eq!(warned[0]["uid"], row["source_failures"]["feature"]);
            assert_eq!(warnings(warned[0]), failed);
        }
        let bodies = self.doc.component_bodies(component.parse().unwrap());
        assert_eq!(bodies.len(), 1, "{component}");
        let shape = self.doc.body_shape(bodies[0]).unwrap();
        (failed, shape.history.clone())
    }

    /// Whether Right failed there: named once, with its reason.
    fn right_failed(&self, component: &str) -> bool {
        let (failed, _) = self.state(component);
        match failed.as_slice() {
            [] => false,
            [one] => {
                assert!(one.starts_with(RIGHT), "{one}");
                assert!(one.contains("does not touch any participant body"), "{one}");
                true
            }
            _ => panic!("{failed:?}"),
        }
    }
}

fn texts(list: &Value) -> Vec<String> {
    let list = list.as_array().into_iter().flatten();
    list.map(|text| text.as_str().unwrap().to_owned()).collect()
}

/// The warnings of a feature of the `timeline` query: among its `notices`.
fn warnings(feature: &Value) -> Vec<String> {
    let notices = feature["notices"].as_array().into_iter().flatten();
    notices
        .filter(|notice| notice["level"] == "warning")
        .map(|notice| notice["message"].as_str().unwrap().to_owned())
        .collect()
}

fn component(answer: &Value) -> String {
    answer["component"].as_str().unwrap().to_owned()
}

/// Whether the answer names Right, which it does only once.
fn told(answer: &Value) -> bool {
    let lists = ["messages", "link_messages", "warnings"];
    let lines: Vec<String> = lists.iter().flat_map(|k| texts(&answer[*k])).collect();
    let named = lines.iter().filter(|line| line.contains(RIGHT)).count();
    assert!(named <= 1, "{answer}");
    named == 1
}

fn write(dir: &Path, text: &str) {
    std::fs::write(dir.join(FILE), text).unwrap();
}

#[test]
fn a_part_with_options_warns_while_a_feature_of_its_source_fails() {
    let mut a = Assembly::new("7658-options", &cylinders(0.0, false));
    let inserted = a.insert(Some(json!({"a": "0 mm"})));
    let part = component(&inserted);
    assert!(!told(&inserted) && !a.right_failed(&part), "{inserted}");
    let (_, whole) = a.state(&part);

    // Edit Options, there and back.
    let set = |value: &str| {
        json!({"cmd": "set_component_parameters", "component": part.clone(),
               "parameters": {"a": value}})
    };
    let changed = a.run(set("1 mm"));
    assert!(told(&changed) && a.right_failed(&part), "{changed}");
    let (failed, short) = a.state(&part);
    assert_ne!(short, whole);
    a.run(json!({"cmd": "undo"}));
    assert_eq!(a.state(&part), (Vec::new(), whole.clone()));
    a.run(json!({"cmd": "redo"}));
    assert_eq!(a.state(&part), (failed.clone(), short.clone()));
    let back = a.run(set("0 mm"));
    assert!(!told(&back), "{back}");
    assert_eq!(a.state(&part), (Vec::new(), whole.clone()));

    // Bound to a parameter of the assembly.
    a.run(json!({"cmd": "add_parameter", "name": "Gap", "expression": "0 mm"}));
    a.run(set("Gap"));
    let gap = |value: &str| json!({"cmd": "set_parameter", "name": "Gap", "expression": value});
    let followed = a.run(gap("1 mm"));
    assert!(told(&followed), "{followed}");
    assert_eq!(a.state(&part), (failed.clone(), short.clone()));
    a.run(json!({"cmd": "undo"}));
    assert_eq!(a.state(&part), (Vec::new(), whole));
    a.run(json!({"cmd": "redo"}));
    assert_eq!(a.state(&part), (failed, short));

    // Without a body left the part fails as before, with no warning.
    a.run(gap("3 mm"));
    let feature = a.doc.component_options(part.parse().unwrap()).unwrap().part;
    let error = a
        .doc
        .status(feature)
        .and_then(|s| s.error().map(|e| e.to_string()));
    let error = error.expect("a part without bodies fails");
    assert!(
        error.contains("its design builds no bodies (Right: "),
        "{error}"
    );
    assert_eq!(a.doc.source_failures(part.parse().unwrap()), None);
    remove_temp(&a.dir);
}

/// Bound and typed, the same values make two components, whose source is
/// evaluated once.
#[test]
fn two_components_of_the_same_failing_values_both_warn() {
    let mut a = Assembly::new("7658-two", &cylinders(0.0, false));
    a.run(json!({"cmd": "add_parameter", "name": "Gap", "expression": "1 mm"}));
    let typed = a.insert(Some(json!({"a": "1 mm"})));
    let bound = a.insert(Some(json!({"a": "Gap"})));
    assert_ne!(component(&typed), component(&bound));
    // Another occurrence of the first is told of it too.
    let again = a.insert(Some(json!({"a": "1 mm"})));
    assert_eq!(component(&typed), component(&again));
    for answer in [&typed, &bound, &again] {
        assert!(told(answer), "{answer}");
        assert!(a.right_failed(&component(answer)), "{answer}");
    }
    remove_temp(&a.dir);
}

#[test]
fn a_plain_link_warns_until_an_update_repairs_its_design() {
    let mut a = Assembly::new("7658-link", &cylinders(1.0, false));
    let inserted = a.insert(None);
    let part = component(&inserted);
    assert!(told(&inserted) && a.right_failed(&part), "{inserted}");
    let failed = a.state(&part);

    // Saved and opened, its design's file gone: the warning is there.
    let file = a.dir.join("assembly.mitcad");
    let text = a.doc.to_json();
    std::fs::rename(a.dir.join(FILE), a.dir.join("elsewhere.mitcad")).unwrap();
    a.doc = Document::from_json_at(&text, &file, kernel()).unwrap();
    a.doc.recompute();
    assert_eq!(a.state(&part), failed);
    assert_eq!(a.doc.to_json(), text);

    // Repaired, and failing again.
    write(&a.dir, &cylinders(0.0, false));
    let repaired = a.update();
    assert_eq!(repaired["updated"], json!([part]), "{repaired}");
    assert!(!told(&repaired) && !a.right_failed(&part), "{repaired}");
    assert!(!a.doc.to_json().contains("linked_failures"));
    a.run(json!({"cmd": "undo"}));
    assert_eq!(a.state(&part), failed);
    a.run(json!({"cmd": "redo"}));
    assert!(!a.right_failed(&part));
    write(&a.dir, &cylinders(1.0, false));
    let broken = a.update();
    assert!(told(&broken) && a.right_failed(&part), "{broken}");

    // Only suppressed, it did not fail.
    write(&a.dir, &cylinders(1.0, true));
    let suppressed = a.update();
    assert_eq!(suppressed["updated"], json!([part]), "{suppressed}");
    assert!(!told(&suppressed) && !a.right_failed(&part), "{suppressed}");
    assert_eq!(a.state(&part).1, failed.1);
    remove_temp(&a.dir);
}
