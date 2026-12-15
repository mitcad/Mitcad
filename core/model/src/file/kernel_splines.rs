// SPDX-License-Identifier: MIT
//! Splines that a design's sketches saved in a form the geometry kernel
//! cannot build (Insert DXF before mitcad#4682: a knot repeated more often
//! than the spline's degree) are made in the form it builds when the
//! design loads, the same curves, so that they show and bound profiles
//! again without inserting the drawing again (mitcad#4817,
//! [`crate::sketch::kernel_splines`]). Each sketch changed says what in
//! the load's warnings.

use std::sync::Arc;

use crate::document::DocState;
use crate::features::FeatureDef;
use crate::sketch::kernel_splines;

/// The sketches' splines settled; one warning per sketch changed.
pub(super) fn settle(state: &mut DocState) -> Vec<String> {
    let mut warnings = Vec::new();
    for entry in &mut state.features {
        let FeatureDef::Sketch(def) = &entry.def else {
            continue;
        };
        if !kernel_splines::has_unsettled(def) {
            continue;
        }
        let entry = Arc::make_mut(entry);
        let FeatureDef::Sketch(def) = &mut entry.def else {
            continue;
        };
        let settled = kernel_splines::settle(def);
        if !settled.is_empty() {
            warnings.push(format!("sketch {}: {}", entry.name, settled.describe()));
        }
    }
    warnings
}
