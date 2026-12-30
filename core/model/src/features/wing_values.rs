// SPDX-License-Identifier: MIT
//! What a Measured Parameter keeps of a Wing or a Wing Structure
//! (mitcad#7785; `reference/construction-measure.md`, "Measured Parameter"):
//! the wing's span, area, aspect ratio and mean chord, the structure's
//! count of ribs, length of spars, volume, mass and center of gravity.
//!
//! The conventions, which the reference tells the users:
//!
//! - The span is the projected one with the wingtips, the area and the mean
//!   chord are the panels' without them, seen from above without the
//!   incidence. Span and area are of what is modelled: of both halves of a
//!   wing with both, else of its one half. The aspect ratio is always the
//!   whole symmetric wing's.
//! - Volume, mass and center of gravity are of the structure's bodies as
//!   they are at the feature's place in the timeline, each once, of the
//!   halves that have a structure. The wing itself and the stock the parts
//!   are cut from are not among them.
//! - A mass is a plain number of kilograms: expressions have no unit of
//!   mass. The center lies in the coordinates of the feature's component.

use std::collections::BTreeMap;
use std::sync::Arc;

use mitcad_vec3 as v3;
use mitcad_wing::Wing;
use serde::{Deserialize, Serialize};

use super::bound_length::path_placement;
use super::extrude::profile_regions;
use super::joint::OccurrencePath;
use super::measured_parameter::MeasuredValue;
use super::wing::whole_spec;
use super::wing_structure::built_settings::outline_of;
use super::wing_structure::fit::{self, Structure};
use super::wing_structure::record::WingStructureRecord;
use super::wing_structure::settings::Settings;
use super::wing_structure::{WingStructureDef, source};
use super::{EvalContext, FeatureDef};
use crate::document::{BodyAttributes, DocState};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::material::{self, DEFAULT_MATERIAL, Material};
use crate::recompute::Read;
use crate::transform::Transform;

/// What is said of a feature that has none of these values.
pub(super) const NO_WING: &str = "choose a Wing or a Wing Structure to measure";

/// A body whose density an evaluation reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DensityOf {
    pub body: BodyUid,
    /// The components whose default material it takes, the nearest first;
    /// then the root's.
    pub components: Vec<ComponentUid>,
    /// The material that the feature that made it gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given: Option<String>,
}

/// The design's materials as its definition has them.
#[derive(Debug, Clone, Copy)]
pub struct Densities<'a> {
    materials: &'a [Material],
    defaults: &'a BTreeMap<ComponentUid, String>,
    bodies: &'a BTreeMap<BodyUid, BodyAttributes>,
}

impl<'a> Densities<'a> {
    pub(crate) fn of(state: &'a DocState) -> Self {
        Self {
            materials: &state.materials,
            defaults: &state.component_materials,
            bodies: &state.body_attributes,
        }
    }

    /// The density (g/cm³) of the material a body is made of: its own, else
    /// the one it was given, else its components' default, else steel, as
    /// `Document::body_material` finds it.
    pub(crate) fn density(&self, of: &DensityOf) -> f64 {
        let own = self.bodies.get(&of.body);
        let own = own.and_then(|body| body.material.as_deref());
        let components = of.components.iter().chain([&ComponentUid::ROOT]);
        own.into_iter()
            .chain(of.given.as_deref())
            .chain(components.filter_map(|c| self.defaults.get(c).map(String::as_str)))
            .chain([DEFAULT_MATERIAL])
            .find_map(|id| {
                let made = self.materials.iter().find(|m| m.id == id);
                made.or_else(|| material::built_in_material(id))
            })
            .map_or(0.0, |material| material.density)
    }
}

/// The value of the Wing or the Wing Structure `uid` at this point of the
/// timeline.
pub(super) fn measure<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    value: MeasuredValue,
) -> Result<f64, String> {
    let entry = ctx.feature_entry(uid)?;
    let name = &entry.name;
    if entry.component != ctx.component() {
        return Err(format!(
            "{name} is in another component: a value of a wing is measured in the wing's own \
             component"
        ));
    }
    let (wing, structure) = match &entry.def {
        FeatureDef::Wing(_) => (uid, None),
        FeatureDef::WingStructure(def) => (def.source, Some(def)),
        _ => return Err(NO_WING.to_owned()),
    };
    if !value.of_structure() {
        let source = source::read(ctx, wing, None)?;
        // The span has the wingtip in it.
        let spec = if value == MeasuredValue::Wingspan {
            whole_spec(ctx, wing, &source.frame, source.spec)?
        } else {
            source.spec
        };
        let shape = fit::evaluated(&spec)?;
        return Ok(planform(&shape, source.sides.len() as f64, value));
    }
    let def = structure.ok_or_else(|| value.needs_structure())?;
    let output = ctx.env.result_of(uid).and_then(|r| r.output.as_ref());
    ctx.reads.push(Read::Output(uid, output.map(|o| o.version)));
    let record = output
        .and_then(|output| output.extras.wing_structure.clone())
        .ok_or_else(|| format!("{name} has no result to measure"))?;
    match value {
        MeasuredValue::RibCount => {
            let structure = fitted(ctx, def, &record)?;
            let ribs: usize = structure.halves.iter().map(|half| half.ribs.len()).sum();
            Ok(ribs as f64)
        }
        MeasuredValue::SparLength => {
            let structure = fitted(ctx, def, &record)?;
            let spars = structure.halves.iter().flat_map(|half| &half.spars);
            Ok(spars.map(|spar| spar.member.length()).sum())
        }
        _ => weighed(ctx, &record, entry.component)?.value(value, name),
    }
}

/// A value of the wing's outer shape with `halves` of it modelled.
fn planform(wing: &Wing, halves: f64, value: MeasuredValue) -> f64 {
    let (half, area) = (wing.half_span(), wing.planform_area());
    match value {
        MeasuredValue::Wingspan => halves * wing.overall_half_span(),
        MeasuredValue::PlanformArea => halves * area,
        // (2 b)² / (2 A) of the two halves.
        MeasuredValue::AspectRatio => 2.0 * half * half / area,
        _ => mean_aerodynamic_chord(wing),
    }
}

/// ∫c² dz / ∫c dz over the panels.
pub fn mean_aerodynamic_chord(wing: &Wing) -> f64 {
    /// Parts of a panel, each with three Gauss points: exact where the
    /// chord goes straight, and close where it bends.
    const PARTS: usize = 64;
    let outer = 0.5 * 0.6f64.sqrt();
    let gauss = [
        (0.5 - outer, 5.0 / 18.0),
        (0.5, 8.0 / 18.0),
        (0.5 + outer, 5.0 / 18.0),
    ];
    let (mut squares, mut chords) = (0.0, 0.0);
    for ends in wing.stations().windows(2) {
        let step = (ends[1].z - ends[0].z) / PARTS as f64;
        for part in 0..PARTS {
            for (at, weight) in gauss {
                let chord = wing.placement(ends[0].z + (part as f64 + at) * step).chord;
                squares += weight * step * chord * chord;
                chords += weight * step * chord;
            }
        }
    }
    squares / chords
}

/// The structure worked out again without its bodies, as its evaluation
/// did: a structure joined to one solid has its ribs and spars only here.
fn fitted<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &WingStructureDef,
    record: &Arc<WingStructureRecord>,
) -> Result<Structure, String> {
    let source = source::read(ctx, def.source, def.sides)?;
    let values = def.map_params(&mut |_, id| ctx.param(*id))?;
    let settings = Settings::new(
        &values,
        &source.panels,
        &mut |_, path| {
            let known = record.paths.iter().find(|known| known.path == *path);
            known
                .map(|known| known.points.clone())
                .ok_or_else(|| "a spar's own path is not there".to_owned())
        },
        &mut |profile| {
            let (_, regions) = profile_regions(ctx, std::slice::from_ref(profile))?;
            outline_of(&regions)
        },
    )?;
    let wing = fit::evaluated(&source.spec)?;
    let halves: Vec<_> = source.sides.iter().map(|side| side.half).collect();
    let kernel = ctx.kernel;
    Ok(fit::structure(
        &wing,
        &source.spec,
        def,
        &settings,
        &halves,
        &|| kernel.stop_requested(),
    )?)
}

/// The structure's bodies together.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Weighed {
    /// mm³.
    volume: f64,
    /// kg.
    mass: f64,
    /// The center of gravity times the mass.
    moment: [f64; 3],
}

impl Weighed {
    fn value(&self, value: MeasuredValue, name: &str) -> Result<f64, String> {
        let axis = match value {
            MeasuredValue::StructureVolume => return Ok(self.volume),
            MeasuredValue::StructureMass => return Ok(self.mass),
            MeasuredValue::CenterOfGravityX => 0,
            MeasuredValue::CenterOfGravityY => 1,
            _ => 2,
        };
        if self.mass <= 0.0 {
            return Err(format!(
                "{name} weighs nothing, so it has no center of gravity: give its parts materials"
            ));
        }
        Ok(self.moment[axis] / self.mass)
    }
}

/// Weighs the bodies of the structure that are there, each once, in the
/// coordinates of its component `own`.
fn weighed<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    record: &WingStructureRecord,
    own: ComponentUid,
) -> Result<Weighed, String> {
    let kernel = ctx.kernel;
    let mut whole = Weighed::default();
    for part in &record.parts {
        // One that a later feature took is a part no more.
        let Some(owner) = ctx.env.owners.get(&part.body).copied() else {
            ctx.reads.push(Read::Body(part.body, None));
            continue;
        };
        let shape = ctx.body_in(owner, part.body)?;
        let (components, placement) = if owner == own {
            (vec![own], Transform::IDENTITY)
        } else {
            (vec![owner, own], placed(ctx, own, owner)?)
        };
        let density = ctx.density(DensityOf {
            body: part.body,
            components,
            given: part.material.clone(),
        });
        let found = kernel
            .physical_properties(&shape, density)
            .map_err(|e| format!("{} could not be measured: {e}", part.name))?;
        whole.volume += found.volume;
        whole.mass += found.mass;
        let center = placement.apply_point(found.center_of_mass);
        whole.moment = v3::add_scaled(whole.moment, center, found.mass);
    }
    Ok(whole)
}

/// Where the component of a part, one inside `own`, is placed in it: at its
/// first occurrence.
fn placed<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    own: ComponentUid,
    part: ComponentUid,
) -> Result<Transform, String> {
    let mut there = ctx.env.assembly.occurrences.iter();
    match there.find(|o| o.parent == own && o.component == part) {
        Some(occurrence) => {
            let path = OccurrencePath(vec![occurrence.uid]);
            path_placement(ctx, &path).map(|(_, placement)| placement)
        }
        None => Ok(Transform::IDENTITY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};
    use mitcad_wing::{ChordLaw, PanelSpec, Station, TipSpec, WingSpec};

    /// A half wing of 500 mm from a chord of 200 mm to one of 100 mm.
    fn tapered() -> Wing {
        let station = |chord: f64| Station {
            name: "S".to_owned(),
            chord,
            incidence: 0.0,
            pivot_ratio: 0.25,
            profile: AirfoilProfile::from_designation("2412").expect("a profile"),
            trailing_edge: TrailingEdge::Standard,
        };
        Wing::new(&WingSpec {
            root: station(200.0),
            panels: vec![PanelSpec {
                number: 1,
                name: "P".to_owned(),
                span: 500.0,
                sweep: 0.0,
                sweep_reference_ratio: 0.25,
                dihedral: 0.0,
                chord_law: ChordLaw::Linear,
                outer: station(100.0),
            }],
            tip: TipSpec::Flat,
        })
        .expect("a wing")
    }

    /// The mean aerodynamic chord of a tapered wing is
    /// 2/3 c (1 + t + t²) / (1 + t); one half and both give the same aspect
    /// ratio, not the same span and area.
    #[test]
    fn the_planform_of_a_half_and_of_a_whole_wing() {
        let wing = tapered();
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9 * b, "{a} is not {b}");
        let chord = 2.0 / 3.0 * 200.0 * (1.0 + 0.5 + 0.25) / 1.5;
        near(mean_aerodynamic_chord(&wing), chord);
        for halves in [1.0, 2.0] {
            near(
                planform(&wing, halves, MeasuredValue::Wingspan),
                500.0 * halves,
            );
            near(
                planform(&wing, halves, MeasuredValue::PlanformArea),
                75_000.0 * halves,
            );
            near(
                planform(&wing, halves, MeasuredValue::AspectRatio),
                1000.0 * 1000.0 / 150_000.0,
            );
        }
    }

    /// A body's own material goes before the one its feature gives it, that
    /// before its component's and the root's, and those before steel.
    #[test]
    fn the_nearest_material_counts() {
        let uid = BodyUid::new(FeatureUid(2), 0);
        let mut of = DensityOf {
            body: uid,
            components: vec![ComponentUid(1)],
            given: None,
        };
        let mut state = DocState::default();
        let known = |id: &str| material::built_in_material(id).expect("built in").density;
        assert_eq!(Densities::of(&state).density(&of), known(DEFAULT_MATERIAL));
        let ids: Vec<&str> = material::built_in()
            .iter()
            .map(|m| m.id.as_str())
            .filter(|id| *id != DEFAULT_MATERIAL)
            .take(4)
            .collect();
        state
            .component_materials
            .insert(ComponentUid::ROOT, ids[0].to_owned());
        assert_eq!(Densities::of(&state).density(&of), known(ids[0]));
        state
            .component_materials
            .insert(ComponentUid(1), ids[1].to_owned());
        assert_eq!(Densities::of(&state).density(&of), known(ids[1]));
        of.given = Some(ids[2].to_owned());
        assert_eq!(Densities::of(&state).density(&of), known(ids[2]));
        state.body_attributes.insert(
            uid,
            BodyAttributes {
                material: Some(ids[3].to_owned()),
                ..BodyAttributes::default()
            },
        );
        assert_eq!(Densities::of(&state).density(&of), known(ids[3]));
    }
}
