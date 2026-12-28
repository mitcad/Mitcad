// SPDX-License-Identifier: MIT
//! Save Component as Design of a component whose sweeps and lofts take more
//! of another component's sketch than a path (mitcad#7081), with the mock
//! kernel. The link of the path moves the curves, profiles and sections of
//! the same sketch too, so the saved design gets a copy of the sketch where
//! the link shows it, and the path and all of them are picked in the copy:
//! what the kernel is given for the saved feature is what it was given
//! before, and the feature names nothing the saved design does not have.
//!
//! Frame has the sketch, a line of 40 mm along Y and two lines of 10 mm
//! along X from its ends; Part has the features. Both lie elsewhere in the
//! root, turned unless the test says otherwise.

use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::num;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{CutKind, CutReference, Document, FeatureStatus, SaveComponentOptions};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// Adds a feature that is made without a failure; its uid.
fn add(doc: &mut Document<MockKernel>, def: &Value) -> FeatureUid {
    let reply = run(doc, json!({"cmd": "add_feature", "def": def}));
    let uid = reply["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{def}");
    uid
}

/// A line of the sketch; its name.
fn line(
    doc: &mut Document<MockKernel>,
    sketch: FeatureUid,
    start: [i32; 2],
    end: [i32; 2],
) -> String {
    let made = run(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch.to_string(),
               "start": start, "end": end}),
    );
    made["made"][0].as_str().expect("the line").to_owned()
}

struct Rig {
    doc: Document<MockKernel>,
    /// Where the design shows Frame, the component of the sketch.
    frame: OccurrenceUid,
    sketch: FeatureUid,
    /// Its line along Y and the lines along X from the ends of it.
    along: String,
    across: [String; 2],
    /// A square of it.
    square: String,
    /// The component saved, active, and where the design shows it.
    part: ComponentUid,
    part_at: OccurrenceUid,
}

fn rig(frame_at: Transform, part_at: Transform) -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, frame) = doc.create_component(Some("Frame"), frame_at, true).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let along = line(&mut doc, sketch, [0, 0], [0, 40]);
    let across = [
        line(&mut doc, sketch, [0, 0], [10, 0]),
        line(&mut doc, sketch, [0, 40], [10, 40]),
    ];
    let square = doc
        .add_rectangle(sketch, [50.0, 50.0], &num(10.0), &num(10.0))
        .unwrap()
        .region
        .to_string();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (part, part_at) = doc.create_component(Some("Part"), part_at, true).unwrap();
    Rig {
        doc,
        frame,
        sketch,
        along,
        across,
        square,
        part,
        part_at,
    }
}

/// Frame turned a quarter about Z, Part about X, both moved.
fn turned() -> Rig {
    let quarter = |axis| Transform::rotation([0.0; 3], axis, FRAC_PI_2).unwrap();
    rig(
        Transform::translation([200.0, 30.0, 5.0]).after(&quarter([0.0, 0.0, 1.0])),
        Transform::translation([0.0, 50.0, 0.0]).after(&quarter([1.0, 0.0, 0.0])),
    )
}

impl Rig {
    fn link(&self) -> Value {
        json!({"source": self.frame.to_string(), "target": self.part_at.to_string()})
    }

    fn links(&self) -> Value {
        json!({self.sketch.to_string(): self.link()})
    }

    /// A line of the sketch as a loft's section.
    fn section(&self, curve: &str) -> Value {
        json!({"type": "curves", "sketch": self.sketch.to_string(), "curves": [curve]})
    }

    /// Curves of the sketch, as a path or a sweep's curves.
    fn curves(&self, curve: &str) -> Value {
        json!({"sketch": self.sketch.to_string(), "curves": [curve]})
    }

    /// A surface sweep of a line of the sketch along its line along Y.
    fn surface_sweep(&self, curve: &str) -> Value {
        json!({"type": "sweep", "surface": true, "operation": "new_body",
               "path": self.curves(&self.along), "curves": self.curves(curve),
               "datum_links": self.links()})
    }

    /// Part saved as a design and opened again: what was frozen or left
    /// out, and the design, everything in it made and named in it.
    fn save(&mut self, name: &str) -> (Vec<CutReference>, Document<MockKernel>) {
        let before = self.doc.to_json();
        let dir = unique_temp_dir(name);
        let path = dir.join("part.mitcad");
        let saved = self
            .doc
            .save_component_as_design(self.part, &path, &SaveComponentOptions::default())
            .unwrap();
        assert_eq!(self.doc.to_json(), before, "this design is unchanged");
        let text = std::fs::read_to_string(&path).unwrap();
        let mut design = Document::from_json_at(&text, &path, MockKernel::default()).unwrap();
        design.recompute();
        remove_temp(&dir);
        assert!(!design.to_json().contains("datum_links"));
        let own: BTreeSet<FeatureUid> = design.features().map(|f| f.uid).collect();
        for feature in design.features() {
            let status = design.status(feature.uid);
            assert_eq!(status, Some(&FeatureStatus::Ok), "{}", feature.name);
            for used in feature.def.references().features {
                assert!(own.contains(&used), "{} names {used}", feature.name);
            }
        }
        (saved.references, design)
    }

    /// The feature of the saved `design` that is `feature` here.
    fn saved(&self, design: &Document<MockKernel>, feature: FeatureUid) -> FeatureUid {
        let name = &self.doc.feature(feature).unwrap().name;
        design
            .features()
            .find(|f| f.name == *name)
            .unwrap_or_else(|| panic!("{name} is not in the saved design"))
            .uid
    }
}

/// A feature's definition as the `feature` query writes it.
fn def_of(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    answer["def"].clone()
}

/// The sketches of a design.
fn sketches(doc: &Document<MockKernel>) -> Vec<String> {
    doc.features()
        .map(|f| f.uid)
        .filter(|uid| def_of(doc, *uid)["type"] == "sketch")
        .map(|uid| uid.to_string())
        .collect()
}

/// What the kernel was last given for a feature: the ends of the lines of
/// its path (a loft's rail) and of its chains, and the origins and axes of
/// its last `frames` profile planes.
fn given(doc: &Document<MockKernel>, feature: FeatureUid, frames: usize) -> Vec<[f64; 3]> {
    let kernel = doc.kernel();
    let mut points = Vec::new();
    let mut ends = |curve: &Curve3| match curve {
        Curve3::Line { start, end } => points.extend([*start, *end]),
        other => panic!("not a line: {other:?}"),
    };
    if let Some((_, path)) = kernel
        .swept_paths
        .borrow()
        .iter()
        .rev()
        .find(|(made, _)| *made == feature)
    {
        path.iter().for_each(|p| ends(&p.curve));
    }
    if let Some((_, chains)) = kernel
        .swept_chains
        .borrow()
        .iter()
        .rev()
        .find(|(made, _)| *made == feature)
    {
        chains.iter().flatten().for_each(|p| ends(&p.curve));
    }
    let planes = kernel.swept_frames.borrow();
    for (_, plane) in planes
        .iter()
        .rev()
        .filter(|(made, _)| *made == feature)
        .take(frames)
    {
        points.extend([plane.origin, plane.x_axis, plane.y_axis]);
    }
    assert!(!points.is_empty(), "{feature} was given nothing");
    points
}

fn assert_same(now: &[[f64; 3]], before: &[[f64; 3]], what: &str) {
    let same = now.len() == before.len()
        && now
            .iter()
            .zip(before)
            .all(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6));
    assert!(same, "{what}: {now:?}, before {before:?}");
}

/// The kinds of the references of `feature`, each frozen.
fn frozen(references: &[CutReference], feature: FeatureUid) -> Vec<CutKind> {
    let of: Vec<&CutReference> = references.iter().filter(|r| r.feature == feature).collect();
    assert!(of.iter().all(|r| r.frozen), "{references:?}");
    assert!(of.iter().all(|r| r.target == "Frame:1"), "{references:?}");
    of.iter().map(|r| r.kind).collect()
}

#[test]
fn a_saved_surface_sweep_takes_its_path_and_its_curves_from_one_copy() {
    let mut rig = turned();
    let def = rig.surface_sweep(&rig.across[0]);
    let sweep = add(&mut rig.doc, &def);
    let before = given(&rig.doc, sweep, 0);
    // The path's line and the swept one.
    assert_eq!(before.len(), 4);
    let (references, design) = rig.save("7081-sweep");
    assert_eq!(
        frozen(&references, sweep),
        [CutKind::Profile, CutKind::Path]
    );
    let saved = rig.saved(&design, sweep);
    assert_same(&given(&design, saved, 0), &before, "the saved sweep");
    let copies = sketches(&design);
    assert_eq!(copies.len(), 1, "{copies:?}");
    let def = def_of(&design, saved);
    assert_eq!(def["path"]["sketch"], copies[0], "{def}");
    assert_eq!(def["curves"]["sketch"], copies[0], "{def}");
}

#[test]
fn a_saved_loft_takes_its_rail_and_its_sections_from_one_copy() {
    let mut rig = turned();
    let def = json!({"type": "loft", "surface": true, "operation": "new_body",
                     "sections": [rig.section(&rig.across[0]), rig.section(&rig.across[1])],
                     "rails": [rig.curves(&rig.along)], "datum_links": rig.links()});
    let loft = add(&mut rig.doc, &def);
    // A second feature that reads the sketch the same way.
    let def = rig.surface_sweep(&rig.across[1]);
    let sweep = add(&mut rig.doc, &def);
    let before = [loft, sweep].map(|uid| given(&rig.doc, uid, 0));
    // The rail's line and the two sections'.
    assert_eq!(before[0].len(), 6);
    let (references, design) = rig.save("7081-loft");
    let copies = sketches(&design);
    assert_eq!(copies.len(), 1, "{copies:?}");
    for (uid, before) in [loft, sweep].into_iter().zip(&before) {
        assert_eq!(frozen(&references, uid), [CutKind::Profile, CutKind::Path]);
        let saved = rig.saved(&design, uid);
        assert_same(&given(&design, saved, 0), before, "saved");
    }
    let def = def_of(&design, rig.saved(&design, loft));
    for at in [&def["rails"][0], &def["sections"][0], &def["sections"][1]] {
        assert_eq!(at["sketch"], copies[0], "{def}");
    }
}

#[test]
fn a_saved_loft_between_one_sketch_seen_at_two_places_takes_a_copy_at_each() {
    let mut rig = turned();
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let copied = run(
        &mut rig.doc,
        json!({"cmd": "copy_occurrence", "occurrence": rig.frame.to_string(),
               "transform": {"translation": [200.0, 30.0, 95.0]}}),
    );
    rig.doc.activate_component(rig.part).unwrap();
    let mut second = rig.link();
    second["source"] = copied["occurrence"].clone();
    let section = |link: &Value| {
        json!({"type": "profile", "sketch": rig.sketch.to_string(), "region": rig.square,
               "link": link})
    };
    let def = json!({"type": "loft", "operation": "new_body",
                     "sections": [section(&rig.link()), section(&second)]});
    let loft = add(&mut rig.doc, &def);
    let before = given(&rig.doc, loft, 2);
    assert_ne!(before[0], before[3], "two places");
    let (references, design) = rig.save("7081-places");
    assert_eq!(references.len(), 2, "{references:?}");
    assert!(
        references
            .iter()
            .all(|r| r.frozen && r.kind == CutKind::Profile),
        "{references:?}"
    );
    let saved = rig.saved(&design, loft);
    assert_same(&given(&design, saved, 2), &before, "the saved loft");
    let def = def_of(&design, saved);
    assert_eq!(sketches(&design).len(), 2);
    assert_ne!(
        def["sections"][0]["sketch"], def["sections"][1]["sketch"],
        "{def}"
    );
}

#[test]
fn a_wall_named_after_the_sketch_outside_is_found_in_the_saved_design() {
    // Frame 200 mm along X and Part 30 mm up: Part sees the sketch's first
    // line along X in its XZ plane, where three lines of its own close the
    // profile. The wall of that line is named after Frame's sketch, and an
    // Offset Face picks it.
    let mut rig = rig(
        Transform::translation([200.0, 0.0, 0.0]),
        Transform::translation([0.0, 0.0, 30.0]),
    );
    let own = rig.doc.add_sketch(SketchPlane::Xz).unwrap().uid;
    let sides = [
        line(&mut rig.doc, own, [210, 30], [210, 40]),
        line(&mut rig.doc, own, [210, 40], [200, 40]),
        line(&mut rig.doc, own, [200, 40], [200, 30]),
    ];
    let def = json!({"type": "sweep", "operation": "new_body", "path": rig.curves(&rig.along),
                     "profile_curves": [{"sketch": own.to_string(), "curves": sides},
                                        rig.curves(&rig.across[0])],
                     "datum_links": rig.links()});
    let sweep = add(&mut rig.doc, &def);
    let of_sketch = format!("s{}.", rig.sketch.0);
    let wall = rig
        .doc
        .body_shape(BodyUid::new(sweep, 0))
        .expect("the swept body")
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|face| face.contains(&format!("side({of_sketch}")))
        .expect("the wall of Frame's line");
    let offset = add(
        &mut rig.doc,
        &json!({"type": "offset_face", "body": format!("{sweep}.b0"), "faces": [wall],
                "distance": 1.0}),
    );
    let before = given(&rig.doc, sweep, 1);
    assert_same(
        &before[..2],
        &[[200.0, 0.0, -30.0], [200.0, 40.0, -30.0]],
        "the path",
    );
    let (references, design) = rig.save("7081-wall");
    assert_eq!(
        frozen(&references, sweep),
        [CutKind::Profile, CutKind::Path]
    );
    let saved = rig.saved(&design, sweep);
    assert_same(&given(&design, saved, 1), &before, "the saved sweep");
    let copy: FeatureUid = def_of(&design, saved)["path"]["sketch"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let picked = def_of(&design, rig.saved(&design, offset))["faces"][0].clone();
    assert!(
        picked
            .as_str()
            .is_some_and(|face| face.contains(&format!("side(s{}.", copy.0))),
        "{picked}"
    );
}

#[test]
fn curves_of_a_3d_sketch_outside_are_listed_as_left_out() {
    let mut rig = turned();
    let frame = rig.doc.assembly().occurrence(rig.frame).unwrap().component;
    rig.doc.activate_component(frame).unwrap();
    let space = add(
        &mut rig.doc,
        &json!({"type": "spatial_sketch", "support": "xy",
                "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [0, 0, 40]},
                           {"id": "p4", "at": [5, 0, 0]}, {"id": "p5", "at": [5, 10, 0]}],
                "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                           {"id": "c6", "type": "line", "start": "p4", "end": "p5"}]}),
    )
    .to_string();
    rig.doc.activate_component(rig.part).unwrap();
    let def = json!({"type": "sweep", "surface": true, "operation": "new_body",
                     "path": {"spatial_sketch": space, "curves": ["c3"]},
                     "curves": {"sketch": space, "curves": ["c6"]},
                     "datum_links": {space.clone(): rig.link()}});
    let sweep = add(&mut rig.doc, &def);
    // Refused with the list, rather than saved as a sweep of a sketch the
    // new design does not have; the dialog's query tells the same.
    let before = rig.doc.to_json();
    let dir = unique_temp_dir("7081-space");
    let path = dir.join("part.mitcad");
    let refused = rig
        .doc
        .save_component_as_design(rig.part, &path, &SaveComponentOptions::default())
        .unwrap_err()
        .to_string();
    let written = path.exists();
    remove_temp(&dir);
    assert!(!written, "no file is written");
    assert_eq!(rig.doc.to_json(), before, "this design is unchanged");
    let name = &rig.doc.feature(sweep).unwrap().name;
    let listed = format!(
        "Part cannot be saved as a design: \
         {name}: its profiles of Frame:1, left out: only a 2D sketch can be copied; \
         {name}: its path along Frame:1, left out: only a 2D sketch can be copied; "
    );
    assert!(refused.contains(&listed), "{refused}");
    let asked = json!({"query": "save_component_as_design", "component": rig.part.to_string()});
    let answer: Value = serde_json::from_str(&rig.doc.query(&asked.to_string()).unwrap()).unwrap();
    assert_eq!(answer["blocked"], refused, "{answer}");
}
