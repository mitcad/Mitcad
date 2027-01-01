// SPDX-License-Identifier: MIT
//! What the `cam_sanity_check` query is asked with (mitcad#8011;
//! `document/cam/sanity_check.rs`): the setup, Simulate's grid and
//! tolerances, and for the check after posting the program that was
//! reviewed and the file that was saved. The model keeps neither: whoever
//! asks does, for as long as its session lasts.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::SetupRef;
use super::engine::Units;
use super::sheet_version::SheetVersion;

/// The `cam_sanity_check` query.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SanityCheckQuery {
    pub setup: SetupRef,
    /// The design's name, to head the page.
    #[serde(default)]
    pub design: Option<String>,
    #[serde(default)]
    pub version: Option<SheetVersion>,
    /// The report's words translated: English → shown.
    #[serde(default)]
    pub labels: Option<Map<String, Value>>,
    /// The grid's step (mm) and its most nodes, as `cam_playback`'s.
    #[serde(default)]
    pub resolution: Option<f64>,
    #[serde(default)]
    pub max_nodes: Option<usize>,
    /// Simulate's Leftover Stock and Tolerance (mm); left out, what Simulate
    /// starts with.
    #[serde(default)]
    pub leftover: Option<f64>,
    #[serde(default)]
    pub tolerance: Option<f64>,
    /// The program an earlier check reviewed (its answer's `reviewed`).
    #[serde(default)]
    pub reviewed: Option<ReviewedProgram>,
    /// The file Post Process saved since.
    #[serde(default)]
    pub posted: Option<PostedFile>,
}

/// The program a check reviewed: the exact text, and what it was posted
/// from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedProgram {
    pub text: String,
    pub setup: u32,
    pub name: String,
    /// In the program's order, a pattern's copies one by one.
    pub operations: Vec<ReviewedOperation>,
    pub dialect: String,
    /// The post's name as the user sees it.
    pub label: String,
    pub units: Units,
}

/// An operation of a reviewed program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedOperation {
    pub id: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<u32>,
}

/// A program Post Process saved, with the choices it was posted with.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostedFile {
    /// The file's name.
    pub file: String,
    /// What the file has now; none when it could not be read (`error`).
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    pub dialect: String,
    #[serde(default)]
    pub label: String,
    pub units: Units,
    /// Only these operations and copies were posted; the whole setup when
    /// left out.
    #[serde(default)]
    pub operations: Option<Vec<u32>>,
    #[serde(default)]
    pub copies: Option<Vec<u32>>,
    /// Split output by tool wrote this many files: there is no one file to
    /// compare.
    #[serde(default)]
    pub files: Option<usize>,
}
