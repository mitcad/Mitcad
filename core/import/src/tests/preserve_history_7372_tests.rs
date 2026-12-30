// SPDX-License-Identifier: MIT
//! Preserve Parametric History (`Options::preserve_history`, mitcad#7372)
//! on synthetic designs with the mock kernel: a rounding that does not
//! build stays with its definition and so do the items after it, also
//! through a save, and repairing it brings the chain back; an item no
//! definition is read for, or that was not tried, keeps its place, name
//! and reason. The bodies stored in the file take no item's place. What
//! the picks of a kept item become needs real geometry: `cli.preserve_history`.

use super::*;
use mitcad_import_base::notes::{KEPT_FAILED, KEPT_UNCOMPARED};
use mitcad_model::{FaceName, FeatureEntry};

/// The dump of `items`, whose rounding radius d5 is an expression of the
/// block's height d2: `radius`, `value` in cm.
fn chain_dump(items: &[Value], radius: &str, value: f64) -> Dump {
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "chain.f3d"},
        "parameters": {"model": [
            {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm"},
            {"name": "d3", "expression": "0.0 deg", "value": 0.0, "unit": "deg"},
            {"name": "d5", "expression": radius, "value": value, "unit": "mm"},
            {"name": "d6", "expression": "1 mm", "value": 0.1, "unit": "mm"}
        ]},
        "timeline": {"items": items}
    }))
}

fn edge_kernel() -> MockKernel {
    MockKernel {
        edge_points: true,
        ..replay_kernel()
    }
}

/// The block, Fillet1 on an edge of it, Chamfer1 on another and Extrude4, a
/// body of its own, with the bodies the file stores after each.
fn chain() -> (Dump, TestGeometry) {
    let mut items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let replayed = |items: &[Value]| {
        let mut doc = Document::new(edge_kernel());
        let report = import(&mut doc, &chain_dump(items, "d2 * 5", 5.0));
        assert!(
            report.items[1..]
                .iter()
                .all(|i| i.outcome == Outcome::Parametric),
            "{}",
            report.text()
        );
        shapes(&doc)
    };
    let block = replayed(&items);
    let edge = |(a, b): &(FaceName, FaceName)| {
        let p = edge_point(a, b);
        json!({"kind": "edge", "length": 0.1,
               "mid_point": [p[0] / 10.0, p[1] / 10.0, p[2] / 10.0]})
    };
    // Two edges without a face in common: rounding one leaves the other.
    let edges = &block[0].edges;
    let rounded = &edges[0];
    let bevelled = edges
        .iter()
        .find(|(a, b)| ![a, b].iter().any(|f| **f == rounded.0 || **f == rounded.1))
        .expect("an edge apart from the first");
    items.push(
        json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
               "detail": {"edgeSets": [{"radius": param("d5", "d2 * 5", 5.0, "mm"),
                                        "edges": [edge(rounded)]}]}}),
    );
    items.push(
        json!({"index": 3, "name": "Chamfer1", "objectType": "ChamferFeature",
               "detail": {"chamferType": "EqualDistanceChamferType",
                          "cornerType": "ChamferCornerType",
                          "edgeSets": [{"distance": param("d6", "1 mm", 0.1, "mm"),
                                        "edges": [edge(bevelled)]}]}}),
    );
    items.push(extrude(4, 0, "NewBodyFeatureOperation", "d2"));
    let states = vec![
        Vec::new(),
        block,
        replayed(&items[..3]),
        replayed(&items[..4]),
        replayed(&items),
    ];
    let geometry = TestGeometry {
        states,
        items: HashMap::from([(1, 1), (2, 2), (3, 3), (4, 4)]),
        ..TestGeometry::default()
    };
    (chain_dump(&items, "d2 * 5", 5.0), geometry)
}

fn preserving() -> Options {
    Options {
        preserve_history: true,
        undo_label: Some("Import chain.f3d".to_owned()),
        ..Options::default()
    }
}

fn names(doc: &Document<MockKernel>) -> Vec<&str> {
    doc.features().map(|f| f.name.as_str()).collect()
}

fn named<'a>(doc: &'a Document<MockKernel>, name: &str) -> &'a FeatureEntry {
    doc.features()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name} in {:?}", names(doc)))
}

/// The features that fail.
fn failing(doc: &Document<MockKernel>) -> Vec<&str> {
    doc.features()
        .filter(|f| doc.status(f.uid).and_then(|s| s.error()).is_some())
        .map(|f| f.name.as_str())
        .collect()
}

fn brings_stored_bodies(doc: &Document<MockKernel>) -> bool {
    doc.features().any(|f| f.def.type_name() == "base")
}

fn expression(doc: &Document<MockKernel>, name: &str) -> String {
    let parameters = doc.parameters();
    let id = parameters.find(name).expect(name);
    parameters.get(id).expect(name).expression().to_string()
}

#[test]
fn a_failed_rounding_and_its_chain_stay_editable() {
    let (dump, mut geometry) = chain();
    let failing_kernel = || {
        let kernel = edge_kernel();
        kernel.fail.borrow_mut().insert("fillet");
        kernel
    };
    let mut doc = Document::new(failing_kernel());
    let report = import_design(&mut doc, &dump, &mut geometry, &preserving());
    let text = report.text();
    let note = |k: usize| report.items[k].note.as_deref().unwrap_or_default();
    assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
    assert_eq!(report.items[2].outcome, Outcome::Failed, "{text}");
    assert!(
        note(2).starts_with(KEPT_FAILED) && note(2).contains("fillet failed"),
        "{text}"
    );
    for after in [3, 4] {
        assert_eq!(report.items[after].outcome, Outcome::Parametric, "{text}");
        assert!(note(after).contains(KEPT_UNCOMPARED), "{text}");
    }
    // Each in its place once, the rounding alone failing, and none of the
    // file's bodies: the bevelled block and the independent one.
    let order = ["Sketch1", "Extrude1", "Fillet1", "Chamfer1", "Extrude4"];
    assert_eq!(names(&doc), order, "{text}");
    assert_eq!(failing(&doc), ["Fillet1"], "{text}");
    assert!(!brings_stored_bodies(&doc), "{text}");
    assert_eq!(doc.bodies().len(), 2, "{text}");

    // Saved and opened again it is the same, and there it is repaired.
    let mut doc = Document::from_json(&doc.to_json(), failing_kernel()).unwrap();
    doc.recompute();
    assert_eq!(names(&doc), order);
    assert_eq!(failing(&doc), ["Fillet1"]);
    assert_eq!(expression(&doc, "d5"), "d2 * 5");
    doc.kernel().fail.borrow_mut().clear();
    doc.set_parameter_expression("d5", "d2 / 5", None).unwrap();
    assert_eq!(failing(&doc), Vec::<&str>::new());
    let chained = |doc: &Document<MockKernel>, radius: &str| {
        shapes(doc).iter().any(|s| {
            s.history.starts_with("chamfer(fillet(") && s.history.contains(&format!(",{radius})"))
        })
    };
    assert!(chained(&doc, "2"), "{:?}", shapes(&doc));
    // An earlier dimension reaches the last feature of the chain.
    doc.set_parameter_expression("d2", "20 mm", None).unwrap();
    assert_eq!(failing(&doc), Vec::<&str>::new());
    assert!(chained(&doc, "4"), "{:?}", shapes(&doc));

    // Preserve Geometry and --no-fallback are as they were: the file's
    // bodies stand in for the rounding, or it is left out. (Either way the
    // items after it start from the file's state before them, brought in by
    // a base feature.)
    for (fallback, rounding) in [(true, Outcome::Fallback), (false, Outcome::Skipped)] {
        let (dump, mut geometry) = chain();
        let mut doc = Document::new(failing_kernel());
        let options = Options {
            fallback,
            ..Options::default()
        };
        let report = import_design(&mut doc, &dump, &mut geometry, &options);
        let text = report.text();
        assert_eq!(report.items[2].outcome, rounding, "{text}");
        assert_eq!(report.items[2].features.is_empty(), !fallback, "{text}");
        assert!(brings_stored_bodies(&doc), "{text}");
        assert!(
            !doc.features().any(|f| f.def.type_name() == "fillet"),
            "{text}"
        );
        assert!(
            report.items.iter().all(|i| i.outcome != Outcome::Failed),
            "{text}"
        );
    }
}

/// An item without a definition, one the kernel hung on and those after a
/// stop: placeholders, the rest replayed, and all of it one undo step.
#[test]
fn items_without_a_result_keep_their_places_without_the_files_bodies() {
    let undecoded = || {
        let (dump, geometry) = chain();
        let mut value = serde_json::to_value(&dump).unwrap();
        value["timeline"]["items"][2] =
            json!({"index": 2, "name": "Extrude2", "objectType": "ExtrudeFeature"});
        (Dump::from_json(&value.to_string()).unwrap(), geometry)
    };
    type Case = (fn(&mut Options), Vec<(usize, &'static str)>);
    let cases: [Case; 3] = [
        (|_| (), vec![(2, "no details decoded")]),
        (|o| o.hung_items = vec![2], vec![(2, "did not finish")]),
        (
            |o| o.stop_at = Some(2),
            vec![(2, STOPPED), (3, STOPPED), (4, STOPPED)],
        ),
    ];
    for (set, placed) in cases {
        let (dump, mut geometry) = undecoded();
        let mut options = preserving();
        set(&mut options);
        let mut doc = Document::new(edge_kernel());
        let report = import_design(&mut doc, &dump, &mut geometry, &options);
        let text = report.text();
        assert_eq!(
            names(&doc),
            ["Sketch1", "Extrude1", "Extrude2", "Chamfer1", "Extrude4"],
            "{text}"
        );
        assert!(!brings_stored_bodies(&doc), "{text}");
        for (k, item) in report.items.iter().enumerate().skip(1) {
            let feature = named(&doc, &item.name);
            let reason = placed.iter().find(|(at, _)| *at == k).map(|(_, why)| why);
            assert_eq!(
                feature.def.type_name() == "placeholder",
                reason.is_some(),
                "{}: {text}",
                item.name
            );
            if let Some(why) = reason {
                assert_eq!(item.outcome, Outcome::Skipped, "{text}");
                let note = item.note.as_deref().unwrap_or_default();
                assert!(note.contains(why), "{}: {note}\n{text}", item.name);
            }
        }
        assert_eq!(doc.undo_depth(), 1, "{text}");
        assert!(doc.undo().is_some());
        assert_eq!(doc.features().count(), 0, "{text}");
    }
}
