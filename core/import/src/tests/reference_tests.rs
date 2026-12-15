// SPDX-License-Identifier: MIT
//! Components of other documents filled from those documents' own imports
//! (mitcad#196) on synthetic dumps with the mock kernel: a two-document
//! assembly whose part has a component of its own, placed by a captured
//! position of the assembly.

use super::*;
use crate::references::{Referenced, link_references};
use mitcad_model::OccurrenceUid;
use mitcad_model_api::DocumentApi;

/// No bodies named by body objects (no derive names them).
static NO_ENTITIES: std::collections::BTreeMap<u64, BodyUid> = std::collections::BTreeMap::new();

/// The part: the block of [`block_dump`] with an occurrence of a component
/// of its own (`Pin`, 3 cm up), which carries a GUID.
fn part_dump() -> Dump {
    let mut v = serde_json::to_value(block_dump()).unwrap();
    v["document"] = json!({"name": "Part", "root_component": "Part"});
    v["components"] = json!([
        {"name": "Part", "is_root": true, "_f3d": {"object_id": 1}},
        {"name": "Pin", "_f3d": {"object_id": 5}}
    ]);
    v["occurrences"] = json!([{
        "component": "Pin",
        "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 3.0],
                      [0.0, 0.0, 0.0, 1.0]],
        "children": [],
        "_f3d": {"object_id": 80, "component_object": 5, "guids": ["c0ffee00-0000-4000-8000-0000000000b1"]}
    }]);
    dump(v)
}

const PART_URN: &str = "urn:mitcad.test:fs.file:vf.part?version=1";

/// The assembly: two occurrences of the part's root component (1 cm along
/// x and 5 cm along y), and a captured position of the pin inside the
/// first at (1, 2, 0) cm.
fn assembly_dump() -> Dump {
    let occurrence = |id: u64, x: f64, y: f64, guid: &str| {
        json!({
            "transform": [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, 0.0],
                          [0.0, 0.0, 0.0, 1.0]],
            "isReferencedComponent": true,
            "children": [],
            "_f3d": {"object_id": id, "component_object": 1, "external_key": "00000000000000aa",
                     "external_document": PART_URN, "guids": [guid]}
        })
    };
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "assembly.f3d"},
        "document": {"name": "Assembly", "root_component": "Assembly"},
        "components": [{"name": "Assembly", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [
            occurrence(10, 1.0, 0.0, "c0ffee00-0000-4000-8000-0000000000a1"),
            occurrence(11, 0.0, 5.0, "c0ffee00-0000-4000-8000-0000000000a2")
        ],
        "timeline": {"items": [{
            "index": 0, "name": "Position1", "objectType": "Snapshot",
            "detail": {"positions": [{
                "occurrence": {"kind": "occurrence", "_f3d": {
                    "path": [10, null],
                    "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1",
                                   "C0FFEE00-0000-4000-8000-0000000000B1"],
                    "context_component": 1}},
                "transform": [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 2.0], [0.0, 0.0, 1.0, 0.0],
                              [0.0, 0.0, 0.0, 1.0]]
            }]},
            "_f3d": {"component": 1}
        }]},
        "_f3d": {"external_documents": [{"key": "00000000000000aa", "urn": PART_URN, "version": 1}]}
    }))
}

#[test]
fn components_of_other_documents_are_filled_from_their_imports() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    assert_eq!(part_report.items[1].outcome, Outcome::Parametric);
    assert_eq!(part_report.components.occurrence_guids.len(), 1);

    let mut doc = Document::new(MockKernel::default());
    let mut report = import(&mut doc, &assembly_dump());
    // The replay places the occurrences of an empty component and leaves
    // the position inside it out.
    let inserted = report.components.inserted.clone();
    assert_eq!(inserted.len(), 1, "{:?}", report.components);
    assert_eq!(inserted[0].document, PART_URN);
    assert_eq!(inserted[0].occurrences, 2);
    assert_eq!(report.components.external, 2);
    assert_eq!(report.components.positions_inside.len(), 1);
    let component = inserted[0].component;
    assert!(doc.component_bodies(component).is_empty());

    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let outcome = link_references(&mut doc, &mut report, &sources);
    assert!(outcome.failed.is_empty(), "{outcome:?}");
    // The position arranges the inside of the first occurrence only, so
    // the occurrences are not alike: the second one has a copy of its own.
    assert_eq!(outcome.linked.len(), 2, "{outcome:?}");
    assert_eq!(outcome.linked[0].name, "Part");
    assert_eq!(outcome.linked[1].name, "Part (1)");
    assert_eq!(report.components.copies, 1);
    assert_eq!(doc.assembly().name(component), "Part");
    let occurrences: Vec<_> = doc.assembly().occurrences_of(component).collect();
    assert_eq!(occurrences.len(), 1);
    let other = doc
        .assembly()
        .occurrences
        .iter()
        .find(|o| o.component != component);
    let second = other
        .expect("the second occurrence has another component")
        .component;
    assert_eq!(doc.assembly().name(second), "Part (1)");
    assert_eq!(report.components.inserted.len(), 2);
    assert_eq!(
        report
            .components
            .inserted
            .iter()
            .map(|i| i.occurrences)
            .sum::<usize>(),
        2
    );
    // The part's block, with its history: the copy's features are the
    // component's.
    doc.recompute();
    assert_eq!(doc.component_bodies(component).len(), 1);
    assert_eq!(doc.component_bodies(second).len(), 1);
    assert!(doc.features().filter(|f| f.component == component).count() >= 2);
    // The pin inside the part, where the captured position puts it in the
    // first occurrence: (10, 20, 0) mm in the assembly, (0, 20, 0) mm in
    // the part.
    assert_eq!(outcome.positions, 1, "{outcome:?}");
    let pin = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"][0];
    let placed = doc.assembly().occurrence(pin).unwrap();
    assert_eq!(placed.parent, component);
    doc.recompute();
    let t = doc.placement(pin).unwrap().translation;
    assert!(
        (t[0]).abs() < 1e-9 && (t[1] - 20.0).abs() < 1e-9 && t[2].abs() < 1e-9,
        "{t:?}"
    );
    // The second occurrence's copy keeps the pin where the part has it
    // (3 cm up), and the GUID names both pins.
    let pins = &report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"];
    assert_eq!(pins.len(), 2);
    let other_pin = doc.assembly().occurrence(pins[1]).unwrap();
    assert_eq!(other_pin.parent, second);
    let t = doc.placement(pins[1]).unwrap().translation;
    assert!(
        t[0].abs() < 1e-9 && t[1].abs() < 1e-9 && (t[2] - 30.0).abs() < 1e-9,
        "{t:?}"
    );
    // The captured position came in as a feature of the part's component,
    // and its report entry says so.
    let item = &report.items[0];
    assert_eq!(item.outcome, Outcome::Parametric, "{item:?}");
    assert_eq!(item.note, None);
    let feature: FeatureUid = item.features[0].parse().unwrap();
    assert_eq!(
        doc.features().find(|f| f.uid == feature).unwrap().component,
        component
    );
    assert_eq!(doc.import_note(feature), None);
    // A second link has nothing left to fill.
    let again = link_references(&mut doc, &mut report, &sources);
    assert_eq!(again.failed.len(), 2);
}

#[test]
fn components_of_documents_not_found_stay_empty() {
    let mut doc = Document::new(MockKernel::default());
    let mut report = import(&mut doc, &assembly_dump());
    let outcome = link_references(&mut doc, &mut report, &HashMap::new());
    assert!(outcome.linked.is_empty() && outcome.failed.is_empty());
    assert_eq!(
        outcome
            .positions_left_out
            .get("a position inside a component of a document not found"),
        Some(&1)
    );
    let component = report.components.inserted[0].component;
    assert!(doc.component_bodies(component).is_empty());
}

/// The assembly with a rigid as-built joint of the part's pin (inside the
/// first occurrence) to the second occurrence, as the file names the
/// pin: by the GUID the part's occurrence carries.
fn joined_assembly_dump() -> Dump {
    let mut v = serde_json::to_value(assembly_dump()).unwrap();
    v["timeline"]["items"].as_array_mut().unwrap().push(json!({
        "index": 1, "name": "As-built1", "objectType": "AsBuiltJoint",
        "_f3d": {"component": 1},
        "detail": {
            "occurrenceOne": {"kind": "occurrence", "_f3d": {
                "path": [10, null],
                "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1",
                               "C0FFEE00-0000-4000-8000-0000000000B1"],
                "context_component": 1}},
            "occurrenceTwo": {"kind": "occurrence", "_f3d": {
                "path": [11], "path_guids": ["c0ffee00-0000-4000-8000-0000000000a2"],
                "context_component": 1}},
            "geometry": null,
            "jointMotion": {"_type": "RigidJointMotion",
                            "_f3d": {"type_code": 11, "values": []}}
        }
    }));
    dump(v)
}

#[test]
fn components_filled_before_the_replay_take_the_joints_in_place() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let dump = joined_assembly_dump();
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut doc = Document::new(MockKernel::default());
    let progress = Arc::new(crate::Progress::new());
    let options = Options {
        progress: Some(progress.clone()),
        ..Options::default()
    };
    let report =
        crate::import_design_with(&mut doc, &dump, &mut NoGeometry, &options, Some(&sources));
    // The watchdog sees recompute progress as well as the import's own
    // ticks, and the monitor is scoped to preparing the linked components.
    assert!(progress.steps() > progress.step.load(std::sync::atomic::Ordering::Relaxed));
    assert!(doc.monitor().is_none());
    // The component is filled, and the pin inside it is where the design's
    // captured position puts it.
    let link = &report.components.link;
    assert_eq!(link.linked.len(), 2, "{link:?}");
    assert_eq!(link.positions, 1, "{link:?}");
    let component = link.linked[0].component;
    assert!(report.components.filled.contains(&component));
    // The joint came in where its item is, not after the replay.
    let item = &report.items[1];
    assert_eq!(item.outcome, Outcome::Parametric, "{item:?}");
    assert_eq!(report.joints.as_built, 1);
    let uid: FeatureUid = item.features[0].parse().unwrap();
    let FeatureDef::AsBuiltJoint(def) = doc.feature(uid).unwrap().def.clone() else {
        panic!("an as-built joint");
    };
    let t = def.relative.unwrap().translation;
    assert!(
        (t[0] - 10.0).abs() < 1e-9 && (t[1] + 30.0).abs() < 1e-9 && t[2].abs() < 1e-9,
        "{t:?}"
    );
    // The import ended: the document's bodies include the part's block
    // again (its history was copied).
    doc.recompute();
    assert_eq!(doc.component_bodies(component).len(), 1);
    assert_eq!(doc.bodies().len(), 2);
    // The captured position's report entry says it was placed.
    assert_eq!(report.items[0].outcome, Outcome::Parametric);
    // (The scopes were the import's: gone with it.)
    assert!(doc.import_scope("c0ffee00").is_empty());

    // A document not found: the joint comes out as without references.
    let plain = import(&mut Document::new(MockKernel::default()), &dump);
    let mut doc = Document::new(MockKernel::default());
    let none = HashMap::new();
    let report = crate::import_design_with(
        &mut doc,
        &dump,
        &mut NoGeometry,
        &Options::default(),
        Some(&none),
    );
    assert_eq!(report.items[1].outcome, Outcome::Skipped);
    assert!(
        report.items[1]
            .note
            .as_deref()
            .is_some_and(|n| n.contains("inside a component of another document")),
        "{:?}",
        report.items[1]
    );
    assert_eq!(report.joints.skipped, plain.joints.skipped);
    assert!(report.components.filled.is_empty());
    assert_eq!(
        report
            .components
            .link
            .positions_left_out
            .get("a position inside a component of a document not found"),
        Some(&1)
    );
}

/// An assembly whose own block is cut by a body of the part (a tool in a
/// component of another document), named as the decoder gives such a tool:
/// by the document's GUID and the stored body it found it as.
fn cut_by_a_referenced_body_dump(guid: &str) -> Dump {
    let mut v = serde_json::to_value(block_dump()).unwrap();
    v["document"] = json!({"name": "Assembly", "root_component": "Assembly"});
    v["components"] = json!([{"name": "Assembly", "is_root": true, "_f3d": {"object_id": 1}}]);
    // The part, 5 mm along x.
    v["occurrences"] = json!([{
        "transform": [[1.0, 0.0, 0.0, 0.5], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0],
                      [0.0, 0.0, 0.0, 1.0]],
        "isReferencedComponent": true,
        "children": [],
        "_f3d": {"object_id": 10, "component_object": 1, "external_key": "00000000000000bb",
                 "external_document": PART_URN, "guids": ["c0ffee00-0000-4000-8000-0000000000c1"]}
    }]);
    v["_f3d"] = json!({"external_documents": [{
        "key": "00000000000000bb", "urn": PART_URN, "version": 1, "document_guid": guid}]});
    let items = v["timeline"]["items"].as_array_mut().unwrap();
    items.push(json!({
        "index": 2, "name": "Combine1", "objectType": "CombineFeature",
        "detail": {
            "operation": "CutFeatureOperation", "isKeepToolBodies": true,
            "targetBody": {"kind": "body", "objectType": "BRepBody",
                           "_f3d": {"producer": 1, "body_index": 0}},
            "toolBodies": [{"kind": "body", "objectType": "BRepBody",
                            "_f3d": {"document": guid, "stored": "BREP.part.smbh#1",
                                     "entities": [[{"tag": "1", "kind": 3, "ops": []}]]}}]}
    }));
    dump(v)
}

#[test]
fn a_combine_takes_a_tool_in_a_component_of_another_document() {
    let guid = "0a0a0a0a-0000-4000-8000-00000000d0c0";
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    // The part's block is the body its import matched to the stored one.
    let block = format!("{}.b0", part_report.items[1].features[0]);
    let stored = HashMap::from([("BREP.part.smbh#1".to_owned(), block.parse().unwrap())]);
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let dump = cut_by_a_referenced_body_dump(guid);

    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &dump,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let combine = &report.items[2];
    assert_eq!(combine.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(report.components.external_bodies.len(), 1);
    let copy = report.components.external_bodies[&format!("{guid}|BREP.part.smbh#1")][0];
    let uid: FeatureUid = combine.features[0].parse().unwrap();
    let def: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    // The tool is the copy's block, taken by its occurrence link.
    assert_eq!(def["def"]["tools"], json!([copy.to_string()]));
    assert!(
        def["def"]["tool_links"][copy.to_string()].is_object(),
        "{def}"
    );
    // The own block was cut by it.
    let target = format!("{}.b0", report.items[1].features[0]);
    let cut = &doc.body_shape(target.parse().unwrap()).unwrap().history;
    assert!(cut.starts_with("cut("), "{cut}");

    // Without the document the tool is not found.
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_ne!(report.items[2].outcome, Outcome::Parametric);
}

const SUB_URN: &str = "urn:mitcad.test:fs.file:vf.sub?version=1";

/// An occurrence of a root component of another document.
fn external_occurrence(id: u64, key: &str, urn: &str, at: [f64; 3], guid: &str) -> Value {
    json!({
        "transform": [[1.0, 0.0, 0.0, at[0]], [0.0, 1.0, 0.0, at[1]], [0.0, 0.0, 1.0, at[2]],
                      [0.0, 0.0, 0.0, 1.0]],
        "isReferencedComponent": true,
        "children": [],
        "_f3d": {"object_id": id, "component_object": 1, "external_key": key,
                 "external_document": urn, "guids": [guid]}
    })
}

/// A sub-assembly that places the part twice (10 and 30 cm along x).
fn sub_dump() -> Dump {
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "sub.f3d"},
        "document": {"name": "Sub", "root_component": "Sub"},
        "components": [{"name": "Sub", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [
            external_occurrence(20, "00000000000000aa", PART_URN, [10.0, 0.0, 0.0],
                                "c0ffee00-0000-4000-8000-0000000000a1"),
            external_occurrence(21, "00000000000000aa", PART_URN, [30.0, 0.0, 0.0],
                                "c0ffee00-0000-4000-8000-0000000000a2")
        ],
        "timeline": {"items": []},
        "_f3d": {"external_documents": [{"key": "00000000000000aa", "urn": PART_URN, "version": 1}]}
    }))
}

/// An assembly that places the sub-assembly once, with one captured
/// position that arranges the pin inside each of the part's occurrences
/// differently (the pin is one occurrence in the part's component, which
/// the sub-assembly places twice).
fn nested_dump() -> Dump {
    let position = |part: &str, at: [f64; 3]| {
        json!({
            "occurrence": {"kind": "occurrence", "_f3d": {
                "path": [10, null, null],
                "path_guids": ["c0ffee00-0000-4000-8000-0000000000e1", part,
                               "C0FFEE00-0000-4000-8000-0000000000B1"],
                "context_component": 1}},
            "transform": [[1.0, 0.0, 0.0, at[0]], [0.0, 1.0, 0.0, at[1]], [0.0, 0.0, 1.0, at[2]],
                          [0.0, 0.0, 0.0, 1.0]]
        })
    };
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "nested.f3d"},
        "document": {"name": "Nested", "root_component": "Nested"},
        "components": [{"name": "Nested", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [external_occurrence(
            10, "00000000000000bb", SUB_URN, [0.0, 0.0, 0.0],
            "c0ffee00-0000-4000-8000-0000000000e1")],
        "timeline": {"items": [{
            "index": 0, "name": "Position1", "objectType": "Snapshot",
            "detail": {"positions": [
                position("c0ffee00-0000-4000-8000-0000000000a1", [11.0, 2.0, 0.0]),
                position("c0ffee00-0000-4000-8000-0000000000a2", [35.0, 4.0, 0.0])
            ]},
            "_f3d": {"component": 1}
        }]},
        "_f3d": {"external_documents": [{"key": "00000000000000bb", "urn": SUB_URN, "version": 1}]}
    }))
}

#[test]
fn a_component_placed_twice_inside_a_copy_gets_a_copy_for_each_arrangement() {
    // The part, and the sub-assembly that places it twice (filled from the
    // part).
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let stored = HashMap::new();
    let part_sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut sub = Document::new(MockKernel::default());
    let sub_report = crate::import_design_with(
        &mut sub,
        &sub_dump(),
        &mut NoGeometry,
        &Options::default(),
        Some(&part_sources),
    );
    assert_eq!(sub_report.components.linked, 2, "{}", sub_report.text());
    // One component for both occurrences: the pin has one occurrence.
    let pins = &sub_report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"];
    assert_eq!(pins.len(), 1);

    let sources = HashMap::from([(
        SUB_URN.to_owned(),
        Referenced {
            document: &sub,
            occurrence_guids: &sub_report.components.occurrence_guids,
            occurrence_objects: &sub_report.components.occurrence_objects,
            name: "Sub".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &nested_dump(),
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    // The two positions place the pin differently, so the second
    // occurrence of the part inside the copy has a part copy of its own.
    assert_eq!(report.components.copies, 1, "{}", report.text());
    assert_eq!(
        report.components.link.positions, 2,
        "{:?}",
        report.components.link
    );
    assert!(report.components.link.positions_left_out.is_empty());
    assert_eq!(
        report.items[0].outcome,
        Outcome::Parametric,
        "{:?}",
        report.items[0]
    );
    let pins = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"].clone();
    assert_eq!(pins.len(), 2);
    doc.recompute();
    // Where the pins are in the design: (11, 2, 0) cm and (35, 4, 0) cm.
    let world = |pin: OccurrenceUid| {
        let a = doc.assembly();
        let mut chain = vec![pin];
        let mut at = a.occurrence(pin).unwrap().parent;
        while !at.is_root() {
            let o = a.occurrences_of(at).next().expect("placed");
            chain.push(o.uid);
            at = o.parent;
        }
        chain.reverse();
        doc.path_transform(&chain).translation
    };
    let mut places: Vec<[f64; 3]> = pins.iter().map(|p| world(*p)).collect();
    places.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let want = [[110.0, 20.0, 0.0], [350.0, 40.0, 0.0]];
    for (got, want) in places.iter().zip(want) {
        assert!(
            (0..3).all(|i| (got[i] - want[i]).abs() < 1e-6),
            "{places:?} against {want:?}"
        );
    }
}

#[test]
fn a_tool_of_the_part_placed_twice_is_linked_through_the_occurrence_its_context_names() {
    // The part is placed twice (5 mm and 20 mm along x, no positions inside:
    // both share one copy); the combine's tool carries the placement of the
    // occurrence it was selected in (the second).
    let guid = "0a0a0a0a-0000-4000-8000-00000000d0c0";
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let block = format!("{}.b0", part_report.items[1].features[0]);
    let stored = HashMap::from([("BREP.part.smbh#1".to_owned(), block.parse().unwrap())]);
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut v = serde_json::to_value(cut_by_a_referenced_body_dump(guid)).unwrap();
    let mut second = v["occurrences"][0].clone();
    second["transform"][0][3] = json!(2.0);
    second["_f3d"]["object_id"] = json!(11);
    second["_f3d"]["guids"] = json!(["c0ffee00-0000-4000-8000-0000000000c2"]);
    v["occurrences"].as_array_mut().unwrap().push(second);
    let tool = &mut v["timeline"]["items"][2]["detail"]["toolBodies"][0]["_f3d"];
    tool["object_id"] = json!(77);
    tool["context"] = json!([
        [1.0, 0.0, 0.0, 2.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let dump = dump(v);

    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &dump,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let combine = &report.items[2];
    assert_eq!(combine.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(report.components.copies, 0);
    let component = report.components.inserted[0].component;
    let paths = doc.assembly().paths_to(component);
    assert_eq!(paths.len(), 2);
    // The occurrence 20 mm along x.
    let second = paths
        .iter()
        .find(|p| {
            doc.assembly()
                .occurrence(p[0])
                .is_some_and(|o| (o.transform.translation[0] - 20.0).abs() < 1e-9)
        })
        .expect("the second occurrence");
    let uid: FeatureUid = combine.features[0].parse().unwrap();
    let def: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    let links = def["def"]["tool_links"].as_object().expect("tool links");
    assert_eq!(links.len(), 1, "{def}");
    let link = links.values().next().unwrap();
    assert_eq!(link["source"], json!(second[0].to_string()), "{def}");
}

#[test]
fn two_occurrences_of_one_part_named_by_one_item_get_a_copy_each() {
    // The combine's two tools are the part's block in each of its two
    // occurrences: the occurrences share one copy, so the tools would be the
    // same body; each gets a copy of its own and the tools differ.
    let guid = "0a0a0a0a-0000-4000-8000-00000000d0c0";
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let block = format!("{}.b0", part_report.items[1].features[0]);
    let stored = HashMap::from([("BREP.part.smbh#1".to_owned(), block.parse().unwrap())]);
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut v = serde_json::to_value(cut_by_a_referenced_body_dump(guid)).unwrap();
    let mut second = v["occurrences"][0].clone();
    second["transform"][0][3] = json!(2.0);
    second["_f3d"]["object_id"] = json!(11);
    second["_f3d"]["guids"] = json!(["c0ffee00-0000-4000-8000-0000000000c2"]);
    v["occurrences"].as_array_mut().unwrap().push(second);
    let at = |x: f64| {
        json!([
            [1.0, 0.0, 0.0, x],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0]
        ])
    };
    let tools = v["timeline"]["items"][2]["detail"]["toolBodies"]
        .as_array_mut()
        .unwrap();
    let mut other = tools[0].clone();
    tools[0]["_f3d"]["object_id"] = json!(77);
    tools[0]["_f3d"]["context"] = at(0.5);
    other["_f3d"]["object_id"] = json!(78);
    other["_f3d"]["context"] = at(2.0);
    tools.push(other);
    let dump = dump(v);

    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &dump,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let combine = &report.items[2];
    assert_eq!(combine.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(report.components.copies, 1);
    let uid: FeatureUid = combine.features[0].parse().unwrap();
    let def: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    let tools = def["def"]["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), 2, "{def}");
    assert_ne!(tools[0], tools[1], "{def}");
    // Each tool is read through its own occurrence.
    let sources: Vec<&str> = def["def"]["tool_links"]
        .as_object()
        .unwrap()
        .values()
        .map(|l| l["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources.len(), 2, "{def}");
    assert_ne!(sources[0], sources[1], "{def}");
}

/// An assembly whose one occurrence of the part the file places only along
/// paths inside it (mitcad#1892: a joint on a part inside an inserted
/// design moves the whole occurrence, and the file keeps the placement of
/// the path to each occurrence inside): its own placements leave it where
/// it was inserted (the identity), the path to the part's pin (3 cm up in
/// the part) puts the pin turned a quarter about x at (1, -1, 0) cm, and a
/// path to an occurrence the part does not have says nothing.
fn placed_inside_dump() -> Dump {
    let identity = json!([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let pin = json!([
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0, -1.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let elsewhere = json!([
        [1.0, 0.0, 0.0, 7.0],
        [0.0, 1.0, 0.0, 7.0],
        [0.0, 0.0, 1.0, 7.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let step = |t: &Value| json!([{"index": 0, "object_id": 50, "transform": t}]);
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "assembly.f3d"},
        "document": {"name": "Assembly", "root_component": "Assembly"},
        "components": [{"name": "Assembly", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [{
            "transform": identity,
            "isReferencedComponent": true,
            "children": [],
            "_f3d": {"object_id": 10, "component_object": 1, "external_key": "00000000000000aa",
                     "external_document": PART_URN,
                     "guids": ["c0ffee00-0000-4000-8000-0000000000a1"],
                     "placements": step(&identity),
                     "inside_placements": [
                         {"inner": [999], "placements": step(&elsewhere)},
                         {"inner": [80], "placements": step(&pin)}
                     ]}
        }],
        "timeline": {"items": [{
            "index": 0, "name": "Component Insert1", "objectType": "ComponentInsert",
            "_f3d": {"component": 1, "object_id": 50}
        }]},
        "_f3d": {"external_documents": [{"key": "00000000000000aa", "urn": PART_URN, "version": 1}]}
    }))
}

#[test]
fn an_occurrence_placed_along_paths_inside_it_takes_their_placement() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    assert_eq!(part_report.components.occurrence_objects.len(), 1);
    let dump = placed_inside_dump();
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let placed = |sources: Option<&HashMap<String, Referenced<'_, MockKernel>>>| {
        let mut doc = Document::new(MockKernel::default());
        let report = crate::import_design_with(
            &mut doc,
            &dump,
            &mut NoGeometry,
            &Options::default(),
            sources,
        );
        let o = report.components.occurrence_objects[&10];
        doc.assembly().occurrence(o).unwrap().transform
    };
    // The part's own placement: the pin's with the pin's 3 cm taken off,
    // within 1e-6 mm.
    let t = placed(Some(&sources));
    let want_linear = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
    for (row, want_row) in t.linear.iter().zip(want_linear.iter()) {
        for (got, want) in row.iter().zip(want_row.iter()) {
            assert!((got - want).abs() < 1e-9, "{t:?}");
        }
    }
    let want = [10.0, 20.0, 0.0];
    assert!(
        (0..3).all(|i| (t.translation[i] - want[i]).abs() < 1e-6),
        "{t:?}"
    );
    // Without the part's file the paths inside cannot be undone: the
    // occurrence stays where its own placements put it.
    let t = placed(None);
    assert!(
        t.translation.iter().all(|v| v.abs() < 1e-6) && (t.linear[1][1] - 1.0).abs() < 1e-9,
        "{t:?}"
    );
}

#[test]
fn a_grounded_occurrence_placed_along_paths_inside_it_takes_their_placement() {
    // mitcad#2449: the shell of an assembly, a component of another
    // document grounded in the design, placed only along the paths inside
    // it, stayed at the identity of its insert (grounded occurrences were
    // not placed), every part in it off by the shell's placement.
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let mut v = serde_json::to_value(placed_inside_dump()).unwrap();
    v["occurrences"][0]["isGrounded"] = json!(true);
    let dump = dump(v);
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let placed = |sources: Option<&HashMap<String, Referenced<'_, MockKernel>>>| {
        let mut doc = Document::new(MockKernel::default());
        let report = crate::import_design_with(
            &mut doc,
            &dump,
            &mut NoGeometry,
            &Options::default(),
            sources,
        );
        let o = report.components.occurrence_objects[&10];
        let occurrence = doc.assembly().occurrence(o).unwrap();
        (
            occurrence.transform,
            occurrence.grounded,
            report.warnings.clone(),
        )
    };
    // Where the paths inside put it, as when it is not grounded, and
    // still grounded.
    let (t, grounded, warnings) = placed(Some(&sources));
    assert!(grounded, "{warnings:?}");
    let want_linear = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
    for (row, want_row) in t.linear.iter().zip(want_linear.iter()) {
        for (got, want) in row.iter().zip(want_row.iter()) {
            assert!((got - want).abs() < 1e-9, "{t:?} {warnings:?}");
        }
    }
    let want = [10.0, 20.0, 0.0];
    assert!(
        (0..3).all(|i| (t.translation[i] - want[i]).abs() < 1e-6),
        "{t:?} {warnings:?}"
    );
    assert!(
        !warnings.iter().any(|w| w.contains("is grounded")),
        "{warnings:?}"
    );
    // Without the part's file it stays where it is stored, grounded.
    let (t, grounded, _) = placed(None);
    assert!(grounded);
    assert!(
        t.translation.iter().all(|v| v.abs() < 1e-6) && (t.linear[1][1] - 1.0).abs() < 1e-9,
        "{t:?}"
    );
}

/// A design that places a level inside a copy otherwise than the other
/// document does (mitcad#2492: an assembly of an older layout whose wheel
/// the other document leaves where it was inserted; a lift arm the shell
/// placing it leaves elsewhere): the part has two pins (3 and 6 cm up),
/// the paths the design stores through its occurrence put the first where
/// the part has it and the second 9 cm up. The second pin's occurrence in
/// the copy is placed there (a position inside the copy at the end of the
/// timeline); the first keeps its place and makes none. Before, the paths
/// gave only the occurrence's own placement, and the second pin stayed at
/// 6 cm.
#[test]
fn the_paths_through_an_occurrence_place_the_levels_inside_its_copy() {
    let mut v = serde_json::to_value(part_dump()).unwrap();
    let pin = |id: u64, z: f64, guid: &str| {
        json!({
            "component": "Pin",
            "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, z],
                          [0.0, 0.0, 0.0, 1.0]],
            "children": [],
            "_f3d": {"object_id": id, "component_object": 5, "guids": [guid]}
        })
    };
    v["occurrences"] = json!([
        pin(80, 3.0, "c0ffee00-0000-4000-8000-0000000000b1"),
        pin(81, 6.0, "c0ffee00-0000-4000-8000-0000000000b2")
    ]);
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &dump(v));
    assert_eq!(part_report.components.occurrence_objects.len(), 2);
    let up = |z: f64| {
        json!([{"index": 0, "object_id": 50, "transform": [
            [1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]]}])
    };
    let mut a = serde_json::to_value(placed_inside_dump()).unwrap();
    a["occurrences"][0]["_f3d"]["inside_placements"] = json!([
        {"inner": [80], "placements": up(3.0)},
        {"inner": [81], "placements": up(9.0)}
    ]);
    let assembly = dump(a);
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let positions = crate::references::inside_positions(
        &assembly,
        &crate::components::Components::default(),
        &sources,
        &HashMap::new(),
        &[],
    );
    // (Without the design's occurrences no path starts.)
    assert!(positions.is_empty(), "{positions:?}");
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    // One position, for the second pin.
    let inside: Vec<_> = report
        .components
        .positions_inside
        .iter()
        .filter(|p| p.index == crate::references::INSIDE_PLACEMENTS_INDEX)
        .collect();
    assert_eq!(inside.len(), 1, "{inside:?}\n{text}");
    assert_eq!(
        inside[0].inner,
        vec!["c0ffee00-0000-4000-8000-0000000000b2".to_owned()]
    );
    let z = |guid: &str| {
        let o = report.components.occurrence_guids[guid]
            .iter()
            .filter_map(|o| doc.assembly().occurrence(*o))
            .find(|o| !o.parent.is_root())
            .unwrap_or_else(|| panic!("the copy's occurrence of {guid}\n{text}"));
        o.transform.translation[2]
    };
    assert!(
        (z("c0ffee00-0000-4000-8000-0000000000b1") - 30.0).abs() < 1e-6,
        "{text}"
    );
    assert!(
        (z("c0ffee00-0000-4000-8000-0000000000b2") - 90.0).abs() < 1e-6,
        "{text}"
    );
}

#[test]
fn the_copies_of_a_document_show_its_sketches_as_its_import_does() {
    // mitcad#2449: the copies of another document's design showed the
    // sketches the document's own import hides (a light bulb that
    // differs from the default was not copied). Here the part's file
    // shows its block's sketch, which its extrusion uses (hidden by
    // default).
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let sketch = part
        .features()
        .find(|f| matches!(f.def, FeatureDef::Sketch(_)))
        .map(|f| f.uid)
        .expect("the part's sketch");
    assert_eq!(part.feature_shown(sketch), Some(false));
    part.set_feature_visible(sketch, true).unwrap();

    let mut doc = Document::new(MockKernel::default());
    let mut report = import(&mut doc, &assembly_dump());
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let outcome = link_references(&mut doc, &mut report, &sources);
    assert!(outcome.failed.is_empty(), "{outcome:?}");
    // Two copies of the part (the occurrences are arranged differently
    // inside), each with the sketch shown.
    let copies: Vec<FeatureUid> = doc
        .features()
        .filter(|f| f.component != ComponentUid::ROOT && matches!(f.def, FeatureDef::Sketch(_)))
        .map(|f| f.uid)
        .collect();
    assert_eq!(copies.len(), 2, "{copies:?}");
    for copy in &copies {
        assert_eq!(doc.feature_shown(*copy), Some(true), "{copy}");
    }
    // The report counts them: none differs from the part's import.
    assert!(report.light_bulbs.copied >= 2, "{:?}", report.light_bulbs);
    assert_eq!(
        report.light_bulbs.copies_differ, 0,
        "{:?}",
        report.light_bulbs
    );
    assert!(
        report
            .text()
            .contains("shown or hidden otherwise than in their documents"),
        "{}",
        report.text()
    );
}

const MID_URN: &str = "urn:mitcad.test:fs.file:vf.mid?version=1";

/// Paths that go on more than one document deep (mitcad#2528: the board
/// inside the electronics stack, the bearings inside the lift system inside
/// the shell). Three documents: the part (a pin 3 cm up), a middle
/// assembly placing the part 1 cm along x and two plates of its own, and a
/// design placing the middle assembly. The design's paths through it keep
/// the plates where the middle assembly has them (its own placement), move
/// the part to 2 cm along x, and leave the pin where the middle assembly
/// has it (1 cm along x, 3 cm up). The path to the pin names the part by
/// the middle assembly's object id and the pin by the part's: it is
/// resolved through the middle assembly's import (`object_guids`, which
/// knows the part's), and kept though the pin is where the middle assembly
/// has it, because the part above it moves. Before, the path was not
/// resolved and the pin moved with the part, 1 cm away from the file's
/// place.
#[test]
fn the_paths_more_than_one_document_deep_place_the_levels_there() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let pin_guid = "c0ffee00-0000-4000-8000-0000000000b1";
    assert_eq!(
        part_report.components.object_guids.occurrences[&80].guid,
        pin_guid
    );
    let stored = HashMap::new();
    let part_sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: Some(part_report.components.object_guids.clone()),
        },
    )]);
    let moved = |x: f64, y: f64, z: f64| {
        json!([
            [1.0, 0.0, 0.0, x],
            [0.0, 1.0, 0.0, y],
            [0.0, 0.0, 1.0, z],
            [0.0, 0.0, 0.0, 1.0]
        ])
    };
    let step = |t: Value| json!([{"index": 0, "object_id": 50, "transform": t}]);
    let plate = |id: u64, y: f64, guid: &str| {
        json!({
            "component": "Plate",
            "transform": moved(0.0, y, 0.0),
            "children": [],
            "_f3d": {"object_id": id, "component_object": 6, "guids": [guid]}
        })
    };
    let part_guid = "c0ffee00-0000-4000-8000-0000000000c1";
    let middle = dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "middle.f3d"},
        "document": {"name": "Middle", "root_component": "Middle"},
        "components": [{"name": "Middle", "is_root": true, "_f3d": {"object_id": 1}},
                       {"name": "Plate", "_f3d": {"object_id": 6}}],
        "occurrences": [
            {
                "transform": moved(1.0, 0.0, 0.0),
                "isReferencedComponent": true,
                "children": [],
                "_f3d": {"object_id": 20, "component_object": 1,
                         "external_key": "00000000000000aa", "external_document": PART_URN,
                         "guids": [part_guid], "placements": step(moved(1.0, 0.0, 0.0))}
            },
            plate(21, 5.0, "c0ffee00-0000-4000-8000-0000000000c2"),
            plate(22, 9.0, "c0ffee00-0000-4000-8000-0000000000c3")
        ],
        "timeline": {"items": [{
            "index": 0, "name": "Component Insert1", "objectType": "ComponentInsert",
            "_f3d": {"component": 1, "object_id": 50}
        }]},
        "_f3d": {"external_documents": [{"key": "00000000000000aa", "urn": PART_URN, "version": 1}]}
    }));
    let mut mid = Document::new(MockKernel::default());
    let mid_report = crate::import_design_with(
        &mut mid,
        &middle,
        &mut NoGeometry,
        &Options::default(),
        Some(&part_sources),
    );
    // The middle assembly knows its part's occurrence by its object id, and
    // the pin inside it by the part's.
    let level = &mid_report.components.object_guids.occurrences[&20];
    assert_eq!(level.guid, part_guid, "{}", mid_report.text());
    let inside = level.inside.as_ref().expect("the part's object ids");
    assert_eq!(inside.occurrences[&80].guid, pin_guid);
    assert!(
        mid_report.components.object_guids.occurrences[&21]
            .inside
            .is_none()
    );

    let sources = HashMap::from([(
        MID_URN.to_owned(),
        Referenced {
            document: &mid,
            occurrence_guids: &mid_report.components.occurrence_guids,
            occurrence_objects: &mid_report.components.occurrence_objects,
            name: "Middle".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: Some(mid_report.components.object_guids.clone()),
        },
    )]);
    let design = dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "design.f3d"},
        "document": {"name": "Design", "root_component": "Design"},
        "components": [{"name": "Design", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [{
            "transform": moved(0.0, 0.0, 0.0),
            "isReferencedComponent": true,
            "children": [],
            "_f3d": {"object_id": 10, "component_object": 1, "external_key": "00000000000000bb",
                     "external_document": MID_URN,
                     "guids": ["c0ffee00-0000-4000-8000-0000000000a1"],
                     "placements": step(moved(0.0, 0.0, 0.0)),
                     "inside_placements": [
                         {"inner": [21], "placements": step(moved(0.0, 5.0, 0.0))},
                         {"inner": [22], "placements": step(moved(0.0, 9.0, 0.0))},
                         {"inner": [20], "placements": step(moved(2.0, 0.0, 0.0))},
                         {"inner": [20, 80], "placements": step(moved(1.0, 0.0, 3.0))}
                     ]}
        }],
        "timeline": {"items": [{
            "index": 0, "name": "Component Insert1", "objectType": "ComponentInsert",
            "_f3d": {"component": 1, "object_id": 50}
        }]},
        "_f3d": {"external_documents": [{"key": "00000000000000bb", "urn": MID_URN, "version": 1}]}
    }));
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &design,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    // Two positions: the part, and the pin below it (where the middle
    // assembly has it, but its part moves); none for the plates.
    let mut inside: Vec<Vec<String>> = report
        .components
        .positions_inside
        .iter()
        .filter(|p| p.index == crate::references::INSIDE_PLACEMENTS_INDEX)
        .map(|p| p.inner.clone())
        .collect();
    inside.sort();
    assert_eq!(
        inside,
        vec![
            vec![part_guid.to_owned()],
            vec![part_guid.to_owned(), pin_guid.to_owned()]
        ],
        "{text}"
    );
    let local = |guid: &str| {
        let o = report.components.occurrence_guids[guid]
            .iter()
            .filter_map(|o| doc.assembly().occurrence(*o))
            .find(|o| !o.parent.is_root())
            .unwrap_or_else(|| panic!("the copy's occurrence of {guid}\n{text}"));
        o.transform.translation
    };
    // The part 2 cm along x in the middle assembly's copy, the pin 1 cm
    // back from it and 3 cm up: 1 cm along x in the design, as the file
    // has it (2 cm before).
    let at = local(part_guid);
    assert!(
        (at[0] - 20.0).abs() < 1e-6 && at[1].abs() < 1e-6 && at[2].abs() < 1e-6,
        "{at:?}\n{text}"
    );
    let at = local(pin_guid);
    assert!(
        (at[0] + 10.0).abs() < 1e-6 && at[1].abs() < 1e-6 && (at[2] - 30.0).abs() < 1e-6,
        "{at:?}\n{text}"
    );
}

/// The part of [`the_paths_through_an_occurrence_place_the_levels_inside_its_copy`]:
/// two pins, 3 and 6 cm up, the second grounded where `grounded`.
fn two_pin_part(grounded: bool) -> (Document<MockKernel>, DesignReport) {
    let mut v = serde_json::to_value(part_dump()).unwrap();
    let pin = |id: u64, z: f64, guid: &str, grounded: bool| {
        json!({
            "component": "Pin",
            "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, z],
                          [0.0, 0.0, 0.0, 1.0]],
            "isGrounded": grounded,
            "children": [],
            "_f3d": {"object_id": id, "component_object": 5, "guids": [guid]}
        })
    };
    v["occurrences"] = json!([
        pin(80, 3.0, "c0ffee00-0000-4000-8000-0000000000b1", false),
        pin(81, 6.0, "c0ffee00-0000-4000-8000-0000000000b2", grounded)
    ]);
    let mut part = Document::new(MockKernel::default());
    let report = import(&mut part, &dump(v));
    assert_eq!(report.components.occurrence_objects.len(), 2);
    (part, report)
}

/// The assembly of [`placed_inside_dump`] whose paths through the part's
/// occurrence put the first pin 3 cm up and the second `second` cm up.
fn two_pin_assembly(second: f64) -> Dump {
    let up = |z: f64| {
        json!([{"index": 0, "object_id": 50, "transform": [
            [1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]]}])
    };
    let mut a = serde_json::to_value(placed_inside_dump()).unwrap();
    a["occurrences"][0]["_f3d"]["inside_placements"] = json!([
        {"inner": [80], "placements": up(3.0)},
        {"inner": [81], "placements": up(second)}
    ]);
    dump(a)
}

/// The sources of a design that inserts the part `part` (its import's
/// `report`).
fn part_sources<'a>(
    part: &'a Document<MockKernel>,
    report: &'a DesignReport,
    stored: &'a HashMap<String, BodyUid>,
) -> HashMap<String, Referenced<'a, MockKernel>> {
    HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: part,
            occurrence_guids: &report.components.occurrence_guids,
            occurrence_objects: &report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )])
}

/// The occurrence of the part's copy that `guid` names in `doc` (the one
/// not at the top), with whether it is grounded and its placement in its
/// parent at the end of the timeline.
fn copied_level(
    doc: &Document<MockKernel>,
    report: &DesignReport,
    guid: &str,
) -> (bool, mitcad_model::Transform) {
    let text = report.text();
    report.components.occurrence_guids[guid]
        .iter()
        .filter_map(|o| doc.assembly().occurrence(*o))
        .find(|o| !o.parent.is_root())
        .map(|o| {
            let at = doc.placement(o.uid).unwrap_or(o.transform);
            (o.grounded, at)
        })
        .unwrap_or_else(|| panic!("the copy's occurrence of {guid}\n{text}"))
}

/// mitcad#2731: the design's paths through a copy put levels grounded in
/// their own document elsewhere (a wheel assembly's side parts, a wheel's
/// hub, a planetary gear's sun gear, 2.8 to 19 mm from where their
/// documents have them). The position the paths give at the end places a
/// grounded level too: a Move feature after the timeline, in the level's
/// parent, moves it there and keeps it grounded (its stored transform
/// stays its document's). Here the second pin is grounded in the part and
/// the design's path puts it 9 cm up: it is there at the end, still
/// grounded; the first pin keeps its place. Before, the position was left
/// out ("a position of a grounded occurrence") and the pin stayed 6 cm up.
#[test]
fn a_grounded_level_inside_a_copy_takes_the_placement_of_the_paths_through_it() {
    let (part, part_report) = two_pin_part(true);
    let assembly = two_pin_assembly(9.0);
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let _stats = doc.recompute();
    let (grounded, t) = copied_level(&doc, &report, "c0ffee00-0000-4000-8000-0000000000b2");
    assert!(grounded, "{text}");
    assert!((t.translation[2] - 90.0).abs() < 1e-6, "{t:?}\n{text}");
    let (_, t) = copied_level(&doc, &report, "c0ffee00-0000-4000-8000-0000000000b1");
    assert!((t.translation[2] - 30.0).abs() < 1e-6, "{t:?}\n{text}");
    let link = &report.components.link;
    assert!(
        !link
            .positions_left_out
            .contains_key("a position of a grounded occurrence"),
        "{:?}\n{text}",
        link.positions_left_out
    );
    assert_eq!(link.positions, 1, "{link:?}\n{text}");
    // A Move of the pin in the part's copy, its stored transform the
    // part's.
    let pin = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b2"]
        .iter()
        .filter_map(|o| doc.assembly().occurrence(*o))
        .find(|o| !o.parent.is_root())
        .expect("the copy's pin");
    assert!((pin.transform.translation[2] - 60.0).abs() < 1e-6, "{text}");
    let moves: Vec<_> = doc
        .features()
        .filter(
            |f| matches!(&f.def, FeatureDef::MoveOccurrence(m) if m.occurrences == vec![pin.uid]),
        )
        .collect();
    assert_eq!(moves.len(), 1, "{text}");
    assert_eq!(moves[0].component, pin.parent);
}

/// The part of [`two_pin_part`] with its second pin grounded and a rigid
/// as-built joint of its first pin to it, where they are (3 cm below it).
fn joined_two_pin_part() -> (Document<MockKernel>, DesignReport) {
    let (mut part, report) = two_pin_part(true);
    let first = report.components.occurrence_objects[&80];
    let second = report.components.occurrence_objects[&81];
    let def: FeatureDef<mitcad_model::ValueInput> = serde_json::from_value(json!({
        "type": "as_built_joint", "kind": "rigid",
        "a": first.to_string(), "b": second.to_string(),
        "relative": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, -30.0]]
    }))
    .expect("an as-built joint");
    part.add_feature_to(&def, None, None)
        .expect("the part's as-built joint");
    let _stats = part.recompute();
    let at = part.placement(first).expect("the first pin's placement");
    assert!(
        (at.translation[2] - 30.0).abs() < 1e-6,
        "the joint holds where the pins are: {at:?}"
    );
    (part, report)
}

/// The copied part's as-built joint in `doc` and whether it is suppressed.
fn copied_joint(doc: &Document<MockKernel>) -> (FeatureUid, bool) {
    doc.features()
        .find(|f| matches!(f.def, FeatureDef::AsBuiltJoint(_)))
        .map(|f| (f.uid, f.suppressed))
        .expect("the copy's as-built joint")
}

/// mitcad#2731: a grounded level the design's paths move, joined by its own
/// document's joint to a level the design leaves where the document has
/// it. Placed before the replay (mitcad#2597), the copied joint, solved
/// with the grounded level where the design puts it, carried the joined
/// level along (a wheel's hub took the wheel's bearings with it by the
/// wheel's own as-built joints, and the assembly's joints on those
/// bearings no longer held); leaving such joints out let a bearing fall
/// back to a stored place 103 mm off, and the assembly's joint on it moved
/// the whole wheel. The level now moves after the timeline: the copied
/// joint is solved where its document has the level and stays as it is.
/// Here the part's first pin is joined to its grounded second pin 3 cm
/// below it; the design moves the second pin to 9 cm and leaves the first
/// at 3 cm: the joint stays, the first pin stays at 3 cm (it went to 6 cm
/// with the joint solved after the move), the second is at 9 cm.
#[test]
fn a_copied_joint_on_a_grounded_level_is_solved_before_the_level_moves() {
    let (part, part_report) = joined_two_pin_part();
    let assembly = two_pin_assembly(9.0);
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let _stats = doc.recompute();
    let (joint, suppressed) = copied_joint(&doc);
    assert!(!suppressed, "{text}");
    assert!(
        doc.status(joint).is_none_or(|s| s.is_ok()),
        "{:?}",
        doc.status(joint)
    );
    let (grounded, t) = copied_level(&doc, &report, "c0ffee00-0000-4000-8000-0000000000b2");
    assert!(grounded, "{text}");
    assert!((t.translation[2] - 90.0).abs() < 1e-6, "{t:?}\n{text}");
    let (_, t) = copied_level(&doc, &report, "c0ffee00-0000-4000-8000-0000000000b1");
    assert!((t.translation[2] - 30.0).abs() < 1e-6, "{t:?}\n{text}");
}

/// mitcad#2731: where the design's paths move a grounded level and the
/// level its document joins to it together, they move the whole copy: the
/// copy's occurrence takes the paths' common placement (`outer_placements`),
/// the levels inside keep their document's placements, and the copied joint
/// holds. Here the design's paths put the first pin at 6 cm and the
/// grounded second at 9 cm (3 cm apart, as the joint has them, each 3 cm
/// above the part's): the part's occurrence is 3 cm up, no position inside
/// is made, both pins are where the paths put them in the design, and the
/// joint stays and does not fail. (bundle-dev-197: the test first expected
/// the pins moved inside the copy, as positions inside would do.)
#[test]
fn a_copied_joint_holds_where_the_paths_move_the_whole_copy() {
    let (part, part_report) = joined_two_pin_part();
    let mut a = serde_json::to_value(two_pin_assembly(9.0)).unwrap();
    a["occurrences"][0]["_f3d"]["inside_placements"][0]["placements"][0]["transform"][2][3] =
        json!(6.0);
    let assembly = dump(a);
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let _stats = doc.recompute();
    let (joint, suppressed) = copied_joint(&doc);
    assert!(!suppressed, "{text}");
    let features = feature_summary(&doc);
    assert!(
        doc.status(joint).is_none_or(|s| s.is_ok()),
        "{:?}\n{features}",
        doc.status(joint)
    );
    // No position inside: the part's occurrence takes the paths' placement.
    assert_eq!(report.components.link.positions, 0, "{text}\n{features}");
    let outer = report.components.occurrence_objects[&10];
    let up = doc
        .placement(outer)
        .expect("the part's occurrence")
        .translation[2];
    assert!((up - 30.0).abs() < 1e-6, "{up}\n{text}\n{features}");
    // Each pin where the paths put it in the design.
    let world = |guid: &str| {
        let pin = report.components.occurrence_guids[guid]
            .iter()
            .filter_map(|o| doc.assembly().occurrence(*o))
            .find(|o| !o.parent.is_root())
            .unwrap_or_else(|| panic!("the copy's occurrence of {guid}\n{text}"))
            .uid;
        doc.path_transform(&[outer, pin]).translation[2]
    };
    let z = world("c0ffee00-0000-4000-8000-0000000000b2");
    assert!((z - 90.0).abs() < 1e-6, "{z}\n{text}\n{features}");
    let z = world("c0ffee00-0000-4000-8000-0000000000b1");
    assert!((z - 60.0).abs() < 1e-6, "{z}\n{text}\n{features}");
}

/// Each feature of `doc` in timeline order with its component, definition
/// and status, for a failing assertion's message.
fn feature_summary(doc: &Document<MockKernel>) -> String {
    doc.features()
        .map(|f| {
            format!(
                "{} {} in {:?}: {:?} -> {:?}",
                f.uid,
                f.name,
                f.component,
                f.def,
                doc.status(f.uid)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// mitcad#2597: a wheel of another document moves its tyre and a bearing
/// with captured positions of its own, away from their stored places; the
/// design's paths through the wheel's copy put them back on the axle, at
/// their stored places. The test whether a path's level is where the other
/// document has it compared the path with the stored transform, so those
/// paths made no position and the copy kept the wheel's own positions (25
/// to 89 mm off). Here the part's own captured position moves the second
/// pin from 6 to 7.5 cm, and the design's path puts it at 6 cm: a position
/// inside the copy puts it there at the end.
#[test]
fn a_path_to_a_level_the_other_document_moves_from_its_stored_place_places_it() {
    let (mut part, part_report) = two_pin_part(false);
    let pin = part_report.components.occurrence_objects[&81];
    part.capture_positions(&[(pin, mitcad_model::Transform::translation([0.0, 0.0, 75.0]))])
        .expect("the part's captured position");
    let _stats = part.recompute();
    let moved = part.placement(pin).expect("the pin's placement");
    assert!(
        (moved.translation[2] - 75.0).abs() < 1e-6,
        "the part's own position moves the pin: {moved:?}"
    );
    assert!(
        (part
            .assembly()
            .occurrence(pin)
            .unwrap()
            .transform
            .translation[2]
            - 60.0)
            .abs()
            < 1e-6,
        "the pin's stored transform stays"
    );
    let assembly = two_pin_assembly(6.0);
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    // One position, for the second pin (the first is where the part has
    // it, stored and at its end).
    let inside: Vec<_> = report
        .components
        .positions_inside
        .iter()
        .filter(|p| p.index == crate::references::INSIDE_PLACEMENTS_INDEX)
        .collect();
    assert_eq!(inside.len(), 1, "{inside:?}\n{text}");
    assert_eq!(
        inside[0].inner,
        vec!["c0ffee00-0000-4000-8000-0000000000b2".to_owned()]
    );
    assert!(
        (inside[0].placement.translation[2] - 60.0).abs() < 1e-6,
        "{inside:?}"
    );
    // At the end of the design's timeline the copy's pin is 6 cm up.
    let _stats = doc.recompute();
    let o = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b2"]
        .iter()
        .filter_map(|o| doc.assembly().occurrence(*o))
        .find(|o| !o.parent.is_root())
        .unwrap_or_else(|| panic!("the copy's pin\n{text}"))
        .uid;
    let at = doc.placement(o).expect("the copy's pin's placement");
    assert!((at.translation[2] - 60.0).abs() < 1e-6, "{at:?}\n{text}");
}

/// mitcad#2597: the positions inside a copy are worked out against the
/// design's placements, so where the paths put the occurrence elsewhere
/// than the design stores it, the other document's stored placements (not
/// its end placements) decide whether a level is there, as before the end
/// placements were taken. Here the assembly stores the part's
/// occurrence 1 cm up while its paths put it at the identity: the second
/// pin, which the part's own position moves to 7.5 cm, makes no position.
#[test]
fn a_copy_placed_otherwise_than_its_paths_say_keeps_the_stored_test() {
    let (mut part, part_report) = two_pin_part(false);
    let pin = part_report.components.occurrence_objects[&81];
    part.capture_positions(&[(pin, mitcad_model::Transform::translation([0.0, 0.0, 75.0]))])
        .expect("the part's captured position");
    let _stats = part.recompute();
    let mut a = serde_json::to_value(two_pin_assembly(6.0)).unwrap();
    a["occurrences"][0]["transform"][2][3] = json!(1.0);
    let assembly = dump(a);
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let inside: Vec<_> = report
        .components
        .positions_inside
        .iter()
        .filter(|p| p.index == crate::references::INSIDE_PLACEMENTS_INDEX)
        .collect();
    assert!(inside.is_empty(), "{inside:?}\n{}", report.text());
}

/// mitcad#2848: the file can keep the occurrence's own stored transform
/// (its insert's) as the last placement of a path through it, which is
/// then no placement of the path's level (a wheel assembly's second side
/// assembly, put at the design's origin, 136.6 mm from the joint on it,
/// where the STEP export has it where the wheel assembly's document does).
/// Here the assembly stores the part's occurrence at the identity, its
/// path to the first pin puts the occurrence 5 cm up, and its path to the
/// second pin ends at the identity: the second pin stays 6 cm up in the
/// part's copy (11 cm in the design), no position puts it at the origin,
/// and the occurrence's placement is the first path's.
#[test]
fn a_path_ending_at_the_occurrences_stored_transform_does_not_place_its_level() {
    let (part, part_report) = two_pin_part(false);
    let identity = json!([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let up = json!([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 8.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let mut a = serde_json::to_value(placed_inside_dump()).unwrap();
    a["occurrences"][0]["_f3d"]["inside_placements"] = json!([
        {"inner": [80], "placements": [{"index": 0, "object_id": 50, "transform": up}]},
        {"inner": [81], "placements": [{"index": 0, "object_id": 50, "transform": identity}]}
    ]);
    let assembly = dump(a);
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let inside: Vec<_> = report
        .components
        .positions_inside
        .iter()
        .filter(|p| p.index == crate::references::INSIDE_PLACEMENTS_INDEX)
        .collect();
    assert!(inside.is_empty(), "{inside:?}\n{text}");
    let _stats = doc.recompute();
    let outer = report.components.occurrence_objects[&10];
    let at = doc.placement(outer).expect("the part's occurrence");
    assert!((at.translation[2] - 50.0).abs() < 1e-6, "{at:?}\n{text}");
    let (_, t) = copied_level(&doc, &report, "c0ffee00-0000-4000-8000-0000000000b2");
    assert!((t.translation[2] - 60.0).abs() < 1e-6, "{t:?}\n{text}");
}

/// mitcad#2848: where the paths through an occurrence part ways, the group
/// that leaves it where its own last stored placement does wins over a
/// larger one. The paths into a wheel go on with the wheel's spin on its
/// axle; taken off as the wheel's stored placement, five of them turned the
/// whole wheel assembly about the axle, and the two paths that end where
/// the occurrence's own placements do were outvoted. Here the occurrence
/// stores itself 5 cm up; two paths (one to each pin) end turned a quarter
/// about z, and a third, to the first pin, ends unturned, 8 cm up: the
/// occurrence comes in 5 cm up, unturned. Before, the two turned it.
#[test]
fn the_paths_that_end_where_the_occurrence_stores_itself_place_it() {
    let (part, part_report) = two_pin_part(false);
    let at = |z: f64, turned: bool| {
        let (c, s) = if turned { (0.0, 1.0) } else { (1.0, 0.0) };
        json!([{"index": 0, "object_id": 50, "transform": [
            [c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]]}])
    };
    let mut a = serde_json::to_value(placed_inside_dump()).unwrap();
    a["occurrences"][0]["_f3d"]["placements"] = at(5.0, false);
    a["occurrences"][0]["_f3d"]["inside_placements"] = json!([
        {"inner": [80], "placements": at(8.0, true)},
        {"inner": [81], "placements": at(11.0, true)},
        {"inner": [80], "placements": at(8.0, false)}
    ]);
    let assembly = dump(a);
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let o = report.components.occurrence_objects[&10];
    let t = doc.assembly().occurrence(o).unwrap().transform;
    assert!((t.translation[2] - 50.0).abs() < 1e-6, "{t:?}\n{text}");
    assert!(
        (t.linear[0][0] - 1.0).abs() < 1e-9 && (t.linear[1][1] - 1.0).abs() < 1e-9,
        "{t:?}\n{text}"
    );
}

/// The sub-assembly with an as-built joint of its own: the pin inside the
/// part's second occurrence joined to the part's first occurrence, as the
/// file names the pin (by the GUID the part's occurrence carries).
fn joined_sub_dump() -> Dump {
    let mut v = serde_json::to_value(sub_dump()).unwrap();
    v["timeline"]["items"] = json!([{
        "index": 0, "name": "As-built1", "objectType": "AsBuiltJoint",
        "_f3d": {"component": 1},
        "detail": {
            "occurrenceOne": {"kind": "occurrence", "_f3d": {
                "path": [21, null],
                "path_guids": ["c0ffee00-0000-4000-8000-0000000000a2",
                               "C0FFEE00-0000-4000-8000-0000000000B1"],
                "context_component": 1}},
            "occurrenceTwo": {"kind": "occurrence", "_f3d": {
                "path": [20], "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1"],
                "context_component": 1}},
            "geometry": null,
            "jointMotion": {"_type": "RigidJointMotion",
                            "_f3d": {"type_code": 11, "values": []}}
        }
    }]);
    dump(v)
}

#[test]
fn a_joint_into_an_occurrence_given_a_copy_names_the_copy() {
    // mitcad#2705: the sub-assembly's own joint reaches into the part's
    // second occurrence, which the assembly that places the sub-assembly
    // gives a copy of the part (its positions arrange the pin inside each
    // occurrence differently). Before, the copied joint kept the original
    // part's pin after the copied level ("Pin:1 is placed in Part, not in
    // Part (1)") and failed on recompute.
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let stored = HashMap::new();
    let part_sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut sub = Document::new(MockKernel::default());
    let sub_report = crate::import_design_with(
        &mut sub,
        &joined_sub_dump(),
        &mut NoGeometry,
        &Options::default(),
        Some(&part_sources),
    );
    assert_eq!(sub_report.joints.as_built, 1, "{}", sub_report.text());
    let sources = HashMap::from([(
        SUB_URN.to_owned(),
        Referenced {
            document: &sub,
            occurrence_guids: &sub_report.components.occurrence_guids,
            occurrence_objects: &sub_report.components.occurrence_objects,
            name: "Sub".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &nested_dump(),
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    assert_eq!(report.components.copies, 1, "{}", report.text());
    doc.recompute();
    // The copied joint: its path into the pin goes through the part's
    // occurrence into the pin of the component that occurrence places.
    let joint = doc
        .features()
        .find(|f| matches!(f.def, FeatureDef::AsBuiltJoint(_)))
        .expect("the sub-assembly's joint, copied");
    let FeatureDef::AsBuiltJoint(def) = &joint.def else {
        unreachable!()
    };
    let a = doc.assembly();
    let inner: Vec<&Vec<OccurrenceUid>> = [&def.a.0, &def.b.0]
        .into_iter()
        .filter(|p| p.len() == 2)
        .collect();
    assert_eq!(inner.len(), 1, "{def:?}");
    let (outer, pin) = (inner[0][0], inner[0][1]);
    assert_eq!(
        a.occurrence(pin).unwrap().parent,
        a.occurrence(outer).unwrap().component,
        "{} in {}",
        a.occurrence_name(pin),
        a.occurrence_name(outer)
    );
    // The part's two occurrences place two components (the one the joint
    // goes through got a copy), and the joint recomputes.
    let other: Vec<&Vec<OccurrenceUid>> = [&def.a.0, &def.b.0]
        .into_iter()
        .filter(|p| p.len() == 1)
        .collect();
    assert_eq!(other.len(), 1, "{def:?}");
    assert_ne!(
        a.occurrence(other[0][0]).unwrap().component,
        a.occurrence(outer).unwrap().component
    );
    assert!(
        doc.status(joint.uid).is_some_and(|s| s.error().is_none()),
        "{:?}",
        doc.status(joint.uid)
    );
}

/// mitcad#2731: a design's own captured position puts a level inside a copy
/// elsewhere earlier in its timeline (a planetary assembly's captured
/// position put its input gear 13 mm off the motor's axis), while the path
/// the design stores through the copy, where the file leaves the level at
/// its end, has it where the other document has it. The path was taken as
/// "there" and made no position, so the captured position stayed the last
/// word. It now makes the position after the timeline. Here the part has
/// its second pin 6 cm up, the design's captured position puts it 7.5 cm
/// up, and the path puts it 6 cm up: at the end it is 6 cm up.
#[test]
fn a_path_to_a_level_the_design_captured_elsewhere_places_it_at_the_end() {
    let (part, part_report) = two_pin_part(false);
    let mut a = serde_json::to_value(two_pin_assembly(6.0)).unwrap();
    a["timeline"]["items"].as_array_mut().unwrap().push(json!({
        "index": 1, "name": "Position1", "objectType": "Snapshot",
        "detail": {"positions": [{
            "occurrence": {"kind": "occurrence", "_f3d": {
                "path": [10, null],
                "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1",
                               "C0FFEE00-0000-4000-8000-0000000000B2"],
                "context_component": 1}},
            "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 7.5],
                          [0.0, 0.0, 0.0, 1.0]]
        }]},
        "_f3d": {"component": 1}
    }));
    let assembly = dump(a);
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    // The captured position and, after it, the path's position.
    let pin = "c0ffee00-0000-4000-8000-0000000000b2";
    let of_pin: Vec<i64> = report
        .components
        .positions_inside
        .iter()
        .filter(|p| p.inner.iter().any(|g| g.eq_ignore_ascii_case(pin)))
        .map(|p| p.index)
        .collect();
    assert!(
        of_pin.contains(&crate::references::INSIDE_PLACEMENTS_INDEX) && of_pin.len() == 2,
        "{of_pin:?}\n{text}"
    );
    let _stats = doc.recompute();
    let (_, t) = copied_level(&doc, &report, pin);
    assert!((t.translation[2] - 60.0).abs() < 1e-6, "{t:?}\n{text}");
    let (_, t) = copied_level(&doc, &report, "c0ffee00-0000-4000-8000-0000000000b1");
    assert!((t.translation[2] - 30.0).abs() < 1e-6, "{t:?}\n{text}");
}

/// mitcad#3003: two captured positions of the design place one level
/// inside a copy, the second one again. The occurrence ends where the
/// second puts it (the first is honoured for the items between); the
/// first, with nothing left of its own to place, was skipped with no note
/// at all (the reported assembly package's top design: an early captured
/// position, once decoded, had every position replaced by later ones). It
/// now says so, as an item the file leaves without geometry.
#[test]
fn a_captured_position_inside_a_copy_that_a_later_one_replaces_says_so() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let mut a = serde_json::to_value(assembly_dump()).unwrap();
    // Position2: the pin inside the first occurrence at (1, 4, 0) cm.
    let mut second = a["timeline"]["items"][0].clone();
    second["index"] = json!(1);
    second["name"] = json!("Position2");
    second["detail"]["positions"][0]["transform"][1][3] = json!(4.0);
    a["timeline"]["items"].as_array_mut().unwrap().push(second);
    let mut doc = Document::new(MockKernel::default());
    let mut report = import(&mut doc, &dump(a));
    assert_eq!(report.components.positions_inside.len(), 2);
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let outcome = link_references(&mut doc, &mut report, &sources);
    assert!(outcome.failed.is_empty(), "{outcome:?}");
    let text = report.text();
    // The first: nothing of its own placed, told why.
    let first = &report.items[0];
    assert_eq!(first.name, "Position1");
    assert_eq!(first.outcome, Outcome::Skipped, "{text}");
    assert!(first.features.is_empty(), "{text}");
    assert_eq!(
        first.note.as_deref(),
        Some(
            "no geometry: a position of an occurrence placed again later (it ends where the \
             last one puts it)"
        ),
        "{text}"
    );
    // The second places the pin, fully.
    let last = &report.items[1];
    assert_eq!(last.outcome, Outcome::Parametric, "{text}");
    assert_eq!(last.note, None, "{text}");
    assert_eq!(last.features.len(), 1, "{text}");
    // The pin where the second puts it: (10, 40, 0) mm in the assembly,
    // (0, 40, 0) mm in the part.
    doc.recompute();
    let pin = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"][0];
    let t = doc.placement(pin).unwrap().translation;
    assert!(
        t[0].abs() < 1e-9 && (t[1] - 40.0).abs() < 1e-9 && t[2].abs() < 1e-9,
        "{t:?}\n{text}"
    );
}

/// mitcad#3120: a captured position inside a copy whose path names an
/// occurrence that none of the other document's occurrences goes by (the
/// reported assembly's captured position names 201 parts of a circuit
/// board document that has other parts, of other components, now) places
/// nothing in the file either: told, not left out, so the item is
/// parametric with the positions it does place. A path whose occurrence the
/// document has, but not where the path puts it, is still left out.
#[test]
fn a_captured_position_of_an_occurrence_the_other_document_no_longer_has_is_told() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let mut a = serde_json::to_value(assembly_dump()).unwrap();
    let known = a["timeline"]["items"][0]["detail"]["positions"][0].clone();
    let mut gone = known.clone();
    gone["occurrence"]["_f3d"]["path_guids"][1] = json!("c0ffee00-0000-4000-8000-0000000000ff");
    a["timeline"]["items"][0]["detail"]["positions"] = json!([known, gone]);
    let stored = HashMap::new();
    let link = |a: &Value| {
        let mut doc = Document::new(MockKernel::default());
        let mut report = import(&mut doc, &dump(a.clone()));
        let sources = HashMap::from([(
            PART_URN.to_owned(),
            Referenced {
                document: &part,
                occurrence_guids: &part_report.components.occurrence_guids,
                occurrence_objects: &part_report.components.occurrence_objects,
                name: "Part".to_owned(),
                stored_bodies: &stored,
                entity_bodies: &NO_ENTITIES,
                object_guids: None,
            },
        )]);
        let outcome = link_references(&mut doc, &mut report, &sources);
        assert!(outcome.failed.is_empty(), "{outcome:?}");
        (report, outcome)
    };
    let (report, outcome) = link(&a);
    let text = report.text();
    let item = &report.items[0];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.features.len(), 1, "{text}");
    assert_eq!(
        item.note.as_deref(),
        Some(
            "a position of an occurrence the other document no longer has (it places nothing \
             in the file either)"
        ),
        "{text}"
    );
    assert!(outcome.positions_left_out.is_empty(), "{outcome:?}");

    // The pin's GUID one level deeper, inside the pin, where the part has
    // no occurrence: the part has the occurrence, so that one is left out.
    let mut wrong = a["timeline"]["items"][0]["detail"]["positions"][0].clone();
    wrong["occurrence"]["_f3d"]["path"] = json!([10, null, null]);
    wrong["occurrence"]["_f3d"]["path_guids"] = json!([
        "c0ffee00-0000-4000-8000-0000000000a1",
        "c0ffee00-0000-4000-8000-0000000000b1",
        "c0ffee00-0000-4000-8000-0000000000b1"
    ]);
    a["timeline"]["items"][0]["detail"]["positions"]
        .as_array_mut()
        .unwrap()
        .push(wrong);
    let (report, _) = link(&a);
    let text = report.text();
    let item = &report.items[0];
    assert_eq!(item.outcome, Outcome::Partial, "{text}");
    assert!(
        item.note.as_deref().is_some_and(|n| n
            .starts_with("left out: a position of an occurrence the other document does not have")),
        "{text}"
    );
}

/// [`two_pin_assembly`] (the paths put the second pin `second` cm up) with
/// a captured position at timeline index 1: the part's occurrence at
/// `outer` cm along x, where given, and the second pin at (`x`, 0, `z`) cm
/// in the assembly.
fn grounded_pin_position(second: f64, outer: Option<f64>, x: f64, z: f64) -> Dump {
    let at = |x: f64, z: f64| {
        json!([
            [1.0, 0.0, 0.0, x],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, z],
            [0.0, 0.0, 0.0, 1.0]
        ])
    };
    let mut positions = Vec::new();
    if let Some(outer) = outer {
        positions.push(json!({
            "occurrence": {"kind": "occurrence", "_f3d": {
                "path": [10], "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1"],
                "context_component": 1}},
            "transform": at(outer, 0.0)
        }));
    }
    positions.push(json!({
        "occurrence": {"kind": "occurrence", "_f3d": {
            "path": [10, null],
            "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1",
                           "C0FFEE00-0000-4000-8000-0000000000B2"],
            "context_component": 1}},
        "transform": at(x, z)
    }));
    let mut a = serde_json::to_value(two_pin_assembly(second)).unwrap();
    a["timeline"]["items"].as_array_mut().unwrap().push(json!({
        "index": 1, "name": "Position1", "objectType": "Snapshot",
        "detail": {"positions": positions},
        "_f3d": {"component": 1}
    }));
    dump(a)
}

/// The import of `assembly` with the part of [`two_pin_part`], its second
/// pin grounded: the design, its report and its captured position's entry.
fn import_grounded_pin(assembly: &Dump) -> (Document<MockKernel>, DesignReport, ItemReport) {
    let (part, part_report) = two_pin_part(true);
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let item = report
        .items
        .iter()
        .find(|i| i.name == "Position1")
        .cloned()
        .unwrap_or_else(|| panic!("the captured position\n{}", report.text()));
    (doc, report, item)
}

/// mitcad#3057: a captured position of the timeline does not move a level
/// grounded in its own document. One that puts it where the design's
/// paths through the copy place it at the end (where it is moved after
/// the timeline, mitcad#2731) or where it is places nothing more than
/// MitCad does, and is told, not left out: the reported assembly package's
/// top design has 10 captured positions whose only positions left put a
/// wheel's hub where the paths place it, 19.57 mm from where the wheel has
/// it, and they were skipped as failures. One that puts it elsewhere is
/// still left out.
#[test]
fn a_captured_position_of_a_grounded_level_where_it_ends_is_told() {
    let pin = "c0ffee00-0000-4000-8000-0000000000b2";
    // Where the paths place it at the end: 9 cm up.
    let (mut doc, report, item) = import_grounded_pin(&grounded_pin_position(9.0, None, 0.0, 9.0));
    let text = report.text();
    assert_eq!(item.outcome, Outcome::Skipped, "{text}");
    assert_eq!(
        item.note.as_deref(),
        Some(
            "no geometry: a position of a grounded occurrence where the design's paths place \
             it (it is moved there after the timeline)"
        ),
        "{text}"
    );
    assert!(
        !report
            .components
            .link
            .positions_left_out
            .contains_key("a position of a grounded occurrence"),
        "{text}"
    );
    let _stats = doc.recompute();
    let (grounded, t) = copied_level(&doc, &report, pin);
    assert!(
        grounded && (t.translation[2] - 90.0).abs() < 1e-6,
        "{t:?}\n{text}"
    );
    // Where it is: 6 cm up, where the paths leave it too.
    let (_, report, item) = import_grounded_pin(&grounded_pin_position(6.0, None, 0.0, 6.0));
    let text = report.text();
    assert_eq!(item.outcome, Outcome::Skipped, "{text}");
    assert_eq!(
        item.note.as_deref(),
        Some("no geometry: a position of a grounded occurrence where it is (it moves nothing)"),
        "{text}"
    );
    // Elsewhere (7.5 cm up): left out.
    let (_, report, item) = import_grounded_pin(&grounded_pin_position(6.0, None, 0.0, 7.5));
    let text = report.text();
    assert_eq!(
        item.note.as_deref(),
        Some("a position of a grounded occurrence"),
        "{text}"
    );
    assert_eq!(
        report
            .components
            .link
            .positions_left_out
            .get("a position of a grounded occurrence"),
        Some(&1),
        "{text}"
    );
}

/// mitcad#3057: a captured position lists the part's occurrence 10 cm
/// along x, away from where the part ends (its own placements keep it at
/// the origin), and the grounded pin inside it where the part has it
/// relative to the occurrence. The pin is placed relative to the
/// occurrence as the same captured position has it: where it is, told.
/// Before, it was measured against the occurrence's placement at the end
/// of the timeline, read as 10 cm off and left out (the reported assembly
/// package's wheel assembly, listed 90 mm from where it ends, its side
/// parts read as 94 to 109 mm off).
#[test]
fn a_level_inside_is_placed_relative_to_its_occurrence_as_the_captured_position_has_it() {
    let (_, report, item) = import_grounded_pin(&grounded_pin_position(6.0, Some(10.0), 10.0, 6.0));
    let text = report.text();
    assert_eq!(
        item.note.as_deref(),
        Some("a position of a grounded occurrence where it is (it moves nothing)"),
        "{text}"
    );
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert!(
        !report
            .components
            .link
            .positions_left_out
            .contains_key("a position of a grounded occurrence"),
        "{text}"
    );
}

/// A component whose Sketches folder the file hides (mitcad#2966: in a
/// reported assembly package the base plate's, the gearbox shell's and its
/// lid's documents hide theirs, and their sketches whose own light bulb is
/// on were shown). Here the part's file hides its root component's
/// Sketches folder; its block's sketch is shown by its own light bulb. The
/// part's import closes the folder's eye and leaves the sketch's light bulb
/// as it is; the pin's folder, which the file does not tell, stays shown.
/// The copies of the part in the assembly have their Sketches folder
/// hidden too, their sketches still shown by their own light bulbs.
#[test]
fn a_sketches_folder_the_file_hides_is_hidden_in_the_import_and_its_copies() {
    let sketches = mitcad_model::Folder::Sketches;
    let mut v = serde_json::to_value(part_dump()).unwrap();
    v["components"][0]["isSketchFolderLightBulbOn"] = json!(false);
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &dump(v));
    let text = part_report.text();
    assert!(!part.folder_shown(ComponentUid::ROOT, sketches), "{text}");
    let others: Vec<ComponentUid> = part.assembly().components.iter().map(|c| c.uid).collect();
    assert_eq!(others.len(), 1, "the pin\n{text}");
    assert!(part.folder_shown(others[0], sketches), "{text}");
    assert_eq!(part_report.light_bulbs.sketch_folders_hidden, 1, "{text}");
    assert!(
        text.contains("folders hidden as in the file: 1 Sketches, 0 Bodies, 0 Construction"),
        "{text}"
    );
    let sketch = part
        .features()
        .find(|f| matches!(f.def, FeatureDef::Sketch(_)))
        .map(|f| f.uid)
        .expect("the part's sketch");
    part.set_feature_visible(sketch, true).unwrap();
    // Only the Sketches folder: the bodies and construction stay shown.
    for folder in [
        mitcad_model::Folder::Bodies,
        mitcad_model::Folder::Construction,
    ] {
        assert!(part.folder_shown(ComponentUid::ROOT, folder), "{folder:?}");
    }

    let mut doc = Document::new(MockKernel::default());
    let mut report = import(&mut doc, &assembly_dump());
    assert_eq!(report.light_bulbs.sketch_folders_hidden, 0);
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let outcome = link_references(&mut doc, &mut report, &sources);
    assert!(outcome.failed.is_empty(), "{outcome:?}");
    // The copies of the part (one per arrangement inside): the
    // components that hold a copy of its sketch.
    let copies: Vec<(ComponentUid, FeatureUid)> = doc
        .features()
        .filter(|f| f.component != ComponentUid::ROOT && matches!(f.def, FeatureDef::Sketch(_)))
        .map(|f| (f.component, f.uid))
        .collect();
    assert!(!copies.is_empty());
    for (component, copy) in &copies {
        assert!(!doc.folder_shown(*component, sketches), "{component}");
        assert_eq!(doc.feature_shown(*copy), Some(true), "{copy}");
    }
    // The assembly's own root shows its sketches; so do the copies of
    // the pin.
    assert!(doc.folder_shown(ComponentUid::ROOT, sketches));
    let hidden = doc
        .assembly()
        .components
        .iter()
        .filter(|c| !doc.folder_shown(c.uid, sketches))
        .count();
    assert_eq!(hidden, copies.len());
}

/// The Bodies and Construction folders the file hides (mitcad#2966), as
/// the Sketches folder above: here the part's file hides its root
/// component's Bodies folder and the pin's Construction folder. The import
/// closes those eyes only: the block's body is no longer shown though its
/// own light bulb is on, the pin's Bodies folder and the root's Sketches
/// and Construction folders stay shown.
#[test]
fn the_bodies_and_construction_folders_the_file_hides_are_hidden() {
    use mitcad_model::Folder;
    let mut v = serde_json::to_value(part_dump()).unwrap();
    v["components"][0]["isBodiesFolderLightBulbOn"] = json!(false);
    v["components"][0]["isConstructionFolderLightBulbOn"] = json!(true);
    v["components"][1]["isConstructionFolderLightBulbOn"] = json!(false);
    let mut part = Document::new(MockKernel::default());
    let report = import(&mut part, &dump(v));
    let text = report.text();
    let pin = part.assembly().components[0].uid;
    assert!(
        !part.folder_shown(ComponentUid::ROOT, Folder::Bodies),
        "{text}"
    );
    assert!(!part.folder_shown(pin, Folder::Construction), "{text}");
    for (component, folder) in [
        (ComponentUid::ROOT, Folder::Sketches),
        (ComponentUid::ROOT, Folder::Construction),
        (pin, Folder::Bodies),
        (pin, Folder::Sketches),
    ] {
        assert!(part.folder_shown(component, folder), "{folder:?}\n{text}");
    }
    assert_eq!(report.light_bulbs.body_folders_hidden, 1, "{text}");
    assert_eq!(report.light_bulbs.construction_folders_hidden, 1, "{text}");
    assert_eq!(report.light_bulbs.sketch_folders_hidden, 0, "{text}");
    assert!(
        text.contains("folders hidden as in the file: 0 Sketches, 1 Bodies, 1 Construction"),
        "{text}"
    );
    // The root's bodies are left out of the view by the folder alone.
    let root: Vec<_> = part
        .instances()
        .into_iter()
        .filter(|i| i.component == ComponentUid::ROOT)
        .collect();
    assert!(!root.is_empty(), "{text}");
    for instance in &root {
        assert!(!instance.visible, "{}", instance.name);
        assert!(
            part.body_attributes(instance.body).visible,
            "{}",
            instance.name
        );
    }
}

/// What a design hides inside a component of another document
/// (mitcad#2966: the reported assembly package's top design hides test
/// pads and jumpers of its electronics boards, which their own documents
/// show; the import showed them). Here the assembly hides the part's pin
/// inside its first occurrence of the part only (`_f3d.hidden_inside`, the
/// pin by its object id in the part's file). The copy of the part in that
/// occurrence has its pin hidden; the other occurrence's copy (arranged
/// otherwise by the captured position, so a copy of its own) shows its pin,
/// as the part does.
#[test]
fn what_a_design_hides_inside_a_component_of_another_document_is_hidden() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let pin_guid = "c0ffee00-0000-4000-8000-0000000000b1";
    let mut v = serde_json::to_value(assembly_dump()).unwrap();
    v["occurrences"][0]["_f3d"]["hidden_inside"] = json!([[80]]);
    let assembly = dump(v);
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &assembly,
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    assert_eq!(report.components.hidden_inside_applied, 1, "{text}");
    assert_eq!(report.components.hidden_inside_left_out, 0, "{text}");
    assert!(
        text.contains("hidden as in the file: 1 (0 not found)"),
        "{text}"
    );
    let a = doc.assembly();
    let first = a
        .occurrence(report.components.occurrence_objects[&10])
        .expect("the first occurrence of the part")
        .component;
    let pins: Vec<_> = report.components.occurrence_guids[pin_guid]
        .iter()
        .filter_map(|o| a.occurrence(*o))
        .filter(|o| !o.parent.is_root())
        .collect();
    assert_eq!(pins.len(), 2, "a pin in each copy\n{text}");
    for pin in pins {
        assert_eq!(pin.visible, pin.parent != first, "{}\n{text}", pin.uid);
    }
}

/// An assembly that inserts the part at its origin and keeps no placement
/// of it but the insert's, with two relationships naming the pin inside
/// it: the first one picks nothing with a context (it is the one that
/// moved the part), the second picks a face of the pin whose context puts
/// the pin `context` (cm, in the root component) before it.
fn moved_by_relationships_dump(context: [f64; 3]) -> Dump {
    let identity = json!([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let [x, y, z] = context;
    let at = json!([
        [1.0, 0.0, 0.0, x],
        [0.0, 1.0, 0.0, y],
        [0.0, 0.0, 1.0, z],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let side = json!({"kind": "occurrence", "_f3d": {
        "path": [10, null],
        "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1",
                       "C0FFEE00-0000-4000-8000-0000000000B1"],
        "context_component": 1}});
    let relationship = |index: i64, name: &str, entities: Value| {
        json!({
            "index": index, "name": name, "objectType": "GeometricRelationship",
            "detail": {"rows": [{
                "type": "align", "geometry": ["plane", "plane"],
                "occurrenceOne": side, "entitiesOne": entities,
                "occurrenceTwo": {"kind": "occurrence", "_f3d": {"path": [], "context_component": 1}},
                "entitiesTwo": []
            }]},
            "_f3d": {"component": 1}
        })
    };
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "assembly.f3d"},
        "document": {"name": "Assembly", "root_component": "Assembly"},
        "components": [{"name": "Assembly", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [{
            "transform": identity,
            "isReferencedComponent": true,
            "children": [],
            "_f3d": {"object_id": 10, "component_object": 1, "external_key": "00000000000000aa",
                     "external_document": PART_URN,
                     "guids": ["c0ffee00-0000-4000-8000-0000000000a1"],
                     "placements": [{"index": 0, "object_id": 50, "transform": identity}]}
        }],
        "timeline": {"items": [
            {"index": 0, "name": "Component Insert1", "objectType": "ComponentInsert",
             "_f3d": {"component": 1, "object_id": 50}},
            relationship(1, "GeometricRelationship1", json!([{"kind": "face"}])),
            relationship(2, "GeometricRelationship2",
                         json!([{"kind": "face", "_f3d": {"context": at}}]))
        ]},
        "_f3d": {"external_documents": [{"key": "00000000000000aa", "urn": PART_URN, "version": 1}]}
    }))
}

/// mitcad#3994: the relationships of an assembly move an inserted design's
/// occurrence, and the file keeps no placement of it but its insert's; the
/// placement a later relationship's picked face keeps of the occurrence it
/// was picked in (`_f3d.context`) is where the file has it. With the
/// part's file, that placement with the pin's 3 cm inside the part taken
/// off is the part's: it ends 5 cm along x and 2 cm along y. In the
/// reported cabinet's backup copy, an inserted assembly and an inserted
/// housing stayed where their inserts put them, 347 mm and 145.1 mm from
/// where the later relationships picked faces inside them, and those rows
/// were left out. A context where the file stores the occurrence, and the
/// design without the part's file, leave it at its insert's placement.
#[test]
fn an_occurrence_moved_by_relationships_is_where_their_contexts_have_it() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let placed = |context: [f64; 3],
                  sources: Option<&HashMap<String, Referenced<'_, MockKernel>>>| {
        let mut doc = Document::new(MockKernel::default());
        let report = crate::import_design_with(
            &mut doc,
            &moved_by_relationships_dump(context),
            &mut NoGeometry,
            &Options::default(),
            sources,
        );
        let o = report.components.occurrence_objects[&10];
        let t = doc
            .placement(o)
            .unwrap_or(doc.assembly().occurrence(o).unwrap().transform);
        (t, report.text())
    };
    let (t, text) = placed([5.0, 2.0, 3.0], Some(&sources));
    let want = [50.0, 20.0, 0.0];
    assert!(
        (0..3).all(|i| (t.translation[i] - want[i]).abs() < 1e-6),
        "{t:?}\n{text}"
    );
    assert!(
        (0..3).all(|i| (t.linear[i][i] - 1.0).abs() < 1e-9),
        "{t:?}\n{text}"
    );
    // The pin where the part stores it: nothing moves.
    let (t, text) = placed([0.0, 0.0, 3.0], Some(&sources));
    assert!(
        t.translation.iter().all(|v| v.abs() < 1e-6),
        "{t:?}\n{text}"
    );
    // Without the part's file the pin's placement in it is not known.
    let (t, text) = placed([5.0, 2.0, 3.0], None);
    assert!(
        t.translation.iter().all(|v| v.abs() < 1e-6),
        "{t:?}\n{text}"
    );
}

/// mitcad#4025: the design's captured positions of occurrences inside a
/// component filled from another document came in only at the end of the
/// timeline, so every item between was replayed with those occurrences
/// where their own document leaves them (a threaded rod inside a frame
/// document 20 mm from where the design's positions have it, and the
/// relationship rows making parts concentric with it were left out). Here
/// Position1 places the pin inside the first occurrence of the part and
/// Position2, after it, moves the part's second occurrence: Position1's
/// feature for the pin comes before Position2's, at its own point of the
/// timeline, and the pin still ends where Position1 puts it.
#[test]
fn a_captured_position_inside_a_copy_comes_in_at_its_point_of_the_timeline() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let mut a = serde_json::to_value(assembly_dump()).unwrap();
    a["timeline"]["items"].as_array_mut().unwrap().push(json!({
        "index": 1, "name": "Position2", "objectType": "Snapshot",
        "detail": {"positions": [{
            "occurrence": {"kind": "occurrence", "_f3d": {
                "path": [11],
                "path_guids": ["c0ffee00-0000-4000-8000-0000000000a2"],
                "context_component": 1}},
            "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 9.0], [0.0, 0.0, 1.0, 0.0],
                          [0.0, 0.0, 0.0, 1.0]]
        }]},
        "_f3d": {"component": 1}
    }));
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &dump(a),
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let (first, second) = (&report.items[0], &report.items[1]);
    assert_eq!(first.name, "Position1", "{text}");
    assert_eq!(first.outcome, Outcome::Parametric, "{text}");
    assert_eq!(first.features.len(), 1, "{text}");
    assert_eq!(second.name, "Position2", "{text}");
    assert_eq!(second.features.len(), 1, "{text}");
    let order: Vec<String> = doc.features().map(|f| f.uid.to_string()).collect();
    let at = |uid: &String| order.iter().position(|u| u == uid);
    let (pin_feature, root_feature) = (at(&first.features[0]), at(&second.features[0]));
    assert!(
        pin_feature.is_some() && pin_feature < root_feature,
        "{order:?} {pin_feature:?} {root_feature:?}\n{text}"
    );
    // The pin where Position1 puts it: (1, 2, 0) cm in the assembly,
    // (0, 20, 0) mm in the part's first occurrence.
    doc.recompute();
    let pin = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"]
        .iter()
        .copied()
        .find(|o| {
            doc.assembly()
                .occurrence(*o)
                .is_some_and(|x| !x.parent.is_root())
        })
        .unwrap_or_else(|| panic!("the pin's copy\n{text}"));
    let t = doc.placement(pin).unwrap().translation;
    assert!(
        t[0].abs() < 1e-9 && (t[1] - 20.0).abs() < 1e-9 && t[2].abs() < 1e-9,
        "{t:?}\n{text}"
    );
}

/// mitcad#4025, the bundle's round: a captured position's position inside a
/// copy is read relative to where the file has the copy's occurrence right
/// after that captured position, not where it is at the end of the
/// timeline; and it comes in at its point only while the file leaves that
/// occurrence where it is until the occurrence inside is placed again. A
/// board inside a driver document came in 215 mm off the joint right after
/// its position: read where the driver is at the end, turned by 90°, and
/// placed at its point although that joint moves the driver, and holds in
/// the file only with the board where the driver document has it. Here the
/// file has the part's first occurrence at 4 cm along x after Position1 and
/// Position2 moves it to 1 cm; Position1 puts the pin at (4, 2, 0) cm in
/// the assembly: (0, 20, 0) mm in the part's occurrence, not (30, 20, 0) mm
/// read from where the occurrence ends; and as Position2 moves the
/// occurrence, Position1's feature for the pin comes after Position2's, at
/// the end of the timeline (its feature for the part's occurrence, from the
/// file's placement step at it, stays at its point).
#[test]
fn a_position_inside_a_copy_is_read_where_the_file_has_the_copy_at_it() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let mut a = serde_json::to_value(assembly_dump()).unwrap();
    let matrix = |x: f64, y: f64| {
        json!([
            [1.0, 0.0, 0.0, x],
            [0.0, 1.0, 0.0, y],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0]
        ])
    };
    a["occurrences"][0]["_f3d"]["placements"] = json!([
        {"index": 0, "object_id": 900, "transform": matrix(4.0, 0.0)},
        {"index": 1, "object_id": 901, "transform": matrix(1.0, 0.0)}
    ]);
    a["timeline"]["items"][0]["detail"]["positions"][0]["transform"] = matrix(4.0, 2.0);
    a["timeline"]["items"].as_array_mut().unwrap().push(json!({
        "index": 1, "name": "Position2", "objectType": "Snapshot",
        "detail": {"positions": [{
            "occurrence": {"kind": "occurrence", "_f3d": {
                "path": [10],
                "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1"],
                "context_component": 1}},
            "transform": matrix(1.0, 0.0)
        }]},
        "_f3d": {"component": 1}
    }));
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &dump(a),
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let (first, second) = (&report.items[0], &report.items[1]);
    assert_eq!(first.name, "Position1", "{text}");
    assert_eq!(first.outcome, Outcome::Parametric, "{text}");
    // Two features: the part's occurrence where the file's placement step
    // at Position1 has it (a step its positions do not name, mitcad#3057),
    // at its point, and the pin's, at the end.
    assert_eq!(first.features.len(), 2, "{text}");
    assert_eq!(second.name, "Position2", "{text}");
    assert_eq!(second.features.len(), 1, "{text}");
    let order: Vec<String> = doc.features().map(|f| f.uid.to_string()).collect();
    let at = |uid: &String| order.iter().position(|u| u == uid);
    let (step_feature, pin_feature, part_feature) = (
        at(&first.features[0]),
        at(&first.features[1]),
        at(&second.features[0]),
    );
    assert!(
        step_feature.is_some() && step_feature < part_feature && part_feature < pin_feature,
        "{order:?} {step_feature:?} {pin_feature:?} {part_feature:?}\n{text}"
    );
    doc.recompute();
    let pin = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"]
        .iter()
        .copied()
        .find(|o| {
            doc.assembly()
                .occurrence(*o)
                .is_some_and(|x| !x.parent.is_root())
        })
        .unwrap_or_else(|| panic!("the pin's copy\n{text}"));
    let t = doc.placement(pin).unwrap().translation;
    assert!(
        t[0].abs() < 1e-9 && (t[1] - 20.0).abs() < 1e-9 && t[2].abs() < 1e-9,
        "{t:?}\n{text}"
    );
}

/// mitcad#4025, the bundle's round: in the file a joint leaves the
/// occurrences inside a component of another document where that document
/// has them, so a captured position's position inside a copy that a joint
/// comes after, before the occurrence inside is placed again, does not
/// come in at its point (a cage inside a wheel's side assembly came in 1 mm
/// off a joint three items after its position). Here a joint comes between
/// Position1, which places the pin inside the part's first occurrence, and
/// Position2: Position1's feature for the pin comes after Position2's, at
/// the end of the timeline, and the pin still ends where Position1 puts it.
#[test]
fn a_position_inside_a_copy_a_joint_comes_after_comes_in_at_the_end() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let mut a = serde_json::to_value(assembly_dump()).unwrap();
    let items = a["timeline"]["items"].as_array_mut().unwrap();
    items.push(json!({"index": 1, "name": "Assemble1", "objectType": "Joint"}));
    items.push(json!({
        "index": 2, "name": "Position2", "objectType": "Snapshot",
        "detail": {"positions": [{
            "occurrence": {"kind": "occurrence", "_f3d": {
                "path": [11],
                "path_guids": ["c0ffee00-0000-4000-8000-0000000000a2"],
                "context_component": 1}},
            "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 9.0], [0.0, 0.0, 1.0, 0.0],
                          [0.0, 0.0, 0.0, 1.0]]
        }]},
        "_f3d": {"component": 1}
    }));
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &dump(a),
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let item = |name: &str| {
        report
            .items
            .iter()
            .find(|i| i.name == name)
            .unwrap_or_else(|| panic!("{name}\n{text}"))
    };
    let (first, second) = (item("Position1"), item("Position2"));
    assert_eq!(first.outcome, Outcome::Parametric, "{text}");
    assert_eq!(first.features.len(), 1, "{text}");
    assert_eq!(second.features.len(), 1, "{text}");
    let order: Vec<String> = doc.features().map(|f| f.uid.to_string()).collect();
    let at = |uid: &String| order.iter().position(|u| u == uid);
    let (pin_feature, root_feature) = (at(&first.features[0]), at(&second.features[0]));
    assert!(
        root_feature.is_some() && root_feature < pin_feature,
        "{order:?} {pin_feature:?} {root_feature:?}\n{text}"
    );
    doc.recompute();
    let pin = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"]
        .iter()
        .copied()
        .find(|o| {
            doc.assembly()
                .occurrence(*o)
                .is_some_and(|x| !x.parent.is_root())
        })
        .unwrap_or_else(|| panic!("the pin's copy\n{text}"));
    let t = doc.placement(pin).unwrap().translation;
    assert!(
        t[0].abs() < 1e-9 && (t[1] - 20.0).abs() < 1e-9 && t[2].abs() < 1e-9,
        "{t:?}\n{text}"
    );
}

/// mitcad#4041: a relationship moved a part inside a component of another
/// document (a T-nut inside an inserted belt idler, 32.24 mm along a
/// profile), and the file keeps that move only on the path to the part.
/// Where the replay has the part (where the earlier captured position put
/// it inside) the row does not hold; where the design's next captured
/// position places it inside, it does. The row comes in, measured there,
/// and the copy's occurrence is flexible, so that the set moves the pin
/// inside it and not the whole occurrence. Here Position1 puts the pin
/// 7 mm up inside the first copy, GeometricRelationship1 wants its bottom
/// 2 mm above the grounded second copy's origin plane, and Position2 has
/// the pin 2 mm up.
#[test]
fn a_relationship_moves_a_part_inside_a_copy_where_the_file_next_places_it() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let at = |z: f64| {
        json!([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, z],
            [0.0, 0.0, 0.0, 1.0]
        ])
    };
    let occurrence = |id: u64, guid: &str, grounded: bool| {
        json!({
            "transform": at(0.0),
            "isReferencedComponent": true,
            "isGrounded": grounded,
            "children": [],
            "_f3d": {"object_id": id, "component_object": 1, "external_key": "00000000000000aa",
                     "external_document": PART_URN, "guids": [guid]}
        })
    };
    let pin = json!({"kind": "occurrence", "_f3d": {
        "path": [10, null],
        "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1",
                       "C0FFEE00-0000-4000-8000-0000000000B1"],
        "context_component": 1}});
    let position = |index: i64, name: &str, z: f64| {
        json!({"index": index, "name": name, "objectType": "Snapshot",
            "detail": {"positions": [{"occurrence": pin.clone(), "transform": at(z)}]},
            "_f3d": {"component": 1}})
    };
    // Side one: the pin's bottom (facing down); side two: the second
    // copy's origin plane (facing up); 2 mm apart in the file.
    let down = json!([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let offset = json!({"kind": "parameter", "name": "d20", "expression": "2 mm", "value": 0.2,
                        "unit": "mm"});
    let param = json!({"name": "d20", "role": "Offset", "expression": "2 mm", "value": 0.2,
        "unit": "mm", "createdBy": {"kind": "feature", "objectType": "GeometricRelationship",
        "name": "GeometricRelationship1", "timeline_index": 1}});
    let row = json!({"type": "align", "geometry": ["plane", "plane"], "sense": "opposed",
        "occurrenceOne": pin.clone(),
        "occurrenceTwo": {"kind": "occurrence", "_f3d": {"path": [11], "context_component": 1}},
        "offset": offset,
        "_f3d": {"type_code": 5, "frames": [down, at(0.0)]}});
    let relationship = json!({"index": 1, "name": "GeometricRelationship1",
        "objectType": "GeometricRelationship", "detail": {"rows": [row]},
        "_f3d": {"component": 1}});
    let a = json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "assembly.f3d"},
        "document": {"name": "Assembly", "root_component": "Assembly"},
        "parameters": {"user": [], "model": [param]},
        "components": [{"name": "Assembly", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [
            occurrence(10, "c0ffee00-0000-4000-8000-0000000000a1", false),
            occurrence(11, "c0ffee00-0000-4000-8000-0000000000a2", true)
        ],
        "timeline": {"items": [
            position(0, "Position1", 0.7),
            relationship,
            position(2, "Position2", 0.2)
        ]},
        "_f3d": {"external_documents": [{"key": "00000000000000aa", "urn": PART_URN, "version": 1}]}
    });
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &dump(a),
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let item = &report.items[1];
    assert_eq!(item.name, "GeometricRelationship1", "{text}");
    assert_ne!(item.outcome, Outcome::Skipped, "{text}");
    let note = item.note.clone().unwrap_or_default();
    assert!(!note.contains("does not hold"), "{note}\n{text}");
    assert!(!note.contains("it moves Part"), "{note}\n{text}");
    assert!(note.contains("flexible"), "{note}\n{text}");
    let r = &report.relationships;
    assert_eq!((r.sets, r.translated), (1, 1), "{text}");
    let uid: FeatureUid = item.features[0].parse().unwrap();
    let FeatureDef::ConstraintSet(set) = &doc.feature(uid).unwrap().def else {
        panic!("a constraint set\n{text}");
    };
    assert_eq!(
        set.rows[0].kind,
        mitcad_model::features::ConstraintType::Align
    );
    assert_eq!(doc.parameters().name(set.rows[0].offset.unwrap()), "d20");
    // The first copy's occurrence is flexible and stays where the file
    // places it; the pin inside it is 2 mm up.
    let first = report.components.occurrence_objects[&10];
    assert!(doc.is_flexible(first), "{text}");
    doc.recompute();
    let t = doc.placement(first).unwrap().translation;
    assert!(t.iter().all(|x| x.abs() < 1e-9), "{t:?}\n{text}");
    let copy = doc.assembly().occurrence(first).unwrap().component;
    let pin = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"]
        .iter()
        .copied()
        .find(|o| {
            doc.assembly()
                .occurrence(*o)
                .is_some_and(|x| x.parent == copy)
        })
        .unwrap_or_else(|| panic!("the pin's copy in the first copy\n{text}"));
    let t = doc.path_transform(&[first, pin]).translation;
    assert!(
        t[0].abs() < 1e-6 && t[1].abs() < 1e-6 && (t[2] - 2.0).abs() < 1e-6,
        "{t:?}\n{text}"
    );
}

/// mitcad#4305: a relationship between a part inside a component of
/// another document and a part of this design holds in the file where the
/// file places the occurrences right after it, with the part inside where
/// its own document stores it; the design's captured position after the
/// relationship places the part inside elsewhere, and the copy starts it
/// there (where the captured positions leave it). The row was measured with
/// the part inside where the copy starts it, and left out *(the frame
/// assembly: a T-nut inside an inserted belt idler, 43.08 mm off and turned
/// over)*. Here the part stores the pin 30 mm up; the file has the first
/// copy 28 mm down after GeometricRelationship1, whose row wants the pin's
/// bottom 2 mm above the grounded second copy's origin plane; Position1,
/// after it, has the copy 33 mm down and the pin 35 mm up inside it (2 mm
/// up in the assembly, the row still holding). The row comes in, measured
/// with the pin 30 mm up inside the copy, and no occurrence is made
/// flexible for it.
#[test]
fn a_relationship_is_measured_with_a_part_inside_a_copy_where_its_document_has_it() {
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let at = |z: f64| {
        json!([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, z],
            [0.0, 0.0, 0.0, 1.0]
        ])
    };
    let occurrence = |id: u64, guid: &str, z: f64, grounded: bool| {
        json!({
            "transform": at(z),
            "isReferencedComponent": true,
            "isGrounded": grounded,
            "children": [],
            "_f3d": {"object_id": id, "component_object": 1, "external_key": "00000000000000aa",
                     "external_document": PART_URN, "guids": [guid]}
        })
    };
    let mut first = occurrence(10, "c0ffee00-0000-4000-8000-0000000000a1", -2.8, false);
    first["_f3d"]["placements"] = json!([
        {"index": 0, "object_id": 900, "transform": at(-2.8)},
        {"index": 1, "object_id": 901, "transform": at(-3.3)}
    ]);
    let copy = json!({"kind": "occurrence", "_f3d": {
        "path": [10],
        "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1"],
        "context_component": 1}});
    let pin = json!({"kind": "occurrence", "_f3d": {
        "path": [10, null],
        "path_guids": ["c0ffee00-0000-4000-8000-0000000000a1",
                       "C0FFEE00-0000-4000-8000-0000000000B1"],
        "context_component": 1}});
    // Side one: the pin's bottom (facing down); side two: the second
    // copy's origin plane (facing up); 2 mm apart in the file.
    let down = json!([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let offset = json!({"kind": "parameter", "name": "d20", "expression": "2 mm", "value": 0.2,
                        "unit": "mm"});
    let param = json!({"name": "d20", "role": "Offset", "expression": "2 mm", "value": 0.2,
        "unit": "mm", "createdBy": {"kind": "feature", "objectType": "GeometricRelationship",
        "name": "GeometricRelationship1", "timeline_index": 0}});
    let row = json!({"type": "align", "geometry": ["plane", "plane"], "sense": "opposed",
        "occurrenceOne": pin.clone(),
        "occurrenceTwo": {"kind": "occurrence", "_f3d": {"path": [11], "context_component": 1}},
        "offset": offset,
        "_f3d": {"type_code": 5, "frames": [down, at(0.0)]}});
    let relationship = json!({"index": 0, "name": "GeometricRelationship1",
        "objectType": "GeometricRelationship", "detail": {"rows": [row]},
        "_f3d": {"component": 1}});
    let position = json!({"index": 1, "name": "Position1", "objectType": "Snapshot",
        "detail": {"positions": [
            {"occurrence": copy, "transform": at(-3.3)},
            {"occurrence": pin, "transform": at(0.2)}
        ]},
        "_f3d": {"component": 1}});
    let a = json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "assembly.f3d"},
        "document": {"name": "Assembly", "root_component": "Assembly"},
        "parameters": {"user": [], "model": [param]},
        "components": [{"name": "Assembly", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [
            first,
            occurrence(11, "c0ffee00-0000-4000-8000-0000000000a2", 0.0, true)
        ],
        "timeline": {"items": [relationship, position]},
        "_f3d": {"external_documents": [{"key": "00000000000000aa", "urn": PART_URN, "version": 1}]}
    });
    let stored = HashMap::new();
    let sources = part_sources(&part, &part_report, &stored);
    let mut doc = Document::new(MockKernel::default());
    let report = crate::import_design_with(
        &mut doc,
        &dump(a),
        &mut NoGeometry,
        &Options::default(),
        Some(&sources),
    );
    let text = report.text();
    let item = &report.items[0];
    assert_eq!(item.name, "GeometricRelationship1", "{text}");
    assert_ne!(item.outcome, Outcome::Skipped, "{text}");
    let note = item.note.clone().unwrap_or_default();
    assert!(!note.contains("does not hold"), "{note}\n{text}");
    assert!(!note.contains("flexible"), "{note}\n{text}");
    let r = &report.relationships;
    assert_eq!((r.sets, r.translated), (1, 1), "{text}");
    let uid: FeatureUid = item.features[0].parse().unwrap();
    let FeatureDef::ConstraintSet(set) = &doc.feature(uid).unwrap().def else {
        panic!("a constraint set\n{text}");
    };
    assert_eq!(doc.parameters().name(set.rows[0].offset.unwrap()), "d20");
    let first = report.components.occurrence_objects[&10];
    assert!(!doc.is_flexible(first), "{text}");
    // At the end the copy is where Position1 has it, the pin 2 mm up.
    doc.recompute();
    let t = doc.placement(first).unwrap().translation;
    assert!((t[2] + 33.0).abs() < 1e-6, "{t:?}\n{text}");
    let copy = doc.assembly().occurrence(first).unwrap().component;
    let pin = report.components.occurrence_guids["c0ffee00-0000-4000-8000-0000000000b1"]
        .iter()
        .copied()
        .find(|o| {
            doc.assembly()
                .occurrence(*o)
                .is_some_and(|x| x.parent == copy)
        })
        .unwrap_or_else(|| panic!("the pin's copy in the first copy\n{text}"));
    let t = doc.path_transform(&[first, pin]).translation;
    assert!((t[2] - 2.0).abs() < 1e-6, "{t:?}\n{text}");
}

#[test]
fn an_extrusion_up_to_a_face_of_the_part_placed_twice_is_linked_through_the_occurrence_its_context_names()
 {
    // mitcad#4996: an extrusion of the assembly's own rectangle up to the
    // part's top face (10 mm up), the part placed twice (5 mm and 20 mm
    // along x, both occurrences sharing one copy); the face's reference
    // carries the placement of the occurrence it was picked in (the
    // second). Before, the extrusion's link to the face's body found two
    // paths to its component and the item failed ("its objects are on
    // another component, and Part is not placed once").
    let guid = "0a0a0a0a-0000-4000-8000-00000000d0c0";
    let mut part = Document::new(MockKernel::default());
    let part_report = import(&mut part, &part_dump());
    let block = format!("{}.b0", part_report.items[1].features[0]);
    let stored = HashMap::from([("BREP.part.smbh#1".to_owned(), block.parse().unwrap())]);
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &part_report.components.occurrence_guids,
            occurrence_objects: &part_report.components.occurrence_objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut v = serde_json::to_value(cut_by_a_referenced_body_dump(guid)).unwrap();
    let mut second = v["occurrences"][0].clone();
    second["transform"][0][3] = json!(2.0);
    second["_f3d"]["object_id"] = json!(11);
    second["_f3d"]["guids"] = json!(["c0ffee00-0000-4000-8000-0000000000c2"]);
    v["occurrences"].as_array_mut().unwrap().push(second);
    // The part's top face at (10, 10, 10) mm in the part, picked in the
    // second occurrence.
    let face = json!({
        "kind": "face", "objectType": "BRepFace",
        "point_on_face": [1.0, 1.0, 1.0], "normal_at_point": [0.0, 0.0, 1.0],
        "geometry": {"type": "Plane", "origin": [1.0, 1.0, 1.0], "normal": [0.0, 0.0, 1.0]},
        "_f3d": {"document": guid, "object_id": 77, "context": [
            [1.0, 0.0, 0.0, 2.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0]
        ]}
    });
    let mut item = extrude(2, 0, "NewBodyFeatureOperation", "d2");
    let detail = item["detail"].as_object_mut().unwrap();
    detail.remove("taperAngleOne");
    detail.insert(
        "extentOne".to_owned(),
        json!({"_type": "ToEntityExtentDefinition", "entity": face}),
    );
    v["timeline"]["items"][2] = item;
    let dump = dump(v);
    let run = |kernel: MockKernel| {
        let mut doc = Document::new(kernel);
        let report = crate::import_design_with(
            &mut doc,
            &dump,
            &mut NoGeometry,
            &Options::default(),
            Some(&sources),
        );
        (doc, report)
    };

    // The top face of the part's copy as the replay names it.
    let (first, report) = run(MockKernel::default());
    let component = report.components.inserted[0].component;
    let top = first
        .bodies_of_components(&[component])
        .iter()
        .flat_map(|b| b.shape.faces.iter())
        .map(ToString::to_string)
        .find(|f| f.contains(":end("))
        .unwrap_or_else(|| panic!("the copy's top face\n{}", report.text()));
    // The mock finds a face through a point by its sphere: one of radius
    // 10 mm about (10, 10, 0) mm passes through the face's point there
    // with the face's normal.
    let kernel = MockKernel::default();
    kernel
        .projected_faces
        .borrow_mut()
        .insert(top, ([10.0, 10.0, 0.0], 10.0));
    let (doc, report) = run(kernel);
    let extrusion = &report.items[2];
    assert_eq!(extrusion.outcome, Outcome::Parametric, "{}", report.text());
    let paths = doc.assembly().paths_to(component);
    assert_eq!(paths.len(), 2);
    // The occurrence 20 mm along x.
    let second = paths
        .iter()
        .find(|p| {
            doc.assembly()
                .occurrence(p[0])
                .is_some_and(|o| (o.transform.translation[0] - 20.0).abs() < 1e-9)
        })
        .expect("the second occurrence");
    let uid: FeatureUid = extrusion.features[0].parse().unwrap();
    let def: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(def["def"]["extent"]["object"]["type"], "face", "{def}");
    let links = def["def"]["object_links"]
        .as_object()
        .unwrap_or_else(|| panic!("object links\n{def}"));
    assert_eq!(links.len(), 1, "{def}");
    let link = links.values().next().unwrap();
    assert_eq!(link["source"], json!(second[0].to_string()), "{def}");
}
