// SPDX-License-Identifier: MIT
//! Replace Component and profiles (mitcad#7075), with the mock kernel. A
//! component with a box, a planar sketch (a rectangle, a line beside it and
//! one on the y axis) and a 3D sketch (a square and a line up from its
//! corner), 200 mm along X, is replaced by a linked file that has a box
//! alone:
//!
//! - an extrusion, a surface extrusion with a line beside its region, a
//!   revolution about a line of its region's sketch, and a loft of a linked
//!   region stay, marked;
//! - a sweep and lofts of the 3D sketch's square along its line
//!   (`profile_curves`, and a section of curves) stay, profile and path
//!   marked.
//!
//! Replaced by a component that has the sketches, a surface sweep of the
//! region with the line beside it, and the revolution about the line, are
//! well: what they pick in the sketch goes there with the region.
//!
//! Nothing refuses the replacement, the design reads back with the marks, and
//! one undo step brings the old state back each time.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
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

/// The planar sketch: the rectangle c5 to c8 from (10, 0), 20 x 10; c11 on
/// the y axis; c14 beside the rectangle.
fn flat(doc: &mut Document<MockKernel>) -> FeatureUid {
    add(
        doc,
        json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [10, 0]},
            {"id": "p2", "type": "point", "at": [30, 0]},
            {"id": "p3", "type": "point", "at": [30, 10]},
            {"id": "p4", "type": "point", "at": [10, 10]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c8", "type": "line", "start": "p4", "end": "p1"},
            {"id": "p9", "type": "point", "at": [0, 0]},
            {"id": "p10", "type": "point", "at": [0, 20]},
            {"id": "c11", "type": "line", "start": "p9", "end": "p10"},
            {"id": "p12", "type": "point", "at": [40, 0]},
            {"id": "p13", "type": "point", "at": [40, 10]},
            {"id": "c14", "type": "line", "start": "p12", "end": "p13"}]}),
    )
}

/// The one region of a sketch.
fn region(doc: &Document<MockKernel>, sketch: FeatureUid) -> String {
    let asked = json!({"query": "profiles", "sketch": sketch.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    assert_eq!(answer.as_array().unwrap().len(), 1, "{answer}");
    answer[0]["region"].as_str().unwrap().to_owned()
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
    /// The planar sketch of New, a component of the design like the
    /// replaced one, made before it.
    new_flat: FeatureUid,
    /// The replaced component's planar sketch, and its region.
    flat: FeatureUid,
    region: String,
    /// Its 3D sketch: the square c5 to c8 in its sketch plane, and c10 up
    /// along Z from its corner.
    space: FeatureUid,
    /// A sketch of the design's own, a square 40 mm up, and its region.
    own: FeatureUid,
    own_region: String,
}

impl Rig {
    fn new(test: &str) -> Self {
        let mut doc = Document::new(MockKernel::default());
        doc.create_component(Some("New"), Transform::translation([0.0, 90.0, 0.0]), true)
            .unwrap();
        block(&mut doc);
        let new_flat = flat(&mut doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (_, old) = doc
            .create_component(Some("Old"), Transform::translation([200.0, 0.0, 0.0]), true)
            .unwrap();
        block(&mut doc);
        let old_flat = flat(&mut doc);
        let old_region = region(&doc, old_flat);
        let space = add(
            &mut doc,
            json!({"type": "spatial_sketch", "support": "xy",
                   "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [10, 0, 0]},
                              {"id": "p3", "at": [10, 10, 0]}, {"id": "p4", "at": [0, 10, 0]},
                              {"id": "p9", "at": [0, 0, 40]}],
                   "curves": [{"id": "c5", "type": "line", "start": "p1", "end": "p2"},
                              {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
                              {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
                              {"id": "c8", "type": "line", "start": "p4", "end": "p1"},
                              {"id": "c10", "type": "line", "start": "p1", "end": "p9"}]}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let above = add(
            &mut doc,
            json!({"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": 40}}),
        );
        let own = add(
            &mut doc,
            json!({"type": "sketch", "plane": above.to_string(), "entities": [
                {"id": "p1", "type": "point", "at": [200, 0]},
                {"id": "p2", "type": "point", "at": [210, 0]},
                {"id": "p3", "type": "point", "at": [210, 10]},
                {"id": "p4", "type": "point", "at": [200, 10]},
                {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
                {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
                {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
                {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]}),
        );
        let own_region = region(&doc, own);
        Self {
            doc,
            dir: mitcad_model::testing::unique_temp_dir(test),
            old,
            new_flat,
            flat: old_flat,
            region: old_region,
            space,
            own,
            own_region,
        }
    }

    fn link(&self) -> Value {
        json!({"source": self.old.to_string()})
    }

    /// The region of the replaced component's sketch where it is seen.
    fn profiles(&self) -> Value {
        json!([{"sketch": self.flat.to_string(), "region": self.region, "link": self.link()}])
    }

    /// The square of its 3D sketch as a profile of curves.
    fn square(&self) -> Value {
        json!([{"sketch": self.space.to_string(), "curves": ["c5", "c6", "c7", "c8"]}])
    }

    /// The line up of its 3D sketch as a path, and the link of a path there.
    fn up(&self) -> (Value, Value) {
        let mut links = json!({});
        links[self.space.to_string()] = self.link();
        let path = json!({"spatial_sketch": self.space.to_string(), "curves": ["c10"]});
        (path, links)
    }

    /// A revolution of the region about the line on the y axis.
    fn revolve(&self) -> Value {
        json!({"type": "revolve", "profiles": self.profiles(),
               "axis": {"sketch": self.flat.to_string(), "curve": "c11"},
               "extent": {"type": "full"}, "operation": "new_body"})
    }

    /// A surface sweep of the region and of the line beside it.
    fn surface_sweep(&self) -> Value {
        json!({"type": "sweep", "surface": true, "operation": "new_body",
               "profiles": self.profiles(),
               "curves": {"sketch": self.flat.to_string(), "curves": ["c14"]},
               "path": {"start": [0, 0, 0], "end": [0, 0, 50]}})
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

    /// Replaces the component as `with` says, with `check` of the design and
    /// the answer, then of the design read back from its text, and takes the
    /// one step back: `features`, all well before, are as they were.
    fn replaced_and_undone(
        mut self,
        with: Value,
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
        let mut command = with;
        command["cmd"] = json!("replace_component");
        command["occurrence"] = json!(self.old.to_string());
        if command.get("path").is_some() {
            command["base"] = json!(self.dir.to_string_lossy());
        }
        let reply = run(&mut self.doc, command);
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

/// The slots of the answer's rows of the feature `uid`, in order; every one
/// matched, or none, each saying so.
fn rows(reply: &Value, uid: FeatureUid, matched: bool) -> Vec<String> {
    let mut slots: Vec<String> = reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["feature"] == uid.to_string())
        .map(|r| {
            assert_eq!(r["matched"].is_null(), !matched, "{r}");
            if !matched {
                assert_eq!(r["message"], NO_SKETCH, "{r}");
            }
            r["slot"].as_str().unwrap().to_owned()
        })
        .collect();
    slots.sort();
    slots
}

const NO_SKETCH: &str = "the replacement has no sketch geometry that matches it; it stays, marked \
                         as broken, until it is given new geometry";
const NO_PROFILE: &str = "its profiles or curves are of a replaced component and the replacement \
                          does not have them; give it others";

/// The sketch a marked profile names.
fn missing() -> String {
    FeatureUid::MISSING.to_string()
}

/// The path along the marker's edge.
fn is_marked_path(path: &Value) -> bool {
    path["edges"][0]
        .as_str()
        .is_some_and(|edge| edge.contains(":replaced|"))
}

#[test]
fn features_of_a_linked_region_without_a_counterpart_stay_marked() {
    let mut rig = Rig::new("7075-region");
    let profiles = rig.profiles();
    let extrude = add(
        &mut rig.doc,
        json!({"type": "extrude", "profiles": profiles,
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
    );
    let surface = add(
        &mut rig.doc,
        json!({"type": "extrude", "surface": true, "profiles": profiles,
               "curves": {"sketch": rig.flat.to_string(), "curves": ["c14"]},
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
    );
    let def = rig.surface_sweep();
    let sweep = add(&mut rig.doc, def);
    let def = rig.revolve();
    let revolve = add(&mut rig.doc, def);
    let mut section = profiles[0].clone();
    section["type"] = json!("profile");
    let loft = add(
        &mut rig.doc,
        json!({"type": "loft", "operation": "new_body", "sections": [
            section,
            {"type": "profile", "sketch": rig.own.to_string(), "region": rig.own_region}]}),
    );
    let marked = json!({"sketch": missing(), "region": rig.region});
    let own = rig.own.to_string();
    let features = [extrude, surface, sweep, revolve, loft];
    rig.replaced_and_undone(json!({"path": "bare.mitcad"}), &features, |doc, reply| {
        assert_eq!(rows(reply, extrude, false), ["profiles 1"]);
        assert_eq!(rows(reply, surface, false), ["curves", "profiles 1"]);
        assert_eq!(rows(reply, sweep, false), ["curves", "profiles 1"]);
        assert_eq!(rows(reply, revolve, false), ["axis", "profiles 1"]);
        assert_eq!(rows(reply, loft, false), ["sections 1"]);
        for uid in [extrude, surface, sweep, revolve] {
            assert_eq!(written(doc, uid)["profiles"], json!([marked]));
            assert_eq!(failure(doc, uid).as_deref(), Some(NO_PROFILE), "{uid}");
        }
        // What is swept beside the region stays of its sketch.
        for uid in [surface, sweep] {
            assert_eq!(
                written(doc, uid)["curves"],
                json!({"sketch": missing(), "curves": ["c14"]})
            );
        }
        let sections = written(doc, loft)["sections"].clone();
        assert_eq!(
            sections[0],
            json!({"type": "profile", "sketch": missing(), "region": marked["region"]})
        );
        assert_eq!(sections[1]["sketch"], own);
        let failed = failure(doc, loft).expect("the loft fails");
        assert!(failed.contains(NO_PROFILE), "{failed}");
    });
}

#[test]
fn a_sweep_and_lofts_of_curves_as_a_profile_without_a_counterpart_stay_marked() {
    let mut rig = Rig::new("7075-curves");
    let (up, links) = rig.up();
    let drawn = rig.square();
    let sweep = add(
        &mut rig.doc,
        json!({"type": "sweep", "operation": "new_body", "profile_curves": drawn,
               "path": up, "datum_links": links}),
    );
    let loft = add(
        &mut rig.doc,
        json!({"type": "loft", "operation": "new_body", "rails": [up], "datum_links": links,
               "sections": [
                   {"type": "profile_curves", "entries": drawn},
                   {"type": "profile", "sketch": rig.own.to_string(),
                    "region": rig.own_region}]}),
    );
    // A section of curves of a surface loft is such a field too.
    let surface = add(
        &mut rig.doc,
        json!({"type": "loft", "surface": true, "operation": "new_body", "rails": [up],
               "datum_links": links, "sections": [
                   {"type": "curves", "sketch": rig.space.to_string(),
                    "curves": ["c5", "c6", "c7", "c8"]},
                   {"type": "curves", "sketch": rig.own.to_string(),
                    "curves": ["c5", "c6", "c7", "c8"]}]}),
    );
    let square = json!({"sketch": missing(), "curves": ["c5", "c6", "c7", "c8"]});
    let features = [sweep, loft, surface];
    rig.replaced_and_undone(json!({"path": "bare.mitcad"}), &features, |doc, reply| {
        assert_eq!(rows(reply, sweep, false), ["path", "profile curves 1"]);
        let def = written(doc, sweep);
        assert_eq!(def["profile_curves"], json!([square]), "{def}");
        assert!(is_marked_path(&def["path"]), "{def}");
        assert_eq!(def.get("datum_links"), None, "{def}");
        assert_eq!(failure(doc, sweep).as_deref(), Some(NO_PROFILE));
        for uid in [loft, surface] {
            assert_eq!(rows(reply, uid, false), ["rails 1", "sections 1"]);
            let def = written(doc, uid);
            assert!(is_marked_path(&def["rails"][0]), "{def}");
            assert_eq!(def.get("datum_links"), None, "{def}");
            let failed = failure(doc, uid).expect("the loft fails");
            assert!(failed.contains(NO_PROFILE), "{failed}");
        }
        let section = written(doc, loft)["sections"][0].clone();
        assert_eq!(section["entries"], json!([square]), "{section}");
        let section = written(doc, surface)["sections"][0].clone();
        assert_eq!(section["sketch"], missing(), "{section}");
        assert_eq!(section["curves"], square["curves"], "{section}");
    });
}

#[test]
fn what_is_picked_in_a_linked_region_s_sketch_follows_the_region_to_the_replacement() {
    let mut rig = Rig::new("7075-follows");
    let def = rig.surface_sweep();
    let sweep = add(&mut rig.doc, def);
    let def = rig.revolve();
    let revolve = add(&mut rig.doc, def);
    let (new, region, link) = (
        rig.new_flat.to_string(),
        region(&rig.doc, rig.new_flat),
        rig.link(),
    );
    rig.replaced_and_undone(json!({"with": "New"}), &[sweep, revolve], |doc, reply| {
        assert_eq!(rows(reply, sweep, true), ["curves", "profiles 1"]);
        assert_eq!(rows(reply, revolve, true), ["axis", "profiles 1"]);
        for uid in [sweep, revolve] {
            assert_eq!(failure(doc, uid), None, "{uid}");
            assert_eq!(
                written(doc, uid)["profiles"],
                json!([{"sketch": new, "region": region, "link": link}])
            );
        }
        assert_eq!(
            written(doc, sweep)["curves"],
            json!({"sketch": new, "curves": ["c14"]})
        );
        assert_eq!(
            written(doc, revolve)["axis"],
            json!({"sketch": new, "curve": "c11"})
        );
    });
}
