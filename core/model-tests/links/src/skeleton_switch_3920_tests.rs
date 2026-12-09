// SPDX-License-Identifier: MIT
//! Plain links of a skeleton with bodies that end up as a fresh insert of
//! it (mitcad#3920, follow-up of mitcad#3874, GitHub #1313), with the mock
//! kernel.
//!
//! - A plain link made before mitcad#3800 of a skeleton that showed its
//!   sketch and a construction plane already, its file unchanged since:
//!   opening the design and Update Link switch it to the whole-design form
//!   with the sketch and the plane, the bodies keeping their ids, where
//!   they come from and the name given one of them here.
//! - Chosen parts of such a skeleton linked whole again (`set_link_parts`
//!   without parts) are linked with its sketch and plane at once, as a
//!   fresh insert links it, in one undo step; the body chosen before keeps
//!   its id.
//! - A linked file that is no longer a design says so in words, without
//!   the reason (which may name the file) in the message; the reason is
//!   the agents' detail.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Datum;
use mitcad_model::assembly::{ExternalLink, LinkReferences};
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::notice::FeatureError;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, InsertOptions, LinkPartsInput};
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

/// A surface extrusion named `name` of the curve `curve` of `sketch`, 60
/// long, its one body named `body`.
fn surface(
    doc: &mut Document<MockKernel>,
    name: &str,
    sketch: FeatureUid,
    curve: &str,
    body: &str,
) -> FeatureUid {
    let uid = uid_of(&command(
        doc,
        json!({"cmd": "add_feature", "name": name,
               "def": {"type": "extrude", "surface": true, "operation": "new_body",
                       "curves": {"sketch": sketch, "curves": [curve]},
                       "extent": {"type": "distance", "distance": 60.0}}}),
    ));
    doc.rename_body(BodyUid::new(uid, 0), body).unwrap();
    uid
}

/// The skeleton in the design's root: the sketch Curves on XZ with two
/// lines (used by both surfaces, so hidden), the surfaces Top_Form and
/// Seam_Plane. It shows nothing yet. Its sketch and the two extrusions.
fn surfaces() -> (Document<MockKernel>, FeatureUid, FeatureUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": "xz", "name": "Curves"}),
    ));
    let upper = line(&mut doc, sketch, [-40.0, 20.0], [40.0, 20.0]);
    let lower = line(&mut doc, sketch, [-40.0, 0.0], [40.0, 0.0]);
    let top = surface(&mut doc, "Top_Form_Feature", sketch, &upper, "Top_Form");
    let seam = surface(&mut doc, "Seam_Plane_Feature", sketch, &lower, "Seam_Plane");
    assert_eq!(doc.feature_shown(sketch), Some(false));
    (doc, sketch, top, seam)
}

/// The skeleton showing its sketch and a construction plane Datum 7 above
/// XY.
fn showing(skeleton: &mut Document<MockKernel>, sketch: FeatureUid) {
    skeleton.set_feature_visible(sketch, true).unwrap();
    plane(skeleton, "Datum", 7.0);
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

/// `file` in `dir` linked into the root of `doc` at `at`, only the bodies
/// `parts` when given.
fn link(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    file: &str,
    at: Transform,
    parts: Option<Vec<String>>,
) -> ComponentUid {
    let options = InsertOptions {
        base: Some(dir.to_path_buf()),
        transform: at,
        parts: parts.map(|bodies| LinkPartsInput {
            occurrences: Vec::new(),
            bodies,
        }),
        ..InsertOptions::default()
    };
    doc.insert_component(file, &options).unwrap().0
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

/// The origin of the linked plane named `name`.
fn plane_origin(doc: &Document<MockKernel>, component: ComponentUid, name: &str) -> [f64; 3] {
    let plane = references(doc, component)
        .items
        .iter()
        .map(|r| r.feature)
        .find(|f| doc.feature(*f).is_some_and(|f| f.name == name))
        .unwrap_or_else(|| panic!("no linked feature {name}"));
    match doc.datum(plane) {
        Some(Datum::Plane(p)) => p.origin,
        other => panic!("not a plane: {other:?}"),
    }
}

/// What a fresh insert of the showing skeleton links after its bodies.
fn expected() -> [(String, String, Option<bool>); 2] {
    [
        ("sketch".to_owned(), "Curves".to_owned(), Some(true)),
        (
            "construction_plane".to_owned(),
            "Datum".to_owned(),
            Some(true),
        ),
    ]
}

#[test]
fn an_old_plain_link_of_a_skeleton_showing_sketches_takes_them_unchanged() {
    const FILE: &str = "old_plain_skel.mitcad";
    let dir = mitcad_model::testing::unique_temp_dir("3920-old-plain");
    let at = Transform::translation([100.0, 0.0, 0.0]);
    let (mut skeleton, curves, top, seam) = surfaces();
    write(&dir, FILE, &skeleton);

    // Linked plainly, a body renamed here.
    let mut part = Document::new(MockKernel::default());
    let linked = link(&mut part, &dir, FILE, at, None);
    assert!(link_of(&part, linked).references.is_none());
    let top_body = body_named(&part, linked, "Top_Form");
    let seam_body = body_named(&part, linked, "Seam_Plane");
    part.rename_body(seam_body, "Seam").unwrap();

    // The skeleton showing its sketch and a plane, as a fresh insert
    // links it.
    showing(&mut skeleton, curves);
    write(&dir, FILE, &skeleton);
    let mut fresh = Document::new(MockKernel::default());
    let new_link = link(&mut fresh, &dir, FILE, at, None);
    assert_eq!(linked_features(&fresh, new_link), expected());

    // The plain link as one made before mitcad#3800 linked sketches and
    // construction geometry: of the file as it is now, which has not
    // changed since.
    let old = link_of(&part, linked).digest;
    let now = link_of(&fresh, new_link).digest;
    assert_ne!(old, now);
    let saved = dir.join("part.mitcad");
    let text = part
        .to_json()
        .replace(&format!("\"{old}\""), &format!("\"{now}\""));
    let loaded = || {
        let doc = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
        let plain = link_of(&doc, linked);
        assert!(plain.references.is_none());
        assert_eq!(plain.digest, now);
        doc
    };
    let switched = |doc: &Document<MockKernel>, lines: &[String]| {
        assert_eq!(linked_features(doc, linked), expected(), "{lines:?}");
        assert!(references(doc, linked).items.iter().all(|r| !r.gone));
        assert_eq!(doc.component_bodies(linked), [top_body, seam_body]);
        assert_eq!(names(doc, linked), ["Top_Form", "Seam"]);
        assert_eq!(comes_from(doc, top_body), BodyUid::new(top, 0).to_string());
        assert_eq!(
            comes_from(doc, seam_body),
            BodyUid::new(seam, 0).to_string()
        );
        assert_eq!(kinds(doc, linked), kinds(&fresh, new_link));
        assert!(near(
            plane_origin(doc, linked, "Datum"),
            plane_origin(&fresh, new_link, "Datum")
        ));
        assert_eq!(link_of(doc, linked).digest, now);
        all_built(doc);
    };

    // Opened: Update All Links on open switches it.
    let mut opened = loaded();
    let lines = opened.update_links(Some(&dir)).unwrap();
    opened.recompute();
    switched(&opened, lines.as_slice());
    // Read again unchanged: it stays so, nothing to update.
    let again = opened.update_link(Some(linked), Some(&dir)).unwrap();
    assert!(again.updated.is_empty(), "{:?}", again.messages);
    switched(&opened, again.messages.as_slice());

    // Update Link switches it too.
    let mut updated = loaded();
    let done = updated.update_link(Some(linked), Some(&dir)).unwrap();
    assert_eq!(done.updated, [linked], "{:?}", done.messages);
    switched(&updated, done.messages.as_slice());
}

#[test]
fn chosen_parts_linked_whole_again_take_the_sketches_at_once() {
    const FILE: &str = "chosen_skel.mitcad";
    let dir = mitcad_model::testing::unique_temp_dir("3920-whole-again");
    let at = Transform::translation([0.0, 50.0, 0.0]);
    let (mut skeleton, curves, top, seam) = surfaces();
    showing(&mut skeleton, curves);
    write(&dir, FILE, &skeleton);

    // Only the seam surface chosen: its body only, no sketches.
    let mut part = Document::new(MockKernel::default());
    let seam_uid = BodyUid::new(seam, 0).to_string();
    let linked = link(&mut part, &dir, FILE, at, Some(vec![seam_uid.clone()]));
    let chosen = link_of(&part, linked);
    assert!(chosen.parts.is_some());
    assert!(chosen.references.is_none());
    let seam_body = body_named(&part, linked, "Seam_Plane");
    assert_eq!(names(&part, linked), ["Seam_Plane"]);

    // The whole design again: with its sketch and plane at once.
    let set = part.set_link_parts(linked, None, Some(&dir)).unwrap();
    assert!(set.changed);
    assert!(set.parts.is_none());
    let whole = link_of(&part, linked);
    assert!(whole.parts.is_none());
    assert!(whole.tree.is_none());
    assert_eq!(linked_features(&part, linked), expected());
    // The body chosen before keeps its id; the one gained comes after it.
    let bodies = part.component_bodies(linked);
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[0], seam_body);
    assert_eq!(names(&part, linked), ["Seam_Plane", "Top_Form"]);
    assert_eq!(comes_from(&part, seam_body), seam_uid);
    assert_eq!(
        comes_from(&part, body_named(&part, linked, "Top_Form")),
        BodyUid::new(top, 0).to_string()
    );
    all_built(&part);

    // As a fresh insert of the skeleton gives it.
    let mut fresh = Document::new(MockKernel::default());
    let new_link = link(&mut fresh, &dir, FILE, at, None);
    assert_eq!(linked_features(&fresh, new_link), expected());
    assert_eq!(kinds(&fresh, new_link), kinds(&part, linked));
    assert_eq!(
        link_of(&fresh, new_link).references.map(|r| r.top),
        whole.references.map(|r| r.top)
    );
    assert_eq!(link_of(&fresh, new_link).digest, whole.digest);
    assert!(near(
        plane_origin(&part, linked, "Datum"),
        plane_origin(&fresh, new_link, "Datum")
    ));

    // Read again unchanged: nothing more to do.
    let again = part.update_link(Some(linked), Some(&dir)).unwrap();
    assert!(again.updated.is_empty(), "{:?}", again.messages);
    assert_eq!(linked_features(&part, linked), expected());

    // One undo step: back to the chosen part alone.
    part.undo().expect("an undo step");
    let undone = link_of(&part, linked);
    assert!(undone.parts.is_some());
    assert!(undone.references.is_none());
    assert_eq!(part.component_bodies(linked), [seam_body]);
}

/// The message a person reads of a line, and the agents' text of it.
fn words_and_detail(line: &str) -> (String, String) {
    let error = FeatureError::from_text(line);
    (error.message.clone(), error.agent_text().to_owned())
}

#[test]
fn a_linked_file_that_is_not_a_design_says_so_in_words() {
    const FILE: &str = "not_design_skel.mitcad";
    let dir = mitcad_model::testing::unique_temp_dir("3920-not-design");
    let (mut skeleton, curves, _, _) = surfaces();
    showing(&mut skeleton, curves);
    write(&dir, FILE, &skeleton);
    let mut part = Document::new(MockKernel::default());
    let linked = link(&mut part, &dir, FILE, Transform::IDENTITY, None);
    assert_eq!(linked_features(&part, linked), expected());
    let bodies = part.component_bodies(linked);

    // JSON that is no design, naming its folder: the words without the
    // reason, the reason the agents' detail.
    let folder = dir.to_string_lossy().into_owned();
    std::fs::write(dir.join(FILE), json!({"name": folder}).to_string()).unwrap();
    let done = part.update_link(Some(linked), Some(&dir)).unwrap();
    assert!(done.updated.is_empty());
    let line = done
        .messages
        .iter()
        .find(|m| m.contains("is not a design"))
        .unwrap_or_else(|| panic!("{:?}", done.messages));
    let (words, detail) = words_and_detail(line);
    assert!(
        words.ends_with(
            ": its file is not a design that can be read, so its linked bodies, sketches and \
             construction geometry could not be read; it keeps those saved with the project"
        ),
        "{words}"
    );
    assert!(!words.contains('('), "{words}");
    assert!(!words.contains(FILE) && !words.contains(&folder), "{words}");
    assert!(detail.contains("could not be read ("), "{detail}");
    assert_eq!(part.component_bodies(linked), bodies);
    assert_eq!(linked_features(&part, linked), expected());

    // Not even JSON: the same words.
    std::fs::write(dir.join(FILE), "not a design").unwrap();
    let done = part.update_link(Some(linked), Some(&dir)).unwrap();
    let (words, _) = done
        .messages
        .iter()
        .map(|m| words_and_detail(m))
        .find(|(w, _)| w.contains("its file is not a design that can be read"))
        .unwrap_or_else(|| panic!("{:?}", done.messages));
    assert!(!words.contains('('), "{words}");

    // A skeleton without bodies: its line about its sketches and
    // construction geometry alone, in words too.
    let mut empty = Document::new(MockKernel::default());
    plane(&mut empty, "Datum", 3.0);
    write(&dir, "plane_only_3920.mitcad", &empty);
    let only = link(
        &mut part,
        &dir,
        "plane_only_3920.mitcad",
        Transform::IDENTITY,
        None,
    );
    std::fs::write(dir.join("plane_only_3920.mitcad"), "not a design").unwrap();
    let done = part.update_link(Some(only), Some(&dir)).unwrap();
    let (words, detail) = done
        .messages
        .iter()
        .map(|m| words_and_detail(m))
        .find(|(w, _)| w.contains("its file is not a design that can be read"))
        .unwrap_or_else(|| panic!("{:?}", done.messages));
    assert!(
        words.ends_with(
            ": its file is not a design that can be read; it keeps the sketches and \
             construction geometry saved with the project"
        ),
        "{words}"
    );
    assert!(!words.contains("bodies"), "{words}");
    assert_ne!(detail, words);
}
