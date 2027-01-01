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

use super::{BodyNames, Entities, SimulationStudy, StudyKind};
use crate::ids::BodyUid;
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

/// A contact of a study: two sets of faces, each on one body, or a body
/// that touches itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyContact {
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: ContactType,
    /// The faces of each side; none with `itself`. The same faces on both:
    /// their body touches itself there.
    #[serde(default)]
    pub sides: [Vec<FaceName>; 2],
    /// The body that touches itself with all its outer faces (mitcad#8099).
    /// Kept as the body, not as its faces: those it has when the study is
    /// solved count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub itself: Option<BodyUid>,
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

    /// Whether a body touches itself there: named whole, or by the same faces
    /// on both sides.
    pub fn touches_itself(&self) -> bool {
        let [a, b] = &self.sides;
        self.itself.is_some()
            || !a.is_empty()
                && a.iter().all(|face| b.contains(face))
                && b.iter().all(|face| a.contains(face))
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
/// and once each, both sides naming faces or a study body touching itself,
/// the tolerance not negative.
pub(super) fn check_contacts(study: &SimulationStudy, names: &BodyNames<'_>) -> Result<(), String> {
    let name = &study.name;
    for (i, contact) in study.contacts.iter().enumerate() {
        let label = &contact.name;
        if label.trim().is_empty() {
            return Err(format!("{name}: a contact needs a name"));
        }
        if study.contacts[..i].iter().any(|c| c.name == *label) {
            return Err(format!("{name}: contact {label} is listed more than once"));
        }
        if let Some(body) = contact.itself {
            if !contact.sides.iter().all(Vec::is_empty) {
                return Err(format!(
                    "{name}: contact {label} takes faces or a body that touches itself, not both"
                ));
            }
            if !study.bodies.iter().any(|b| b.body == body) {
                return Err(format!(
                    "{name}: contact {label}: body {} is not one of the study's bodies",
                    names.body(body)
                ));
            }
            if contact.kind == ContactType::Bonded {
                return Err(format!(
                    "{name}: contact {label}: a body that touches itself cannot be bonded; make the contact separating, frictionless or a friction contact"
                ));
            }
        } else if contact.sides.iter().any(Vec::is_empty) {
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

/// What keeps a study of another kind than nonlinear from being solved with a
/// body that touches itself, in words (mitcad#8099): only the nonlinear
/// analysis pairs a contact's faces on the bodies as they are bent.
pub fn itself_problems(study: &SimulationStudy) -> Vec<String> {
    if study.kind == StudyKind::Nonlinear {
        return Vec::new();
    }
    study
        .contacts
        .iter()
        .filter(|contact| !contact.suppressed && contact.itself.is_some())
        .map(|contact| {
            format!(
                "contact {}: a body touches itself only in a nonlinear study; suppress or delete the contact",
                contact.name
            )
        })
        .collect()
}

/// The first name `Contact<n>` that none of `contacts` has.
pub(crate) fn free_name(contacts: &[StudyContact]) -> String {
    (1..)
        .map(|n| format!("Contact{n}"))
        .find(|n| !contacts.iter().any(|c| c.name == *n))
        .expect("a free name")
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
        merged.push(StudyContact {
            name: free_name(&merged),
            kind: ContactType::Bonded,
            sides,
            itself: None,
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
/// a face no study body has), `outer_faces` gives those of a whole body.
pub fn solver_contacts(
    study: &SimulationStudy,
    faces: impl Fn(&str, &Entities) -> Result<Vec<u32>, String>,
    outer_faces: impl Fn(BodyUid) -> Vec<u32>,
) -> Result<Vec<mitcad_fea::Contact>, String> {
    solver_contacts_of(&study.contacts, study.contact_tolerance, faces, outer_faces)
}

/// The solver's contacts of `contacts` that are not suppressed, a row
/// without a tolerance of its own taking `tolerance` (mm); a conductance
/// in the solver's units (mitcad#3332); `outer_faces` gives every face tag
/// of a body that touches itself (mitcad#8099).
pub fn solver_contacts_of(
    contacts: &[StudyContact],
    tolerance: f64,
    faces: impl Fn(&str, &Entities) -> Result<Vec<u32>, String>,
    outer_faces: impl Fn(BodyUid) -> Vec<u32>,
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
        // A body touching itself: every outer face of it, on both sides.
        let sides = match contact.itself {
            Some(body) => {
                let faces = outer_faces(body);
                [faces.clone(), faces]
            }
            None => [side(&contact.sides[0])?, side(&contact.sides[1])?],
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
            sides,
            tolerance: contact.tolerance.unwrap_or(tolerance),
            conductance: contact.conductance.map(|h| h * W_M2K_TO_SOLVER),
        });
    }
    Ok(out)
}
