// SPDX-License-Identifier: MIT
//! Directions, axes and coordinate systems taken from a part's sketch and
//! construction plane where the part is placed in a sub-assembly, through
//! Save Component as Design with Replace and Discard History with Flatten
//! (mitcad#6659), with the mock kernel. The part is placed beside the
//! sub-assembly too, so its features stay in the design and only the
//! placement goes: an analysis, an explode view and a study read the same
//! lines and planes afterwards, and what was picked beside the sub-assembly
//! stays as it was. (A part placed in it alone: `replaced_stores_6512_tests.rs`
//! and `studies_follow_6512_tests.rs`.)

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The numbers in a value, in its order.
fn numbers(value: &Value, out: &mut Vec<f64>) {
    match value {
        Value::Number(n) => out.extend(n.as_f64()),
        Value::Array(items) => items.iter().for_each(|v| numbers(v, out)),
        Value::Object(fields) => fields.values().for_each(|v| numbers(v, out)),
        _ => {}
    }
}

fn same_numbers(now: &Value, was: &Value) -> bool {
    let [mut a, mut b] = [Vec::new(), Vec::new()];
    numbers(now, &mut a);
    numbers(was, &mut b);
    !b.is_empty() && a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// The ways a component takes its parts' bodies in.
#[derive(Debug, Clone, Copy)]
enum Way {
    Replace,
    Flatten,
}

/// A rail in `Sub`, which is placed twice, and once more beside it, every
/// time turned otherwise.
struct Rig {
    doc: Doc,
    sub: ComponentUid,
    /// The placements of `Sub`.
    places: [OccurrenceUid; 2],
    /// The rail in `Sub`, and beside it.
    rail: OccurrenceUid,
    beside: OccurrenceUid,
    body: BodyUid,
    plane: FeatureUid,
    /// A sketch line of the rail, as a reference names it.
    line: Value,
    system: FeatureUid,
    /// Where the link's design is saved.
    dir: PathBuf,
}

impl Rig {
    fn new(name: &str) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.box_face_outlines.set(true);
        kernel.measures_selections.set(true);
        kernel.lists_geometry.set(true);
        let turned = |axis: [f64; 3], angle: f64, to: [f64; 3]| {
            Transform::translation(to).after(&Transform::rotation([0.0; 3], axis, angle).unwrap())
        };
        let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let (sub, first) = doc
            .create_component(Some("Sub"), turned(z, 0.4, [50.0, 0.0, 0.0]), true)
            .unwrap();
        let (_, rail) = doc
            .create_component(Some("Rail"), turned(z, 0.5, [140.0, 0.0, 0.0]), true)
            .unwrap();
        let mut add = |def: Value| -> FeatureUid {
            let made = run(&mut doc, json!({"cmd": "add_feature", "def": def}));
            made["uid"].as_str().unwrap().parse().unwrap()
        };
        let made = add(
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 420,
                               "width": 30, "height": 30, "operation": "new_body"}),
        );
        let plane = add(json!({"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "yz", "distance": 25}}));
        let sketch = add(json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [10, 5]},
            {"id": "p2", "type": "point", "at": [10, 45]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}));
        let system = add(json!({"type": "coordinate_system", "origin": {"point": [5, 6, 7]}}));
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let second = doc
            .copy_occurrence(first, Some(turned(y, 0.7, [0.0, 1000.0, 0.0])))
            .unwrap();
        let beside = doc
            .copy_occurrence(rail, Some(turned(x, 1.1, [0.0, -500.0, 0.0])))
            .unwrap();
        Self {
            doc,
            sub,
            places: [first, second],
            rail,
            beside,
            body: BodyUid::new(made, 0),
            plane,
            line: json!({"sketch": sketch, "curve": "c3"}),
            system,
            dir: unique_temp_dir(name),
        }
    }

    /// The rail's place through the second placement of `Sub`.
    fn inside(&self) -> String {
        format!("{}/{}", self.places[1], self.rail)
    }

    /// Sections on the plane, turned about the line, and a pull direction
    /// along it, in `Sub`; then a section on the plane beside it.
    fn analyse(&mut self) {
        let (inside, beside) = (self.inside(), self.beside);
        let (plane, line) = (self.plane, self.line.clone());
        for def in [
            json!({"type": "section", "plane": plane, "occurrence": inside, "offset": 3}),
            json!({"type": "section", "plane": plane, "occurrence": inside, "axis": line,
                   "axis_occurrence": inside, "angle": 0.3}),
            json!({"type": "draft", "bodies": [self.body], "pull": line, "occurrence": inside}),
            json!({"type": "section", "plane": plane, "occurrence": beside}),
        ] {
            run(&mut self.doc, json!({"cmd": "add_analysis", "def": def}));
        }
    }

    /// A step of the design's view along the line and about the plane's
    /// normal in `Sub`, one along the line beside it, and a step of a view
    /// of `Sub` itself.
    fn explode(&mut self) {
        let (inside, beside, rail) = (self.inside(), self.beside, self.rail);
        let (plane, line) = (self.plane, self.line.clone());
        run(
            &mut self.doc,
            json!({"cmd": "add_explode_view", "name": "Apart", "steps": [
                {"occurrences": [self.places[0]], "distance": 40,
                 "direction": {"occurrence": inside, "geometry": line},
                 "angle": 30, "axis": {"occurrence": inside, "geometry": plane}},
                {"occurrences": [beside], "distance": 20,
                 "direction": {"occurrence": beside, "geometry": line}}]}),
        );
        run(
            &mut self.doc,
            json!({"cmd": "add_explode_view", "name": "Inside", "component": "Sub", "steps": [
                {"occurrences": [rail], "distance": 30,
                 "direction": {"occurrence": rail, "geometry": line}}]}),
        );
    }

    /// A study of the rail in `Sub`: a guide and a force in the rail's
    /// coordinate system, a force along the line, and one along the plane's
    /// normal and a rotation about the line that name no occurrence, so
    /// that they stand at the rail's first placement, as the system does.
    /// The last force is along the line beside `Sub`.
    fn study(&mut self) {
        let (inside, beside) = (self.inside(), self.beside);
        let (plane, line, system) = (self.plane, self.line.clone(), self.system);
        let face = |role: &str| json!([format!("{}:{role}", self.body.feature)]);
        let loads = json!([
            {"name": "Tip", "faces": face("side1"), "type": "force", "force": [10, 20, 30],
             "frame": {"coordinate_system": system}},
            {"name": "Pull", "faces": face("top"), "type": "force", "force": [0, 0, 50],
             "direction": {"type": "along", "reference": line, "occurrence": inside}},
            {"name": "Lean", "faces": face("top"), "type": "force", "force": [0, 0, 60],
             "direction": {"type": "along", "reference": plane}},
            {"name": "Spin", "type": "rotation", "speed": 100,
             "axis": {"origin": [0, 0, 0], "direction": [0, 0, 1]},
             "axis_reference": {"reference": line}},
            {"name": "Aside", "faces": face("top"), "type": "force", "force": [0, 0, 70],
             "direction": {"type": "along", "reference": line, "occurrence": beside}}]);
        let supports = json!([
            {"name": "Wall", "faces": face("side3"), "type": "fixed"},
            {"name": "Guide", "faces": face("bottom"), "type": "displacement", "x": 0,
             "frame": {"coordinate_system": system}}]);
        run(
            &mut self.doc,
            json!({"cmd": "add_simulation_study", "name": "Frame", "auto_contacts": false,
                   "bodies": [{"body": self.body, "occurrence": inside}],
                   "supports": supports, "loads": loads}),
        );
    }

    /// What the analyses, the steps and the study's loads and supports read,
    /// each with its name, in the design (a view of `Sub`: in `Sub`).
    fn read(&self) -> Vec<(String, Value)> {
        let mut read = Vec::new();
        let analyses = self.doc.query(r#"{"query": "analyses"}"#).unwrap();
        let analyses: Value = serde_json::from_str(&analyses).unwrap();
        for (i, analysis) in list(&analyses).iter().enumerate() {
            assert_eq!(analysis["error"], Value::Null, "{analysis}");
            let shown = match &analysis["section"] {
                Value::Null => &analysis["pull_direction"],
                section => section,
            };
            read.push((format!("analysis {i}"), shown.clone()));
        }
        for view in self.doc.explode_views() {
            for (i, step) in view.steps.iter().enumerate() {
                for axis in [&step.direction, &step.axis].into_iter().flatten() {
                    let name = format!("step {i} of {}", view.name);
                    let found = self.doc.explode_axis(view.component, axis);
                    read.push((
                        name,
                        json!(found.unwrap_or_else(|e| panic!("{axis:?}: {e}"))),
                    ));
                }
            }
        }
        for study in self.doc.simulation_studies() {
            let placed = self.doc.simulation_study_in_design(study);
            for load in &placed.loads {
                assert!(
                    load.frame.is_none()
                        && load.direction.is_none()
                        && load.axis_reference.is_none(),
                    "{load:?}"
                );
                read.push((load.name.clone(), json!(load.kind)));
            }
            let guide = &placed.supports[1];
            assert!(guide.frame.is_none(), "{guide:?}");
            read.push((guide.name.clone(), json!(guide.kind)));
        }
        read
    }

    /// The analyses, the explode views and the studies as the design keeps
    /// them.
    fn kept(&self) -> [Value; 3] {
        let file: Value = serde_json::from_str(&self.doc.to_json()).unwrap();
        [
            file["analyses"].clone(),
            file["explode_views"].clone(),
            json!(self.doc.simulation_studies()),
        ]
    }

    fn take_in(&mut self, way: Way) {
        let command = match way {
            Way::Replace => json!({"cmd": "save_component_as_design", "component": "Sub",
                "path": self.dir.join("Sub.mitcad"), "base": self.dir, "replace": true}),
            Way::Flatten => {
                json!({"cmd": "discard_history", "component": "Sub", "flatten": true})
            }
        };
        run(&mut self.doc, command);
        // The rail's features stay, for the rail beside `Sub` only.
        assert!(self.doc.feature(self.plane).is_some(), "{way:?}");
        assert!(self.doc.assembly().occurrence(self.rail).is_none());
        assert_eq!(self.doc.assembly().children(self.sub).count(), 0);
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn directions_read_at_a_placement_that_goes_stay_where_they_were() {
    for way in [Way::Replace, Way::Flatten] {
        let mut rig = Rig::new("6659-directions");
        rig.analyse();
        rig.explode();
        rig.study();
        let (was, before) = (rig.kept(), rig.read());
        // Four analyses, four directions of steps, five loads and a guide.
        assert_eq!(before.len(), 14, "{before:?}");
        // The line is elsewhere in the rail beside `Sub`.
        assert!(!same_numbers(&before[4].1, &before[6].1), "{before:?}");

        rig.take_in(way);
        let after = rig.read();
        assert_eq!(after.len(), before.len(), "{way:?}: {after:?}");
        for ((name, now), (_, was)) in after.iter().zip(&before) {
            assert!(
                same_numbers(now, was),
                "{way:?}, {name}: {now} is not {was}"
            );
        }

        let [analyses, views, studies] = rig.kept();
        let [first, second] = rig.places;
        // They are read at the placements of `Sub` now.
        assert_eq!(analyses[1]["occurrence"], json!(second), "{analyses}");
        assert_eq!(analyses[1]["axis_occurrence"], json!(second), "{analyses}");
        assert_eq!(views[0]["steps"][0]["axis"]["occurrence"], json!(second));
        let inside = &views[1]["steps"][0]["direction"];
        assert!(inside.get("occurrence").is_none(), "{inside}");
        let loads = &studies[0]["loads"];
        assert_eq!(loads[0]["frame"], json!({"occurrence": first}), "{loads}");
        assert_eq!(loads[1]["direction"]["occurrence"], json!(second));
        assert_eq!(loads[2]["direction"]["occurrence"], json!(first));
        assert_eq!(loads[3]["axis_reference"]["occurrence"], json!(first));
        // What was picked beside it follows the rail there, as before.
        assert_eq!(analyses[3], was[0][3], "{way:?}");
        assert_eq!(
            views[0]["steps"][1]["direction"],
            was[1][0]["steps"][1]["direction"]
        );
        assert_eq!(loads[4]["direction"], was[2][0]["loads"][4]["direction"]);

        rig.doc.undo().unwrap();
        assert_eq!(rig.kept(), was, "{way:?}");
        assert_eq!(rig.read(), before, "{way:?}");
    }
}
