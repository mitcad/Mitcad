// SPDX-License-Identifier: MIT
//! Replace Component pairs mount frames by their own names (mitcad#6931),
//! with the mock kernel: a fitting whose frame `end_b` holds a tube, the
//! tube a second fitting, the first fitting replaced
//!
//! - by one with the same two frame names made in the other order: the tube
//!   stands on the new `end_b` (z 25), upright, and the second fitting on
//!   the tube (z 110); linked, as a copy and as a library part (plain and
//!   with options), and with the frames made in the same order; one undo
//!   step brings the old places back;
//! - by one whose `end_b` has another name: the frame left takes its place,
//!   and the row says that it was matched by order, to be checked;
//! - by one with a frame fewer: the tube's joint stays, marked and counted.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A frame of a fitting: its name, its height and its z, up or down.
type Frame = (&'static str, f64, f64);

/// The reported designs: 38 mm high with `end_a` made first, and 42 mm
/// high with `end_b` made first.
const TYPICAL: [Frame; 2] = [("end_a", 15.0, -1.0), ("end_b", 23.0, 1.0)];
const REVERSED: [Frame; 2] = [("end_b", 25.0, 1.0), ("end_a", 17.0, -1.0)];
/// As the reversed one, made in the first one's order.
const SAME_ORDER: [Frame; 2] = [("end_a", 17.0, -1.0), ("end_b", 25.0, 1.0)];
/// As the reversed one, its upper frame under another name.
const RENAMED: [Frame; 2] = [("outlet", 25.0, 1.0), ("end_a", 17.0, -1.0)];
/// Without an upper frame.
const SHORT: [Frame; 1] = [("end_a", 17.0, -1.0)];
const TUBE: [Frame; 2] = [("end_a", 0.0, -1.0), ("end_b", 100.0, 1.0)];

/// A design of one body `Height` high from z = 0 with mount frames, in
/// their order on the timeline.
fn design(height: f64, frames: &[Frame]) -> String {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Height", "expression": format!("{height} mm")}),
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
    for (name, z, up) in frames {
        run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "joint_origin",
                "geometry": {"origin": [0, 0, z], "normal": [0, 0, up], "x_axis": [1, 0, 0]},
                "mount": {"name": name, "kind": "face", "joint": "revolute"}}}),
        );
    }
    doc.to_json()
}

/// Every design by its name.
fn text_of(name: &str) -> Option<String> {
    Some(match name {
        "typical" => design(38.0, &TYPICAL),
        "reversed" => design(42.0, &REVERSED),
        "same_order" => design(42.0, &SAME_ORDER),
        "renamed" => design(42.0, &RENAMED),
        "short" => design(42.0, &SHORT),
        "tube" => design(100.0, &TUBE),
        _ => return None,
    })
}

/// The designs as files in a folder of their own.
fn files(test: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(test);
    for name in [
        "typical",
        "reversed",
        "same_order",
        "renamed",
        "short",
        "tube",
    ] {
        std::fs::write(
            dir.join(format!("{name}.mitcad")),
            text_of(name).expect("a design"),
        )
        .unwrap();
    }
    dir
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

/// How the designs come in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    Linked,
    Copied,
    Library,
    /// A library part linked with a value of its own: a derived part.
    Options,
}

impl Source {
    /// The fields of `insert_component` or `replace_component` that name
    /// the design `name`.
    fn fields(self, dir: &Path, name: &str) -> Value {
        match self {
            Self::Linked | Self::Copied => {
                json!({"path": format!("{name}.mitcad"), "base": dir.to_string_lossy(),
                       "link": self == Self::Linked})
            }
            Self::Library | Self::Options => {
                let mut fields = json!({"library": {"id": "test-fittings",
                    "url": "https://example.org/fittings.git", "rev": V1, "component": name}});
                if self == Self::Options {
                    fields["parameters"] = json!({"Height": "41 mm"});
                }
                fields
            }
        }
    }
}

fn with(mut fields: Value, more: Value) -> Value {
    for (key, value) in more.as_object().unwrap() {
        fields[key] = value.clone();
    }
    fields
}

/// The assembly: Fitting, the tube on its `end_b` and a second fitting on
/// the tube's.
struct Rig {
    doc: Document<MockKernel>,
    dir: PathBuf,
    from: Source,
    fitting: OccurrenceUid,
    tube: OccurrenceUid,
    second: OccurrenceUid,
    /// The tube's joint.
    joint: FeatureUid,
}

fn occurrence(reply: &Value) -> OccurrenceUid {
    reply["occurrence"].as_str().unwrap().parse().unwrap()
}

fn joint(reply: &Value) -> FeatureUid {
    reply["joint"].as_str().unwrap().parse().unwrap()
}

/// The design `name` inserted as `called`, its `end_a` on the `end_b` of
/// `on`.
fn mounted(
    doc: &mut Document<MockKernel>,
    source: Value,
    called: &str,
    on: OccurrenceUid,
) -> Value {
    run(
        doc,
        with(
            source,
            json!({"cmd": "insert_component", "name": called,
                   "mount": {"frame": "end_a",
                             "at": {"occurrence": on.to_string(), "frame": "end_b"}}}),
        ),
    )
}

fn rig(test: &str, from: Source) -> Rig {
    let dir = files(test);
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Fittings)));
    let fitting = occurrence(&run(
        &mut doc,
        with(
            from.fields(&dir, "typical"),
            json!({"cmd": "insert_component", "name": "Fitting"}),
        ),
    ));
    let tube = mounted(
        &mut doc,
        Source::Linked.fields(&dir, "tube"),
        "Tube",
        fitting,
    );
    let joint = joint(&tube);
    let tube = occurrence(&tube);
    let second = occurrence(&mounted(
        &mut doc,
        Source::Linked.fields(&dir, "typical"),
        "Second",
        tube,
    ));
    let rig = Rig {
        doc,
        dir,
        from,
        fitting,
        tube,
        second,
        joint,
    };
    rig.stands(23.0, "before");
    rig
}

/// An occurrence's origin height and which way its z goes, along the
/// assembly's Z.
fn standing(doc: &Document<MockKernel>, uid: OccurrenceUid) -> (f64, f64) {
    let at = doc.placement(uid).unwrap();
    (
        at.apply_point([0.0; 3])[2],
        at.apply_vector([0.0, 0.0, 1.0])[2],
    )
}

fn assert_stands(doc: &Document<MockKernel>, uid: OccurrenceUid, z: f64, what: &str) {
    let (at, up) = standing(doc, uid);
    assert!(
        (at - z).abs() < 1e-6 && (up - 1.0).abs() < 1e-6,
        "{what}: at z {at}, its z {up}; expected {z}, up"
    );
}

impl Rig {
    /// The tube stands upright on `end_b` at the height `z`, the second
    /// fitting on the tube.
    fn stands(&self, z: f64, what: &str) {
        assert_stands(&self.doc, self.tube, z, &format!("{what}: the tube"));
        assert_stands(
            &self.doc,
            self.second,
            z + 100.0 - 15.0,
            &format!("{what}: the second fitting"),
        );
    }

    fn replace(&mut self, name: &str, all: bool) -> Value {
        let command = with(
            self.from.fields(&self.dir, name),
            json!({"cmd": "replace_component", "occurrence": self.fitting.to_string(),
                   "all": all}),
        );
        run(&mut self.doc, command)
    }

    fn holds(&self, uid: FeatureUid, what: &str) {
        let status = self.doc.status(uid);
        assert!(status.is_some_and(|s| s.is_ok()), "{what}: {status:?}");
    }

    fn close(self) {
        mitcad_model::testing::remove_temp(&self.dir);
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

#[test]
fn the_neighbour_stays_on_the_frame_of_the_same_name_made_in_another_order() {
    for from in [
        Source::Linked,
        Source::Copied,
        Source::Library,
        Source::Options,
    ] {
        for name in ["reversed", "same_order"] {
            let what = format!("{from:?}, {name}");
            let mut rig = rig("6931-order", from);
            let reply = rig.replace(name, true);
            assert_eq!(reply["unmatched"], 0, "{what}: {reply}");
            let on_frame = row(&reply, rig.joint);
            assert_eq!(on_frame["matched"], "name", "{what}: {reply}");
            let message = on_frame["message"].as_str().unwrap();
            assert!(message.contains("mount frame End B"), "{what}: {message}");
            assert!(message.contains("of the same name"), "{what}: {message}");
            rig.holds(rig.joint, &what);
            rig.stands(25.0, &what);

            run(&mut rig.doc, json!({"cmd": "undo"}));
            rig.holds(rig.joint, &what);
            rig.stands(23.0, &format!("{what}, undone"));
            run(&mut rig.doc, json!({"cmd": "redo"}));
            rig.stands(25.0, &format!("{what}, redone"));
            rig.close();
        }
    }
}

#[test]
fn a_frame_the_replacement_does_not_name_is_matched_by_order_and_its_row_says_so() {
    let mut rig = rig("6931-renamed", Source::Linked);
    let reply = rig.replace("renamed", true);
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let on_frame = row(&reply, rig.joint);
    assert_eq!(on_frame["matched"], "order", "{reply}");
    // The frames in words, and what to do about it.
    assert_eq!(
        on_frame["message"],
        "the replacement has no mount frame End B; the mount frame Outlet takes its place, \
         matched by order: check that it is the right one"
    );
    // Not on `end_a`, which its own name takes: on the frame left.
    rig.holds(rig.joint, "by order");
    rig.stands(25.0, "by order");
    rig.close();
}

#[test]
fn a_replacement_with_a_frame_fewer_leaves_the_joint_marked() {
    let mut rig = rig("6931-fewer", Source::Linked);
    let reply = rig.replace("short", true);
    assert_eq!(reply["unmatched"], 1, "{reply}");
    let on_frame = row(&reply, rig.joint);
    assert_eq!(on_frame["matched"], Value::Null, "{reply}");
    let message = on_frame["message"].as_str().unwrap();
    assert!(
        message.contains("the replacement has no mount frame for End B"),
        "{message}"
    );
    assert!(message.contains("marked as broken"), "{message}");
    let status = rig.doc.status(rig.joint);
    assert!(status.is_some_and(|s| !s.is_ok()), "{status:?}");

    run(&mut rig.doc, json!({"cmd": "undo"}));
    rig.holds(rig.joint, "undone");
    rig.stands(23.0, "undone");
    rig.close();
}
