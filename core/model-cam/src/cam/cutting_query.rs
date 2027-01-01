// SPDX-License-Identifier: MIT
//! The fields of the speeds and feeds calculator's query
//! (`cam_cutting_calculate`; the model's `document/cam/cutting_calc.rs`).

use serde::Deserialize;

use super::{CamOperationInput, CamToolInput, SetupRef, StockMaterial};
use mitcad_cam::cutting_data::Rigidity;

/// The machine the calculator works for: a design machine's id, or its
/// limits (a crib's or a library's machine the design does not have).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum CalcMachineRef {
    Id(String),
    Limits(MachineLimits),
}

/// A machine's limits as the calculator reads them.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineLimits {
    #[serde(default)]
    pub min_rpm: f64,
    pub max_rpm: f64,
    pub max_feed: f64,
    #[serde(default)]
    pub max_feed_z: Option<f64>,
    #[serde(default)]
    pub power_kw: Option<f64>,
    #[serde(default)]
    pub rigidity: Option<Rigidity>,
}

/// The `cam_cutting_calculate` query's fields.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CuttingCalculate {
    /// The work material: a cutting group's word, or a material of the
    /// design or a built-in one (`{"material": "<id>"}`, mitcad#7215), whose
    /// own numbers go over the shop's. An operation's question takes the
    /// setup's stock material when left out.
    #[serde(default)]
    pub material: Option<StockMaterial>,
    /// A tool's row: the tool as `cam_tool_put` takes it.
    #[serde(default)]
    pub tool: Option<Box<CamToolInput>>,
    /// A tool's row: the machine.
    #[serde(default)]
    pub machine: Option<CalcMachineRef>,
    /// An operation's values: its setup, the operation edited (a new one
    /// when left out) and its fields as `cam_operation_edit` takes them.
    #[serde(default)]
    pub setup: Option<SetupRef>,
    #[serde(default)]
    pub operation: Option<u32>,
    #[serde(default)]
    pub changes: Option<Box<CamOperationInput>>,
    /// The project's folder, whose cutting data counts first (mitcad#7226);
    /// the project the design's file is in when left out.
    #[serde(default)]
    pub project: Option<String>,
}
