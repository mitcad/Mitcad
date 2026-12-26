// SPDX-License-Identifier: MIT
//! Copied features keep their names (mitcad#3831): Paste New, Make Unique
//! and a design inserted as a copy with its history give the copy's
//! features their source's names, chosen and generated ones alike, with
//! new uids and the references among them remapped.

use mitcad_model_commands::prelude::*;
use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, InsertOptions};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A sketch with a 10 x 10 square in the active component, and its region.
fn square(doc: &mut Document<MockKernel>) -> (FeatureUid, mitcad_model::topo::RegionKey) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    (sketch, region)
}

/// An extrude of `region` of `sketch`, as a new body, in the active
/// component.
fn extruded(
    doc: &mut Document<MockKernel>,
    sketch: FeatureUid,
    region: &mitcad_model::topo::RegionKey,
    distance: f64,
) -> FeatureUid {
    doc.add_feature(&extrude(sketch, &[region], distance, "new_body", &[]), None)
        .unwrap()
        .uid
}

/// The names of a component's features, in timeline order.
fn names(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<String> {
    doc.features()
        .filter(|f| f.component == component)
        .map(|f| f.name.clone())
        .collect()
}

/// The names the Timeline (and the Browser's Features, read from it)
/// shows, by uid.
fn timeline_names(doc: &Document<MockKernel>) -> BTreeMap<String, String> {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["uid"].as_str().unwrap().to_owned(),
                f["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The reported design: Part with a sketch and three extrudes (two of them
/// and the sketch renamed, one with its generated name) and a nested Inner
/// component with a renamed extrude; the root already has a feature named
/// as one of Part's.
struct Reported {
    doc: Document<MockKernel>,
    part: ComponentUid,
    inner: ComponentUid,
    occurrence: OccurrenceUid,
    sketch: FeatureUid,
    dovetail: FeatureUid,
}

const PART_NAMES: [&str; 4] = [
    "profile",
    "ex_new_cradle_adaptor",
    "ex_cut_dovetail",
    "Extrude3",
];
const INNER_NAMES: [&str; 2] = ["Sketch3", "inner_boss"];

fn reported() -> Reported {
    let mut doc = Document::new(MockKernel::default());
    // The destination's own feature with a name Part's features have too.
    let (root_sketch, _) = square(&mut doc);
    doc.rename_feature(root_sketch, "ex_cut_dovetail").unwrap();
    let (part, occurrence) = doc
        .create_component(Some("Part"), Transform::IDENTITY, true)
        .unwrap();
    let (sketch, region) = square(&mut doc);
    doc.rename_feature(sketch, "profile").unwrap();
    let adaptor = extruded(&mut doc, sketch, &region, 5.0);
    doc.rename_feature(adaptor, "ex_new_cradle_adaptor")
        .unwrap();
    let dovetail = extruded(&mut doc, sketch, &region, 3.0);
    doc.rename_feature(dovetail, "ex_cut_dovetail").unwrap();
    extruded(&mut doc, sketch, &region, 2.0);
    let (inner, _) = doc
        .create_component(Some("Inner"), Transform::IDENTITY, true)
        .unwrap();
    let (inner_sketch, inner_region) = square(&mut doc);
    let boss = extruded(&mut doc, inner_sketch, &inner_region, 4.0);
    doc.rename_feature(boss, "inner_boss").unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    assert_eq!(names(&doc, part), PART_NAMES);
    assert_eq!(names(&doc, inner), INNER_NAMES);
    Reported {
        doc,
        part,
        inner,
        occurrence,
        sketch,
        dovetail,
    }
}

/// The component placed in `component` (its only child).
fn child(doc: &Document<MockKernel>, component: ComponentUid) -> ComponentUid {
    let a = doc.assembly();
    let children: Vec<_> = a.children(component).map(|o| o.component).collect();
    assert_eq!(children.len(), 1, "{children:?}");
    children[0]
}

#[test]
fn paste_new_keeps_the_feature_names_with_new_uids() {
    let Reported {
        mut doc,
        part,
        inner,
        occurrence,
        sketch,
        dovetail,
    } = reported();
    let (copy, _) = doc
        .paste_new(occurrence, Some(Transform::translation([50.0, 0.0, 0.0])))
        .unwrap();
    // Component naming is as before.
    assert_eq!(doc.assembly().name(copy), "Part (1)");
    let inner_copy = child(&doc, copy);
    assert_ne!(inner_copy, inner);
    assert_eq!(doc.assembly().name(inner_copy), "Inner (1)");

    // The copy's features, the nested component's too, keep the source's
    // names: the renamed ones, the generated one, and the one the
    // destination already has.
    assert_eq!(names(&doc, copy), PART_NAMES);
    assert_eq!(names(&doc, inner_copy), INNER_NAMES);
    assert_eq!(names(&doc, part), PART_NAMES);
    assert_eq!(names(&doc, ComponentUid::ROOT), ["ex_cut_dovetail"]);
    // The Timeline and the Browser show them so.
    let shown = timeline_names(&doc);
    for f in doc.features() {
        assert_eq!(shown.get(&f.uid.to_string()), Some(&f.name), "{shown:?}");
    }

    // New uids, all different from the source's.
    let source: Vec<FeatureUid> = doc
        .features()
        .filter(|f| f.component == part || f.component == inner)
        .map(|f| f.uid)
        .collect();
    let copied: Vec<FeatureUid> = doc
        .features()
        .filter(|f| f.component == copy || f.component == inner_copy)
        .map(|f| f.uid)
        .collect();
    assert_eq!(copied.len(), source.len());
    assert!(copied.iter().all(|c| !source.contains(c)), "{copied:?}");

    // The copy evaluates with its own inputs: its extrudes read the copied
    // sketch, not the source's.
    let copied_sketch = doc
        .features()
        .find(|f| f.component == copy && f.name == "profile")
        .unwrap()
        .uid;
    assert_ne!(copied_sketch, sketch);
    let mut extrudes = 0;
    for f in doc.features().filter(|f| f.component == copy) {
        if let FeatureDef::Extrude(e) = &f.def {
            extrudes += 1;
            let sketches: Vec<FeatureUid> = e.profiles.iter().map(|p| p.sketch).collect();
            assert_eq!(sketches, [copied_sketch], "{}", f.name);
        }
    }
    assert_eq!(extrudes, 3);
    assert!(
        doc.features()
            .all(|f| doc.status(f.uid) == Some(&FeatureStatus::Ok)),
        "every feature evaluates"
    );
    assert_eq!(doc.component_bodies(copy).len(), 3);

    // Renaming the copy's feature leaves the source's as it was.
    let copied_dovetail = doc
        .features()
        .find(|f| f.component == copy && f.name == "ex_cut_dovetail")
        .unwrap()
        .uid;
    doc.rename_feature(copied_dovetail, "ex_cut_dovetail_left")
        .unwrap();
    assert_eq!(doc.feature(dovetail).unwrap().name, "ex_cut_dovetail");
    assert_eq!(
        doc.feature(copied_dovetail).unwrap().name,
        "ex_cut_dovetail_left"
    );
    doc.undo().unwrap();
    assert_eq!(
        doc.feature(copied_dovetail).unwrap().name,
        "ex_cut_dovetail"
    );

    // A name lookup that several features answer is refused with their
    // uids, as for any shared name; the uid finds the one meant.
    let error = doc
        .feature_by_text("ex_cut_dovetail", None)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(&dovetail.to_string()) && error.contains(&copied_dovetail.to_string()),
        "{error}"
    );
    assert_eq!(
        doc.feature_by_text(&copied_dovetail.to_string(), None)
            .unwrap()
            .map(|f| f.uid),
        Some(copied_dovetail)
    );
    // A name only the copy's nested feature and its source share: still
    // refused, the uid still resolves.
    assert!(doc.feature_by_text("inner_boss", None).is_err());

    // Saved and opened again, the copy keeps its names and evaluates.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(names(&reopened, copy), PART_NAMES);
    assert_eq!(names(&reopened, inner_copy), INNER_NAMES);
    assert_eq!(names(&reopened, part), PART_NAMES);
    assert!(
        reopened
            .features()
            .all(|f| reopened.status(f.uid) == Some(&FeatureStatus::Ok))
    );
    assert_eq!(reopened.component_bodies(copy).len(), 3);
}

#[test]
fn paste_shares_the_definition_and_make_unique_keeps_the_names() {
    let Reported {
        mut doc,
        part,
        occurrence,
        ..
    } = reported();
    // Paste: the same component again, no copied features.
    let count = doc.features().count();
    let second = doc
        .copy_occurrence(occurrence, Some(Transform::translation([0.0, 50.0, 0.0])))
        .unwrap();
    assert_eq!(doc.assembly().occurrence(second).unwrap().component, part);
    assert_eq!(doc.features().count(), count);

    // Make Unique: the second occurrence's own copy, with the names.
    let (copy, copied) = doc.make_unique(second).unwrap();
    assert_ne!(copy, part);
    assert_eq!(doc.assembly().name(copy), "Part (1)");
    assert_eq!(names(&doc, copy), PART_NAMES);
    assert_eq!(names(&doc, child(&doc, copy)), INNER_NAMES);
    assert_eq!(names(&doc, part), PART_NAMES);
    for (from, to) in &copied.features {
        assert_ne!(from, to);
        assert_eq!(
            doc.feature(*from).unwrap().name,
            doc.feature(*to).unwrap().name
        );
    }
    assert!(
        doc.features()
            .all(|f| doc.status(f.uid) == Some(&FeatureStatus::Ok))
    );
}

#[test]
fn a_design_inserted_as_a_copy_keeps_its_feature_names() {
    let Reported { doc: source, .. } = reported();
    let dir = mitcad_model::testing::unique_temp_dir("3831-names");
    std::fs::write(dir.join("cradle.mitcad"), source.to_json()).unwrap();

    let mut doc = Document::new(MockKernel::default());
    // The destination has features of its own named as the file's.
    let (sketch, region) = square(&mut doc);
    let own = extruded(&mut doc, sketch, &region, 1.0);
    doc.rename_feature(own, "ex_new_cradle_adaptor").unwrap();
    let options = InsertOptions {
        link: false,
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let (copied, _) = doc.insert_component("cradle.mitcad", &options).unwrap();
    // The file's root features, then its Part and Inner, keep their names.
    assert_eq!(names(&doc, copied), ["ex_cut_dovetail"]);
    let part = child(&doc, copied);
    assert_eq!(names(&doc, part), PART_NAMES);
    assert_eq!(names(&doc, child(&doc, part)), INNER_NAMES);
    assert_eq!(
        names(&doc, ComponentUid::ROOT),
        ["Sketch1", "ex_new_cradle_adaptor"]
    );
    assert!(
        doc.features()
            .all(|f| doc.status(f.uid) == Some(&FeatureStatus::Ok))
    );
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(names(&reopened, part), PART_NAMES);
    let _ = std::fs::remove_dir_all(&dir);
}
