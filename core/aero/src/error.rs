// SPDX-License-Identifier: MIT
//! Why an aircraft cannot be computed, in words.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum AeroError {
    /// The surfaces, controls, mass or flight conditions given cannot be
    /// used: why.
    Input(String),
    /// Two strips lie on each other.
    Singular,
    /// The strips' lift did not settle.
    NotSettled,
    /// The caller cancelled the calculation.
    Cancelled,
}

impl fmt::Display for AeroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AeroError::Input(text) => f.write_str(text),
            AeroError::Singular => {
                f.write_str("the lift cannot be computed: two wing surfaces lie on each other")
            }
            AeroError::NotSettled => f.write_str(
                "the lift along the wing did not settle: the wing is stalled at this angle",
            ),
            AeroError::Cancelled => f.write_str("the analysis was cancelled"),
        }
    }
}

impl std::error::Error for AeroError {}
