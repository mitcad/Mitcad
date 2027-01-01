// SPDX-License-Identifier: MIT
//! The Manufacturing Check of milling (mitcad#7292): what straight tools
//! reach, from the component's axes and those of its holes and flat faces,
//! or for a body in CNC setups from the setups' own directions; the inside
//! corners, holes and floors an end mill cannot make; thin walls; and
//! whether the part goes on the setup's machine.
//!
//! The end mills are the machine's of the body's setups, else those of the
//! tool libraries; without any the check goes by *Smallest Cutter* and
//! *Depth to Diameter*, and so it does when the user sets one of them.

use std::path::Path;

use serde_json::{Value, json};

use super::super::ApiError;
use super::super::print::{PrintLocal, print_tolerance};
use super::super::print_checks::{asked, has_thin_wall, wall_request};
use super::limits::{FromDesign, Limits};
use super::{Checked, Finding, Level, Measure, Part, Place, Solid, stopped, unmeasured};
use mitcad_model::MaterialSource;
use mitcad_model::kernel::Kernel;
use mitcad_model::manufacturing::limits::LimitGroup;
use mitcad_model::manufacturing::milling::{self, Cutters, DEVIATION, Reached};
use mitcad_model::manufacturing::{Patch, Surface, rounds, walls};
use mitcad_model::material::{MaterialClass, material_class};
use mitcad_model_cam::document::cam::part_check::{EndMill, MillingSetup};
use mitcad_model_cam::prelude::CamPartCheckCommands;
use mitcad_vec3::{Vec3, scale};

/// The thinnest milled wall of metal and of anything else, mm.
const METAL_WALL: f64 = 0.8;
const SOFT_WALL: f64 = 1.5;

pub(super) struct Prepared {
    pub limits: Limits,
    pub inputs: Value,
    /// Per body the CNC setups that machine it.
    setups: Vec<Vec<MillingSetup>>,
    mills: Vec<EndMill>,
}

pub(super) fn prepare<K: Kernel>(part: &Part<'_, K>) -> Result<Prepared, ApiError> {
    let doc = part.doc;
    let setups = part
        .bodies
        .iter()
        .map(|body| doc.milling_setups(body.uid).map_err(ApiError))
        .collect::<Result<Vec<_>, _>>()?;
    let own: Vec<EndMill> = setups
        .iter()
        .flatten()
        .flat_map(|setup| setup.mills.iter().copied())
        .collect();
    let machine = setups
        .iter()
        .flatten()
        .find(|setup| !setup.mills.is_empty())
        .and_then(|setup| setup.machine.as_ref())
        .map(|(name, _)| name.clone())
        .unwrap_or_default();
    let (mills, source) = if own.is_empty() {
        (
            doc.library_end_mills(part.project.map(Path::new)),
            "tool_libraries",
        )
    } else {
        (own, "machine")
    };
    let mut design = Vec::new();
    let smallest = mills.iter().map(|m| m.diameter).min_by(f64::total_cmp);
    if smallest.is_some() {
        design.push(FromDesign::new(
            "smallest_cutter",
            smallest,
            source,
            machine.clone(),
        ));
        // How deep each one goes is its own.
        design.push(FromDesign::new("depth_to_diameter", None, source, machine));
    }
    if let Some(body) = part.bodies.first() {
        let (material, from) = doc.body_material(body.uid, None);
        let metal = material_class(material) == MaterialClass::Metal;
        design.push(FromDesign::new(
            "milled_wall",
            Some(if metal { METAL_WALL } else { SOFT_WALL }),
            if from == MaterialSource::Default {
                "default"
            } else {
                "material"
            },
            if from == MaterialSource::Default {
                String::new()
            } else {
                material.name.clone()
            },
        ));
    }
    let inputs = json!({
        "setups": setups
            .iter()
            .map(|of| {
                of.iter()
                    .map(|s| json!([s.up, s.across, s.placement, s.machine]))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>(),
        "mills": mills
            .iter()
            .map(|m| json!([m.diameter, m.reach, m.flat]))
            .collect::<Vec<_>>(),
    });
    Ok(Prepared {
        limits: Limits::new(LimitGroup::Milling, &part.def.limits, design, &[]),
        inputs,
        setups,
        mills,
    })
}

impl Prepared {
    /// The end mills to make corners with, or with `flat` floors.
    fn cutters(&self, flat: bool) -> Cutters {
        let given =
            self.limits.is_given("smallest_cutter") || self.limits.is_given("depth_to_diameter");
        let tools: Vec<(f64, f64)> = self
            .mills
            .iter()
            .filter(|m| !flat || m.flat)
            .map(|m| (m.diameter, m.reach))
            .collect();
        if given || self.mills.is_empty() {
            Cutters::Rule {
                smallest: self.limits.need("smallest_cutter"),
                depth_ratio: self.limits.need("depth_to_diameter"),
            }
        } else {
            Cutters::Tools(tools)
        }
    }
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
        body(part, prepared, index, &solid, &mut findings)?;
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
) -> Result<(), ApiError> {
    let cancelled = part.cancelled();
    let limits = &prepared.limits;
    let surface = solid.surface();
    let rounds = rounds(&surface, &solid.cylinders(&surface));
    let setups = &prepared.setups[index];
    // Where tools come from, in the body's own coordinates.
    let directions = if setups.is_empty() {
        milling::directions(&milling::axes_of(&rounds, &solid.flats()))
    } else {
        setups
            .iter()
            .filter_map(|s| Some(s.placement.inverse_rigid()?.apply_vector(s.up)))
            .collect()
    };
    // What lies on the table in the only setup is the stock's own face.
    let held = match directions.as_slice() {
        [one] if !setups.is_empty() => Some(scale(*one, -1.0)),
        _ => None,
    };
    let reached =
        Reached::new(&surface, directions, &cancelled, &mut |_, _| {}).map_err(stopped)?;
    for patch in reached.hidden_patches(&surface, held) {
        let (message, advice) = if setups.is_empty() {
            (
                "No straight tool reaches this place from any side.",
                "Open it to one side, or make the part in two pieces.",
            )
        } else {
            (
                "No tool reaches this place in the CNC setups of the part.",
                "Add a setup from another side, or open the place to a side that is machined.",
            )
        };
        findings.push(
            Finding::new(
                "unreachable",
                "Out of a tool's reach",
                Level::Problem,
                message,
                advice,
            )
            .measuring(Measure::Area, patch.area, None)
            .at(&patch),
        );
    }
    if setups.is_empty() {
        setups_needed(limits, &reached, &surface, findings);
    }
    corners(part, prepared, &surface, &rounds, &reached, findings);
    holes(part, prepared, &surface, &rounds, findings);
    part.doc.print_stop()?;
    thin_walls(part, index, limits.need("milled_wall"), solid, findings)?;
    travel(part, setups, &surface, findings);
    Ok(())
}

fn setups_needed(
    limits: &Limits,
    reached: &Reached,
    surface: &Surface<'_>,
    findings: &mut Vec<Finding>,
) {
    let count = reached.setups(surface).len();
    let most = limits.need("setups");
    let over = count as f64 > most + 0.5;
    let finding = if over {
        Finding::new(
            "setups",
            "Setups needed",
            Level::Warning,
            format!("Setups needed to reach every face: {count}; the limit is {most}."),
            "Bring the faces to fewer sides, or make the part in two pieces.",
        )
    } else {
        Finding::new(
            "setups",
            "Setups needed",
            Level::Info,
            format!("Setups needed to reach every face: {count}."),
            "",
        )
    };
    findings.push(finding.measuring(Measure::Count, count as f64, Some(most)));
}

fn corners<K: Kernel>(
    part: &Part<'_, K>,
    prepared: &Prepared,
    surface: &Surface<'_>,
    rounds: &[mitcad_model::manufacturing::Round],
    reached: &Reached,
    findings: &mut Vec<Finding>,
) {
    let cutters = prepared.cutters(false);
    let too_deep = "Make the pocket less deep, or open it to a side.";
    for corner in milling::sharp_corners(surface, reached) {
        let needed = cutters.narrowest(corner.length).map(|d| d / 2.0);
        let deep = part.length(corner.length);
        let ends = [corner.from, corner.to];
        let place = Place {
            faces: corner.faces.to_vec(),
            bounds: Some((
                std::array::from_fn(|a| ends[0][a].min(ends[1][a])),
                std::array::from_fn(|a| ends[0][a].max(ends[1][a])),
            )),
        };
        findings.push(
            Finding::new(
                "sharp_corner",
                "Sharp inside corners",
                Level::Problem,
                format!("An inside corner {deep} deep is sharp; an end mill leaves it round."),
                match needed {
                    Some(needed) => {
                        format!("Round it to {} or more.", part.at_least(needed))
                    }
                    None => too_deep.to_owned(),
                },
            )
            .measuring(Measure::Length, 0.0, needed)
            .at(place),
        );
    }
    for tight in milling::tight_corners(rounds, reached, &cutters) {
        let round = &rounds[tight.round];
        let (radius, deep) = (part.length(round.radius), part.length(round.depth()));
        let patch = Patch::of(surface, &round.triangles);
        let (message, advice) = match tight.needed {
            Some(needed) => {
                let needed = part.at_least(needed);
                (
                    format!(
                        "An inside corner {deep} deep has a radius of {radius}; the smallest end mill that reaches it needs {needed}."
                    ),
                    format!("Round it to {needed} or more."),
                )
            }
            None => (
                format!(
                    "An inside corner {deep} deep has a radius of {radius}; no end mill reaches so deep."
                ),
                too_deep.to_owned(),
            ),
        };
        findings.push(
            Finding::new(
                "tight_corner",
                "Tight inside corners",
                Level::Problem,
                message,
                advice,
            )
            .measuring(Measure::Length, round.radius, tight.needed)
            .at(&patch),
        );
    }
}

fn holes<K: Kernel>(
    part: &Part<'_, K>,
    prepared: &Prepared,
    surface: &Surface<'_>,
    rounds: &[mitcad_model::manufacturing::Round],
    findings: &mut Vec<Finding>,
) {
    let ratio = prepared.limits.need("hole_depth_ratio");
    let flat_mills = prepared.cutters(true);
    let floors = milling::flat_floors(surface, rounds);
    for (round, floor) in rounds.iter().zip(floors) {
        if !round.is_hole() {
            continue;
        }
        let wide = 2.0 * round.radius;
        let depth = round.depth();
        let patch = Patch::of(surface, &round.triangles);
        if depth > ratio * wide + 1e-3 {
            findings.push(
                Finding::new(
                    "deep_hole",
                    "Deep holes",
                    Level::Warning,
                    format!(
                        "A hole {} wide is {} deep; a usual drill makes it {} deep.",
                        part.length(wide),
                        part.length(depth),
                        part.length(ratio * wide)
                    ),
                    "Make the hole wider or less deep, or drill it from both sides.",
                )
                .measuring(Measure::Length, depth, Some(ratio * wide))
                .at(&patch),
            );
        }
        let Some(floor) = floor else { continue };
        let needed = flat_mills.narrowest(depth);
        if needed.is_none_or(|needed| wide < needed - 1e-3) {
            let mut place = Place::from(&patch);
            place.faces.push(floor);
            let is = part.length(wide);
            findings.push(
                Finding::new(
                    "narrow_flat_hole",
                    "Narrow flat-bottomed holes",
                    Level::Problem,
                    match needed {
                        Some(needed) => format!(
                            "A flat-bottomed hole is {is} wide; the smallest end mill that reaches its bottom is {}.",
                            part.at_least(needed)
                        ),
                        None => format!(
                            "A flat-bottomed hole is {is} wide; no flat end mill reaches its bottom."
                        ),
                    },
                    "Leave the drill's point at the bottom, or make the hole wider.",
                )
                .measuring(Measure::Length, wide, needed)
                .at(place),
            );
        }
    }
}

/// The walls thinner than a milled wall may be, as Print Analysis finds
/// them; each described where it is.
fn thin_walls<K: Kernel>(
    part: &Part<'_, K>,
    index: usize,
    least: f64,
    solid: &Solid,
    findings: &mut Vec<Finding>,
) -> Result<(), ApiError> {
    let answer = asked(
        part.doc,
        &wall_request(part.bodies[index].uid, least, false),
    )?;
    if let Some(error) = answer["error"].as_str() {
        return Err(ApiError(error.to_owned()));
    }
    if !has_thin_wall(&answer) {
        return Ok(());
    }
    let cancelled = part.cancelled();
    let exact = solid.exact(part.doc.kernel(), part.bodies[index].shape, false)?;
    let found = walls::thin_walls(&solid.surface(), least, Some(&exact), &cancelled);
    for wall in found.map_err(unmeasured)? {
        findings.push(
            Finding::new(
                "thin_wall",
                "Thin walls",
                Level::Warning,
                format!(
                    "A wall is {} thick; under {} it bends away from the tool.",
                    part.length(wall.thickness),
                    part.length(least)
                ),
                "Make the wall thicker or lower, or join it to another wall.",
            )
            .measuring(Measure::Length, wall.thickness, Some(least))
            .at(&wall.patch),
        );
    }
    Ok(())
}

/// Whether the part goes on the machine of each of its setups.
fn travel<K: Kernel>(
    part: &Part<'_, K>,
    setups: &[MillingSetup],
    surface: &Surface<'_>,
    findings: &mut Vec<Finding>,
) {
    for setup in setups {
        let Some((_, travel)) = &setup.machine else {
            continue;
        };
        let Some(back) = setup.placement.inverse_rigid() else {
            continue;
        };
        let axes: [Vec3; 3] = [setup.across[0], setup.across[1], setup.up];
        let sides = axes.map(|axis| {
            let (low, high) = surface.extent(back.apply_vector(axis));
            high - low
        });
        let Some(over) = (0..3).find(|&k| travel[k] > 0.0 && sides[k] > travel[k] + 1e-3) else {
            continue;
        };
        findings.push(
            Finding::new(
                "machine_travel",
                "Larger than the machine",
                Level::Problem,
                format!(
                    "The part is {} long along one axis of its CNC setup; the machine travels {} there.",
                    part.length(sides[over]),
                    part.length(travel[over])
                ),
                "Turn the part in the setup, or choose a larger machine.",
            )
            .measuring(Measure::Length, sides[over], Some(travel[over])),
        );
    }
}
