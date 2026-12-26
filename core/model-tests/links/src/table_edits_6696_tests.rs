// SPDX-License-Identifier: MIT
//! Formulas that read a table of the design themselves, without a parameter
//! between, follow a changed cell (mitcad#6696), with the mock kernel: an
//! Equation Curve of a sketch, a 3D Equation Curve (its formula and its
//! range), a Pipe along each and an option of a linked design, in the undo
//! step of the table's edit or of its CSV import; an edit of another table
//! evaluates none of them.
//!
//! The linked design is the drawer slide of `link_tree_options_tests`: its
//! option Pituus (350 mm or 450 mm, a closed table) sets the travel (300 mm
//! or 400 mm).

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::intersection_curve::curve_polyline;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

use crate::link_tree_options_tests::{insert, listed, saved, travel};

/// The sketch with the Equation Curve, the 3D Equation Curve, and the Pipes
/// along the one and the other.
const SKETCH: &str = "F1";
const CURVE: &str = "F2";
const SKETCH_PIPE: &str = "F3";
const CURVE_PIPE: &str = "F4";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

/// `set_table` of a table of one length, in its column `Value`.
fn table(name: &str, mm: f64) -> Value {
    json!({"cmd": "set_table", "name": name, "table": {
        "columns": [{"name": "Value", "unit": "mm"}], "rows": [[mm]]}})
}

/// A design whose curves and linked option read the table `Rise` (20 mm),
/// and nothing else: the pipes are as thick as the parameter Thickness,
/// which reads the table `Pipes` (1 mm). The table `Spare` nothing reads.
/// The slide's folder, the design, the linked component and the id of the
/// sketch curve's last point.
fn design(name: &str) -> (PathBuf, Document<MockKernel>, ComponentUid, Value) {
    let dir = saved(name, None);
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            table("Rise", 20.0),
            table("Pipes", 1.0),
            table("Spare", 1.0),
            {"cmd": "add_parameter", "name": "Thickness", "expression": "INDEX(Pipes.Value; 1)"},
            {"cmd": "sketch.create", "plane": "xy"},
        ]),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": SKETCH, "mode": "parametric",
               "x": "10*t", "y": "INDEX(Rise.Value; 1) * t^2", "start": 0, "end": "1"}),
    );
    let last = made["points"].as_array().unwrap().last().unwrap().clone();
    for (def, expected) in [
        (
            json!({"type": "equation_curve", "x": "t", "y": "INDEX(Rise.Value; 1) * t",
                   "z": "t^2", "start": 0, "end": "INDEX(Rise.Value; 1) / 10 mm"}),
            CURVE,
        ),
        (
            json!({"type": "pipe", "path": {"sketch": SKETCH, "curves": [made["curve"]]},
                   "size": "Thickness", "operation": "new_body"}),
            SKETCH_PIPE,
        ),
        (
            json!({"type": "pipe", "path": {"feature": CURVE}, "size": "Thickness",
                   "operation": "new_body"}),
            CURVE_PIPE,
        ),
    ] {
        let added = command(&mut doc, json!({"cmd": "add_feature", "def": def}));
        assert_eq!(added["uid"], expected, "{added}");
    }
    let (linked, _) = insert(
        &mut doc,
        &dir,
        json!({"parameters": {"Pituus": "Length = INDEX(Rise.Value; 1) * 10 + 150 mm"}}),
    );
    (dir, doc, linked, last)
}

/// The curves end where a rise of `rise` mm puts them, everything builds,
/// and the slide is as long as it gives: `travel_mm`.
fn assert_shapes(
    doc: &Document<MockKernel>,
    linked: ComponentUid,
    last: &Value,
    rise: f64,
    travel_mm: f64,
) {
    for feature in [SKETCH, CURVE, SKETCH_PIPE, CURVE_PIPE] {
        assert_eq!(
            doc.status(uid(feature)),
            Some(&FeatureStatus::Ok),
            "{feature}"
        );
    }
    let sketch = query(doc, json!({"query": "sketch", "uid": SKETCH}));
    let at = sketch["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *last)
        .map(|e| [0_usize, 1].map(|i| e["at"][i].as_f64().unwrap()))
        .unwrap_or_else(|| panic!("no {last} in {sketch}"));
    assert!((at[0] - 10.0).hypot(at[1] - rise) < 1e-6, "{at:?}");

    // Its range ends at a tenth of the rise.
    let end = rise / 10.0;
    let points = curve_polyline(&doc.feature_curve(uid(CURVE)).expect("a curve"));
    let point = points[points.len() - 1];
    assert!(
        (0..3).all(|i| (point[i] - [end, rise * end, end * end][i]).abs() < 1e-6),
        "{point:?}"
    );

    let options = listed(doc, linked)["link_options"].clone();
    assert_eq!(options["error"], Value::Null, "{options}");
    assert_eq!(travel(doc, linked), travel_mm);
}

/// How many times the kernel was asked for the Pipe `feature`.
fn piped(doc: &Document<MockKernel>, feature: &str) -> usize {
    let lead = format!("pipe {feature} ");
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(&lead))
        .count()
}

#[test]
fn curves_and_linked_options_follow_a_changed_cell() {
    let (dir, mut doc, linked, last) = design("6696-cell");
    assert_shapes(&doc, linked, &last, 20.0, 300.0);
    let before = doc.to_json();
    let depth = doc.undo_depth();
    let pipes = [SKETCH_PIPE, CURVE_PIPE].map(|p| piped(&doc, p));

    // The cell changed: the curves, the pipes along them and the slide in
    // one step. No parameter reads the table.
    let answer = command(&mut doc, table("Rise", 30.0));
    assert_eq!(answer["changed"], json!([]), "{answer}");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Edit Table Rise"));
    assert_shapes(&doc, linked, &last, 30.0, 400.0);
    for (feature, asked) in [SKETCH_PIPE, CURVE_PIPE].into_iter().zip(pipes) {
        assert!(piped(&doc, feature) > asked, "{feature} is built again");
    }
    let changed = doc.to_json();

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_shapes(&doc, linked, &last, 20.0, 300.0);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), changed);
    assert_shapes(&doc, linked, &last, 30.0, 400.0);

    // The same by an import of the table's CSV.
    command(
        &mut doc,
        json!({"cmd": "import_table_csv", "name": "Rise", "csv": "Value [mm]\n20\n"}),
    );
    assert_eq!(doc.undo_depth(), depth + 2);
    assert_eq!(doc.undo_label(), Some("Import Table Rise"));
    assert_shapes(&doc, linked, &last, 20.0, 300.0);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_shapes(&doc, linked, &last, 30.0, 400.0);

    // A length the slide's closed table has no row for: the edit goes
    // through and the slide says so, until a cell gives one it has.
    command(&mut doc, table("Rise", 25.0));
    assert!(
        listed(&doc, linked)["link_options"]["error"].is_string(),
        "{}",
        listed(&doc, linked)
    );
    assert_eq!(travel(&doc, linked), 400.0);
    command(&mut doc, table("Rise", 20.0));
    assert_shapes(&doc, linked, &last, 20.0, 300.0);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_cell_of_another_table_evaluates_none_of_them() {
    let (dir, mut doc, linked, last) = design("6696-other");
    let options = listed(&doc, linked)["link_options"].clone();
    // The curves and the slide's features: what must stay as it is.
    let followers: Vec<FeatureUid> = [uid(SKETCH), uid(CURVE)]
        .into_iter()
        .chain(
            doc.features()
                .filter(|f| f.component == linked)
                .map(|f| f.uid),
        )
        .collect();
    assert!(followers.len() > 2, "the slide has features");

    // A table nothing reads: nothing is recomputed.
    let recomputes = doc.recompute_count();
    let versions = doc.versions();
    command(&mut doc, table("Spare", 5.0));
    assert_eq!(doc.undo_label(), Some("Edit Table Spare"));
    assert_eq!(doc.recompute_count(), recomputes);
    assert_eq!(doc.versions(), versions);

    // One that only the pipes' thickness reads: the pipes are built again,
    // the curves and the slide are not.
    let kept = |doc: &Document<MockKernel>| {
        let (outputs, _) = doc.versions();
        outputs
            .into_iter()
            .filter(|(feature, _)| followers.contains(feature))
            .collect::<Vec<_>>()
    };
    let curves = kept(&doc);
    let pipes = [SKETCH_PIPE, CURVE_PIPE].map(|p| piped(&doc, p));
    let answer = command(&mut doc, table("Pipes", 1.5));
    assert_eq!(answer["changed"], json!(["Thickness"]), "{answer}");
    assert!(doc.recompute_count() > recomputes);
    for (feature, asked) in [SKETCH_PIPE, CURVE_PIPE].into_iter().zip(pipes) {
        assert!(piped(&doc, feature) > asked, "{feature} is built again");
    }
    let evaluated = doc.stats().evaluated;
    assert!(
        !followers.iter().any(|f| evaluated.contains(f)),
        "{evaluated:?}"
    );
    assert_eq!(kept(&doc), curves);
    assert_eq!(listed(&doc, linked)["link_options"], options);
    assert_shapes(&doc, linked, &last, 20.0, 300.0);
    mitcad_model::testing::remove_temp(&dir);
}
