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

#[cfg(test)]
mod tests {
    use super::*;

    /// The modulus across the grain over the one along it, tangential and
    /// radial, of the handbook's Table 5-1.
    const ACROSS_TO_ALONG: [(&str, f64, f64); 5] = [
        ("yellow birch", 0.050, 0.078),
        ("Douglas fir", 0.050, 0.068),
        ("sugar maple", 0.065, 0.132),
        ("white oak", 0.072, 0.163),
        ("black walnut", 0.056, 0.106),
    ];

    #[test]
    fn the_notes_say_how_much_softer_wood_is_across_its_grain() {
        let softer: Vec<f64> = ACROSS_TO_ALONG
            .iter()
            .flat_map(|(_, tangential, radial)| [1.0 / tangential, 1.0 / radial])
            .collect();
        let least = softer.iter().copied().fold(f64::MAX, f64::min).round();
        let most = softer.iter().copied().fold(0.0, f64::max).round();
        let bodies = ["Shelf".to_owned(), "Side".to_owned()];
        let said = notes(StudyKind::Static, &bodies);
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("wood (Shelf, Side) "), "{}", said[0]);
        assert!(
            said[0].ends_with(&format!("{least} to {most} times softer")),
            "{}",
            said[0]
        );
        // 30 to 54 µm/(m·°C) across the grain, 3 along it.
        let said = notes(StudyKind::ThermalStress, &bodies);
        assert_eq!(said.len(), 2);
        let (least, most) = (30.0 / 3.0, 54.0 / 3.0);
        assert!(
            said[1].ends_with(&format!("{least} to {most} times more")),
            "{}",
            said[1]
        );
        assert!(notes(StudyKind::Static, &[]).is_empty());
    }
}
