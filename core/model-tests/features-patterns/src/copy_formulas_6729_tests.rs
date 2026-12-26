// SPDX-License-Identifier: MIT
//! A pattern whose copies give a parameter values of their own, by
//! parameter steps or a table pattern's rows, follows what the other
//! parameters are worked out from where their values in the design stay
//! (mitcad#6729), with the mock kernel: a changed cell of a table, a
//! changed value, expression or limit. The design has the size 10 mm and
//! the copies 15 and 20 mm, so that only the copies tell the difference.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ValueInput};
use mitcad_model_api::DocumentApi;

/// What gives the copies their sizes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Copies {
    /// A rectangular pattern that steps Size by 5 mm.
    Steps,
    /// A table pattern whose column sets Size.
    Rows,
}

const BOTH: [Copies; 2] = [Copies::Steps, Copies::Rows];

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

/// `set_table` of the screws: the head each size has.
fn screws(heads: [f64; 3]) -> Value {
    json!({"cmd": "set_table", "name": "Screws", "table": {
        "columns": [{"name": "Size", "unit": "mm"}, {"name": "dk", "unit": "mm"}],
        "rows": [[10, heads[0]], [15, heads[1]], [20, heads[2]]]}})
}

/// `set_table` of the table Spare, in which only Free is looked up.
fn spare(mm: f64) -> Value {
    json!({"cmd": "set_table", "name": "Spare", "table": {
        "columns": [{"name": "Value", "unit": "mm"}], "rows": [[mm]]}})
}

fn expression(name: &str, text: &str) -> Value {
    json!({"cmd": "set_parameter", "name": name, "expression": text})
}

struct Blocks {
    doc: Document<MockKernel>,
    /// The block Width x 10 mm at y = 0.
    block: FeatureUid,
    /// The boss 1 x 1 mm at y = 300 mm.
    boss: FeatureUid,
    pattern: FeatureUid,
    /// The block Free x 10 mm at y = 500 mm, which is not patterned. After
    /// the pattern: one of features takes in every body before it, which a
    /// copy could reach, so a change of one evaluates it again.
    free: FeatureUid,
}

/// A body of its own, `width` x `depth` mm from x = 0 and `y` on.
fn raise(doc: &mut Document<MockKernel>, y: f64, width: &ValueInput, depth: f64) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, y], width, &num(depth))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid
}

/// The parameters Size = 10 mm, Most as given, Free looked up in Spare and
/// Width as given; the block and the boss; their copies at x = 100 mm with
/// Size 15 mm and at 200 mm with 20 mm; and the free block.
fn blocks(copies: Copies, most: &str, width: &str) -> Blocks {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, screws([17.0, 25.0, 31.0]));
    command(&mut doc, spare(4.0));
    for (name, text) in [
        ("Size", "10 mm"),
        ("Most", most),
        ("Free", "INDEX(Spare.Value; 1)"),
        ("Width", width),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "unit": "mm", "expression": text}),
        );
    }
    let named = |name: &str| ValueInput::Name(name.to_owned());
    let block = raise(&mut doc, 0.0, &named("Width"), 10.0);
    let boss = raise(&mut doc, 300.0, &num(1.0), 1.0);
    let objects = json!({"type": "features", "features": [block, boss]});
    let pattern = match copies {
        Copies::Steps => json!({"type": "rectangular_pattern", "objects": objects,
            "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 3,
                           "distance": 100.0,
                           "param_steps": [{"parameter": "Size", "step": "5 mm"}]},
            "distance_type": "spacing"}),
        Copies::Rows => {
            command(
                &mut doc,
                json!({"cmd": "set_table", "name": "Places", "table": {
                    "columns": [{"name": "X", "unit": "mm"}, {"name": "S", "unit": "mm"}],
                    "rows": [[100, 15], [200, 20]]}}),
            );
            json!({"type": "table_pattern", "objects": objects, "table": "Places",
                   "placement": {"x": "X"}, "variables": {"S": "Size"}})
        }
    };
    let pattern = doc.add_feature(&def(pattern), None).unwrap().uid;
    let free = raise(&mut doc, 500.0, &named("Free"), 10.0);
    Blocks {
        doc,
        block,
        boss,
        pattern,
        free,
    }
}

impl Blocks {
    /// The width of the body that starts at `x` and `y`; None without one.
    fn width(&self, x: f64, y: f64) -> Option<f64> {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        self.doc.bodies().iter().find_map(|body| {
            let shape = self.doc.body_shape(body.uid).expect("the body");
            let bounds = shape.bounds.expect("bounds");
            (near(bounds.min[0], x) && near(bounds.min[1], y))
                .then_some(bounds.max[0] - bounds.min[0])
        })
    }

    /// The widths of the block and its copies at 100 and 200 mm.
    #[track_caller]
    fn assert_widths(&self, expected: [f64; 3]) {
        for uid in [self.block, self.boss, self.free, self.pattern] {
            assert_eq!(self.doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
        }
        let warnings = self.doc.warnings(self.pattern);
        assert!(warnings.is_empty(), "{warnings:?}");
        for (x, width) in [0.0, 100.0, 200.0].into_iter().zip(expected) {
            let got = self.width(x, 0.0).expect("the block");
            assert!((got - width).abs() < 1e-9, "at {x}: {got}, not {width}");
        }
    }

    /// Runs an edit after which the copies have the widths `after` and the
    /// block of the design its own as before: one undo step, in which the
    /// pattern is made again and the block is not. Undo and redo give the
    /// copies of before and after.
    #[track_caller]
    fn edit(&mut self, edit: Value, label: &str, before: [f64; 3], after: [f64; 3]) {
        self.assert_widths(before);
        let json = self.doc.to_json();
        let depth = self.doc.undo_depth();
        command(&mut self.doc, edit);
        assert_eq!(self.doc.undo_depth(), depth + 1);
        assert_eq!(self.doc.undo_label(), Some(label));
        let evaluated = self.doc.stats().evaluated;
        assert!(evaluated.contains(&self.pattern), "{evaluated:?}");
        assert!(!evaluated.contains(&self.block), "{evaluated:?}");
        self.assert_widths(after);

        command(&mut self.doc, json!({"cmd": "undo"}));
        assert_eq!(self.doc.to_json(), json);
        self.assert_widths(before);
        command(&mut self.doc, json!({"cmd": "redo"}));
        self.assert_widths(after);
    }
}

#[test]
fn a_stepped_copy_follows_a_changed_cell_its_parameter_looks_up() {
    let mut b = blocks(
        Copies::Steps,
        "100 mm",
        "XLOOKUP(Size; Screws.Size; Screws.dk)",
    );
    // The head of the 15 mm screw, which only the first copy has.
    b.edit(
        screws([17.0, 26.0, 31.0]),
        "Edit Table Screws",
        [17.0, 25.0, 31.0],
        [17.0, 26.0, 31.0],
    );
}

#[test]
fn a_stepped_copy_follows_a_changed_value_only_it_uses() {
    let mut b = blocks(Copies::Steps, "100 mm", "MIN(Size; Most)");
    b.edit(
        json!({"cmd": "set_parameter", "name": "Most", "value": 17.0}),
        "Change Most",
        [10.0, 15.0, 20.0],
        [10.0, 15.0, 17.0],
    );
}

#[test]
fn copies_follow_an_expression_that_keeps_the_design_s_value() {
    for copies in BOTH {
        let mut b = blocks(copies, "100 mm", "Size * 2");
        b.edit(
            expression("Width", "Size + 10 mm"),
            "Change Width",
            [20.0, 30.0, 40.0],
            [20.0, 25.0, 30.0],
        );
        // And a limit that only a copy reaches.
        b.edit(
            json!({"cmd": "set_parameter", "name": "Width", "max": "28 mm"}),
            "Change Limits of Width",
            [20.0, 25.0, 30.0],
            [20.0, 25.0, 28.0],
        );
    }
}

#[test]
fn copies_follow_a_parameter_that_starts_to_follow_theirs() {
    for copies in BOTH {
        // The block's own, whose sketch no copy solves again before.
        let mut b = blocks(copies, "100 mm", "20 mm");
        b.edit(
            expression("Width", "Size * 2"),
            "Change Width",
            [20.0, 20.0, 20.0],
            [20.0, 30.0, 40.0],
        );
        // One that stops following it, in a design of its own: back in the
        // first one the pattern's earlier result is still kept, and nothing
        // is evaluated.
        let mut b = blocks(copies, "100 mm", "Size * 2");
        b.edit(
            expression("Width", "20 mm"),
            "Change Width",
            [20.0, 30.0, 40.0],
            [20.0, 20.0, 20.0],
        );
        // One that a parameter following Size names.
        let mut b = blocks(copies, "10 mm", "MIN(Size; Most)");
        b.edit(
            expression("Most", "Size"),
            "Change Most",
            [10.0, 10.0, 10.0],
            [10.0, 15.0, 20.0],
        );
    }
}

#[test]
fn a_condition_follows_a_parameter_that_starts_to_follow_the_row_s() {
    let mut b = blocks(Copies::Rows, "10 mm", "20 mm");
    b.doc.bind_suppressed(b.boss, "Most > 17 mm").unwrap();
    let bosses = |b: &Blocks| [100.0, 200.0].map(|x| b.width(x, 300.0).is_some());
    assert_eq!(bosses(&b), [true, true]);
    b.edit(
        expression("Most", "Size"),
        "Change Most",
        [20.0; 3],
        [20.0; 3],
    );
    assert_eq!(bosses(&b), [true, false]);
    command(&mut b.doc, json!({"cmd": "undo"}));
    assert_eq!(bosses(&b), [true, true]);
}

#[test]
fn a_mirror_of_a_stepped_pattern_follows_the_expression() {
    let mut b = blocks(Copies::Steps, "100 mm", "Size * 2");
    let mirror = json!({"type": "mirror",
        "objects": {"type": "features", "features": [b.pattern]},
        "plane": {"type": "fixed", "origin": [-10, 0, 0], "normal": [1, 0, 0]}});
    let mirror = b.doc.add_feature(&def(mirror), None).unwrap().uid;
    // The image of a copy from x to x + w is from -20 - x - w on.
    let assert_images = |b: &Blocks, widths: [f64; 2]| {
        assert_eq!(b.doc.status(mirror), Some(&FeatureStatus::Ok));
        for (x, width) in [100.0, 200.0].into_iter().zip(widths) {
            let got = b.width(-20.0 - x - width, 0.0).expect("the image");
            assert!((got - width).abs() < 1e-9, "at {x}: {got}, not {width}");
        }
    };
    assert_images(&b, [30.0, 40.0]);
    command(&mut b.doc, expression("Width", "Size + 10 mm"));
    assert_images(&b, [25.0, 30.0]);
    command(&mut b.doc, json!({"cmd": "undo"}));
    assert_images(&b, [30.0, 40.0]);
}

#[test]
fn edits_that_no_copy_s_values_use_leave_the_pattern_as_it_is() {
    for copies in BOTH {
        let mut b = blocks(copies, "4 mm", "XLOOKUP(Size; Screws.Size; Screws.dk)");
        let widths = [17.0, 25.0, 31.0];
        b.assert_widths(widths);

        // Another expression with the same value, of a parameter that no
        // copy uses, and a rename of the one they use: nothing is
        // recomputed.
        let recomputes = b.doc.recompute_count();
        let versions = b.doc.versions();
        command(&mut b.doc, expression("Most", "Size - 6 mm"));
        assert_eq!(b.doc.undo_label(), Some("Change Most"), "{copies:?}");
        b.doc.rename_parameter("Width", "Breadth").unwrap();
        assert_eq!(b.doc.recompute_count(), recomputes, "{copies:?}");
        assert_eq!(b.doc.versions(), versions, "{copies:?}");

        // A cell and an expression that change only the free block.
        for edit in [spare(6.0), expression("Free", "8 mm")] {
            command(&mut b.doc, edit);
            assert!(b.doc.recompute_count() > recomputes);
            let evaluated = b.doc.stats().evaluated;
            assert!(evaluated.contains(&b.free), "{copies:?}: {evaluated:?}");
            assert!(!evaluated.contains(&b.pattern), "{copies:?}: {evaluated:?}");
            b.assert_widths(widths);
        }
        let free = b.doc.body_shape(BodyUid::new(b.free, 0)).expect("its body");
        let bounds = free.bounds.expect("bounds");
        assert!((bounds.max[0] - bounds.min[0] - 8.0).abs() < 1e-9);
    }
}
