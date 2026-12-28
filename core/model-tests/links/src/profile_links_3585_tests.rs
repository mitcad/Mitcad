// SPDX-License-Identifier: MIT
//! Sketch profiles of another component (mitcad#3553) kept through the
//! edits of the design (mitcad#3585), with the mock kernel: a feature of
//! Avant takes the regions of a sketch of Support through the occurrence
//! they were picked at (the profile reference's `link`), and each edit
//! keeps the body where the design shows the regions:
//!
//! - a copy of Avant (Paste New) reads the same regions from its new
//!   occurrence; a copy of a component holding both copies the sketch and
//!   reads its copy;
//! - Support or Avant moved into another component (reparent), for an
//!   Extrude and for a Sheet Face, which the move used to refuse;
//! - Move Features into a Component of the Extrude or of the sketch, into
//!   a new component or an existing one placed elsewhere;
//! - Save Component as Design of Avant freezes the sketch as its own, and
//!   of a component holding both keeps the link;
//! - Replace Component of Support by another component with the same
//!   sketch reads that component's sketch.
//!
//! The profile a rectangular pattern keeps its copies inside goes the same
//! ways (mitcad#7076).

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{CutKind, Document, FeatureStatus, SaveComponentOptions};
use mitcad_model_api::DocumentApi;

type Bounds = ([f64; 3], [f64; 3]);

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

/// Adds a feature through the api (with its policy checks) and returns
/// its uid.
fn add(doc: &mut Document<MockKernel>, definition: Value) -> FeatureUid {
    let added = command(doc, json!({"cmd": "add_feature", "def": definition}));
    serde_json::from_value(added["uid"].clone()).unwrap()
}

/// The first profile reference of a feature, as the api shows it.
fn profile_of(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    feature["def"]["profiles"][0].clone()
}

fn quarter(axis: [f64; 3]) -> Transform {
    Transform::rotation([0.0; 3], axis, std::f64::consts::FRAC_PI_2).unwrap()
}

/// Support turned a quarter about Z and moved by `offset`.
fn support_at(offset: [f64; 3]) -> Transform {
    Transform::translation(offset).after(&quarter([0.0, 0.0, 1.0]))
}

/// Avant turned a quarter about X and moved by (0, 50, 0), so that none of
/// its planes is Support's.
fn avant_at() -> Transform {
    Transform::translation([0.0, 50.0, 0.0]).after(&quarter([1.0, 0.0, 0.0]))
}

/// An occurrence path as the api writes it.
fn path_text(path: &[OccurrenceUid]) -> String {
    let names: Vec<String> = path.iter().map(ToString::to_string).collect();
    names.join("/")
}

/// The box of the eight corners of `min`..`max` moved by `placement`.
fn placed_box(placement: &Transform, min: [f64; 3], max: [f64; 3]) -> Bounds {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for x in [min[0], max[0]] {
        for y in [min[1], max[1]] {
            for z in [min[2], max[2]] {
                let p = placement.apply_point([x, y, z]);
                for i in 0..3 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
        }
    }
    (lo, hi)
}

/// Where Support's two regions extruded 5 lie in the design, Support
/// placed at `placement`.
fn regions_box(placement: &Transform) -> Bounds {
    placed_box(placement, [0.0; 3], [10.0, 25.0, 5.0])
}

/// The bodies' box of `feature` in its component's coordinates.
fn local_box(doc: &Document<MockKernel>, feature: FeatureUid) -> Bounds {
    design_box(doc, feature, &[])
}

/// The box, in the design, of the bodies `feature` made, its component
/// seen at `path`.
fn design_box(doc: &Document<MockKernel>, feature: FeatureUid, path: &[OccurrenceUid]) -> Bounds {
    let placement = doc.path_transform(path);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut found = 0;
    for i in 0..8 {
        let Some(shape) = doc.body_shape(BodyUid::new(feature, i)) else {
            continue;
        };
        found += 1;
        let bounds = shape.bounds.expect("the mock body's bounds");
        let (min, max) = placed_box(&placement, bounds.min, bounds.max);
        for k in 0..3 {
            lo[k] = lo[k].min(min[k]);
            hi[k] = hi[k].max(max[k]);
        }
    }
    assert!(found > 0, "{feature} made no body");
    (lo, hi)
}

fn assert_box(actual: Bounds, expected: Bounds, what: &str) {
    for i in 0..3 {
        assert!(
            (actual.0[i] - expected.0[i]).abs() < 1e-6
                && (actual.1[i] - expected.1[i]).abs() < 1e-6,
            "{what}: {actual:?}, expected {expected:?}"
        );
    }
}

/// The only path of a component in the design.
fn path_of(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<OccurrenceUid> {
    let paths = doc.assembly().paths_to(component);
    assert_eq!(paths.len(), 1, "{paths:?}");
    paths[0].clone()
}

/// The first Extrude of `component`.
fn extrude_of(doc: &Document<MockKernel>, component: ComponentUid) -> FeatureUid {
    doc.features()
        .find(|f| f.component == component && matches!(f.def, FeatureDef::Extrude(_)))
        .expect("an Extrude")
        .uid
}

/// The design file at `path` opened as the application opens it.
fn open(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let kernel = MockKernel::default();
    let mut doc = Document::from_json_at(&text, path, kernel).unwrap();
    doc.update_links(path.parent()).unwrap();
    doc.recompute();
    doc
}

struct Pair {
    doc: Document<MockKernel>,
    support: ComponentUid,
    support_path: Vec<OccurrenceUid>,
    avant: ComponentUid,
    avant_path: Vec<OccurrenceUid>,
    sketch: FeatureUid,
    regions: [String; 2],
}

/// Support (Sketch1 on its xy: a 10 x 10 square at the origin and a 10 x
/// 5 rectangle at (0, 20)) placed at [`support_at`] (100, 0, 7) and Avant,
/// active, at [`avant_at`]: in the root, or with `rig` in Rig, placed in
/// the root where the root is.
fn pair(rig: bool) -> Pair {
    let mut doc = Document::new(MockKernel::default());
    let mut parent = ComponentUid::ROOT;
    let mut prefix = Vec::new();
    if rig {
        let (component, occurrence) = doc
            .create_component(Some("Rig"), Transform::IDENTITY, true)
            .unwrap();
        parent = component;
        prefix.push(occurrence);
    }
    let (support, support_occurrence) = doc
        .create_component(Some("Support"), support_at([100.0, 0.0, 7.0]), true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let square = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let bar = doc
        .add_rectangle(sketch, [0.0, 20.0], &num(10.0), &num(5.0))
        .unwrap()
        .region;
    doc.activate_component(parent).unwrap();
    let (avant, avant_occurrence) = doc
        .create_component(Some("Avant"), avant_at(), true)
        .unwrap();
    let mut support_path = prefix.clone();
    support_path.push(support_occurrence);
    let mut avant_path = prefix;
    avant_path.push(avant_occurrence);
    Pair {
        doc,
        support,
        support_path,
        avant,
        avant_path,
        sketch,
        regions: [square.to_string(), bar.to_string()],
    }
}

impl Pair {
    /// The link of a pick at Support's occurrence for a feature of Avant.
    fn link(&self) -> Value {
        let source = path_text(&self.support_path);
        let target = path_text(&self.avant_path);
        json!({"source": source, "target": target})
    }

    /// An Extrude of both regions picked at Support's occurrence, 5 mm,
    /// New Body.
    fn extrude(&mut self) -> FeatureUid {
        let link = self.link();
        let definition = json!({"type": "extrude",
            "profiles": [
                {"sketch": self.sketch, "region": self.regions[0], "link": link},
                {"sketch": self.sketch, "region": self.regions[1], "link": link}],
            "extent": {"type": "distance", "distance": 5}, "operation": "new_body"});
        let uid = add(&mut self.doc, definition);
        assert_eq!(self.doc.status(uid), Some(&FeatureStatus::Ok));
        uid
    }

    /// A Sheet Face of Support's square picked at Support's occurrence,
    /// with sheet rules of Avant's own, 1 thick.
    fn sheet_face(&mut self) -> FeatureUid {
        let rules = json!({"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
            "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
            "bend_relief": {"type": "round", "width": 1, "depth": 3},
            "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}});
        let rules = add(&mut self.doc, rules);
        let link = self.link();
        let definition = json!({"type": "sheet_face", "rules": rules,
            "profiles": [{"sketch": self.sketch, "region": self.regions[0], "link": link}]});
        let face = add(&mut self.doc, definition);
        assert_eq!(self.doc.status(face), Some(&FeatureStatus::Ok));
        face
    }

    /// Asserts that `uid` builds and reads Sketch1's regions through
    /// `source`, seen from `target`.
    fn assert_linked(&self, uid: FeatureUid, source: &[OccurrenceUid], target: &[OccurrenceUid]) {
        assert_eq!(self.doc.status(uid), Some(&FeatureStatus::Ok));
        let profile = profile_of(&self.doc, uid);
        assert_eq!(profile["sketch"], json!(self.sketch), "{profile}");
        let link = json!({"source": path_text(source), "target": path_text(target)});
        assert_eq!(profile["link"], link, "{profile}");
    }
}

#[test]
fn a_copy_of_the_feature_component_keeps_the_link() {
    let mut p = pair(false);
    let uid = p.extrude();
    let before = design_box(&p.doc, uid, &p.avant_path);
    let support = regions_box(&support_at([100.0, 0.0, 7.0]));
    assert_box(before, support, "as picked");
    // Paste New of Avant, 40 higher: the copy's Extrude reads Support's
    // regions where they were picked, seen from the new occurrence, so
    // its body lies under them in the design as the original's does.
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let higher = Transform::translation([0.0, 0.0, 40.0]).after(&avant_at());
    let (copy, occurrence) = p.doc.paste_new(p.avant_path[0], Some(higher)).unwrap();
    let pasted = extrude_of(&p.doc, copy);
    assert_ne!(pasted, uid);
    p.assert_linked(pasted, &p.support_path, &[occurrence]);
    let copied = design_box(&p.doc, pasted, &[occurrence]);
    assert_box(copied, before, "the copy");
    // The original is untouched.
    p.assert_linked(uid, &p.support_path, &p.avant_path);
    let original = design_box(&p.doc, uid, &p.avant_path);
    assert_box(original, before, "the original");
}

#[test]
fn a_copy_of_a_component_holding_both_reads_its_copy_of_the_sketch() {
    let mut p = pair(true);
    let uid = p.extrude();
    let rig = p.support_path[0];
    let support = regions_box(&support_at([100.0, 0.0, 7.0]));
    let before = design_box(&p.doc, uid, &p.avant_path);
    assert_box(before, support, "as picked");
    // Paste New of Rig, 100 higher: its Avant's Extrude reads the copied
    // sketch through the copy's occurrences.
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let higher = Transform::translation([0.0, 0.0, 100.0]);
    let (_, rig_copy) = p.doc.paste_new(rig, Some(higher)).unwrap();
    let pasted = p
        .doc
        .features()
        .find(|f| matches!(f.def, FeatureDef::Extrude(_)) && f.uid != uid)
        .expect("the copied Extrude")
        .uid;
    assert_eq!(p.doc.status(pasted), Some(&FeatureStatus::Ok));
    let avant_copy = p.doc.feature(pasted).unwrap().component;
    assert_ne!(avant_copy, p.avant);
    let avant_path = path_of(&p.doc, avant_copy);
    assert_eq!(avant_path[0], rig_copy);
    let profile = profile_of(&p.doc, pasted);
    let sketch: FeatureUid = profile["sketch"].as_str().unwrap().parse().unwrap();
    assert_ne!(sketch, p.sketch, "{profile}");
    let support_copy = p.doc.feature(sketch).unwrap().component;
    assert_ne!(support_copy, p.support);
    let support_path = path_of(&p.doc, support_copy);
    assert_eq!(support_path[0], rig_copy);
    let link = json!({"source": path_text(&support_path), "target": path_text(&avant_path)});
    assert_eq!(profile["link"], link, "{profile}");
    let expected = regions_box(&higher.after(&support_at([100.0, 0.0, 7.0])));
    let copied = design_box(&p.doc, pasted, &avant_path);
    assert_box(copied, expected, "the copy");
    // The original still reads the original sketch.
    p.assert_linked(uid, &p.support_path, &p.avant_path);
}

#[test]
fn either_occurrence_moved_into_another_component_keeps_the_regions_where_they_are() {
    let mut p = pair(false);
    let uid = p.extrude();
    // A Sheet Face, whose occurrences the move used to refuse to rewrite.
    let face = p.sheet_face();
    let body = design_box(&p.doc, uid, &p.avant_path);
    let panel = design_box(&p.doc, face, &p.avant_path);
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let holder_at = Transform::translation([0.0, 0.0, 30.0]).after(&quarter([0.0, 1.0, 0.0]));
    let (_, holder_occurrence) = p
        .doc
        .create_component(Some("Holder"), holder_at, false)
        .unwrap();
    // Support:1 into Holder, where it is in the design: the regions are
    // read through its new path.
    p.doc
        .reparent_occurrence(&p.support_path, &[holder_occurrence])
        .unwrap();
    let support_path = path_of(&p.doc, p.support);
    assert_eq!(support_path[0], holder_occurrence);
    p.assert_linked(uid, &support_path, &p.avant_path);
    p.assert_linked(face, &support_path, &p.avant_path);
    let now = design_box(&p.doc, uid, &p.avant_path);
    assert_box(now, body, "the Extrude, Support moved");
    let now = design_box(&p.doc, face, &p.avant_path);
    assert_box(now, panel, "the Sheet Face, Support moved");
    // Avant:1 into Holder too: the features see the regions from there.
    p.doc
        .reparent_occurrence(&p.avant_path, &[holder_occurrence])
        .unwrap();
    let avant_path = path_of(&p.doc, p.avant);
    assert_eq!(avant_path[0], holder_occurrence);
    p.assert_linked(uid, &support_path, &avant_path);
    p.assert_linked(face, &support_path, &avant_path);
    let now = design_box(&p.doc, uid, &avant_path);
    assert_box(now, body, "the Extrude, Avant moved");
    let now = design_box(&p.doc, face, &avant_path);
    assert_box(now, panel, "the Sheet Face, Avant moved");
    // Undo puts the first paths back.
    p.doc.undo();
    p.doc.undo();
    p.assert_linked(uid, &p.support_path, &p.avant_path);
    p.assert_linked(face, &p.support_path, &p.avant_path);
}

#[test]
fn move_features_into_a_new_component_rewrites_the_link_of_either_side() {
    // The Extrude into a new component of Avant: seen from there.
    let mut p = pair(false);
    let uid = p.extrude();
    let before = design_box(&p.doc, uid, &p.avant_path);
    let avant = p.avant.to_string();
    let moving = json!({"cmd": "move_to_component", "component": avant, "features": [uid]});
    command(&mut p.doc, moving);
    let component = p.doc.feature(uid).unwrap().component;
    assert_ne!(component, p.avant);
    let path = path_of(&p.doc, component);
    assert_eq!(path.len(), 2, "{path:?}");
    assert_eq!(path[0], p.avant_path[0]);
    p.assert_linked(uid, &p.support_path, &path);
    let now = design_box(&p.doc, uid, &path);
    assert_box(now, before, "the Extrude moved");

    // Sketch1 into a new component of Support: read through it.
    let mut p = pair(false);
    let uid = p.extrude();
    let before = design_box(&p.doc, uid, &p.avant_path);
    let support = p.support.to_string();
    let moving = json!({"cmd": "move_to_component", "component": support,
                        "features": [p.sketch]});
    command(&mut p.doc, moving);
    let component = p.doc.feature(p.sketch).unwrap().component;
    assert_ne!(component, p.support);
    let path = path_of(&p.doc, component);
    assert_eq!(path.len(), 2, "{path:?}");
    assert_eq!(path[0], p.support_path[0]);
    p.assert_linked(uid, &path, &p.avant_path);
    let now = design_box(&p.doc, uid, &p.avant_path);
    assert_box(now, before, "the sketch moved");
}

#[test]
fn move_features_into_an_existing_component_placed_elsewhere_keeps_the_body() {
    let mut p = pair(false);
    let uid = p.extrude();
    let before = design_box(&p.doc, uid, &p.avant_path);
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let holder_at = Transform::translation([0.0, -30.0, 12.0]);
    let (holder, holder_occurrence) = p
        .doc
        .create_component(Some("Holder"), holder_at, false)
        .unwrap();
    let avant = p.avant.to_string();
    let destination = json!({"kind": "existing", "component": holder,
                             "occurrence": holder_occurrence.to_string()});
    let moving = json!({"cmd": "move_to_component", "component": avant, "features": [uid],
                        "destination": destination});
    command(&mut p.doc, moving);
    // Holder's Extrude now, seen from Holder:1; the body stays under the
    // regions in the design.
    assert_eq!(p.doc.feature(uid).unwrap().component, holder);
    p.assert_linked(uid, &p.support_path, &[holder_occurrence]);
    let now = design_box(&p.doc, uid, &[holder_occurrence]);
    assert_box(now, before, "in Holder");
}

#[test]
fn save_component_freezes_the_sketch_outside_and_keeps_one_inside() {
    // Avant saved alone: Sketch1 is Support's, so the new design has a
    // copy of it, fixed where the link shows it, as Avant's own sketch.
    let mut p = pair(false);
    let uid = p.extrude();
    let local = local_box(&p.doc, uid);
    let dir = mitcad_model::testing::unique_temp_path("3585-save");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("avant.mitcad");
    let options = SaveComponentOptions::default();
    let saved = p
        .doc
        .save_component_as_design(p.avant, &path, &options)
        .unwrap();
    let frozen: Vec<_> = saved
        .references
        .iter()
        .filter(|r| r.kind == CutKind::Profile)
        .collect();
    assert_eq!(frozen.len(), 1, "{:?}", saved.references);
    assert!(frozen[0].frozen, "{:?}", frozen[0]);
    assert_eq!(frozen[0].feature, uid);
    let message = frozen[0].message();
    assert!(message.contains("Support:1"), "{message}");
    // This design is unchanged.
    p.assert_linked(uid, &p.support_path, &p.avant_path);
    let design = open(&path);
    let extrude = extrude_of(&design, ComponentUid::ROOT);
    assert_eq!(design.status(extrude), Some(&FeatureStatus::Ok));
    let profile = profile_of(&design, extrude);
    assert!(profile["link"].is_null(), "{profile}");
    let sketch: FeatureUid = profile["sketch"].as_str().unwrap().parse().unwrap();
    let copy = design.feature(sketch).expect("the frozen sketch");
    assert_eq!(copy.component, ComponentUid::ROOT);
    assert!(matches!(copy.def, FeatureDef::Sketch(_)));
    assert_box(local_box(&design, extrude), local, "the saved design");

    // Rig saved, Support and Avant in it: the link stays, by the new
    // design's paths.
    let mut p = pair(true);
    let uid = p.extrude();
    let local = local_box(&p.doc, uid);
    let rig_component = p
        .doc
        .assembly()
        .occurrence(p.support_path[0])
        .unwrap()
        .component;
    let path = dir.join("rig.mitcad");
    let saved = p
        .doc
        .save_component_as_design(rig_component, &path, &options)
        .unwrap();
    assert!(
        saved.references.iter().all(|r| r.kind != CutKind::Profile),
        "{:?}",
        saved.references
    );
    let design = open(&path);
    let extrude = design
        .features()
        .find(|f| matches!(f.def, FeatureDef::Extrude(_)))
        .expect("the saved Extrude")
        .uid;
    assert_eq!(design.status(extrude), Some(&FeatureStatus::Ok));
    // Support's and Avant's occurrences are placed in the new design's
    // root: one step each.
    let profile = profile_of(&design, extrude);
    let link = &profile["link"];
    let source: OccurrenceUid = link["source"].as_str().unwrap().parse().unwrap();
    let target: OccurrenceUid = link["target"].as_str().unwrap().parse().unwrap();
    let sketch: FeatureUid = profile["sketch"].as_str().unwrap().parse().unwrap();
    let sketch_component = design.feature(sketch).unwrap().component;
    let extrude_component = design.feature(extrude).unwrap().component;
    let at = |o: OccurrenceUid| design.assembly().occurrence(o).unwrap().component;
    assert_eq!(at(source), sketch_component, "{profile}");
    assert_eq!(at(target), extrude_component, "{profile}");
    assert_box(local_box(&design, extrude), local, "the saved Rig");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replace_component_reads_the_replacements_sketch() {
    // New (made first) and Old, each a component of the root with the same
    // sketch as Support's; Avant's Extrude reads Old's regions at Old:1.
    let mut doc = Document::new(MockKernel::default());
    let make = |doc: &mut Document<MockKernel>, name: &str, at: Transform| {
        let (_, occurrence) = doc.create_component(Some(name), at, true).unwrap();
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let square = doc
            .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        let bar = doc
            .add_rectangle(sketch, [0.0, 20.0], &num(10.0), &num(5.0))
            .unwrap()
            .region;
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let regions = [square.to_string(), bar.to_string()];
        (occurrence, sketch, regions)
    };
    let (_, new_sketch, new_regions) = make(&mut doc, "New", support_at([0.0, -80.0, 0.0]));
    let (old, sketch, regions) = make(&mut doc, "Old", support_at([100.0, 0.0, 7.0]));
    let (_, avant) = doc
        .create_component(Some("Avant"), avant_at(), true)
        .unwrap();
    let mut p = Pair {
        doc,
        support: ComponentUid::ROOT,
        support_path: vec![old],
        avant: ComponentUid::ROOT,
        avant_path: vec![avant],
        sketch,
        regions,
    };
    let uid = p.extrude();
    let before = design_box(&p.doc, uid, &p.avant_path);
    let expected = regions_box(&support_at([100.0, 0.0, 7.0]));
    assert_box(before, expected, "Old");
    let replacing = json!({"cmd": "replace_component", "occurrence": old.to_string(),
                           "with": "New"});
    command(&mut p.doc, replacing);
    // Old:1 shows New now: the Extrude reads New's sketch there, by the
    // same link, and its body stays.
    assert_eq!(p.doc.status(uid), Some(&FeatureStatus::Ok));
    let profile = profile_of(&p.doc, uid);
    assert_eq!(profile["sketch"], json!(new_sketch), "{profile}");
    assert_eq!(profile["region"], json!(new_regions[0]), "{profile}");
    assert_eq!(profile["link"], p.link(), "{profile}");
    let now = design_box(&p.doc, uid, &p.avant_path);
    assert_box(now, before, "New");
}

/// The profile of a rectangular pattern's boundary, as the api shows it.
fn boundary_of(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    feature["def"]["boundary"]["profile"].clone()
}

/// The numbers of the four copies of [`Pair::bounded`] that were made.
fn copies(doc: &Document<MockKernel>, pattern: FeatureUid) -> Vec<u32> {
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    (0..4)
        .filter(|i| doc.body_shape(BodyUid::new(pattern, *i)).is_some())
        .collect()
}

impl Pair {
    /// A peg of Avant with its middle at (62, 5) in the design, patterned
    /// along X at 72, 82, 92 and 102, inside Support's square as picked at
    /// Support's occurrence: from 90 to 100 along X there, so that only the
    /// third copy is made (mitcad#7076).
    fn bounded(&mut self) -> FeatureUid {
        let sketch = self.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = self
            .doc
            .add_rectangle(sketch, [61.0, 0.0], &num(2.0), &num(2.0))
            .unwrap()
            .region
            .to_string();
        let peg = add(
            &mut self.doc,
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": 90}, "operation": "new_body"}),
        );
        let link = self.link();
        let pattern = add(
            &mut self.doc,
            json!({"type": "rectangular_pattern",
                   "objects": {"type": "bodies", "bodies": [format!("{peg}.b0")]},
                   "direction1": {"axis": {"type": "origin", "axis": "x"},
                                  "quantity": 5, "distance": 10},
                   "distance_type": "spacing",
                   "boundary": {"type": "profile", "profile": {
                       "sketch": self.sketch, "region": self.regions[0], "link": link}}}),
        );
        assert_eq!(copies(&self.doc, pattern), [2]);
        pattern
    }

    /// Asserts that the boundary of `pattern` is Sketch1's square seen
    /// through `source` from `target`.
    fn assert_bounded(
        &self,
        pattern: FeatureUid,
        source: &[OccurrenceUid],
        target: &[OccurrenceUid],
    ) {
        let profile = boundary_of(&self.doc, pattern);
        assert_eq!(profile["sketch"], json!(self.sketch), "{profile}");
        let link = json!({"source": path_text(source), "target": path_text(target)});
        assert_eq!(profile["link"], link, "{profile}");
    }
}

#[test]
fn a_patterns_boundary_follows_a_copy_and_a_moved_occurrence() {
    let mut p = pair(false);
    let pattern = p.bounded();
    // Paste New of Avant, 10 further along X: its copies are at 82, 92,
    // 102 and 112, and the square stays where it is.
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    let further = Transform::translation([10.0, 0.0, 0.0]).after(&avant_at());
    let (_, occurrence) = p.doc.paste_new(p.avant_path[0], Some(further)).unwrap();
    let pasted = p
        .doc
        .features()
        .find(|f| matches!(f.def, FeatureDef::RectangularPattern(_)) && f.uid != pattern)
        .expect("the copied pattern")
        .uid;
    p.assert_bounded(pasted, &p.support_path, &[occurrence]);
    assert_eq!(copies(&p.doc, pasted), [1]);
    p.assert_bounded(pattern, &p.support_path, &p.avant_path);
    assert_eq!(copies(&p.doc, pattern), [2]);
    // Support:1 and then Avant:1 into Holder, where they are in the design.
    let holder_at = Transform::translation([0.0, 0.0, 30.0]).after(&quarter([0.0, 1.0, 0.0]));
    let (_, holder) = p
        .doc
        .create_component(Some("Holder"), holder_at, false)
        .unwrap();
    p.doc
        .reparent_occurrence(&p.support_path, &[holder])
        .unwrap();
    let support_path = path_of(&p.doc, p.support);
    assert_eq!(support_path[0], holder);
    p.assert_bounded(pattern, &support_path, &p.avant_path);
    p.assert_bounded(pasted, &support_path, &[occurrence]);
    assert_eq!(copies(&p.doc, pattern), [2]);
    assert_eq!(copies(&p.doc, pasted), [1]);
    p.doc.reparent_occurrence(&p.avant_path, &[holder]).unwrap();
    let avant_path = path_of(&p.doc, p.avant);
    assert_eq!(avant_path[0], holder);
    p.assert_bounded(pattern, &support_path, &avant_path);
    assert_eq!(copies(&p.doc, pattern), [2]);
    // Undo puts the first paths back.
    p.doc.undo();
    p.doc.undo();
    p.assert_bounded(pattern, &p.support_path, &p.avant_path);
    assert_eq!(copies(&p.doc, pattern), [2]);
}

#[test]
fn save_component_freezes_the_sketch_of_a_patterns_boundary() {
    let mut p = pair(false);
    let pattern = p.bounded();
    let dir = mitcad_model::testing::unique_temp_path("7076-save");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("avant.mitcad");
    let saved = p
        .doc
        .save_component_as_design(p.avant, &path, &SaveComponentOptions::default())
        .unwrap();
    let frozen: Vec<_> = saved
        .references
        .iter()
        .filter(|r| r.kind == CutKind::Profile)
        .collect();
    assert_eq!(frozen.len(), 1, "{:?}", saved.references);
    assert!(frozen[0].frozen, "{:?}", frozen[0]);
    assert_eq!(frozen[0].feature, pattern);
    // This design is unchanged.
    p.assert_bounded(pattern, &p.support_path, &p.avant_path);
    // The new one has the sketch as its own, where the link showed it.
    let design = open(&path);
    let saved = design
        .features()
        .find(|f| matches!(f.def, FeatureDef::RectangularPattern(_)))
        .expect("the saved pattern")
        .uid;
    assert_eq!(copies(&design, saved), [2]);
    let profile = boundary_of(&design, saved);
    assert!(profile["link"].is_null(), "{profile}");
    let sketch: FeatureUid = profile["sketch"].as_str().unwrap().parse().unwrap();
    let copy = design.feature(sketch).expect("the frozen sketch");
    assert_eq!(copy.component, ComponentUid::ROOT);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replace_component_reads_the_replacements_sketch_for_a_patterns_boundary() {
    // Old's rectangle is Support's square, New's is twice as long: from 80
    // to 100 along X where Old:1 is.
    let mut doc = Document::new(MockKernel::default());
    let make = |doc: &mut Document<MockKernel>, name: &str, height: f64, at: Transform| {
        let (_, occurrence) = doc.create_component(Some(name), at, true).unwrap();
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(height))
            .unwrap()
            .region
            .to_string();
        doc.activate_component(ComponentUid::ROOT).unwrap();
        (occurrence, sketch, region)
    };
    let (_, new_sketch, _) = make(&mut doc, "New", 20.0, support_at([0.0, -80.0, 0.0]));
    let (old, sketch, region) = make(&mut doc, "Old", 10.0, support_at([100.0, 0.0, 7.0]));
    let (_, avant) = doc
        .create_component(Some("Avant"), avant_at(), true)
        .unwrap();
    let mut p = Pair {
        doc,
        support: ComponentUid::ROOT,
        support_path: vec![old],
        avant: ComponentUid::ROOT,
        avant_path: vec![avant],
        sketch,
        regions: [region.clone(), region],
    };
    let pattern = p.bounded();
    let before = boundary_of(&p.doc, pattern);
    command(
        &mut p.doc,
        json!({"cmd": "replace_component", "occurrence": old.to_string(), "with": "New"}),
    );
    let profile = boundary_of(&p.doc, pattern);
    assert_eq!(profile["sketch"], json!(new_sketch), "{profile}");
    assert_eq!(profile["link"], p.link(), "{profile}");
    assert_eq!(copies(&p.doc, pattern), [1, 2]);
    p.doc.undo();
    assert_eq!(boundary_of(&p.doc, pattern), before);
    assert_eq!(copies(&p.doc, pattern), [2]);
}
