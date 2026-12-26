// SPDX-License-Identifier: MIT
//! What CAM setups, operations and nests pick in a placed component follows
//! Make Unique, Reparent Occurrence and Move Features into a Component
//! (mitcad#6507), with the mock kernel. A sub-assembly of a block, with a
//! pocket's outline and a point to drill at drawn on it, and a clamp is
//! placed twice, the second time turned a quarter. A setup and a nest
//! machine the block of each placement: they name what they named, their
//! work axes, stocks and toolpaths are where they were, and those of the
//! other placement do not change. Save Component as Design with Replace
//! takes both along to the link's bodies (mitcad#6508).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentCopy, Document};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn body(feature: FeatureUid) -> BodyUid {
    BodyUid::new(feature, 0)
}

/// A router with a 6 mm flat end mill.
fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": "grbl",
            "travel": {"min": [0, 0, -120], "max": [2500, 1300, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 25, "length": 30,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
        ]}
    })
}

/// `value` with every feature and occurrence the copy has renamed to its
/// copy.
fn renamed(value: &Value, copy: &ComponentCopy) -> Value {
    let features = copy.features.iter();
    let names: BTreeMap<String, String> = features
        .map(|(of, to)| (of.to_string(), to.to_string()))
        .chain(
            copy.occurrences
                .iter()
                .map(|(of, to)| (of.to_string(), to.to_string())),
        )
        .collect();
    let mut out = String::new();
    let mut word = String::new();
    for c in value.to_string().chars().chain([' ']) {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        out.push_str(names.get(&word).unwrap_or(&word));
        word.clear();
        out.push(c);
    }
    serde_json::from_str(&out).unwrap()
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

struct Rig {
    doc: Doc,
    places: [OccurrenceUid; 2],
    /// The block's occurrence in the sub-assembly.
    block: OccurrenceUid,
}

impl Rig {
    /// The items through the second placement come first.
    fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().box_faces.set(true);
        doc.kernel().box_face_outlines.set(true);
        doc.kernel().box_edges.set(true);
        doc.kernel().box_edge_curves.set(true);
        let (sub, first) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let mut part = |name: &str, y: f64, size: [f64; 3]| {
            doc.activate_component(sub).unwrap();
            let placed = Transform::translation([0.0, y, 0.0]);
            let (_, occurrence) = doc.create_component(Some(name), placed, true).unwrap();
            let made = run(
                &mut doc,
                json!({"cmd": "add_feature", "def": {
                    "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
                    "length": size[0], "width": size[1], "height": size[2],
                    "operation": "new_body"}}),
            );
            let made: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
            (occurrence, made)
        };
        let (clamp, clamp_box) = part("Clamp", 60.0, [40.0, 20.0, 20.0]);
        let (block, block_box) = part("Block", 0.0, [40.0, 30.0, 10.0]);
        // The outline and the point, in the block's component.
        let outline = run(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
        run(
            &mut doc,
            json!({"cmd": "sketch.add_rectangle", "sketch": outline, "corner": [6, 6],
                   "width": 28, "height": 18}),
        );
        run(
            &mut doc,
            json!({"cmd": "sketch.add_point", "sketch": outline, "at": [14, 15]}),
        );
        let drawn = query(&doc, json!({"query": "sketch", "uid": outline}));
        let drill = list(&drawn["entities"])
            .iter()
            .find(|e| e["type"] == "point" && e["at"] == json!([14.0, 15.0]))
            .unwrap_or_else(|| panic!("{drawn}"))["id"]
            .clone();
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let turned = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0, 1000.0, 0.0],
        };
        let second = doc.copy_occurrence(first, Some(turned)).unwrap();
        run(
            &mut doc,
            json!({"cmd": "cam_machine_put", "machine": router()}),
        );
        let edge = |a: &str, b: &str| format!("E{{{block_box}:{a}|{block_box}:{b}}}");
        for (setup, sub) in [(1, second), (2, first)] {
            let on_block = format!("{sub}/{block}");
            let on_edge = json!({"body": body(block_box), "edge": edge("side0", "top")});
            let made = run(
                &mut doc,
                json!({"cmd": "cam_setup_add", "setup": {
                    "name": format!("Setup {setup}"),
                    "bodies": [{"body": body(block_box), "occurrence": on_block}],
                    "fixtures": [{"body": body(clamp_box), "occurrence": format!("{sub}/{clamp}")}],
                    "stock": {"kind": "body", "body": body(block_box), "occurrence": on_block},
                    "wcs": {
                        "origin": {"kind": "point", "at": on_edge, "occurrence": on_block},
                        "z": {"body": body(block_box), "face": format!("{block_box}:top")},
                        "z_occurrence": on_block,
                        "x": on_edge, "x_occurrence": on_block}}}),
            );
            let of = made["setup"].clone();
            for operation in [
                json!({"kind": {"type": "pocket"}, "tool": 1,
                       "inputs": [{"kind": "region", "sketch": outline, "region": R,
                                   "occurrence": on_block}],
                       "depths": {"bottom": -4}}),
                json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
                       "inputs": [{"kind": "edges", "body": body(block_box),
                                   "edges": [edge("side0", "top"), edge("side1", "top"),
                                             edge("side2", "top"), edge("side3", "top")],
                                   "occurrence": on_block}],
                       "depths": {"bottom": -10}}),
                json!({"kind": {"type": "adaptive", "max_engagement": 80}, "tool": 1,
                       "inputs": [{"kind": "region", "sketch": outline, "region": R,
                                   "occurrence": on_block}],
                       "entry": {"kind": "helix", "angle": "3 deg"},
                       "depths": {"bottom": -4},
                       "predrill_positions": [{"kind": "point", "occurrence": on_block,
                                               "at": {"sketch": outline, "point": drill}}]}),
            ] {
                run(
                    &mut doc,
                    json!({"cmd": "cam_operation_add", "setup": of, "operation": operation}),
                );
            }
        }
        for sub in [second, first] {
            run(
                &mut doc,
                json!({"cmd": "nest_parts",
                       "parts": [{"body": body(block_box), "occurrence": format!("{sub}/{block}"),
                                  "count": 2}],
                       "stocks": [{"kind": "rectangle", "width": 300, "height": 200}]}),
            );
        }
        let rig = Self {
            doc,
            places: [first, second],
            block,
        };
        // The setups cut in their own placements: the middle of the
        // block's edge is their zero.
        let setups = rig.setups();
        assert_eq!(setups.len(), 4, "with one per nest's sheet");
        for (setup, zero) in setups.iter().zip([[0.0, 1020.0, 10.0], [20.0, 0.0, 10.0]]) {
            let mut origin = Vec::new();
            numbers(&setup["work"]["origin"], &mut origin);
            let near = origin.iter().zip(zero).all(|(a, b)| (a - b).abs() < 1e-6);
            assert!(origin.len() == 3 && near, "{setup}");
        }
        rig
    }

    fn setups(&self) -> Vec<Value> {
        let setups = query(&self.doc, json!({"query": "cam_setups"}));
        list(&setups["setups"]).to_vec()
    }

    /// The setups and the nests as the design keeps them.
    fn stored(&self) -> [Vec<Value>; 2] {
        let file: Value = serde_json::from_str(&self.doc.to_json()).unwrap();
        ["setups", "nests"].map(|kept| list(&file["cam"][kept]).to_vec())
    }

    /// The numbers of each setup's work (its zero, axes and stock) and of
    /// its toolpaths' extents and lengths.
    fn shown(&self) -> Vec<Vec<f64>> {
        self.setups()
            .iter()
            .map(|setup| {
                assert_eq!(setup["error"], Value::Null, "{setup}");
                let mut out = Vec::new();
                numbers(&setup["work"], &mut out);
                assert!(!out.is_empty(), "{setup}");
                let paths = query(
                    &self.doc,
                    json!({"query": "cam_toolpaths", "setup": setup["id"]}),
                );
                for operation in list(&paths["operations"]) {
                    assert_eq!(operation["error"], Value::Null, "{operation}");
                    assert!(operation["bounds"].is_array(), "{operation}");
                    numbers(&operation["bounds"], &mut out);
                    numbers(&operation["cut_length"], &mut out);
                }
                out
            })
            .collect()
    }

    /// Asserts that the setups and nests keep what `was` with `change` made
    /// to those that name a path starting with `lead`, and cut where
    /// `shown` was.
    #[track_caller]
    fn assert_followed(
        &self,
        was: &[Vec<Value>; 2],
        shown: &[Vec<f64>],
        lead: &str,
        change: &dyn Fn(&Value) -> Value,
    ) {
        let through = format!("\"{lead}");
        for (now, was) in self.stored().iter().zip(was) {
            let mut followed = 0;
            let wanted: Vec<Value> = was
                .iter()
                .map(|item| {
                    if !item.to_string().contains(&through) {
                        return item.clone();
                    }
                    followed += 1;
                    change(item)
                })
                .collect();
            assert!(followed > 0, "something names {lead}");
            assert_eq!(*now, wanted);
        }
        let now = self.shown();
        assert_eq!(now.len(), shown.len());
        for (now, was) in now.iter().zip(shown) {
            assert!(
                now.len() == was.len() && now.iter().zip(was).all(|(a, b)| (a - b).abs() < 1e-6),
                "{now:?} is not {was:?}"
            );
        }
    }
}

#[test]
fn setups_and_nests_follow_a_placement_made_unique() {
    for unique in [0, 1] {
        let mut rig = Rig::new();
        let (was, shown) = (rig.stored(), rig.shown());
        let sub = rig.places[unique];
        let (_, copy) = rig.doc.make_unique(sub).unwrap();
        rig.assert_followed(&was, &shown, &format!("{sub}/"), &|item| {
            let followed = renamed(item, &copy);
            assert_ne!(followed, *item);
            followed
        });
        rig.doc.undo().unwrap();
        assert_eq!(rig.stored(), was);
    }
}

#[test]
fn setups_and_nests_follow_a_placement_into_another_component() {
    let mut rig = Rig::new();
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (_, cell) = rig
        .doc
        .create_component(Some("Cell"), above, false)
        .unwrap();
    let (was, shown) = (rig.stored(), rig.shown());
    let sub = rig.places[1];
    let result = run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": sub.to_string(),
               "parent": cell.to_string()}),
    );
    let updated = list(&result["updated"]);
    assert!(updated.contains(&json!("Setup 1")), "{result}");
    assert!(!updated.contains(&json!("Setup 2")), "{result}");
    let (old, new) = (format!("\"{sub}/"), format!("\"{cell}/{sub}/"));
    rig.assert_followed(&was, &shown, &format!("{sub}/"), &|item| {
        serde_json::from_str(&item.to_string().replace(&old, &new)).unwrap()
    });
}

/// The block's features and body go into a new component placed in the
/// block; the clamp, which stays, is named as before.
#[test]
fn setups_and_nests_follow_features_into_a_new_component() {
    let mut rig = Rig::new();
    let (was, shown) = (rig.stored(), rig.shown());
    let block = rig.block;
    let component = rig.doc.assembly().occurrence(block).unwrap().component;
    run(
        &mut rig.doc,
        json!({"cmd": "move_to_component", "component": component}),
    );
    let placed = &rig.doc.assembly().occurrences;
    let new = placed.iter().find(|o| o.parent == component).unwrap().uid;
    let (old, through) = (format!("/{block}\""), format!("/{block}/{new}\""));
    rig.assert_followed(&was, &shown, "", &|item| {
        serde_json::from_str(&item.to_string().replace(&old, &through)).unwrap()
    });
}

/// The sub-assembly replaced with a link: the setups and nests of both
/// placements name the link's bodies, faces and edges at them. (The pocket's
/// sketch is not in the link; its operation keeps naming it.)
#[test]
fn setups_and_nests_follow_a_component_into_its_own_design() {
    let dir = unique_temp_dir("6508-cam-replace");
    let mut rig = Rig::new();
    let was = rig.stored();
    run(
        &mut rig.doc,
        json!({"cmd": "save_component_as_design", "component": "Sub",
               "path": dir.join("Sub.mitcad"), "base": dir, "replace": true}),
    );
    let assembly = rig.doc.assembly();
    let sub = assembly.occurrence(rig.places[0]).unwrap().component;
    let base = assembly.component(sub).unwrap().link.as_ref().unwrap();
    let base = base.feature;
    let bodies = rig.doc.component_bodies(sub);
    let [setups, nests] = rig.stored();
    let [first, second] = rig.places;
    let block = &setups[0]["stock"]["body"];
    let clamp = &setups[0]["fixtures"][0]["body"];
    let mut both = vec![json!(bodies[0]), json!(bodies[1])];
    both.retain(|body| body != block && body != clamp);
    assert!(both.is_empty() && block != clamp, "{block} and {clamp}");
    let edge = format!("E{{{base}:import(");
    let face = format!("{base}:import(");
    let named = |name: &Value, start: &str| {
        let name = name.as_str().unwrap();
        assert!(name.starts_with(start), "{name}");
    };
    for (setup, at) in setups.iter().zip([second, first]) {
        let on_block = json!({"body": block, "occurrence": at});
        assert_eq!(setup["bodies"], json!([on_block]), "{setup}");
        let on_clamp = json!({"body": clamp, "occurrence": at});
        assert_eq!(setup["fixtures"], json!([on_clamp]), "{setup}");
        assert_eq!(setup["stock"]["occurrence"], json!(at), "{setup}");
        let wcs = &setup["wcs"];
        assert_eq!(wcs["origin"]["occurrence"], json!(at), "{wcs}");
        named(&wcs["origin"]["at"]["edge"], &edge);
        assert_eq!(wcs["x_occurrence"], json!(at), "{wcs}");
        named(&wcs["x"]["edge"], &edge);
        assert_eq!(wcs["z_occurrence"], json!(at), "{wcs}");
        named(&wcs["z"]["face"], &face);
        let contour = &setup["operations"][1]["inputs"][0];
        assert_eq!(contour["body"], *block, "{contour}");
        assert_eq!(contour["occurrence"], json!(at), "{contour}");
        let edges = list(&contour["edges"]);
        assert_eq!(edges.len(), 4);
        for name in edges {
            named(name, &edge);
        }
    }
    assert_eq!(nests.len(), 2);
    for ((nest, was), at) in nests.iter().zip(&was[1]).zip([second, first]) {
        let copies = list(&nest["layout"]["copies"]);
        assert_eq!(copies.len(), 2, "{nest}");
        for item in list(&nest["parts"]).iter().chain(copies) {
            assert_eq!(item["body"], *block, "{item}");
            assert_eq!(item["occurrence"], json!(at), "{item}");
        }
        for (copy, was) in copies.iter().zip(list(&was["layout"]["copies"])) {
            named(&copy["face"], &face);
            assert_eq!(copy["placement"], was["placement"]);
        }
    }

    rig.doc.undo().unwrap();
    assert_eq!(rig.stored(), was);
    let _ = std::fs::remove_dir_all(&dir);
}
