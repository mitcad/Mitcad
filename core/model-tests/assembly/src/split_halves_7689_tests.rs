// SPDX-License-Identifier: MIT
//! Both halves of a split body have a cut face of the same name. What is on
//! the second half's from outside (a construction plane, a sketch, a joint,
//! a comment, a deviation, a study's support) is on the second new body's
//! after Discard History, with Flatten too, and after Save Component as
//! Design with Replace (mitcad#7689), with the mock kernel. So is what is on
//! the cut face of a body of another component made from the second half, a
//! derived copy and a body joined with it (mitcad#7702), and what the copy
//! keeps for that face: its paint, its filament material and the print bed
//! face (mitcad#7708).

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::allow_attachments;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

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

/// Adds a feature by a command that answers its uid.
fn made(doc: &mut Doc, command: Value) -> FeatureUid {
    let answer = run(doc, command);
    answer["uid"].as_str().unwrap().parse().unwrap()
}

fn add(doc: &mut Doc, def: Value) -> FeatureUid {
    made(doc, json!({"cmd": "add_feature", "def": def}))
}

/// The halves of the box whose corner is at `corner` in the component: 20 mm
/// of its length each.
fn halves(doc: &Doc, component: ComponentUid, corner: [f64; 2]) -> [BodyUid; 2] {
    let bodies = doc.component_bodies(component);
    [corner[0], corner[0] + 20.0].map(|x| {
        let there = |body: &&BodyUid| {
            let min = doc.body_shape(**body).unwrap().bounds.unwrap().min;
            (min[0] - x).abs() < 1e-6 && (min[1] - corner[1]).abs() < 1e-6
        };
        let found: Vec<&BodyUid> = bodies.iter().filter(there).collect();
        assert_eq!(found.len(), 1, "one body at {x}, {}: {found:?}", corner[1]);
        *found[0]
    })
}

/// The cut face of a half: the last of its faces.
fn cut(doc: &Doc, half: BodyUid) -> String {
    let faces = doc.kernel().faces(doc.body_shape(half).unwrap()).unwrap();
    faces.last().unwrap().names[0].clone()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    Discard,
    Flatten,
    Replace,
}

/// A part of a split box in `Sub`, and what is on the second half's cut
/// face: a plane and a sketch of `Other`, a joint of the design with
/// `Other`, a comment and a deviation; a study of both halves held at the
/// cut; a plane on the cut face of a derived copy of the second half and of a
/// box joined with it, each in a component of its own. To flatten, the part is
/// placed twice, and seen at the second place.
struct Rig {
    doc: Doc,
    sub: ComponentUid,
    part: ComponentUid,
    plane: FeatureUid,
    sketch: FeatureUid,
    joint: FeatureUid,
    /// The Derive and the plane on its body.
    copied: [FeatureUid; 2],
    /// The box joined with the half and the plane on it.
    joined: [FeatureUid; 2],
    /// Where the part is seen, and where its bodies are afterwards.
    seen: [String; 2],
    dir: PathBuf,
}

impl Rig {
    fn new(way: Way) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.split_bounds.set(true);
        kernel.adopts_bounds.set(true);
        kernel.data_holds_bounds.set(true);
        let (sub, sub_at) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let place = |y: f64| Transform::translation([100.0, y, 0.0]);
        let (part, first) = doc
            .create_component(Some("Part"), place(0.0), true)
            .unwrap();
        let block = add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 30,
                   "height": 20, "operation": "new_body"}),
        );
        let split = add(
            &mut doc,
            json!({"type": "split_body", "bodies": [BodyUid::new(block, 0)], "tool": "yz",
                   "offset": 20}),
        );
        doc.activate_component(sub).unwrap();
        let part_at = if way == Way::Flatten {
            doc.copy_occurrence(first, Some(place(300.0))).unwrap()
        } else {
            first
        };
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (_, other_at) = doc
            .create_component(Some("Other"), Transform::IDENTITY, true)
            .unwrap();
        allow_attachments(&mut doc);
        // The mock knows no plane of a cut face, nor of a base feature's.
        let bases = (1..=40).flat_map(|f| (0..28).map(move |i| format!("F{f}:import({i})")));
        for face in bases.chain([format!("{split}:split")]) {
            let plane = SurfaceGeometry::Plane {
                origin: [20.0, 15.0, 10.0],
                normal: [1.0, 0.0, 0.0],
            };
            doc.kernel().surfaces.borrow_mut().insert(face, plane);
        }

        let [near, far] = halves(&doc, part, [0.0, 0.0]);
        let name = cut(&doc, far);
        assert_eq!(cut(&doc, near), name, "both halves have the cut face");
        let on = json!({"body": far, "face": name});
        let seen = format!("{sub_at}/{part_at}");
        let mut link = json!({});
        link[far.to_string()] = json!({"source": seen, "target": other_at});
        let plane = add(
            &mut doc,
            json!({"type": "construction_plane", "links": link,
                   "definition": {"type": "offset", "plane": on, "distance": 5}}),
        );
        let sketch = made(
            &mut doc,
            json!({"cmd": "sketch.create", "plane": on, "occurrence": seen}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let joint = add(
            &mut doc,
            json!({"type": "joint", "kind": "rigid",
                   "a": {"occurrence": seen, "geometry": on},
                   "b": {"occurrence": other_at, "geometry": "xy"}}),
        );
        let (_, copy_at) = doc
            .create_component(Some("Copy"), Transform::IDENTITY, true)
            .unwrap();
        let mut link = json!({});
        link[far.to_string()] = json!({"source": seen, "target": copy_at});
        let derive = add(
            &mut doc,
            json!({"type": "derive", "bodies": [far], "links": link}),
        );
        let bases = (1..=40).flat_map(|f| (0..28).map(move |i| format!("F{f}:import({i})")));
        for face in bases.chain([name.clone()]) {
            let mut surfaces = doc.kernel().surfaces.borrow_mut();
            let plane = surfaces[&face].clone();
            surfaces.insert(format!("{derive}:inst1({face})"), plane);
        }
        let on_made = |doc: &mut Doc, maker: FeatureUid, face: String| {
            let on = json!({"body": BodyUid::new(maker, 0), "face": face});
            add(
                doc,
                json!({"type": "construction_plane",
                       "definition": {"type": "offset", "plane": on, "distance": 5}}),
            )
        };
        let copied = on_made(&mut doc, derive, format!("{derive}:inst1({name})"));
        let copy = BodyUid::new(derive, 0);
        let face = format!("{derive}:inst1({name})");
        run(
            &mut doc,
            json!({"cmd": "set_face_appearance", "uid": copy, "faces": [face],
                   "appearance": "paint_red", "filament_material": "aluminum"}),
        );
        run(
            &mut doc,
            json!({"cmd": "set_print_bed_face", "uid": copy, "face": face}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (_, joined_at) = doc
            .create_component(Some("Joined"), Transform::IDENTITY, true)
            .unwrap();
        let block = add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 60, "width": 60,
                   "height": 5, "operation": "new_body"}),
        );
        add(
            &mut doc,
            json!({"type": "combine", "target": BodyUid::new(block, 0), "operation": "join",
                   "keep_tools": true, "one_body": true,
                   "tools": [{"body": far, "occurrence": seen, "context": joined_at}]}),
        );
        let joined = on_made(&mut doc, block, name.clone());
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let mut target = on.clone();
        target["occurrence"] = json!(seen);
        run(
            &mut doc,
            json!({"cmd": "add_comment", "text": "Sand this side", "target": target}),
        );
        run(
            &mut doc,
            json!({"cmd": "insert_point_cloud", "data": "MSAyIDMK", "file_name": "scan.xyz"}),
        );
        run(
            &mut doc,
            json!({"cmd": "add_analysis", "def": {"type": "point_cloud_deviation",
                   "cloud": "PointCloud1", "body": far, "faces": [name]}}),
        );
        run(
            &mut doc,
            json!({"cmd": "add_simulation_study", "name": "Held", "auto_contacts": false,
                   "bodies": [{"body": near, "occurrence": seen},
                              {"body": far, "occurrence": seen}],
                   "materials": [{"body": near, "material": "aluminum"},
                                 {"body": far, "material": "aluminum"}],
                   "supports": [{"name": "Cut", "faces": [name], "type": "fixed"}]}),
        );
        let after = match way {
            Way::Discard => seen.clone(),
            Way::Flatten | Way::Replace => sub_at.to_string(),
        };
        Self {
            doc,
            sub,
            part,
            plane,
            sketch,
            joint,
            copied: [derive, copied],
            joined: [block, joined],
            seen: [seen, after],
            dir: unique_temp_dir("7689-halves"),
        }
    }

    /// Asserts that everything is on the cut face of `far`, seen at `at`,
    /// and the study held at those of both halves.
    #[track_caller]
    fn check(&self, way: Way, [near, far]: [BodyUid; 2], at: &str) {
        for f in self.doc.features() {
            let status = self.doc.status(f.uid);
            assert!(
                status.is_some_and(|s| s.is_ok()),
                "{way:?}: {}: {status:?}",
                f.name
            );
        }
        let def = |uid: FeatureUid| {
            query(&self.doc, json!({"query": "feature", "uid": uid}))["def"].clone()
        };
        let name = cut(&self.doc, far);
        let on = json!({"body": far, "face": name});

        let plane = def(self.plane);
        assert_eq!(plane["definition"]["plane"], on, "{way:?}: {plane}");
        let link = &plane["links"][far.to_string()];
        assert_eq!(link["source"], json!(at), "{way:?}: {plane}");
        let sketch = def(self.sketch);
        for key in ["body", "face"] {
            assert_eq!(sketch["plane"][key], on[key], "{way:?}: {sketch}");
        }
        let joint = def(self.joint);
        assert_eq!(joint["a"]["geometry"], on, "{way:?}: {joint}");
        assert_eq!(joint["a"]["occurrence"], json!(at), "{way:?}: {joint}");

        let [derive, plane] = self.copied;
        let there = json!({"body": BodyUid::new(derive, 0),
                           "face": format!("{derive}:inst1({name})")});
        let plane = def(plane);
        assert_eq!(plane["definition"]["plane"], there, "{way:?}: {plane}");
        let bodies = query(&self.doc, json!({"query": "bodies"}));
        let mut bodies = bodies.as_array().unwrap().iter();
        let copy = bodies.find(|b| b["uid"] == there["body"]).unwrap();
        let face = &there["face"];
        let paint = json!([{"face": face, "appearance": "paint_red", "faces": [face],
                            "filament_material": "aluminum"}]);
        assert_eq!(copy["face_appearances"], paint, "{way:?}");
        let bed = json!({"face": face, "faces": [face]});
        assert_eq!(copy["print_bed_face"], bed, "{way:?}");
        let [block, plane] = self.joined;
        let there = json!({"body": BodyUid::new(block, 0), "face": name});
        let plane = def(plane);
        assert_eq!(plane["definition"]["plane"], there, "{way:?}: {plane}");

        let file: Value = serde_json::from_str(&self.doc.to_json()).unwrap();
        let target = &file["comments"][0]["target"];
        for key in ["body", "face"] {
            assert_eq!(target[key], on[key], "{way:?}: {target}");
        }

        // (A deviation is measured where the part is placed first.)
        let deviation = query(&self.doc, json!({"query": "analyses"}))[0].clone();
        let measured: BodyUid = deviation["body"].as_str().unwrap().parse().unwrap();
        let start = |body: BodyUid| self.doc.body_shape(body).unwrap().bounds.unwrap().min[0];
        assert!((start(measured) - start(far)).abs() < 1e-6, "{deviation}");
        let faces = json!([cut(&self.doc, measured)]);
        assert_eq!(deviation["faces"], faces, "{way:?}: {deviation}");

        let study = json!(self.doc.simulation_studies()[0]);
        let mut cuts = vec![cut(&self.doc, near), name];
        cuts.dedup();
        assert_eq!(
            study["supports"][0]["faces"],
            json!(cuts),
            "{way:?}: {study}"
        );
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        remove_temp(&self.dir);
    }
}

#[test]
fn what_is_on_the_second_halfs_cut_face_stays_on_it() {
    for way in [Way::Discard, Way::Flatten, Way::Replace] {
        let mut rig = Rig::new(way);
        let [seen, after] = rig.seen.clone();
        rig.check(way, halves(&rig.doc, rig.part, [0.0, 0.0]), &seen);
        let (command, component, corner) = match way {
            Way::Discard => (
                json!({"cmd": "discard_history", "component": "Part"}),
                rig.part,
                [0.0, 0.0],
            ),
            Way::Flatten => (
                json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
                rig.sub,
                [100.0, 300.0],
            ),
            Way::Replace => (
                json!({"cmd": "save_component_as_design", "component": "Sub",
                       "path": rig.dir.join("Sub.mitcad"), "base": rig.dir, "replace": true}),
                rig.sub,
                [100.0, 0.0],
            ),
        };
        run(&mut rig.doc, command);
        let new = halves(&rig.doc, component, corner);
        assert_ne!(cut(&rig.doc, new[0]), cut(&rig.doc, new[1]), "{way:?}");
        rig.check(way, new, &after);
    }
}
