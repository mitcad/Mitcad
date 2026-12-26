// SPDX-License-Identifier: MIT
//! What `sheet.rs` of the model and this crate both use.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetReferenceSide {
    Front,
    Back,
}
