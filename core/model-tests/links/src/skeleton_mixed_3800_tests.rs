// SPDX-License-Identifier: MIT
//! Skeleton designs with bodies linked whole (mitcad#3800, GitHub #1313),
//! with the mock kernel.
//!
//! - A skeleton of two named surfaces extruded from the lines of one
//!   sketch on XZ (the sketch used by both and so hidden), in the
//!   design's root and in its one component as a new design has it: the linked
//!   component's bodies show the skeleton's names, follow its renames on
//!   Update Link while a name given here stays, and keep their ids when
//!   the skeleton loses the surface before them or gains one: the id of
//!   the second surface stays the second surface's, a gained one takes a
//!   new id and the id of the one that went is not given to another.
//! - A skeleton of two named sketches and a named offset plane linked
//!   before it had a surface, then read again after one was added, and
//!   the same skeleton with its surface inserted fresh, give the same
//!   linked features (names, kinds, light bulbs) and the same named body.
//!   A sketch on the linked plane follows the plane through Update Link
//!   and after saving and opening again; the linked features keep their
//!   uids. Such a link is not switched to chosen parts or to an envelope.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Datum;
use mitcad_model::assembly::{ExternalLink, LinkReferences};
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-6)
}

/// A line of `sketch` from `a` to `b`: its curve id.
fn line(doc: &mut Document<MockKernel>, sketch: FeatureUid, a: [f64; 2], b: [f64; 2]) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": a, "end": b}),
    );
    made["made"][0].as_str().unwrap().to_owned()
}

/// A surface extrusion named `name` of the curve `curve` of `sketch`,
/// `distance` long, its one body named `body`.
fn surface(
    doc: &mut Document<MockKernel>,
    name: &str,
    sketch: FeatureUid,
    curve: &str,
    distance: f64,
    body: &str,
) -> FeatureUid {
    let uid = uid_of(&command(
        doc,
        json!({"cmd": "add_feature", "name": name,
               "def": {"type": "extrude", "surface": true, "operation": "new_body",
                       "curves": {"sketch": sketch, "curves": [curve]},
                       "extent": {"type": "distance", "distance": distance}}}),
    ));
    doc.rename_body(BodyUid::new(uid, 0), body).unwrap();
    uid
}

fn write(dir: &Path, file: &str, doc: &Document<MockKernel>) {
    std::fs::write(dir.join(file), doc.to_json()).unwrap();
}

/// `file` in `dir` linked whole into the root of `doc` at `at`.
fn link(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    file: &str,
    at: Transform,
) -> (ComponentUid, OccurrenceUid) {
    let options = InsertOptions {
        base: Some(dir.to_path_buf()),
        transform: at,
        ..InsertOptions::default()
    };
    doc.insert_component(file, &options).unwrap()
}

fn link_of(doc: &Document<MockKernel>, component: ComponentUid) -> ExternalLink {
    doc.assembly()
        .component(component)
        .and_then(|c| c.link.clone())
        .expect("a linked component")
}

fn references(doc: &Document<MockKernel>, component: ComponentUid) -> LinkReferences {
    link_of(doc, component)
        .references
        .expect("linked with its sketches and construction geometry")
}

/// The names of the component's bodies, in their order.
fn names(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<String> {
    doc.component_bodies(component)
        .into_iter()
        .map(|b| doc.body_name(b))
        .collect()
}

fn body_named(doc: &Document<MockKernel>, component: ComponentUid, name: &str) -> BodyUid {
    doc.component_bodies(component)
        .into_iter()
        .find(|b| doc.body_name(*b) == name)
        .unwrap_or_else(|| panic!("no body {name}: {:?}", names(doc, component)))
}

/// The id in the skeleton of the body the linked body `body` comes from.
fn comes_from(doc: &Document<MockKernel>, body: BodyUid) -> String {
    let Some(FeatureDef::Base(base)) = doc.feature(body.feature).map(|f| &f.def) else {
        panic!("{body} is not a linked body");
    };
    base.body_numbered(body.index)
        .and_then(|b| b.source.as_ref())
        .map(|s| s.body.clone())
        .unwrap_or_else(|| panic!("{body} records nothing of where it comes from"))
}

fn all_built(doc: &Document<MockKernel>) {
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }
}

/// The reported skeleton: the sketch Curves on XZ with two lines, the
/// surfaces Top_Form (of the upper line) and Seam_Plane (of the lower
/// one), each 60 long; the skeleton and the two extrusions.
/// With `one_component`, in the one component of a new design
/// (mitcad#2429), else in the design's root.
fn surfaces(one_component: bool) -> (Document<MockKernel>, FeatureUid, FeatureUid) {
    let mut doc = if one_component {
        Document::new_design(MockKernel::default())
    } else {
        Document::new(MockKernel::default())
    };
    let sketch = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": "xz", "name": "Curves"}),
    ));
    let upper = line(&mut doc, sketch, [-40.0, 20.0], [40.0, 20.0]);
    let lower = line(&mut doc, sketch, [-40.0, 0.0], [40.0, 0.0]);
    let top = surface(
        &mut doc,
        "Top_Form_Feature",
        sketch,
        &upper,
        60.0,
        "Top_Form",
    );
    let seam = surface(
        &mut doc,
        "Seam_Plane_Feature",
        sketch,
        &lower,
        60.0,
        "Seam_Plane",
    );
    (doc, top, seam)
}

#[test]
fn linked_surfaces_keep_their_names_and_ids_when_the_skeleton_changes() {
    surfaces_follow("3800-names", false);
}

#[test]
fn linked_surfaces_of_a_one_component_skeleton_keep_their_names_and_ids() {
    // Linked as its one component (mitcad#2429): through the link of a
    // design with its components.
    surfaces_follow("3800-names-one", true);
}

fn surfaces_follow(name: &str, one_component: bool) {
    const FILE: &str = "names_skel.mitcad";
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let (mut skeleton, top, seam) = surfaces(one_component);
    let curves = skeleton.features().next().unwrap().uid;
    write(&dir, FILE, &skeleton);

    let mut part = Document::new(MockKernel::default());
    let (linked, _) = link(&mut part, &dir, FILE, Transform::IDENTITY);
    // The skeleton's names; its sketch, which its surfaces use, is
    // hidden there, so only the bodies come.
    assert_eq!(names(&part, linked), ["Top_Form", "Seam_Plane"]);
    assert!(link_of(&part, linked).references.is_none());
    let top_body = body_named(&part, linked, "Top_Form");
    let seam_body = body_named(&part, linked, "Seam_Plane");
    assert_eq!(
        comes_from(&part, seam_body),
        BodyUid::new(seam, 0).to_string()
    );

    // Renamed in the skeleton: followed on Update Link, except where a
    // name was given here.
    part.rename_body(seam_body, "Seam").unwrap();
    skeleton
        .rename_body(BodyUid::new(top, 0), "Top_Skin")
        .unwrap();
    skeleton
        .rename_body(BodyUid::new(seam, 0), "Seam_Surface")
        .unwrap();
    write(&dir, FILE, &skeleton);
    part.update_link(Some(linked), Some(&dir)).unwrap();
    assert_eq!(names(&part, linked), ["Top_Skin", "Seam"]);
    assert_eq!(part.component_bodies(linked), [top_body, seam_body]);

    // The surface before it removed: the seam keeps its id (and its name
    // given here); the id of the removed one is no body's.
    skeleton.delete_feature(top, false).unwrap();
    write(&dir, FILE, &skeleton);
    part.update_link(Some(linked), Some(&dir)).unwrap();
    assert_eq!(part.component_bodies(linked), [seam_body]);
    assert_eq!(part.body_name(seam_body), "Seam");
    assert_eq!(
        comes_from(&part, seam_body),
        BodyUid::new(seam, 0).to_string()
    );
    all_built(&part);

    // A surface gained (made before the seam in the timeline): a new id,
    // not the removed one's, the seam's unchanged.
    let upper = line(&mut skeleton, curves, [-40.0, 40.0], [40.0, 40.0]);
    skeleton.set_marker(1).unwrap();
    let roof = surface(&mut skeleton, "Roof_Feature", curves, &upper, 30.0, "Roof");
    skeleton.set_marker(skeleton.features().count()).unwrap();
    write(&dir, FILE, &skeleton);
    part.update_link(Some(linked), Some(&dir)).unwrap();
    let bodies = part.component_bodies(linked);
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    assert!(bodies.contains(&seam_body));
    assert_eq!(
        comes_from(&part, seam_body),
        BodyUid::new(seam, 0).to_string()
    );
    let roof_body = body_named(&part, linked, "Roof");
    assert_ne!(roof_body, top_body);
    assert_ne!(roof_body, seam_body);
    assert_eq!(
        comes_from(&part, roof_body),
        BodyUid::new(roof, 0).to_string()
    );
    all_built(&part);

    // Saved and opened again: the same ids and names.
    let saved = dir.join("part.mitcad");
    part.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    again.update_links(Some(&dir)).unwrap();
    again.recompute();
    assert_eq!(again.component_bodies(linked), bodies);
    assert_eq!(again.body_name(seam_body), "Seam");
    assert_eq!(again.body_name(roof_body), "Roof");
}

/// The frame skeleton: the sketches Profile (a line on XY) and Path (a
/// line on XZ), the plane Datum `offset` above XY, and with `skin` the
/// surface Skin extruded 10 from Profile's line.
fn frame(offset: f64, skin: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let profile = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": "xy", "name": "Profile"}),
    ));
    let edge = line(&mut doc, profile, [0.0, 0.0], [30.0, 0.0]);
    let path = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": "xz", "name": "Path"}),
    ));
    line(&mut doc, path, [0.0, 0.0], [0.0, 25.0]);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "name": "Datum",
               "def": {"type": "construction_plane",
                       "definition": {"type": "offset", "plane": "xy", "distance": offset}}}),
    );
    if skin {
        surface(&mut doc, "Skin_Feature", profile, &edge, 10.0, "Skin");
    }
    doc
}

/// The linked component's features after its base feature: kind, name
/// and light bulb each.
fn linked_features(
    doc: &Document<MockKernel>,
    component: ComponentUid,
) -> Vec<(String, String, Option<bool>)> {
    references(doc, component)
        .items
        .iter()
        .map(|r| {
            let f = doc.feature(r.feature).expect("a linked feature");
            (
                f.def.type_name().to_owned(),
                f.name.clone(),
                doc.feature_shown(f.uid),
            )
        })
        .collect()
}

fn plane_origin(doc: &Document<MockKernel>, plane: FeatureUid) -> [f64; 3] {
    match doc.datum(plane) {
        Some(Datum::Plane(p)) => p.origin,
        other => panic!("not a plane: {other:?}"),
    }
}

fn frame_origin(doc: &Document<MockKernel>, sketch: FeatureUid) -> [f64; 3] {
    doc.sketch_output(sketch)
        .unwrap_or_else(|| panic!("{sketch} not evaluated: {:?}", doc.status(sketch)))
        .frame
        .origin
}

#[test]
fn a_skeleton_with_sketches_a_plane_and_a_surface_links_the_same_fresh_and_updated() {
    const FILE: &str = "frame_skel.mitcad";
    let dir = mitcad_model::testing::unique_temp_dir("3800-mixed");
    let at = Transform::translation([100.0, 0.0, 0.0]);

    // Linked while the skeleton has no body, read again after it gained
    // its surface.
    write(&dir, FILE, &frame(7.0, false));
    let mut updated = Document::new(MockKernel::default());
    let (old_link, _) = link(&mut updated, &dir, FILE, at);
    let before: Vec<FeatureUid> = references(&updated, old_link)
        .items
        .iter()
        .map(|r| r.feature)
        .collect();
    assert_eq!(before.len(), 3);
    write(&dir, FILE, &frame(7.0, true));
    updated.update_link(Some(old_link), Some(&dir)).unwrap();
    let after: Vec<FeatureUid> = references(&updated, old_link)
        .items
        .iter()
        .map(|r| r.feature)
        .collect();
    assert_eq!(after, before, "the linked features keep their uids");

    // Inserted fresh with its surface.
    let mut fresh = Document::new(MockKernel::default());
    let (new_link, occurrence) = link(&mut fresh, &dir, FILE, at);

    // The same named features and body both ways; Profile, which the
    // surface uses, hidden as in the skeleton.
    let expected = [
        ("sketch".to_owned(), "Profile".to_owned(), Some(false)),
        ("sketch".to_owned(), "Path".to_owned(), Some(true)),
        (
            "construction_plane".to_owned(),
            "Datum".to_owned(),
            Some(true),
        ),
    ];
    assert_eq!(linked_features(&fresh, new_link), expected);
    assert_eq!(linked_features(&updated, old_link), expected);
    assert_eq!(names(&fresh, new_link), ["Skin"]);
    assert_eq!(names(&updated, old_link), ["Skin"]);
    let kinds = |doc: &Document<MockKernel>, c: ComponentUid| -> Vec<String> {
        doc.features()
            .filter(|f| f.component == c)
            .map(|f| f.def.type_name().to_owned())
            .collect()
    };
    assert_eq!(kinds(&fresh, new_link), kinds(&updated, old_link));
    all_built(&updated);

    // A sketch on the linked plane, where the link places it.
    let plane = references(&fresh, new_link).items[2].feature;
    assert!(near(plane_origin(&fresh, plane), [0.0, 0.0, 7.0]));
    let on_plane = uid_of(&command(
        &mut fresh,
        json!({"cmd": "sketch.create", "plane": plane.to_string(),
               "occurrence": occurrence.to_string()}),
    ));
    assert!(near(frame_origin(&fresh, on_plane), [100.0, 0.0, 7.0]));
    let skin = body_named(&fresh, new_link, "Skin");

    // The plane moved in the skeleton: followed, the same features.
    write(&dir, FILE, &frame(12.0, true));
    fresh.update_link(Some(new_link), Some(&dir)).unwrap();
    assert_eq!(references(&fresh, new_link).items[2].feature, plane);
    assert!(near(plane_origin(&fresh, plane), [0.0, 0.0, 12.0]));
    assert!(near(frame_origin(&fresh, on_plane), [100.0, 0.0, 12.0]));
    assert_eq!(body_named(&fresh, new_link, "Skin"), skin);
    all_built(&fresh);

    // Saved and opened again.
    let saved = dir.join("part.mitcad");
    fresh.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    again.update_links(Some(&dir)).unwrap();
    again.recompute();
    assert_eq!(linked_features(&again, new_link), expected);
    assert_eq!(references(&again, new_link).items[2].feature, plane);
    assert!(near(frame_origin(&again, on_plane), [100.0, 0.0, 12.0]));
    assert_eq!(body_named(&again, new_link, "Skin"), skin);
    all_built(&again);

    // Linked whole with its sketches and construction geometry: not
    // switched to chosen parts or to an envelope.
    let refused = fresh
        .command(
            &json!({"cmd": "set_link_parts", "component": new_link.to_string(),
                    "base": dir.to_string_lossy(), "parts": {"bodies": ["F4.b0"]}})
            .to_string(),
        )
        .expect_err("linked whole")
        .to_string();
    assert!(refused.contains("is linked whole"), "{refused}");
    let refused = fresh
        .set_link_envelope(occurrence, true, None, Some(&dir), true)
        .expect_err("shown in full")
        .to_string();
    assert!(refused.contains("is shown in full"), "{refused}");
}
