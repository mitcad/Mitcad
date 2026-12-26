// SPDX-License-Identifier: MIT
//! Nozzle assignments in the design (mitcad#6676,
//! [`crate::print_nozzles`]): each print plate's own, or those of the one
//! build of a design without plates; which of them an export of bodies
//! takes, and what the `print_plates` query says of them.
//!
//! The first plate added to a design takes over the build's assignments,
//! and the last one deleted gives its own back, so that a design has the
//! build's or its plates', never both. Every change is one undo step that
//! recomputes nothing.

use serde_json::{Value, json};

use super::print_settings::hex_color;
use super::{DocState, Document, EffectivePrint, ModelError, PrintTarget, invalid};
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::print_nozzles::{self, NozzleAssignment, PlateNozzles, assignment_of};
use crate::print_plates::PrintPlate;

impl DocState {
    /// The assignments of a plate (its id), or of the build of a design
    /// without plates; empty without any.
    pub(crate) fn nozzles_of(&self, plate: Option<&str>) -> &[NozzleAssignment] {
        self.nozzle_assignments
            .iter()
            .find(|n| n.plate.as_deref() == plate)
            .map_or(&[][..], |n| n.filaments.as_slice())
    }

    /// Sets the assignments of a plate or of the build; an empty list takes
    /// them away.
    pub(crate) fn put_nozzles(&mut self, plate: Option<String>, filaments: Vec<NozzleAssignment>) {
        let at = self
            .nozzle_assignments
            .iter()
            .position(|n| n.plate == plate);
        match (at, filaments.is_empty()) {
            (Some(i), true) => {
                self.nozzle_assignments.remove(i);
            }
            (Some(i), false) => self.nozzle_assignments[i].filaments = filaments,
            (None, true) => {}
            (None, false) => self
                .nozzle_assignments
                .push(PlateNozzles { plate, filaments }),
        }
    }

    /// Takes away the assignments of a material the design no longer has,
    /// as its purge volumes ([`DocState::drop_purge_overrides_of`]): a
    /// built-in material of that id is still there and keeps them.
    pub(crate) fn drop_nozzles_of_material(&mut self, id: &str) {
        if crate::material::built_in_material(id).is_none() {
            for own in &mut self.nozzle_assignments {
                own.filaments.retain(|a| a.material != id);
            }
            self.nozzle_assignments.retain(|n| !n.filaments.is_empty());
        }
    }

    /// The assignments of a material merged into another go to that one,
    /// which keeps its own where both have one.
    #[doc(hidden)]
    pub fn move_nozzles_of_material(&mut self, from: &str, to: &str) {
        for own in &mut self.nozzle_assignments {
            let mut next: Vec<NozzleAssignment> = Vec::with_capacity(own.filaments.len());
            for mut a in std::mem::take(&mut own.filaments) {
                let moved = a.material == from;
                if moved {
                    a.material = to.to_owned();
                }
                match next
                    .iter()
                    .position(|o| o.material == a.material && o.appearance == a.appearance)
                {
                    Some(i) if !moved => next[i] = a,
                    Some(_) => {}
                    None => next.push(a),
                }
            }
            own.filaments = next;
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The nozzle assignments of a plate (its id), or of the build of a
    /// design without plates; empty without any.
    pub fn nozzle_assignments(&self, plate: Option<&str>) -> &[NozzleAssignment] {
        self.state.nozzles_of(plate)
    }

    /// Assignments given by a command: each material by its id or its name,
    /// each appearance one of the design's, and all of them valid.
    pub(crate) fn given_nozzles(
        &self,
        given: &[NozzleAssignment],
    ) -> Result<Vec<NozzleAssignment>, ModelError> {
        let mut out = Vec::with_capacity(given.len());
        for a in given {
            let named = a.material.trim();
            let material = match self.material(named) {
                Some(m) => m.id.clone(),
                None => self
                    .state
                    .materials
                    .iter()
                    .find(|m| m.name.trim().eq_ignore_ascii_case(named))
                    .map(|m| m.id.clone())
                    .ok_or_else(|| invalid(format!("unknown material {named}")))?,
            };
            if let Some(look) = &a.appearance
                && self.appearance(look).is_none()
            {
                return Err(invalid(format!("unknown appearance {look}")));
            }
            out.push(NozzleAssignment {
                material,
                ..a.clone()
            });
        }
        print_nozzles::check(&out).map_err(invalid)?;
        Ok(out)
    }

    /// Sets the nozzle assignments of the build of a design without print
    /// plates; an empty list takes them away (the slicer's project settings
    /// decide again). One undo step, unless nothing changes.
    pub fn set_build_nozzles(&mut self, given: &[NozzleAssignment]) -> Result<(), ModelError> {
        if !self.state.print_plates.is_empty() {
            return Err(invalid(
                "the design has print plates: give the plate the nozzle assignments are for",
            ));
        }
        let next = self.given_nozzles(given)?;
        if next == self.state.nozzles_of(None) {
            return Ok(());
        }
        let label = if next.is_empty() {
            "Clear Nozzle Assignments"
        } else {
            "Set Nozzle Assignments"
        };
        self.apply_with(move |state| {
            state.put_nozzles(None, next);
            Ok((label.to_owned(), (), false))
        })
    }

    /// The assignments an export of bodies without its plates takes: the
    /// build's, or in a design with plates those of the plates the
    /// placements print on when they all have the same; None when the
    /// plates differ, so that no one plate's can be the build's.
    pub(crate) fn build_nozzles(
        &self,
        placed: &[(BodyUid, Option<Vec<OccurrenceUid>>)],
    ) -> Option<&[NozzleAssignment]> {
        if self.state.nozzle_assignments.is_empty() {
            return Some(&[]);
        }
        if self.state.print_plates.is_empty() {
            return Some(self.state.nozzles_of(None));
        }
        let mut found: Option<&[NozzleAssignment]> = None;
        for (body, path) in placed {
            let Some(plate) = self
                .plate_of_body(*body, path.as_deref())
                .and_then(|i| self.state.print_plates.get(i))
            else {
                continue;
            };
            let own = self.state.nozzles_of(Some(&plate.id));
            match found {
                Some(other) if other != own => return None,
                _ => found = Some(own),
            }
        }
        Some(found.unwrap_or(&[]))
    }

    /// The nozzles of the design's printer, as its kept block lists them (a
    /// diameter for each); 1 when it does not say.
    pub(crate) fn printer_nozzles(&self) -> usize {
        let root = PrintTarget::Component(crate::ids::ComponentUid::ROOT);
        self.effective_print(&root)
            .raw
            .values()
            .filter_map(|block| Some(block.get("nozzle_diameter")?.as_array()?.len()))
            .max()
            .unwrap_or(1)
            .max(1)
    }

    /// Assignments as the `print_plates` query lists them: the assignment
    /// and its material's name.
    pub(crate) fn nozzles_json(&self, assignments: &[NozzleAssignment]) -> Value {
        assignments
            .iter()
            .map(|a| {
                let mut out = json!(a);
                out["volume"] = json!(a.volume);
                out["name"] = json!(self.material(&a.material).map(|m| m.name.clone()));
                out
            })
            .collect()
    }

    /// The filaments a plate's placements print with (`plate` none: the
    /// build of a design without plates), in the order of first use, each
    /// with its nozzle when it has one; then the assigned filaments nothing
    /// there prints with. `assignment` is what an assignment of the row
    /// names: its material, and its appearance when it has one of its own
    /// or the material prints there in several.
    pub(crate) fn nozzle_filaments_json(
        &self,
        plate: Option<&PrintPlate>,
        placed: &[(BodyUid, Option<Vec<OccurrenceUid>>)],
    ) -> Value {
        let own = self.state.nozzles_of(plate.map(|p| p.id.as_str()));
        let mut printed: Vec<EffectivePrint> = Vec::new();
        for (body, path) in placed {
            let settings = self.effective_print_on(&PrintTarget::Body(*body, path.clone()), plate);
            if !printed
                .iter()
                .any(|s| s.material == settings.material && s.appearance == settings.appearance)
            {
                printed.push(settings);
            }
        }
        let look_name = |look: Option<&str>| {
            look.and_then(|a| self.appearance(a))
                .map(|a| a.name.clone())
        };
        let mut used: Vec<&NozzleAssignment> = Vec::new();
        let mut rows: Vec<Value> = Vec::new();
        for settings in &printed {
            let look = settings.appearance.as_deref();
            let found = assignment_of(own, &settings.material, look);
            used.extend(found);
            let several = printed
                .iter()
                .filter(|s| s.material == settings.material)
                .count()
                > 1;
            let by_look = several || found.is_some_and(|a| a.appearance.is_some());
            let mut assignment = json!({"material": settings.material});
            if let Some(look) = look.filter(|_| by_look) {
                assignment["appearance"] = json!(look);
            }
            let name = match look_name(look) {
                Some(look) if several => format!("{} ({look})", settings.material_name),
                _ => settings.material_name.clone(),
            };
            let color = settings
                .filament
                .get("filament_colour")
                .and_then(|(v, _)| v.as_str())
                .and_then(crate::print_files::hex_rgb)
                .map(hex_color);
            rows.push(json!({
                "assignment": assignment,
                "name": name,
                "color": color,
                "nozzle": found.map(|a| a.nozzle),
                "volume": found.map(|a| a.volume),
                "printed": true,
            }));
        }
        for a in own {
            if used.contains(&a) {
                continue;
            }
            let mut assignment = json!({"material": a.material});
            if let Some(look) = &a.appearance {
                assignment["appearance"] = json!(look);
            }
            let material = self.material(&a.material);
            let name = material.map_or_else(|| a.material.clone(), |m| m.name.clone());
            let name = match look_name(a.appearance.as_deref()) {
                Some(look) => format!("{name} ({look})"),
                None => name,
            };
            rows.push(json!({
                "assignment": assignment,
                "name": name,
                "color": self
                    .filament_color(&a.material, a.appearance.as_deref())
                    .map(hex_color),
                "nozzle": a.nozzle,
                "volume": a.volume,
                "printed": false,
            }));
        }
        json!(rows)
    }
}
