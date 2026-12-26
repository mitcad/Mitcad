// SPDX-License-Identifier: MIT
//! A table pattern whose rows' values are looked up in another table than
//! the pattern's own, through a parameter, follows a changed cell of that
//! table (mitcad#6721), with the mock kernel: blocks as wide as the head of
//! a screw, whose size each row gives. The design's own screw is another
//! than the rows', so that only the copies tell the difference.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{corner, def, extrude, num, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, Instance, ValueInput};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

/// `set_table` of the screws: each one's size and head diameter.
fn screws(rows: &[(&str, f64)]) -> Value {
    json!({"cmd": "set_table", "name": "Screws", "table": {
        "columns": [{"name": "Size", "unit": "Text"}, {"name": "dk", "unit": "mm"}],
        "rows": rows}})
}

/// `set_table` of a table of one length, in its column `Value`.
fn length(name: &str, mm: f64) -> Value {
    json!({"cmd": "set_table", "name": name, "table": {
        "columns": [{"name": "Value", "unit": "mm"}], "rows": [[mm]]}})
}

struct Blocks {
    doc: Document<MockKernel>,
    /// The block as wide as the screw's head.
    block: FeatureUid,
    /// The boss, left out where the head is under 6 mm.
    boss: FeatureUid,
    pattern: FeatureUid,
}

/// The tables Screws (M3 5.5, M4 7, M5 8.5 mm), Others (3 mm) and Spare,
/// which nothing reads; the parameters Size = 'M5', Other (looked up in
/// Others) and Head, looked up in Screws by Size and Other for a size that
/// Screws lacks. A Head x 10 mm block 5 mm high and a 1 x 1 mm boss 2 mm
/// high, both bodies of their own, the boss suppressed when Head < 6 mm;
/// and a table pattern of both over the rows M3 at x = 100 mm, M4 at 200
/// and M9, which Screws lacks, at 300.
fn blocks() -> Blocks {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, screws(&[("M3", 5.5), ("M4", 7.0), ("M5", 8.5)]));
    command(&mut doc, length("Others", 3.0));
    command(&mut doc, length("Spare", 1.0));
    for (name, unit, expression) in [
        ("Size", "Text", "'M5'"),
        ("Other", "mm", "INDEX(Others.Value; 1)"),
        ("Head", "mm", "XLOOKUP(Size; Screws.Size; Screws.dk; Other)"),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "unit": unit, "expression": expression}),
        );
    }
    let mut raise = |width: &ValueInput, depth: &ValueInput, height: f64| {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 0.0], width, depth)
            .unwrap()
            .region;
        doc.add_feature(&extrude(sketch, &[&region], height, "new_body", &[]), None)
            .unwrap()
            .uid
    };
    let block = raise(&ValueInput::Name("Head".to_owned()), &num(10.0), 5.0);
    let boss = raise(&num(1.0), &num(1.0), 2.0);
    doc.bind_suppressed(boss, "Head < 6 mm").unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_table", "name": "Places", "table": {
            "columns": [{"name": "X", "unit": "mm"}, {"name": "Screw", "unit": "Text"}],
            "rows": [[100, "M3"], [200, "M4"], [300, "M9"]]}}),
    );
    let pattern = doc
        .add_feature(
            &def(json!({"type": "table_pattern",
                "objects": {"type": "features", "features": [block, boss]},
                "table": "Places", "placement": {"x": "X"},
                "variables": {"Screw": "Size"}})),
            None,
        )
        .unwrap()
        .uid;
    Blocks {
        doc,
        block,
        boss,
        pattern,
    }
}

impl Blocks {
    /// How far row `row`'s copy of `feature` reaches along x; None without
    /// one.
    fn reach(&self, feature: FeatureUid, row: u32) -> Option<[f64; 2]> {
        let wall = Instance {
            feature: self.pattern,
            index: row,
            cell: None,
        }
        .face(side(feature, 1, 0));
        self.doc.bodies().iter().find_map(|body| {
            let shape = self.doc.body_shape(body.uid).expect("the body");
            let bounds = shape.bounds.expect("bounds");
            shape
                .faces
                .contains(&wall)
                .then_some([bounds.min[0], bounds.max[0]])
        })
    }

    /// The widths of the rows' copies of the block, and which rows have the
    /// boss; the originals are as the design has them and nothing warns.
    #[track_caller]
    fn assert_rows(&self, widths: [f64; 3], bosses: [bool; 3]) {
        for uid in [self.block, self.boss, self.pattern] {
            assert_eq!(self.doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
        }
        let warnings = self.doc.warnings(self.pattern);
        assert!(warnings.is_empty(), "{warnings:?}");
        let params = self.doc.parameters();
        assert_eq!(params.value(params.find("Head").unwrap()), Some(8.5));
        for (row, (width, boss)) in (1..).zip(widths.into_iter().zip(bosses)) {
            let x = 100.0 * f64::from(row);
            let [from, to] = self.reach(self.block, row).expect("the block's copy");
            assert!((from - x).abs() < 1e-9, "row {row}: {from}");
            assert!((to - x - width).abs() < 1e-9, "row {row}: {to}");
            assert_eq!(self.reach(self.boss, row).is_some(), boss, "row {row}");
        }
    }
}

#[test]
fn a_row_s_copy_follows_a_changed_cell_its_parameter_looks_up() {
    let mut b = blocks();
    b.assert_rows([5.5, 7.0, 3.0], [false, true, false]);
    let before = b.doc.to_json();
    let depth = b.doc.undo_depth();

    // The head of M4, which only the second row has: its copy is wider, in
    // the step of the table's edit, and the design's block is not made
    // again.
    command(&mut b.doc, screws(&[("M3", 5.5), ("M4", 7.5), ("M5", 8.5)]));
    assert_eq!(b.doc.undo_depth(), depth + 1);
    assert_eq!(b.doc.undo_label(), Some("Edit Table Screws"));
    let evaluated = b.doc.stats().evaluated;
    assert!(evaluated.contains(&b.pattern), "{evaluated:?}");
    assert!(!evaluated.contains(&b.block), "{evaluated:?}");
    b.assert_rows([5.5, 7.5, 3.0], [false, true, false]);

    command(&mut b.doc, json!({"cmd": "undo"}));
    assert_eq!(b.doc.to_json(), before);
    b.assert_rows([5.5, 7.0, 3.0], [false, true, false]);
    command(&mut b.doc, json!({"cmd": "redo"}));
    b.assert_rows([5.5, 7.5, 3.0], [false, true, false]);

    // The same by an import of the table's CSV.
    command(
        &mut b.doc,
        json!({"cmd": "import_table_csv", "name": "Screws",
               "csv": "Size [Text],dk [mm]\nM3,5.5\nM4,8\nM5,8.5\n"}),
    );
    assert_eq!(b.doc.undo_depth(), depth + 2);
    assert_eq!(b.doc.undo_label(), Some("Import Table Screws"));
    b.assert_rows([5.5, 8.0, 3.0], [false, true, false]);
}

#[test]
fn a_condition_on_the_parameter_follows_the_changed_cell() {
    let mut b = blocks();
    b.assert_rows([5.5, 7.0, 3.0], [false, true, false]);

    // The head of M3 over the condition's 6 mm: the first row gets its
    // boss.
    command(&mut b.doc, screws(&[("M3", 6.5), ("M4", 7.0), ("M5", 8.5)]));
    b.assert_rows([6.5, 7.0, 3.0], [true, true, false]);
    // And that of M4 under it: the second row loses its.
    command(&mut b.doc, screws(&[("M3", 6.5), ("M4", 4.0), ("M5", 8.5)]));
    b.assert_rows([6.5, 4.0, 3.0], [true, false, false]);

    command(&mut b.doc, json!({"cmd": "undo"}));
    b.assert_rows([6.5, 7.0, 3.0], [true, true, false]);
    command(&mut b.doc, json!({"cmd": "undo"}));
    b.assert_rows([5.5, 7.0, 3.0], [false, true, false]);
}

#[test]
fn a_row_follows_a_key_added_and_a_parameter_only_it_uses() {
    let mut b = blocks();
    // Other, looked up in Others, is the head of the size Screws lacks: the
    // design's Head does not use it, the third row does.
    command(&mut b.doc, length("Others", 9.0));
    b.assert_rows([5.5, 7.0, 9.0], [false, true, true]);
    // M9 in Screws: the third row takes its head from there.
    command(
        &mut b.doc,
        screws(&[("M3", 5.5), ("M4", 7.0), ("M5", 8.5), ("M9", 15.0)]),
    );
    b.assert_rows([5.5, 7.0, 15.0], [false, true, true]);

    // Without the value for a size not found, the third row fails when
    // Screws loses M9, and has its copy again when M9 comes back.
    command(
        &mut b.doc,
        json!({"cmd": "set_parameter", "name": "Head",
               "expression": "XLOOKUP(Size; Screws.Size; Screws.dk)"}),
    );
    command(&mut b.doc, screws(&[("M3", 5.5), ("M4", 7.0), ("M5", 8.5)]));
    assert_eq!(b.doc.status(b.pattern), Some(&FeatureStatus::Ok));
    let warnings = b.doc.warnings(b.pattern);
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("row 3 ") && w.contains("makes no copy")),
        "{warnings:?}"
    );
    assert_eq!(b.reach(b.block, 3), None);
    command(
        &mut b.doc,
        screws(&[("M3", 5.5), ("M4", 7.0), ("M5", 8.5), ("M9", 16.0)]),
    );
    b.assert_rows([5.5, 7.0, 16.0], [false, true, true]);
}

#[test]
fn a_cell_of_a_table_no_row_reads_leaves_the_pattern_as_it_is() {
    let mut b = blocks();
    // A fillet on the design's block, as round as the table Rounds says.
    command(&mut b.doc, length("Rounds", 1.0));
    command(
        &mut b.doc,
        json!({"cmd": "add_parameter", "name": "Corner_R", "unit": "mm",
               "expression": "INDEX(Rounds.Value; 1)"}),
    );
    let fillet = b
        .doc
        .add_feature(
            &def(json!({"type": "fillet", "body": format!("{}.b0", b.block),
                        "edges": [corner(b.block, 1, 0)], "radius": "Corner_R"})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(b.doc.status(fillet), Some(&FeatureStatus::Ok));

    // A table nothing reads: nothing is recomputed.
    let recomputes = b.doc.recompute_count();
    let versions = b.doc.versions();
    command(&mut b.doc, length("Spare", 5.0));
    assert_eq!(b.doc.undo_label(), Some("Edit Table Spare"));
    assert_eq!(b.doc.recompute_count(), recomputes);
    assert_eq!(b.doc.versions(), versions);

    // One that only the fillet's radius is looked up in: the fillet is made
    // again, the pattern is not.
    command(&mut b.doc, length("Rounds", 2.0));
    assert!(b.doc.recompute_count() > recomputes);
    let evaluated = b.doc.stats().evaluated;
    assert!(evaluated.contains(&fillet), "{evaluated:?}");
    assert!(!evaluated.contains(&b.pattern), "{evaluated:?}");
    b.assert_rows([5.5, 7.0, 3.0], [false, true, false]);
}
