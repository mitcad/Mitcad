// SPDX-License-Identifier: MIT
//! Replace Component re-points a feature's pick of a derived part's own
//! mount frame as it does a joint's (mitcad#6937), with the mock kernel. A
//! library fitting inserted with options is a derived part, and features of
//! the design pick its frame as the part's own (`{"mount":
//! "F7:mount(end_b)"}`): a construction plane with a sketch on it, a
//! mirror's plane. The fitting is replaced
//!
//! - by a linked file whose `end_b` is on itself, and by one whose `end_b`
//!   is on a component inside it: the picks are on that joint origin, their
//!   links and paths lead to the occurrence that has it;
//! - by a linked file without the name: the frame left takes its place and
//!   the row says that it was matched by order, and with no frame left the
//!   pick is marked;
//! - by a library part with options: the pick stays on the new derived part
//!   while that has the frame, else it goes to the joint origin.
//!
//! One undo step brings the old state back each time. A pattern that turns
//! about the frame needs an axis, which a joint origin does not give: it is
//! marked, and the replacement is not refused.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Datum;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A mount frame: its name, its height and its z, up or down, in its
/// component.
type Frame = (&'static str, f64, f64);

const TYPICAL: [Frame; 2] = [("end_a", 15.0, -1.0), ("end_b", 23.0, 1.0)];
/// Its first frame is no end: by order it would take `end_a`'s place.
const TALLER: [Frame; 3] = [
    ("drain", 5.0, -1.0),
    ("end_b", 25.0, 1.0),
    ("end_a", 17.0, -1.0),
];
/// As the taller one, its upper frame under another name.
const RENAMED: [Frame; 2] = [("outlet", 25.0, 1.0), ("end_a", 17.0, -1.0)];
/// Without an upper frame.
const SHORT: [Frame; 1] = [("end_a", 17.0, -1.0)];

/// A block 10 mm high and the frames, in the active component.
fn part(doc: &mut Document<MockKernel>, frames: &[Frame]) {
    doc.add_feature(
        &def(
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                   "width": 10, "height": 10, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    add_frames(doc, frames);
}

fn add_frames(doc: &mut Document<MockKernel>, frames: &[Frame]) {
    for (name, z, up) in frames {
        run(
            doc,
            json!({"cmd": "add_feature", "def": {"type": "joint_origin",
                "geometry": {"origin": [0, 0, z], "normal": [0, 0, up], "x_axis": [1, 0, 0]},
                "mount": {"name": name, "kind": "face", "joint": "revolute"}}}),
        );
    }
}

/// A design of one body `Height` high from z = 0, an option of the part, and
/// the frames.
fn single(frames: &[Frame]) -> String {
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
    add_frames(&mut doc, frames);
    doc.to_json()
}

/// A design of a Body with `end_a` and a Nut 20 mm up with `end_b`, which is
/// 25 mm up in the design, and a frame of its own made before theirs.
fn split() -> String {
    let mut doc = Document::new(MockKernel::default());
    add_frames(&mut doc, &[("flange", 3.0, -1.0)]);
    for (name, z, frame) in [
        ("Body", 0.0, ("end_a", 17.0, -1.0)),
        ("Nut", 20.0, ("end_b", 5.0, 1.0)),
    ] {
        doc.create_component(Some(name), Transform::translation([0.0, 0.0, z]), true)
            .unwrap();
        part(&mut doc, &[frame]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    doc.to_json()
}

/// Every design by its name.
fn text_of(name: &str) -> Option<String> {
    Some(match name {
        "typical" => single(&TYPICAL),
        "taller" => single(&TALLER),
        "renamed" => single(&RENAMED),
        "short" => single(&SHORT),
        "on_nut" => split(),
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

/// The fields of a command that name the design `name`, written to `dir`, as
/// a linked file.
fn linked(dir: &Path, name: &str) -> Value {
    std::fs::write(
        dir.join(format!("{name}.mitcad")),
        text_of(name).expect("a design"),
    )
    .unwrap();
    json!({"path": format!("{name}.mitcad"), "base": dir.to_string_lossy()})
}

/// The same as a library part with a value of its own: a derived part.
fn with_options(name: &str) -> Value {
    json!({"library": {"id": "test-fittings", "url": "https://example.org/fittings.git",
                       "rev": V1, "component": name},
           "parameters": {"Height": "41 mm"}})
}

fn with(mut fields: Value, more: Value) -> Value {
    for (key, value) in more.as_object().unwrap() {
        fields[key] = value.clone();
    }
    fields
}

/// The design with the fitting at its origin, and the features that pick its
/// `end_b` as the part's own.
struct Rig {
    doc: Document<MockKernel>,
    dir: PathBuf,
    fitting: OccurrenceUid,
    /// A construction plane on the frame, and a sketch on it.
    plane: FeatureUid,
    sketch: FeatureUid,
    /// A mirror of a block in the frame.
    mirror: FeatureUid,
}

fn uid(reply: &Value) -> FeatureUid {
    reply["uid"].as_str().unwrap().parse().unwrap()
}

/// `end_b` as the derived part's own frame.
fn own_frame(doc: &Document<MockKernel>, fitting: OccurrenceUid) -> (FeatureUid, Value) {
    let part = derived_part(doc, fitting).expect("a derived part");
    (part, json!({"mount": format!("{part}:mount(end_b)")}))
}

/// The derived part that makes the component of `occurrence`, if one does.
fn derived_part(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> Option<FeatureUid> {
    let component = doc.assembly().occurrence(occurrence).unwrap().component;
    doc.features()
        .find(|f| f.component == component && matches!(f.def, FeatureDef::DerivedPart(_)))
        .map(|f| f.uid)
}

/// A block of its own component, `x` along X.
fn block(doc: &mut Document<MockKernel>, name: &str, x: f64) -> OccurrenceUid {
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation([x, 0.0, 0.0]), true)
        .unwrap();
    part(doc, &[]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    occurrence
}

impl Rig {
    fn new(test: &str) -> Self {
        let dir = mitcad_model::testing::unique_temp_dir(test);
        let mut doc = Document::new(MockKernel::default());
        doc.set_link_resolver(Some(Arc::new(Fittings)));
        let inserted = run(
            &mut doc,
            with(
                with_options("typical"),
                json!({"cmd": "insert_component", "name": "Fitting"}),
            ),
        );
        let fitting: OccurrenceUid = inserted["occurrence"].as_str().unwrap().parse().unwrap();
        let (own, frame) = own_frame(&doc, fitting);
        let mut links = json!({});
        links[own.to_string()] = json!({"source": fitting.to_string()});
        let plane = uid(&run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": frame, "distance": 0},
                   "datum_links": links}}),
        ));
        let sketch = doc
            .add_sketch(SketchPlane::Construction(plane))
            .unwrap()
            .uid;
        let block = block(&mut doc, "Block", 300.0);
        let mirror = uid(&run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "mirror",
                   "objects": {"type": "components", "occurrences": [block.to_string()]},
                   "plane": frame, "plane_occurrence": fitting.to_string()}}),
        ));
        let rig = Self {
            doc,
            dir,
            fitting,
            plane,
            sketch,
            mirror,
        };
        rig.hold(23.0, "before");
        rig
    }

    fn replace(&mut self, fields: Value) -> Value {
        let more = json!({"cmd": "replace_component", "occurrence": self.fitting.to_string()});
        run(&mut self.doc, with(fields, more))
    }

    /// The replacement by the linked design `name`.
    fn replace_by_file(&mut self, name: &str) -> Value {
        let fields = linked(&self.dir, name);
        self.replace(fields)
    }

    fn assert_ok(&self, uid: FeatureUid, what: &str) {
        let status = self.doc.status(uid);
        assert!(status.is_some_and(|s| s.is_ok()), "{what}: {status:?}");
    }

    fn assert_fails(&self, uid: FeatureUid, what: &str) {
        let status = self.doc.status(uid);
        assert!(status.is_some_and(|s| !s.is_ok()), "{what}: {status:?}");
    }

    /// The features are well, the plane and the sketch on it `z` up.
    fn hold(&self, z: f64, what: &str) {
        for uid in [self.plane, self.sketch, self.mirror] {
            self.assert_ok(uid, what);
        }
        let Some(Datum::Plane(plane)) = self.doc.datum(self.plane) else {
            panic!("{what}: no plane");
        };
        assert!((plane.origin[2] - z).abs() < 1e-6, "{what}: {plane:?}");
        let sketch = self.doc.sketch_output(self.sketch).expect("a result");
        let at = sketch.frame.origin;
        assert!((at[2] - z).abs() < 1e-6, "{what}: the sketch at {at:?}");
    }

    /// A feature's definition as the `feature` query writes it.
    fn written(&self, uid: FeatureUid) -> Value {
        let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
        let answer: Value = serde_json::from_str(&self.doc.query(&asked).unwrap()).unwrap();
        answer["def"].clone()
    }

    /// The path from the design to the component of the fitting that has the
    /// frame `name`, on itself or on one placed in it, and its joint origin.
    fn frame(&self, name: &str) -> (String, FeatureUid) {
        let a = self.doc.assembly();
        let top = self.fitting;
        let component = a.occurrence(top).unwrap().component;
        let mut places = vec![(top.to_string(), component)];
        places.extend(
            a.children(component)
                .map(|o| (format!("{top}/{}", o.uid), o.component)),
        );
        places
            .into_iter()
            .find_map(|(path, c)| {
                let entry = self.doc.features().find(|f| {
                    f.component == c
                        && matches!(&f.def, FeatureDef::JointOrigin(origin)
                            if origin.mount.as_ref().is_some_and(|m| m.name == name))
                })?;
                Some((path, entry.uid))
            })
            .unwrap_or_else(|| panic!("no frame {name}"))
    }

    /// The plane and the mirror are on `to`, a feature of the component
    /// `path` leads to, written as `geometry`, their link and path to it.
    fn are_on(&self, path: &str, to: FeatureUid, geometry: &Value, what: &str) {
        let plane = self.written(self.plane);
        assert_eq!(plane["definition"]["plane"], *geometry, "{what}: {plane}");
        let mut links = json!({});
        links[to.to_string()] = json!({"source": path});
        assert_eq!(plane["datum_links"], links, "{what}: {plane}");
        assert!(plane.get("links").is_none(), "{what}: {plane}");
        let mirror = self.written(self.mirror);
        assert_eq!(mirror["plane"], *geometry, "{what}: {mirror}");
        assert_eq!(mirror["plane_occurrence"], path, "{what}: {mirror}");
    }

    /// Replaces the fitting by `fields` with `check` of the answer, then
    /// takes the one step back: the old definitions, places and results.
    fn replaced_and_undone(mut self, fields: Value, check: impl Fn(&Self, &Value)) {
        let all = [self.plane, self.sketch, self.mirror];
        let defs = |rig: &Self| all.map(|uid| rig.doc.feature(uid).unwrap().def.clone());
        let before = defs(&self);
        let depth = self.doc.undo_depth();
        let reply = self.replace(fields);
        check(&self, &reply);
        assert_eq!(self.doc.undo_depth(), depth + 1);
        run(&mut self.doc, json!({"cmd": "undo"}));
        assert_eq!(defs(&self), before);
        self.hold(23.0, "undone");
        mitcad_model::testing::remove_temp(&self.dir);
    }

    /// The rows of the plane and the mirror: how the frame was matched, and
    /// what they say.
    fn rows_say(&self, reply: &Value, matched: Value, message: &str) {
        for uid in [self.plane, self.mirror] {
            let row = row(reply, uid);
            assert_eq!(row["matched"], matched, "{reply}");
            assert_eq!(row["message"], message, "{reply}");
        }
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
const BY_ORDER: &str = "the replacement has no mount frame End B; the mount frame Outlet takes \
                        its place, matched by order: check that it is the right one";

#[test]
fn a_part_s_own_frame_goes_to_the_joint_origin_on_a_linked_replacement() {
    let rig = Rig::new("6937-itself");
    let fields = linked(&rig.dir, "taller");
    rig.replaced_and_undone(fields, |rig, reply| {
        assert_eq!(reply["unmatched"], 0, "{reply}");
        rig.rows_say(reply, json!("name"), SAME_NAME);
        let (path, end_b) = rig.frame("end_b");
        assert_eq!(path, rig.fitting.to_string());
        rig.are_on(&path, end_b, &json!(end_b.to_string()), "on itself");
        rig.hold(25.0, "on itself");
    });
}

#[test]
fn a_part_s_own_frame_goes_to_the_component_inside_the_replacement_that_has_it() {
    let rig = Rig::new("6937-inside");
    let fields = linked(&rig.dir, "on_nut");
    rig.replaced_and_undone(fields, |rig, reply| {
        assert_eq!(reply["unmatched"], 0, "{reply}");
        rig.rows_say(reply, json!("name"), SAME_NAME);
        let (path, end_b) = rig.frame("end_b");
        assert!(path.contains('/'), "{path}");
        rig.are_on(&path, end_b, &json!(end_b.to_string()), "on the nut");
        rig.hold(25.0, "on the nut");
    });
}

#[test]
fn a_part_s_own_frame_without_its_name_on_the_replacement_goes_by_order() {
    let rig = Rig::new("6937-order");
    let fields = linked(&rig.dir, "renamed");
    rig.replaced_and_undone(fields, |rig, reply| {
        assert_eq!(reply["unmatched"], 0, "{reply}");
        rig.rows_say(reply, json!("order"), BY_ORDER);
        let (path, outlet) = rig.frame("outlet");
        rig.are_on(&path, outlet, &json!(outlet.to_string()), "by order");
        rig.hold(25.0, "by order");
    });
}

#[test]
fn a_part_s_own_frame_with_none_left_for_it_is_marked() {
    let rig = Rig::new("6937-marked");
    let fields = linked(&rig.dir, "short");
    rig.replaced_and_undone(fields, |rig, reply| {
        assert_eq!(reply["unmatched"], 2, "{reply}");
        rig.rows_say(
            reply,
            Value::Null,
            "the replacement has no mount frame for End B; it stays, marked as broken, until it \
             is given new geometry",
        );
        // On a face of the replacement's body that no face is, the link with
        // it.
        let plane = rig.written(rig.plane);
        let marked = &plane["definition"]["plane"];
        let body = marked["body"].as_str().expect("a body");
        assert!(
            marked["face"].as_str().unwrap().ends_with(":replaced"),
            "{plane}"
        );
        assert!(plane.get("datum_links").is_none(), "{plane}");
        assert_eq!(
            plane["links"][body]["source"],
            rig.fitting.to_string(),
            "{plane}"
        );
        assert_eq!(rig.written(rig.mirror)["plane"], *marked);
        for uid in [rig.plane, rig.sketch, rig.mirror] {
            rig.assert_fails(uid, "marked");
        }
    });
}

#[test]
fn a_part_s_own_frame_stays_the_part_s_on_a_replacement_with_options() {
    let rig = Rig::new("6937-part");
    rig.replaced_and_undone(with_options("taller"), |rig, reply| {
        assert_eq!(reply["unmatched"], 0, "{reply}");
        rig.rows_say(reply, json!("name"), SAME_NAME);
        let (part, frame) = own_frame(&rig.doc, rig.fitting);
        rig.are_on(&rig.fitting.to_string(), part, &frame, "on the part");
        rig.hold(25.0, "on the part");
    });
    // A derived part without a frame of the name: the joint origin that
    // stands for it.
    let rig = Rig::new("6937-part-order");
    rig.replaced_and_undone(with_options("renamed"), |rig, reply| {
        assert_eq!(reply["unmatched"], 0, "{reply}");
        rig.rows_say(reply, json!("order"), BY_ORDER);
        assert!(derived_part(&rig.doc, rig.fitting).is_some());
        let (path, outlet) = rig.frame("outlet");
        rig.are_on(&path, outlet, &json!(outlet.to_string()), "part, by order");
        rig.hold(25.0, "part, by order");
    });
}

#[test]
fn a_frame_read_as_an_axis_is_marked_where_only_a_joint_origin_stands_for_it() {
    let mut rig = Rig::new("6937-axis");
    let turned = block(&mut rig.doc, "Turned", 100.0);
    let (_, frame) = own_frame(&rig.doc, rig.fitting);
    let pattern = uid(&run(
        &mut rig.doc,
        json!({"cmd": "add_feature", "def": {"type": "circular_pattern",
               "objects": {"type": "components", "occurrences": [turned.to_string()]},
               "axis": frame, "axis_occurrence": rig.fitting.to_string(),
               "quantity": 4, "angle": std::f64::consts::TAU}}),
    ));
    rig.assert_ok(pattern, "before");

    // Another derived part gives the axis.
    let reply = rig.replace(with_options("taller"));
    assert_eq!(reply["unmatched"], 0, "{reply}");
    assert_eq!(row(&reply, pattern)["message"], SAME_NAME, "{reply}");
    rig.assert_ok(pattern, "on the part");
    run(&mut rig.doc, json!({"cmd": "undo"}));

    // A linked file has a joint origin: not refused, the pattern marked, the
    // others on it.
    let reply = rig.replace_by_file("taller");
    assert_eq!(reply["unmatched"], 1, "{reply}");
    let marked = row(&reply, pattern);
    assert_eq!(marked["matched"], Value::Null, "{reply}");
    let message = marked["message"].as_str().unwrap();
    assert!(
        message.contains("mount frame End B is a joint origin")
            && message.contains("no axis and no point"),
        "{message}"
    );
    rig.assert_fails(pattern, "marked");
    rig.rows_say(&reply, json!("name"), SAME_NAME);
    rig.hold(25.0, "beside the marked one");
    mitcad_model::testing::remove_temp(&rig.dir);
}
