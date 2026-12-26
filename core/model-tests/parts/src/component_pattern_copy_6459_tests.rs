// SPDX-License-Identifier: MIT
//! Copies of an assembly with a pattern or a mirror of its components
//! (mitcad#6459), with the mock kernel: Paste New, an inserted copy of a
//! design and Make Unique give an assembly whose pattern repeats the
//! copied part and owns the copied occurrences, so that every part is
//! there once, whichever placement of the assembly the pattern was made
//! in; a mirror's mirrored component is copied with it; and the assembly
//! that stays keeps its pattern when the placement it was made in is made
//! unique.

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, FileFormat, InsertOptions};
use serde_json::{Value, json};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn box_at(corner: [f64; 2], size: [f64; 3]) -> Value {
    json!({"type": "box", "plane": "xy", "corner": corner, "length": size[0],
           "width": size[1], "height": size[2], "operation": "new_body"})
}

fn shift(x: f64, y: f64) -> Transform {
    Transform::translation([x, y, 0.0])
}

/// An assembly (O1) of a part (O2) with a box for each of `boxes`; the
/// assembly active.
fn assembly(
    doc: &mut Document<MockKernel>,
    boxes: &[([f64; 2], [f64; 3])],
) -> (ComponentUid, OccurrenceUid, OccurrenceUid) {
    let (assembly, occurrence) = doc
        .create_component(Some("Assembly"), Transform::IDENTITY, true)
        .unwrap();
    let (_, part) = doc
        .create_component(Some("Part"), Transform::IDENTITY, true)
        .unwrap();
    for (corner, size) in boxes {
        add(doc, box_at(*corner, *size));
    }
    doc.activate_component(assembly).unwrap();
    (assembly, occurrence, part)
}

const CUBE: [([f64; 2], [f64; 3]); 1] = [([0.0, 0.0], [10.0, 10.0, 10.0])];

/// Three of the component at `source` along x, 20 apart; with `context`,
/// the placement of the assembly it is made in.
fn row(source: String, context: Option<OccurrenceUid>) -> Value {
    let mut value = json!({"type": "rectangular_pattern",
        "objects": {"type": "components", "occurrences": [source]},
        "direction1": {"axis": "x", "quantity": 3, "distance": 20},
        "distance_type": "spacing"});
    if let Some(context) = context {
        value["context"] = json!(context.to_string());
    }
    value
}

/// Where the design shows the bodies of what is placed in the root at
/// `top`, in order.
fn shown(doc: &Document<MockKernel>, top: OccurrenceUid) -> Vec<[i64; 2]> {
    let mut out: Vec<[i64; 2]> = doc
        .instances()
        .into_iter()
        .filter(|i| i.path.first() == Some(&top))
        .map(|i| {
            let [x, y, _] = i.transform.translation;
            [x.round() as i64, y.round() as i64]
        })
        .collect();
    out.sort_unstable();
    out
}

/// The one pattern or mirror of components in `component`.
fn pattern_in(doc: &Document<MockKernel>, component: ComponentUid) -> FeatureUid {
    let found: Vec<FeatureUid> = doc
        .features()
        .filter(|f| f.component == component)
        .map(|f| f.uid)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0]
}

/// `component` holds the part and the `copies` its pattern made, all the
/// pattern's own, and everything builds.
fn assert_owned(doc: &Document<MockKernel>, component: ComponentUid, copies: usize) {
    let pattern = pattern_in(doc, component);
    let owned: Vec<bool> = doc
        .assembly()
        .children(component)
        .map(|o| o.pattern.as_ref().is_some_and(|p| p.feature == pattern))
        .collect();
    assert_eq!(owned.iter().filter(|o| **o).count(), copies, "{owned:?}");
    assert_eq!(owned.len(), copies + 1, "{owned:?}");
    for f in doc.features() {
        assert_eq!(doc.status(f.uid), Some(&FeatureStatus::Ok), "{}", f.name);
    }
}

#[test]
fn a_pasted_assembly_repeats_its_own_part() {
    // The pattern with the assembly's placement stored, and without.
    for stored in [true, false] {
        let mut doc = Document::new(MockKernel::default());
        let (_, occurrence, part) = assembly(&mut doc, &CUBE);
        add(
            &mut doc,
            row(format!("{occurrence}/{part}"), stored.then_some(occurrence)),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (copy, placed) = doc.paste_new(occurrence, Some(shift(0.0, 100.0))).unwrap();
        assert_owned(&doc, copy, 2);
        assert_eq!(shown(&doc, placed), [[0, 100], [20, 100], [40, 100]]);
        assert_eq!(shown(&doc, occurrence), [[0, 0], [20, 0], [40, 0]]);
        // The copy's pattern is its own: suppressed, only its copies go.
        let pattern = pattern_in(&doc, copy);
        doc.set_suppressed(pattern, true).unwrap();
        assert_eq!(shown(&doc, placed), [[0, 100]]);
        assert_eq!(shown(&doc, occurrence).len(), 3);
    }
}

#[test]
fn a_pasted_assembly_follows_from_another_placement_than_its_patterns() {
    let mut doc = Document::new(MockKernel::default());
    let (original, occurrence, part) = assembly(&mut doc, &CUBE);
    add(
        &mut doc,
        row(format!("{occurrence}/{part}"), Some(occurrence)),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .add_occurrence(original, ComponentUid::ROOT, shift(0.0, 50.0))
        .unwrap();
    let (copy, placed) = doc.paste_new(second, Some(shift(0.0, 100.0))).unwrap();
    assert_owned(&doc, copy, 2);
    assert_eq!(shown(&doc, placed), [[0, 100], [20, 100], [40, 100]]);
}

#[test]
fn making_an_assembly_unique_places_each_part_once() {
    // Placed once; and placed twice, the pattern made in the placement
    // that is made unique or in the other one.
    for (placements, unique) in [(1, 0), (2, 0), (2, 1)] {
        let what = format!("placement {unique} of {placements}");
        let mut doc = Document::new(MockKernel::default());
        let (original, occurrence, part) = assembly(&mut doc, &CUBE);
        add(
            &mut doc,
            row(format!("{occurrence}/{part}"), Some(occurrence)),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let mut placed = vec![occurrence];
        if placements == 2 {
            placed.push(
                doc.add_occurrence(original, ComponentUid::ROOT, shift(0.0, 50.0))
                    .unwrap(),
            );
        }
        let (copy, _) = doc.make_unique(placed[unique]).unwrap();
        assert_ne!(copy, original, "{what}");
        for (i, at) in placed.iter().enumerate() {
            let y = 50 * i64::try_from(i).unwrap();
            assert_eq!(shown(&doc, *at), [[0, y], [20, y], [40, y]], "{what}");
        }
        if placements == 2 {
            assert_owned(&doc, original, 2);
            assert_owned(&doc, copy, 2);
        } else {
            let children = doc.assembly().children(copy).count();
            assert_eq!(children, 3, "{what}");
        }
        // One undo step takes it back.
        doc.undo();
        assert_eq!(shown(&doc, occurrence), [[0, 0], [20, 0], [40, 0]]);
    }
}

#[test]
fn an_inserted_copy_of_a_design_repeats_its_own_part() {
    // A project's design is saved in its project.
    let dir = mitcad_model::testing::unique_temp_path("6459-insert");
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    std::fs::create_dir_all(&designs).unwrap();
    let file = designs.join("row.mitcad");
    let mut design = Document::new(MockKernel::default());
    let (_, part) = design
        .create_component(Some("Part"), Transform::IDENTITY, true)
        .unwrap();
    add(&mut design, box_at(CUBE[0].0, CUBE[0].1));
    design.activate_component(ComponentUid::ROOT).unwrap();
    add(&mut design, row(part.to_string(), None));
    design.save_file(&file, FileFormat::Project).unwrap();

    // Into a design with a part of its own, whose ids the file's meet.
    let mut doc = Document::new(MockKernel::default());
    assembly(&mut doc, &CUBE);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let options = InsertOptions {
        link: false,
        base: Some(designs),
        transform: shift(0.0, 100.0),
        ..InsertOptions::default()
    };
    let (copy, placed) = doc
        .insert_component(file.to_str().unwrap(), &options)
        .unwrap();
    assert_owned(&doc, copy, 2);
    assert_eq!(shown(&doc, placed), [[0, 100], [20, 100], [40, 100]]);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_pasted_mirror_brings_its_mirrored_component() {
    // An L of unequal heights with one edge rounded: symmetric about none
    // of its own planes, so that the mirror makes a mirrored part.
    let ell = [
        ([10.0, 14.0], [10.0, 2.0, 5.0]),
        ([10.0, 16.0], [2.0, 6.0, 3.0]),
    ];
    let mut doc = Document::new(MockKernel::default());
    let (original, occurrence, part) = assembly(&mut doc, &ell);
    let ell_part = doc.assembly().occurrence(part).unwrap().component;
    let long = doc.features().next().unwrap().uid;
    doc.activate_component(ell_part).unwrap();
    add(
        &mut doc,
        json!({"type": "fillet", "body": BodyUid::new(long, 0),
               "edges": [format!("E{{{long}:top|{long}:side0}}")], "radius": 1}),
    );
    doc.activate_component(original).unwrap();
    let mirror = add(
        &mut doc,
        json!({"type": "mirror",
               "objects": {"type": "components", "occurrences": [format!("{occurrence}/{part}")]},
               "plane": "yz", "context": occurrence.to_string()}),
    );
    let mirrored = |doc: &Document<MockKernel>, uid: FeatureUid| -> Vec<ComponentUid> {
        let FeatureDef::Mirror(def) = &doc.feature(uid).unwrap().def else {
            panic!("a mirror");
        };
        def.mirrored.iter().map(|m| m.component).collect()
    };
    let made = mirrored(&doc, mirror);
    assert_eq!(made.len(), 1, "the mirror makes a mirrored component");
    let components = doc.assembly().components.len();
    doc.activate_component(ComponentUid::ROOT).unwrap();

    let (copy, placed) = doc.paste_new(occurrence, Some(shift(0.0, 100.0))).unwrap();
    // The assembly, the part and its mirrored component, each once more.
    assert_eq!(doc.assembly().components.len(), components + 3);
    assert_owned(&doc, copy, 1);
    let copied = mirrored(&doc, pattern_in(&doc, copy));
    assert_eq!(copied.len(), 1);
    assert_ne!(copied, made);
    let children: Vec<ComponentUid> = doc.assembly().children(copy).map(|o| o.component).collect();
    assert!(children.contains(&copied[0]), "{children:?}");
    assert_eq!(
        shown(&doc, placed).len(),
        shown(&doc, occurrence).len(),
        "as many bodies as the original"
    );
    // The mirrored part's bodies are those of the copied part: with that
    // one's first box deleted, the original's stay.
    let part_copy = children.iter().find(|c| **c != copied[0]).unwrap();
    let boxed = doc
        .features()
        .find(|f| f.component == *part_copy)
        .unwrap()
        .uid;
    let before = shown(&doc, occurrence).len();
    doc.delete_feature(boxed, true).unwrap();
    assert_eq!(shown(&doc, occurrence).len(), before);
    assert_eq!(mirrored(&doc, mirror), made);
}
