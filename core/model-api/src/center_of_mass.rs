// SPDX-License-Identifier: MIT
//! The Center of Mass marker (mitcad#1094; reference/construction-measure.md "Center of Mass"):
//! the `center_of_mass` query, the center of mass of the design's bodies
//! as they are placed. A body counts once per occurrence that places it,
//! at the occurrence's place in the design and with the material it has
//! there (its own, else the nearest component default up the occurrence
//! path, else the root's), so that moving a component or changing a
//! material moves the marker. A body without a material anywhere has no
//! mass and is left out (mitcad#1817: never steel unasked); the answer
//! says how many were. Over bodies that all have a material it is the
//! `properties` query's total over every body (mitcad#1110: both walk the
//! bodies' placements the same way, `physical_extent.rs`). Mass overrides
//! (mitcad#5822) count as there: a body's own, a component's or an
//! occurrence's once for the bodies it covers, also without a material. The
//! marker itself is display state (`document/display.rs`).

use serde_json::{Value, json};

use super::ApiError;
use super::physical_extent::{
    Counted, PhysicalExtentOps, PlacedProperties, measure_ahead, resolve_masses,
};
use super::wing_structures::WingStructuresOps;
use mitcad_model::analysis;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, MaterialSource};

/// The document's methods of this module, as an extension trait
/// (mitcad#777).
pub(super) trait CenterOfMassOps<K: Kernel> {
    /// The `center_of_mass` query: `center_of_mass` (mm, in the design's
    /// coordinates; null without bodies of a material), `mass` (kg),
    /// `volume` (mm³), `bodies` (the bodies counted, one per placement) and
    /// `without_material` (how many placements of bodies without a
    /// material were left out); `marker`: the marker's state,
    /// `{"visible": bool}`, or null when the design has none.
    fn center_of_mass_json(&self) -> Result<Value, ApiError>;
}

impl<K: Kernel> CenterOfMassOps<K> for Document<K> {
    fn center_of_mass_json(&self) -> Result<Value, ApiError> {
        // The `properties` query's walk over every body and its placements
        // (mitcad#1110): a body placed nowhere does not count here.
        let scope = self.properties_scope(&[], &[])?;
        let mut computed = PlacedProperties::new(self);
        let mut counted = Vec::new();
        for (body, placements) in &scope.bodies {
            for placement in placements {
                let (material, source) = self.body_material(body.uid, placement.material_path());
                // No material, no mass (mitcad#1817): left out, not steel,
                // unless a mass override stands for it (mitcad#5822).
                counted.push(Counted {
                    uid: body.uid,
                    shape: body.shape,
                    name: &body.name,
                    placement,
                    density: (source != MaterialSource::Default).then_some(material.density),
                });
            }
        }
        // (Those without a material are measured only for an override.)
        let weighed: Vec<_> = counted
            .iter()
            .filter(|c| c.density.is_some())
            .map(|c| (c.shape, c.placement.transform))
            .collect();
        measure_ahead(self, &weighed, false)?;
        // The `properties` query's resolution of the mass overrides
        // (mitcad#5822): the same total.
        let resolution = resolve_masses(self, &mut computed, &counted)?;
        let totals = resolution.totals();
        let total = analysis::combine(&totals.parts);
        // The volume of the bodies counted, covered ones included.
        let volume: f64 = resolution
            .rows
            .iter()
            .filter(|row| row.covered_by.is_some() || row.own_values().is_some())
            .map(|row| row.calculated.volume)
            .sum();
        // No center where an override's could not be had.
        let center = if totals.parts.is_empty() || totals.center_unknown > 0 {
            Value::Null
        } else {
            json!(total.center_of_mass)
        };
        let marker = self
            .display()
            .center_of_mass
            .map_or(Value::Null, |m| json!({"visible": m.visible}));
        let mut result = json!({
            "center_of_mass": center,
            "mass": total.mass,
            "volume": volume,
            "bodies": totals.counted,
            "without_material": totals.without_material,
            "marker": marker,
        });
        if totals.overridden > 0 {
            result["overridden"] = json!(totals.overridden);
        }
        if totals.center_unknown > 0 {
            result["center_unavailable"] = json!(true);
        }
        self.tell_left_out(&scope.left_out, &mut result);
        Ok(result)
    }
}
