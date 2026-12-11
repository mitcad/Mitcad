// SPDX-License-Identifier: MIT
//! A derive made in a version of its source design that is not at hand
//! (mitcad#4185), on a synthetic dump with the mock kernel: a part drawn in
//! version 3 of an assembly derives a block; the reference lookup finds the
//! assembly only at another version and marks the derive's source so
//! (`mark_sources_of_other_versions`). The block at hand is not the body the
//! file stores for the derive, so its derive is not the file's state: the
//! bodies the file stores are what it brought, a base feature of them its
//! translation (parametric, read). Without the mark the derive falls back
//! as before.

use super::*;
use crate::references::Referenced;
use std::collections::BTreeMap;

const BLOCK_URN: &str = "urn:mitcad.test:fs.file:vf.block?version=8";
const BLOCK_GUID: &str = "9016787c-cb67-4d88-bd1a-387e9083cdb3";
/// The assembly the part was drawn in, as the derive names it.
const ASSEMBLY_URN: &str = "urn:mitcad.test:fs.file:vf.assembly?version=3";

/// A part whose only item derives the block's body (object 2495) from the
/// assembly, the part and the block placed in it.
fn derive_dump() -> Dump {
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "part.f3d"},
        "document": {"name": "Part", "root_component": "Part"},
        "components": [{"name": "Part", "is_root": true, "_f3d": {"object_id": 1}}],
        "timeline": {"items": [{
            "index": 0, "name": "DerivedContext1", "objectType": "DerivedContext",
            "_f3d": {"component": 1},
            "detail": {
                "source": {"kind": "design", "name": "Assembly",
                           "_f3d": {"key": "00000000000000bb", "urn": ASSEMBLY_URN,
                                    "document_guid": "74c61ef7-0894-4b42-8532-24fb6b04aa22",
                                    "component_object": 3}},
                "placements": [
                    {"transform": [[1.0, 0.0, 0.0, 2.0], [0.0, 1.0, 0.0, 1.0],
                                   [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
                    {}
                ],
                "entities": [{
                    "kind": "body",
                    "placement": {"transform": [[1.0, 0.0, 0.0, -4.0], [0.0, 1.0, 0.0, 1.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
                    "_f3d": {"key": "00000000000000aa", "urn": BLOCK_URN,
                             "document_guid": BLOCK_GUID, "object_id": 2495}
                }]
            }
        }]},
        "_f3d": {"external_documents": [
            {"key": "00000000000000aa", "urn": BLOCK_URN, "version": 8,
             "document_guid": BLOCK_GUID},
            {"key": "00000000000000bb", "urn": ASSEMBLY_URN, "version": 3,
             "document_guid": "74c61ef7-0894-4b42-8532-24fb6b04aa22"}
        ]}
    }))
}

/// Whether the dump's derive carries the mark.
fn marked(dump: &Dump) -> bool {
    let Some(Detail::Other(map)) = dump.timeline_items()[0].detail.as_ref() else {
        return false;
    };
    map["source"]["_f3d"][crate::derive::SOURCE_OTHER_VERSION] == json!(true)
}

#[test]
fn a_derive_made_in_a_version_of_its_source_not_at_hand_is_its_stored_bodies() {
    // The block at hand, found and imported as the derive's document.
    let mut block = Document::new(TestKernel::default());
    let block_report = import_design(
        &mut block,
        &block_dump(),
        &mut NoGeometry,
        &Options::default(),
    );
    let body = block.bodies()[0].uid;
    let entities = BTreeMap::from([(2495, body)]);
    let stored = HashMap::new();
    let sources = HashMap::from([(
        BLOCK_URN.to_owned(),
        Referenced {
            document: &block,
            occurrence_guids: &block_report.components.occurrence_guids,
            occurrence_objects: &block_report.components.occurrence_objects,
            name: "Block".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &entities,
            object_guids: None,
        },
    )]);
    let run = |dump: &Dump| {
        // The file's states: nothing, then the body the derive brought,
        // which the block at hand is not.
        let mut geometry = TestGeometry {
            states: vec![Vec::new(), vec![MockShape::imported("derived body", 6)]],
            items: HashMap::from([(0, 1)]),
            ..TestGeometry::default()
        };
        let mut doc = Document::new(TestKernel::default());
        let report = crate::import_design_with(
            &mut doc,
            dump,
            &mut geometry,
            &Options::default(),
            Some(&sources),
        );
        (report, doc)
    };

    // Another source design's URN marks nothing.
    let mut dump = derive_dump();
    let other = "urn:mitcad.test:fs.file:vf.assembly?version=6".to_owned();
    assert_eq!(
        crate::derive::mark_sources_of_other_versions(&mut dump, &[other]),
        0
    );
    assert!(!marked(&dump));
    // Unmarked: the derive of the block at hand is not the file's state.
    let (report, _) = run(&dump);
    assert_eq!(
        report.items[0].outcome,
        Outcome::Fallback,
        "{}",
        report.text()
    );

    // The assembly found only at another version: the derive's source marked.
    let found = [ASSEMBLY_URN.to_owned()];
    assert_eq!(
        crate::derive::mark_sources_of_other_versions(&mut dump, &found),
        1
    );
    assert!(marked(&dump));
    let (report, doc) = run(&dump);
    let item = &report.items[0];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Read));
    let note = item.note.as_deref().unwrap_or_default();
    assert!(
        note.starts_with(
            "bodies derived from another design in a version of it that is not at hand"
        ),
        "{}",
        report.text()
    );
    // The note names no document.
    assert!(!note.contains("urn:"), "{note}");
    let uid: FeatureUid = item.features[0].parse().unwrap();
    assert_eq!(doc.feature(uid).unwrap().def.type_name(), "base");
    assert_eq!(doc.import_note(uid), None, "{}", report.text());
}
