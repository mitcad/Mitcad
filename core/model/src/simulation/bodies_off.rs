// SPDX-License-Identifier: MIT
//! What a study keeps of a body that is taken off it (mitcad#7014): the
//! settings that name the body itself go with it, as the study would refuse
//! them without it, and so does a contact of the body with itself. A support, a
//! load, a contact or a mesh size on a face, an edge or a vertex stays: it follows the design by its names, and the study's
//! check says what it no longer finds.

use serde::Serialize;

use super::bolts::BoltSpec;
use super::structural::Idealisation;
use super::{SimulationStudy, StudyBody};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, OccurrenceUid};

/// A setting a study has for one of its bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BodySetting {
    /// The study's own material for it.
    Material,
    /// A local mesh size on the whole body.
    MeshSize,
    /// That it yields, in a nonlinear study.
    Plastic,
    /// What it does past its elastic limit, in a drop study.
    DropLaw,
    Beam,
    Shell,
    /// A heat generation, a convection or a radiation of the whole body.
    ThermalCondition,
    /// That a topology study keeps it whole.
    KeptBody,
    /// A contact of the body with itself.
    Contact,
    Bolt,
    /// A surface, a control surface or the fuselage of an aircraft.
    AircraftPart,
    /// Its heat or the temperature it is held at, in a cooling study.
    Heat,
    /// Its own emissivity, in a cooling study.
    Emissivity,
    /// That it is damping material, in a loudspeaker study.
    Damping,
}

/// A setting that goes with its body.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingOff {
    /// The body; with the placement the setting names, if it names one.
    pub body: StudyBody,
    pub setting: BodySetting,
    /// The condition's, contact's, bolt's or surface's name.
    pub name: Option<String>,
}

/// The study's bodies before and after an edit.
struct Edit<'a> {
    before: &'a [StudyBody],
    now: &'a [StudyBody],
    /// A study body's placement as the document resolves it.
    path: &'a dyn Fn(&StudyBody) -> Vec<OccurrenceUid>,
}

impl Edit<'_> {
    /// Whether the study had the body and has it in no placement any more.
    fn gone(&self, body: BodyUid) -> bool {
        let has = |bodies: &[StudyBody]| bodies.iter().any(|b| b.body == body);
        has(self.before) && !has(self.now)
    }

    /// Whether the study had the body in the placement a setting names (none:
    /// in any) and has it there no more.
    fn placement_gone(&self, body: &StudyBody) -> bool {
        let has = |bodies: &[StudyBody]| {
            bodies.iter().any(|b| {
                b.body == body.body
                    && (body.occurrence.is_empty() || (self.path)(b) == body.occurrence.0)
            })
        };
        self.gone(body.body) || has(self.before) && !has(self.now)
    }
}

/// Takes the settings of the bodies that `study` had among `before` and has
/// no more off it, and says which ones went. `path` gives a study body's
/// placement as the document resolves it (its own path, else its component's
/// first placement).
pub fn take_settings_off(
    study: &mut SimulationStudy,
    before: &[StudyBody],
    path: &dyn Fn(&StudyBody) -> Vec<OccurrenceUid>,
) -> Vec<SettingOff> {
    let now = study.bodies.clone();
    let edit = Edit {
        before,
        now: &now,
        path,
    };
    let mut off: Vec<SettingOff> = Vec::new();
    // One row for each body and setting, however many sizes it had.
    let mut went = |body: StudyBody, setting: BodySetting, name: Option<&str>| {
        let row = SettingOff {
            body,
            setting,
            name: name.map(str::to_owned),
        };
        if !off.contains(&row) {
            off.push(row);
        }
    };
    let anywhere = |body: BodyUid| StudyBody {
        body,
        occurrence: OccurrencePath::default(),
    };

    study.materials.retain(|material| {
        let gone = edit.gone(material.body);
        if gone {
            went(anywhere(material.body), BodySetting::Material, None);
        }
        !gone
    });
    study.mesh.local.retain_mut(|local| {
        let had = local.bodies.len();
        local.bodies.retain(|body| {
            let gone = edit.gone(*body);
            if gone {
                went(anywhere(*body), BodySetting::MeshSize, None);
            }
            !gone
        });
        // One left on nothing goes whole.
        local.bodies.len() == had || !(local.bodies.is_empty() && local.at.is_empty())
    });
    study.nonlinear.plastic.retain(|plastic| {
        let gone = edit.gone(plastic.body);
        if gone {
            went(anywhere(plastic.body), BodySetting::Plastic, None);
        }
        !gone
    });
    study.drop.bodies.retain(|law| {
        let gone = edit.gone(law.body);
        if gone {
            went(anywhere(law.body), BodySetting::DropLaw, None);
        }
        !gone
    });
    study.idealisations.retain(|idealisation| {
        let gone = edit.gone(idealisation.body);
        if gone {
            let setting = match idealisation.kind {
                Idealisation::Beam { .. } => BodySetting::Beam,
                Idealisation::Shell { .. } => BodySetting::Shell,
            };
            went(anywhere(idealisation.body), setting, None);
        }
        !gone
    });
    study.thermal.retain_mut(|condition| {
        let had = condition.bodies.len();
        let name = condition.name.as_str();
        condition.bodies.retain(|body| {
            let gone = edit.gone(*body);
            if gone {
                went(anywhere(*body), BodySetting::ThermalCondition, Some(name));
            }
            !gone
        });
        // A heat generation that named only bodies taken off would heat
        // every body: it goes whole.
        condition.bodies.len() == had || !(condition.bodies.is_empty() && condition.at.is_empty())
    });
    study.topology.keep_bodies.retain(|kept| {
        let gone = edit.placement_gone(kept);
        if gone {
            went(kept.clone(), BodySetting::KeptBody, None);
        }
        !gone
    });
    // A contact of a body with itself (mitcad#8099) is nothing without it.
    study.contacts.retain(|contact| {
        let Some(body) = contact.itself.filter(|body| edit.gone(*body)) else {
            return true;
        };
        went(anywhere(body), BodySetting::Contact, Some(&contact.name));
        false
    });
    study.bolts.retain(|bolt| {
        let BoltSpec::Body {
            body, occurrence, ..
        } = &bolt.kind
        else {
            return true;
        };
        let placed = StudyBody {
            body: *body,
            occurrence: occurrence.clone(),
        };
        let gone = edit.placement_gone(&placed);
        if gone {
            went(placed, BodySetting::Bolt, Some(&bolt.name));
        }
        !gone
    });
    // A heat's placement is the one the study's bodies name, as the study's
    // own check and the solver read it.
    study.cooling.heat.retain(|heat| {
        let has = |bodies: &[StudyBody]| bodies.iter().any(|body| heat.is_of(body));
        let gone = has(before) && !has(&now);
        if gone {
            let placed = StudyBody {
                body: heat.body,
                occurrence: heat.occurrence.clone(),
            };
            went(placed, BodySetting::Heat, None);
        }
        !gone
    });
    study.cooling.emissivities.retain(|own| {
        let gone = edit.gone(own.body);
        if gone {
            went(anywhere(own.body), BodySetting::Emissivity, None);
        }
        !gone
    });
    study.loudspeaker.damping.retain(|own| {
        let gone = edit.placement_gone(&own.body);
        if gone {
            went(own.body.clone(), BodySetting::Damping, None);
        }
        !gone
    });
    // An aircraft's surface without a body stays with its other values (the
    // check says that it has none); a control surface that was read off its
    // bodies alone is nothing without them.
    let aircraft = &mut study.aerodynamics;
    let mut members = |bodies: &mut Vec<StudyBody>, name: Option<&str>| {
        bodies.retain(|body| {
            let gone = edit.placement_gone(body);
            if gone {
                went(body.clone(), BodySetting::AircraftPart, name);
            }
            !gone
        });
    };
    for surface in &mut aircraft.surfaces {
        members(&mut surface.bodies, Some(&surface.name));
    }
    aircraft.controls.retain_mut(|control| {
        let had = control.bodies.len();
        members(&mut control.bodies, Some(&control.name));
        let given = [control.from, control.to, control.hinge];
        control.bodies.len() == had
            || !control.bodies.is_empty()
            || given.iter().all(Option::is_some)
    });
    members(&mut aircraft.fuselage, None);
    off
}
