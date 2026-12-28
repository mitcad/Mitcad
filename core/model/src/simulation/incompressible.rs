// SPDX-License-Identifier: MIT
//! What a study assumes of a material that nearly keeps its volume, in
//! words. The elements of a linear study carry displacements only. As
//! Poisson's ratio nears 0.5 the pressure in them swings from node to node
//! (Zienkiewicz, Taylor and Zhu, "The Finite Element Method", the chapter
//! on incompressible elasticity): a thick tube and a plate with a hole at
//! four elements to a quarter turn, against Lamé's and Kirsch's solutions,
//! have the largest principal stress 5 % too high at 0.45, 33 % at 0.49 and
//! 71 % at 0.495; at the 0.49975 of a soft rubber the tube's is twenty-five
//! times too high. The von Mises stress, which has no pressure in it, stays
//! within 1 % and the displacements within 0.2 %, there too (mitcad#6634).

use super::StudyKind;

/// Poisson's ratio from which it is said.
const FROM: f64 = 0.45;

/// The note on the bodies (name, Poisson's ratio) of a study of a kind;
/// none where all are below, or the study shows no stress components.
pub fn notes(kind: StudyKind, bodies: &[(String, f64)]) -> Vec<String> {
    if !matches!(
        kind,
        StudyKind::Static
            | StudyKind::ThermalStress
            | StudyKind::Nonlinear
            | StudyKind::Vibration
            | StudyKind::Drop
    ) {
        return Vec::new();
    }
    let mut names: Vec<&str> = Vec::new();
    for (name, ratio) in bodies {
        if *ratio >= FROM && !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "a Poisson's ratio of 0.45 or more makes the principal stresses and stress components unreliable ({}): the largest principal stress reads about 5 % too high at 0.45, 70 % at 0.495 and many times too high nearer to 0.5. The von Mises stress and the displacements are reliable",
        names.join(", ")
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ratio_near_a_half_is_said_from_0_45() {
        let bodies = [
            ("Plate".to_owned(), 0.3),
            ("Foot".to_owned(), 0.45),
            ("Lid".to_owned(), 0.4499),
            ("Foot".to_owned(), 0.45),
            ("Seal".to_owned(), 0.495),
        ];
        let said = notes(StudyKind::Static, &bodies);
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("unreliable (Foot, Seal):"), "{}", said[0]);
        assert!(notes(StudyKind::Static, &bodies[..1]).is_empty());
        // Neither frequencies nor temperatures have stress components.
        assert!(notes(StudyKind::Modal, &bodies).is_empty());
        assert!(notes(StudyKind::Thermal, &bodies).is_empty());
    }
}
