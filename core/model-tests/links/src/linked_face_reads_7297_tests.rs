// SPDX-License-Identifier: MIT
//! Linked designs whose faces' names are read alone (mitcad#7297, GitHub
//! mitcad/Mitcad#2022) with the mock kernel: each reading of a link leaves
//! the design as it does on a kernel that gives the names only with the
//! faces' measures ([`MockKernel::names_faces`] off), which is how every
//! link was read before, and asks for fewer measures. A design of a box and
//! a threaded rod, linked plainly, by its chosen body and with its
//! components; the design that links it has a joint on the rod's bottom and
//! a drawing with a balloon on one of its edges. Inserted, then the part's
//! file changed and taken by the opening, Update Link, Update All Links and
//! Edit in Place taken back, each after Update Link's preview. The record
//! holds the names the part itself lists, in its face order. What
//! `linked_source` asks of a kernel is `linked_faces.rs`'s unit tests; the
//! geometry kernel's order and sizes are `cli.linked_face_names.*`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::{FeatureDef, LinkedSource};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const PART: &str = "part.mitcad";
const HOLDER: &str = "asm.mitcad";

/// How the part is linked.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// Its bodies as one base feature.
    Flat,
    /// The rod alone, chosen.
    Chosen,
    /// With its components: the rod is in one.
    Nested,
}

fn kernel(names_faces: bool) -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.names_faces.set(names_faces);
    // The rod's round side, which its thread is found on: a kernel records
    // it where it makes the rod, and with recompute workers
    // (`core.model.links.workers`) that is a fork, for the rod in a
    // component of its own.
    kernel
        .hole_radii
        .borrow_mut()
        .insert("F2:side0".to_owned(), 5.0);
    kernel
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn add(doc: &mut Document<MockKernel>, definition: Value) -> FeatureUid {
    let answer = command(doc, json!({"cmd": "add_feature", "def": definition}));
    let uid: FeatureUid = answer["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{definition}");
    uid
}

/// The part, a box and an M10 rod with a cosmetic thread, both `height`
/// tall; and the rod's body.
fn part(kind: Kind, height: f64) -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(kernel(false));
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [20, 0], "length": 10, "width": 10,
               "height": height, "operation": "new_body"}),
    );
    if kind == Kind::Nested {
        command(&mut doc, json!({"cmd": "create_component", "name": "Pin"}));
    }
    let rod = add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10,
               "height": height, "operation": "new_body"}),
    );
    assert_eq!(rod.to_string(), "F2", "the rod `kernel` knows");
    let body = BodyUid::new(rod, 0);
    add(
        &mut doc,
        json!({"type": "thread", "faces": [{"body": body, "face": format!("{rod}:side0")}],
               "thread": {"designation": "M10x1.5", "class": "6g"}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (doc, body)
}

/// The design that links the part, on a kernel that gives names alone or on
/// one that does not.
struct Holder {
    doc: Document<MockKernel>,
    component: ComponentUid,
}

impl Holder {
    fn insert(dir: &Path, kind: Kind, rod: BodyUid, names_faces: bool) -> Self {
        let mut doc = Document::new(kernel(names_faces));
        let mut insert = json!({"cmd": "insert_component", "path": PART, "name": "Part",
                                "base": dir.to_string_lossy()});
        if kind == Kind::Chosen {
            insert["parts"] = json!({"bodies": [rod]});
        }
        let answer = command(&mut doc, insert);
        let component = answer["component"].as_str().unwrap().parse().unwrap();
        Self { doc, component }
    }

    /// `saved` opened, its link not read yet; the rod's bottom, `face`, is
    /// a plane to its kernel.
    fn open(&self, dir: &Path, saved: &str, face: &str, names_faces: bool) -> Self {
        let kernel = kernel(names_faces);
        kernel
            .surfaces
            .borrow_mut()
            .insert(face.to_owned(), bottom());
        let mut doc = Document::from_json_at(saved, &dir.join(HOLDER), kernel).unwrap();
        doc.recompute();
        Self {
            doc,
            component: self.component,
        }
    }

    /// What each linked body records of where it comes from.
    fn records(&self) -> BTreeMap<BodyUid, LinkedSource> {
        let mut records = BTreeMap::new();
        for feature in self.doc.features() {
            let FeatureDef::Base(base) = &feature.def else {
                continue;
            };
            for (i, body) in (0u32..).zip(&base.bodies) {
                let source = body.source.clone().expect("a record");
                records.insert(base.body_uid(feature.uid, i), source);
            }
        }
        records
    }

    /// The linked rod.
    fn rod(&self, rod: BodyUid) -> BodyUid {
        let records = self.records();
        records
            .iter()
            .find(|(_, record)| source_body(record) == rod)
            .map(|(body, _)| *body)
            .unwrap_or_else(|| panic!("{rod} is not linked: {records:?}"))
    }

    /// What the design keeps, and its bodies.
    fn state(&self) -> (Vec<Value>, Vec<(BodyUid, MockShape)>) {
        let saved: Value = serde_json::from_str(&self.doc.to_json()).unwrap();
        let kept = ["features", "components", "occurrences", "drawings"]
            .map(|key| saved[key].clone())
            .to_vec();
        let bodies = self.doc.bodies();
        let bodies = bodies.iter().map(|b| (b.uid, b.shape.clone())).collect();
        (kept, bodies)
    }

    fn reads(&self, read: &'static str) -> usize {
        let reads = self.doc.kernel().face_reads.lock().unwrap();
        reads.get(read).copied().unwrap_or(0)
    }
}

fn bottom() -> SurfaceGeometry {
    SurfaceGeometry::Plane {
        origin: [0.0, 0.0, 0.0],
        normal: [0.0, 0.0, -1.0],
    }
}

/// The part's body a record is of (after the occurrences it is placed
/// through).
fn source_body(record: &LinkedSource) -> BodyUid {
    record.body.rsplit('/').next().unwrap().parse().unwrap()
}

/// Both designs are the same; each linked body's record has the names the
/// part itself lists, in its face order, and the rod's thread on its side;
/// the one whose kernel gives names alone measured the faces less often.
fn check(holders: &[Holder; 2], part: &Document<MockKernel>, bodies: usize, what: &str) {
    let [alone, measured] = holders;
    assert_eq!(alone.state(), measured.state(), "{what}");
    let records = alone.records();
    assert_eq!(records.len(), bodies, "{what}: {records:?}");
    let mut threads = 0;
    for record in records.values() {
        let shape = part.body_shape(source_body(record)).unwrap();
        let listed: Vec<Vec<String>> = part
            .kernel()
            .faces(shape)
            .unwrap()
            .into_iter()
            .map(|face| face.names)
            .collect();
        assert!(!listed.is_empty());
        assert_eq!(record.faces, listed, "{what}: {}", record.body);
        for thread in &record.threads.as_ref().unwrap().cosmetic {
            threads += 1;
            assert!(!thread.faces.is_empty(), "{what}: {thread:?}");
            for face in &thread.faces {
                let names = &record.faces[*face as usize];
                assert!(
                    names.iter().any(|n| n.contains("side0")),
                    "{what}: the thread is on {names:?}"
                );
            }
        }
    }
    assert_eq!(threads, 1, "{what}: {records:?}");
    assert!(alone.reads("face_name_lists") >= bodies, "{what}");
    assert_eq!(measured.reads("face_name_lists"), 0, "{what}");
    assert!(alone.reads("faces") < measured.reads("faces"), "{what}");
}

/// A joint on the rod's bottom and a drawing with a balloon on its first
/// edge: the face's and the edge's names.
fn refer(holder: &mut Holder, rod: BodyUid) -> (String, String) {
    let body = holder.rod(rod);
    let doc = &mut holder.doc;
    let shape = doc.body_shape(body).unwrap();
    let face = shape.faces[0].to_string();
    let edges = doc.kernel().edges(shape).unwrap();
    let edge = edges.into_iter().find_map(|e| e.name).unwrap();
    doc.kernel()
        .surfaces
        .borrow_mut()
        .insert(face.clone(), bottom());
    let instances = doc.instances();
    let instance = instances.iter().find(|i| i.body == body).unwrap();
    let path: Vec<String> = instance.path.iter().map(ToString::to_string).collect();
    let path = path.join("/");
    let joint = command(
        doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": path, "geometry": {"body": body, "face": face}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "picks": [{"body": body, "occurrence": path, "edge": edge}]}),
    );
    (face, edge)
}

/// The joint and the balloon name what they did.
fn check_references(holder: &Holder, face: &str, edge: &str, what: &str) {
    let (kept, _) = holder.state();
    let joint = kept[0]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "joint")
        .unwrap_or_else(|| panic!("{what}: no joint"));
    assert_eq!(joint["a"]["geometry"]["face"], face, "{what}: {joint}");
    let drawings = kept[3].to_string();
    assert!(drawings.contains(edge), "{what}: {drawings}");
    assert!(!drawings.contains(":replaced("), "{what}: {drawings}");
}

/// A way to take the changed file.
type Take = fn(&mut Holder, &Path);

/// Every reading of a changed link, by its name.
const TAKES: [(&str, Take); 4] = [
    ("the opening", |holder, dir| {
        let done = holder.doc.update_links_done(Some(dir)).unwrap();
        assert_eq!(done.updated, [holder.component], "{done:?}");
    }),
    ("Update Link", |holder, dir| {
        let component = Some(holder.component);
        let done = holder.doc.update_link(component, Some(dir)).unwrap();
        assert_eq!(done.updated, [holder.component], "{done:?}");
    }),
    ("Update All Links", |holder, dir| {
        let done = holder.doc.update_link(None, Some(dir)).unwrap();
        assert_eq!(done.updated, [holder.component], "{done:?}");
    }),
    ("Edit in Place taken back", |holder, dir| {
        let component = holder.component;
        let done = holder.doc.take_in_place_edit(component, Some(dir)).unwrap();
        assert_eq!(done.updated, [holder.component], "{done:?}");
    }),
];

fn read_alike(kind: Kind, bodies: usize) {
    let dir: PathBuf = mitcad_model::testing::unique_temp_dir(&format!("7297-{kind:?}"));
    let (before, rod) = part(kind, 20.0);
    std::fs::write(dir.join(PART), before.to_json()).unwrap();
    let mut inserted = [true, false].map(|names| Holder::insert(&dir, kind, rod, names));
    check(&inserted, &before, bodies, &format!("{kind:?}, inserted"));

    let [(face, edge), other] = inserted.each_mut().map(|holder| refer(holder, rod));
    assert_eq!((&face, &edge), (&other.0, &other.1));
    let saved = inserted[0].doc.to_json();

    let (after, _) = part(kind, 25.0);
    std::fs::write(dir.join(PART), after.to_json()).unwrap();
    for (name, take) in TAKES {
        let what = format!("{kind:?}, {name}");
        let taken = [true, false].map(|names| {
            let mut holder = inserted[0].open(&dir, &saved, &face, names);
            let was = holder.state();
            let component = Some(holder.component);
            let preview = holder.doc.link_update_preview(component, Some(&dir));
            let preview = preview.unwrap();
            assert!(preview.broken.is_empty(), "{what}: {preview:?}");
            assert_eq!(holder.state(), was, "{what}: the preview changed it");
            take(&mut holder, &dir);
            assert_ne!(holder.state(), was, "{what}: nothing was taken");
            check_references(&holder, &face, &edge, &what);
            holder
        });
        check(&taken, &after, bodies, &what);
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_plain_link_is_read_alike_by_its_faces_names_alone() {
    read_alike(Kind::Flat, 2);
}

#[test]
fn a_chosen_body_is_read_alike_by_its_faces_names_alone() {
    read_alike(Kind::Chosen, 1);
}

#[test]
fn a_link_with_its_components_is_read_alike_by_its_faces_names_alone() {
    read_alike(Kind::Nested, 2);
}
