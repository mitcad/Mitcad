// SPDX-License-Identifier: MIT
//! Print Strength studies in the design (mitcad#5986): the print values a
//! study reads from its first body's print settings and print orientation,
//! the material it prints with, what keeps it from being solved, and what
//! its solve takes.

use super::Document;
use super::print_settings::PrintTarget;
use crate::kernel::Kernel;
use crate::material::Material;
use crate::print_keys::Value;
use crate::simulation::printed::{
    BodyPrint, BodyZones, PrintedInputs, ResolvedPrint, printed_alike, printed_body,
    printed_material_problems,
};
use crate::simulation::{SimulationStudy, StudyBody, StudyKind};

impl<K: Kernel> Document<K> {
    /// A body's print values as its print settings give them (in the
    /// placement the study has it in): the layer height, the line width
    /// (a percentage of the nozzle's diameter turned into mm), the wall
    /// loops, the top and bottom layers, the infill density and pattern;
    /// and the build direction, up from the bed of its print orientation,
    /// in the design's axes. A value the settings do not give, or give as
    /// automatic (a line width of 0), is none.
    pub fn simulation_body_print(&self, body: &StudyBody) -> BodyPrint {
        let path = (!body.occurrence.is_empty()).then(|| body.occurrence.0.clone());
        let print = self.effective_print(&PrintTarget::Body(body.body, path));
        let number = |key: &str| match print.value(key) {
            Some(Value::Number(v)) if v.is_finite() => Some(v),
            Some(Value::Integer(i)) => Some(i as f64),
            _ => None,
        };
        let count = |key: &str| match print.value(key) {
            Some(Value::Integer(i)) => u32::try_from(i).ok(),
            Some(Value::Number(v)) if v >= 0.0 && v.fract() == 0.0 && v <= f64::from(u32::MAX) => {
                Some(v as u32)
            }
            _ => None,
        };
        let line_width = match print.value("extrusion_width") {
            Some(Value::Number(v)) if v > 0.0 => Some(v),
            Some(Value::Percent(p)) if p > 0.0 => number("nozzle_diameter")
                .filter(|n| *n > 0.0)
                .map(|n| n * p / 100.0),
            _ => None,
        };
        let infill_density = match print.value("fill_density") {
            Some(Value::Number(v) | Value::Percent(v)) if v.is_finite() => Some(v),
            _ => None,
        };
        let infill_pattern = match print.value("fill_pattern") {
            Some(Value::Text(name)) if !name.trim().is_empty() => Some(name),
            _ => None,
        };
        let build_direction = match self.print_bed_down(body.body) {
            Some(Ok(bed)) => {
                let up = bed.down.map(|v| -v);
                Some(self.simulation_body_placement(body).apply_vector(up))
            }
            _ => None,
        };
        BodyPrint {
            layer_height: number("layer_height").filter(|v| *v > 0.0),
            line_width,
            wall_loops: count("perimeters"),
            top_layers: count("top_solid_layers"),
            bottom_layers: count("bottom_solid_layers"),
            infill_density,
            infill_pattern,
            build_direction,
            zones_mean: None,
        }
    }

    /// The print values a print strength study solves with (mitcad#5986):
    /// its own over its first body's print settings, each with where it
    /// comes from.
    pub fn simulation_print(&self, study: &SimulationStudy) -> ResolvedPrint {
        let mut body = study
            .bodies
            .first()
            .map(|b| self.simulation_body_print(b))
            .unwrap_or_default();
        // The body's Infill Zones, unless the study looks for its own
        // (mitcad#6068).
        if study.infill.is_none()
            && study.print.infill_density.is_none()
            && let Some(first) = study.bodies.first()
            && let Some(own) = body.infill_density
        {
            body.zones_mean = self.infill_zones_mean(first.body, own);
        }
        ResolvedPrint::new(&study.print, &body)
    }

    /// The material a print strength study's body prints with when the
    /// study gives it none: the filament chosen in the body's print
    /// settings; none when none is chosen there (the body's own material
    /// then).
    pub(super) fn simulation_print_material(&self, body: &StudyBody) -> Option<&Material> {
        let path = (!body.occurrence.is_empty()).then(|| body.occurrence.0.clone());
        let print = self.effective_print(&PrintTarget::Body(body.body, path));
        if !print.material_chosen {
            return None;
        }
        self.material(&print.material)
    }

    /// That bodies of a print strength study are printed otherwise than its
    /// first, whose print values and build direction the solve takes for
    /// every body, in words; none when every body prints as the first with
    /// the study's own values over its own.
    fn printed_otherwise(&self, study: &SimulationStudy) -> Option<String> {
        let layout = |body: &StudyBody| {
            ResolvedPrint::new(&study.print, &self.simulation_body_print(body)).layout()
        };
        let (first, others) = study.bodies.split_first()?;
        let as_first = layout(first)?;
        let otherwise: Vec<String> = others
            .iter()
            .filter(|body| layout(body).is_none_or(|own| !printed_alike(&as_first, &own)))
            .map(|body| self.simulation_body_label(study, body))
            .collect();
        let first = self.simulation_body_label(study, first);
        match otherwise.as_slice() {
            [] => None,
            [one] => Some(format!(
                "{one} is printed differently from {first}, whose print settings and build direction the study takes for every body: analyze it in a study of its own, or set the values in the study's Print Settings"
            )),
            many => Some(format!(
                "{} are printed differently from {first}, whose print settings and build direction the study takes for every body: analyze them in studies of their own, or set the values in the study's Print Settings",
                many.join(", ")
            )),
        }
    }

    /// What keeps a print strength study from being solved besides its
    /// supports and loads, in words: a print value nothing gives, a value
    /// that makes no print, a material value a printed part needs.
    pub(super) fn print_strength_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let resolved = self.simulation_print(study);
        let mut problems = resolved.missing();
        if let Some(layout) = resolved.layout()
            && let Err(why) = layout.check()
        {
            problems.push(why);
        }
        problems.extend(self.printed_otherwise(study));
        // An infill optimisation's own (mitcad#6068).
        problems.extend(crate::simulation::infill::problems(
            study,
            resolved.layout().as_ref(),
        ));
        let mut named: Vec<String> = Vec::new();
        for body in &study.bodies {
            let material = self.simulation_material(study, body);
            if named.contains(&material.name) {
                continue;
            }
            named.push(material.name.clone());
            let lacking = printed_material_problems(material);
            if lacking.is_empty() {
                if let Some(printed) = printed_body(material, study.print.shear_strength_z)
                    && let Err(why) = printed.solid.check()
                {
                    problems.push(format!("{}: {why}", material.name));
                }
            } else {
                problems.extend(lacking);
            }
        }
        problems
    }

    /// What a print strength study's solve takes besides its meshed
    /// bodies: the layout and each body's printed material; none for
    /// another kind of study or while a value is missing (its check says
    /// which).
    pub fn simulation_printed_inputs(&self, study: &SimulationStudy) -> Option<PrintedInputs> {
        if study.kind != StudyKind::PrintStrength {
            return None;
        }
        let layout = self.simulation_print(study).layout()?;
        let bodies = study
            .bodies
            .iter()
            .map(|b| {
                printed_body(
                    self.simulation_material(study, b),
                    study.print.shear_strength_z,
                )
            })
            .collect::<Option<Vec<_>>>()?;
        // Each body's Infill Zones where the study places it, while the
        // study neither gives a density nor looks for its own
        // (mitcad#6068).
        let counted = study.infill.is_none() && study.print.infill_density.is_none();
        let zones = if counted
            && study
                .bodies
                .iter()
                .any(|b| self.infill_zones_on(b.body).is_some())
        {
            let base = self
                .simulation_print(study)
                .infill_density
                .body
                .map_or(layout.infill_density, |d| d / 100.0);
            study
                .bodies
                .iter()
                .map(|b| BodyZones {
                    base,
                    zones: self.simulation_body_zones(b),
                })
                .collect()
        } else {
            Vec::new()
        };
        let optimise = study.infill.as_ref().map(|i| i.settings(&layout));
        Some(PrintedInputs {
            layout,
            bodies,
            zones,
            optimise,
        })
    }
}
