// SPDX-License-Identifier: MIT
//! Print Strength studies (mitcad#5986): a static analysis of a part as it
//! is printed by fused filament, its walls, top and bottom layers and
//! infill read from the body's print settings, with the safety factors of
//! the material and of the layers' adhesion.
//!
//! The method is `mitcad_fea::printed`'s (after the filaSim theory manual,
//! its sections named there). Here: the study's own print values
//! ([`StudyPrint`]), each one the study does not set taken from the first
//! body's print settings and the build direction from its print
//! orientation ([`ResolvedPrint`], with where each value comes from), each
//! body's printed material from its material ([`printed_body`]), the
//! results key ([`printed_key`]) and the solve ([`solve_printed`]).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use std::sync::Mutex;

use mitcad_fea::Control;
use mitcad_fea::printed::{
    PrintLayout, PrintedBody, PrintedSolid, SHEAR_TO_TENSION, element_infills, infill_law,
    zoned_materials,
};
use mitcad_fea::store::StoredResults;
use mitcad_fea::topology::grid::Surface;
use mitcad_fea::topology::infill::{InfillField, InfillProgress, InfillSettings};

use super::SimulationStudy;
use super::problem::{self, BodyInput};
use crate::fingerprint::Fingerprint;
use crate::material::Material;

/// A print strength study's own print values: each one given here is the
/// study's, every other comes from the body's print settings. The infill
/// density is in percent as the print settings give it; the build direction
/// is in the design's axes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyPrint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_loops: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_layers: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom_layers: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infill_density: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infill_pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_direction: Option<[f64; 3]>,
    /// The shear strength along the layers, MPa; none: 0.6 times the
    /// tensile strength across them (the manual's §4.7 default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shear_strength_z: Option<f64>,
}

impl StudyPrint {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why the study's own values cannot be kept, if they cannot (`name`
    /// is the study's).
    pub fn check(&self, name: &str) -> Result<(), String> {
        let positive = |value: Option<f64>| value.is_none_or(|v| v.is_finite() && v > 0.0);
        if !positive(self.layer_height) {
            return Err(format!("{name}: the layer height must be positive"));
        }
        if !positive(self.line_width) {
            return Err(format!("{name}: the line width must be positive"));
        }
        if !positive(self.shear_strength_z) {
            return Err(format!(
                "{name}: the shear strength along the layers must be positive"
            ));
        }
        if self
            .infill_density
            .is_some_and(|d| !(d.is_finite() && (0.0..=100.0).contains(&d)))
        {
            return Err(format!(
                "{name}: the infill density must be from 0 to 100 %"
            ));
        }
        if self
            .infill_pattern
            .as_deref()
            .is_some_and(|p| p.trim().is_empty())
        {
            return Err(format!("{name}: the infill pattern has no name"));
        }
        if let Some(b) = self.build_direction {
            let length = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
            if !(length.is_finite() && length > 0.0) {
                return Err(format!("{name}: the build direction must not be zero"));
            }
        }
        Ok(())
    }
}

/// Where a print value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintSource {
    /// The study's own value.
    Study,
    /// The body's print settings.
    Body,
    /// The body's print orientation (the build direction).
    Orientation,
    /// The body's Infill Zones (their mean density, mitcad#6068).
    Zones,
    /// Neither gives it: the build direction is +Z.
    Default,
    /// Nothing gives it (the check names it).
    Missing,
}

impl PrintSource {
    pub fn word(self) -> &'static str {
        match self {
            Self::Study => "study",
            Self::Body => "body",
            Self::Orientation => "orientation",
            Self::Zones => "zones",
            Self::Default => "default",
            Self::Missing => "missing",
        }
    }
}

/// A value and where it comes from, with the body's own value beside it
/// (what the value is when the study gives none).
#[derive(Debug, Clone, PartialEq)]
pub struct Sourced<T> {
    pub value: Option<T>,
    pub from: PrintSource,
    pub body: Option<T>,
}

impl<T: Clone> Sourced<T> {
    /// The study's value when it gives one, else the body's.
    pub fn of(study: Option<T>, body: Option<T>) -> Self {
        let from = match (&study, &body) {
            (Some(_), _) => PrintSource::Study,
            (None, Some(_)) => PrintSource::Body,
            (None, None) => PrintSource::Missing,
        };
        Self {
            value: study.or_else(|| body.clone()),
            from,
            body,
        }
    }
}

/// The body's print values a study reads, as its print settings give them
/// (none where they give none).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BodyPrint {
    pub layer_height: Option<f64>,
    pub line_width: Option<f64>,
    pub wall_loops: Option<u32>,
    pub top_layers: Option<u32>,
    pub bottom_layers: Option<u32>,
    pub infill_density: Option<f64>,
    pub infill_pattern: Option<String>,
    /// The build direction from the body's print orientation, in the
    /// design's axes.
    pub build_direction: Option<[f64; 3]>,
    /// The mean infill density of the body with its Infill Zones, percent;
    /// none without them (mitcad#6068).
    pub zones_mean: Option<f64>,
}

/// The print values a study solves with, each with where it comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPrint {
    pub layer_height: Sourced<f64>,
    pub line_width: Sourced<f64>,
    pub wall_loops: Sourced<u32>,
    pub top_layers: Sourced<u32>,
    pub bottom_layers: Sourced<u32>,
    pub infill_density: Sourced<f64>,
    pub infill_pattern: Sourced<String>,
    pub build_direction: Sourced<[f64; 3]>,
}

impl ResolvedPrint {
    /// The study's own values over the body's; the build direction the
    /// study's, else the body's print orientation's, else +Z.
    pub fn new(study: &StudyPrint, body: &BodyPrint) -> Self {
        // The body's: its print orientation's, else +Z.
        let (body_build, body_from) = match body.build_direction {
            Some(value) => (value, PrintSource::Orientation),
            None => ([0.0, 0.0, 1.0], PrintSource::Default),
        };
        let build_direction = Sourced {
            value: Some(study.build_direction.unwrap_or(body_build)),
            from: if study.build_direction.is_some() {
                PrintSource::Study
            } else {
                body_from
            },
            body: Some(body_build),
        };
        // The body's Infill Zones count while the study gives no density of
        // its own (mitcad#6068).
        let mut infill_density = Sourced::of(study.infill_density, body.infill_density);
        if study.infill_density.is_none() && body.zones_mean.is_some() {
            infill_density.value = body.zones_mean;
            infill_density.from = PrintSource::Zones;
        }
        Self {
            layer_height: Sourced::of(study.layer_height, body.layer_height),
            line_width: Sourced::of(study.line_width, body.line_width),
            wall_loops: Sourced::of(study.wall_loops, body.wall_loops),
            top_layers: Sourced::of(study.top_layers, body.top_layers),
            bottom_layers: Sourced::of(study.bottom_layers, body.bottom_layers),
            infill_density,
            infill_pattern: Sourced::of(study.infill_pattern.clone(), body.infill_pattern.clone()),
            build_direction,
        }
    }

    /// What the print settings and the study leave out, in words, one
    /// sentence each.
    pub fn missing(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut name = |missing: bool, what: &str| {
            if missing {
                out.push(
                    match what {
                        "layer height" => {
                            "the print settings give no layer height: set it in Print Settings"
                        }
                        "line width" => {
                            "the print settings give no line width: set it in Print Settings"
                        }
                        "wall loops" => {
                            "the print settings give no wall loops: set them in Print Settings"
                        }
                        "top layers" => {
                            "the print settings give no top layers: set them in Print Settings"
                        }
                        "bottom layers" => {
                            "the print settings give no bottom layers: set them in Print Settings"
                        }
                        "infill density" => {
                            "the print settings give no infill density: set it in Print Settings"
                        }
                        _ => "the print settings give no infill pattern: set it in Print Settings",
                    }
                    .to_owned(),
                );
            }
        };
        name(self.layer_height.value.is_none(), "layer height");
        name(self.line_width.value.is_none(), "line width");
        name(self.wall_loops.value.is_none(), "wall loops");
        name(self.top_layers.value.is_none(), "top layers");
        name(self.bottom_layers.value.is_none(), "bottom layers");
        name(self.infill_density.value.is_none(), "infill density");
        name(self.infill_pattern.value.is_none(), "infill pattern");
        out
    }

    /// The layout the solve uses; none while a value is missing.
    pub fn layout(&self) -> Option<PrintLayout> {
        Some(PrintLayout {
            layer_height: self.layer_height.value?,
            line_width: self.line_width.value?,
            wall_loops: self.wall_loops.value?,
            top_layers: self.top_layers.value?,
            bottom_layers: self.bottom_layers.value?,
            infill_density: self.infill_density.value? / 100.0,
            infill_pattern: self.infill_pattern.value.clone()?,
            build: self.build_direction.value?,
        })
    }

    /// As the `simulation_print` query answers: each value with where it
    /// comes from.
    pub fn to_json(&self) -> Value {
        fn one<T: Serialize>(value: &Sourced<T>) -> Value {
            json!({"value": value.value, "from": value.from.word(), "body": value.body})
        }
        json!({
            "layer_height": one(&self.layer_height),
            "line_width": one(&self.line_width),
            "wall_loops": one(&self.wall_loops),
            "top_layers": one(&self.top_layers),
            "bottom_layers": one(&self.bottom_layers),
            "infill_density": one(&self.infill_density),
            "infill_pattern": one(&self.infill_pattern),
            "build_direction": one(&self.build_direction),
        })
    }
}

/// Whether two parts are printed alike: the same values, with directions
/// of any length, the pattern only where there is infill to have one.
pub fn printed_alike(a: &PrintLayout, b: &PrintLayout) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0);
    let length = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let (la, lb) = (length(a.build), length(b.build));
    near(a.layer_height, b.layer_height)
        && near(a.line_width, b.line_width)
        && a.wall_loops == b.wall_loops
        && a.top_layers == b.top_layers
        && a.bottom_layers == b.bottom_layers
        && near(a.infill_density, b.infill_density)
        && (a.infill_density >= 1.0
            || a.infill_pattern
                .trim()
                .eq_ignore_ascii_case(b.infill_pattern.trim()))
        && (0..3).all(|k| near(a.build[k] * lb, b.build[k] * la))
}

/// What a body's material lacks for a printed part, in words (`name` the
/// material's): its moduli along and across the layers, Poisson's ratio,
/// and its tensile strengths along and across the layers.
pub fn printed_material_problems(material: &Material) -> Vec<String> {
    let p = &material.properties;
    let name = &material.name;
    let mut out = Vec::new();
    if p.youngs_modulus.is_none() {
        out.push(format!("Young's modulus not given for {name}"));
    }
    if p.youngs_modulus_z.is_none() {
        out.push(format!(
            "Young's modulus across the layers not given for {name}"
        ));
    }
    if p.poissons_ratio.is_none() {
        out.push(format!("Poisson's ratio not given for {name}"));
    }
    if printed_strength(material).is_none() {
        out.push(format!("tensile strength not given for {name}"));
    }
    if p.tensile_strength_z.is_none() {
        out.push(format!(
            "tensile strength across the layers not given for {name}"
        ));
    }
    out
}

/// The tensile strength a material has along the layers when it is printed
/// (MPa): its own value from printed specimens, else its tensile strength,
/// the raw plastic's, which is higher. The filaSim theory manual's §4.2
/// asks for the printed part's values, not the raw plastic's.
pub fn printed_strength(material: &Material) -> Option<f64> {
    let p = &material.properties;
    p.tensile_strength_xy.or(p.tensile_strength)
}

/// A body's printed material from its material: the solid transversely
/// isotropic with the moduli along and across the layers, the tensile
/// strengths ([`printed_strength`] along the layers), the shear strength along the layers (the study's, else
/// `SHEAR_TO_TENSION` times the one across them) and the density. None
/// while a value is missing ([`printed_material_problems`] names it).
pub fn printed_body(material: &Material, shear_strength_z: Option<f64>) -> Option<PrintedBody> {
    let p = &material.properties;
    let tensile_z = p.tensile_strength_z?;
    Some(PrintedBody {
        solid: PrintedSolid {
            modulus: p.youngs_modulus?,
            modulus_z: p.youngs_modulus_z?,
            poisson: p.poissons_ratio?,
        },
        tensile: printed_strength(material)?,
        tensile_z,
        shear_z: shear_strength_z.unwrap_or(SHEAR_TO_TENSION * tensile_z),
        density: material.density,
    })
}

/// What a print strength solve takes besides its meshed bodies: the
/// layout and each study body's printed material (in the study's order).
#[derive(Debug, Clone, PartialEq)]
pub struct PrintedInputs {
    pub layout: PrintLayout,
    pub bodies: Vec<PrintedBody>,
    /// Each body's Infill Zones, where the study places the body
    /// (mitcad#6068); empty: no body has any that count.
    pub zones: Vec<BodyZones>,
    /// The infill optimisation the study asks for (mitcad#6068).
    pub optimise: Option<InfillSettings>,
}

/// A study body's Infill Zones in the design's coordinates: the density
/// outside them and each zone's density (0 to 1) and closed surface, a
/// later one over the ones before it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BodyZones {
    pub base: f64,
    pub zones: Vec<(f64, Surface)>,
}

/// A print strength study's results key: the study's own (`base`) with the
/// layout it solves with and each body's printed material, so a change of
/// the body's print settings or orientation makes the results out of date.
pub fn printed_key(base: &str, inputs: &PrintedInputs) -> String {
    let mut fingerprint = Fingerprint::new("print strength simulation study");
    fingerprint.str(base);
    let layout = &inputs.layout;
    for value in [
        layout.layer_height,
        layout.line_width,
        layout.infill_density,
        layout.build[0],
        layout.build[1],
        layout.build[2],
    ] {
        fingerprint.bytes(&value.to_bits().to_le_bytes());
    }
    for count in [layout.wall_loops, layout.top_layers, layout.bottom_layers] {
        fingerprint.u64(u64::from(count));
    }
    fingerprint.str(&layout.infill_pattern);
    fingerprint.u64(inputs.bodies.len() as u64);
    for body in &inputs.bodies {
        for value in [
            body.solid.modulus,
            body.solid.modulus_z,
            body.solid.poisson,
            body.tensile,
            body.tensile_z,
            body.shear_z,
            body.density,
        ] {
            fingerprint.bytes(&value.to_bits().to_le_bytes());
        }
    }
    // Only when there are any, so that other studies' results stay current
    // (mitcad#6068).
    if inputs.zones.iter().any(|b| !b.zones.is_empty()) {
        fingerprint.str("infill zones");
        for body in &inputs.zones {
            fingerprint.bytes(&body.base.to_bits().to_le_bytes());
            fingerprint.u64(body.zones.len() as u64);
            for (density, surface) in &body.zones {
                fingerprint.bytes(&density.to_bits().to_le_bytes());
                fingerprint.u64(surface.len() as u64);
                for value in surface.iter().flatten().flatten() {
                    fingerprint.bytes(&value.to_bits().to_le_bytes());
                }
            }
        }
    }
    if let Some(settings) = &inputs.optimise {
        fingerprint.str("infill optimisation");
        fingerprint.u64(settings.levels as u64);
        fingerprint.u64(settings.max_iterations as u64);
        for count in settings.wall_loops {
            fingerprint.u64(u64::from(count));
        }
        for value in [
            settings.target,
            settings.floor,
            settings.cap,
            settings.member_size.unwrap_or(0.0),
            settings.voxel_size.unwrap_or(0.0),
        ] {
            fingerprint.bytes(&value.to_bits().to_le_bytes());
        }
        // Only for the target Lightest, so that other results stay current
        // (mitcad#6645).
        if let Some(wanted) = &settings.lightest {
            fingerprint.str("the lightest print");
            for value in [wanted.safety_factor, wanted.max_displacement.unwrap_or(0.0)] {
                fingerprint.bytes(&value.to_bits().to_le_bytes());
            }
        }
    }
    format!("{:032x}", fingerprint.finish())
}

/// Each element's infill from its body's zones (mitcad#6068); empty
/// without any.
fn zone_infills(
    problem: &mitcad_fea::StaticProblem,
    inputs: &PrintedInputs,
) -> Result<Vec<mitcad_fea::printed::ElementInfill>, String> {
    if inputs.zones.iter().all(|b| b.zones.is_empty()) {
        return Ok(Vec::new());
    }
    let mesh = &problem.mesh;
    let (law, _) = infill_law(&inputs.layout.infill_pattern);
    let mut out: Vec<mitcad_fea::printed::ElementInfill> = Vec::new();
    for (index, body) in inputs.zones.iter().enumerate() {
        let field =
            InfillField::of_zones(mesh, &body.zones, body.base).map_err(|e| e.to_string())?;
        let own = element_infills(mesh, law, &|p| field.at(p));
        if out.is_empty() {
            out = own;
            continue;
        }
        for ((kept, own), element) in out.iter_mut().zip(own).zip(&mesh.elements) {
            if element.body == index {
                *kept = own;
            }
        }
    }
    Ok(out)
}

/// Solves a print strength study whose bodies are meshed: each element's
/// material from the shell and infill it holds (`mitcad_fea::printed`),
/// then the static solve with those materials. Its results keep the
/// printed part for the safety factors. With an infill optimisation the
/// part is the stiffest print it found ([`super::infill`]); `live` holds
/// how far the search is.
pub fn solve_printed(
    study: &SimulationStudy,
    key: String,
    bodies: Vec<BodyInput>,
    mesh_info: String,
    inputs: &PrintedInputs,
    control: &Control,
    live: &Mutex<Option<InfillProgress>>,
) -> Result<StoredResults, String> {
    let names = bodies.iter().map(|body| body.name.clone()).collect();
    let problem = problem::build_problem(study, bodies)?;
    let settings = problem::solver_settings(study);
    let (solution, printed) = if let Some(optimise) = &inputs.optimise {
        super::infill::solve_optimised(&problem, &settings, inputs, optimise, control, live)?
    } else {
        let infills = zone_infills(&problem, inputs)?;
        let (materials, printed) =
            zoned_materials(&problem.mesh, &inputs.layout, &inputs.bodies, &infills)?;
        let solution =
            mitcad_fea::solve_static_with_materials(&problem, &materials, &settings, control)
                .map_err(|e| problem::solve_error(e, problem::SizedBy::Elements))?;
        (solution, printed)
    };
    Ok(StoredResults {
        key,
        mesh: problem.mesh,
        bodies: names,
        mesh_info,
        solution,
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: Some(printed),
        vibration: None,
        impact: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> BodyPrint {
        BodyPrint {
            layer_height: Some(0.2),
            line_width: Some(0.45),
            wall_loops: Some(2),
            top_layers: Some(4),
            bottom_layers: Some(3),
            infill_density: Some(20.0),
            infill_pattern: Some("gyroid".to_owned()),
            build_direction: None,
            zones_mean: None,
        }
    }

    #[test]
    fn the_bodys_infill_zones_count_until_the_study_gives_a_density() {
        let mut zoned = body();
        zoned.zones_mean = Some(35.0);
        let resolved = ResolvedPrint::new(&StudyPrint::default(), &zoned);
        assert_eq!(resolved.infill_density.value, Some(35.0));
        assert_eq!(resolved.infill_density.from, PrintSource::Zones);
        assert_eq!(resolved.infill_density.body, Some(20.0));
        assert_eq!(resolved.to_json()["infill_density"]["from"], "zones");
        let own = StudyPrint {
            infill_density: Some(50.0),
            ..StudyPrint::default()
        };
        let resolved = ResolvedPrint::new(&own, &zoned);
        assert_eq!(resolved.infill_density.value, Some(50.0));
        assert_eq!(resolved.infill_density.from, PrintSource::Study);
    }

    #[test]
    fn the_key_follows_the_zones_and_the_optimisation() {
        let material = PrintedBody {
            solid: PrintedSolid {
                modulus: 3500.0,
                modulus_z: 2800.0,
                poisson: 0.36,
            },
            tensile: 60.0,
            tensile_z: 30.0,
            shear_z: 18.0,
            density: 1.24,
        };
        let layout = ResolvedPrint::new(&StudyPrint::default(), &body())
            .layout()
            .expect("every value given");
        let plain = PrintedInputs {
            layout: layout.clone(),
            bodies: vec![material],
            zones: Vec::new(),
            optimise: None,
        };
        let key = |inputs: &PrintedInputs| printed_key("base", inputs);
        // A body without zones changes nothing.
        let mut without = plain.clone();
        without.zones = vec![BodyZones::default()];
        assert_eq!(key(&plain), key(&without));
        let mut zoned = plain.clone();
        zoned.zones = vec![BodyZones {
            base: 0.2,
            zones: vec![(0.4, vec![[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]])],
        }];
        let mut denser = zoned.clone();
        denser.zones[0].zones[0].0 = 0.5;
        let mut optimised = plain.clone();
        optimised.optimise = Some(InfillSettings::of(&layout));
        let mut more = optimised.clone();
        more.optimise.as_mut().expect("set").levels = 4;
        let mut lightest = optimised.clone();
        lightest.optimise.as_mut().expect("set").lightest =
            Some(super::super::lightest::wanted(None, None));
        let mut stronger = optimised.clone();
        stronger.optimise.as_mut().expect("set").lightest =
            Some(super::super::lightest::wanted(Some(3.0), None));
        let keys = [
            key(&plain),
            key(&zoned),
            key(&denser),
            key(&optimised),
            key(&more),
            key(&lightest),
            key(&stronger),
        ];
        for (i, a) in keys.iter().enumerate() {
            assert!(keys[i + 1..].iter().all(|b| a != b));
        }
    }

    #[test]
    fn the_defaults_are_the_body_print_settings_and_the_study_own_values_win() {
        let resolved = ResolvedPrint::new(&StudyPrint::default(), &body());
        assert_eq!(resolved.layer_height.value, Some(0.2));
        assert_eq!(resolved.layer_height.from, PrintSource::Body);
        assert_eq!(resolved.infill_pattern.value.as_deref(), Some("gyroid"));
        // No print orientation: +Z.
        assert_eq!(resolved.build_direction.value, Some([0.0, 0.0, 1.0]));
        assert_eq!(resolved.build_direction.from, PrintSource::Default);
        assert!(resolved.missing().is_empty());
        let layout = resolved.layout().expect("every value given");
        assert_eq!(layout.infill_density, 0.2);
        // Two lines of 0.45 mm, 0.4071 mm apart in layers of 0.2 mm.
        assert!((layout.wall_thickness() - 0.8571).abs() < 1e-4);

        let own = StudyPrint {
            layer_height: Some(0.25),
            build_direction: Some([1.0, 0.0, 0.0]),
            ..StudyPrint::default()
        };
        let mut oriented = body();
        oriented.build_direction = Some([0.0, 1.0, 0.0]);
        let resolved = ResolvedPrint::new(&own, &oriented);
        assert_eq!(resolved.layer_height.value, Some(0.25));
        assert_eq!(resolved.layer_height.from, PrintSource::Study);
        assert_eq!(resolved.layer_height.body, Some(0.2));
        assert_eq!(resolved.build_direction.value, Some([1.0, 0.0, 0.0]));
        assert_eq!(resolved.build_direction.body, Some([0.0, 1.0, 0.0]));
        let json = resolved.to_json();
        assert_eq!(json["layer_height"]["from"], "study");
        assert_eq!(json["build_direction"]["from"], "study");

        // The print orientation without a study value.
        let resolved = ResolvedPrint::new(&StudyPrint::default(), &oriented);
        assert_eq!(resolved.build_direction.from, PrintSource::Orientation);
    }

    #[test]
    fn a_value_nothing_gives_is_named_and_leaves_no_layout() {
        let mut lacking = body();
        lacking.layer_height = None;
        lacking.infill_pattern = None;
        let resolved = ResolvedPrint::new(&StudyPrint::default(), &lacking);
        assert_eq!(
            resolved.missing(),
            vec![
                "the print settings give no layer height: set it in Print Settings".to_owned(),
                "the print settings give no infill pattern: set it in Print Settings".to_owned(),
            ]
        );
        assert!(resolved.layout().is_none());
    }

    #[test]
    fn a_material_without_its_values_across_the_layers_is_named() {
        let material: Material = serde_json::from_value(serde_json::json!({
            "id": "plain", "name": "Plain", "density": 1.24,
            "properties": {"youngs_modulus": 3500, "poissons_ratio": 0.36, "tensile_strength": 60}
        }))
        .expect("a material");
        assert_eq!(
            printed_material_problems(&material),
            vec![
                "Young's modulus across the layers not given for Plain".to_owned(),
                "tensile strength across the layers not given for Plain".to_owned(),
            ]
        );
        assert!(printed_body(&material, None).is_none());
        let mut full = material.clone();
        full.properties.youngs_modulus_z = Some(2800.0);
        full.properties.tensile_strength_z = Some(30.0);
        let printed = printed_body(&full, None).expect("every value given");
        // The shear strength along the layers: 0.6 times the one across.
        assert!((printed.shear_z - 18.0).abs() < 1e-12);
        assert_eq!(
            printed_body(&full, Some(12.0)).map(|b| b.shear_z),
            Some(12.0)
        );
    }

    #[test]
    fn the_study_own_values_are_checked() {
        let bad = StudyPrint {
            infill_density: Some(120.0),
            ..StudyPrint::default()
        };
        assert_eq!(
            bad.check("P"),
            Err("P: the infill density must be from 0 to 100 %".to_owned())
        );
        let zero = StudyPrint {
            build_direction: Some([0.0, 0.0, 0.0]),
            ..StudyPrint::default()
        };
        assert!(zero.check("P").is_err());
        assert!(StudyPrint::default().check("P").is_ok());
    }

    /// The strength along the layers is that of printed specimens, "Tensile
    /// strength (X-Y)" of the data sheets the strengths across the layers
    /// come from (ISO 527, 100 % infill), not the raw plastic's: PLA 52.3,
    /// PETG 37.9, ABS 33.4 and ASA 43.8 MPa against 65, 53, 40 and 55.
    #[test]
    fn the_strength_along_the_layers_is_the_printed_plastics() {
        for (id, printed, raw) in [
            ("3dprinting/pla/default", 52.3, 65.0),
            ("3dprinting/petg/default", 37.9, 53.0),
            ("3dprinting/abs/default", 33.4, 40.0),
            ("3dprinting/asa/default", 43.8, 55.0),
        ] {
            let material = crate::material_dataset::material(id).expect("a dataset entry");
            let body = printed_body(&material, None).expect("every value is given");
            assert_eq!(body.tensile, printed, "{id}");
            // The entry's own strength stays the raw plastic's.
            let own = material.properties.tensile_strength.expect("given");
            assert!((own - raw).abs() < 0.05, "{id}: {own}");
            // Printed plastic holds no more across its layers than along.
            assert!(body.tensile_z <= body.tensile, "{id}");
        }
        // 35 MPa in PETG: 37.9 / 35 = 1.08, not 53 / 35 = 1.51.
        let petg = crate::material_dataset::material("3dprinting/petg/default").expect("PETG");
        let body = printed_body(&petg, None).expect("every value is given");
        let pull = mitcad_fea::SymTensor([35.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let factor = mitcad_fea::printed::material_safety(&pull, body.tensile, 1.0);
        assert!((factor - 1.083).abs() < 1e-3, "{factor}");
        // A material that gives none of its own takes its tensile strength.
        let mut plain = petg.clone();
        plain.properties.tensile_strength_xy = None;
        assert_eq!(
            printed_body(&plain, None).map(|b| b.tensile),
            plain.properties.tensile_strength
        );
    }

    /// The printing materials' values across the layers, each from a named
    /// data sheet (`core/model-leaves/data/tensile_strength_z.json`,
    /// `youngs_modulus_z.json`): PLA, ABS, PETG and ASA have every value a
    /// printed part needs, each a stable material; nylon has none across
    /// the layers, which the check names.
    #[test]
    fn the_printing_materials_give_their_values_across_the_layers() {
        for id in ["pla", "abs"] {
            let material = crate::material::built_in_material(id).expect("a built-in material");
            assert_eq!(
                printed_material_problems(material),
                Vec::<String>::new(),
                "{id}"
            );
            assert!(printed_body(material, None).is_some(), "{id}");
        }
        let pla = crate::material::built_in_material("pla").expect("PLA");
        assert_eq!(pla.properties.tensile_strength_z, Some(40.5));
        assert_eq!(pla.properties.youngs_modulus_z, Some(3064.9));
        let abs = crate::material::built_in_material("abs").expect("ABS");
        assert_eq!(abs.properties.tensile_strength_z, Some(29.7));
        assert_eq!(abs.properties.youngs_modulus_z, Some(2080.9));
        for (id, tensile_z, modulus_z) in [
            ("3dprinting/petg/default", 29.4, 1603.0),
            ("3dprinting/asa/default", 32.0, 1965.0),
        ] {
            let material = crate::material_dataset::material(id).expect("a dataset entry");
            assert_eq!(
                material.properties.tensile_strength_z,
                Some(tensile_z),
                "{id}"
            );
            assert_eq!(
                material.properties.youngs_modulus_z,
                Some(modulus_z),
                "{id}"
            );
            assert_eq!(
                printed_material_problems(&material),
                Vec::<String>::new(),
                "{id}"
            );
            let printed = printed_body(&material, None).expect("every value is given");
            assert_eq!(printed.solid.check(), Ok(()), "{id}");
        }
        let nylon = crate::material_dataset::material("3dprinting/nylon/default").expect("nylon");
        assert_eq!(
            printed_material_problems(&nylon),
            vec![
                format!(
                    "Young's modulus across the layers not given for {}",
                    nylon.name
                ),
                format!(
                    "tensile strength across the layers not given for {}",
                    nylon.name
                ),
            ]
        );
    }
}
