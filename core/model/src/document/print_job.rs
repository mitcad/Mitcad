// SPDX-License-Identifier: MIT
//! What a print job prints with, before Send (mitcad#2008, mitcad#6372):
//! the settings of each placement sent, as the 3MF export reads them, so
//! that the `print_job` query says the delivery the export makes.
//!
//! The placements are the export's: a body's occurrences picked, else the
//! shown ones, else all of them; or what the design's print plates print,
//! each body with its plate's own values. The job's material choices go
//! over the design's.
//!
//! A schedule of filament changes and pauses makes a print project too
//! (mitcad#1596). Whether each of its events lies inside the print is known
//! only once the meshes are made, so a schedule counts here as soon as its
//! plate prints with one filament, as the export asks: one whose every
//! event is left out is announced as a project and sent as geometry.

use std::collections::BTreeMap;

use super::{Document, EffectivePrint, PrintTarget};
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::print_plates::PrintPlate;

/// What a print job sends.
#[derive(Debug, Clone, Copy)]
pub enum JobContent<'a> {
    /// These bodies, each at the occurrences picked for it (none listed:
    /// at those the design shows).
    Bodies {
        bodies: &'a [BodyUid],
        occurrences: &'a BTreeMap<BodyUid, Vec<Vec<OccurrenceUid>>>,
    },
    /// What the design's print plates print.
    Plates,
}

/// What a print job prints with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JobPrint {
    /// The settings of each placement sent, in order.
    pub settings: Vec<EffectivePrint>,
    /// Whether filament changes or pauses at print heights go with it.
    pub changes: bool,
}

impl<K: Kernel> Document<K> {
    /// What a print job of `content` prints with; `materials` are the
    /// job's choices per body (none for a body not listed: the design's).
    pub fn job_settings(
        &self,
        content: JobContent<'_>,
        materials: &BTreeMap<BodyUid, Option<String>>,
    ) -> JobPrint {
        let instances = self.instances();
        let mut out = JobPrint::default();
        match content {
            JobContent::Bodies {
                bodies,
                occurrences,
            } => {
                let mut placements = Vec::new();
                for &body in bodies {
                    let picked = occurrences.get(&body).filter(|p| !p.is_empty());
                    let mine: Vec<_> = instances.iter().filter(|i| i.body == body).collect();
                    let any_shown = mine.iter().any(|i| i.visible);
                    let paths: Vec<_> = mine
                        .iter()
                        .filter(|i| match picked {
                            Some(paths) => paths.contains(&i.path),
                            None => i.visible || !any_shown,
                        })
                        .map(|i| (body, Some(i.path.clone())))
                        .collect();
                    if paths.is_empty() {
                        placements.push((body, None));
                    } else {
                        placements.extend(paths);
                    }
                }
                self.add_job_settings(&placements, None, materials, &mut out);
            }
            JobContent::Plates => {
                for (index, plate) in self.state.print_plates.iter().enumerate() {
                    let (_, placements) = self.plate_prints(index, &instances);
                    self.add_job_settings(&placements, Some(plate), materials, &mut out);
                }
            }
        }
        out
    }

    /// Adds what one plate's `placements` print with (`plate` none: an
    /// export of bodies, each with its own plate's values).
    fn add_job_settings(
        &self,
        placements: &[(BodyUid, Option<Vec<OccurrenceUid>>)],
        plate: Option<&PrintPlate>,
        materials: &BTreeMap<BodyUid, Option<String>>,
        out: &mut JobPrint,
    ) {
        let settings: Vec<EffectivePrint> = placements
            .iter()
            .map(|(body, path)| {
                let target = PrintTarget::Body(*body, path.clone());
                let base = match plate {
                    Some(_) => self.effective_print_on(&target, plate),
                    None => self.effective_print(&target),
                };
                match materials.get(body) {
                    Some(choice) => self.job_print(base, *body, choice.as_deref()),
                    None => base,
                }
            })
            .collect();
        // The export writes a schedule only where one filament prints
        // (`layer_events`).
        if let Some(first) = settings.first()
            && settings
                .iter()
                .all(|s| s.material == first.material && s.appearance == first.appearance)
            && !self.plate_schedule(plate.map(|p| p.id.as_str())).is_empty()
        {
            out.changes = true;
        }
        out.settings.extend(settings);
    }
}
