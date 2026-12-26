// SPDX-License-Identifier: MIT
//! Image references, the direction of gravity, mass overrides and View ›
//! Show per occurrence (also in a Display State) follow Make Unique,
//! Reparent Occurrence and Move Features into a Component (mitcad#6507),
//! with the mock kernel. A sub-assembly of a post and a rail is placed
//! twice, the second time turned a quarter, and each store has an item
//! through each placement: what goes elsewhere is followed and shows what
//! it showed, and the items through the other placement stay as they are.
//! They follow Save Component as Design with Replace and Discard History
//! with Flatten too (mitcad#6508), both placements' at once.
//! (The CAM: `cam/src/placed_picks_6507_tests.rs`; joints' values:
//! `joints/src/unique_flexible_6507_tests.rs`.)

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Plane;
use mitcad_model::test_support::def;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentCopy, Document, MassTarget};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn body(feature: FeatureUid) -> BodyUid {
    BodyUid::new(feature, 0)
}

/// The face `role` of a box, on its own body.
fn face(of: FeatureUid, role: &str) -> Value {
    json!({"body": body(of), "face": format!("{of}:{role}")})
}

/// A quarter turn about Z, then a move.
fn turned(translation: [f64; 3]) -> Transform {
    Transform {
        linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        translation,
    }
}

/// A 24-bit BMP file of 4 x 2 grey pixels, base64.
fn bmp_data() -> String {
    let (width, height, pixels) = (4u32, 2u32, 24u32);
    let mut bytes = b"BM".to_vec();
    bytes.extend_from_slice(&(54 + pixels).to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 24, 0]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&pixels.to_le_bytes());
    bytes.extend_from_slice(&4000u32.to_le_bytes());
    bytes.extend_from_slice(&4000u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 8]);
    bytes.resize(bytes.len() + pixels as usize, 0x80);
    mitcad_model::internal::base64::encode(&bytes)
}

/// `value` with every feature and occurrence the copy has renamed to its
/// copy.
fn renamed(value: &Value, copy: &ComponentCopy) -> Value {
    let features = copy.features.iter();
    let names: BTreeMap<String, String> = features
        .map(|(of, to)| (of.to_string(), to.to_string()))
        .chain(
            copy.occurrences
                .iter()
                .map(|(of, to)| (of.to_string(), to.to_string())),
        )
        .collect();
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

/// The four corners of an image.
fn corners(image: &Value) -> Vec<[f64; 3]> {
    list(&image["corners"])
        .iter()
        .map(|p| std::array::from_fn(|i| p[i].as_f64().unwrap()))
        .collect()
}

/// The direction the geometry that gravity was taken from has now.
fn direction(gravity: &Value) -> [f64; 3] {
    let now = &gravity["source_direction"];
    std::array::from_fn(|i| now[i].as_f64().unwrap_or_else(|| panic!("{gravity}")))
}

#[track_caller]
fn same_places(now: &[[f64; 3]], was: &[[f64; 3]]) {
    let near = |(a, b): (&[f64; 3], &[f64; 3])| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
    assert!(
        now.len() == was.len() && now.iter().zip(was).all(near),
        "{now:?} are not {was:?}"
    );
}

/// A post and a rail in `Sub`, placed at the origin and, turned a quarter,
/// 1000 along y.
struct Rig {
    doc: Doc,
    places: [OccurrenceUid; 2],
    post: (OccurrenceUid, FeatureUid),
    rail: (OccurrenceUid, FeatureUid),
}

/// The images' corners and the direction of gravity's source.
type Shown = (Vec<Vec<[f64; 3]>>, [f64; 3]);

/// What a body weighs where a path from the root has it.
type Weighed = (BodyUid, Vec<OccurrenceUid>);

impl Rig {
    fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().box_faces.set(true);
        doc.kernel().box_face_outlines.set(true);
        let (sub, first) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let mut part = |name: &str, x: f64, size: [f64; 3]| {
            doc.activate_component(sub).unwrap();
            let placed = Transform::translation([x, 0.0, 0.0]);
            let (_, occurrence) = doc.create_component(Some(name), placed, true).unwrap();
            let made = json!({"type": "box", "plane": "xy", "corner": [0, 0],
                              "length": size[0], "width": size[1], "height": size[2],
                              "operation": "new_body"});
            let feature = doc.add_feature(&def(made), None).unwrap().uid;
            (occurrence, feature)
        };
        let post = part("Post", 100.0, [40.0, 40.0, 500.0]);
        let rail = part("Rail", 140.0, [420.0, 30.0, 30.0]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let second = doc
            .copy_occurrence(first, Some(turned([0.0, 1000.0, 0.0])))
            .unwrap();
        Self {
            doc,
            places: [first, second],
            post,
            rail,
        }
    }

    /// The rig with an item of each store through each placement, the
    /// direction of gravity taken through the second.
    fn with_stores() -> Self {
        let mut rig = Self::new();
        let post = rig.post.1;
        for placement in [1, 0] {
            let [on_post, on_rail] = rig.seen(placement);
            run(
                &mut rig.doc,
                json!({"cmd": "insert_image_reference", "data": bmp_data(),
                       "plane": face(post, "top"), "occurrence": on_post,
                       "center": [5, 5], "width": 4}),
            );
            run(
                &mut rig.doc,
                json!({"cmd": "override_mass_properties", "body": body(post),
                       "occurrence": on_post, "mass": 2 + placement, "center": [20, 20, 200]}),
            );
            run(
                &mut rig.doc,
                json!({"cmd": "override_mass_properties", "occurrence": on_rail,
                       "mass": 4 + placement}),
            );
        }
        let [on_post, on_rail] = rig.seen(1);
        run(
            &mut rig.doc,
            json!({"cmd": "gravity.set", "geometry": face(post, "side1"),
                   "occurrence": on_post}),
        );
        // Hidden through the second placement alone, then through both
        // with a Display State of it.
        run(
            &mut rig.doc,
            json!({"cmd": "set_view_show", "planes": false, "occurrence": on_rail}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "add_display_state", "name": "Bare"}),
        );
        let [_, on_first_rail] = rig.seen(0);
        run(
            &mut rig.doc,
            json!({"cmd": "set_view_show", "axes": false, "occurrence": on_first_rail}),
        );
        rig
    }

    /// Where the post and the rail are seen through a placement.
    fn seen(&self, placement: usize) -> [String; 2] {
        let sub = self.places[placement];
        [self.post.0, self.rail.0].map(|part| format!("{sub}/{part}"))
    }

    /// The post's and the rail's bodies through a placement.
    fn weighed(&self, placement: usize) -> [Weighed; 2] {
        [self.post, self.rail].map(|(at, of)| (body(of), vec![self.places[placement], at]))
    }

    /// What each store keeps, item by item, in the order of their texts.
    fn stores(&self) -> BTreeMap<&'static str, Vec<Value>> {
        let file: Value = serde_json::from_str(&self.doc.to_json()).unwrap();
        let hidden = |display: &Value| -> Vec<Value> {
            let scoped = display["scoped"].as_object();
            scoped
                .unwrap_or_else(|| panic!("{display}"))
                .iter()
                .map(|(at, kinds)| json!([at, kinds]))
                .collect()
        };
        let mut stores = BTreeMap::from([
            ("images", list(&file["image_references"]).to_vec()),
            ("gravity", vec![file["gravity"].clone()]),
            ("mass overrides", list(&file["mass_overrides"]).to_vec()),
            ("View › Show", hidden(&file["display"])),
            ("a Display State", hidden(&file["display_states"][0])),
        ]);
        for items in stores.values_mut() {
            items.sort_by_key(Value::to_string);
        }
        stores
    }

    /// The images' corners and the direction of gravity's source now.
    fn shown(&self) -> Shown {
        let images = query(&self.doc, json!({"query": "image_references"}));
        for image in list(&images) {
            assert_eq!(image["error"], Value::Null, "{image}");
        }
        let gravity = query(&self.doc, json!({"query": "gravity"}));
        (
            list(&images).iter().map(corners).collect(),
            direction(&gravity),
        )
    }

    /// The overridden mass of each body at its path.
    fn masses(&self, at: &[Weighed]) -> Vec<f64> {
        at.iter()
            .map(|(body, path)| {
                let applied = self.doc.applied_mass_override(*body, path, 0);
                applied
                    .unwrap_or_else(|| panic!("{body} at {path:?}"))
                    .value
                    .mass
            })
            .collect()
    }

    /// Asserts that the stores keep what `was` with `change` made to the
    /// items that name a path starting with `lead`.
    #[track_caller]
    fn assert_followed(
        &self,
        was: &BTreeMap<&'static str, Vec<Value>>,
        lead: &str,
        change: &dyn Fn(&Value) -> Value,
    ) {
        let now = self.stores();
        let through = format!("\"{lead}");
        for (store, was) in was {
            let mut wanted: Vec<Value> = was
                .iter()
                .map(|item| {
                    if item.to_string().contains(&through) {
                        change(item)
                    } else {
                        item.clone()
                    }
                })
                .collect();
            wanted.sort_by_key(Value::to_string);
            assert_eq!(now[store], wanted, "{store}");
        }
    }
}

#[track_caller]
fn same_shown(now: &Shown, was: &Shown) {
    assert_eq!(now.0.len(), was.0.len());
    for (now, was) in now.0.iter().zip(&was.0) {
        same_places(now, was);
    }
    same_places(&[now.1], &[was.1]);
}

/// The rig's items are what the tests need: two images apart, gravity along
/// the turned post's face.
#[track_caller]
fn check_rig(rig: &Rig) {
    let (images, gravity) = rig.shown();
    assert_eq!(images.len(), 2);
    assert!(images.iter().all(|c| c.len() == 4), "{images:?}");
    assert!(images[0][0][1] > 900.0, "through the second placement");
    assert!(images[1][0][1] < 100.0, "through the first");
    // Against the face's normal, which is y there.
    same_places(&[gravity], &[[0.0, -1.0, 0.0]]);
    assert_eq!(rig.masses(&rig.weighed(1)), [3.0, 5.0]);
    assert_eq!(rig.masses(&rig.weighed(0)), [2.0, 4.0]);
}

#[test]
fn what_is_picked_in_a_placement_follows_it_when_it_is_made_unique() {
    for unique in [0, 1] {
        let mut rig = Rig::with_stores();
        check_rig(&rig);
        let (was, shown) = (rig.stores(), rig.shown());
        let steps = rig.doc.undo_depth();
        let sub = rig.places[unique];
        let (_, copy) = rig.doc.make_unique(sub).unwrap();
        assert_eq!(rig.doc.undo_depth(), steps + 1);
        rig.assert_followed(&was, &format!("{sub}/"), &|item| {
            let followed = renamed(item, &copy);
            assert_ne!(followed, *item, "the item names the occurrence");
            followed
        });
        same_shown(&rig.shown(), &shown);
        for placement in [0, 1] {
            let mut at = rig.weighed(placement);
            if placement == unique {
                for (body, path) in &mut at {
                    *body = BodyUid::new(copy.features[&body.feature], body.index);
                    path[1] = copy.occurrences[&path[1]];
                }
            }
            let mass = 2.0 + placement as f64;
            assert_eq!(rig.masses(&at), [mass, mass + 2.0]);
        }

        rig.doc.undo().unwrap();
        assert_eq!(rig.stores(), was);
        check_rig(&rig);
    }
}

/// An override of a component and one of a body hold at every placement:
/// the copy weighs what the original did, and each has its own from there.
#[test]
fn overrides_of_a_component_and_of_a_body_hold_for_the_copy() {
    let mut rig = Rig::new();
    let (post, rail) = (body(rig.post.1), body(rig.rail.1));
    let rail_component = rig.doc.body_component(rail).unwrap();
    run(
        &mut rig.doc,
        json!({"cmd": "override_mass_properties", "body": post, "mass": 2}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "override_mass_properties", "component": rail_component, "mass": 3}),
    );
    assert_eq!(rig.masses(&rig.weighed(1)), [2.0, 3.0]);

    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    let new_post = body(copy.features[&rig.post.1]);
    let new_rail = body(copy.features[&rig.rail.1]);
    let [post_at, rail_at] =
        [rig.post.0, rig.rail.0].map(|part| vec![rig.places[1], copy.occurrences[&part]]);
    assert_eq!(
        rig.masses(&[(new_post, post_at), (new_rail, rail_at)]),
        [2.0, 3.0]
    );
    assert_eq!(rig.masses(&rig.weighed(0)), [2.0, 3.0]);
    let copied = rig.doc.body_component(new_rail).unwrap();
    let targets: Vec<&MassTarget> = rig.doc.mass_overrides().keys().collect();
    assert_eq!(targets.len(), 4, "{targets:?}");
    for wanted in [
        MassTarget::Body(post),
        MassTarget::Body(new_post),
        MassTarget::Component(rail_component),
        MassTarget::Component(copied),
    ] {
        assert!(targets.contains(&&wanted), "{wanted:?} in {targets:?}");
    }
}

/// The second placement goes into another component, where it is in the
/// design; the answer names what was rewritten.
#[test]
fn what_is_picked_in_a_placement_follows_it_into_another_component() {
    let mut rig = Rig::with_stores();
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (_, cell) = rig
        .doc
        .create_component(Some("Cell"), above, false)
        .unwrap();
    check_rig(&rig);
    let (was, shown) = (rig.stores(), rig.shown());
    let sub = rig.places[1];
    let result = run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": sub.to_string(),
               "parent": cell.to_string()}),
    );
    let updated = list(&result["updated"]);
    for name in ["Image1", "Gravity", "Mass overrides", "View › Show"] {
        assert!(updated.contains(&json!(name)), "{name} in {result}");
    }
    assert!(!updated.contains(&json!("Image2")), "{result}");
    let (old, new) = (format!("\"{sub}/"), format!("\"{cell}/{sub}/"));
    rig.assert_followed(&was, &format!("{sub}/"), &|item| {
        serde_json::from_str(&item.to_string().replace(&old, &new)).unwrap()
    });
    same_shown(&rig.shown(), &shown);
    let through_cell = rig.weighed(1).map(|(body, mut path)| {
        path.insert(0, cell);
        (body, path)
    });
    assert_eq!(rig.masses(&through_cell), [3.0, 5.0]);
    assert_eq!(rig.masses(&rig.weighed(0)), [2.0, 4.0]);

    rig.doc.undo().unwrap();
    assert_eq!(rig.stores(), was);
}

/// The post's features go into a new component placed in the post: what is
/// picked on it is picked through the new occurrence, at both placements.
#[test]
fn what_is_picked_on_features_follows_them_into_a_new_component() {
    let mut rig = Rig::with_stores();
    let (was, shown) = (rig.stores(), rig.shown());
    let post = rig.post;
    let component = rig.doc.body_component(body(post.1)).unwrap();
    run(
        &mut rig.doc,
        json!({"cmd": "move_to_component", "component": component}),
    );
    let into = rig.doc.body_component(body(post.1)).unwrap();
    assert_ne!(into, component, "the post is in the new component");
    let placed = &rig.doc.assembly().occurrences;
    let new = placed.iter().find(|o| o.component == into).unwrap().uid;
    let (old, through) = (format!("/{}\"", post.0), format!("/{}/{new}\"", post.0));
    rig.assert_followed(&was, "", &|item| {
        serde_json::from_str(&item.to_string().replace(&old, &through)).unwrap()
    });
    same_shown(&rig.shown(), &shown);
    for placement in [0, 1] {
        let [(body, mut path), on_rail] = rig.weighed(placement);
        path.push(new);
        let mass = 2.0 + placement as f64;
        assert_eq!(rig.masses(&[(body, path), on_rail]), [mass, mass + 2.0]);
    }
    rig.doc.undo().unwrap();
    assert_eq!(rig.stores(), was);
}

/// A block's features go into an existing component placed elsewhere and
/// turned a quarter. The block is built in other coordinates there: the
/// image on it, gravity from its face and its measured center and inertia
/// are where they were in the design.
#[test]
fn what_is_picked_on_features_stays_in_place_in_a_turned_destination() {
    let mut doc = Document::new(MockKernel::default());
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (arm_component, arm) = doc.create_component(Some("Arm"), above, true).unwrap();
    run(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (bin_component, bin) = doc
        .create_component(Some("Bin"), turned([100.0, 0.0, 0.0]), false)
        .unwrap();
    let block: BodyUid = "F2.b0".parse().unwrap();
    let top = json!({"body": block, "face": format!("F2:end({R})")});
    let inertia = json!({"ixx": 10, "iyy": 20, "izz": 25, "ixy": 1});
    run(
        &mut doc,
        json!({"cmd": "insert_image_reference", "data": bmp_data(), "plane": top,
               "occurrence": arm, "center": [10, 10], "width": 10}),
    );
    run(
        &mut doc,
        json!({"cmd": "gravity.set", "geometry": top, "occurrence": arm.to_string()}),
    );
    for at in [None, Some(arm)] {
        let mut set = json!({"cmd": "override_mass_properties", "body": block, "mass": 2,
                             "center": [5, 2, 3], "inertia": inertia});
        if let Some(at) = at {
            set["occurrence"] = json!(at);
        }
        run(&mut doc, set);
    }
    let image = |doc: &Doc| query(doc, json!({"query": "image_references"}))[0].clone();
    let gravity = |doc: &Doc| query(doc, json!({"query": "gravity"}));
    let measured = |doc: &Doc, at: OccurrenceUid| {
        [MassTarget::Body(block), MassTarget::BodyAt(block, vec![at])].map(|target| {
            let kept = doc.mass_override(&target);
            let kept = kept.unwrap_or_else(|| panic!("{target:?}"));
            let center = doc.path_transform(&[at]).apply_point(kept.center.unwrap());
            (center, kept.inertia.unwrap())
        })
    };
    let placed = corners(&image(&doc));
    assert_eq!(placed.len(), 4);
    let before = measured(&doc, arm);
    same_places(&[before[0].0], &[[5.0, 2.0, 53.0]]);
    let along = direction(&gravity(&doc));

    run(
        &mut doc,
        json!({"cmd": "move_to_component", "component": arm_component,
               "features": ["F1", "F2"], "source_occurrence": arm,
               "destination": {"kind": "existing", "component": bin_component, "occurrence": bin}}),
    );
    let moved = image(&doc);
    assert_eq!(moved["occurrence"], json!(bin), "{moved}");
    same_places(&corners(&moved), &placed);
    let source = gravity(&doc);
    assert_eq!(source["source"]["occurrence"], json!(bin), "{source}");
    same_places(&[direction(&source)], &[along]);
    assert_eq!(doc.mass_overrides().len(), 2);
    for ((center, inertia), (was, was_inertia)) in measured(&doc, bin).iter().zip(&before) {
        same_places(&[*center], &[*was]);
        // The design's x is the Bin's -y, its y the Bin's x.
        let wanted = [
            [was_inertia[1][1], -was_inertia[1][0], 0.0],
            [-was_inertia[0][1], was_inertia[0][0], 0.0],
            [0.0, 0.0, was_inertia[2][2]],
        ];
        same_places(inertia, &wanted);
    }

    doc.undo().unwrap();
    let undone = image(&doc);
    assert_eq!(undone["occurrence"], json!(arm), "{undone}");
    same_places(&corners(&undone), &placed);
    assert_eq!(measured(&doc, arm), before);
}

// The same stores through renames (mitcad#6508): Save Component as Design
// with Replace, and Discard History with Flatten.

/// The names faces of the replaced sub-assembly have on the link's bodies:
/// the post's top and its side toward the rail.
#[derive(Debug, Clone, PartialEq)]
struct LinkedFaces {
    top: String,
    side: String,
}

impl Rig {
    /// Saves the sub-assembly as a design of its own and replaces it with a
    /// link to that; its base feature.
    fn replace(&mut self, dir: &Path) -> FeatureUid {
        let saved = run(
            &mut self.doc,
            json!({"cmd": "save_component_as_design", "component": "Sub",
                   "path": dir.join("Sub.mitcad"), "base": dir, "replace": true}),
        );
        assert_eq!(saved["replaced"], true, "{saved}");
        let sub = self.doc.assembly().occurrence(self.places[0]).unwrap();
        let sub = self.doc.assembly().component(sub.component).unwrap();
        sub.link.as_ref().unwrap().feature
    }

    fn file(&self) -> Value {
        serde_json::from_str(&self.doc.to_json()).unwrap()
    }

    /// The faces the first image and gravity name.
    fn linked_faces(&self) -> LinkedFaces {
        let file = self.file();
        let name = |face: &Value| face.as_str().unwrap_or_else(|| panic!("{file}")).to_owned();
        LinkedFaces {
            top: name(&file["image_references"][0]["plane"]["face"]),
            side: name(&file["gravity"]["source"]["geometry"]["face"]),
        }
    }

    /// The mock kernel reads a stored body back without the planes of its
    /// faces: where they are in the sub-assembly.
    fn know_planes(&self, faces: &LinkedFaces) {
        let kernel = self.doc.kernel();
        kernel.measures_selections.set(true);
        for (face, origin, normal) in [
            (&faces.top, [120.0, 20.0, 500.0], [0.0, 0.0, 1.0]),
            (&faces.side, [140.0, 20.0, 250.0], [1.0, 0.0, 0.0]),
        ] {
            let mut planes = kernel.side_planes.borrow_mut();
            planes.insert(face.clone(), Plane { origin, normal });
            let surface = SurfaceGeometry::Plane { origin, normal };
            kernel.surfaces.borrow_mut().insert(face.clone(), surface);
        }
    }

    /// Asserts that each override of a part at a placement is on the body
    /// the part gave the sub-assembly, the post's center where it was;
    /// `post` is that body of the post.
    #[track_caller]
    fn assert_masses_taken_in(&self, post: BodyUid) {
        let sub = self.doc.assembly().occurrence(self.places[0]).unwrap();
        let bodies = self.doc.component_bodies(sub.component);
        assert_eq!(bodies.len(), 2, "{bodies:?}");
        let rail = *bodies.iter().find(|b| **b != post).unwrap();
        for (placement, at) in self.places.iter().enumerate() {
            let mass = 2.0 + placement as f64;
            let weighed = [(post, vec![*at]), (rail, vec![*at])];
            assert_eq!(self.masses(&weighed), [mass, mass + 2.0]);
            let target = MassTarget::BodyAt(post, vec![*at]);
            let kept = self.doc.mass_override(&target).unwrap();
            let center = self.doc.path_transform(&[*at]);
            let center = center.apply_point(kept.center.unwrap());
            // 120, 20, 200 in the sub-assembly.
            let wanted = [[120.0, 20.0, 200.0], [-20.0, 1120.0, 200.0]][placement];
            same_places(&[center], &[wanted]);
        }
        assert_eq!(self.doc.mass_overrides().len(), 4);
    }
}

/// The sub-assembly replaced with a link: the images on the post, gravity
/// from its side and the measured masses are at the link's bodies, where
/// they were in the design, and so is an image on an origin plane of a part
/// that goes.
#[test]
fn what_is_picked_in_a_component_follows_it_into_its_own_design() {
    let dir = unique_temp_dir("6508-replace");
    // The faces' names on the link's bodies, from the same design.
    let faces = {
        let mut rig = Rig::with_stores();
        let base = rig.replace(&dir);
        let faces = rig.linked_faces();
        assert!(
            faces.top.starts_with(&format!("{base}:import(")),
            "{faces:?}"
        );
        assert!(
            faces.side.starts_with(&format!("{base}:import(")),
            "{faces:?}"
        );
        faces
    };

    let mut rig = Rig::with_stores();
    let [_, on_rail] = rig.seen(1);
    run(
        &mut rig.doc,
        json!({"cmd": "insert_image_reference", "data": bmp_data(), "plane": "xy",
               "occurrence": on_rail, "center": [7, 3], "width": 4}),
    );
    rig.know_planes(&faces);
    let (was, shown) = (rig.stores(), rig.shown());
    assert_eq!(shown.0.len(), 3);
    let base = rig.replace(&dir);
    assert_eq!(rig.linked_faces(), faces);
    let file = rig.file();
    let images = list(&file["image_references"]);
    let post: BodyUid = serde_json::from_value(images[0]["plane"]["body"].clone()).unwrap();
    assert_eq!(post.feature, base);
    assert_eq!(images[1]["plane"], images[0]["plane"]);
    let [first, second] = rig.places;
    let at: Vec<&Value> = images.iter().map(|image| &image["occurrence"]).collect();
    assert_eq!(json!(at), json!([second, first, second]));
    let source = &file["gravity"]["source"];
    assert_eq!(source["occurrence"], json!(second), "{source}");
    assert_eq!(source["geometry"]["body"], json!(post), "{source}");
    same_shown(&rig.shown(), &shown);
    rig.assert_masses_taken_in(post);
    // The planes and axes hidden in the rail are not there any more, and
    // the link's are not hidden for them.
    assert_eq!(file["display"].get("scoped"), None, "{}", file["display"]);
    let state = &file["display_states"][0];
    assert_eq!(state.get("scoped"), None, "{state}");

    rig.doc.undo().unwrap();
    assert_eq!(rig.stores(), was);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The post is also placed beside the sub-assembly: what is picked on it
/// there stays on it, and its own measured mass holds for it and for the
/// link's body, in the link's coordinates.
#[test]
fn what_is_picked_on_a_part_placed_elsewhere_too_stays_there() {
    let dir = unique_temp_dir("6508-elsewhere");
    let mut rig = Rig::new();
    let post = rig.post.1;
    let beside = Transform::translation([0.0, -500.0, 0.0]);
    let alone = rig.doc.copy_occurrence(rig.post.0, Some(beside)).unwrap();
    let [on_post, _] = rig.seen(0);
    for at in [alone.to_string(), on_post] {
        run(
            &mut rig.doc,
            json!({"cmd": "insert_image_reference", "data": bmp_data(),
                   "plane": face(post, "top"), "occurrence": at, "width": 4}),
        );
    }
    run(
        &mut rig.doc,
        json!({"cmd": "gravity.set", "geometry": face(post, "side1"),
               "occurrence": alone.to_string()}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "override_mass_properties", "body": body(post), "mass": 9,
               "center": [20, 20, 200]}),
    );
    let was = rig.file();
    let base = rig.replace(&dir);
    let now = rig.file();
    assert_eq!(now["image_references"][0], was["image_references"][0]);
    assert_eq!(now["gravity"], was["gravity"]);
    let linked = &now["image_references"][1];
    assert_eq!(linked["occurrence"], json!(rig.places[0]), "{linked}");
    let linked: BodyUid = serde_json::from_value(linked["plane"]["body"].clone()).unwrap();
    assert_eq!(linked.feature, base);
    let center = |of: BodyUid| {
        let kept = rig.doc.mass_override(&MassTarget::Body(of));
        let kept = kept.unwrap_or_else(|| panic!("{of}"));
        assert_eq!(kept.mass, 9.0);
        kept.center.unwrap()
    };
    same_places(
        &[center(body(post)), center(linked)],
        &[[20.0, 20.0, 200.0], [120.0, 20.0, 200.0]],
    );
    assert_eq!(rig.doc.mass_overrides().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mass measured for a part's component is that of the body each
/// placement of the part gave the link: over one of its body at a placement,
/// under one of its occurrence, as it was. The rail placed beside the
/// sub-assembly too keeps its own.
#[test]
fn a_mass_measured_for_a_component_is_that_of_the_link_s_body() {
    let dir = unique_temp_dir("6508-component-mass");
    let mut rig = Rig::new();
    let beside = Transform::translation([0.0, -500.0, 0.0]);
    let alone = rig.doc.copy_occurrence(rig.rail.0, Some(beside)).unwrap();
    let part = |at: OccurrenceUid| rig.doc.assembly().occurrence(at).unwrap().component;
    let [post, rail] = [part(rig.post.0), part(rig.rail.0)];
    let [_, on_first_rail] = rig.seen(0);
    let [on_second_post, _] = rig.seen(1);
    for set in [
        json!({"component": post, "mass": 3}),
        json!({"occurrence": on_second_post, "mass": 6}),
        json!({"component": rail, "mass": 7, "center": [10, 10, 10]}),
        json!({"body": body(rig.rail.1), "occurrence": on_first_rail, "mass": 1}),
    ] {
        let mut command = json!({"cmd": "override_mass_properties"});
        let fields = command.as_object_mut().unwrap();
        fields.extend(set.as_object().unwrap().clone());
        run(&mut rig.doc, command);
    }
    assert_eq!(rig.masses(&rig.weighed(0)), [3.0, 7.0]);
    assert_eq!(rig.masses(&rig.weighed(1)), [6.0, 7.0]);

    rig.replace(&dir);
    let sub = rig.doc.assembly().occurrence(rig.places[0]).unwrap();
    let bodies = rig.doc.component_bodies(sub.component);
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    // The rail's center, 140 along x in the sub-assembly.
    let center = |of: BodyUid| {
        let kept = rig.doc.mass_override(&MassTarget::Body(of));
        kept.unwrap_or_else(|| panic!("{of}")).center
    };
    let is_rail = |of: &BodyUid| center(*of).is_some();
    let rail_body = *bodies.iter().find(|b| is_rail(b)).unwrap();
    let post_body = *bodies.iter().find(|b| !is_rail(b)).unwrap();
    same_places(&[center(rail_body).unwrap()], &[[150.0, 10.0, 10.0]]);
    for (at, masses) in rig.places.into_iter().zip([[3.0, 7.0], [6.0, 7.0]]) {
        let weighed = [(post_body, vec![at]), (rail_body, vec![at])];
        assert_eq!(rig.masses(&weighed), masses);
    }
    let alone = (body(rig.rail.1), vec![alone]);
    assert_eq!(rig.masses(&[alone]), [7.0]);
    assert_eq!(rig.doc.mass_overrides().len(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Discard History with Flatten of the sub-assembly: its new bodies are
/// named at its placements, with the masses measured for the parts.
#[test]
fn what_is_picked_in_a_component_follows_its_flattened_bodies() {
    let mut rig = Rig::with_stores();
    let was = rig.stores();
    run(
        &mut rig.doc,
        json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
    );
    let file = rig.file();
    let images = list(&file["image_references"]);
    let post: BodyUid = serde_json::from_value(images[0]["plane"]["body"].clone()).unwrap();
    assert_ne!(post, body(rig.post.1));
    let [first, second] = rig.places;
    for (image, at) in images.iter().zip([second, first]) {
        assert_eq!(image["occurrence"], json!(at), "{image}");
        assert_eq!(image["plane"], images[0]["plane"]);
    }
    let source = &file["gravity"]["source"];
    assert_eq!(source["occurrence"], json!(second), "{source}");
    assert_eq!(source["geometry"]["body"], json!(post), "{source}");
    rig.assert_masses_taken_in(post);

    rig.doc.undo().unwrap();
    assert_eq!(rig.stores(), was);
}
