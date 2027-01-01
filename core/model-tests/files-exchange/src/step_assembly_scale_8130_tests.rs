// SPDX-License-Identifier: MIT
//! A large STEP assembly as components (mitcad#8130, cloud report 2805: the
//! program ran out of memory while it placed the parts), with the mock
//! kernel: the parts, their placements and their faces' colours take a few
//! edits however many there are, not one each, which copied the whole
//! definition every time.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::exchange::{FaceColor, ImportAssembly, ImportBody, ImportInstance, ImportPart};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{ComponentUid, Document, RecomputeMonitor, Transform};
use mitcad_model_api::DocumentApi;

const PATH: &str = "/models/plant.step";
/// Sub-assemblies, each nested in the one before it, and the parts each
/// places twice.
const DEEP: usize = 10;
const EACH: usize = 40;

fn instance(part: usize, x: usize) -> ImportInstance {
    ImportInstance {
        part,
        name: None,
        transform: Transform::translation([x as f64, 0.0, 0.0]),
    }
}

/// Sub-assemblies one in the other, each placing its own parts twice and the
/// first part of all once more, the last one the first sub-assembly too (an
/// assembly that contains itself). Every part has the same name and a face
/// of its own colour.
fn plant() -> ImportAssembly<MockShape> {
    let parts = (0..DEEP).map(|level| {
        let mut instances: Vec<ImportInstance> = (0..EACH)
            .flat_map(|i| {
                let part = DEEP + level * EACH + i;
                [instance(part, i), instance(part, 1000 + i)]
            })
            .collect();
        instances.push(instance(DEEP, 5000));
        instances.push(instance((level + 1) % DEEP, 100));
        ImportPart {
            name: Some(format!("Unit {level}")),
            bodies: Vec::new(),
            instances,
        }
    });
    let solids = (0..DEEP * EACH).map(|i| ImportPart {
        name: Some("Bolt".to_owned()),
        bodies: vec![ImportBody {
            name: Some("Bolt".to_owned()),
            color: None,
            shape: MockShape::imported(&format!("bolt {i}"), 6),
            face_colors: vec![FaceColor {
                face: 1,
                color: [0.0, 1.0, 0.0],
            }],
        }],
        instances: Vec::new(),
    });
    ImportAssembly {
        parts: parts.chain(solids).collect(),
        roots: vec![instance(0, 0), instance(0, 10_000)],
    }
}

/// A design with a component of the user's and a step undone, and the file.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for name in ["Mine", "Undone"] {
        doc.add_component(Some(name), ComponentUid::ROOT, Transform::IDENTITY)
            .expect("the component is added");
    }
    doc.undo().expect("a step to undo");
    doc.kernel()
        .assemblies
        .borrow_mut()
        .insert(PATH.to_owned(), plant());
    doc
}

fn import(doc: &mut Document<MockKernel>) -> Result<Value, String> {
    let command = json!({"cmd": "import_file", "path": PATH, "wrap": false});
    doc.command(&command.to_string())
        .map(|answer| serde_json::from_str(&answer).expect("JSON"))
        .map_err(|e| e.to_string())
}

/// A cancel while the bodies come in, after the parts were placed, leaves
/// the design, Undo and Redo; the same import then succeeds: every part one
/// component, placed where the file has it, in one undo step and with reads
/// of the occurrences that grow with their number, not with its square.
#[test]
fn a_large_assembly_is_placed_in_one_edit() {
    let mut doc = design();
    let state = |doc: &Document<MockKernel>| {
        (
            doc.to_json(),
            doc.revision(),
            doc.undo_depth(),
            doc.redo_revision(),
        )
    };
    let before = state(&doc);
    let monitor = Arc::new(RecomputeMonitor::new());
    *doc.kernel().cancel_on.borrow_mut() = Some(("adopt", Arc::clone(&monitor)));
    doc.set_monitor(Some(monitor));
    assert_eq!(
        import(&mut doc).unwrap_err(),
        "the computation was canceled"
    );
    assert_eq!(state(&doc), before);
    *doc.kernel().cancel_on.borrow_mut() = None;
    doc.set_monitor(None);

    let read = doc.assembly().lookups();
    let answer = import(&mut doc).expect("the import after the cancelled one");
    let read = doc.assembly().lookups() - read;

    let solids = DEEP * EACH;
    // Each part twice, its first once more a level, each sub-assembly in the
    // one before it, the first one twice in the design.
    let placed = 2 * solids + DEEP + (DEEP - 1) + 2;
    assert_eq!(answer["occurrences"], placed);
    assert_eq!(
        answer["components"].as_array().unwrap().len(),
        DEEP + solids
    );
    assert_eq!(
        answer["warnings"],
        json!(["Unit 0: Unit 0 cannot be placed in Unit 9, which is in it"])
    );
    let assembly = doc.assembly();
    assert_eq!(assembly.occurrences.len(), placed + 1);
    let names: BTreeSet<&str> = assembly
        .components
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names.len(), DEEP + solids + 1);
    assert!(names.contains("Bolt") && names.contains(&*format!("Bolt ({})", solids - 1)));
    // The numbers in the names of a part's occurrences count on.
    let first = assembly
        .components
        .iter()
        .find(|c| c.name == "Bolt")
        .unwrap()
        .uid;
    let numbers: Vec<u32> = assembly.occurrences_of(first).map(|o| o.number).collect();
    assert_eq!(numbers, (1..=2 + DEEP as u32).collect::<Vec<_>>());
    // The deepest sub-assembly's last part, through every level.
    let deepest = format!("Bolt ({})", solids - 1);
    let last = assembly
        .components
        .iter()
        .find(|c| c.name == deepest)
        .unwrap()
        .uid;
    let mut at: Vec<f64> = doc
        .instances()
        .iter()
        .filter(|i| i.component == last)
        .map(|i| i.transform.translation[0])
        .collect();
    at.sort_by(f64::total_cmp);
    let deep = ((DEEP - 1) * 100 + EACH - 1) as f64;
    assert_eq!(at, [deep, deep + 1000.0, deep + 10_000.0, deep + 11_000.0]);
    // Every part's coloured face, all of one appearance.
    assert_eq!(doc.custom_appearances().len(), 1);
    assert!(
        doc.bodies()
            .iter()
            .all(|b| doc.face_appearances(b.uid).len() == 1)
    );
    // One edit each for a placement read 340,000 for these occurrences only
    // to number them, and a search for each new component's paths, to see
    // whether a hidden parent keeps it out of sight, 4,000,000.
    assert!(read < 100 * placed as u64, "{read} occurrences read");

    assert_eq!(doc.undo_depth(), before.2 + 1);
    assert_eq!(doc.undo_label(), Some("Import plant.step"));
    doc.undo().expect("the import");
    assert_eq!(doc.assembly().components.len(), 1);
    assert!(doc.bodies().is_empty() && doc.custom_appearances().is_empty());
}
