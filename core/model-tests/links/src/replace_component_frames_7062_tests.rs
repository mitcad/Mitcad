// SPDX-License-Identifier: MIT
//! Replace Component and a frame read as an axis or a point, and a frame
//! that nothing stands for (mitcad#7062), with the mock kernel. A library
//! fitting inserted with options is a derived part 100 mm along X, and
//! features of the design pick its `end_b` as the part's own (`{"mount":
//! "F7:mount(end_b)"}`). It is replaced
//!
//! - by a linked file with an `end_b` 30 mm further: a circular pattern
//!   turns about the new frame, and planes that name the frame twice, as a
//!   point or a plane and as an axis, are on it with both; a joint's
//!   direction at a fixed point, which takes no joint origin of a linked
//!   design, is marked;
//! - by a copy of that file, whose frame is the design's own: the joint's
//!   direction is along the new frame (mitcad#7218);
//! - by a linked file without a frame left for it: each field of those
//!   planes is marked in the form it takes, and a Move/Copy from or onto the
//!   frame stays, marked. So does one from a coordinate system, a joint
//!   origin or a construction plane of a replaced component, and a feature
//!   with two picks that nothing stands for.
//!
//! Nothing refuses the replacement, and one undo step brings the old state
//! back each time.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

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

/// A design of one body `Height` high, an option of the part, and its mount
/// frames, each a name, an origin and its z, up or down.
fn design(frames: &[(&str, [f64; 3], f64)]) -> String {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Height", "expression": "40 mm"}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [-10.0, -10.0], &num(20.0), &num(20.0))
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": "Height"},
                   "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    for (name, origin, up) in frames {
        add(
            &mut doc,
            json!({"type": "joint_origin",
                   "geometry": {"origin": origin, "normal": [0, 0, up], "x_axis": [1, 0, 0]},
                   "mount": {"name": name, "kind": "face", "joint": "revolute"}}),
        );
    }
    doc.to_json()
}

const END_A: (&str, [f64; 3], f64) = ("end_a", [0.0, 0.0, 15.0], -1.0);

fn text_of(name: &str) -> Option<String> {
    Some(match name {
        "typical" => design(&[END_A, ("end_b", [0.0, 0.0, 23.0], 1.0)]),
        "longer" => design(&[END_A, ("end_b", [30.0, 0.0, 25.0], 1.0)]),
        // Its one frame is taken by its name.
        "short" => design(&[END_A]),
        _ => return None,
    })
}

/// The designs as a library's components.
struct Fittings;

impl LinkResolver for Fittings {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let text = text_of(&request.component)
            .ok_or_else(|| format!("the library has no {}", request.component))?;
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-fittings".to_owned(),
            url: "https://example.org/fittings.git".to_owned(),
            library_name: "Test fittings".to_owned(),
            component: request.component.clone(),
            authors: vec!["Fitting makers".to_owned()],
            path: format!("parts/{}.mitcad", request.component),
            name: request.component.clone(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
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

/// A design and the occurrence whose component is replaced.
struct Rig {
    doc: Document<MockKernel>,
    dir: PathBuf,
    old: OccurrenceUid,
}

impl Rig {
    /// With the fitting at x = 100, a library part with a value of its own.
    fn with_fitting(test: &str) -> Self {
        let mut doc = Document::new(MockKernel::default());
        doc.set_link_resolver(Some(Arc::new(Fittings)));
        let inserted = run(
            &mut doc,
            json!({"cmd": "insert_component", "name": "Fitting",
                   "library": {"id": "test-fittings", "url": "https://example.org/fittings.git",
                               "rev": V1, "component": "typical"},
                   "parameters": {"Height": "41 mm"},
                   "transform": {"translation": [100, 0, 0]}}),
        );
        Self {
            old: inserted["occurrence"].as_str().unwrap().parse().unwrap(),
            doc,
            dir: mitcad_model::testing::unique_temp_dir(test),
        }
    }

    /// The fitting's `end_b` as its derived part's own frame, and the links
    /// of a feature that reads it.
    fn own_frame(&self) -> (Value, Value) {
        let component = self.doc.assembly().occurrence(self.old).unwrap().component;
        let part = self
            .doc
            .features()
            .find(|f| f.component == component && matches!(f.def, FeatureDef::DerivedPart(_)))
            .expect("a derived part")
            .uid;
        (
            json!({"mount": format!("{part}:mount(end_b)")}),
            self.links(part),
        )
    }

    /// `datum_links` of `uid`, read through the old occurrence.
    fn links(&self, uid: impl ToString) -> Value {
        let mut links = json!({});
        links[uid.to_string()] = json!({"source": self.old.to_string()});
        links
    }

    /// A box of the component being edited.
    fn block(&mut self) -> FeatureUid {
        add(
            &mut self.doc,
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                   "width": 10, "height": 10, "operation": "new_body"}),
        )
    }

    /// A component with a box, at the origin.
    fn component(&mut self, name: &str) -> OccurrenceUid {
        let (_, occurrence) = self
            .doc
            .create_component(Some(name), Transform::IDENTITY, true)
            .unwrap();
        self.block();
        self.doc.activate_component(ComponentUid::ROOT).unwrap();
        occurrence
    }

    /// Two moves of a box of the design between the frame `picked`, on the
    /// old occurrence, and a coordinate system of the design: from it and
    /// back onto it.
    fn moves(&mut self, picked: &Value) -> [FeatureUid; 2] {
        let body = self.block();
        let system = add(
            &mut self.doc,
            json!({"type": "coordinate_system", "origin": "origin"}),
        );
        let there = json!({"coordinate_system": picked,
                           "coordinate_system_occurrence": self.old.to_string()});
        let here = json!({"coordinate_system": system.to_string()});
        [(&there, &here), (&here, &there)].map(|(from, to)| {
            add(
                &mut self.doc,
                json!({"type": "move", "bodies": [format!("{body}.b0")],
                       "transform": {"type": "frame_to_frame", "from": from, "to": to}}),
            )
        })
    }

    /// Why a feature fails; None when it is well.
    fn failure(&self, uid: FeatureUid) -> Option<String> {
        match self.doc.status(uid) {
            Some(FeatureStatus::Failed(error)) => Some(error.message.clone()),
            Some(FeatureStatus::Ok) => None,
            other => panic!("{uid}: {other:?}"),
        }
    }

    /// A feature's definition as the `feature` query writes it.
    fn written(&self, uid: FeatureUid) -> Value {
        let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
        let answer: Value = serde_json::from_str(&self.doc.query(&asked).unwrap()).unwrap();
        answer["def"].clone()
    }

    /// The joint origin of the replacement's `end_b`.
    fn end_b(&self) -> FeatureUid {
        let component = self.doc.assembly().occurrence(self.old).unwrap().component;
        self.doc
            .features()
            .find(|f| {
                f.component == component
                    && matches!(&f.def, FeatureDef::JointOrigin(origin)
                        if origin.mount.as_ref().is_some_and(|m| m.name == "end_b"))
            })
            .expect("the replacement's frame")
            .uid
    }

    /// The definitions of `features` and why they fail.
    fn state(&self, features: &[FeatureUid]) -> Vec<(FeatureDef, Option<String>)> {
        features
            .iter()
            .map(|uid| {
                let def = self.doc.feature(*uid).unwrap().def.clone();
                (def, self.failure(*uid))
            })
            .collect()
    }

    /// Replaces the old component by the linked file `name` with `check` of
    /// the answer, then takes the one step back: the definitions of
    /// `features` and how they are, as they were.
    fn replaced_and_undone(
        &mut self,
        name: &str,
        features: &[FeatureUid],
        check: impl Fn(&Self, &Value),
    ) {
        std::fs::write(
            self.dir.join(format!("{name}.mitcad")),
            text_of(name).expect("a design"),
        )
        .unwrap();
        let before = self.state(features);
        let depth = self.doc.undo_depth();
        let reply = run(
            &mut self.doc,
            json!({"cmd": "replace_component", "occurrence": self.old.to_string(),
                   "path": format!("{name}.mitcad"), "base": self.dir.to_string_lossy()}),
        );
        check(self, &reply);
        assert_eq!(self.doc.undo_depth(), depth + 1);
        run(&mut self.doc, json!({"cmd": "undo"}));
        assert_eq!(self.state(features), before);
    }
}

/// The answer's row of the feature `uid`, its only one.
fn row(reply: &Value, uid: FeatureUid) -> Value {
    let rows: Vec<&Value> = reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["feature"] == uid.to_string())
        .collect();
    assert_eq!(rows.len(), 1, "{uid}: {reply}");
    rows[0].clone()
}

const SAME_NAME: &str = "its mount frame End B is the replacement's mount frame of the same name";
const NONE_LEFT: &str = "the replacement has no mount frame for End B; it stays, marked as broken, \
                         until it is given new geometry";

/// Two planes that name the frame `picked` twice: as the point the plane goes
/// through and as the axis its x is along, and as the plane it stands on and
/// as that axis. The second has no result, as a frame's z is square to its
/// plane, but names both all the same.
fn planes_naming_it_twice(rig: &mut Rig, picked: &Value, links: &Value) -> [FeatureUid; 2] {
    [
        json!({"type": "perpendicular_at_point", "face": "xz", "point": picked,
               "reference": picked}),
        json!({"type": "perpendicular_at_point", "face": picked,
               "point": {"point": [0, 0, 0]}, "reference": picked}),
    ]
    .map(|definition| {
        add(
            &mut rig.doc,
            json!({"type": "construction_plane", "definition": definition,
                   "datum_links": links}),
        )
    })
}

/// The other field of those planes that names the frame, beside `reference`.
const OTHER_FIELD: [&str; 2] = ["point", "face"];

/// The fields for a plane and for an axis have the marker's face, the one for
/// a point its edge, and the link leads to the marker's body.
fn assert_marked_each_in_its_form(rig: &Rig, planes: [FeatureUid; 2]) {
    for (uid, other) in planes.into_iter().zip(OTHER_FIELD) {
        let plane = rig.written(uid);
        let on_face = &plane["definition"]["reference"];
        let face = on_face["face"].as_str().expect("a face");
        assert!(face.ends_with(":replaced"), "{plane}");
        let marked = &plane["definition"][other];
        if other == "point" {
            assert_eq!(marked["edge"], format!("E{{{face}|{face}}}"), "{plane}");
        } else {
            assert_eq!(marked["face"], face, "{plane}");
        }
        assert_eq!(marked["body"], on_face["body"], "{plane}");
        let body = on_face["body"].as_str().expect("a body");
        assert_eq!(
            plane["links"],
            json!({body: {"source": rig.old.to_string()}}),
            "{plane}"
        );
        assert!(plane.get("datum_links").is_none(), "{plane}");
        assert!(rig.failure(uid).is_some(), "{plane}");
    }
}

#[test]
fn a_pattern_about_a_part_s_own_frame_turns_about_the_linked_replacement_s() {
    let mut rig = Rig::with_fitting("7062-axis");
    let turned = rig.component("Turned");
    let (frame, _) = rig.own_frame();
    let pattern = add(
        &mut rig.doc,
        json!({"type": "circular_pattern",
               "objects": {"type": "components", "occurrences": [turned.to_string()]},
               "axis": frame, "axis_occurrence": rig.old.to_string(),
               "quantity": 2, "angle": std::f64::consts::TAU}),
    );
    // The source at the origin and its copy, half a turn about the axis.
    let copy_at = |rig: &Rig, x: f64, what: &str| {
        assert_eq!(rig.failure(pattern), None, "{what}");
        let component = rig.doc.assembly().occurrence(turned).unwrap().component;
        let mut found: Vec<[f64; 3]> = rig
            .doc
            .instances()
            .into_iter()
            .filter(|i| i.component == component)
            .map(|i| i.transform.translation)
            .collect();
        found.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let wanted = [[0.0; 3], [x, 0.0, 0.0]];
        let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(
            found.len() == 2 && found.iter().zip(&wanted).all(|(a, b)| near(a, b)),
            "{what}: {found:?}"
        );
    };
    copy_at(&rig, 200.0, "about the part's frame");
    rig.replaced_and_undone("longer", &[pattern], |rig, reply| {
        assert_eq!(reply["unmatched"], 0, "{reply}");
        let row = row(reply, pattern);
        assert_eq!(row["matched"], "name", "{reply}");
        assert_eq!(row["message"], SAME_NAME, "{reply}");
        let written = rig.written(pattern);
        assert_eq!(written["axis"], rig.end_b().to_string(), "{written}");
        assert_eq!(written["axis_occurrence"], rig.old.to_string(), "{written}");
        copy_at(rig, 260.0, "about the replacement's");
    });
    copy_at(&rig, 200.0, "undone");
    mitcad_model::testing::remove_temp(&rig.dir);
}

#[test]
fn a_frame_named_as_a_plane_and_as_an_axis_or_a_point_does_not_refuse_the_replacement() {
    let mut rig = Rig::with_fitting("7062-twice");
    let (frame, links) = rig.own_frame();
    let planes = planes_naming_it_twice(&mut rig, &frame, &links);
    let [through_point, on_plane] = planes;
    // The second's words say that it read the frame's plane and its axis.
    let along_its_normal = |rig: &Rig, what: &str| {
        let said = rig.failure(on_plane).expect("its axis is square to it");
        assert!(
            said.contains("is along the face's normal"),
            "{what}: {said}"
        );
    };
    assert_eq!(rig.failure(through_point), None);
    along_its_normal(&rig, "before");

    rig.replaced_and_undone("longer", &planes, |rig, reply| {
        assert_eq!(reply["unmatched"], 0, "{reply}");
        let end_b = rig.end_b();
        for (uid, other) in planes.into_iter().zip(OTHER_FIELD) {
            assert_eq!(row(reply, uid)["message"], SAME_NAME, "{reply}");
            let plane = rig.written(uid);
            for field in ["reference", other] {
                assert_eq!(plane["definition"][field], end_b.to_string(), "{plane}");
            }
            assert_eq!(plane["datum_links"], rig.links(end_b), "{plane}");
        }
        // Both read the new frame: the one is well on it, the other says
        // what it said of the old one.
        assert_eq!(rig.failure(through_point), None);
        along_its_normal(rig, "replaced");
    });

    rig.replaced_and_undone("short", &planes, |rig, reply| {
        assert_eq!(reply["unmatched"], 2, "{reply}");
        for uid in planes {
            let row = row(reply, uid);
            assert_eq!(row["matched"], Value::Null, "{reply}");
            assert_eq!(row["message"], NONE_LEFT, "{reply}");
        }
        assert_marked_each_in_its_form(rig, planes);
    });
    mitcad_model::testing::remove_temp(&rig.dir);
}

/// Both moves between the old occurrence's frame and the design's are on the
/// timeline, the frame's side marked and the other as it was.
fn assert_moves_marked(rig: &Rig, reply: &Value, moves: [FeatureUid; 2]) {
    for (uid, side) in moves.into_iter().zip(["from", "to"]) {
        let row = row(reply, uid);
        assert_eq!(row["matched"], Value::Null, "{reply}");
        let message = row["message"].as_str().unwrap();
        assert!(message.contains("stays, marked as broken"), "{message}");
        let moved = rig.written(uid);
        let frame = &moved["transform"][side];
        let face = frame["coordinate_system"]["face"].as_str().unwrap_or("");
        assert!(face.ends_with(":replaced"), "{moved}");
        assert_eq!(
            frame["coordinate_system_occurrence"],
            rig.old.to_string(),
            "{moved}"
        );
        assert!(rig.failure(uid).is_some(), "{moved}");
    }
}

#[test]
fn a_move_from_a_frame_with_none_left_for_it_stays_marked() {
    let mut rig = Rig::with_fitting("7062-move");
    let (frame, _) = rig.own_frame();
    let moves = rig.moves(&frame);
    for uid in moves {
        assert_eq!(rig.failure(uid), None, "before");
    }
    rig.replaced_and_undone("short", &moves, |rig, reply| {
        assert_eq!(reply["unmatched"], 2, "{reply}");
        for uid in moves {
            assert_eq!(row(reply, uid)["message"], NONE_LEFT, "{reply}");
        }
        assert_moves_marked(rig, reply, moves);
    });
    mitcad_model::testing::remove_temp(&rig.dir);
}

#[test]
fn a_replaced_component_s_own_geometry_without_a_counterpart_stays_marked() {
    let mut rig = Rig::with_fitting("7062-own");
    let (_, old) = rig
        .doc
        .create_component(Some("Old"), Transform::translation([200.0, 0.0, 0.0]), true)
        .unwrap();
    rig.old = old;
    rig.block();
    let plane = json!({"origin": [0, 0, 10], "normal": [0, 0, 1], "x_axis": [1, 0, 0]});
    let picked = [
        json!({"type": "coordinate_system", "origin": "origin"}),
        json!({"type": "joint_origin", "geometry": plane}),
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}),
    ]
    .map(|def| add(&mut rig.doc, def));
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();

    let moves = picked.map(|uid| rig.moves(&json!(uid.to_string())));
    // The joint origin named twice, too.
    let origin = json!(picked[1].to_string());
    let links = rig.links(picked[1]);
    let planes = planes_naming_it_twice(&mut rig, &origin, &links);
    // Midway between two of them, both of which are lost.
    let [system, _, plane] = picked;
    let mut links = rig.links(system);
    links[plane.to_string()] = links[system.to_string()].clone();
    let midway = add(
        &mut rig.doc,
        json!({"type": "construction_plane", "datum_links": links,
               "definition": {"type": "midplane", "plane1": system.to_string(),
                              "plane2": plane.to_string()}}),
    );
    let mut all: Vec<FeatureUid> = moves.iter().flatten().chain(&planes).copied().collect();
    all.push(midway);
    for uid in moves.iter().flatten().chain([&planes[0], &midway]) {
        assert_eq!(rig.failure(*uid), None, "before");
    }
    rig.replaced_and_undone("short", &all, |rig, reply| {
        assert_eq!(reply["unmatched"], 10, "{reply}");
        for pair in moves {
            assert_moves_marked(rig, reply, pair);
        }
        assert_marked_each_in_its_form(rig, planes);
        // Both on the one face that is not there.
        let written = rig.written(midway);
        for field in ["plane1", "plane2"] {
            let face = written["definition"][field]["face"].as_str();
            assert!(face.is_some_and(|f| f.ends_with(":replaced")), "{written}");
        }
        assert!(rig.failure(midway).is_some(), "{written}");
    });
    mitcad_model::testing::remove_temp(&rig.dir);
}

/// A case of each kind of field that runs along a curve or takes a point of
/// a replaced component, with nothing standing for it: the feature stays,
/// each field marked in the form it takes. So does a sketch's projection of
/// a construction point.
#[test]
fn a_path_or_a_measured_point_without_a_counterpart_stays_marked() {
    let mut rig = Rig::with_fitting("7062-paths");
    let (_, old) = rig
        .doc
        .create_component(Some("Old"), Transform::translation([200.0, 0.0, 0.0]), true)
        .unwrap();
    rig.old = old;
    rig.block();
    let sketch = rig.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let line = run(
        &mut rig.doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch.to_string(), "start": [0, 0],
               "end": [40, 0]}),
    );
    let curve = line["made"][0].as_str().expect("the line").to_owned();
    let [point, further] = [3, 13].map(|z| {
        add(
            &mut rig.doc,
            json!({"type": "construction_point",
                   "definition": {"type": "coordinates", "frame": "origin",
                                  "x": 1, "y": 2, "z": z}}),
        )
    });
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let block = rig.block();
    let own = rig.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = rig
        .doc
        .add_rectangle(own, [0.0, 0.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;

    let along = json!({"sketch": sketch.to_string(), "curves": [curve]});
    let chain = json!({"sketch": sketch.to_string(), "curves": [curve], "chain": true});
    let one = json!({"sketch": sketch.to_string(), "curve": curve});
    let profile = json!({"sketch": own.to_string(), "region": region});
    let mut section = profile.clone();
    section["type"] = json!("profile");
    let halfway = json!({"type": "along_path", "path": one, "distance": 0.5});
    // Each feature and its paths' places in its definition.
    let cases: [(Value, &[&str]); 7] = [
        (
            json!({"type": "pipe", "path": along, "size": 4, "operation": "new_body"}),
            &["/path"],
        ),
        (
            json!({"type": "sweep", "profiles": [profile], "path": along, "guide_rail": chain,
                   "operation": "new_body"}),
            &["/path", "/guide_rail"],
        ),
        (
            json!({"type": "sweep", "profiles": [profile], "guide_rail": along,
                   "path": {"start": [0, 0, 0], "end": [0, 0, 50]}, "operation": "new_body"}),
            &["/guide_rail"],
        ),
        (
            json!({"type": "loft", "centerline": along, "operation": "new_body",
                   "sections": [section, {"type": "point", "point": {"point": [0, 0, 50]}}]}),
            &["/centerline"],
        ),
        (
            json!({"type": "construction_plane", "definition": halfway}),
            &["/definition/path"],
        ),
        (
            json!({"type": "construction_point", "definition": halfway}),
            &["/definition/path"],
        ),
        (
            json!({"type": "curve_on_face", "points": [[1, 1, 10], [8, 8, 10]],
                   "face": {"body": format!("{block}.b0"), "face": format!("{block}:top")},
                   "start": {"condition": "coincident", "curve": along}}),
            &["/start/curve"],
        ),
    ];
    let paths = cases.map(|(mut def, places)| {
        def["datum_links"] = rig.links(sketch);
        (add(&mut rig.doc, def), places)
    });
    // A point's x, and how far apart two points are.
    let pick =
        |uid: FeatureUid| json!({"occurrence": old.to_string(), "geometry": uid.to_string()});
    let measured = [
        json!({"type": "measured_parameter", "parameter": "across = 1 mm", "value": "x",
               "picks": [pick(point)]}),
        json!({"type": "measured_parameter", "parameter": "apart = 1 mm",
               "value": "minimum_distance", "picks": [pick(point)], "second": [pick(further)]}),
    ]
    .map(|def| add(&mut rig.doc, def));
    // The points are found; the mock kernel makes no shape of one to measure.
    const FOUND: &str = "does not support datum display";
    for uid in measured {
        let said = rig.failure(uid).expect("no shape of a point");
        assert!(said.contains(FOUND), "before: {said}");
    }
    let projected = rig.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    run(
        &mut rig.doc,
        json!({"cmd": "sketch.project", "sketch": projected.to_string(),
               "source": {"datum": point.to_string()}, "linked": true,
               "occurrence": old.to_string()}),
    );

    let mut all: Vec<FeatureUid> = paths.iter().map(|(uid, _)| *uid).collect();
    all.extend(measured);
    all.push(projected);
    rig.replaced_and_undone("short", &all, |rig, reply| {
        for (uid, places) in &paths {
            let matched: Vec<&Value> = reply["references"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["feature"] == uid.to_string())
                .map(|r| &r["matched"])
                .collect();
            assert_eq!(matched, vec![&Value::Null; places.len()], "{reply}");
            let written = rig.written(*uid);
            for place in *places {
                let path = written.pointer(place).expect("a path");
                let edge = path["edges"][0].as_str().unwrap_or("");
                assert!(edge.contains(":replaced|"), "{place}: {written}");
            }
            assert!(written.get("datum_links").is_none(), "{written}");
            assert!(rig.failure(*uid).is_some(), "{written}");
        }
        // The distance's two picks are on the one face that is not there.
        for (uid, lists) in measured
            .into_iter()
            .zip([&["picks"][..], &["picks", "second"]])
        {
            let written = rig.written(uid);
            for list in lists {
                let face = written[*list][0]["geometry"]["face"].as_str();
                assert!(face.is_some_and(|f| f.ends_with(":replaced")), "{written}");
            }
            let said = rig.failure(uid).expect("a lost pick");
            assert!(!said.contains(FOUND), "{said}");
        }
        // The projection is of the marker face, on its body.
        let written = rig.written(projected);
        let source = written["projections"][0]["source"].as_str();
        assert!(
            source.is_some_and(|s| s.ends_with(":replaced")),
            "{written}"
        );
        assert!(written["projections"][0]["body"].is_string(), "{written}");
    });
    mitcad_model::testing::remove_temp(&rig.dir);
}

#[test]
fn a_fixed_point_s_direction_along_a_frame_is_marked_not_refused() {
    let mut rig = Rig::with_fitting("7062-direction");
    rig.doc.set_occurrence_grounded(rig.old, true).unwrap();
    let held = rig.component("Held");
    let (frame, _) = rig.own_frame();
    let joint = run(
        &mut rig.doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": held.to_string(), "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": rig.old.to_string(), "geometry": {"point": [1, 2, 3]},
                     "direction": {"geometry": frame}}}),
    );
    let joint: FeatureUid = joint["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(rig.failure(joint), None, "before");
    rig.replaced_and_undone("longer", &[joint], |rig, reply| {
        assert_eq!(reply["unmatched"], 1, "{reply}");
        let row = row(reply, joint);
        assert_eq!(row["slot"], "b: direction", "{reply}");
        assert_eq!(row["matched"], Value::Null, "{reply}");
        assert_eq!(
            row["message"],
            "the replacement is a linked design, whose mount frames give a fixed point no \
             direction; its direction along the mount frame End B is lost, and the joint fails \
             until it is given a new one",
            "{reply}"
        );
        assert!(rig.failure(joint).is_some(), "{reply}");
    });
    mitcad_model::testing::remove_temp(&rig.dir);
}

#[test]
fn a_fixed_point_s_direction_goes_to_the_frame_of_a_copied_replacement() {
    let mut rig = Rig::with_fitting("7218-direction");
    rig.doc.set_occurrence_grounded(rig.old, true).unwrap();
    let held = rig.component("Held");
    let (frame, _) = rig.own_frame();
    let joint = run(
        &mut rig.doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": held.to_string(), "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": rig.old.to_string(), "geometry": {"point": [1, 2, 3]},
                     "direction": {"geometry": frame, "reverse": true}}}),
    );
    let joint: FeatureUid = joint["uid"].as_str().unwrap().parse().unwrap();
    // On the point, its z against the frame's.
    let stands = |rig: &Rig, when: &str| {
        assert_eq!(rig.failure(joint), None, "{when}");
        let at = rig.doc.placement(held).unwrap();
        for (got, want) in [
            (at.apply_point([0.0; 3]), [101.0, 2.0, 3.0]),
            (at.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, -1.0]),
        ] {
            assert!(
                (0..3).all(|k| (got[k] - want[k]).abs() < 1e-6),
                "{when}: {got:?}, not {want:?}"
            );
        }
    };
    stands(&rig, "before");
    std::fs::write(
        rig.dir.join("longer.mitcad"),
        text_of("longer").expect("a design"),
    )
    .unwrap();
    let before = rig.state(&[joint]);
    let reply = run(
        &mut rig.doc,
        json!({"cmd": "replace_component", "occurrence": rig.old.to_string(), "link": false,
               "path": "longer.mitcad", "base": rig.dir.to_string_lossy()}),
    );
    let row = row(&reply, joint);
    assert_eq!(row["slot"], "b: direction", "{reply}");
    assert_eq!(row["matched"], "name", "{reply}");
    assert_eq!(
        row["message"],
        "its direction is along the mount frame End B, the replacement's of the same name",
        "{reply}"
    );
    assert_eq!(
        rig.written(joint)["b"]["direction"]["geometry"],
        rig.end_b().to_string()
    );
    stands(&rig, "replaced");
    run(&mut rig.doc, json!({"cmd": "undo"}));
    assert_eq!(rig.state(&[joint]), before);
    stands(&rig, "undone");
    mitcad_model::testing::remove_temp(&rig.dir);
}
