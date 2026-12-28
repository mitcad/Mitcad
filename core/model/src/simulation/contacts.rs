// SPDX-License-Identifier: MIT
//! A study's contacts between its bodies (mitcad#1335, section 7.4): the
//! rows the study keeps (found automatically or added by hand, each one
//! editable and suppressible), how a fresh detection is merged into them,
//! and the solver's contacts made of them.
//!
//! The detection itself needs the bodies' geometry and lives with the
//! document (`document/simulation_contacts.rs`); it finds, per pair of
//! bodies that touch, the faces of each that lie within the study's
//! contact tolerance of the other's (`mitcad_fea::contacts::detect`).
//!
//! Each row has its type (mitcad#3278): bonded (found rows start so),
//! separating, frictionless, or friction with its coefficient; a study with
//! a row that is not bonded is solved by the contact analysis
//! (`mitcad_fea::contact_analysis`).

use serde::{Deserialize, Serialize};

use super::{Entities, SimulationStudy, StudyKind};
use crate::topo::FaceName;

/// A contact conductance in W/(m²·K) is this many of the solver's
/// mW/(mm²·K).
const W_M2K_TO_SOLVER: f64 = 1e-3;

/// How a contact joins its sides: bonded (phase 1), or one that opens and
/// closes (phase 4, mitcad#3278): separating, frictionless or with
/// friction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContactType {
    /// The sides move together.
    #[default]
    Bonded,
    /// The sides may open; while touching they do not slide.
    Separating,
    /// The sides may open, and slide freely while touching.
    Frictionless,
    /// The sides may open; while touching they stick until the friction
    /// (the contact's `friction` coefficient times the pressure) gives way.
    Friction,
}

impl ContactType {
    /// The type's name in the file and the commands: `bonded`,
    /// `separating`, `frictionless`, `friction`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bonded => "bonded",
            Self::Separating => "separating",
            Self::Frictionless => "frictionless",
            Self::Friction => "friction",
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// A contact of a study: two sets of faces, each on one body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyContact {
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: ContactType,
    /// The faces of each side.
    pub sides: [Vec<FaceName>; 2],
    /// Found by the automatic detection; a fresh detection updates or
    /// drops it. One added by hand stays as it is.
    #[serde(default, skip_serializing_if = "is_false")]
    pub automatic: bool,
    /// Kept as a row but not used in the solve.
    #[serde(default, skip_serializing_if = "is_false")]
    pub suppressed: bool,
    /// Its own tolerance (mm); none: the study's contact tolerance. For a
    /// contact that opens, the faces' parts farther apart than this at the
    /// start never touch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
    /// A thermal study's contact conductance, W/(m²·K) (mitcad#3332): the
    /// heat passed per area and degree of difference between the sides;
    /// none: perfect contact, the sides at one temperature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conductance: Option<f64>,
    /// A friction contact's coefficient of friction (mitcad#3278); kept,
    /// but not used, by the other types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friction: Option<f64>,
}

impl StudyContact {
    /// Both sides' faces as entities, for the study's checks.
    pub fn entities(&self) -> Entities {
        Entities {
            faces: self.sides.iter().flatten().cloned().collect(),
            ..Entities::default()
        }
    }

    /// Whether the two contacts join some of the same faces: a face shared
    /// on each side, in either order.
    fn overlaps(&self, sides: &[Vec<FaceName>; 2]) -> bool {
        let shares = |a: &[FaceName], b: &[FaceName]| a.iter().any(|face| b.contains(face));
        (shares(&self.sides[0], &sides[0]) && shares(&self.sides[1], &sides[1]))
            || (shares(&self.sides[0], &sides[1]) && shares(&self.sides[1], &sides[0]))
    }
}

/// Why the study's contacts cannot be kept, if they cannot: names given
/// and once each, both sides naming faces, the tolerance not negative.
pub(super) fn check_contacts(study: &SimulationStudy) -> Result<(), String> {
    let name = &study.name;
    for (i, contact) in study.contacts.iter().enumerate() {
        let label = &contact.name;
        if label.trim().is_empty() {
            return Err(format!("{name}: a contact needs a name"));
        }
        if study.contacts[..i].iter().any(|c| c.name == *label) {
            return Err(format!("{name}: contact {label} is listed more than once"));
        }
        if contact.sides.iter().any(Vec::is_empty) {
            return Err(format!("{name}: contact {label} needs faces on both sides"));
        }
        if let Some(tolerance) = contact.tolerance
            && !(tolerance.is_finite() && tolerance >= 0.0)
        {
            return Err(format!(
                "{name}: contact {label}: its tolerance must not be negative"
            ));
        }
        if let Some(conductance) = contact.conductance {
            if study.kind != StudyKind::Thermal {
                return Err(format!(
                    "{name}: contact {label}: only a thermal study's contact takes a contact conductance"
                ));
            }
            if !(conductance.is_finite() && conductance > 0.0) {
                return Err(format!(
                    "{name}: contact {label}: its contact conductance must be positive"
                ));
            }
        }
        // Phase 4 (mitcad#3278): a friction contact's coefficient.
        if let Some(friction) = contact.friction
            && !(friction.is_finite() && friction >= 0.0)
        {
            return Err(format!(
                "{name}: contact {label}: its coefficient of friction must not be negative"
            ));
        }
        if contact.kind == ContactType::Friction && contact.friction.is_none() {
            return Err(format!(
                "{name}: contact {label}: a friction contact needs its coefficient of friction"
            ));
        }
    }
    Ok(())
}

/// Whether the study has a contact that opens and closes (not suppressed):
/// it is solved by the contact analysis (mitcad#3278).
pub fn has_nonlinear_contacts(study: &SimulationStudy) -> bool {
    study
        .contacts
        .iter()
        .any(|c| !c.suppressed && c.kind != ContactType::Bonded)
}

/// The rows as the results depend on them (mitcad#7419): without the
/// suppressed ones, whether each was found or added by hand, and a
/// coefficient of friction that its type does not use.
pub fn solved_rows(contacts: &[StudyContact]) -> Vec<StudyContact> {
    contacts
        .iter()
        .filter(|contact| !contact.suppressed)
        .map(|contact| StudyContact {
            automatic: false,
            friction: contact
                .friction
                .filter(|_| contact.kind == ContactType::Friction),
            ..contact.clone()
        })
        .collect()
}

/// The study's rows with a fresh detection merged in: rows added by hand
/// stay; a found pair that shares faces with an automatic row keeps that
/// row's name, type, friction, suppression and tolerance with the faces
/// found now; a new
/// pair gets a new row (`Contact<n>`); an automatic row found no more is
/// dropped.
pub fn merge_found(contacts: &[StudyContact], found: Vec<[Vec<FaceName>; 2]>) -> Vec<StudyContact> {
    let mut merged: Vec<StudyContact> = contacts
        .iter()
        .filter(|contact| !contact.automatic)
        .cloned()
        .collect();
    let mut used = vec![false; contacts.len()];
    let mut fresh = Vec::new();
    for sides in found {
        let earlier = contacts
            .iter()
            .enumerate()
            .find(|(i, contact)| contact.automatic && !used[*i] && contact.overlaps(&sides));
        match earlier {
            Some((i, contact)) => {
                used[i] = true;
                merged.push(StudyContact {
                    sides,
                    ..contact.clone()
                });
            }
            None => fresh.push(sides),
        }
    }
    for sides in fresh {
        let name = (1..)
            .map(|n| format!("Contact{n}"))
            .find(|n| !merged.iter().any(|c| c.name == *n))
            .expect("a free name");
        merged.push(StudyContact {
            name,
            kind: ContactType::Bonded,
            sides,
            automatic: true,
            suppressed: false,
            tolerance: None,
            conductance: None,
            friction: None,
        });
    }
    merged
}

/// The solver's contacts of the study's rows that are not suppressed;
/// `faces` turns a row's faces into the mesh's face tags (refusing in words
/// a face no study body has).
pub fn solver_contacts(
    study: &SimulationStudy,
    faces: impl Fn(&str, &Entities) -> Result<Vec<u32>, String>,
) -> Result<Vec<mitcad_fea::Contact>, String> {
    solver_contacts_of(&study.contacts, study.contact_tolerance, faces)
}

/// The solver's contacts of `contacts` that are not suppressed, a row
/// without a tolerance of its own taking `tolerance` (mm); a conductance
/// in the solver's units (mitcad#3332).
pub fn solver_contacts_of(
    contacts: &[StudyContact],
    tolerance: f64,
    faces: impl Fn(&str, &Entities) -> Result<Vec<u32>, String>,
) -> Result<Vec<mitcad_fea::Contact>, String> {
    let mut out = Vec::new();
    for contact in contacts.iter().filter(|c| !c.suppressed) {
        let owner = format!("contact {}", contact.name);
        let side = |names: &Vec<FaceName>| {
            faces(
                &owner,
                &Entities {
                    faces: names.clone(),
                    ..Entities::default()
                },
            )
        };
        out.push(mitcad_fea::Contact {
            name: contact.name.clone(),
            kind: match contact.kind {
                ContactType::Bonded => mitcad_fea::ContactKind::Bonded,
                ContactType::Separating => mitcad_fea::ContactKind::Separating,
                ContactType::Frictionless => mitcad_fea::ContactKind::Frictionless,
                ContactType::Friction => mitcad_fea::ContactKind::Friction {
                    coefficient: contact.friction.unwrap_or(0.0),
                },
            },
            sides: [side(&contact.sides[0])?, side(&contact.sides[1])?],
            tolerance: contact.tolerance.unwrap_or(tolerance),
            conductance: contact.conductance.map(|h| h * W_M2K_TO_SOLVER),
        });
    }
    Ok(out)
}
