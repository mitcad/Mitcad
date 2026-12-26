// SPDX-License-Identifier: MIT
//! The points CAM operations take from a part's sketch and construction
//! points stay where they were through Save Component as Design with Replace
//! and Discard History with Flatten (mitcad#6681), with the mock kernel: a
//! drilling's holes (a sketch point, a construction point, the center of a
//! sketch's circle), an entry position, a predrill position, a placed tab, a
//! Round Finishing's center and the place of a typed text. The part is
//! placed in a sub-assembly alone, or beside it too, where its features stay
//! in the design and only the placement goes. What is machined is the
//! design's own, so that only the points are the part's; the toolpaths are
//! compared before, after and after Undo.
//!
//! On a nest's sheet a drilled point goes with the copies of its part, and
//! not with those of the other part the component took in, also after the
//! operation is edited as its panel does and after the design takes the
//! component in too.
//!
//! The placements are quarter turns by whole millimetres, so that the
//! arithmetic is exact and the toolpaths the same.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::assembly::inverse;
use mitcad_model::exchange::TriangleMesh;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// Where the points are in the design, all at the machined bodies' top.
const HOLE: [f64; 2] = [10.0, 30.0];
const PIN: [f64; 2] = [50.0, 20.0];
const RING: [f64; 2] = [45.0, 10.0];
const ENTRY: [f64; 2] = [22.0, -10.0];
const PREDRILL: [f64; 2] = [12.0, 15.0];
const TAB: [f64; 2] = [40.0, 0.0];
const TEXT: [f64; 2] = [10.0, 20.0];
const CENTER: [f64; 2] = [107.0, 6.0];
const TOP: f64 = 10.0;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc.query(&query.to_string());
    serde_json::from_str(&answer.unwrap_or_else(|e| panic!("{query}: {e}"))).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn point_of(value: &Value) -> [f64; 3] {
    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"))
}

fn add_feature(doc: &mut Doc, def: Value) -> FeatureUid {
    let made = run(doc, json!({"cmd": "add_feature", "def": def}));
    made["uid"].as_str().unwrap().parse().unwrap()
}

/// A quarter turn about Z, then a move.
fn quarter(to: [f64; 3]) -> Transform {
    Transform {
        linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        translation: to,
    }
}

/// The ways a component takes its parts' bodies in.
#[derive(Debug, Clone, Copy)]
enum Way {
    Replace,
    Flatten,
}

fn take_in(doc: &mut Doc, way: Way, dir: &std::path::Path) {
    let command = match way {
        Way::Replace => json!({"cmd": "save_component_as_design", "component": "Sub",
            "path": dir.join("Sub.mitcad"), "base": dir, "replace": true}),
        Way::Flatten => json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
    };
    run(doc, command);
}

fn router() -> Value {
    let tool = |number: u32, shape: Value, diameter: f64| {
        json!({"number": number, "shape": shape, "diameter": diameter, "flute_length": 20,
               "length": 40, "cutting": {"spindle_rpm": 18000, "feed": 1000, "plunge_feed": 250}})
    };
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router", "controller": "grbl",
            "travel": {"min": [-100, -100, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            tool(1, json!({"kind": "flat"}), 5.0),
            tool(2, json!({"kind": "drill", "point_angle": 118}), 5.0),
            tool(3, json!({"kind": "engraver", "angle": 90, "tip_diameter": 0}), 6.0),
            tool(4, json!({"kind": "ball"}), 6.0),
        ]}
    })
}

/// A dome over the 20 x 16 block at x = 100: a sphere of radius 25 with its
/// top in the block's middle, a grid of 2 mm.
fn dome_mesh() -> TriangleMesh {
    let (nx, ny) = (10u32, 8u32);
    let mut mesh = TriangleMesh::default();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (f64::from(i) * 2.0, f64::from(j) * 2.0);
            let r2 = (x - 10.0).powi(2) + (y - 8.0).powi(2);
            let z = TOP - 25.0 + (625.0 - r2).sqrt();
            mesh.vertices.push([100.0 + x, y, z]);
        }
    }
    let at = |i: u32, j: u32| j * (nx + 1) + i;
    for j in 0..ny {
        for i in 0..nx {
            mesh.triangles
                .push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            mesh.triangles
                .push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    mesh
}

/// Where an operation's moves end, as the toolpaths query gives it.
fn ends(operation: &Value) -> Vec<[f64; 3]> {
    assert_eq!(operation["error"], Value::Null, "{operation}");
    let moves = list(&operation["toolpath"]["moves"]).iter();
    let ends: Vec<_> = moves.filter_map(|m| m.get("to").map(point_of)).collect();
    assert!(!ends.is_empty(), "{operation}");
    ends
}

/// Where the moves of each operation end, with its name.
type Cuts = Vec<(String, Vec<[f64; 3]>)>;

/// The setups' operations, as the toolpaths query computes them now.
fn cuts(doc: &Doc) -> Cuts {
    let mut out = Vec::new();
    for setup in list(&query(doc, json!({"query": "cam_setups"}))["setups"]) {
        let paths = query(doc, json!({"query": "cam_toolpaths", "setup": setup["id"]}));
        for operation in list(&paths["operations"]) {
            out.push((operation["name"].to_string(), ends(operation)));
        }
    }
    out
}

#[track_caller]
fn assert_same_cuts(now: &Cuts, was: &Cuts, after: &str) {
    assert_eq!(now.len(), was.len(), "{after}");
    for ((name, now), (_, was)) in now.iter().zip(was) {
        assert_eq!(now.len(), was.len(), "{after}, {name}");
        for (a, b) in now.iter().zip(was) {
            let near = a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
            assert!(near, "{after}, {name}: {a:?} is not {b:?}");
        }
    }
}

/// The setups as the design keeps them.
fn kept(doc: &Doc) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["cam"]["setups"].clone()
}

/// The points of an operation as the design keeps it, in the order of its
/// fields.
fn points(operation: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for field in ["inputs", "entry_positions", "predrill_positions"] {
        out.extend_from_slice(list(&operation[field]));
    }
    out.extend_from_slice(list(&operation["tabs"]["positions"]));
    out.extend(operation["kind"].get("center").cloned());
    out.retain(|input| input["kind"] == "point" || input["kind"] == "text");
    out
}

/// Blocks of the design itself to machine, and a rail in `Sub`, placed
/// twice, whose points are where the operations take them from through its
/// second placement.
struct Rig {
    doc: Doc,
    /// The second placement of `Sub`, the rail in it and beside it.
    place: OccurrenceUid,
    rail: OccurrenceUid,
    beside: bool,
    /// The rail's construction point.
    pin: FeatureUid,
    dir: PathBuf,
}

impl Rig {
    fn new(name: &str, beside: bool) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.box_face_outlines.set(true);
        // A block (F2) with a pocket's outline (F3) on it, and one with a
        // dome (F5).
        let rectangle = |sketch: &str, corner: [f64; 2], width: f64, height: f64| {
            json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
                   "width": width, "height": height})
        };
        let extruded = |sketch: &str| {
            json!({"cmd": "add_feature", "def": {
                "type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
                "extent": {"type": "distance", "distance": TOP}, "operation": "new_body"}})
        };
        run(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                rectangle("F1", [0.0, 0.0], 60.0, 40.0),
                extruded("F1"),
                {"cmd": "sketch.create"},
                rectangle("F3", [5.0, 8.0], 36.0, 24.0),
                {"cmd": "sketch.create"},
                rectangle("F4", [100.0, 0.0], 20.0, 16.0),
                extruded("F4"),
                {"cmd": "cam_machine_put", "machine": router()},
            ]),
        );
        let dome: BodyUid = "F5.b0".parse().unwrap();
        let shape = doc.body_shape(dome).unwrap().clone();
        doc.kernel()
            .shape_meshes
            .borrow_mut()
            .insert(shape.history.clone(), dome_mesh());

        let (_, first) = doc
            .create_component(Some("Sub"), Transform::translation([0.0, 500.0, 0.0]), true)
            .unwrap();
        let in_sub = quarter([140.0, 30.0, TOP]);
        let (_, rail) = doc.create_component(Some("Rail"), in_sub, true).unwrap();
        let second = quarter([200.0, 1000.0, 0.0]);
        let into = inverse(&second.after(&in_sub));
        let local = |at: [f64; 2]| into.apply_point([at[0], at[1], TOP]);
        add_feature(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 60, "width": 30,
                   "height": 20, "operation": "new_body"}),
        );
        let pin = local(PIN);
        let pin = add_feature(
            &mut doc,
            json!({"type": "construction_point", "definition": {"type": "fixed", "point": pin}}),
        );
        let mut entities: Vec<Value> = [HOLE, ENTRY, PREDRILL, TAB, TEXT, CENTER, RING]
            .iter()
            .zip(1..)
            .map(|(at, id)| {
                let [x, y, z] = local(*at);
                assert!(z.abs() < 1e-12, "on the sketch's plane");
                json!({"id": format!("p{id}"), "type": "point", "at": [x, y]})
            })
            .collect();
        entities.push(json!({"id": "c8", "type": "circle", "center": "p7", "radius": 2}));
        let sketch = add_feature(
            &mut doc,
            json!({"type": "sketch", "plane": "xy", "entities": entities}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let place = doc.copy_occurrence(first, Some(second)).unwrap();
        if beside {
            let aside = Transform::translation([0.0, -500.0, 0.0]);
            doc.copy_occurrence(rail, Some(aside)).unwrap();
        }
        let mut rig = Self {
            doc,
            place,
            rail,
            beside,
            pin,
            dir: unique_temp_dir(name),
        };
        rig.fill(sketch);
        rig
    }

    /// The operations, each with its points on the rail.
    fn fill(&mut self, sketch: FeatureUid) {
        let inside = format!("{}/{}", self.place, self.rail);
        let on = |at: Value| json!({"kind": "point", "at": at, "occurrence": inside.clone()});
        let dot = |id: &str| on(json!({"sketch": sketch, "point": id}));
        let region = |sketch: &str| json!([{"kind": "region", "sketch": sketch, "region": R}]);
        for body in ["F2.b0", "F5.b0"] {
            let top = if body == "F2.b0" { 0 } else { 1 };
            run(
                &mut self.doc,
                json!({"cmd": "cam_setup_add", "setup": {
                    "bodies": [body], "stock": {"kind": "around_bodies", "side": 4, "top": top}}}),
            );
        }
        let flat = [
            json!({"kind": {"type": "drill"}, "tool": 2, "depths": {"bottom": -5},
                   "inputs": [dot("p1"), on(json!(self.pin)),
                              on(json!({"sketch": sketch, "curve": "c8"}))]}),
            json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
                   "inputs": region("F1"), "depths": {"bottom": -6}, "lead": {"radius": 2},
                   "entry_positions": [dot("p2")]}),
            json!({"kind": {"type": "adaptive", "max_engagement": 80}, "tool": 1,
                   "inputs": region("F3"), "entry": {"kind": "helix", "angle": "3 deg"},
                   "depths": {"bottom": -3, "step_down": 4}, "predrill_positions": [dot("p3")]}),
            json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
                   "inputs": region("F1"), "depths": {"bottom": -4, "step_down": 4},
                   "tabs": {"positions": [dot("p4")], "width": 4, "height": 1}}),
            json!({"kind": {"type": "v_carve"}, "tool": 3, "depths": {"top": 0},
                   "inputs": [{"kind": "text", "text": {"words": "M", "height": 10},
                               "at": {"sketch": sketch, "point": "p5"}, "occurrence": inside}]}),
        ];
        let round = json!({"kind": {"type": "round_finish", "pattern": "spiral",
                                    "outside_in": true, "slope": 80.0, "center": dot("p6")},
                           "tool": 4, "stepover": 1, "direction": "conventional"});
        for (setup, operation) in flat.into_iter().map(|op| (1usize, op)).chain([(2, round)]) {
            // (The setups' and the operations' ids are one count.)
            let setups = query(&self.doc, json!({"query": "cam_setups"}));
            let id = &setups["setups"][setup - 1]["id"];
            run(
                &mut self.doc,
                json!({"cmd": "cam_operation_add", "setup": id, "operation": operation}),
            );
        }
    }

    /// The operations' cuts, each going where its points are.
    #[track_caller]
    fn read(&self) -> Cuts {
        let cuts = cuts(&self.doc);
        assert_eq!(cuts.len(), 6);
        let setups = query(&self.doc, json!({"query": "cam_setups"}));
        let zeros: Vec<[f64; 3]> = list(&setups["setups"])
            .iter()
            .map(|setup| point_of(&setup["work"]["origin"]))
            .collect();
        // By operation: a point, and how near it a move ends. The outlines'
        // corners are farther away.
        for (operation, at, within) in [
            (0, HOLE, 1e-6),
            (0, PIN, 1e-6),
            (0, RING, 1e-6),
            (1, ENTRY, 7.6),
            (2, PREDRILL, 1e-6),
            (3, TAB, 8.0),
            (4, TEXT, 4.0),
            (5, CENTER, 1e-6),
        ] {
            let zero = zeros[usize::from(operation == 5)];
            let (name, moves) = &cuts[operation];
            let near = moves
                .iter()
                .any(|to| (to[0] + zero[0] - at[0]).hypot(to[1] + zero[1] - at[1]) <= within);
            assert!(near, "{name} does not go to {at:?}");
        }
        cuts
    }

    /// Takes the rail in: the operations cut where they did, their points
    /// fixed in the coordinates of `Sub`, and Undo puts back what was kept.
    fn check(&mut self, way: Way) {
        let (was, before) = (kept(&self.doc), self.read());
        take_in(&mut self.doc, way, &self.dir);
        assert!(self.doc.assembly().occurrence(self.rail).is_none());
        // The rail's features stay for the rail beside `Sub` only.
        assert_eq!(self.doc.feature(self.pin).is_some(), self.beside, "{way:?}");
        assert_same_cuts(&self.read(), &before, &format!("{way:?}"));

        let now = kept(&self.doc);
        let mut fixed = 0;
        for operation in list(&now)
            .iter()
            .flat_map(|setup| list(&setup["operations"]))
        {
            for point in points(operation) {
                assert_eq!(point["occurrence"], json!(self.place), "{way:?}: {point}");
                assert_eq!(list(&point["at"]["point"]).len(), 3, "{way:?}: {point}");
                fixed += 1;
            }
        }
        assert_eq!(fixed, 8, "{way:?}: {now}");

        self.doc.undo().unwrap();
        assert_eq!(kept(&self.doc), was, "{way:?}");
        assert_same_cuts(&self.read(), &before, &format!("Undo of {way:?}"));
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn operation_points_stay_when_the_component_is_replaced_with_a_link() {
    Rig::new("6681-link", false).check(Way::Replace);
}

#[test]
fn operation_points_stay_when_the_component_is_linked_and_the_part_is_elsewhere_too() {
    Rig::new("6681-link-beside", true).check(Way::Replace);
}

#[test]
fn operation_points_stay_when_the_component_is_flattened() {
    Rig::new("6681-flat", false).check(Way::Flatten);
}

#[test]
fn operation_points_stay_when_the_component_is_flattened_and_the_part_is_elsewhere_too() {
    Rig::new("6681-flat-beside", true).check(Way::Flatten);
}

/// Two boards of `Sub`, both nested; the drilling is picked on a point of
/// the first board's sketch.
#[test]
fn a_nested_parts_drilled_point_stays_on_its_own_copies() {
    let dir = unique_temp_dir("6681-nest");
    for way in [Way::Replace, Way::Flatten] {
        let mut doc: Doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.box_face_outlines.set(true);
        let (_, sub) = doc
            .create_component(Some("Sub"), quarter([200.0, 0.0, 0.0]), true)
            .unwrap();
        let sub_component = doc.active_component();
        let mut parts = Vec::new();
        let mut hole = Value::Null;
        for (name, x) in [("Drilled", 0.0), ("Plain", 100.0)] {
            doc.activate_component(sub_component).unwrap();
            let (_, board) = doc
                .create_component(Some(name), quarter([x, 50.0, 0.0]), true)
                .unwrap();
            let made = add_feature(
                &mut doc,
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 60,
                       "width": 40, "height": 10, "operation": "new_body"}),
            );
            let occurrence = format!("{sub}/{board}");
            parts.push(
                json!({"body": BodyUid::new(made, 0), "occurrence": occurrence,
                              "count": 2}),
            );
            if hole.is_null() {
                let sketch = add_feature(
                    &mut doc,
                    json!({"type": "sketch", "plane": "xy", "entities": [
                        {"id": "p1", "type": "point", "at": [15, 10]}]}),
                );
                hole = json!({"kind": "point", "at": {"sketch": sketch, "point": "p1"},
                              "occurrence": occurrence});
            }
        }
        doc.activate_component(ComponentUid::ROOT).unwrap();
        run(
            &mut doc,
            json!([
                {"cmd": "cam_machine_put", "machine": router()},
                {"cmd": "cam_setup_add", "setup": {"name": "Template"}},
            ]),
        );
        let template = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["id"].clone();
        run(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": template, "operation": {
                "kind": {"type": "drill"}, "tool": 2, "inputs": [hole],
                "depths": {"bottom": -5}}}),
        );
        let nested = run(
            &mut doc,
            json!({"cmd": "nest_parts", "parts": parts, "template": template,
                   "stocks": [{"kind": "rectangle", "width": 400, "height": 300}]}),
        );
        assert_eq!(nested["copies"], json!(4), "{nested}");
        let sheet = nested["setups"][0].clone();
        // The holes drilled on the sheet: where the tool goes down in.
        let drilled = |doc: &Doc| -> Vec<[f64; 2]> {
            let paths = query(doc, json!({"query": "cam_toolpaths", "setup": sheet}));
            let mut holes: Vec<[f64; 2]> = Vec::new();
            for to in ends(&paths["operations"][0]) {
                let at = [to[0], to[1]];
                let known = holes
                    .iter()
                    .any(|h| (h[0] - at[0]).hypot(h[1] - at[1]) < 1e-6);
                if to[2] < -1.0 && !known {
                    holes.push(at);
                }
            }
            holes
        };
        let stay = |doc: &Doc, was: &[[f64; 2]], after: &str| {
            let now = drilled(doc);
            let all = now.len() == was.len()
                && was
                    .iter()
                    .all(|h| now.iter().any(|n| (n[0] - h[0]).hypot(n[1] - h[1]) < 1e-6));
            assert!(all, "{after}: {now:?} is not {was:?}");
        };
        let (kept_before, was) = (kept(&doc), drilled(&doc));
        assert_eq!(was.len(), 2, "one hole in each copy: {was:?}");

        take_in(&mut doc, way, &dir);
        stay(&doc, &was, &format!("{way:?}"));

        // The operation panel gives its picks back without the bodies.
        let setups = kept(&doc);
        let nest_setup = list(&setups)
            .iter()
            .find(|setup| setup["id"] == sheet)
            .unwrap_or_else(|| panic!("no setup {sheet}: {setups}"));
        let operation = &nest_setup["operations"][0];
        let mut picked = operation["inputs"][0].clone();
        assert_eq!(list(&picked["copies_of"]).len(), 1, "{picked}");
        picked.as_object_mut().unwrap().remove("copies_of");
        run(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": operation["id"],
                   "changes": {"inputs": [picked], "depths": {"bottom": -6}}}),
        );
        stay(&doc, &was, &format!("{way:?}, edited"));
        doc.undo().unwrap();

        if matches!(way, Way::Flatten) {
            // The design takes the component in too.
            run(&mut doc, json!({"cmd": "discard_history", "flatten": true}));
            assert_eq!(doc.assembly().children(ComponentUid::ROOT).count(), 0);
            stay(&doc, &was, "Flatten of the design");
            doc.undo().unwrap();
        }
        doc.undo().unwrap();
        assert_eq!(kept(&doc), kept_before, "{way:?}");
        stay(&doc, &was, &format!("Undo of {way:?}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
