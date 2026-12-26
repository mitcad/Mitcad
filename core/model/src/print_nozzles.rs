// SPDX-License-Identifier: MIT
//! Nozzle assignments (mitcad#6676): on a printer of several nozzles, the
//! nozzle each filament of a print plate prints with, chosen by hand, so
//! that a nozzle stays free (for the supports' material, say).
//!
//! **Whose.** A print plate's own ([`PlateNozzles::plate`] its id), or,
//! while the design has no print plates, those of the one build every
//! export of bodies makes (no plate). Without any, the slicer's project
//! settings decide, as the printer's and the materials' kept keys give
//! them.
//!
//! **By filament, not by slot.** An assignment names a material, and
//! perhaps the appearance it prints in: a material and an appearance are
//! one filament slot of an export (mitcad#1055). The slots are numbered by
//! first use, so the numbers change with the bodies; the filaments do not.
//! An assignment with an appearance goes before the material's own.
//!
//! The design file keeps them apart from the plates
//! (`nozzle_assignments`), so that a build without them still opens the
//! design. The commands are in `document/print_nozzles.rs`, the slicer's
//! form in `print_files/bambu.rs`.

use serde::{Deserialize, Serialize};

/// The most nozzles a printer can have here.
pub const MAX_NOZZLES: u32 = 16;

/// The largest number of a nozzle's volume type ([`NozzleAssignment`]):
/// more than the slicer has, which takes a number it does not know as 0.
pub const MAX_VOLUME: u32 = 15;

/// A filament's nozzle on a plate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NozzleAssignment {
    /// The material's id.
    pub material: String,
    /// The appearance the assignment is for; none: every one of the
    /// material that has no assignment of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
    /// The nozzle, from 1.
    pub nozzle: u32,
    /// The nozzle's volume type by the slicer's number: 0 standard, 1 high
    /// flow, 2 hybrid, 3 TPU high flow, and what later versions add.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub volume: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The nozzle assignments of a print plate (its id), or of the build of a
/// design without plates (none).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlateNozzles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate: Option<String>,
    pub filaments: Vec<NozzleAssignment>,
}

impl PlateNozzles {
    /// The fields are valid ([`check`]) and there is an assignment.
    pub fn check(&self) -> Result<(), String> {
        if self.filaments.is_empty() {
            return Err("there is no nozzle assignment".to_owned());
        }
        check(&self.filaments)
    }
}

/// Assignments are valid: each names a material, a nozzle from 1 to
/// [`MAX_NOZZLES`] and a volume type up to [`MAX_VOLUME`], and each
/// filament is listed once.
pub fn check(assignments: &[NozzleAssignment]) -> Result<(), String> {
    for (i, a) in assignments.iter().enumerate() {
        if a.material.trim().is_empty() {
            return Err("a nozzle assignment names no material".to_owned());
        }
        if a.nozzle == 0 || a.nozzle > MAX_NOZZLES {
            return Err(format!("a nozzle is a number from 1 to {MAX_NOZZLES}"));
        }
        if a.volume > MAX_VOLUME {
            return Err(format!(
                "a nozzle's volume type is a number from 0 to {MAX_VOLUME}"
            ));
        }
        if assignments[..i]
            .iter()
            .any(|o| o.material == a.material && o.appearance == a.appearance)
        {
            return Err("a filament has more than one nozzle on the plate".to_owned());
        }
    }
    Ok(())
}

/// The assignment of a filament (its material and the appearance it prints
/// in): the one for that appearance, else the material's.
pub fn assignment_of<'a>(
    assignments: &'a [NozzleAssignment],
    material: &str,
    appearance: Option<&str>,
) -> Option<&'a NozzleAssignment> {
    let of = |look: Option<&str>| {
        assignments
            .iter()
            .find(|a| a.material == material && a.appearance.as_deref() == look)
    };
    appearance
        .and_then(|look| of(Some(look)))
        .or_else(|| of(None))
}

/// A plate of an imported slicer project whose filaments are assigned to
/// nozzles by hand: its number in the project (from 1), its name there and
/// each filament (an index of [`crate::print_files::Imported::materials`])
/// with its nozzle and the nozzle's volume type.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportedNozzles {
    pub number: usize,
    pub name: String,
    pub filaments: Vec<(usize, u32, u32)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(material: &str, appearance: Option<&str>, nozzle: u32) -> NozzleAssignment {
        NozzleAssignment {
            material: material.to_owned(),
            appearance: appearance.map(str::to_owned),
            nozzle,
            volume: 0,
        }
    }

    #[test]
    fn an_appearance_s_assignment_goes_before_its_material_s() {
        let list = [of("pla", None, 1), of("pla", Some("red"), 2)];
        assert_eq!(check(&list), Ok(()));
        let nozzle = |m: &str, a: Option<&str>| assignment_of(&list, m, a).map(|a| a.nozzle);
        assert_eq!(nozzle("pla", Some("red")), Some(2));
        assert_eq!(nozzle("pla", Some("blue")), Some(1));
        assert_eq!(nozzle("pla", None), Some(1));
        assert_eq!(nozzle("abs", Some("red")), None);
        // One for an appearance alone says nothing of the others.
        assert_eq!(assignment_of(&list[1..], "pla", Some("blue")), None);
    }

    #[test]
    fn assignments_are_checked_and_kept_short() {
        assert!(check(&[of("pla", None, 0)]).is_err());
        assert!(check(&[of("pla", None, MAX_NOZZLES + 1)]).is_err());
        assert!(check(&[of(" ", None, 1)]).is_err());
        assert!(check(&[of("pla", None, 1), of("pla", None, 2)]).is_err());
        let own = PlateNozzles {
            plate: None,
            filaments: vec![of("pla", None, 2)],
        };
        assert_eq!(
            serde_json::to_value(&own).unwrap(),
            json!({"filaments": [{"material": "pla", "nozzle": 2}]})
        );
        assert!(
            PlateNozzles {
                plate: None,
                filaments: Vec::new()
            }
            .check()
            .is_err()
        );
    }
}
