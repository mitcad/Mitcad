// SPDX-License-Identifier: MIT
//! A bend table on a Flat Pattern view (mitcad#3124; reference/sheet-metal.md, "Bend
//! Order"): the bends of the Flat Pattern the view shows, one row per bend
//! in the order they are made in (the sheet's bend order,
//! `mitcad_model::sheet::bend_order`), with its number, direction, angle
//! and inside radius, the values the view's bend notes give. Its rows are
//! worked out whenever the sheet is drawn, so a changed bend order, a bend
//! added or removed shows at once. It is a table annotation of its view as
//! a hole table is (`drawing_tables.rs`), placed, saved and edited as one.

use super::drawing_annotations::ViewAt;
use super::drawing_flat::bend_numbers;
use super::drawing_tables::{own_title, sorted};
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::Units;
use mitcad_model_drawing::annotate::{AnnotationType, ViewAnnotation};
use mitcad_model_drawing::tables::{BEND_COLUMNS, TableData};

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait DrawingBendTableOps<K: Kernel> {
    /// A bend table on its view worked out: its title, header and rows.
    /// A view that shows no Flat Pattern, or one that cannot be made, is
    /// the error, in words.
    fn bend_table_data(
        &self,
        annotation: &ViewAnnotation,
        view: &ViewAt<'_>,
        units: Units,
    ) -> Result<TableData, String>;
}

impl<K: Kernel> DrawingBendTableOps<K> for Document<K> {
    fn bend_table_data(
        &self,
        annotation: &ViewAnnotation,
        view: &ViewAt<'_>,
        units: Units,
    ) -> Result<TableData, String> {
        let settings = annotation.table.as_ref();
        let mut columns: Vec<String> = settings.map_or_else(
            || BEND_COLUMNS.iter().map(|c| (*c).to_owned()).collect(),
            |t| t.shown_bend_columns(),
        );
        let shown = columns.len();
        // Sorted by a column it does not show too: its cells, left off.
        let sort = settings.map_or_else(|| "order".to_owned(), |t| t.bend_sort_column());
        if !columns.contains(&sort) {
            columns.push(sort.clone());
        }
        let flat: Vec<_> = view.shown.iter().filter(|s| s.flat).collect();
        if flat.is_empty() {
            return Err(
                "a bend table lists the bends of a Flat Pattern: its view shows no Flat Pattern"
                    .to_owned(),
            );
        }
        let mut rows: Vec<(usize, Vec<String>)> = Vec::new();
        for s in flat {
            let pattern = self.flat_pattern_of(s.body, s.flipped)?;
            let Ok(pattern) = &*pattern else {
                continue;
            };
            let order = bend_numbers(self, s.body, pattern);
            for (i, id) in order.iter().enumerate() {
                let Some(bend) = pattern.bends.iter().find(|b| b.bend == *id) else {
                    continue;
                };
                let cells = columns
                    .iter()
                    .map(|c| match c.as_str() {
                        "order" => (i + 1).to_string(),
                        "direction" if bend.direction == "up" => "UP".to_owned(),
                        "direction" => "DOWN".to_owned(),
                        // With the drawing's decimal separator (mitcad#4118).
                        "angle" => format!("{}°", units.number(bend.angle.to_degrees().abs(), 2)),
                        "radius" => units.length(bend.radius),
                        _ => String::new(),
                    })
                    .collect();
                rows.push((rows.len(), cells));
            }
        }
        // By the bends' numbers unless another column is chosen (a stable
        // sort: rows alike keep the bends' order).
        sorted(
            &mut rows,
            columns.iter().position(|c| *c == sort),
            settings.is_some_and(|t| t.descending),
        );
        columns.truncate(shown);
        for (_, cells) in &mut rows {
            cells.truncate(shown);
        }
        Ok(TableData {
            title: settings
                .and_then(|t| t.title.clone())
                .unwrap_or_else(|| own_title(AnnotationType::BendTable, units)),
            rows: rows.into_iter().map(|(_, cells)| cells).collect(),
            ..TableData::default()
        }
        // Its columns' own widths, alignment and headers (mitcad#4704).
        .formatted(settings, &columns))
    }
}
