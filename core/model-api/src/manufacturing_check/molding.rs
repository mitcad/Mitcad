// SPDX-License-Identifier: MIT
//! The Manufacturing Check of injection molding (mitcad#7292): what neither
//! half of the mold frees along the pull, the faces with too little draft,
//! and the walls: thinner or thicker than the plastic flows and cools well,
//! and places clearly thicker than the walls round them, which sink.
//!
//! The limits are the component's Plastic Rule's, else the design's own
//! (the root's), else the defaults. Without a pull picked the check takes
//! the component's axis with the fewest undercuts, and says so.

use serde_json::{Value, json};

use super::super::ApiError;
use super::super::print::{PrintLocal, print_tolerance};
use super::super::print_checks::{asked, has_thin_wall, wall_request};
use super::limits::{FromDesign, Limits};
use super::{Checked, Finding, Level, Measure, Part, Solid, stopped, unmeasured};
use mitcad_model::features::FeatureDef;
use mitcad_model::features::plastic::PlasticValues;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::manufacturing::limits::LimitGroup;
use mitcad_model::manufacturing::milling::DEVIATION;
use mitcad_model::manufacturing::{molding, walls};
use mitcad_vec3::Vec3;

/// The component's axes, as the message names them.
const AXES: [(Vec3, &str); 3] = [
    ([0.0, 0.0, 1.0], "Z"),
    ([1.0, 0.0, 0.0], "X"),
    ([0.0, 1.0, 0.0], "Y"),
];

pub(super) struct Prepared {
    pub limits: Limits,
    pub inputs: Value,
    /// The pull picked, in design coordinates.
    pull: Option<Vec3>,
}

/// The first Plastic Rule of a component, before the marker and not
/// suppressed, with its name.
fn plastic_rule<K: Kernel>(
    part: &Part<'_, K>,
    component: ComponentUid,
) -> Option<(String, PlasticValues)> {
    let doc = part.doc;
    let params = doc.parameters();
    doc.features().take(doc.marker()).find_map(|entry| {
        let FeatureDef::PlasticRule(rule) = &entry.def else {
            return None;
        };
        if entry.suppressed || entry.component != component {
            return None;
        }
        let values = rule
            .values(&mut |id| {
                params
                    .value(id)
                    .ok_or_else(|| "a parameter has no value".to_owned())
            })
            .ok()?;
        Some((rule.rule_name.clone(), values))
    })
}

pub(super) fn prepare<K: Kernel>(part: &Part<'_, K>) -> Result<Prepared, ApiError> {
    let rule =
        plastic_rule(part, part.component).or_else(|| plastic_rule(part, ComponentUid::ROOT));
    let mut design = Vec::new();
    if let Some((name, values)) = rule {
        for (key, value) in [
            ("smallest_draft", Some(values.min_draft.to_degrees())),
            ("smallest_wall", values.min_thickness),
            ("largest_wall", values.max_thickness),
            ("nominal_wall", Some(values.thickness)),
        ] {
            if let Some(value) = value {
                design.push(FromDesign::new(
                    key,
                    Some(value),
                    "plastic_rule",
                    name.clone(),
                ));
            }
        }
    }
    let pull = part.doc.manufacturing_pull(part.def).map_err(ApiError)?;
    Ok(Prepared {
        limits: Limits::new(LimitGroup::Molding, &part.def.limits, design, &[]),
        inputs: json!({"pull": pull}),
        pull,
    })
}

pub(super) fn check<K: Kernel>(
    part: &Part<'_, K>,
    prepared: &Prepared,
) -> Result<Checked, ApiError> {
    let mut out = Checked::default();
    let tolerance = print_tolerance(Some(DEVIATION))?;
    for index in 0..part.bodies.len() {
        part.doc.print_stop()?;
        let solid = Solid::read(part, index, &tolerance)?;
        let mut findings = Vec::new();
        body(part, prepared, index, &solid, &mut findings, &mut out)?;
        out.findings.extend(findings.iter().map(|f| solid.json(f)));
    }
    Ok(out)
}

fn body<K: Kernel>(
    part: &Part<'_, K>,
    prepared: &Prepared,
    index: usize,
    solid: &Solid,
    findings: &mut Vec<Finding>,
    out: &mut Checked,
) -> Result<(), ApiError> {
    let limits = &prepared.limits;
    let cancelled = part.cancelled();
    let surface = solid.surface();
    let draft = limits.need("smallest_draft");
    let picked = prepared
        .pull
        .and_then(|pull| Some(solid.placement.inverse_rigid()?.apply_vector(pull)));
    let (pull, hidden) = match picked {
        Some(pull) => (
            pull,
            molding::undercut_triangles(&surface, pull, &cancelled).map_err(stopped)?,
        ),
        None => {
            let axes = AXES.map(|(axis, _)| axis);
            let best = molding::best_pull(&surface, &axes, draft, &cancelled).map_err(stopped)?;
            let Some((pull, hidden)) = best else {
                return Ok(());
            };
            if let Some((_, name)) = AXES.iter().find(|(axis, _)| *axis == pull) {
                let note = format!(
                    "No pull direction is picked: the mold opens along the component's {name} axis, which has the fewest undercuts."
                );
                if !out.notes.contains(&note) {
                    out.notes.push(note);
                }
            }
            (pull, hidden)
        }
    };
    if out.pull.is_none() {
        out.pull = Some((solid.placement.apply_vector(pull), picked.is_some()));
    }
    for patch in molding::undercuts(&surface, &hidden) {
        findings.push(
            Finding::new(
                "undercut",
                "Undercuts",
                Level::Problem,
                "A place is hidden from both halves of the mold.",
                "Open it along the pull direction, or plan a sliding core for it.",
            )
            .measuring(Measure::Area, patch.area, None)
            .at(&patch),
        );
    }
    for low in molding::low_drafts(&surface, pull, draft, &hidden) {
        let short = |degrees: f64| (degrees * 100.0).round() / 100.0;
        let (is, needs) = (short(low.draft), short(draft));
        findings.push(
            Finding::new(
                "low_draft",
                "Too little draft",
                Level::Warning,
                format!("A face has a draft of {is}°; this mold needs {needs}°."),
                "Add a draft to the face along the pull direction.",
            )
            .measuring(Measure::Angle, low.draft, Some(draft))
            .at(&low.patch),
        );
    }
    part.doc.print_stop()?;
    let least = limits.need("smallest_wall");
    let answer = asked(
        part.doc,
        &wall_request(part.bodies[index].uid, least, false),
    )?;
    if let Some(error) = answer["error"].as_str() {
        return Err(ApiError(error.to_owned()));
    }
    if has_thin_wall(&answer) {
        let exact = solid.exact(part.doc.kernel(), part.bodies[index].shape, false)?;
        let found = walls::thin_walls(&surface, least, Some(&exact), &cancelled);
        for wall in found.map_err(unmeasured)? {
            findings.push(
                Finding::new(
                    "thin_wall",
                    "Thin walls",
                    Level::Problem,
                    format!(
                        "A wall is {} thick; the plastic fills walls of {} or more.",
                        part.length(wall.thickness),
                        part.length(least)
                    ),
                    "Make the wall thicker.",
                )
                .measuring(Measure::Length, wall.thickness, Some(least))
                .at(&wall.patch),
            );
        }
    }
    let bulk = molding::bulk(&surface, &cancelled).map_err(stopped)?;
    let largest = limits.need("largest_wall");
    let over = molding::thicker_than(&surface, &bulk, largest);
    for thick in &over {
        findings.push(
            Finding::new(
                "thick_wall",
                "Thick walls",
                Level::Warning,
                format!(
                    "A place is {} thick; walls over {} cool slowly and sink.",
                    part.length(thick.thickness),
                    part.length(largest)
                ),
                "Core it out to an even wall.",
            )
            .measuring(Measure::Length, thick.thickness, Some(largest))
            .at(&thick.patch),
        );
    }
    let usual = limits.value("nominal_wall").unwrap_or(bulk.usual);
    let most = limits.need("sink_ratio") * usual;
    if usual > 0.0 && most < largest {
        for thick in molding::thicker_than(&surface, &bulk, most) {
            // A place over the largest wall is said already.
            if thick.thickness > largest + 1e-3 {
                continue;
            }
            findings.push(
                Finding::new(
                    "sink_mark",
                    "Sink marks",
                    Level::Warning,
                    format!(
                        "A place is {} thick where the walls are {}: the surface sinks over it.",
                        part.length(thick.thickness),
                        part.length(usual)
                    ),
                    "Core it out, or make the rib or boss there thinner.",
                )
                .measuring(Measure::Length, thick.thickness, Some(most))
                .at(&thick.patch),
            );
        }
    }
    Ok(())
}
