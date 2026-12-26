// SPDX-License-Identifier: MIT
//! Make Unique and what leads through the occurrence besides the links of
//! features outside it (mitcad#6502), with the mock kernel: the features
//! of the component itself that see another part of the same assembly (a
//! sketch of the rail on the post's top, a weld of the two), those of a
//! component the copy shares, wood joints, mortises and tenons (each part
//! by its own path, mitcad#6651) and Pocket Inserts outside, and the looks
//! of faces that a combine or a derive brought out of it. Each builds what
//! it built before.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentCopy, Document, FaceMaterial, FeatureStatus};
use mitcad_model_api::DocumentApi;

const RED: &str = "paint_red";
const BLACK: &str = "paint_black";

type Doc = Document<MockKernel>;

fn add(doc: &mut Doc, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

fn body(feature: FeatureUid) -> BodyUid {
    BodyUid::new(feature, 0)
}

/// An occurrence path as the commands write it.
fn path(levels: &[OccurrenceUid]) -> String {
    let levels: Vec<String> = levels.iter().map(ToString::to_string).collect();
    levels.join("/")
}

fn new_box(corner: [f64; 2], size: [f64; 3]) -> Value {
    json!({"type": "box", "plane": "xy", "corner": corner, "length": size[0], "width": size[1],
           "height": size[2], "operation": "new_body"})
}

/// A part `name` of `parent` placed at `at`, with a box: its occurrence and
/// the box.
fn part(
    doc: &mut Doc,
    parent: ComponentUid,
    name: &str,
    at: Transform,
    made: Value,
) -> (OccurrenceUid, FeatureUid) {
    doc.activate_component(parent).unwrap();
    let (_, occurrence) = doc.create_component(Some(name), at, true).unwrap();
    let uid = add(doc, made);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (occurrence, uid)
}

fn placed(doc: &Doc, occurrence: OccurrenceUid) -> ComponentUid {
    doc.assembly().occurrence(occurrence).unwrap().component
}

fn stored(doc: &Doc, uid: FeatureUid) -> Value {
    let query = json!({"query": "feature", "uid": uid});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["def"].clone()
}

/// `value` with every feature and occurrence the copy has renamed to its
/// copy.
fn renamed(value: &Value, copy: &ComponentCopy) -> Value {
    let features = copy
        .features
        .iter()
        .map(|(of, to)| (of.to_string(), to.to_string()));
    let occurrences = copy
        .occurrences
        .iter()
        .map(|(of, to)| (of.to_string(), to.to_string()));
    let names: BTreeMap<String, String> = features.chain(occurrences).collect();
    let mut out = String::new();
    let mut word = String::new();
    for c in value.to_string().chars().chain([' ']) {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        out.push_str(names.get(&word).unwrap_or(&word));
        word.clear();
        out.push(c);
    }
    serde_json::from_str(&out).unwrap()
}

fn all_ok(doc: &Doc) {
    for f in doc.features() {
        assert_eq!(
            doc.status(f.uid),
            Some(&FeatureStatus::Ok),
            "{} ({})",
            f.name,
            f.def.type_name()
        );
    }
}

/// A sketch of the active component, seen at `context`, on the top of the
/// box `on` seen at `occurrence`.
fn sketch_on(doc: &mut Doc, on: FeatureUid, occurrence: &str, context: &str) -> FeatureUid {
    let command = json!({"cmd": "sketch.create", "occurrence": occurrence, "context": context,
        "plane": {"body": body(on), "face": format!("{on}:top")}});
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    let answer: Value = serde_json::from_str(&answer).unwrap();
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A value to compare, with one zero (a placement undone gives -0).
fn shown(value: impl std::fmt::Debug) -> String {
    format!("{value:?}")
        .replace("-0.0,", "0.0,")
        .replace("-0.0]", "0.0]")
}

/// Where a sketch's plane is in its own component.
fn plane(doc: &Doc, sketch: FeatureUid) -> String {
    shown(doc.sketch_output(sketch).unwrap().plane)
}

/// The sketch's link: where the face and the sketch's component are seen.
fn plane_link(doc: &Doc, sketch: FeatureUid) -> (String, String) {
    let link = &stored(doc, sketch)["plane_link"];
    let text = |key: &str| link[key].as_str().unwrap_or_default().to_owned();
    (text("source"), text("target"))
}

/// A sub-assembly of a post and a rail whose end stands against the post's
/// side, placed twice, 1000 apart along y; the root active.
struct Rig {
    doc: Doc,
    sub: ComponentUid,
    places: [OccurrenceUid; 2],
    post: (OccurrenceUid, FeatureUid),
    rail: (OccurrenceUid, FeatureUid),
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    // A box's sides are planes a sketch or the print bed can take.
    doc.kernel().box_face_outlines.set(true);
    doc.kernel().copies_by_bounds.set(true);
    let (sub, first) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let mut post = new_box([0.0, 0.0], [40.0, 40.0, 500.0]);
    post["symmetric"] = json!(true);
    let post = part(&mut doc, sub, "Post", shift(100.0, 0.0, 0.0), post);
    let rail = new_box([0.0, 5.0], [420.0, 30.0, 30.0]);
    let rail = part(&mut doc, sub, "Rail", shift(140.0, 0.0, 0.0), rail);
    let second = doc
        .copy_occurrence(first, Some(shift(0.0, 1000.0, 0.0)))
        .unwrap();
    Rig {
        doc,
        sub,
        places: [first, second],
        post,
        rail,
    }
}

impl Rig {
    /// A sketch of the rail on the post's top, both seen in the given
    /// placements of the sub-assembly.
    fn sketch(&mut self, post_at: OccurrenceUid, rail_at: OccurrenceUid) -> FeatureUid {
        let rail = placed(&self.doc, self.rail.0);
        self.doc.activate_component(rail).unwrap();
        let sketch = sketch_on(
            &mut self.doc,
            self.post.1,
            &path(&[post_at, self.post.0]),
            &path(&[rail_at, self.rail.0]),
        );
        self.doc.activate_component(ComponentUid::ROOT).unwrap();
        sketch
    }
}

#[test]
fn features_of_an_assembly_build_in_both_after_either_placement_is_made_unique() {
    for (picked, unique) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let mut rig = rig();
        let (picked, unique) = (rig.places[picked], rig.places[unique]);
        let other = *rig.places.iter().find(|o| **o != unique).unwrap();
        let sketch = rig.sketch(picked, picked);
        // And a weld of the assembly itself between the two parts.
        rig.doc.activate_component(rig.sub).unwrap();
        let link = |part: OccurrenceUid| json!({"source": path(&[picked, part]), "target": picked});
        let (rail, post) = (body(rig.rail.1), body(rig.post.1));
        let weld = add(
            &mut rig.doc,
            json!({"type": "weld", "kind": "fillet", "body": rail, "other": post, "size": 4,
                   "links": {rail.to_string(): link(rig.rail.0),
                             post.to_string(): link(rig.post.0)}}),
        );
        rig.doc.activate_component(ComponentUid::ROOT).unwrap();
        all_ok(&rig.doc);
        let through =
            |sub: OccurrenceUid, rig: &Rig| (path(&[sub, rig.post.0]), path(&[sub, rig.rail.0]));
        assert_eq!(plane_link(&rig.doc, sketch), through(picked, &rig));
        let before = plane(&rig.doc, sketch);
        let bead = |doc: &Doc, weld: FeatureUid| doc.body_shape(body(weld)).unwrap().bounds;
        let bead_before = shown(bead(&rig.doc, weld));

        let (_, copy) = rig.doc.make_unique(unique).unwrap();
        all_ok(&rig.doc);
        // The original's sketch and weld see the post through the placement
        // the original has still.
        assert_eq!(plane_link(&rig.doc, sketch), through(other, &rig));
        assert_eq!(plane(&rig.doc, sketch), before);
        assert_eq!(shown(bead(&rig.doc, weld)), bead_before);
        // The copy's are on the copied post, wherever they were picked.
        let copied = copy.features[&sketch];
        assert_eq!(
            plane_link(&rig.doc, copied),
            (
                path(&[unique, copy.occurrences[&rig.post.0]]),
                path(&[unique, copy.occurrences[&rig.rail.0]]),
            )
        );
        let on = &stored(&rig.doc, copied)["plane"]["body"];
        assert_eq!(*on, json!(body(copy.features[&rig.post.1])));
        assert_eq!(plane(&rig.doc, copied), before);
        let copied = copy.features[&weld];
        assert_eq!(shown(bead(&rig.doc, copied)), bead_before);

        // One undo step takes it back.
        rig.doc.undo().unwrap();
        assert_eq!(plane_link(&rig.doc, sketch), through(picked, &rig));
        all_ok(&rig.doc);
    }
}

#[test]
fn a_sketch_on_the_other_placements_part_follows_the_copy() {
    // The rail of the first placement on the post of the second one: what
    // it was picked on is the copy's post now, 1000 away as before.
    let mut rig = rig();
    let [first, second] = rig.places;
    let sketch = rig.sketch(second, first);
    all_ok(&rig.doc);
    let before = plane(&rig.doc, sketch);
    let (_, copy) = rig.doc.make_unique(second).unwrap();
    all_ok(&rig.doc);
    assert_eq!(
        plane_link(&rig.doc, sketch),
        (
            path(&[second, copy.occurrences[&rig.post.0]]),
            path(&[first, rig.rail.0]),
        )
    );
    let on = &stored(&rig.doc, sketch)["plane"]["body"];
    assert_eq!(*on, json!(body(copy.features[&rig.post.1])));
    assert_eq!(plane(&rig.doc, sketch), before);
}

#[test]
fn a_part_the_copy_shares_sees_its_neighbour_where_it_is_placed() {
    for twice in [true, false] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().box_faces.set(true);
        doc.kernel().box_face_outlines.set(true);
        let (sub, first) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let (unit, unit_at) = doc
            .create_component(Some("Unit"), shift(0.0, 0.0, 20.0), true)
            .unwrap();
        let size = [40.0, 40.0, 50.0];
        let post = part(
            &mut doc,
            unit,
            "Post",
            shift(100.0, 0.0, 0.0),
            new_box([0.0, 0.0], size),
        );
        let rail = part(
            &mut doc,
            unit,
            "Rail",
            shift(140.0, 0.0, 0.0),
            new_box([0.0, 0.0], size),
        );
        let second = twice.then(|| {
            doc.copy_occurrence(first, Some(shift(0.0, 1000.0, 0.0)))
                .unwrap()
        });
        let rail_component = placed(&doc, rail.0);
        doc.activate_component(rail_component).unwrap();
        let sketch = sketch_on(
            &mut doc,
            post.1,
            &path(&[first, unit_at, post.0]),
            &path(&[first, unit_at, rail.0]),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        all_ok(&doc);
        let before = plane(&doc, sketch);
        assert_eq!(doc.sharing_blocker(unit, &BTreeSet::new()), None);

        let (made, copy) = doc.make_unique_sharing(first, &BTreeSet::new()).unwrap();
        assert_ne!(made, sub);
        assert!(copy.features.is_empty(), "the unit is shared: {copy:?}");
        all_ok(&doc);
        // Through the original's other placement; without one, through the
        // copy, which places the unit too.
        let at = match second {
            Some(second) => [second, unit_at],
            None => [first, copy.occurrences[&unit_at]],
        };
        assert_eq!(
            plane_link(&doc, sketch),
            (path(&[at[0], at[1], post.0]), path(&[at[0], at[1], rail.0]),)
        );
        assert_eq!(plane(&doc, sketch), before);
    }
}

/// A rail in a sub-assembly placed once, whose end at x = 0 meets a post,
/// in the sub-assembly too or a body of the root.
struct Members {
    doc: Doc,
    sub: OccurrenceUid,
    rail: (OccurrenceUid, FeatureUid),
    /// Without an occurrence: the root's own.
    post: (Option<OccurrenceUid>, FeatureUid),
}

fn members(post_inside: bool) -> Members {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    let (sub, at) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let rail = new_box([0.0, 0.0], [100.0, 20.0, 60.0]);
    let rail = part(&mut doc, sub, "Rail", shift(-100.0, 0.0, 0.0), rail);
    let post = new_box([0.0, -10.0], [40.0, 40.0, 100.0]);
    let post = if post_inside {
        let (at, uid) = part(&mut doc, sub, "Post", Transform::IDENTITY, post);
        (Some(at), uid)
    } else {
        (None, add(&mut doc, post))
    };
    Members {
        doc,
        sub: at,
        rail,
        post,
    }
}

#[test]
fn wood_joints_and_mortises_follow_an_occurrence_made_unique() {
    let wood = json!({"type": "wood_joint", "kind": "dado", "depth": 6});
    let tenon = json!({"type": "mortise_tenon", "width": 40, "thickness": 8, "length": 25});
    for (joint, other, end) in [(wood, "other", 106.0), (tenon, "mortise", 125.0)] {
        for post_inside in [false, true] {
            let mut m = members(post_inside);
            let mut joint = joint.clone();
            joint["body"] = json!(body(m.rail.1));
            joint["face"] = json!(format!("{}:side1", m.rail.1));
            joint["body_occurrence"] = json!(path(&[m.sub, m.rail.0]));
            let other_body = if other == "other" {
                "other"
            } else {
                "mortise_body"
            };
            joint[other_body] = json!(body(m.post.1));
            if let Some(at) = m.post.0 {
                joint[format!("{other}_occurrence")] = json!(path(&[m.sub, at]));
            }
            let joint = add(&mut m.doc, joint);
            all_ok(&m.doc);
            let was = stored(&m.doc, joint);
            let bounds = |doc: &Doc, of: FeatureUid| doc.body_shape(body(of)).unwrap().bounds;
            // The rail's end grew into the post.
            let rail_end = |doc: &Doc, of: FeatureUid| bounds(doc, of).unwrap().max[0];
            assert!((rail_end(&m.doc, m.rail.1) - end).abs() < 1e-9);
            let before = [m.rail.1, m.post.1].map(|of| shown(bounds(&m.doc, of)));

            let (_, copy) = m.doc.make_unique(m.sub).unwrap();
            all_ok(&m.doc);
            assert_eq!(stored(&m.doc, joint), renamed(&was, &copy), "{was}");
            let now = [m.rail.1, m.post.1].map(|of| copy.features.get(&of).copied().unwrap_or(of));
            assert_eq!(now.map(|of| shown(bounds(&m.doc, of))), before);
            let cut = &m.doc.body_shape(body(now[1])).unwrap().history;
            assert!(cut.contains("cut("), "{cut}");
            // The original's rail, which the joint does not reach now, is
            // whole again.
            assert!((rail_end(&m.doc, m.rail.1) - 100.0).abs() < 1e-9);
        }
    }
}

/// A holder and a part in the root, one of them in a sub-assembly: the
/// Pocket Insert that seats the part in the holder.
struct Pocket {
    doc: Doc,
    sub: OccurrenceUid,
    holder: FeatureUid,
    part: FeatureUid,
    /// What the insert moves: the root's occurrence with the part in it.
    moved: OccurrenceUid,
    insert: FeatureUid,
}

fn pocket(holder_inside: bool) -> Pocket {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    doc.kernel().cuts_by_bounds.set(true);
    let (holder_at, part_at) = (shift(40.0, 0.0, 0.0), shift(200.0, 0.0, 0.0));
    let sub_at = if holder_inside { holder_at } else { part_at };
    let (sub, at) = doc.create_component(Some("Sub"), sub_at, true).unwrap();
    let mut placed_in = |name: &str, inside: bool, place: Transform, made: Value| {
        let (parent, place) = if inside {
            (sub, Transform::IDENTITY)
        } else {
            (ComponentUid::ROOT, place)
        };
        let (occurrence, uid) = part(&mut doc, parent, name, place, made);
        let levels = if inside {
            vec![at, occurrence]
        } else {
            vec![occurrence]
        };
        (levels, uid)
    };
    let block = new_box([0.0, 0.0], [10.0, 10.0, 5.0]);
    let (holder_path, holder) = placed_in("Holder", holder_inside, holder_at, block);
    let block = new_box([-2.0, -2.0], [4.0, 4.0, 2.0]);
    let (part_path, seated) = placed_in("Part", !holder_inside, part_at, block);
    doc.set_occurrence_grounded(holder_path[0], true).unwrap();
    let target = body(holder);
    let component = placed(&doc, *holder_path.last().unwrap());
    let insert = add(
        &mut doc,
        json!({"type": "pocket_insert",
               "context": {"component": "C0", "occurrence": ""},
               "target": {"component": component, "occurrence": path(&holder_path),
                          "body": target},
               "target_axis": {"origin": [4.0, 5.0, 0.0], "direction": [0, 0, 1]},
               "target_face": {"body": target, "face": format!("{holder}:top")},
               "exit_face": {"body": target, "face": format!("{holder}:side1")},
               "part_occurrence": path(&part_path),
               "part_face": {"body": body(seated), "face": format!("{seated}:bottom")},
               "part_axis": "z", "offset": 1.0, "angle": 0.25}),
    );
    all_ok(&doc);
    Pocket {
        doc,
        sub: at,
        holder,
        part: seated,
        moved: part_path[0],
        insert,
    }
}

#[test]
fn a_pocket_insert_follows_an_occurrence_made_unique() {
    for holder_inside in [false, true] {
        let mut p = pocket(holder_inside);
        // The pocket's wall is the part's face, painted on the holder.
        let wall = format!("{}:side0", p.part);
        p.doc
            .set_face_appearance(body(p.holder), std::slice::from_ref(&wall), Some(RED))
            .unwrap();
        let was = stored(&p.doc, p.insert);
        let seat = p.doc.placement(p.moved).unwrap();
        let bounds = |doc: &Doc, of: FeatureUid| shown(doc.body_shape(body(of)).unwrap().bounds);
        let before = bounds(&p.doc, p.holder);

        let (_, copy) = p.doc.make_unique(p.sub).unwrap();
        all_ok(&p.doc);
        let now = |of: FeatureUid| copy.features.get(&of).copied().unwrap_or(of);
        let mut wanted = renamed(&was, &copy);
        if holder_inside {
            let holder_at = *copy.occurrences.values().next().unwrap();
            wanted["target"]["component"] = json!(placed(&p.doc, holder_at));
        }
        assert_eq!(stored(&p.doc, p.insert), wanted);
        assert!(p.doc.joint_result(p.insert).is_some());
        let seat_now = p.doc.placement(p.moved).unwrap();
        for (a, b) in seat.translation.into_iter().zip(seat_now.translation) {
            assert!((a - b).abs() < 1e-9, "{seat:?} {seat_now:?}");
        }
        let holder = now(p.holder);
        assert_eq!(bounds(&p.doc, holder), before);
        let cut = &p.doc.body_shape(body(holder)).unwrap().history;
        assert!(cut.contains("insertion_prism("), "{cut}");
        // The wall keeps its color under its name now.
        let looks = p.doc.face_appearances(body(holder));
        assert_eq!(looks.len(), 1, "{looks:?}");
        assert_eq!(looks[0].face, format!("{}:side0", now(p.part)));
        assert_eq!(looks[0].appearance, RED);
        assert!(looks[0].faces.contains(&looks[0].face), "{looks:?}");
    }
}

#[test]
fn an_assembly_with_a_pocket_insert_of_its_own_is_copied_with_it() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    doc.kernel().cuts_by_bounds.set(true);
    let (sub, at) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let block = new_box([0.0, 0.0], [10.0, 10.0, 5.0]);
    let holder = part(&mut doc, sub, "Holder", shift(40.0, 0.0, 0.0), block);
    let block = new_box([-2.0, -2.0], [4.0, 4.0, 2.0]);
    let seated = part(&mut doc, sub, "Part", shift(200.0, 0.0, 0.0), block);
    doc.set_occurrence_grounded(holder.0, true).unwrap();
    let component = placed(&doc, holder.0);
    let target = body(holder.1);
    doc.activate_component(sub).unwrap();
    let insert = add(
        &mut doc,
        json!({"type": "pocket_insert",
               "context": {"component": sub, "occurrence": at},
               "target": {"component": component, "occurrence": path(&[at, holder.0]),
                          "body": target},
               "target_axis": {"origin": [4.0, 5.0, 0.0], "direction": [0, 0, 1]},
               "target_face": {"body": target, "face": format!("{}:top", holder.1)},
               "exit_face": {"body": target, "face": format!("{}:side1", holder.1)},
               "part_occurrence": path(&[at, seated.0]),
               "part_face": {"body": body(seated.1), "face": format!("{}:bottom", seated.1)},
               "part_axis": "z", "offset": 1.0}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    all_ok(&doc);

    let (made, placed_copy) = doc.paste_new(at, Some(shift(0.0, 500.0, 0.0))).unwrap();
    all_ok(&doc);
    let copied = doc
        .features()
        .find(|f| f.component == made && matches!(f.def, FeatureDef::PocketInsert(_)))
        .expect("the copied insert")
        .uid;
    assert_ne!(copied, insert);
    let def = stored(&doc, copied);
    assert_eq!(def["context"]["component"], json!(made));
    assert_eq!(def["context"]["occurrence"], json!(placed_copy));
    let parts: Vec<OccurrenceUid> = doc.assembly().children(made).map(|o| o.uid).collect();
    assert_eq!(def["target"]["occurrence"], path(&[placed_copy, parts[0]]));
    assert_eq!(
        def["target"]["component"],
        json!(placed(&doc, parts[0])),
        "{def}"
    );
    assert_eq!(def["part_occurrence"], path(&[placed_copy, parts[1]]));
    assert!(doc.joint_result(copied).is_some());
}

/// A beam of the root joined with the rail seen through `sub`.
fn joined_beam(rig: &mut Rig, sub: OccurrenceUid) -> FeatureUid {
    let beam = add(&mut rig.doc, new_box([500.0, 0.0], [400.0, 40.0, 40.0]));
    let rail = body(rig.rail.1);
    add(
        &mut rig.doc,
        json!({"type": "combine", "target": body(beam), "tools": [rail], "operation": "join",
               "keep_tools": true,
               "tool_links": {rail.to_string(): {"source": path(&[sub, rig.rail.0])}}}),
    );
    beam
}

fn paint(doc: &mut Doc, of: FeatureUid, face: &str, look: &str) {
    doc.set_face_appearance(body(of), &[face.to_owned()], Some(look))
        .unwrap();
}

/// The face appearances of a body, face by its name; each still finds that
/// face.
fn looks(doc: &Doc, of: FeatureUid) -> BTreeMap<String, String> {
    let looks = doc.face_appearances(body(of));
    for look in &looks {
        assert_eq!(look.faces, std::slice::from_ref(&look.face), "{looks:?}");
    }
    looks.into_iter().map(|l| (l.face, l.appearance)).collect()
}

fn named(looks: &[(String, &str)]) -> BTreeMap<String, String> {
    looks
        .iter()
        .map(|(face, look)| (face.clone(), (*look).to_owned()))
        .collect()
}

/// The edges of a fillet, as names are written.
fn edges(doc: &Doc, fillet: FeatureUid) -> BTreeSet<String> {
    let FeatureDef::Fillet(def) = &doc.feature(fillet).unwrap().def else {
        panic!("a fillet");
    };
    let edges = def.sets.iter().flat_map(|set| &set.edges);
    edges.map(ToString::to_string).collect()
}

/// The edge between the faces `top` and `side0` as `face` names them.
fn edge(face: impl Fn(&str) -> String) -> String {
    let name = format!("E{{{}|{}}}", face("top"), face("side0"));
    name.parse::<EdgeName>().unwrap().to_string()
}

#[test]
fn the_looks_of_joined_faces_stay_on_them() {
    let mut rig = rig();
    let [first, second] = rig.places;
    // Two beams, each joined with the rail of one placement; the faces of
    // both have the same names.
    let kept = joined_beam(&mut rig, first);
    let beam = joined_beam(&mut rig, second);
    let rail = rig.rail.1;
    for of in [kept, beam] {
        paint(&mut rig.doc, of, &format!("{rail}:top"), RED);
        paint(&mut rig.doc, of, &format!("{of}:top"), BLACK);
        let side = [format!("{rail}:side1")];
        rig.doc
            .set_face_appearance_with(body(of), &side, Some(RED), FaceMaterial::Set("steel"))
            .unwrap();
        rig.doc
            .set_print_bed_face(body(of), Some(&format!("{rail}:bottom")))
            .unwrap();
        // The print appearance names the faces without relief.
        let smooth = json!({"cmd": "set_print_appearance", "uid": body(of),
            "setting": {"depth": 0.3, "faces": [format!("{rail}:side2"), format!("{of}:side2")]}});
        rig.doc
            .command(&smooth.to_string())
            .unwrap_or_else(|e| panic!("{smooth}: {e}"));
    }
    all_ok(&rig.doc);

    let (_, copy) = rig.doc.make_unique(second).unwrap();
    all_ok(&rig.doc);
    for (of, rail) in [(kept, rail), (beam, copy.features[&rail])] {
        assert_eq!(
            looks(&rig.doc, of),
            named(&[
                (format!("{rail}:top"), RED),
                (format!("{rail}:side1"), RED),
                (format!("{of}:top"), BLACK),
            ])
        );
        let attributes = rig.doc.body_attributes(body(of));
        assert_eq!(
            attributes.face_materials,
            named(&[(format!("{rail}:side1"), "steel")])
        );
        assert_eq!(attributes.print_bed_face, Some(format!("{rail}:bottom")));
        assert_eq!(
            attributes.print_appearance.unwrap().faces,
            BTreeSet::from([format!("{rail}:side2"), format!("{of}:side2")])
        );
    }

    rig.doc.undo().unwrap();
    assert!(looks(&rig.doc, beam).contains_key(&format!("{rail}:top")));
}

#[test]
fn names_follow_the_placement_their_face_came_through() {
    let mut rig = rig();
    let rail = rig.rail.1;
    // The rail derived from both placements, and a beam with both copies.
    let derived = rig.places.map(|sub| {
        let of = body(rail);
        let link = json!({"source": path(&[sub, rig.rail.0])});
        add(
            &mut rig.doc,
            json!({"type": "derive", "bodies": [of], "links": {of.to_string(): link}}),
        )
    });
    let beam = add(&mut rig.doc, new_box([500.0, 0.0], [400.0, 40.0, 40.0]));
    add(
        &mut rig.doc,
        json!({"type": "combine", "target": body(beam), "tools": derived.map(body),
               "operation": "join", "keep_tools": true}),
    );
    let face =
        |derive: FeatureUid, rail: FeatureUid, role: &str| format!("{derive}:inst1({rail}:{role})");
    // On each derived body, and one fillet of both on the beam.
    let fillet = |of: FeatureUid, edges: Vec<String>| json!({"type": "fillet", "body": body(of), "edges": edges, "radius": 2});
    let [from_first, from_second] = derived.map(|d| edge(|role| face(d, rail, role)));
    let own = [
        add(&mut rig.doc, fillet(derived[0], vec![from_first.clone()])),
        add(&mut rig.doc, fillet(derived[1], vec![from_second.clone()])),
    ];
    let both = vec![from_first.clone(), from_second];
    let both = add(&mut rig.doc, fillet(beam, both));
    for derive in derived {
        let bottom = face(derive, rail, "bottom");
        paint(&mut rig.doc, derive, &bottom, RED);
        paint(&mut rig.doc, beam, &bottom, BLACK);
    }
    all_ok(&rig.doc);

    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    all_ok(&rig.doc);
    let copied = copy.features[&rail];
    let followed = edge(|role| face(derived[1], copied, role));
    assert_eq!(
        edges(&rig.doc, own[0]),
        BTreeSet::from([from_first.clone()])
    );
    assert_eq!(edges(&rig.doc, own[1]), BTreeSet::from([followed.clone()]));
    assert_eq!(
        edges(&rig.doc, both),
        BTreeSet::from([from_first, followed])
    );
    let stays = face(derived[0], rail, "bottom");
    let follows = face(derived[1], copied, "bottom");
    assert_eq!(looks(&rig.doc, derived[0]), named(&[(stays.clone(), RED)]));
    assert_eq!(
        looks(&rig.doc, derived[1]),
        named(&[(follows.clone(), RED)])
    );
    assert_eq!(
        looks(&rig.doc, beam),
        named(&[(stays, BLACK), (follows, BLACK)])
    );
}

/// A beam of the root joined with a post seen through one occurrence, and a
/// joint of the beam with the same post where another one places it
/// (mitcad#6651). With the first made unique, the beam's faces from the post
/// are the copy's, and the joint's other part is the original, placed once
/// now: the joint builds.
#[test]
fn a_joint_s_other_part_is_the_one_its_path_leads_to() {
    let wood = json!({"type": "wood_joint", "kind": "dado", "depth": 6});
    let tenon = json!({"type": "mortise_tenon", "width": 40, "thickness": 8, "length": 25});
    for (joint, other, other_at, end) in [
        (wood, "other", "other_occurrence", 6.0),
        (tenon, "mortise_body", "mortise_occurrence", 25.0),
    ] {
        // From the beam's own end face, or as the joined post names it; the
        // beam a body of the root, or of a component of its own.
        for (brought, inside) in [(false, false), (true, false), (true, true)] {
            let mut doc = Document::new(MockKernel::default());
            doc.kernel().box_faces.set(true);
            doc.kernel().box_face_outlines.set(true);
            let made = new_box([0.0, -10.0], [40.0, 40.0, 100.0]);
            let root = ComponentUid::ROOT;
            let (kept, post) = part(&mut doc, root, "Post", Transform::IDENTITY, made);
            let joined = doc
                .copy_occurrence(kept, Some(shift(-140.0, 0.0, 0.0)))
                .unwrap();
            let made = new_box([-100.0, 0.0], [100.0, 20.0, 60.0]);
            let (beam_at, beam) = if inside {
                let (at, beam) = part(&mut doc, root, "Beam", Transform::IDENTITY, made);
                let component = placed(&doc, at);
                doc.activate_component(component).unwrap();
                (path(&[at]), beam)
            } else {
                (String::new(), add(&mut doc, made))
            };
            let tool = body(post);
            let link = json!({"source": path(&[joined]), "target": beam_at});
            add(
                &mut doc,
                json!({"type": "combine", "target": body(beam), "tools": [tool],
                       "operation": "join", "keep_tools": true,
                       "tool_links": {tool.to_string(): link}}),
            );
            doc.activate_component(root).unwrap();
            all_ok(&doc);
            let face = |post: FeatureUid| format!("{}:side1", if brought { post } else { beam });
            let mut joint = joint.clone();
            joint["body"] = json!(body(beam));
            joint["face"] = json!(face(post));
            joint[other] = json!(body(post));
            joint[other_at] = json!(path(&[kept]));
            if inside {
                joint["body_occurrence"] = json!(beam_at);
            }
            let joint = add(&mut doc, joint);
            let Some(FeatureStatus::Failed(error)) = doc.status(joint) else {
                panic!("the post is placed twice: {:?}", doc.status(joint));
            };
            let error = error.agent_text();
            assert!(error.contains("placed more than once"), "{error}");
            let was = stored(&doc, joint);

            let (_, copy) = doc.make_unique(joined).unwrap();
            all_ok(&doc);
            let copied = copy.features[&post];
            let mut wanted = was.clone();
            wanted["face"] = json!(face(copied));
            assert_eq!(stored(&doc, joint), wanted);
            // The beam's end grew into the original, which is cut; the copy
            // is whole.
            let shape = |of: FeatureUid| doc.body_shape(body(of)).unwrap();
            let grown = shape(beam).bounds.unwrap().max[0];
            assert!((grown - end).abs() < 1e-9, "{grown}");
            let histories = [post, copied].map(|of| shape(of).history.clone());
            assert!(histories[0].contains("cut("), "{histories:?}");
            assert!(!histories[1].contains("cut("), "{histories:?}");

            doc.undo().unwrap();
            assert_eq!(stored(&doc, joint), was);
        }
    }
}
