// SPDX-License-Identifier: MIT
//! What a multiline text has besides its letters and their codes
//! (mitcad#5222): its line spacing style, its background mask and its
//! columns, each one DXF's (groups 73, 90 with 63, 421 and 45, and 75 to
//! 79 with 48, 49 and 50, kept in a later file's embedded object or an
//! earlier one's extended data, [`crate::dxf`]).

use serde::{Deserialize, Serialize};

use crate::entity::{Color, is_default};

/// How a multiline text's lines are spaced (DXF 73).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpacingStyle {
    /// 1: at least the spacing, more where a line has taller letters.
    #[default]
    AtLeast,
    /// 2: exactly the spacing, whatever the letters.
    Exactly,
}

impl SpacingStyle {
    /// Its DXF 73.
    pub fn code(self) -> i64 {
        match self {
            SpacingStyle::AtLeast => 1,
            SpacingStyle::Exactly => 2,
        }
    }

    /// The style of a DXF 73 (at least for anything but 2).
    pub fn of_code(code: i64) -> SpacingStyle {
        if code == 2 {
            SpacingStyle::Exactly
        } else {
            SpacingStyle::AtLeast
        }
    }

    /// Its name as the command line and the guide say it.
    pub fn name(self) -> &'static str {
        match self {
            SpacingStyle::AtLeast => "At least",
            SpacingStyle::Exactly => "Exactly",
        }
    }
}

/// The border offset factor a mask has by default (DXF 45).
pub const MASK_OFFSET: f64 = 1.5;

fn mask_offset() -> f64 {
    MASK_OFFSET
}

fn is_mask_offset(v: &f64) -> bool {
    *v == MASK_OFFSET
}

/// A multiline text's background mask (DXF 90, 63, 421, 45): an area
/// filled under its letters and over what lies beneath it, as a wipeout
/// is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mask {
    /// DXF 63 and 421: the fill's color; none for the drawing's
    /// background (the view's paper, DXF 90 bit 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// DXF 45: how far it reaches past the text's box, as a factor of the
    /// text's height: 1 fits the box, 1.5 reaches half a height past it on
    /// each side.
    #[serde(default = "mask_offset", skip_serializing_if = "is_mask_offset")]
    pub offset: f64,
    /// DXF 90 bit 16: a frame round the text (kept as the file has it).
    #[serde(default, skip_serializing_if = "is_default")]
    pub frame: bool,
}

impl Default for Mask {
    fn default() -> Mask {
        Mask {
            color: None,
            offset: MASK_OFFSET,
            frame: false,
        }
    }
}

impl Mask {
    /// Its DXF 90: 1 filled with its color, 3 with the background, 16
    /// added for a frame.
    pub fn flags(&self) -> i64 {
        let fill = if self.color.is_none() { 3 } else { 1 };
        fill | if self.frame { 16 } else { 0 }
    }

    /// How far it reaches past the text's box in a text `height` tall.
    pub fn border(&self, height: f64) -> f64 {
        let factor = if self.offset.is_finite() {
            self.offset.clamp(1.0, 5.0)
        } else {
            MASK_OFFSET
        };
        (factor - 1.0) * height
    }
}

/// How a multiline text's columns are set (DXF 75).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnKind {
    /// 1: a set number of columns.
    #[default]
    Static,
    /// 2: as many columns as the text takes.
    Dynamic,
}

impl ColumnKind {
    /// Its DXF 75.
    pub fn code(self) -> i64 {
        match self {
            ColumnKind::Static => 1,
            ColumnKind::Dynamic => 2,
        }
    }

    /// The kind of a DXF 75: None for no columns (0) or an unknown one.
    pub fn of_code(code: i64) -> Option<ColumnKind> {
        match code {
            1 => Some(ColumnKind::Static),
            2 => Some(ColumnKind::Dynamic),
            _ => None,
        }
    }
}

fn one_u16() -> u16 {
    1
}

fn is_one_u16(v: &u16) -> bool {
    *v == 1
}

/// A multiline text's columns: the text flows from one to the next. Each
/// column is as tall as the text's defined height (DXF 46), or a dynamic
/// one with its own heights (manual height) as tall as its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Columns {
    /// DXF 75.
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: ColumnKind,
    /// DXF 76: a static text's number of columns (a dynamic one's as the
    /// file counted them, kept).
    #[serde(default = "one_u16", skip_serializing_if = "is_one_u16")]
    pub count: u16,
    /// DXF 48: each column's width.
    pub width: f64,
    /// DXF 49: the space between columns.
    #[serde(default, skip_serializing_if = "is_default")]
    pub gutter: f64,
    /// DXF 79: a dynamic text's columns all as tall as its defined height.
    #[serde(default, skip_serializing_if = "is_default")]
    pub auto_height: bool,
    /// DXF 78: the columns from right to left.
    #[serde(default, skip_serializing_if = "is_default")]
    pub reversed: bool,
    /// DXF 50 after 76: a dynamic text's columns' own heights (manual
    /// height), the last one for any further column.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heights: Vec<f64>,
}

/// The most columns a dynamic text flows into.
pub const MAX_COLUMNS: usize = 1000;

impl Columns {
    /// Its count as a number of columns, at least 1.
    pub fn count(&self) -> usize {
        usize::from(self.count.max(1))
    }

    /// How tall column `i` (from 0) is in a text of `defined` height: its
    /// own height (manual height), else the defined one; 0 for no limit.
    pub fn height_of(&self, i: usize, defined: f64) -> f64 {
        let own = if self.kind == ColumnKind::Dynamic && !self.auto_height {
            self.heights.get(i).or(self.heights.last()).copied()
        } else {
            None
        };
        let h = own.unwrap_or(defined);
        if h.is_finite() && h > 0.0 { h } else { 0.0 }
    }

    /// How many columns the text may flow into.
    pub fn most(&self) -> usize {
        match self.kind {
            ColumnKind::Static => self.count(),
            ColumnKind::Dynamic => MAX_COLUMNS,
        }
    }

    /// Its lengths scaled by `r` (the text scaled).
    pub fn scale(&mut self, r: f64) {
        self.width *= r;
        self.gutter *= r;
        for h in &mut self.heights {
            *h *= r;
        }
    }
}
