// SPDX-License-Identifier: MIT
//! The settings of a table on a drawing's view (mitcad#707 phase 3) as a
//! design keeps them: a hole table's or a parts list's place, columns,
//! sort, tags, origin and levels, with their check. A table is an
//! annotation of its view ([`super::annotate_def::ViewAnnotation`]); it is
//! worked out and drawn by the drawing crate (`mitcad-model-drawing`, its
//! `tables`), above the model (mitcad#777).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::P2;

/// The longest length a table's column or row takes on the sheet, mm
/// (mitcad#4704): longer than the largest sheet's side.
pub const TABLE_LENGTH_MAX: f64 = 1500.0;
/// The longest header a column takes, in characters (mitcad#4704).
pub const COLUMN_HEADER_MAX: usize = 200;

/// The columns of a hole table, in their order.
pub const HOLE_COLUMNS: [&str; 6] = ["tag", "x", "y", "size", "depth", "thread"];
/// The parts list's own columns, in their order; any other column is a
/// property of the components (`Key` or `Set/Key`).
pub const PARTS_COLUMNS: [&str; 6] = [
    "item",
    "quantity",
    "name",
    "part_number",
    "description",
    "material",
];
/// A parts list's columns when it names none.
pub const PARTS_DEFAULT: [&str; 5] = ["item", "quantity", "name", "description", "material"];
/// The columns of a bend table (mitcad#3124), in their order: the bend's
/// number in the bend order, its direction, angle and inside radius.
pub const BEND_COLUMNS: [&str; 4] = ["order", "direction", "angle", "radius"];

/// The columns of a table of the design's parameters (mitcad#8220), in
/// their order.
pub const PARAMETER_COLUMNS: [&str; 5] = ["name", "value", "expression", "unit", "comment"];
/// A parameter table's columns when it names none.
pub const PARAMETER_DEFAULT: [&str; 3] = ["name", "value", "comment"];

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// How a hole table tags its holes: a letter per size and a number per
/// hole of it (A1, A2, B1), or a number per hole.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagStyle {
    #[default]
    BySize,
    Numbers,
}

/// Where a hole table's X and Y are measured from when it has no origin
/// pick: the view's lower left corner, or the origin of the drawing's
/// component.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableOrigin {
    #[default]
    Corner,
    Model,
}

/// The rows of a parts list: the components of the occurrences the view
/// shows right below its subject (`top`), or every component that has
/// bodies of its own (`parts`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Levels {
    #[default]
    Top,
    Parts,
}

/// Where a column's header and cells sit across their cells (mitcad#4704):
/// at the left, in the middle or at the right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Where a table's header row lies (mitcad#5247): over its body rows, the
/// table hanging down from its place (`top`), or under them, the table
/// growing upward from its place (`bottom`): its body rows above the
/// header in their order, the first right over it, so that a table on a
/// title block grows away from it as rows are added.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderRow {
    #[default]
    Top,
    Bottom,
}

/// The side a split table's next block goes (mitcad#5522), from the block
/// before it: to its left (the default, for a table docked at the sheet's
/// right side) or to its right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitSide {
    #[default]
    Left,
    Right,
}

/// How a long table is split into blocks side by side (mitcad#5522): after
/// `rows` body rows it continues in a new block, `gap` mm on the paper
/// from the one before it to its `side`, each block with the header row
/// when `repeat_header` is on (only the first when off).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableSplit {
    pub rows: u32,
    pub repeat_header: bool,
    pub side: SplitSide,
    pub gap: f64,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// How a table's column headers are lettered (mitcad#5247), every header
/// cell alike: bold, italic and underlined, alone or together; plain when
/// left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeaderStyle {
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
}

/// A column's own formatting (mitcad#4704), kept by the column's key so
/// that it follows the column when the columns are shown in another
/// order, the rows change or the header is renamed. What is left out is
/// the column's default: as wide as its texts, at the left, its own header.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnFormat {
    /// Its width on the sheet, mm, whatever the table's text height; its
    /// texts wrap to it. As wide as its widest text when left out (Auto).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// Where its header and cells sit across their cells.
    #[serde(default, skip_serializing_if = "is_default")]
    pub align: CellAlign,
    /// Its header as typed (its case and accents kept); the column's own
    /// when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
}

impl ColumnFormat {
    /// Whether it changes nothing of its column.
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    /// Why it cannot be kept, if it cannot.
    fn check(&self) -> Result<(), String> {
        if let Some(width) = self.width
            && !(width.is_finite() && width > 0.0 && width <= TABLE_LENGTH_MAX)
        {
            return Err(format!(
                "a column's width is a length on the sheet up to {TABLE_LENGTH_MAX} mm"
            ));
        }
        if let Some(header) = &self.header {
            if header.trim().is_empty() {
                return Err(
                    "a column's header is a text: leave it empty for the column's own".to_owned(),
                );
            }
            if header.chars().count() > COLUMN_HEADER_MAX {
                return Err(format!(
                    "a column's header is {COLUMN_HEADER_MAX} characters at most"
                ));
            }
        }
        Ok(())
    }
}

/// A table's settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableSettings {
    /// Its upper left corner on the sheet, mm (its title's; its grid's
    /// when it has no title, mitcad#5427); with its header row at the
    /// bottom (mitcad#5247), its lower left corner (its header row's), so
    /// that it grows upward from there. A split table's (mitcad#5522): its
    /// first block's.
    pub place: P2,
    /// The columns shown, in order; the type's own when left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    /// The column its rows are sorted by: a hole table's tags, a parts
    /// list's names when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub descending: bool,
    /// A hole table's.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tags: TagStyle,
    /// A hole table's, when it has no origin pick.
    #[serde(default, skip_serializing_if = "is_default")]
    pub origin: TableOrigin,
    /// A parts list's.
    #[serde(default, skip_serializing_if = "is_default")]
    pub levels: Levels,
    /// A read-only grouping of measured geometry and material (mitcad#1176).
    #[serde(default, skip_serializing_if = "is_false")]
    pub group_identical: bool,
    /// Over it; `HOLES (mm)`, `BENDS (mm)` and `BILL OF MATERIALS` when
    /// left out. An empty title (`""`, mitcad#5427): no title at all, and
    /// no room kept for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Each column's own width, alignment and header, by the column's key
    /// (mitcad#4704); a column shown or not keeps its own.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub column_formats: BTreeMap<String, ColumnFormat>,
    /// The least height of its body rows on the sheet, mm, whatever its
    /// text height (mitcad#4704); a row whose texts wrap to more lines is
    /// taller. As high as its texts when left out (Auto).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_height: Option<f64>,
    /// Where its header row lies (mitcad#5247): on top when left out.
    #[serde(default, skip_serializing_if = "is_default")]
    pub header_row: HeaderRow,
    /// How its column headers are lettered (mitcad#5247): plain when left
    /// out.
    #[serde(default, skip_serializing_if = "is_default")]
    pub header_style: HeaderStyle,
    /// After how many body rows it continues in a new block beside the
    /// one before it (mitcad#5522): not split when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_rows: Option<u32>,
    /// Whether each block of a split table has the header row (mitcad#5522):
    /// on when left out; off, only the first block has it.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub repeat_header: bool,
    /// The side a split table's next block goes (mitcad#5522): left when
    /// left out.
    #[serde(default, skip_serializing_if = "is_default")]
    pub split_side: SplitSide,
    /// The gap between a split table's blocks on the paper, mm (mitcad#5522):
    /// none when left out, the blocks sharing their border line.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub split_gap: f64,
    /// The outline it is docked to (mitcad#5473): its place is then worked
    /// out from the dock and its box whenever the sheet is drawn, so that
    /// it stays flush there as its rows and columns change; free (its
    /// `place` as it is) when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock: Option<TableDock>,
}

/// The outline of a sheet a table docks to (mitcad#5473): the frame (the
/// table inside it) or the title block with its revision table's room
/// (the table outside it, above or to its left).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockOutline {
    Frame,
    TitleBlock,
}

/// The corner or side of an outline a table docks to (mitcad#5473). On the
/// frame: the table's corner on the frame's corner, or its side on the
/// frame's side, inside the frame. On the title block: `top` puts the
/// table's bottom on the block's top (above the revision table's full
/// room), `left` its right side on the block's left side; `upper_left` its
/// lower left corner on the block's upper left corner; `upper_right` its
/// lower right corner where the block's top meets the frame's right side,
/// `lower_left` its lower right corner where the block's left side meets
/// the frame's bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockSpot {
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
    Top,
    Bottom,
    Left,
    Right,
}

impl DockSpot {
    /// Its key as saved.
    pub fn key(self) -> &'static str {
        match self {
            Self::UpperLeft => "upper_left",
            Self::UpperRight => "upper_right",
            Self::LowerLeft => "lower_left",
            Self::LowerRight => "lower_right",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// Whether it is a corner (a side otherwise).
    pub fn is_corner(self) -> bool {
        matches!(
            self,
            Self::UpperLeft | Self::UpperRight | Self::LowerLeft | Self::LowerRight
        )
    }
}

/// Where a table is docked (mitcad#5473): an outline and its corner or
/// side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableDock {
    pub outline: DockOutline,
    pub at: DockSpot,
}

impl TableDock {
    /// The corners and sides a table docks to on the frame.
    pub const FRAME: [DockSpot; 8] = [
        DockSpot::UpperLeft,
        DockSpot::UpperRight,
        DockSpot::LowerLeft,
        DockSpot::LowerRight,
        DockSpot::Top,
        DockSpot::Bottom,
        DockSpot::Left,
        DockSpot::Right,
    ];
    /// The corners and sides a table docks to on the title block: its top
    /// and left side and the corners they make with each other and with
    /// the frame.
    pub const TITLE_BLOCK: [DockSpot; 5] = [
        DockSpot::UpperLeft,
        DockSpot::UpperRight,
        DockSpot::LowerLeft,
        DockSpot::Top,
        DockSpot::Left,
    ];

    /// Why it cannot be kept, if it cannot: the title block takes only its
    /// top, its left side and their corners.
    pub fn check(&self) -> Result<(), String> {
        if self.outline == DockOutline::TitleBlock && !Self::TITLE_BLOCK.contains(&self.at) {
            return Err(
                "a table docks to the title block's top, its left side or their corners".to_owned(),
            );
        }
        Ok(())
    }
}

impl TableSettings {
    /// A table there with every other setting its default.
    pub fn at(place: P2) -> Self {
        Self {
            place,
            columns: Vec::new(),
            sort: None,
            descending: false,
            tags: TagStyle::default(),
            origin: TableOrigin::default(),
            levels: Levels::default(),
            group_identical: false,
            title: None,
            column_formats: BTreeMap::new(),
            row_height: None,
            header_row: HeaderRow::default(),
            header_style: HeaderStyle::default(),
            split_rows: None,
            repeat_header: true,
            split_side: SplitSide::default(),
            split_gap: 0.0,
            dock: None,
        }
    }

    /// How it is split into blocks side by side (mitcad#5522): None while
    /// Split After Rows is not set.
    pub fn split(&self) -> Option<TableSplit> {
        self.split_rows.map(|rows| TableSplit {
            rows,
            repeat_header: self.repeat_header,
            side: self.split_side,
            gap: self.split_gap,
        })
    }

    /// Why its split cannot be kept, if it cannot (mitcad#5522): a block
    /// has one body row at least, and its gap is a length on the paper.
    fn check_split(&self) -> Result<(), String> {
        if self.split_rows == Some(0) {
            return Err("a table is split after one row at least".to_owned());
        }
        if !(self.split_gap.is_finite() && (0.0..=TABLE_LENGTH_MAX).contains(&self.split_gap)) {
            return Err(format!(
                "a gap between a table's blocks is up to {TABLE_LENGTH_MAX} mm on the sheet"
            ));
        }
        Ok(())
    }

    /// A column's own formatting (mitcad#4704), its default when it has
    /// none.
    pub fn column_format(&self, column: &str) -> ColumnFormat {
        self.column_formats.get(column).cloned().unwrap_or_default()
    }

    /// Why its columns' formatting and its row height cannot be kept, if
    /// they cannot (mitcad#4704): `known` says which columns the table has.
    fn check_formats(&self, known: impl Fn(&str) -> bool) -> Result<(), String> {
        for (column, format) in &self.column_formats {
            if !known(column) {
                return Err("a column's formatting names a column the table cannot show".to_owned());
            }
            format.check()?;
        }
        if let Some(height) = self.row_height
            && !(height.is_finite() && height > 0.0 && height <= TABLE_LENGTH_MAX)
        {
            return Err(format!(
                "a table's row height is a length on the sheet up to {TABLE_LENGTH_MAX} mm"
            ));
        }
        // Its dock (mitcad#5473).
        if let Some(dock) = &self.dock {
            dock.check()?;
        }
        // Its split into blocks (mitcad#5522), every table type alike.
        self.check_split()
    }

    /// Why an inspection table's settings (mitcad#6963) cannot be kept, if
    /// they cannot, once its columns are checked: `known` says which it has
    /// (`check_table` of the model's `drawing/inspection_def.rs`).
    pub fn check_inspection(&self, known: impl Fn(&str) -> bool) -> Result<(), String> {
        if !self.place.iter().all(|v| v.is_finite()) {
            return Err("a table's place is a point".to_owned());
        }
        if self.tags != TagStyle::default()
            || self.origin != TableOrigin::default()
            || self.levels != Levels::default()
            || self.group_identical
        {
            return Err("an inspection table has no tags, origin, levels or grouping".to_owned());
        }
        self.check_formats(known)
    }

    /// The columns a hole table (`holes`) or a parts list shows.
    pub fn shown_columns(&self, holes: bool) -> Vec<String> {
        if !self.columns.is_empty() {
            return self.columns.clone();
        }
        let own: &[&str] = if holes { &HOLE_COLUMNS } else { &PARTS_DEFAULT };
        own.iter().map(|c| (*c).to_owned()).collect()
    }

    /// Whether a title is drawn over it (mitcad#5427): its own or its
    /// type's; not when its title was cleared (an empty one).
    pub fn has_title(&self) -> bool {
        self.title.as_deref().is_none_or(|t| !t.trim().is_empty())
    }

    /// The column it is sorted by.
    pub fn sort_column(&self, holes: bool) -> String {
        self.sort
            .clone()
            .unwrap_or_else(|| if holes { "tag" } else { "name" }.to_owned())
    }

    /// Why a hole table's (`holes`) or a parts list's settings cannot be
    /// kept, if they cannot.
    pub fn check(&self, holes: bool) -> Result<(), String> {
        if !self.place.iter().all(|v| v.is_finite()) {
            return Err("a table's place is a point".to_owned());
        }
        let known = |c: &str| {
            if holes {
                HOLE_COLUMNS.contains(&c)
            } else {
                !c.trim().is_empty()
            }
        };
        for (i, column) in self.columns.iter().enumerate() {
            if !known(column) {
                return Err(if holes {
                    format!(
                        "a hole table's columns are {}, not {column}",
                        HOLE_COLUMNS.join(", ")
                    )
                } else {
                    "a parts list's column is named".to_owned()
                });
            }
            if self.columns[..i].contains(column) {
                return Err(format!("the column {column} is there twice"));
            }
        }
        if let Some(sort) = &self.sort {
            let sortable = if holes {
                HOLE_COLUMNS.contains(&sort.as_str())
            } else {
                PARTS_COLUMNS.contains(&sort.as_str()) || self.columns.contains(sort)
            };
            if !sortable {
                return Err(format!("the table has no column {sort} to sort by"));
            }
        }
        if !holes && (self.tags != TagStyle::default() || self.origin != TableOrigin::default()) {
            return Err("a parts list has no tags or origin".to_owned());
        }
        if holes && self.levels != Levels::default() {
            return Err("a hole table has no levels".to_owned());
        }
        self.check_formats(known)
    }

    /// The columns a bend table shows (mitcad#3124).
    pub fn shown_bend_columns(&self) -> Vec<String> {
        if !self.columns.is_empty() {
            return self.columns.clone();
        }
        BEND_COLUMNS.iter().map(|c| (*c).to_owned()).collect()
    }

    /// The column a bend table is sorted by: the bends' order when left
    /// out.
    pub fn bend_sort_column(&self) -> String {
        self.sort.clone().unwrap_or_else(|| "order".to_owned())
    }

    /// Why a bend table's settings cannot be kept, if they cannot.
    pub fn check_bends(&self) -> Result<(), String> {
        if !self.place.iter().all(|v| v.is_finite()) {
            return Err("a table's place is a point".to_owned());
        }
        for (i, column) in self.columns.iter().enumerate() {
            if !BEND_COLUMNS.contains(&column.as_str()) {
                return Err(format!(
                    "a bend table's columns are {}, not {column}",
                    BEND_COLUMNS.join(", ")
                ));
            }
            if self.columns[..i].contains(column) {
                return Err(format!("the column {column} is there twice"));
            }
        }
        if let Some(sort) = &self.sort
            && !BEND_COLUMNS.contains(&sort.as_str())
        {
            return Err(format!("the table has no column {sort} to sort by"));
        }
        if self.tags != TagStyle::default() || self.origin != TableOrigin::default() {
            return Err("a bend table has no tags or origin".to_owned());
        }
        if self.levels != Levels::default() || self.group_identical {
            return Err("a bend table has no levels or grouping".to_owned());
        }
        self.check_formats(|c| BEND_COLUMNS.contains(&c))
    }

    /// Why a parameter table's settings (mitcad#8220) cannot be kept, if
    /// they cannot.
    pub fn check_parameters(&self) -> Result<(), String> {
        if !self.place.iter().all(|v| v.is_finite()) {
            return Err("a table's place is a point".to_owned());
        }
        for (i, column) in self.columns.iter().enumerate() {
            if !PARAMETER_COLUMNS.contains(&column.as_str()) {
                return Err(format!(
                    "a parameter table's columns are {}, not {column}",
                    PARAMETER_COLUMNS.join(", ")
                ));
            }
            if self.columns[..i].contains(column) {
                return Err(format!("the column {column} is there twice"));
            }
        }
        if let Some(sort) = &self.sort
            && !PARAMETER_COLUMNS.contains(&sort.as_str())
        {
            return Err(format!("the table has no column {sort} to sort by"));
        }
        if self.tags != TagStyle::default()
            || self.origin != TableOrigin::default()
            || self.levels != Levels::default()
            || self.group_identical
        {
            return Err("a parameter table has no tags, origin, levels or grouping".to_owned());
        }
        self.check_formats(|c| PARAMETER_COLUMNS.contains(&c))
    }
}
