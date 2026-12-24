// SPDX-License-Identifier: MIT
//! The copies of another document's components evaluated side by side
//! (mitcad#5920), on a synthetic dump with the mock kernel: a part document
//! with two components, a block in each, placed once in an assembly. With
//! more than one thread the fill's recompute evaluates the two blocks on the
//! recompute's workers (mitcad#842); the assembly is the one of one thread:
//! the same features with the same uids, names and components, the same
//! bodies, and the recompute workers given back once the fills end.

use super::*;
use crate::references::Referenced;
use mitcad_model::features::SketchPlane;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::WorkerLog;
use std::sync::Arc;

const PART_URN: &str = "urn:mitcad.test:fs.file:vf.twoblocks?version=1";

/// The name of the recompute's worker threads (`mitcad-model`).
const WORKER: &str = "mitcad-recompute-worker";

/// No bodies named by body objects (no derive names them).
static NO_ENTITIES: std::collections::BTreeMap<u64, BodyUid> = std::collections::BTreeMap::new();

/// A 10 x 10 x 5 block in the active component: its extrude.
fn block(doc: &mut Document<MockKernel>) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(
        &def(json!({"type": "extrude",
                    "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": 5.0},
                    "operation": "new_body"})),
        None,
    )
    .unwrap()
    .uid
}

/// The part: components A and B, each with a block of its own; with the
/// `results` of its features for the copies to take (mitcad#6081), or
/// without, so that the copies evaluate them.
fn two_block_part(results: bool) -> Document<MockKernel> {
    let mut part = Document::new(MockKernel::default());
    for (name, x) in [("A", 0.0), ("B", 40.0)] {
        part.create_component(Some(name), Transform::translation([x, 0.0, 0.0]), true)
            .unwrap();
        block(&mut part);
        part.activate_component(ComponentUid::ROOT).unwrap();
    }
    part.keep_for_copies(results);
    part
}

/// The assembly: the part's root component placed once, 1 cm along x.
fn assembly_dump() -> Dump {
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "assembly.f3d"},
        "document": {"name": "Assembly", "root_component": "Assembly"},
        "components": [{"name": "Assembly", "is_root": true, "_f3d": {"object_id": 1}}],
        "occurrences": [{
            "transform": [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0],
                          [0.0, 0.0, 0.0, 1.0]],
            "isReferencedComponent": true,
            "children": [],
            "_f3d": {"object_id": 10, "component_object": 1, "external_key": "00000000000000cc",
                     "external_document": PART_URN,
                     "guids": ["c0ffee00-0000-4000-8000-0000000059a1"]}
        }],
        "timeline": {"items": []},
        "_f3d": {"external_documents": [{"key": "00000000000000cc", "urn": PART_URN, "version": 1}]}
    }))
}

/// The assembly imported with `threads` threads (no progress: the fill
/// takes them all), and what its kernel and the kernel's forks did. The
/// part has the `results` of its features or not ([`two_block_part`]).
fn import_with(
    threads: usize,
    results: bool,
) -> (Document<MockKernel>, DesignReport, Arc<WorkerLog>) {
    let part = two_block_part(results);
    let guids = HashMap::new();
    let objects = HashMap::new();
    let stored = HashMap::new();
    let sources = HashMap::from([(
        PART_URN.to_owned(),
        Referenced {
            document: &part,
            occurrence_guids: &guids,
            occurrence_objects: &objects,
            name: "Part".to_owned(),
            stored_bodies: &stored,
            entity_bodies: &NO_ENTITIES,
            object_guids: None,
        },
    )]);
    let mut doc = Document::new(MockKernel::default());
    // (One worker whatever MITCAD_RECOMPUTE_WORKERS says: the import's
    // threads alone decide.)
    doc.set_recompute_workers(1);
    let log = Arc::new(WorkerLog::default());
    *doc.kernel().workers.borrow_mut() = Some(log.clone());
    let options = Options {
        threads,
        ..Options::default()
    };
    let report = crate::import_design_with(
        &mut doc,
        &assembly_dump(),
        &mut NoGeometry,
        &options,
        Some(&sources),
    );
    (doc, report, log)
}

/// Each feature's uid, name, type and component's name, in timeline order.
fn features(doc: &Document<MockKernel>) -> Vec<(FeatureUid, String, &'static str, String)> {
    let a = doc.assembly();
    doc.features()
        .map(|f| {
            (
                f.uid,
                f.name.clone(),
                f.def.type_name(),
                a.name(f.component),
            )
        })
        .collect()
}

/// The extrusions that began on the recompute's workers.
fn on_workers(log: &WorkerLog) -> usize {
    log.events()
        .iter()
        .filter(|e| e.op == "extrusion begins" && e.thread == WORKER)
        .count()
}

#[test]
fn the_copies_components_are_evaluated_on_the_recompute_workers_as_one_thread_does() {
    let (mut serial, serial_report, serial_log) = import_with(1, false);
    let (mut parallel, parallel_report, parallel_log) = import_with(4, false);
    // The part filled in both, its two blocks copied.
    for report in [&serial_report, &parallel_report] {
        let link = &report.components.link;
        assert_eq!(link.linked.len(), 1, "{link:?}");
        assert!(link.failed.is_empty(), "{link:?}");
    }
    // One thread evaluates every feature on the import's own; with four,
    // the two blocks' components go to the recompute's workers.
    assert_eq!(on_workers(&serial_log), 0, "{:?}", serial_log.events());
    assert!(
        on_workers(&parallel_log) > 0,
        "no extrusion on a recompute worker: {:?}",
        parallel_log.events()
    );
    // The workers are the import's while it fills only: the document's
    // own recomputes after it run on one thread again.
    assert_eq!(parallel.recompute_workers(), 1);
    // The same design: features with their uids, names and components,
    // and the bodies of each component.
    serial.recompute();
    parallel.recompute();
    let made = features(&parallel);
    assert_eq!(made, features(&serial));
    assert_eq!(
        made.iter().filter(|f| f.2 == "extrude").count(),
        2,
        "{made:?}"
    );
    let bodies = |doc: &Document<MockKernel>| {
        doc.assembly()
            .components
            .iter()
            .map(|c| (c.name.clone(), doc.component_bodies(c.uid).len()))
            .collect::<Vec<_>>()
    };
    assert_eq!(bodies(&parallel), bodies(&serial));
    assert_eq!(parallel.bodies().len(), 2);
}

#[test]
fn a_filled_component_takes_the_results_of_its_document() {
    // mitcad#6081: the part's blocks, evaluated in its own import, are not
    // evaluated again for its copy, on one thread or on several; the
    // assembly is the one whose copies evaluate them.
    let (evaluating, _, log) = import_with(1, false);
    let extrusions = |log: &WorkerLog| {
        log.events()
            .iter()
            .filter(|e| e.op == "extrusion begins")
            .count()
    };
    assert_eq!(extrusions(&log), 2, "{:?}", log.events());
    let bodies = |doc: &Document<MockKernel>| {
        doc.bodies()
            .iter()
            .map(|b| (b.uid, b.shape.clone()))
            .collect::<Vec<_>>()
    };
    for threads in [1, 4] {
        let (taking, report, log) = import_with(threads, true);
        let link = &report.components.link;
        assert_eq!(link.linked.len(), 1, "{link:?}");
        assert_eq!(extrusions(&log), 0, "{threads}: {:?}", log.events());
        assert_eq!(features(&taking), features(&evaluating), "{threads}");
        assert_eq!(bodies(&taking).len(), 2, "{threads}");
        assert_eq!(bodies(&taking), bodies(&evaluating), "{threads}");
    }
}
