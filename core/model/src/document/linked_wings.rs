// SPDX-License-Identifier: MIT
//! The Wings the surfaces of aerodynamics studies are linked to
//! (mitcad#7785; the shape in `crate::simulation::linked_wing`).
//!
//! A link names a Wing or a Wing Structure, never its bodies: which bodies
//! it is now is asked of the last evaluation, so that a structure with
//! another number of ribs is counted whole, and each of its parts once. The
//! wing that a structure uses only as its reference is not counted.

use std::borrow::Cow;
use std::sync::Arc;

use mitcad_wing::Wing;

use super::{Document, ModelError};
use crate::features::wing_structure::parts::StructureSides;
use crate::features::wing_structure::source::{NO_WING, Site, Source};
use crate::features::wing_structure::{WingStructureDef, fit, ids};
use crate::features::{FeatureDef, OccurrencePath, WingDef, WingSymmetry};
use crate::fingerprint::Fingerprint;
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::simulation::aerodynamics::StudyWing;
use crate::simulation::linked_wing::{LinkedControl, LinkedHalf, LinkedWing};
use crate::simulation::{SimulationStudy, StudyBody};

/// The definitions a link leads to.
struct Link<'a> {
    wing_uid: FeatureUid,
    wing: &'a WingDef,
    structure: Option<(FeatureUid, &'a WingStructureDef)>,
}

impl Link<'_> {
    /// Of how many halves of the wing the design has bodies.
    fn modelled(&self) -> usize {
        let one = self.structure.is_some_and(|(_, structure)| {
            matches!(
                structure.sides,
                Some(StructureSides::First | StructureSides::Mirrored)
            )
        });
        if self.wing.symmetry == WingSymmetry::Both && !one {
            2
        } else {
            1
        }
    }
}

impl<K: Kernel> Document<K> {
    fn link_of(&self, link: &StudyWing) -> Result<Link<'_>, String> {
        let gone = || "the wing it is linked to is gone".to_owned();
        let entry = self.feature(link.feature).ok_or_else(gone)?;
        match &entry.def {
            FeatureDef::Wing(wing) => Ok(Link {
                wing_uid: link.feature,
                wing,
                structure: None,
            }),
            FeatureDef::WingStructure(structure) => {
                let source = self.feature(structure.source).ok_or_else(gone)?;
                let FeatureDef::Wing(wing) = &source.def else {
                    return Err(gone());
                };
                Ok(Link {
                    wing_uid: structure.source,
                    wing,
                    structure: Some((link.feature, structure)),
                })
            }
            _ => Err("what it is linked to is no wing".to_owned()),
        }
    }

    /// Where the component of a linked wing is placed.
    fn link_path(&self, link: &StudyWing) -> Vec<OccurrenceUid> {
        if !link.occurrence.is_empty() {
            return link.occurrence.0.clone();
        }
        self.feature(link.feature)
            .and_then(|entry| self.assembly().paths_to(entry.component).into_iter().next())
            .unwrap_or_default()
    }

    /// The bodies that count as the linked wing: of a structure its parts,
    /// and the wing's own where the design keeps them as bodies.
    fn link_bodies(&self, link: &StudyWing) -> Vec<StudyBody> {
        let Ok(found) = self.link_of(link) else {
            return Vec::new();
        };
        let mut bodies = Vec::new();
        if let Some((uid, _)) = found.structure
            && let Some(record) = self.wing_structure_record(uid)
        {
            bodies.extend(record.parts.iter().map(|part| part.body));
        }
        let own = self.result.bodies.keys().copied();
        bodies.extend(own.filter(|b| b.feature == found.wing_uid && !self.is_reference_body(*b)));
        bodies
            .into_iter()
            .filter(|body| self.body_shape(*body).is_some())
            .map(|body| {
                // A part that is a component of its own lies farther in.
                let occurrence = if link.occurrence.is_empty() {
                    OccurrencePath::default()
                } else {
                    let within = self.body_component(body).and_then(|component| {
                        let paths = self.assembly().paths_to(component);
                        paths
                            .into_iter()
                            .find(|p| p.starts_with(&link.occurrence.0))
                    });
                    within.map_or_else(|| link.occurrence.clone(), OccurrencePath)
                };
                StudyBody { body, occurrence }
            })
            .collect()
    }

    /// An aerodynamics study with the bodies its linked wings are now: they
    /// join the study and their surfaces, those that are gone since leave
    /// them. A study without a link is itself.
    pub fn with_linked_wings<'a>(&self, study: &'a SimulationStudy) -> Cow<'a, SimulationStudy> {
        if !study.aerodynamics.is_linked() {
            return Cow::Borrowed(study);
        }
        let mut study = study.clone();
        for k in 0..study.aerodynamics.surfaces.len() {
            let Some(link) = study.aerodynamics.surfaces[k].wing.clone() else {
                continue;
            };
            let there = |body: &StudyBody| {
                body.body.feature != link.feature || self.body_shape(body.body).is_some()
            };
            study.bodies.retain(there);
            let values = &mut study.aerodynamics;
            values.fuselage.retain(there);
            for surface in &mut values.surfaces {
                surface.bodies.retain(there);
            }
            for control in &mut values.controls {
                control.bodies.retain(there);
            }
            if self.link_of(&link).is_ok_and(|found| found.modelled() > 1) {
                study.aerodynamics.surfaces[k].mirror = false;
            }
            for body in self.link_bodies(&link) {
                let known = study.body_index(body.body, &body.occurrence).ok();
                // One that is another part of the aircraft stays that.
                let taken = known.is_some_and(|i| {
                    study.aerodynamics.surface_of_bodies(&study)[i].is_some()
                        || study.aerodynamics.is_fuselage(&study)[i]
                });
                if taken {
                    continue;
                }
                let named = match known {
                    Some(i) => study.bodies[i].clone(),
                    None => {
                        study.bodies.push(body.clone());
                        body
                    }
                };
                study.aerodynamics.surfaces[k].bodies.push(named);
            }
        }
        Cow::Owned(study)
    }

    /// What keeps the linked wings from being read, in words.
    pub(super) fn link_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let surfaces = study.aerodynamics.surfaces.iter();
        surfaces
            .filter_map(|surface| {
                let link = surface.wing.as_ref()?;
                let why = self.link_problem(link)?;
                Some(format!("{}: {why}", surface.name))
            })
            .collect()
    }

    fn link_problem(&self, link: &StudyWing) -> Option<String> {
        let found = match self.link_of(link) {
            Ok(found) => found,
            Err(why) => return Some(why),
        };
        let component = self.feature(link.feature).map(|entry| entry.component);
        if !link.occurrence.is_empty()
            && path_component(self.assembly(), ComponentUid::ROOT, &link.occurrence.0).ok()
                != component
        {
            return Some("the placement of the wing it is linked to is gone".to_owned());
        }
        let evaluated = |uid: FeatureUid| {
            self.feature_result(uid)
                .is_some_and(|result| result.status.is_ok() && result.output.is_some())
        };
        let structure = found.structure.map(|(uid, _)| uid);
        if !evaluated(found.wing_uid) || structure.is_some_and(|uid| !evaluated(uid)) {
            return Some("the wing it is linked to has no result".to_owned());
        }
        None
    }

    /// Why a surface cannot be linked to a feature, if it cannot.
    pub fn check_linked_wing(&self, link: &StudyWing) -> Result<(), String> {
        self.link_of(link).map(|_| ())
    }

    /// A key of a study's bodies that follows its linked wings too: the
    /// versions of their results and where they lie. Without a link it
    /// stays as it is.
    pub(super) fn key_with_links(&self, study: &SimulationStudy, bodies: String) -> String {
        if !study.aerodynamics.is_linked() {
            return bodies;
        }
        let mut key = Fingerprint::new("linked-wings-v1");
        key.str(&bodies);
        for link in study.aerodynamics.surfaces.iter().map(|s| s.wing.as_ref()) {
            key.option(link, |key, link| {
                let found = self.link_of(link).ok();
                let uids = found.map(|found| {
                    let structure = found.structure.map(|(uid, _)| uid);
                    [Some(found.wing_uid), structure]
                });
                for uid in uids.into_iter().flatten().flatten() {
                    let output = self.feature_result(uid).and_then(|r| r.output.as_ref());
                    key.option(output.map(|o| o.version), |key, version| {
                        key.u128(version);
                    });
                }
                let place = self.path_transform(&self.link_path(link));
                for value in place.linear.iter().flatten().chain(&place.translation) {
                    key.f64(*value);
                }
            });
        }
        format!("{:032x}", key.finish())
    }

    /// What to do about a surface that is read off a wing structure's parts,
    /// whose cuts are no airfoil sections.
    pub(super) fn structure_hint(&self, study: &SimulationStudy) -> Option<String> {
        let surface = study.aerodynamics.surfaces.iter().find(|surface| {
            surface.wing.is_none()
                && surface
                    .bodies
                    .iter()
                    .any(|b| self.structure_part(b.body).is_some())
        })?;
        Some(format!(
            "{} has the parts of a wing structure: link it to the Wing Structure, and it flies with the wing's outer shape",
            surface.name
        ))
    }

    /// The evaluated wings of a study's surfaces, in their order; None for
    /// one read off its bodies. `typed`: the study as the user has it.
    pub(super) fn linked_wings(
        &self,
        typed: &SimulationStudy,
    ) -> Result<Vec<Option<LinkedWing>>, ModelError> {
        let surfaces = typed.aerodynamics.surfaces.iter();
        surfaces
            .map(|surface| {
                let Some(link) = &surface.wing else {
                    return Ok(None);
                };
                self.linked_wing(link, surface.mirror)
                    .map(Some)
                    .map_err(|why| super::invalid(format!("{}: {why}", surface.name)))
            })
            .collect()
    }

    fn wing_value(&self, id: &ParamId) -> Result<f64, String> {
        self.parameters()
            .value(*id)
            .ok_or_else(|| "a value of the wing is missing".to_owned())
    }

    /// The outer shape of the Wing `uid` by its values.
    pub fn evaluated_wing(&self, uid: FeatureUid) -> Result<Arc<Wing>, String> {
        let Some(FeatureDef::Wing(def)) = self.feature(uid).map(|entry| &entry.def) else {
            return Err(NO_WING.to_owned());
        };
        let values = def.map_params(&mut |_, id| self.wing_value(id))?;
        fit::evaluated(&values.spec()?)
    }

    fn linked_wing(&self, link: &StudyWing, mirror: bool) -> Result<LinkedWing, String> {
        let found = self.link_of(link)?;
        let frame = self
            .feature_result(found.wing_uid)
            .and_then(|result| result.output.as_ref()?.extras.wing_frame)
            .ok_or("the wing it is linked to has no result")?;
        let wing = found.wing.map_params(&mut |_, id| self.wing_value(id))?;
        let mut source = Source::new(&wing, frame, None)?;
        // A wingtip along guide curves or with a drawn profile is in no value.
        if let Some(geometry) = self.tip_geometry(&wing, &frame)? {
            source.spec = wing.spec_with(Some(&geometry))?;
        }
        let placed = self.path_transform(&self.link_path(link));
        let half = |site: &Site| {
            let axis = |v| placed.apply_vector(site.vector(v));
            LinkedHalf {
                origin: placed.apply_point(site.point([0.0; 3])),
                x: axis([1.0, 0.0, 0.0]),
                y: axis([0.0, 1.0, 0.0]),
                z: axis([0.0, 0.0, 1.0]),
            }
        };
        let controls = match found.structure {
            Some((_, def)) if link.controls && !def.controls.is_empty() => {
                let values = def.map_params(&mut |_, id| self.wing_value(id))?;
                self.linked_controls(&values)?
            }
            _ => Vec::new(),
        };
        let modelled = found.modelled();
        Ok(LinkedWing {
            wing: fit::evaluated(&source.spec)?,
            halves: source.sites().iter().map(half).collect(),
            modelled,
            mirror_unused: mirror && modelled > 1,
            uncounted: self.link_bodies(link).is_empty(),
            controls,
        })
    }

    /// The control surfaces of a structure, each with a name of its own.
    fn linked_controls(
        &self,
        values: &WingStructureDef<f64>,
    ) -> Result<Vec<LinkedControl>, String> {
        let fitted = self
            .wing_structure_fit(values)
            .map_err(|refusal| refusal.message)?;
        // Both halves have the same ones.
        let own = fitted.structure.halves.into_iter().next();
        let bodies = own.map(|half| half.parts.controls).unwrap_or_default();
        let mut found: Vec<LinkedControl> = Vec::with_capacity(bodies.len());
        for body in bodies {
            let number = body.spec.number;
            let def = values
                .controls
                .iter()
                .find(|def| ids::part_number(&def.id, 'c') == Ok(number));
            let mut name = def.map_or("Control", ids::control_name).to_owned();
            if found.iter().any(|other| other.name == name) {
                name = format!("{name} {number}");
            }
            found.push(LinkedControl {
                name,
                kind: body.spec.kind,
                span: body.control.span,
                hinge: body.spec.hinge,
                neutral: body.spec.neutral,
            });
        }
        Ok(found)
    }
}
