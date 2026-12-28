// SPDX-License-Identifier: MIT
//! A study's bolts (mitcad#1335 section 10, phase 4, mitcad#3278): a bolt
//! body with a pretension section across its shank, or a bolt connector
//! between two holes' faces with no modelled bolt; each preloaded by a
//! force or a shortening. The solve applies them in two steps: the
//! preload (results case "Preload"), then each load case with the bolts
//! locked (`mitcad_fea::bolts`, `mitcad_fea::contact_analysis`).
//!
//! A bolt body's section left out is found on the design
//! (`document/simulation_bolts.rs`): the middle of the body's longest outer
//! cylindrical face (its shank), across that face's axis. A connector's
//! Young's modulus is its material's (a material of the design, else steel's,
//! [`STEEL_YOUNGS_MODULUS`]: the parts it clamps say nothing of the bolt).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::bolt_finder::BoltNominal;
use super::{AxisSpec, Entities, SimulationStudy};
use crate::features::OccurrencePath;
use crate::fingerprint::Fingerprint;
use crate::ids::BodyUid;
use crate::topo::FaceName;

/// The Young's modulus of a connector whose material is not given (MPa):
/// structural steel's, EN 1993-1-1, 3.2.6.
pub const STEEL_YOUNGS_MODULUS: f64 = 210_000.0;

/// Its coefficient of thermal expansion per °C, from the same place.
pub const STEEL_EXPANSION: f64 = 12e-6;

fn is_false(value: &bool) -> bool {
    !*value
}

/// A bolt of a study.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyBolt {
    pub name: String,
    #[serde(flatten)]
    pub kind: BoltSpec,
    #[serde(flatten)]
    pub preload: PreloadSpec,
    /// Kept but left out of the solve.
    #[serde(default, skip_serializing_if = "is_false")]
    pub suppressed: bool,
    /// Found by Find Bolts (mitcad#3355, [`super::bolt_finder`]): a fresh
    /// finding updates its section and size or drops it. One added by hand
    /// stays as it is.
    #[serde(default, skip_serializing_if = "is_false")]
    pub automatic: bool,
    /// The nominal size it was found with (a library fastener's, a
    /// modelled thread's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominal: Option<BoltNominal>,
    /// What the solve found on the design for it (the section, the
    /// connector's Young's modulus); not kept in the file.
    #[serde(skip)]
    pub resolved: Option<BoltResolution>,
}

/// What a bolt is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "bolt", rename_all = "snake_case")]
pub enum BoltSpec {
    /// A bolt body of the study; its pretension section a plane through
    /// `section.origin` across `section.direction` (along the shank),
    /// none: found on the body. `occurrence` names the placement of a body
    /// the study has in more than one (mitcad#3896,
    /// [`SimulationStudy::body_index`]); left out: its only one.
    Body {
        body: BodyUid,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        section: Option<AxisSpec>,
    },
    /// A bolt connector between two sets of faces (a hole's two ends: the
    /// holes' walls, over which a head and a nut are taken to press, or the
    /// faces under them), a bolt
    /// of `diameter` (mm, its stressed section's) and `material` (a material
    /// id; none: steel, [`STEEL_YOUNGS_MODULUS`]).
    Connector {
        ends: [Vec<FaceName>; 2],
        diameter: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        material: Option<String>,
    },
}

/// How a bolt is preloaded.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "preload", rename_all = "snake_case")]
pub enum PreloadSpec {
    /// Its tension after the preload (N).
    Force { force: f64 },
    /// The shortening across its section, or of a connector's free length
    /// (mm).
    Shortening { shortening: f64 },
}

/// Why a connector on a body the study has in more than one placement is
/// refused: its faces have one name in all of them, and one bar would run
/// from between the placements.
pub(crate) fn placed_more_than_once(bolt: &str, body: &str) -> String {
    format!(
        "bolt {bolt} names faces of body {body}, which the study has in more than one placement: a connector is one bolt, so model the bolts as bodies there"
    )
}

/// How many bolt diameters across the largest washer is (ISO 7093): flat
/// faces with a larger area at a connector's end are more than anything
/// under its head.
const WIDEST_WASHER: f64 = 3.0;

/// Whether flat faces of `area` (mm²) at a connector's end are larger than
/// what lies under the head of a bolt of `diameter`.
pub(crate) fn wider_than_a_head(area: f64, diameter: f64) -> bool {
    let across = WIDEST_WASHER * diameter;
    area > std::f64::consts::PI / 4.0 * across * across
}

/// The connectors, not suppressed, that press on the very same faces as
/// another one, in words: both would act at those faces' middle.
pub(crate) fn shared_ends(study: &SimulationStudy) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen: Vec<(BTreeSet<String>, &str)> = Vec::new();
    for bolt in study.bolts.iter().filter(|b| !b.suppressed) {
        let BoltSpec::Connector { ends, .. } = &bolt.kind else {
            continue;
        };
        let mine = ends.each_ref().map(|faces| {
            faces
                .iter()
                .map(ToString::to_string)
                .collect::<BTreeSet<_>>()
        });
        if let Some((_, other)) = seen.iter().find(|(faces, _)| mine.contains(faces)) {
            problems.push(format!(
                "bolts {other} and {} press on the same face, so both would act in its middle; pick each bolt's own hole's wall",
                bolt.name
            ));
        }
        seen.extend(mine.into_iter().map(|faces| (faces, bolt.name.as_str())));
    }
    problems
}

/// What the design gives a bolt for the solve.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoltResolution {
    /// A bolt body's section (given or found).
    pub section: Option<AxisSpec>,
    /// A connector's Young's modulus (MPa).
    pub youngs_modulus: Option<f64>,
    /// A connector's coefficient of thermal expansion per °C, when its
    /// material gives one (a thermal stress study needs it).
    pub expansion: Option<f64>,
}

impl StudyBolt {
    /// The faces it names (a connector's ends), for the study's checks.
    pub fn entities(&self) -> Entities {
        match &self.kind {
            BoltSpec::Body { .. } => Entities::default(),
            BoltSpec::Connector { ends, .. } => Entities {
                faces: ends.iter().flatten().cloned().collect(),
                ..Entities::default()
            },
        }
    }
}

/// Why the study's bolts cannot be kept, if they cannot: names given and
/// once each, a bolt body among the study's bodies, finite values, a
/// connector with faces at both ends and a positive diameter.
pub(super) fn check_bolts(study: &SimulationStudy) -> Result<(), String> {
    let name = &study.name;
    for (i, bolt) in study.bolts.iter().enumerate() {
        let label = &bolt.name;
        if label.trim().is_empty() {
            return Err(format!("{name}: a bolt needs a name"));
        }
        if study.bolts[..i].iter().any(|b| b.name == *label) {
            return Err(format!("{name}: bolt {label} is listed more than once"));
        }
        let in_words = |e: &str| Err(format!("{name}: bolt {label}: {e}"));
        match bolt.preload {
            PreloadSpec::Force { force } if !force.is_finite() => {
                return in_words("its preload is not finite");
            }
            PreloadSpec::Shortening { shortening } if !shortening.is_finite() => {
                return in_words("its shortening is not finite");
            }
            _ => {}
        }
        // A found bolt's size (mitcad#3355).
        if let Some(nominal) = &bolt.nominal {
            nominal
                .check()
                .map_err(|e| format!("{name}: bolt {label}: {e}"))?;
        }
        match &bolt.kind {
            BoltSpec::Body {
                body,
                occurrence,
                section,
            } => {
                if let Err(e) = study.body_index(*body, occurrence) {
                    return in_words(&e);
                }
                if let Some(section) = section {
                    section
                        .check()
                        .map_err(|e| format!("{name}: bolt {label}: {e}"))?;
                }
            }
            BoltSpec::Connector {
                ends,
                diameter,
                material,
            } => {
                if ends.iter().any(Vec::is_empty) {
                    return in_words("a connector needs faces at both ends");
                }
                if !(diameter.is_finite() && *diameter > 0.0) {
                    return in_words("its diameter must be positive");
                }
                if material.as_ref().is_some_and(|m| m.trim().is_empty()) {
                    return in_words("its material has no id");
                }
            }
        }
    }
    Ok(())
}

/// Whether the study is solved by the contact analysis (mitcad#3278): a
/// contact that opens and closes, or a bolt, not suppressed.
pub fn needs_contact_analysis(study: &SimulationStudy) -> bool {
    super::contacts::has_nonlinear_contacts(study) || study.bolts.iter().any(|b| !b.suppressed)
}

/// The contact analysis' settings of a study: its load steps (none: the
/// analysis' own choice).
pub fn contact_settings(study: &SimulationStudy) -> mitcad_fea::ContactSettings {
    mitcad_fea::ContactSettings {
        steps: study.solver.load_steps,
        ..mitcad_fea::ContactSettings::default()
    }
}

/// The solver's bolts of the study's bolts that are not suppressed, each
/// resolved (`resolved`, set by the document before the solve), a bolt
/// body by its index in the study's order; `faces` turns faces into the
/// mesh's tags (refusing in words a face no study body has).
pub fn solver_bolts(
    study: &SimulationStudy,
    faces: impl Fn(&str, &Entities) -> Result<Vec<u32>, String>,
) -> Result<Vec<mitcad_fea::Bolt>, String> {
    if let Some(problem) = shared_ends(study).into_iter().next() {
        return Err(problem);
    }
    let mut out = Vec::new();
    for bolt in study.bolts.iter().filter(|b| !b.suppressed) {
        let label = &bolt.name;
        let resolved = bolt.resolved.unwrap_or_default();
        let kind = match &bolt.kind {
            BoltSpec::Body {
                body,
                occurrence,
                section,
            } => {
                // The placement it is on (mitcad#3896).
                let index = study
                    .body_index(*body, occurrence)
                    .map_err(|e| format!("bolt {label}: {e}"))?;
                let section = section.or(resolved.section).ok_or_else(|| {
                    format!(
                        "bolt {label}: its body has no round shank to place the pretension section on; give the section"
                    )
                })?;
                mitcad_fea::BoltKind::Body {
                    body: index,
                    section: mitcad_fea::Axis {
                        origin: section.origin,
                        direction: section.direction,
                    },
                }
            }
            BoltSpec::Connector { ends, diameter, .. } => {
                let owner = format!("bolt {label}");
                let end = |names: &Vec<FaceName>| {
                    faces(
                        &owner,
                        &Entities {
                            faces: names.clone(),
                            ..Entities::default()
                        },
                    )
                };
                let youngs_modulus = resolved.youngs_modulus.ok_or_else(|| {
                    format!("bolt {label}: Young's modulus not given for its material")
                })?;
                mitcad_fea::BoltKind::Connector {
                    ends: [end(&ends[0])?, end(&ends[1])?],
                    area: std::f64::consts::PI * diameter * diameter / 4.0,
                    youngs_modulus,
                    expansion: resolved.expansion,
                }
            }
        };
        out.push(mitcad_fea::Bolt {
            name: label.clone(),
            kind,
            preload: match bolt.preload {
                PreloadSpec::Force { force } => mitcad_fea::Preload::Force(force),
                PreloadSpec::Shortening { shortening } => {
                    mitcad_fea::Preload::Shortening(shortening)
                }
            },
        });
    }
    Ok(out)
}

/// A study's results key with its bolts' resolutions (the sections found
/// and the connectors' moduli and expansions, which the study's own file
/// form does not hold): `base` when it has no bolts that are solved.
pub fn bolts_key(base: &str, study: &SimulationStudy) -> String {
    let bolts: Vec<&StudyBolt> = study.bolts.iter().filter(|b| !b.suppressed).collect();
    if bolts.is_empty() {
        return base.to_owned();
    }
    fn value(v: Option<f64>, fingerprint: &mut Fingerprint) {
        match v {
            Some(v) => fingerprint.u8(1).bytes(&v.to_bits().to_le_bytes()),
            None => fingerprint.u8(0),
        };
    }
    let mut fingerprint = Fingerprint::new("simulation bolts, finer under heads");
    fingerprint.str(base);
    fingerprint.u64(bolts.len() as u64);
    for bolt in bolts {
        fingerprint.str(&bolt.name);
        let resolved = bolt.resolved.unwrap_or_default();
        match resolved.section {
            Some(section) => {
                for v in section.origin.iter().chain(&section.direction) {
                    value(Some(*v), &mut fingerprint);
                }
            }
            None => value(None, &mut fingerprint),
        }
        value(resolved.youngs_modulus, &mut fingerprint);
        value(resolved.expansion, &mut fingerprint);
    }
    format!("{:032x}", fingerprint.finish())
}

#[cfg(test)]
#[path = "bolt_tests.rs"]
mod tests;
