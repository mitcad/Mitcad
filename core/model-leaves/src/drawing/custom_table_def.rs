// SPDX-License-Identifier: MIT
//! A custom table on a drawing's sheet (mitcad#5430, Custom Table): a grid
//! of cells filled by hand for general notes, revision histories, bend data
//! or specifications. Its columns have their widths and alignments, its
//! rows their heights, each cell its text and, when it has them, its own
//! alignment and style ([`super::text_style::TextStyle`]). Rows and columns
//! are added and removed at any time ([`CustomTable::apply`]).
//!
//! A table is a text note of its sheet ([`super::annotate_def::SheetNote`]
//! with a `table`), as a surface finish symbol of the sheet is one: it has
//! the note's id, place (its upper left corner, mm on the sheet) and text
//! height, and moves, copies and deletes as a note does. It is laid out by
//! the drawing crate (`mitcad-model-drawing`, its `custom_table`).

use serde::{Deserialize, Serialize};

use super::tables_def::{CellAlign, TABLE_LENGTH_MAX};
use super::text_style::TextStyle;

/// The most rows, and the most columns, a custom table has.
pub const CUSTOM_TABLE_MAX: usize = 200;
/// The longest text a cell takes, in characters.
pub const CUSTOM_CELL_MAX: usize = 2000;
/// A new table's rows and columns (mitcad#5430: 2 x 2).
pub const CUSTOM_ROWS: usize = 2;
pub const CUSTOM_COLUMNS: usize = 2;
/// A new column's width and a new row's height, mm on the sheet.
pub const CUSTOM_COLUMN_WIDTH: f64 = 40.0;
pub const CUSTOM_ROW_HEIGHT: f64 = 8.0;

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A column: its width on the sheet and where its cells' texts sit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomColumn {
    /// mm on the sheet, whatever the table's text height.
    pub width: f64,
    /// Its cells' alignment, but a cell's own (left when left out).
    #[serde(default, skip_serializing_if = "is_default")]
    pub align: CellAlign,
}

/// A cell: its text (lines split at `\n`), its own alignment (its
/// column's when left out) and its style (Normal when left out).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomCell {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<CellAlign>,
    #[serde(default, skip_serializing_if = "TextStyle::is_normal")]
    pub style: TextStyle,
}

/// A row: its height on the sheet and its cells, one per column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomRow {
    /// mm on the sheet, whatever the table's text height.
    pub height: f64,
    pub cells: Vec<CustomCell>,
}

/// A custom table: its columns from left to right and its rows from top
/// to bottom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomTable {
    pub columns: Vec<CustomColumn>,
    pub rows: Vec<CustomRow>,
}

impl Default for CustomTable {
    /// A new table: [`CUSTOM_ROWS`] x [`CUSTOM_COLUMNS`] empty cells of the
    /// default sizes.
    fn default() -> Self {
        Self::new(CUSTOM_ROWS, CUSTOM_COLUMNS)
    }
}

/// One change of a table's rows or columns: a row or a column added at an
/// index (before the one there, or after the last), or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableChange {
    InsertRow(usize),
    InsertColumn(usize),
    RemoveRow(usize),
    RemoveColumn(usize),
}

/// What an edit of a cell changes; what is None stays.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CellEdit {
    pub row: usize,
    pub column: usize,
    pub text: Option<String>,
    /// `Some(None)`: its column's alignment again.
    pub align: Option<Option<CellAlign>>,
    pub style: Option<TextStyle>,
}

impl CustomTable {
    /// `rows` x `columns` empty cells of the default sizes.
    pub fn new(rows: usize, columns: usize) -> Self {
        Self {
            columns: (0..columns)
                .map(|_| CustomColumn {
                    width: CUSTOM_COLUMN_WIDTH,
                    align: CellAlign::Left,
                })
                .collect(),
            rows: (0..rows)
                .map(|_| CustomRow {
                    height: CUSTOM_ROW_HEIGHT,
                    cells: vec![CustomCell::default(); columns],
                })
                .collect(),
        }
    }

    /// Its width on the sheet, mm.
    pub fn width(&self) -> f64 {
        self.columns.iter().map(|c| c.width).sum()
    }

    /// Its height on the sheet, mm.
    pub fn height(&self) -> f64 {
        self.rows.iter().map(|r| r.height).sum()
    }

    /// Where a cell's text sits: its own alignment, else its column's.
    pub fn align_of(&self, row: usize, column: usize) -> CellAlign {
        self.rows
            .get(row)
            .and_then(|r| r.cells.get(column))
            .and_then(|c| c.align)
            .or_else(|| self.columns.get(column).map(|c| c.align))
            .unwrap_or_default()
    }

    /// A row or a column added or removed. A new row takes the height of
    /// the row it is added before (of the last one when added after it),
    /// a new column the width and alignment of its neighbour so, its cells
    /// empty. The last row and the last column are not removed.
    pub fn apply(&mut self, change: TableChange) -> Result<(), String> {
        let rows = self.rows.len();
        let columns = self.columns.len();
        match change {
            TableChange::InsertRow(at) => {
                if at > rows {
                    return Err(format!(
                        "a row is added before one of the table's {rows} rows or after the last"
                    ));
                }
                if rows >= CUSTOM_TABLE_MAX {
                    return Err(format!("a table has {CUSTOM_TABLE_MAX} rows at most"));
                }
                let height = self
                    .rows
                    .get(at)
                    .or_else(|| self.rows.last())
                    .map_or(CUSTOM_ROW_HEIGHT, |r| r.height);
                self.rows.insert(
                    at,
                    CustomRow {
                        height,
                        cells: vec![CustomCell::default(); columns],
                    },
                );
            }
            TableChange::InsertColumn(at) => {
                if at > columns {
                    return Err(format!(
                        "a column is added before one of the table's {columns} columns or after \
                         the last"
                    ));
                }
                if columns >= CUSTOM_TABLE_MAX {
                    return Err(format!("a table has {CUSTOM_TABLE_MAX} columns at most"));
                }
                let like = self
                    .columns
                    .get(at)
                    .or_else(|| self.columns.last())
                    .cloned()
                    .unwrap_or(CustomColumn {
                        width: CUSTOM_COLUMN_WIDTH,
                        align: CellAlign::Left,
                    });
                self.columns.insert(at, like);
                for row in &mut self.rows {
                    row.cells.insert(at, CustomCell::default());
                }
            }
            TableChange::RemoveRow(at) => {
                if at >= rows {
                    return Err(format!("the table has no row {} to remove", at + 1));
                }
                if rows == 1 {
                    return Err("a table keeps one row at least".to_owned());
                }
                self.rows.remove(at);
            }
            TableChange::RemoveColumn(at) => {
                if at >= columns {
                    return Err(format!("the table has no column {} to remove", at + 1));
                }
                if columns == 1 {
                    return Err("a table keeps one column at least".to_owned());
                }
                self.columns.remove(at);
                for row in &mut self.rows {
                    row.cells.remove(at);
                }
            }
        }
        Ok(())
    }

    /// A cell's text, alignment or style changed.
    pub fn edit_cell(&mut self, edit: &CellEdit) -> Result<(), String> {
        let rows = self.rows.len();
        let columns = self.columns.len();
        let cell = self
            .rows
            .get_mut(edit.row)
            .and_then(|r| r.cells.get_mut(edit.column))
            .ok_or_else(|| {
                format!("the table has {rows} rows and {columns} columns: there is no such cell")
            })?;
        if let Some(text) = &edit.text {
            cell.text = text.trim_end().to_owned();
        }
        if let Some(align) = edit.align {
            cell.align = align;
        }
        if let Some(style) = edit.style {
            cell.style = style;
        }
        Ok(())
    }

    /// Why it cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        let (rows, columns) = (self.rows.len(), self.columns.len());
        if rows == 0 || columns == 0 {
            return Err("a table has one row and one column at least".to_owned());
        }
        if rows > CUSTOM_TABLE_MAX || columns > CUSTOM_TABLE_MAX {
            return Err(format!(
                "a table has {CUSTOM_TABLE_MAX} rows and {CUSTOM_TABLE_MAX} columns at most"
            ));
        }
        let length = |v: f64| v.is_finite() && v > 0.0 && v <= TABLE_LENGTH_MAX;
        if self.columns.iter().any(|c| !length(c.width)) {
            return Err(format!(
                "a column's width is a length on the sheet up to {TABLE_LENGTH_MAX} mm"
            ));
        }
        for row in &self.rows {
            if !length(row.height) {
                return Err(format!(
                    "a row's height is a length on the sheet up to {TABLE_LENGTH_MAX} mm"
                ));
            }
            if row.cells.len() != columns {
                return Err("each row of a table has one cell per column".to_owned());
            }
            if row
                .cells
                .iter()
                .any(|c| c.text.chars().count() > CUSTOM_CELL_MAX)
            {
                return Err(format!(
                    "a cell's text is {CUSTOM_CELL_MAX} characters at most"
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_columns_are_added_and_removed_with_their_cells() {
        let mut t = CustomTable::default();
        assert_eq!((t.rows.len(), t.columns.len()), (2, 2));
        t.columns[1].width = 25.0;
        t.columns[1].align = CellAlign::Right;
        t.rows[0].cells[1].text = "12".to_owned();
        t.apply(TableChange::InsertColumn(2)).unwrap();
        // After the last: like the last.
        assert_eq!(t.columns[2].width, 25.0);
        assert_eq!(t.columns[2].align, CellAlign::Right);
        assert!(t.rows.iter().all(|r| r.cells.len() == 3));
        t.rows[1].height = 12.0;
        t.apply(TableChange::InsertRow(1)).unwrap();
        // Before row 1: like row 1.
        assert_eq!(t.rows[1].height, 12.0);
        assert_eq!(t.rows[0].cells[1].text, "12");
        t.apply(TableChange::RemoveColumn(0)).unwrap();
        assert_eq!(t.rows[0].cells[0].text, "12");
        assert_eq!(t.width(), 50.0);
        t.apply(TableChange::RemoveRow(2)).unwrap();
        assert_eq!(t.height(), 8.0 + 12.0);
        t.check().unwrap();
        assert!(t.apply(TableChange::RemoveRow(5)).is_err());
        t.apply(TableChange::RemoveRow(0)).unwrap();
        assert_eq!(
            t.apply(TableChange::RemoveRow(0)).unwrap_err(),
            "a table keeps one row at least"
        );
    }

    #[test]
    fn a_cell_takes_its_own_alignment_and_style_over_its_columns() {
        let mut t = CustomTable::default();
        t.columns[1].align = CellAlign::Right;
        assert_eq!(t.align_of(0, 1), CellAlign::Right);
        t.edit_cell(&CellEdit {
            row: 0,
            column: 1,
            text: Some("4.5  ".to_owned()),
            align: Some(Some(CellAlign::Center)),
            style: Some(TextStyle {
                bold: true,
                ..TextStyle::NORMAL
            }),
        })
        .unwrap();
        assert_eq!(t.align_of(0, 1), CellAlign::Center);
        assert_eq!(t.rows[0].cells[1].text, "4.5");
        assert!(t.rows[0].cells[1].style.bold);
        t.edit_cell(&CellEdit {
            row: 0,
            column: 1,
            align: Some(None),
            ..CellEdit::default()
        })
        .unwrap();
        assert_eq!(t.align_of(0, 1), CellAlign::Right);
        assert!(
            t.edit_cell(&CellEdit {
                row: 2,
                ..CellEdit::default()
            })
            .is_err()
        );
    }

    #[test]
    fn its_file_form_leaves_defaults_out_and_its_check_refuses_a_ragged_grid() {
        let mut t = CustomTable::new(1, 2);
        t.rows[0].cells[0].text = "MATERIAL".to_owned();
        let json = serde_json::to_value(&t).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"columns": [{"width": 40.0}, {"width": 40.0}],
                               "rows": [{"height": 8.0, "cells": [{"text": "MATERIAL"}, {}]}]})
        );
        let read: CustomTable = serde_json::from_value(json).unwrap();
        assert_eq!(read, t);
        t.rows[0].cells.pop();
        assert!(t.check().is_err());
        let mut wide = CustomTable::new(1, 1);
        wide.columns[0].width = 0.0;
        assert!(wide.check().is_err());
    }
}
