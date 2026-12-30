// SPDX-License-Identifier: MIT
//! What a study assumes of wood, in words. A study calculates each material
//! as equally stiff in every direction, and a wood's Young's modulus and
//! thermal expansion are those along its grain
//! (`core/model-leaves/data/wood_materials.json`, `thermal_expansion.json`). Across
//! the grain wood is 6 (oak, across the growth rings) to 20 times softer
//! (birch and Douglas fir, along them): USDA Wood Handbook FPL-GTR-190, Table
//! 5-1. It expands there 30 to 54 µm/(m·°C) instead of 3: Engineering
//! ToolBox, Coefficients of Linear Thermal Expansion.

use super::StudyKind;

/// What a study of a kind assumes of its bodies of wood, by their names;
/// nothing without such a body.
pub fn notes(kind: StudyKind, bodies: &[String]) -> Vec<String> {
    if bodies.is_empty() {
        return Vec::new();
    }
    let bodies = bodies.join(", ");
    let mut notes = vec![format!(
        "wood ({bodies}) is calculated as stiff in every direction as along its grain, but across the grain it is 6 to 20 times softer"
    )];
    if kind == StudyKind::ThermalStress {
        notes.push(format!(
            "wood ({bodies}) is calculated as expanding in every direction as along its grain, but across the grain it expands 10 to 18 times more"
        ));
    }
    notes
}
