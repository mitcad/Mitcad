// SPDX-License-Identifier: MIT
//! How the design shows lengths (mitcad#3252): as decimals of its length
//! unit, the default and what every design saved before shows, or as
//! fractional inches (`122 1/2"`) or feet and fractional inches
//! (`10' 2 1/2"`), rounded to 1/64 inch. Saved with the design
//! (`length_display` in the file). Only the shown texts change: the
//! design's length unit, which bare numbers in expressions are read in,
//! the stored lengths, the expressions and their values stay as they are.
//! The application formats the texts (`app/framework/LengthUnits.hpp`,
//! `fractionalLengthText`).

use serde::{Deserialize, Serialize};

use super::{Document, ModelError};
use crate::kernel::Kernel;

/// How the design shows lengths: sketch dimension values and Measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LengthDisplay {
    /// Decimals of the design's length unit.
    #[default]
    Decimal,
    /// Inches with a fraction, `122 1/2"`.
    FractionalInches,
    /// Feet and inches with a fraction, `10' 2 1/2"`.
    FeetInches,
}

impl LengthDisplay {
    /// Every display, in the order the Units dialog offers them.
    pub const ALL: [Self; 3] = [Self::Decimal, Self::FractionalInches, Self::FeetInches];

    /// The name the commands, queries and the file use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Decimal => "decimal",
            Self::FractionalInches => "fractional_inches",
            Self::FeetInches => "feet_inches",
        }
    }

    /// The display of a name, None for another text.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|display| display.name() == name)
    }

    /// Whether it is the default, decimals of the design's unit.
    pub fn is_decimal(&self) -> bool {
        *self == Self::Decimal
    }
}

impl<K: Kernel> Document<K> {
    /// How the design shows lengths.
    pub fn length_display(&self) -> LengthDisplay {
        self.state.length_display
    }

    /// Sets how the design shows lengths: an undo step `Length Display`
    /// that recomputes nothing and changes no value, none when nothing
    /// changes.
    pub fn set_length_display(&mut self, display: LengthDisplay) -> Result<(), ModelError> {
        if self.state.length_display == display {
            return Ok(());
        }
        self.apply_with(|state| {
            state.length_display = display;
            Ok(("Length Display".to_owned(), (), false))
        })
    }
}
