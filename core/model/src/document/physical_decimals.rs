// SPDX-License-Identifier: MIT
//! The design's precision of physical quantities (mitcad#3189): how many
//! decimals masses, areas and volumes are shown with in Physical
//! Properties and in drawings' title blocks, or the automatic texts they
//! had before. Saved with the design (`physical_decimals` in the file), so
//! that everyone who opens it, and its exported drawings, read the same
//! texts. Only the texts change: values, stored properties and every
//! calculation stay as they are.

use super::{Document, ModelError, invalid};
use crate::kernel::Kernel;
use crate::properties::MAX_PHYSICAL_DECIMALS;

/// Why a number of decimals cannot be the design's precision, if it
/// cannot.
pub(crate) fn check_physical_decimals(decimals: u8) -> Result<(), String> {
    if decimals > MAX_PHYSICAL_DECIMALS {
        return Err(format!(
            "masses, areas and volumes are shown with 0 to {MAX_PHYSICAL_DECIMALS} decimals, not {decimals}"
        ));
    }
    Ok(())
}

impl<K: Kernel> Document<K> {
    /// The decimals masses, areas and volumes are shown with in Physical
    /// Properties and title blocks; none for the automatic texts.
    pub fn physical_decimals(&self) -> Option<u8> {
        self.state.physical_decimals
    }

    /// Sets the decimals masses, areas and volumes are shown with (0 to
    /// [`MAX_PHYSICAL_DECIMALS`]), or back to the automatic texts with
    /// None; an undo step `Physical Properties Precision` that recomputes
    /// nothing, none when nothing changes.
    pub fn set_physical_decimals(&mut self, decimals: Option<u8>) -> Result<(), ModelError> {
        if let Some(decimals) = decimals {
            check_physical_decimals(decimals).map_err(invalid)?;
        }
        if self.state.physical_decimals == decimals {
            return Ok(());
        }
        self.apply_with(|state| {
            state.physical_decimals = decimals;
            Ok(("Physical Properties Precision".to_owned(), (), false))
        })
    }
}
