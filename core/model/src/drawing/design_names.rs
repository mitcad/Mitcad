// SPDX-License-Identifier: MIT
//! What a drawing reads of the design by name besides its 2D drafting's
//! dimensional constraints (mitcad#6731): the parameters its texts show
//! (`{param:Length}`, [`super::parameter_text`]), and the parameters and
//! tables of its drawing sketches' driving dimensions, whose values are
//! expressions kept as written ([`ViewSketch::dimensions`]).
//!
//! A drawing copied with its component brings them along
//! ([`Drawing::add_design_reads`]) and reads them by their names in the
//! copy ([`Drawing::follow_copied_names`]). In the design itself the
//! dimensions follow a rename of a parameter, a table or a column, as the
//! texts follow a parameter's. A cut sheet's lengths (mitcad#7222) are read
//! and followed the same way.
//!
//! [`ViewSketch::dimensions`]: super::view_sketch_def::ViewSketch::dimensions

use mitcad_drafting::constraint::copied::Reads;

use super::def::Drawing;
use super::parameter_text;
use crate::cam::CamValue;
use crate::expr::{Expr, replace_references, replace_table_references};

impl Drawing {
    /// Adds the parameters and tables that its texts and its drawing
    /// sketches' dimensions read to `reads` (also ones the design does not
    /// have).
    pub(crate) fn add_design_reads(&self, reads: &mut Reads) {
        self.read_texts(&mut |text| reads.parameters.extend(parameter_text::references(text)));
        for value in self
            .view_sketch_values()
            .chain(self.cut_sheet_expressions())
        {
            let Ok(expr) = Expr::parse(value) else {
                continue;
            };
            reads
                .parameters
                .extend(expr.references().into_iter().map(str::to_owned));
            reads.tables.extend(
                expr.table_references()
                    .into_iter()
                    .map(|(table, _)| table.to_owned()),
            );
        }
    }

    /// A copied drawing's texts and its drawing sketches' dimensions read
    /// the design by the names in the copy: `parameter` gives a parameter's
    /// (none: as it was), `expression` an expression with all its names
    /// replaced. A sheet that reads nothing renamed stays shared.
    pub(crate) fn follow_copied_names(
        &mut self,
        parameter: &dyn Fn(&str) -> Option<String>,
        expression: &dyn Fn(&str) -> String,
    ) {
        self.change_texts(&mut |text| {
            parameter_text::map_references(text, &mut |name| {
                parameter(name).filter(|new| new != name)
            })
        });
        self.change_view_sketch_values(expression);
        self.change_cut_sheet_values(&|value| {
            if let CamValue::Expression(text) = value {
                *text = expression(text);
            }
        });
    }

    /// The expressions among a cut sheet's lengths (mitcad#7222).
    fn cut_sheet_expressions(&self) -> impl Iterator<Item = &str> {
        self.cut_sheet
            .iter()
            .flat_map(|cut| cut.values())
            .filter_map(|(value, _)| match value {
                CamValue::Expression(text) => Some(text.as_str()),
                CamValue::Number(_) => None,
            })
    }

    /// Changes a cut sheet's lengths; whether any changed.
    fn change_cut_sheet_values(&mut self, change: &dyn Fn(&mut CamValue)) -> bool {
        let mut changed = false;
        for (value, _) in self.cut_sheet.iter_mut().flat_map(|cut| cut.values_mut()) {
            let before = value.clone();
            change(value);
            changed |= *value != before;
        }
        changed
    }

    /// Whether a length of the cut sheet it is names the parameter `name`
    /// (mitcad#7222).
    pub fn cut_sheet_reads_parameter(&self, name: &str) -> bool {
        self.cut_sheet
            .iter()
            .flat_map(|cut| cut.values())
            .any(|(value, _)| value.uses_parameter(name))
    }

    /// Whether a length of the cut sheet it is looks a value up in the
    /// table `table`, in its column `column` when given.
    pub fn cut_sheet_reads_table(&self, table: &str, column: Option<&str>) -> bool {
        self.cut_sheet
            .iter()
            .flat_map(|cut| cut.values())
            .any(|(value, _)| value.uses_table(table, column))
    }

    /// The parameter `old` renamed `new` in a cut sheet's lengths; whether
    /// any changed.
    pub(super) fn rename_parameter_in_cut_sheet(&mut self, old: &str, new: &str) -> bool {
        self.change_cut_sheet_values(&|value| value.rename_parameter(old, new))
    }

    /// The table `table` (`column` None) or its column renamed `new` in a
    /// cut sheet's lengths; whether any changed.
    pub(crate) fn rename_table_in_cut_sheet(
        &mut self,
        table: &str,
        column: Option<&str>,
        new: &str,
    ) -> bool {
        self.change_cut_sheet_values(&|value| value.rename_table(table, column, new))
    }

    /// The parameter `old` renamed `new` in its drawing sketches'
    /// dimensions; whether any changed.
    pub(super) fn rename_parameter_in_view_sketches(&mut self, old: &str, new: &str) -> bool {
        self.change_view_sketch_values(&|text| match Expr::parse(text) {
            Ok(expr) => replace_references(text, &expr, old, new),
            Err(_) => text.to_owned(),
        })
    }

    /// The table `table` (`column` None) or its column renamed `new` in its
    /// drawing sketches' dimensions; whether any changed.
    pub(crate) fn rename_table_in_view_sketches(
        &mut self,
        table: &str,
        column: Option<&str>,
        new: &str,
    ) -> bool {
        self.change_view_sketch_values(&|text| match Expr::parse(text) {
            Ok(expr) => replace_table_references(text, &expr, table, column, new),
            Err(_) => text.to_owned(),
        })
    }

    /// Whether a drawing sketch of it has a driving dimension.
    pub(crate) fn has_view_sketch_values(&self) -> bool {
        self.view_sketch_values().next().is_some()
    }

    /// The driving values of its drawing sketches' dimensions, as written.
    fn view_sketch_values(&self) -> impl Iterator<Item = &str> {
        self.sheets
            .iter()
            .flat_map(|sheet| sheet.views.iter())
            .flat_map(|view| view.sketches.iter())
            .flat_map(|sketch| sketch.dimensions.iter())
            .filter_map(|dimension| dimension.value.as_deref())
    }

    /// Each driving value of its drawing sketches' dimensions made what
    /// `follow` gives for it; whether any changed. A sheet without a
    /// changed one stays shared.
    fn change_view_sketch_values(&mut self, follow: &dyn Fn(&str) -> String) -> bool {
        // Most drawings have none: no sheet is copied to find out.
        if !self.has_view_sketch_values() {
            return false;
        }
        self.change_sheets(|sheet| {
            let mut changed = false;
            for value in sheet
                .views
                .iter_mut()
                .flat_map(|view| view.sketches.iter_mut())
                .flat_map(|sketch| sketch.dimensions.iter_mut())
                .filter_map(|dimension| dimension.value.as_mut())
            {
                let new = follow(value);
                if new != *value {
                    *value = new;
                    changed = true;
                }
            }
            changed
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::*;
    use crate::drawing::annotate_def::SketchItem;
    use crate::drawing::shared::Shared;
    use crate::drawing::text_style::TextStyle;
    use crate::drawing::view_sketch_def::ViewSketch;
    use crate::ids::EntityUid;
    use crate::sketch::DimensionKind;

    /// A drawing with a text of every kind, each showing a parameter of its
    /// own (a to e), and a drawing sketch with a dimension on f and the
    /// table T, a plain one and a driven one; its second sheet reads
    /// nothing.
    fn drawing() -> Drawing {
        let mut drawing: Drawing = serde_json::from_value(json!({
            "uid": "D1",
            "name": "Drawing1",
            "sheets": [
                {"name": "Sheet1",
                 "notes": [{"id": 1, "text": "A {param:a}", "at": [10.0, 10.0]}],
                 "template": {"id": "own", "name": "Own", "title_block": {
                     "width": 100.0, "height": 20.0,
                     "fields": [{"text": "{param:b} {title}", "at": [0.0, 0.0],
                                 "size": [50.0, 10.0]}]}},
                 "views": [
                     {"id": 1, "kind": {"type": "base", "direction": "front"},
                      "place": [100.0, 100.0],
                      "annotations": [
                          {"id": 2, "type": "note", "picks": [], "text": "C {param:c}"}],
                      "sketch": [
                          {"type": "text", "id": 3, "text": "D {param:d}", "at": [0.0, 0.0]}]}]},
                {"name": "Sheet2",
                 "notes": [{"id": 4, "text": "{own words}", "at": [10.0, 10.0]}]}
            ]
        }))
        .unwrap();
        let drawn = SketchItem::Text {
            id: 5,
            text: "E {param:e}".to_owned(),
            at: [20.0, 20.0],
            height: None,
            style: TextStyle::default(),
        };
        drawing.push_sheet_sketch(0, vec![drawn]).unwrap();
        let line = EntityUid(3);
        let mut sketch = ViewSketch::new(1, "Sketch1".to_owned());
        for value in [Some("f / 2 + INDEX(T.X; 1)"), Some("10 mm"), None] {
            sketch.add_dimension(DimensionKind::Length { line }, value.map(str::to_owned));
        }
        Shared::make_mut(&mut drawing.sheets[0]).views[0]
            .sketches
            .push(sketch);
        drawing
    }

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    /// The parameters and the tables it reads.
    fn reads(drawing: &Drawing) -> (Vec<String>, Vec<String>) {
        let mut reads = Reads::default();
        drawing.add_design_reads(&mut reads);
        let listed = |names: BTreeSet<String>| names.into_iter().collect();
        (listed(reads.parameters), listed(reads.tables))
    }

    #[test]
    fn every_text_and_dimension_is_read_and_follows_the_copy_s_names() {
        let mut copy = drawing();
        assert_eq!(
            reads(&copy),
            (owned(&["a", "b", "c", "d", "e", "f"]), owned(&["T"]))
        );
        let before = copy.clone();
        // Names that stay as they are change nothing.
        copy.follow_copied_names(&|name| Some(name.to_owned()), &str::to_owned);
        assert_eq!(copy, before);
        assert!(Shared::ptr_eq(&copy.sheets[0], &before.sheets[0]));

        copy.follow_copied_names(&|name| Some(format!("{name}_1")), &|text| {
            text.replace("f /", "f_1 /").replace("T.X", "T_1.X")
        });
        assert_eq!(
            reads(&copy),
            (
                owned(&["a_1", "b_1", "c_1", "d_1", "e_1", "f_1"]),
                owned(&["T_1"])
            )
        );
        // The sheet without any stays shared, and the drawing copied from
        // is as it was.
        assert!(Shared::ptr_eq(&copy.sheets[1], &before.sheets[1]));
        assert_eq!(before, drawing());
    }

    #[test]
    fn the_dimensions_follow_a_renamed_parameter_table_and_column() {
        let mut drawing = drawing();
        assert!(drawing.rename_parameter("f", "far"));
        assert!(drawing.rename_table_in_view_sketches("T", None, "Sizes"));
        assert!(drawing.rename_table_in_view_sketches("Sizes", Some("X"), "Long"));
        let values: Vec<&str> = drawing.view_sketch_values().collect();
        assert_eq!(values, ["far / 2 + INDEX(Sizes.Long; 1)", "10 mm"]);
        // The old names, and one nothing reads, change nothing.
        assert!(!drawing.rename_parameter("f", "g"));
        assert!(!drawing.rename_table_in_view_sketches("T", None, "U"));
        assert!(!drawing.rename_table_in_view_sketches("Sizes", Some("X"), "Y"));
    }
}
