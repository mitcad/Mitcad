// SPDX-License-Identifier: MIT
//! What a study's supports and thermal conditions leave out of its numbers,
//! in words, for the place where the numbers are read (mitcad#6634):
//!
//! - A pin holds its faces all around, so it also pulls where a real pin
//!   comes loose. On a lug 40 mm wide with a hole of 20 mm the largest stress
//!   is 40 MPa that way and 75 MPa with the radial hold alone, against
//!   133 MPa where the pin only presses (plane stress elements of our own;
//!   Knight, NASA/CR-2006-214529, calls the pulling pin "inconsistent with
//!   the physical behavior of pin-loaded holes").
//! - A face radiates as if it saw only the surroundings. Between fins 30 mm
//!   deep and 5 mm apart the temperature rise is then 51 % too low, in a
//!   channel of 10 by 10 mm 36 % (the two-surface gray enclosure, and
//!   radiosity on strips).
//! - Heat that flows through an edge or a point gives a temperature that
//!   grows without end as the mesh gets finer (Carslaw and Jaeger,
//!   "Conduction of Heat in Solids": `ln 1/r` and `1/r`).

use super::thermal::{StudyThermal, ThermalSpec};
use super::{StudyKind, StudySupport, SupportSpec};

/// What the results of a study of `kind` with these supports and thermal
/// conditions (a thermal stress study's are its thermal study's) say that
/// they leave out.
pub fn notes(kind: StudyKind, supports: &[StudySupport], thermal: &[StudyThermal]) -> Vec<String> {
    let mut notes = Vec::new();
    let stressed = matches!(
        kind,
        StudyKind::Static | StudyKind::ThermalStress | StudyKind::Nonlinear
    );
    let pins: Vec<&str> = supports
        .iter()
        .filter(|s| matches!(s.kind, SupportSpec::Pin { radial: true, .. }))
        .map(|s| s.name.as_str())
        .collect();
    if stressed && !pins.is_empty() {
        notes.push(format!(
            "a pin support also pulls on its faces, where a real pin only presses, so the stress beside it can read up to 70 % too low: {}",
            pins.join(", ")
        ));
    }
    if !matches!(kind, StudyKind::Thermal | StudyKind::ThermalStress) {
        return notes;
    }
    if thermal
        .iter()
        .any(|t| matches!(t.kind, ThermalSpec::Radiation { .. }))
    {
        notes.push(
            "each face radiates as if it saw only the surroundings: where faces see each other, as in fins, channels and cavities, the bodies get warmer than shown, their rise up to about twice as large"
                .to_owned(),
        );
    }
    notes.extend(held_at_a_point(thermal));
    notes
}

/// The temperatures held at edges or points only, whose heat flows through
/// no area.
pub fn held_at_a_point(thermal: &[StudyThermal]) -> Vec<String> {
    thermal
        .iter()
        .filter(|t| matches!(t.kind, ThermalSpec::Temperature { .. }))
        .filter(|t| t.at.faces.is_empty() && !t.at.is_empty())
        .map(|t| {
            format!(
                "temperature {} is held at an edge or a point: the heat that flows through it makes the bodies the hotter the finer the mesh is, with no right value. Hold a face instead",
                t.name
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn supports() -> Vec<StudySupport> {
        serde_json::from_value(json!([
            {"name": "Bearing", "faces": ["F1:left"], "type": "pin",
             "axis": {"origin": [0, 0, 0], "direction": [0, 0, 1]}},
            {"name": "Stop", "faces": ["F1:left"], "type": "pin", "radial": false,
             "axial": true, "axis": {"origin": [0, 0, 0], "direction": [0, 0, 1]}},
            {"name": "Wall", "faces": ["F1:top"], "type": "fixed"}
        ]))
        .unwrap()
    }

    fn thermal() -> Vec<StudyThermal> {
        serde_json::from_value(json!([
            {"name": "Glow", "faces": ["F1:top"], "type": "radiation",
             "emissivity": 0.9, "ambient": 20},
            {"name": "Cold", "faces": ["F1:bottom"], "type": "temperature", "temperature": 20}
        ]))
        .unwrap()
    }

    /// 40 MPa for 133 (our own elements on a lug): 70 % too low; a rise 51 %
    /// too low between deep fins: twice as large in truth.
    #[test]
    fn the_notes_tell_what_the_numbers_leave_out() {
        let said = notes(StudyKind::Static, &supports(), &[]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("a pin support also pulls") && said[0].ends_with(": Bearing"));
        assert!(said[0].contains(&format!("{:.0} %", 100.0 * (1.0 - 40.0 / 133.0))));
        assert!(notes(StudyKind::Modal, &supports(), &[]).is_empty());
        for kind in [StudyKind::Thermal, StudyKind::ThermalStress] {
            let said = notes(kind, &[], &thermal());
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(said[0].contains("up to about twice"));
        }
        assert!(notes(StudyKind::Static, &supports()[2..], &thermal()).is_empty());
    }

    #[test]
    fn a_temperature_without_an_area_is_named() {
        let mut held = thermal().split_off(1);
        assert!(held_at_a_point(&held).is_empty());
        held[0].at.vertices =
            serde_json::from_value(json!(["V{F1:bottom|F1:front|F1:left}"])).unwrap();
        assert!(held_at_a_point(&held).is_empty());
        held[0].at.faces.clear();
        let said = held_at_a_point(&held);
        assert!(said.len() == 1 && said[0].starts_with("temperature Cold is held"));
    }
}
