// SPDX-License-Identifier: MIT
//! A plain link of a skeleton with bodies that starts to show sketches or
//! construction geometry (mitcad#3874, follow-up of mitcad#3800, GitHub
//! #1313), with the mock kernel.
//!
//! - A skeleton of two named surfaces extruded from the lines of one
//!   sketch (used by both and so hidden) is linked plainly, its bodies
//!   only. The sketch's light bulb is turned on and a construction plane
//!   added in it: Update Link switches the link to the whole-design form
//!   with the sketch and the plane, the bodies keeping their ids, where
//!   they come from and the name given one of them here, and the linked
//!   features are those of a fresh insert of the skeleton (names, kinds,
//!   light bulbs, the plane where the fresh one is). Saved and opened
//!   again, it stays so.
//! - The same skeleton in the one component of a new design, linked
//!   plainly as that component, is switched by opening the design (Update
//!   All Links on open) once the skeleton shows a plane: the plane and the
//!   hidden sketch come in, linked as its one component through its
//!   sketches' record, no longer as a design with components.
//! - A link with bodies, sketches and construction geometry whose file
//!   cannot be read, or no longer holds a design, says in words that its
//!   linked bodies, sketches and construction geometry could not be read
//!   (no path); one without bodies keeps its line about its sketches and
//!   construction geometry.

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

/// The skeleton: the sketch Curves on XZ with two lines (used by both
/// surfaces, so hidden), the surfaces Top_Form and Seam_Plane, each 60
/// long. With `one_component`, in the one component of a new design
/// (mitcad#2429), else in the design's root. It shows nothing yet.
/// Its sketch and the two extrusions.
fn surfaces(one_component: bool) -> (Document<MockKernel>, FeatureUid, FeatureUid, FeatureUid) {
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
    assert_eq!(doc.feature_shown(sketch), Some(false));
    (doc, sketch, top, seam)
}

/// A construction plane named `name`, `distance` above XY.
fn plane(doc: &mut Document<MockKernel>, name: &str, distance: f64) -> FeatureUid {
    uid_of(&command(
        doc,
        json!({"cmd": "add_feature", "name": name,
               "def": {"type": "construction_plane",
                       "definition": {"type": "offset", "plane": "xy", "distance": distance}}}),
    ))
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

/// The kinds of the component's features, in timeline order.
fn kinds(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<String> {
    doc.features()
        .filter(|f| f.component == component)
        .map(|f| f.def.type_name().to_owned())
        .collect()
}

/// The linked feature named `name`.
fn linked_named(doc: &Document<MockKernel>, component: ComponentUid, name: &str) -> FeatureUid {
    references(doc, component)
        .items
        .iter()
        .map(|r| r.feature)
        .find(|f| doc.feature(*f).is_some_and(|f| f.name == name))
        .unwrap_or_else(|| panic!("no linked feature {name}"))
}

fn plane_origin(doc: &Document<MockKernel>, plane: FeatureUid) -> [f64; 3] {
    match doc.datum(plane) {
        Some(Datum::Plane(p)) => p.origin,
        other => panic!("not a plane: {other:?}"),
    }
}

/// Saved and opened again from `dir`, its links read again.
fn reopened(doc: &Document<MockKernel>, dir: &Path) -> (Document<MockKernel>, Vec<String>) {
    let saved = dir.join("part.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    let lines = again.update_links(Some(dir)).unwrap();
    again.recompute();
    (again, lines)
}

#[test]
fn a_plain_link_takes_the_sketches_and_planes_its_skeleton_starts_to_show() {
    const FILE: &str = "switch_skel.mitcad";
    let dir = mitcad_model::testing::unique_temp_dir("3874-switch");
    let at = Transform::translation([100.0, 0.0, 0.0]);
    let (mut skeleton, curves, top, seam) = surfaces(false);
    write(&dir, FILE, &skeleton);

    // Linked while it shows nothing: its bodies only.
    let mut part = Document::new(MockKernel::default());
    let (linked, _) = link(&mut part, &dir, FILE, at);
    assert!(link_of(&part, linked).references.is_none());
    let top_body = body_named(&part, linked, "Top_Form");
    let seam_body = body_named(&part, linked, "Seam_Plane");
    part.rename_body(seam_body, "Seam").unwrap();

    // The skeleton shows its sketch and gains a plane.
    skeleton.set_feature_visible(curves, true).unwrap();
    plane(&mut skeleton, "Datum", 7.0);
    write(&dir, FILE, &skeleton);
    let done = part.update_link(Some(linked), Some(&dir)).unwrap();
    assert_eq!(done.updated, [linked], "{:?}", done.messages);

    // Switched: the sketch and the plane after the bodies, the bodies
    // keeping their ids, sources and the name given here.
    let expected = [
        ("sketch".to_owned(), "Curves".to_owned(), Some(true)),
        (
            "construction_plane".to_owned(),
            "Datum".to_owned(),
            Some(true),
        ),
    ];
    assert_eq!(linked_features(&part, linked), expected);
    assert!(references(&part, linked).items.iter().all(|r| !r.gone));
    assert_eq!(part.component_bodies(linked), [top_body, seam_body]);
    assert_eq!(names(&part, linked), ["Top_Form", "Seam"]);
    assert_eq!(
        comes_from(&part, top_body),
        BodyUid::new(top, 0).to_string()
    );
    assert_eq!(
        comes_from(&part, seam_body),
        BodyUid::new(seam, 0).to_string()
    );
    all_built(&part);

    // As a fresh insert of the skeleton gives it.
    let mut fresh = Document::new(MockKernel::default());
    let (new_link, _) = link(&mut fresh, &dir, FILE, at);
    assert_eq!(linked_features(&fresh, new_link), expected);
    assert_eq!(names(&fresh, new_link), ["Top_Form", "Seam_Plane"]);
    assert_eq!(kinds(&fresh, new_link), kinds(&part, linked));
    assert_eq!(
        link_of(&fresh, new_link).references.map(|r| r.top),
        link_of(&part, linked).references.map(|r| r.top)
    );
    let datum = linked_named(&part, linked, "Datum");
    assert!(near(
        plane_origin(&part, datum),
        plane_origin(&fresh, linked_named(&fresh, new_link, "Datum"))
    ));
    assert!(near(plane_origin(&part, datum), [0.0, 0.0, 7.0]));

    // Read again: the same features, which follow the skeleton in place.
    skeleton.delete_feature(top, false).unwrap();
    write(&dir, FILE, &skeleton);
    part.update_link(Some(linked), Some(&dir)).unwrap();
    assert_eq!(linked_named(&part, linked, "Datum"), datum);
    assert_eq!(part.component_bodies(linked), [seam_body]);
    assert_eq!(part.body_name(seam_body), "Seam");

    // Saved and opened again: the same.
    let (again, _) = reopened(&part, &dir);
    assert_eq!(linked_features(&again, linked), expected);
    assert_eq!(linked_named(&again, linked, "Datum"), datum);
    assert_eq!(again.component_bodies(linked), [seam_body]);
    assert_eq!(again.body_name(seam_body), "Seam");
    all_built(&again);
}

#[test]
fn a_plain_link_of_a_one_component_skeleton_takes_its_plane_on_open() {
    const FILE: &str = "switch_one.mitcad";
    let dir = mitcad_model::testing::unique_temp_dir("3874-switch-one");
    let at = Transform::translation([0.0, 50.0, 0.0]);
    let (mut skeleton, _, top, seam) = surfaces(true);
    write(&dir, FILE, &skeleton);

    // Linked as its one component, its bodies only.
    let mut part = Document::new(MockKernel::default());
    let (linked, _) = link(&mut part, &dir, FILE, at);
    let plain = link_of(&part, linked);
    assert!(plain.references.is_none());
    assert!(plain.tree.as_ref().is_some_and(|t| t.top.is_some()));
    let top_body = body_named(&part, linked, "Top_Form");
    let seam_body = body_named(&part, linked, "Seam_Plane");

    // The skeleton gains a plane; the design is opened again.
    plane(&mut skeleton, "Datum", 4.0);
    write(&dir, FILE, &skeleton);
    let (again, lines) = reopened(&part, &dir);
    let switched = link_of(&again, linked);
    assert!(switched.tree.is_none(), "{lines:?}");
    assert!(switched.references.as_ref().is_some_and(|r| r.top));
    // Every sketch and construction feature, as a fresh insert: the
    // sketch its surfaces use comes in hidden, as in the skeleton.
    let expected = [
        ("sketch".to_owned(), "Curves".to_owned(), Some(false)),
        (
            "construction_plane".to_owned(),
            "Datum".to_owned(),
            Some(true),
        ),
    ];
    assert_eq!(linked_features(&again, linked), expected);
    // The bodies keep their ids; they now record where they come from
    // through the component's occurrence in the skeleton, as a fresh
    // insert's do.
    assert_eq!(again.component_bodies(linked), [top_body, seam_body]);
    let occurrence = plain.tree.as_ref().and_then(|t| t.top).unwrap().occurrence;
    assert_eq!(
        comes_from(&again, seam_body),
        format!("{occurrence}/{}", BodyUid::new(seam, 0))
    );
    assert_eq!(
        comes_from(&again, top_body),
        format!("{occurrence}/{}", BodyUid::new(top, 0))
    );
    all_built(&again);

    // As a fresh insert of the skeleton gives it.
    let mut fresh = Document::new(MockKernel::default());
    let (new_link, _) = link(&mut fresh, &dir, FILE, at);
    let inserted = link_of(&fresh, new_link);
    assert!(inserted.tree.is_none());
    assert!(inserted.references.as_ref().is_some_and(|r| r.top));
    assert_eq!(linked_features(&fresh, new_link), expected);
    assert_eq!(names(&fresh, new_link), names(&again, linked));
    assert_eq!(kinds(&fresh, new_link), kinds(&again, linked));
    assert!(near(
        plane_origin(&again, linked_named(&again, linked, "Datum")),
        plane_origin(&fresh, linked_named(&fresh, new_link, "Datum"))
    ));
}

#[test]
fn an_unreadable_skeleton_with_bodies_says_its_bodies_are_kept_too() {
    const FILE: &str = "unread_skel.mitcad";
    let dir = mitcad_model::testing::unique_temp_dir("3874-unread");
    let (mut skeleton, curves, _, _) = surfaces(false);
    skeleton.set_feature_visible(curves, true).unwrap();
    write(&dir, FILE, &skeleton);
    let mut part = Document::new(MockKernel::default());
    let (linked, _) = link(&mut part, &dir, FILE, Transform::IDENTITY);
    assert_eq!(linked_features(&part, linked).len(), 1);
    let bodies = part.component_bodies(linked);
    assert_eq!(bodies.len(), 2);

    // No longer a design: its bodies, sketches and construction geometry
    // could not be read, and stay.
    std::fs::write(dir.join(FILE), "not a design").unwrap();
    let done = part.update_link(Some(linked), Some(&dir)).unwrap();
    assert!(done.updated.is_empty());
    assert!(
        done.messages.iter().any(|m| m
            .contains("its linked bodies, sketches and construction geometry could not be read")
            && m.contains("it keeps those saved with the project")),
        "{:?}",
        done.messages
    );
    assert_eq!(part.component_bodies(linked), bodies);

    // The file gone: said in words, without its path.
    std::fs::rename(dir.join(FILE), dir.join("moved.txt")).unwrap();
    let done = part.update_link(Some(linked), Some(&dir)).unwrap();
    let line = done
        .messages
        .iter()
        .find(|m| m.contains("its file cannot be read"))
        .unwrap_or_else(|| panic!("{:?}", done.messages));
    assert!(
        line.contains(
            "its linked bodies, sketches and construction geometry could not be read; it keeps \
             those saved with the project"
        ),
        "{line}"
    );
    assert!(!line.contains(FILE), "{line}");
    assert_eq!(part.component_bodies(linked), bodies);
    assert_eq!(linked_features(&part, linked).len(), 1);

    // A skeleton without bodies keeps its line about its sketches and
    // construction geometry alone.
    let mut empty = Document::new(MockKernel::default());
    plane(&mut empty, "Datum", 3.0);
    write(&dir, "plane_only.mitcad", &empty);
    let (only, _) = link(&mut part, &dir, "plane_only.mitcad", Transform::IDENTITY);
    std::fs::rename(dir.join("plane_only.mitcad"), dir.join("moved_plane.txt")).unwrap();
    let done = part.update_link(Some(only), Some(&dir)).unwrap();
    assert!(
        done.messages.iter().any(|m| m
            .contains("it keeps the sketches and construction geometry saved with the project")
            && !m.contains("bodies")),
        "{:?}",
        done.messages
    );
}
