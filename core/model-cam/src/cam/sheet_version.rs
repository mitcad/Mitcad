// SPDX-License-Identifier: MIT
//! The design's version as a setup sheet names it (mitcad#7224), from
//! whoever keeps the design's versions (the application's project).

use serde::Deserialize;

/// The version a sheet is made of: `{number, date}`. The date alone when
/// the design's file has no version of its own; neither when the design as
/// it is now is saved nowhere.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetVersion {
    /// Its number in the design's version history.
    #[serde(default)]
    pub number: Option<u32>,
    /// The day it was saved, `YYYY-MM-DD`.
    #[serde(default)]
    pub date: Option<String>,
}
