// SPDX-License-Identifier: MIT
//! Replace Component where the marks alone refused the replacement
//! (mitcad#7250), with the mock kernel. A component, 200 mm along X, has two
//! rectangles from the same corner in its base plane and one 40 mm up, each
//! in a sketch of its own with the same curve ids, so that their regions
//! have one key, and a pipe. It is replaced by a linked file that has a box
//! alone:
//!
//! - a rectangular pattern bounded by a linked region stays, marked;
//! - so do a loft between two of the rectangles, a surface loft between
//!   their curves, a loft and a sweep to two points of a sketch, and a cell
//!   grid whose profile and keep-out are of two sketches: their two marks
//!   are equal, and are still two picks;
//! - a hose at the end of the pipe, where the box has a face, stays where it
//!   was, that end lost;
//! - faces copied from two bodies stay, marked on the one body there is, and
//!   a curve over two faces of a box stays when a file of two boxes has the
//!   one on its second box and the other nowhere.
//!
//! Nothing refuses the replacement, the design reads back with the marks, and
//! one undo step brings the old state back each time. A section, a point or
//! a region picked twice is refused as before.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::FeatureDef;
use mitcad_model::flex::EndPort;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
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

/// A sketch on `plane` with the rectangle c5 to c8 from `from` to `to`, its
/// corners p1 to p4, and the line c11 apart from it.
fn rectangle(
    doc: &mut Document<MockKernel>,
    plane: &str,
    from: [i32; 2],
    to: [i32; 2],
) -> FeatureUid {
    add(
        doc,
        json!({"type": "sketch", "plane": plane, "entities": [
            {"id": "p1", "type": "point", "at": from},
            {"id": "p2", "type": "point", "at": [to[0], from[1]]},
            {"id": "p3", "type": "point", "at": to},
            {"id": "p4", "type": "point", "at": [from[0], to[1]]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c8", "type": "line", "start": "p4", "end": "p1"},
            {"id": "p9", "type": "point", "at": [from[0], to[1] + 20]},
            {"id": "p10", "type": "point", "at": [from[0], to[1] + 30]},
            {"id": "c11", "type": "line", "start": "p9", "end": "p10"}]}),
    )
}

/// The plane `distance` from an origin plane.
fn offset_plane(doc: &mut Document<MockKernel>, plane: &str, distance: i32) -> String {
    add(
        doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": plane, "distance": distance}}),
    )
    .to_string()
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
    /// The component's box.
    block: FeatureUid,
    /// The component's rectangles: 10 x 10 and 3 x 3 in its base plane, and
    /// 10 x 10 at 40 mm up.
    low: FeatureUid,
    small: FeatureUid,
    high: FeatureUid,
    /// The key of the region of each of them.
    region: String,
    /// The component's pipe, down along Z to (15, 10, 20).
    pipe: FeatureUid,
}

impl Rig {
    fn new(test: &str) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let (_, old) = doc
            .create_component(Some("Old"), Transform::translation([200.0, 0.0, 0.0]), true)
            .unwrap();
        let block = block(&mut doc);
        let low = rectangle(&mut doc, "xy", [0, 0], [10, 10]);
        let small = rectangle(&mut doc, "xy", [0, 0], [3, 3]);
        let above = offset_plane(&mut doc, "xy", 40);
        let high = rectangle(&mut doc, &above, [0, 0], [10, 10]);
        let key = region(&doc, low);
        for other in [small, high] {
            assert_eq!(region(&doc, other), key, "{other}");
        }
        let pipe = add(
            &mut doc,
            json!({"type": "pipe", "size": 10, "operation": "new_body",
                   "path": {"fixed_curves": [
                       {"type": "line", "start": [15, 10, 60], "end": [15, 10, 20]}]}}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        Self {
            doc,
            dir: mitcad_model::testing::unique_temp_dir(test),
            old,
            block,
            low,
            small,
            high,
            region: key,
            pipe,
        }
    }

    fn link(&self) -> Value {
        json!({"source": self.old.to_string()})
    }

    /// The links of `sketches`, for the paths along them.
    fn links(&self, sketches: &[FeatureUid]) -> Value {
        let mut links = json!({});
        for sketch in sketches {
            links[sketch.to_string()] = self.link();
        }
        links
    }

    /// The region of a sketch of the component where it is seen.
    fn profile(&self, sketch: FeatureUid) -> Value {
        json!({"sketch": sketch.to_string(), "region": self.region, "link": self.link()})
    }

    /// That region as a section of a loft.
    fn section(&self, sketch: FeatureUid) -> Value {
        let mut section = self.profile(sketch);
        section["type"] = json!("profile");
        section
    }

    /// A rectangle of the design's own from `from` to `to`, extruded.
    fn plate(&mut self, from: [i32; 2], to: [i32; 2]) -> FeatureUid {
        let sketch = rectangle(&mut self.doc, "xy", from, to);
        let region = region(&self.doc, sketch);
        add(
            &mut self.doc,
            json!({"type": "extrude", "operation": "new_body",
                   "profiles": [{"sketch": sketch.to_string(), "region": region}],
                   "extent": {"type": "distance", "distance": 5}}),
        )
    }

    /// A square of the design's own about the middle of `low`'s first line,
    /// square to it.
    fn across(&mut self) -> Value {
        let plane = offset_plane(&mut self.doc, "yz", 205);
        let sketch = rectangle(&mut self.doc, &plane, [-1, -1], [1, 1]);
        json!({"sketch": sketch.to_string(), "region": region(&self.doc, sketch)})
    }

    /// The point of `low` with this id.
    fn corner(&self, id: &str) -> Value {
        json!({"sketch": self.low.to_string(), "point": id})
    }

    /// The first line of `low`, from p1 to p2.
    fn edge(&self) -> Value {
        json!({"sketch": self.low.to_string(), "curves": ["c5"]})
    }

    /// A cell grid in the region of `low` with this keep-out.
    fn grid(&self, keepout: FeatureUid) -> Value {
        json!({"type": "cell_grid", "profiles": [self.profile(self.low)],
               "keepouts": [self.profile(keepout)], "size": 1, "web": 0.5, "depth": 2,
               "direction": "positive"})
    }

    /// Why a feature is refused as it is added.
    fn refused(&mut self, def: Value) -> String {
        let command = json!({"cmd": "add_feature", "def": def}).to_string();
        match self.doc.command(&command) {
            Ok(_) => panic!("{command}: added"),
            Err(error) => error.to_string(),
        }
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

    /// [`Rig::replaced_by_boxes`] with one box.
    fn replaced_and_undone(
        self,
        features: &[FeatureUid],
        check: impl Fn(&Document<MockKernel>, &Value),
    ) {
        self.replaced_by_boxes(1, features, check);
    }

    /// Replaces the component by a linked file with `boxes` boxes alone, with
    /// `check` of the design and the answer, then of the design read back from
    /// its text, and takes the one step back: `features`, all well before, are
    /// as they were.
    fn replaced_by_boxes(
        mut self,
        boxes: usize,
        features: &[FeatureUid],
        check: impl Fn(&Document<MockKernel>, &Value),
    ) {
        let mut bare = Document::new(MockKernel::default());
        for _ in 0..boxes {
            block(&mut bare);
        }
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

/// The slots of the answer's rows of the feature `uid`, in order, none
/// matched and each saying `message`.
fn unmatched(reply: &Value, uid: FeatureUid, message: &str) -> Vec<String> {
    let mut slots: Vec<String> = reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["feature"] == uid.to_string())
        .map(|r| {
            assert_eq!(r["matched"], Value::Null, "{r}");
            assert_eq!(r["message"], message, "{r}");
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

/// A point marked as the edge between the marker face and itself.
fn is_marked_point(point: &Value) -> bool {
    point["edge"]
        .as_str()
        .is_some_and(|edge| edge.contains(":replaced|"))
}

#[test]
fn a_pattern_bounded_by_a_linked_region_without_a_counterpart_stays_marked() {
    let mut rig = Rig::new("7250-boundary");
    // Its middle is at (203, 5); the region is from 200 to 210 along X, so
    // that the last of the four is left out.
    let peg = rig.plate([202, 4], [204, 6]);
    let profile = rig.profile(rig.low);
    let pattern = add(
        &mut rig.doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "bodies", "bodies": [format!("{peg}.b0")]},
               "direction1": {"axis": {"type": "origin", "axis": "x"},
                              "quantity": 4, "distance": 3},
               "distance_type": "spacing",
               "boundary": {"type": "profile", "profile": profile}}),
    );
    let made = |doc: &Document<MockKernel>| {
        (0..3)
            .filter(|i| doc.body_shape(BodyUid::new(pattern, *i)).is_some())
            .count()
    };
    assert_eq!(made(&rig.doc), 2);
    let marked = json!({"type": "profile",
                        "profile": {"sketch": missing(), "region": rig.region}});
    rig.replaced_and_undone(&[pattern], |doc, reply| {
        assert_eq!(unmatched(reply, pattern, NO_SKETCH), ["boundary"]);
        assert_eq!(written(doc, pattern)["boundary"], marked);
        assert_eq!(failure(doc, pattern).as_deref(), Some(NO_PROFILE));
        // The missing sketch is none it refers to.
        let references = doc.feature(pattern).unwrap().def.info().references();
        assert!(!references.features.contains(&FeatureUid::MISSING));
    });
}

#[test]
fn lofts_with_two_sections_without_a_counterpart_stay_with_both_marked() {
    let mut rig = Rig::new("7250-lofts");
    let both = [rig.low, rig.high];
    let sections = both.map(|s| rig.section(s));
    let regions = add(
        &mut rig.doc,
        json!({"type": "loft", "operation": "new_body", "sections": sections}),
    );
    // A loft may link the sketches its rails run along.
    let rails = both.map(|s| json!({"sketch": s.to_string(), "curves": ["c11"]}));
    let sections = both.map(
        |s| json!({"type": "curves", "sketch": s.to_string(), "curves": ["c5", "c6", "c7", "c8"]}),
    );
    let links = rig.links(&both);
    let curves = add(
        &mut rig.doc,
        json!({"type": "loft", "surface": true, "operation": "new_body",
               "sections": sections, "rails": rails, "datum_links": links}),
    );
    let mut across = rig.across();
    across["type"] = json!("profile");
    let [start, end] = ["p1", "p2"].map(|id| json!({"type": "point", "point": rig.corner(id)}));
    let (edge, links) = (rig.edge(), rig.links(&[rig.low]));
    let points = add(
        &mut rig.doc,
        json!({"type": "loft", "operation": "new_body", "sections": [start, across, end],
               "rails": [edge], "datum_links": links}),
    );
    let marked = json!({"type": "profile", "sketch": missing(), "region": rig.region});
    rig.replaced_and_undone(&[regions, curves, points], |doc, reply| {
        assert_eq!(
            unmatched(reply, regions, NO_SKETCH),
            ["sections 1", "sections 2"]
        );
        assert_eq!(written(doc, regions)["sections"], json!([marked, marked]));
        assert_eq!(
            unmatched(reply, curves, NO_SKETCH),
            ["rails 1", "rails 2", "sections 1", "sections 2"]
        );
        let sections = written(doc, curves)["sections"].clone();
        assert_eq!(sections[0]["sketch"], missing(), "{sections}");
        assert_eq!(sections[0], sections[1]);
        for uid in [regions, curves] {
            let failed = failure(doc, uid).expect("the loft fails");
            assert!(failed.contains(NO_PROFILE), "{failed}");
        }
        assert_eq!(
            unmatched(reply, points, NO_SKETCH),
            ["rails 1", "sections 1", "sections 3"]
        );
        let sections = written(doc, points)["sections"].clone();
        assert!(is_marked_point(&sections[0]["point"]), "{sections}");
        assert_eq!(sections[0], sections[2]);
        assert!(failure(doc, points).is_some());
    });
}

#[test]
fn a_sweep_to_two_points_without_a_counterpart_stays_with_both_marked() {
    let mut rig = Rig::new("7250-points");
    let across = rig.across();
    let ends = ["p1", "p2"].map(|id| rig.corner(id));
    let (edge, links) = (rig.edge(), rig.links(&[rig.low]));
    let sweep = add(
        &mut rig.doc,
        json!({"type": "sweep", "operation": "new_body", "profiles": [across],
               "path": edge, "profile_points": ends, "datum_links": links}),
    );
    rig.replaced_and_undone(&[sweep], |doc, reply| {
        assert_eq!(
            unmatched(reply, sweep, NO_SKETCH),
            ["path", "profile points 1", "profile points 2"]
        );
        let def = written(doc, sweep);
        assert!(is_marked_point(&def["profile_points"][0]), "{def}");
        assert_eq!(def["profile_points"][0], def["profile_points"][1]);
        assert_eq!(def["profile_points"].as_array().unwrap().len(), 2);
        assert!(failure(doc, sweep).is_some(), "{def}");
    });
}

#[test]
fn a_cell_grid_with_a_keep_out_of_another_sketch_stays_with_both_marked() {
    let mut rig = Rig::new("7250-grid");
    rig.plate([195, -5], [215, 15]);
    let def = rig.grid(rig.small);
    let grid = add(&mut rig.doc, def);
    let marked = json!([{"sketch": missing(), "region": rig.region}]);
    rig.replaced_and_undone(&[grid], |doc, reply| {
        assert_eq!(
            unmatched(reply, grid, NO_SKETCH),
            ["keepouts 1", "profiles 1"]
        );
        let def = written(doc, grid);
        assert_eq!(def["profiles"], marked, "{def}");
        assert_eq!(def["keepouts"], marked, "{def}");
        assert_eq!(failure(doc, grid).as_deref(), Some(NO_PROFILE));
    });
}

#[test]
fn a_flex_item_s_port_matched_to_a_face_that_is_no_end_stays_marked() {
    let mut rig = Rig::new("7250-port");
    let end = format!("{}:end", rig.pipe);
    // Where the hose's link has the pipe, 200 mm along X: the mock kernel
    // gives a port as it is set here, also of a moved body.
    rig.doc.kernel().end_ports.borrow_mut().insert(
        end.clone(),
        EndPort {
            position: [215.0, 10.0, 20.0],
            direction: [0.0, 0.0, -1.0],
            x_axis: [1.0, 0.0, 0.0],
            size: [10.0, 10.0],
        },
    );
    let body = format!("{}.b0", rig.pipe);
    let mut links = json!({});
    links[&body] = rig.link();
    let hose = add(
        &mut rig.doc,
        json!({"type": "flex", "links": links,
               "item": {"name": "Hose 10", "section": {"type": "round", "diameter": 10},
                        "wall": 1.5, "bend_radius": 30},
               "nodes": [
                   {"id": "n1", "at": [215, 10, 20], "port": {"body": body, "face": end}},
                   {"id": "n2", "at": [215, 10, -30]}]}),
    );
    assert!(rig.doc.warnings(hose).is_empty());
    // The first face of the box in the file is where the pipe ended.
    let there = SurfaceGeometry::Plane {
        origin: [15.0, 10.0, 20.0],
        normal: [0.0, 0.0, -1.0],
    };
    {
        let mut surfaces = rig.doc.kernel().surfaces.borrow_mut();
        surfaces.insert(end.clone(), there.clone());
        for n in hose.0 + 1..hose.0 + 20 {
            surfaces.insert(format!("F{n}:import(0)"), there.clone());
        }
    }
    rig.replaced_and_undone(&[hose], |doc, reply| {
        // The message is only given for a face matched at that place.
        let no_end = "the replacement's face there is not an end of a pipe or of a flex item; it \
                      stays, marked as broken, until it is given new geometry";
        assert_eq!(unmatched(reply, hose, no_end), ["nodes 1"]);
        assert_eq!(reply["unmatched"], 1, "{reply}");
        let def = written(doc, hose);
        let node = &def["nodes"][0];
        let on = node["port"]["body"].as_str().expect("a body");
        let (maker, _) = on.split_once('.').expect("a body");
        assert_eq!(node["port"]["face"], format!("{maker}:replaced({end})"));
        assert!(def["links"][on].is_object(), "{def}");
        // It is where it was, and says that its end is gone.
        assert_eq!(node["at"], json!([215.0, 10.0, 20.0]));
        assert_eq!(failure(doc, hose), None);
        assert!(doc.body_shape(BodyUid::new(hose, 0)).is_some());
        assert_eq!(
            doc.warnings(hose).to_vec(),
            ["the end the item was attached to no longer exists; the node stays where it was"]
        );
    });
}

const NO_FACE: &str = "the replacement has no face that matches it by name or by place; it \
                       stays, marked as broken, until it is given new geometry";

#[test]
fn copied_faces_of_two_bodies_without_a_counterpart_stay_marked_on_one() {
    let mut rig = Rig::new("7250-reference");
    let component = rig.doc.assembly().occurrence(rig.old).unwrap().component;
    rig.doc.activate_component(component).unwrap();
    let other = block(&mut rig.doc);
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let bodies = [rig.block, other];
    let sources = bodies.map(|made| {
        json!({"body": format!("{made}.b0"), "link": rig.link(), "faces": [format!("{made}:top")]})
    });
    let copied = add(
        &mut rig.doc,
        json!({"type": "reference_faces", "sources": sources}),
    );
    rig.replaced_and_undone(&[copied], |doc, reply| {
        assert_eq!(
            unmatched(reply, copied, NO_FACE),
            ["sources 1", "sources 2"]
        );
        let def = written(doc, copied);
        let body = def["sources"][0]["body"].as_str().expect("a body");
        let (maker, _) = body.split_once('.').expect("a body");
        for (source, made) in def["sources"].as_array().unwrap().iter().zip(bodies) {
            assert_eq!(source["body"], body, "{def}");
            let marked = format!("{maker}:replaced({made}:top)");
            assert_eq!(source["faces"], json!([marked]), "{def}");
        }
        assert!(failure(doc, copied).is_some(), "{def}");
    });
}

#[test]
fn a_curve_over_faces_matched_and_marked_on_two_bodies_stays() {
    let mut rig = Rig::new("7250-curve");
    let body = format!("{}.b0", rig.block);
    let [top, side] = ["top", "side0"].map(|role| format!("{}:{role}", rig.block));
    let mut links = json!({});
    links[&body] = rig.link();
    let curve = add(
        &mut rig.doc,
        json!({"type": "curve_on_face", "face": {"body": body, "face": top},
               "faces": [{"body": body, "face": side}], "links": links,
               "points": [[5, 5, 10], [5, 2, 10], [5, 0, 5]]}),
    );
    // The top is where the first face of the file's second box is.
    let there = SurfaceGeometry::Plane {
        origin: [5.0, 5.0, 10.0],
        normal: [0.0, 0.0, 1.0],
    };
    {
        let mut surfaces = rig.doc.kernel().surfaces.borrow_mut();
        surfaces.insert(top, there.clone());
        for n in curve.0 + 1..curve.0 + 20 {
            surfaces.insert(format!("F{n}:import(6)"), there.clone());
        }
    }
    rig.replaced_by_boxes(2, &[curve], |doc, reply| {
        let rows: Vec<(&Value, &Value)> = reply["references"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["feature"] == curve.to_string())
            .map(|r| (&r["slot"], &r["matched"]))
            .collect();
        assert_eq!(
            rows,
            [
                (&json!("face"), &json!("geometry")),
                (&json!("faces 1"), &Value::Null)
            ]
        );
        let def = written(doc, curve);
        let on = def["face"]["body"].as_str().expect("a body");
        let (maker, _) = on.split_once('.').expect("a body");
        assert_eq!(
            def["face"],
            json!({"body": format!("{maker}.b1"), "face": format!("{maker}:import(6)")})
        );
        assert_eq!(
            def["faces"],
            json!([{"body": format!("{maker}.b0"), "face": format!("{maker}:replaced({side})")}])
        );
        assert!(failure(doc, curve).is_some(), "{def}");
    });
}

#[test]
fn a_section_a_point_or_a_region_picked_twice_is_still_refused() {
    let mut rig = Rig::new("7250-twice");
    let section = rig.section(rig.low);
    let refused = rig.refused(json!({"type": "loft", "operation": "new_body",
                                     "sections": [section, section]}));
    assert!(
        refused.contains("section 2: it is listed more than once"),
        "{refused}"
    );
    let across = rig.across();
    let (corner, edge, links) = (rig.corner("p1"), rig.edge(), rig.links(&[rig.low]));
    let refused = rig.refused(json!({"type": "sweep", "operation": "new_body",
                                     "profiles": [across], "path": edge,
                                     "profile_points": [corner, corner],
                                     "datum_links": links}));
    assert!(
        refused.contains("a point is selected twice as a profile"),
        "{refused}"
    );
    let def = rig.grid(rig.low);
    let refused = rig.refused(def);
    assert!(
        refused.contains("a region is picked both as a profile and as a keep-out profile"),
        "{refused}"
    );
    mitcad_model::testing::remove_temp(&rig.dir);
}
