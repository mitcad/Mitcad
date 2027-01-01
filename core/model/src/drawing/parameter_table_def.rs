// SPDX-License-Identifier: MIT
//! A table of the design's parameters on a drawing's sheet (mitcad#8220):
//! which parameters it lists ([`ParameterRows`]) and how it looks, as every
//! table's settings ([`TableSettings`]). It keeps no values: its rows are
//! worked out from the design's parameters whenever the sheet is drawn
//! (`model-api/src/drawing_annotations/parameter_table.rs`), so the table
//! follows Edit Parameters. Chosen parameters are kept by their names, which
//! follow a rename and a copied drawing's names as the references in the
//! drawing's texts do ([`super::parameter_text`]).
//!
//! It is of its sheet and no view; its id is of the drawing's annotations'
//! kind.

use serde::{Deserialize, Serialize};

use super::P2;
use super::annotate_def::{AnnotationColor, TextColor, check_height};
use super::def::{Drawing, DrawingSheet};
use super::tables_def::{PARAMETER_DEFAULT, TableSettings};

/// Which of the design's parameters a table lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterRows {
    /// The user parameters, those of linked designs too.
    #[default]
    User,
    /// The published ones (the starred rows of Edit Parameters, the
    /// favorites of before mitcad#2691).
    #[serde(alias = "favorites")]
    Published,
    /// The user parameters and the model's.
    All,
    /// Those of the table's own list.
    Chosen,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A table of the design's parameters on a sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetParameterTable {
    /// Unique among the drawing's annotations.
    pub id: u32,
    /// Its place, columns, sort, title, formats, split and dock, as every
    /// table's; its columns are [`super::tables_def::PARAMETER_COLUMNS`].
    pub table: TableSettings,
    #[serde(default, skip_serializing_if = "is_default")]
    pub rows: ParameterRows,
    /// The names of the chosen parameters, kept while other rows are shown
    /// too. One the design does not have gives no row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<String>,
    /// Its letters' height, paper mm (3.5 draws a table at its usual
    /// size); the drawing's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<AnnotationColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<TextColor>,
}

impl SheetParameterTable {
    /// A new one there: the user parameters in the default columns.
    pub fn at(id: u32, place: P2) -> Self {
        Self {
            id,
            table: TableSettings::at(place),
            rows: ParameterRows::default(),
            parameters: Vec::new(),
            height: None,
            color: None,
            text_color: None,
        }
    }

    /// Its chosen parameters' names given anew, each once.
    pub fn choose(&mut self, names: &[String]) {
        self.parameters.clear();
        for name in names.iter().map(|n| n.trim()) {
            if !name.is_empty() && !self.parameters.iter().any(|n| n == name) {
                self.parameters.push(name.to_owned());
            }
        }
    }

    /// The columns it shows, in order.
    pub fn shown_columns(&self) -> Vec<String> {
        if self.table.columns.is_empty() {
            PARAMETER_DEFAULT.iter().map(|c| (*c).to_owned()).collect()
        } else {
            self.table.columns.clone()
        }
    }

    /// Why it cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        self.table.check_parameters()?;
        self.height.map_or(Ok(()), check_height)
    }
}

/// The header of a parameter table's column without a header typed for it.
pub fn parameter_header(column: &str) -> &str {
    match column {
        "name" => "Name",
        "value" => "Value",
        "expression" => "Expression",
        "unit" => "Unit",
        "comment" => "Comment",
        other => other,
    }
}

impl DrawingSheet {
    /// Its parameter table of this id.
    pub fn parameter_table(&self, id: u32) -> Option<&SheetParameterTable> {
        self.parameter_tables.iter().find(|t| t.id == id)
    }
}

impl Drawing {
    /// The sheet of the parameter table of this id.
    pub fn find_parameter_table(&self, id: u32) -> Option<usize> {
        self.sheets
            .iter()
            .position(|s| s.parameter_table(id).is_some())
    }
}
