// SPDX-License-Identifier: MIT
//! Replace Component and the fields that took no mark (mitcad#7068), with
//! the mock kernel. A component with a box, a construction point, a planar
//! sketch and a 3D sketch, 200 mm along X, is replaced by a linked file that
//! has a box alone:
//!
//! - points of the design's 3D sketches attached to the construction point,
//!   to a point of the sketch and to the end of one of its curves, and a
//!   reference curve on that curve, stay, marked;
//! - a projection of the construction point that a planar sketch turned into
//!   a 3D sketch keeps becomes a projection of the marker face;
//! - a hose that begins at the end of one in the component stays where it
//!   was, that end lost;
//! - a surface sweep of curves of the component's sketch along a path in the
//!   same sketch, planar or 3D, stays, its curves and its path marked.
//!
//! Nothing refuses the replacement, the design reads back with the marks, and
//! one undo step brings the old state back each time.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::flex::EndPort;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// Adds a feature; its uid.
fn add(doc: &mut Document<MockKernel>, def: Value) -> FeatureUid {
    let reply = run(doc, json!({"cmd": "add_feature", "def": def}));
    reply["uid"].as_str().unwrap().parse().unwrap()
}

fn block(doc: &mut Document<MockKernel>) -> FeatureUid {
    add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
               "width": 10, "height": 10, "operation": "new_body"}),
    )
}

/// Why a feature fails; None when it is well.
fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> Option<String> {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => Some(error.message.clone()),
        Some(FeatureStatus::Ok) => None,
        other => panic!("{uid}: {other:?}"),
    }
}

/// A feature's definition as the `feature` query writes it.
fn written(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    answer["def"].clone()
}

/// A design and the occurrence whose component is replaced.
struct Rig {
    doc: Document<MockKernel>,
    dir: PathBuf,
    old: OccurrenceUid,
    /// The component's construction point.
    point: FeatureUid,
    /// Its planar sketch: two lines, and a point.
    flat: FeatureUid,
    lines: [String; 2],
    dot: String,
    /// Its 3D sketch: the line c3 up along Z, and c6 in its sketch plane.
    space: FeatureUid,
}

impl Rig {
    fn new(test: &str) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let (_, old) = doc
            .create_component(Some("Old"), Transform::translation([200.0, 0.0, 0.0]), true)
            .unwrap();
        block(&mut doc);
        let point = add(
            &mut doc,
            json!({"type": "construction_point",
                   "definition": {"type": "coordinates", "frame": "origin",
                                  "x": 1, "y": 2, "z": 3}}),
        );
        let made = run(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
        let flat: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
        let mut line = |start: [i32; 2], end: [i32; 2]| -> String {
            let made = run(
                &mut doc,
                json!({"cmd": "sketch.add_line", "sketch": flat.to_string(),
                       "start": start, "end": end}),
            );
            made["made"][0].as_str().expect("the line").to_owned()
        };
        let lines = [line([0, 0], [40, 0]), line([0, 5], [0, 15])];
        let made = run(
            &mut doc,
            json!({"cmd": "sketch.add_point", "sketch": flat.to_string(), "at": [7, 8]}),
        );
        let dot = made["entities"][0].as_str().expect("the point").to_owned();
        let space = add(
            &mut doc,
            json!({"type": "spatial_sketch", "support": "xy",
                   "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [0, 0, 40]},
                              {"id": "p4", "at": [5, 0, 0]}, {"id": "p5", "at": [5, 10, 0]}],
                   "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                              {"id": "c6", "type": "line", "start": "p4", "end": "p5"}]}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        Self {
            doc,
            dir: mitcad_model::testing::unique_temp_dir(test),
            old,
            point,
            flat,
            lines,
            dot,
            space,
        }
    }

    fn link(&self) -> Value {
        json!({"source": self.old.to_string()})
    }

    /// The definitions of `features` and why they fail.
    fn state(&self, features: &[FeatureUid]) -> Vec<(FeatureDef, Option<String>)> {
        features
            .iter()
            .map(|uid| {
                let def = self.doc.feature(*uid).unwrap().def.clone();
                (def, failure(&self.doc, *uid))
            })
            .collect()
    }

    /// Replaces the component by a linked file with a box alone, with `check`
    /// of the design and the answer, then of the design read back from its
    /// text, and takes the one step back: `features`, all well before, are as
    /// they were.
    fn replaced_and_undone(
        mut self,
        features: &[FeatureUid],
        check: impl Fn(&Document<MockKernel>, &Value),
    ) {
        let mut bare = Document::new(MockKernel::default());
        block(&mut bare);
        std::fs::write(self.dir.join("bare.mitcad"), bare.to_json()).unwrap();
        let before = self.state(features);
        for (uid, (_, failed)) in features.iter().zip(&before) {
            assert_eq!(*failed, None, "{uid} before");
        }
        let depth = self.doc.undo_depth();
        let reply = run(
            &mut self.doc,
            json!({"cmd": "replace_component", "occurrence": self.old.to_string(),
                   "path": "bare.mitcad", "base": self.dir.to_string_lossy()}),
        );
        check(&self.doc, &reply);
        let mut opened = Document::from_json(&self.doc.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        check(&opened, &reply);
        assert_eq!(self.doc.undo_depth(), depth + 1);
        run(&mut self.doc, json!({"cmd": "undo"}));
        assert_eq!(self.state(features), before);
        mitcad_model::testing::remove_temp(&self.dir);
    }
}

/// The messages of the answer's rows of the feature `uid`, none matched.
fn unmatched(reply: &Value, uid: FeatureUid) -> Vec<&str> {
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["feature"] == uid.to_string())
        .map(|r| {
            assert_eq!(r["matched"], Value::Null, "{r}");
            r["message"].as_str().unwrap()
        })
        .collect()
}

const NO_SKETCH: &str = "the replacement has no sketch geometry that matches it; it stays, marked \
                         as broken, until it is given new geometry";
const NO_POINT: &str = "the replacement has no construction geometry that matches it; it stays, \
                        marked as broken, until it is given new geometry";

#[test]
fn a_3d_sketch_s_attachments_and_reference_curve_without_a_counterpart_stay_marked() {
    let mut rig = Rig::new("7068-attached");
    let (flat, link) = (rig.flat.to_string(), rig.link());
    let sources = [
        json!({"datum": rig.point.to_string(), "link": link}),
        json!({"sketch": flat, "point": rig.dot, "link": link}),
        json!({"sketch": flat, "curve": rig.lines[0], "at": "end", "link": link}),
    ];
    let attached = sources.map(|source| {
        add(
            &mut rig.doc,
            json!({"type": "spatial_sketch", "support": "xy",
                   "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [50, 50, 0]}],
                   "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}],
                   "constraints": [{"id": "k4", "type": "attach", "point": "p1",
                                    "source": source}]}),
        )
    });
    let on_curve = add(
        &mut rig.doc,
        json!({"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [210, 0, 0]}],
               "curves": [{"id": "c2", "type": "reference",
                           "source": {"sketch": flat, "curve": rig.lines[0], "link": link}}],
               "constraints": [{"id": "k3", "type": "point_on", "point": "p1",
                                "curve": "c2"}]}),
    );
    let old = rig.old.to_string();
    let mut all = attached.to_vec();
    all.push(on_curve);
    rig.replaced_and_undone(&all, |doc, reply| {
        for (uid, message) in attached.iter().zip([NO_POINT, NO_SKETCH, NO_SKETCH]) {
            assert_eq!(unmatched(reply, *uid), [message]);
            let def = written(doc, *uid);
            let source = &def["constraints"][0]["source"];
            let body = source["body"].as_str().expect("the marker's body");
            let (feature, _) = body.split_once('.').expect("a body");
            assert_eq!(source["vertex"], format!("V{{{feature}:replaced}}"));
            assert_eq!(source["link"]["source"], old, "{source}");
            // The vertex is a point: the place on the curve goes.
            assert_eq!(source.get("at"), None, "{source}");
            assert_eq!(
                failure(doc, *uid).as_deref(),
                Some(
                    "the source of an attachment: the component it was on no longer has it; \
                     attach the point to another one"
                )
            );
        }
        assert_eq!(unmatched(reply, on_curve), [NO_SKETCH]);
        let def = written(doc, on_curve);
        let edge = def["curves"][0]["source"]["edge"].as_str().unwrap_or("");
        assert!(edge.contains(":replaced|"), "{def}");
        assert!(failure(doc, on_curve).is_some(), "{def}");
    });
}

#[test]
fn a_converted_sketch_s_kept_projection_without_a_counterpart_stays_marked() {
    let mut rig = Rig::new("7068-kept");
    let made = run(&mut rig.doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let sketch: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
    run(
        &mut rig.doc,
        json!({"cmd": "sketch.project", "sketch": sketch.to_string(),
               "source": {"datum": rig.point.to_string()}, "linked": true,
               "occurrence": rig.old.to_string()}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "sketch3d.convert", "sketch": sketch.to_string()}),
    );
    let kept = written(&rig.doc, sketch)["planar"]["projections"][0]["source"].clone();
    assert_eq!(kept, json!({"datum": rig.point.to_string()}));
    rig.replaced_and_undone(&[sketch], |doc, reply| {
        assert_eq!(unmatched(reply, sketch), [NO_POINT]);
        let def = written(doc, sketch);
        let projection = &def["planar"]["projections"][0];
        let body = projection["body"].as_str().expect("the marker's body");
        let (feature, _) = body.split_once('.').expect("a body");
        assert_eq!(projection["source"], format!("{feature}:replaced"));
    });
}

#[test]
fn a_flex_item_s_port_without_a_counterpart_stays_marked() {
    let mut rig = Rig::new("7068-port");
    let hose = json!({"name": "Hose 10", "section": {"type": "round", "diameter": 10},
                      "wall": 1.5, "bend_radius": 30});
    let component = rig.doc.assembly().occurrence(rig.old).unwrap().component;
    rig.doc.activate_component(component).unwrap();
    let first = add(
        &mut rig.doc,
        json!({"type": "flex", "item": hose, "nodes": [
            {"id": "n1", "at": [15, 10, 60]}, {"id": "n2", "at": [15, 10, 20]}]}),
    );
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    // As the link has it, 200 mm along X: the mock kernel moves no port.
    let port = EndPort {
        position: [215.0, 10.0, 20.0],
        direction: [0.0, 0.0, -1.0],
        x_axis: [1.0, 0.0, 0.0],
        size: [10.0, 10.0],
    };
    let end = format!("{first}:end");
    let ports = &rig.doc.kernel().end_ports;
    ports.borrow_mut().insert(end.clone(), port);
    let body = format!("{first}.b0");
    let mut links = json!({});
    links[&body] = rig.link();
    let second = add(
        &mut rig.doc,
        json!({"type": "flex", "item": hose, "links": links, "nodes": [
            {"id": "n1", "at": [215, 10, 20], "port": {"body": body, "face": end}},
            {"id": "n2", "at": [215, 10, -30]}]}),
    );
    assert!(rig.doc.warnings(second).is_empty());
    rig.replaced_and_undone(&[second], |doc, reply| {
        assert_eq!(unmatched(reply, second).len(), 1);
        let def = written(doc, second);
        let face = def["nodes"][0]["port"]["face"].as_str().expect("a face");
        assert!(face.ends_with(&format!(":replaced({end})")), "{def}");
        // An item whose end is gone stays where it was, and says so.
        assert_eq!(def["nodes"][0]["at"], json!([215.0, 10.0, 20.0]));
        assert_eq!(
            doc.warnings(second).to_vec(),
            ["the end the item was attached to no longer exists; the node stays where it was"]
        );
    });
}

#[test]
fn a_surface_sweep_of_curves_without_a_counterpart_stays_marked() {
    let mut rig = Rig::new("7068-swept");
    let (flat, space) = (rig.flat.to_string(), rig.space.to_string());
    let inputs = [
        (
            rig.flat,
            json!({"sketch": flat, "curves": [rig.lines[0]]}),
            json!({"sketch": flat, "curves": [rig.lines[1]], "chain": true}),
        ),
        (
            rig.space,
            json!({"spatial_sketch": space, "curves": ["c3"]}),
            json!({"sketch": space, "curves": ["c6"]}),
        ),
    ];
    let sweeps = inputs.map(|(sketch, path, curves)| {
        let mut links = json!({});
        links[sketch.to_string()] = rig.link();
        add(
            &mut rig.doc,
            json!({"type": "sweep", "surface": true, "operation": "new_body",
                   "curves": curves, "path": path, "datum_links": links}),
        )
    });
    let old = rig.old.to_string();
    rig.replaced_and_undone(&sweeps, |doc, reply| {
        for uid in sweeps {
            // Its curves and its path.
            assert_eq!(unmatched(reply, uid), [NO_SKETCH, NO_SKETCH]);
            let def = written(doc, uid);
            let body = def["curves"]["body"].as_str().expect("the marker's body");
            let (feature, _) = body.split_once('.').expect("a body");
            let edge = format!("E{{{feature}:replaced|{feature}:replaced}}");
            for field in ["curves", "path"] {
                assert_eq!(def[field], json!({"body": body, "edges": [edge]}), "{def}");
            }
            // The link goes with the marker's body.
            assert_eq!(def["body_links"][body]["source"], old, "{def}");
            assert_eq!(def.get("datum_links"), None, "{def}");
            assert_eq!(
                failure(doc, uid).as_deref(),
                Some(
                    "the curves it sweeps are on a sketch of a replaced component that the \
                     replacement does not have; give it other curves"
                )
            );
        }
    });
}

#[test]
fn a_surface_sweep_takes_no_edges_of_a_body_as_its_curves() {
    let mut rig = Rig::new("7068-edges");
    let block = block(&mut rig.doc);
    let refused = rig
        .doc
        .command(
            &json!({"cmd": "add_feature",
                    "def": {"type": "sweep", "surface": true, "operation": "new_body",
                            "curves": {"body": format!("{block}.b0"),
                                       "edges": [format!("E{{{block}:left|{block}:top}}")]},
                            "path": {"start": [0, 0, 0], "end": [0, 0, 50]}}})
            .to_string(),
        )
        .expect_err("edges as curves")
        .to_string();
    assert!(refused.contains("not a body's edges"), "{refused}");
    mitcad_model::testing::remove_temp(&rig.dir);
}
