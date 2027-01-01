// SPDX-License-Identifier: MIT
//! The Manufacturing Check of 3D printing (mitcad#7292). Overhangs, thin
//! walls, narrow gaps and the build volume are the print queries'
//! (`print_overhangs`, `print_thickness`, `print_min_gap`, the printer's
//! bed), asked as `design_review` asks them (`print_checks.rs`): one design
//! has one answer. Besides them the holes and slots too narrow for the
//! nozzle, and a body that stands high on a small contact with the bed.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::super::ApiError;
use super::super::print::{PrintLocal, print_tolerance};
use super::super::print_checks::{
    Printed, asked, has_overhang, has_thin_wall, printed_together, printed_wall, wall_request,
};
use super::limits::{FromDesign, Limits};
use super::{Checked, Finding, Level, Measure, Part, Place, Solid, unmeasured};
use mitcad_model::PrintOrientation;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::manufacturing::limits::LimitGroup;
use mitcad_model::manufacturing::{Patch, Surface, rounds, walls};
use mitcad_vec3::{Vec3, dot};

pub(super) struct Prepared {
    pub limits: Limits,
    /// Per body how it is printed.
    printed: Vec<Printed>,
}

pub(super) fn prepare<K: Kernel>(part: &Part<'_, K>) -> Result<Prepared, ApiError> {
    let doc = part.doc;
    let printed: Vec<Printed> = part
        .bodies
        .iter()
        .map(|body| Printed::of(doc, part.instances, body.uid))
        .collect();
    let mut design = Vec::new();
    let mut nozzle = super::super::print_checks::NOZZLE;
    if let Some(first) = printed.first()
        && let Some(own) = first.number("nozzle_diameter")
    {
        nozzle = own;
        let printer = first
            .settings
            .printer
            .as_ref()
            .and_then(|(id, _)| doc.print_profile(id))
            .map(|profile| profile.name.clone())
            .unwrap_or_default();
        design.push(FromDesign::new("nozzle", Some(own), "printer", printer));
    }
    // What follows the nozzle follows the user's own too.
    let nozzle = part.def.limits.get("nozzle").copied().unwrap_or(nozzle);
    for key in ["printed_wall", "printed_hole"] {
        design.push(FromDesign::new(
            key,
            Some(printed_wall(nozzle)),
            "nozzle",
            "",
        ));
    }
    let (gap, from) = doc.print_min_gap_default();
    design.push(FromDesign::new("printed_gap", Some(gap), from, ""));
    Ok(Prepared {
        limits: Limits::new(LimitGroup::Printing, &part.def.limits, design, &[]),
        printed,
    })
}

impl Prepared {
    /// What the findings depend on besides the bodies and the limits: the
    /// beds, the printer's volume and the bodies printed beside them.
    pub fn inputs<K: Kernel>(&self, part: &Part<'_, K>) -> Result<Value, ApiError> {
        let doc = part.doc;
        let mut out = Vec::new();
        for (body, printed) in part.bodies.iter().zip(&self.printed) {
            let bed = match &printed.bed {
                Some(PrintOrientation::Face(face)) => json!({"face": face}),
                Some(PrintOrientation::Down(down)) => json!({"down": down}),
                None => Value::Null,
            };
            out.push(json!([
                bed,
                printed.plate,
                doc.body_build_volume_json(body.uid, &printed.path)
            ]));
        }
        let beside = self.together(part);
        let placements = doc.print_placements(&beside);
        let beside: Vec<Value> = beside
            .iter()
            .zip(placements)
            .map(|(uid, placement)| {
                json!([
                    uid,
                    doc.body_version(*uid).unwrap_or_default().to_string(),
                    placement
                ])
            })
            .collect();
        Ok(json!([out, beside]))
    }

    /// The component's bodies and those printed in place with them.
    fn together<K: Kernel>(&self, part: &Part<'_, K>) -> Vec<BodyUid> {
        let own: Vec<BodyUid> = part.bodies.iter().map(|b| b.uid).collect();
        printed_together(part.doc, part.instances, &self.printed, &own)
    }
}

/// An answer's own refusal is this check's.
fn answered(answer: Value) -> Result<Value, ApiError> {
    match answer["error"].as_str() {
        Some(error) => Err(ApiError(error.to_owned())),
        None => Ok(answer),
    }
}

pub(super) fn check<K: Kernel>(
    part: &Part<'_, K>,
    prepared: &Prepared,
) -> Result<Checked, ApiError> {
    let mut out = Checked::default();
    let tolerance = print_tolerance(None)?;
    let mut solids = Vec::with_capacity(part.bodies.len());
    for (index, printed) in prepared.printed.iter().enumerate() {
        part.doc.print_stop()?;
        let solid = Solid::read(part, index, &tolerance)?;
        let mut findings = Vec::new();
        body(part, prepared, index, printed, &solid, &mut findings)?;
        out.findings.extend(findings.iter().map(|f| solid.json(f)));
        solids.push(solid);
    }
    gaps(part, prepared, &solids, &mut out)?;
    Ok(out)
}

fn body<K: Kernel>(
    part: &Part<'_, K>,
    prepared: &Prepared,
    index: usize,
    printed: &Printed,
    solid: &Solid,
    findings: &mut Vec<Finding>,
) -> Result<(), ApiError> {
    let doc = part.doc;
    let limits = &prepared.limits;
    let uid = part.bodies[index].uid;
    let cancelled = part.cancelled();
    let surface = solid.surface();

    let angle = limits.need("overhang_angle");
    let answer = answered(asked(
        doc,
        &printed.overhang_request(doc, uid, Some(angle)),
    )?)?;
    let down = serde_json::from_value::<Vec3>(answer["down"].clone())
        .ok()
        .and_then(|down| Some(solid.placement.inverse_rigid()?.apply_vector(down)))
        .unwrap_or([0.0, 0.0, -1.0]);
    if has_overhang(&answer) {
        overhangs(solid, &surface, &answer, angle, findings);
    }
    let wall = limits.need("printed_wall");
    let answer = answered(asked(doc, &wall_request(uid, wall, false))?)?;
    if has_thin_wall(&answer) {
        let finding = |thickness: f64| {
            Finding::new(
                "thin_wall",
                "Thin walls",
                Level::Problem,
                format!(
                    "A wall is {} thick; this nozzle prints walls of {} or more.",
                    part.length(thickness),
                    part.length(wall)
                ),
                "Make the wall thicker, or print with a finer nozzle.",
            )
            .measuring(Measure::Length, thickness, Some(wall))
        };
        let exact = solid.exact(doc.kernel(), part.bodies[index].shape, false)?;
        let found =
            walls::thin_walls(&surface, wall, Some(&exact), &cancelled).map_err(unmeasured)?;
        findings.extend(found.iter().map(|t| finding(t.thickness).at(&t.patch)));
        if found.is_empty() {
            findings.push(finding(answer["thinnest"].as_f64().unwrap_or_default()));
        }
    }
    openings(
        part,
        index,
        limits.need("printed_hole"),
        solid,
        &surface,
        findings,
    )?;
    volume(part, uid, printed, findings);
    contact(
        part,
        limits.need("bed_height_ratio"),
        &surface,
        down,
        findings,
    );
    Ok(())
}

/// The overhanging triangles of an answer as pieces of the surface.
fn overhangs(
    solid: &Solid,
    surface: &Surface<'_>,
    answer: &Value,
    angle: f64,
    findings: &mut Vec<Finding>,
) {
    // The answer's triangles are the body's own, where it is printed.
    let key = |corners: [Vec3; 3]| corners.map(|p| p.map(|x| (x * 1e5).round() as i64));
    let mut index: HashMap<[[i64; 3]; 3], usize> = HashMap::new();
    for (t, corners) in surface.mesh.triangles.iter().enumerate() {
        let placed = corners.map(|v| {
            solid
                .placement
                .apply_point(surface.mesh.vertices[v as usize])
        });
        index.insert(key(placed), t);
    }
    let triangles: Vec<usize> = answer["bodies"][0]["triangles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|flat| {
            let c = serde_json::from_value::<[f64; 9]>(flat.clone()).ok()?;
            let corners = [[c[0], c[1], c[2]], [c[3], c[4], c[5]], [c[6], c[7], c[8]]];
            index.get(&key(corners)).copied()
        })
        .collect();
    let finding = |mm2: f64| {
        Finding::new(
            "overhang",
            "Overhangs",
            Level::Warning,
            format!(
                "A surface of {} leans over by more than {angle}° with nothing under it.",
                area(mm2)
            ),
            "Turn the part on the bed, slope the face, or print it with supports.",
        )
        .measuring(Measure::Area, mm2, None)
    };
    let patches = surface.groups(&triangles);
    findings.extend(patches.iter().map(|patch| finding(patch.area).at(patch)));
    // What the answer finds is said, though its place were not found again.
    if patches.is_empty() {
        findings.push(finding(
            answer["overhang_area"].as_f64().unwrap_or_default(),
        ));
    }
}

fn area(mm2: f64) -> String {
    let text = if mm2 < 10.0 {
        format!("{mm2:.1}")
    } else {
        format!("{mm2:.0}")
    };
    format!("{text}\u{a0}mm²")
}

/// The holes and slots that the nozzle closes.
fn openings<K: Kernel>(
    part: &Part<'_, K>,
    index: usize,
    least: f64,
    solid: &Solid,
    surface: &Surface<'_>,
    findings: &mut Vec<Finding>,
) -> Result<(), ApiError> {
    let rounds = rounds(surface, &solid.cylinders(surface));
    let mut round_faces = Vec::new();
    for hole in rounds.iter().filter(|round| round.is_hole()) {
        round_faces.extend(&hole.faces);
        let wide = 2.0 * hole.radius;
        if wide < least - 1e-3 {
            findings.push(
                Finding::new(
                    "small_hole",
                    "Small holes",
                    Level::Problem,
                    format!(
                        "A hole is {} wide; this nozzle leaves holes of {} or more open.",
                        part.length(wide),
                        part.length(least)
                    ),
                    "Make the hole larger, or drill it after printing.",
                )
                .measuring(Measure::Length, wide, Some(least))
                .at(&Patch::of(surface, &hole.triangles)),
            );
        }
    }
    let cancelled = part.cancelled();
    let skip = |face: usize| round_faces.contains(&face);
    let exact = solid.exact(part.doc.kernel(), part.bodies[index].shape, true)?;
    let found = walls::narrow_slots(surface, least, &skip, Some(&exact), &cancelled);
    for slot in found.map_err(unmeasured)? {
        findings.push(
            Finding::new(
                "narrow_slot",
                "Narrow slots",
                Level::Problem,
                format!(
                    "A slot is {} wide; this nozzle leaves slots of {} or more open.",
                    part.length(slot.thickness),
                    part.length(least)
                ),
                "Make the slot wider.",
            )
            .measuring(Measure::Length, slot.thickness, Some(least))
            .at(&slot.patch),
        );
    }
    Ok(())
}

/// The printer's build volume, where it has one.
fn volume<K: Kernel>(
    part: &Part<'_, K>,
    uid: BodyUid,
    printed: &Printed,
    findings: &mut Vec<Finding>,
) {
    let volume = part.doc.body_build_volume_json(uid, &printed.path);
    let outside = volume["outside"].as_array().into_iter().flatten();
    for item in outside {
        let reasons: Vec<&str> = item["reasons"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        for reason in reasons {
            let message = match reason {
                "beyond the bed" => "The part reaches beyond the printer's bed.",
                "over an excluded area" => {
                    "The part lies over an area of the bed that is not printed on."
                }
                "below the bed" => "The part reaches below the printer's bed.",
                _ => "The part is taller than the printer prints.",
            };
            findings.push(Finding::new(
                "build_volume",
                "Outside the build volume",
                Level::Problem,
                message,
                "Move or turn the part on its plate, split it, or choose a larger printer.",
            ));
        }
    }
}

/// A body too high for how little of it stands on the bed.
fn contact<K: Kernel>(
    part: &Part<'_, K>,
    ratio: f64,
    surface: &Surface<'_>,
    down: Vec3,
    findings: &mut Vec<Finding>,
) {
    let (highest, lowest) = surface.extent(down);
    let height = lowest - highest;
    let on_bed: Vec<usize> = (0..surface.len())
        .filter(|&t| {
            surface.normals[t].is_some_and(|n| dot(n, down) > 0.99)
                && surface.corners[t]
                    .iter()
                    .all(|v| lowest - dot(surface.places[*v], down) <= 0.1)
        })
        .collect();
    let patch = Patch::of(surface, &on_bed);
    let most = ratio * patch.area.sqrt();
    if height <= most + 1e-3 {
        return;
    }
    let place = if on_bed.is_empty() {
        // It stands on a point or an edge: where that is.
        let low: Vec<Vec3> = surface
            .places
            .iter()
            .copied()
            .filter(|p| lowest - dot(*p, down) <= 0.1)
            .collect();
        Place {
            faces: Vec::new(),
            bounds: low.iter().fold(None, |found: Option<(Vec3, Vec3)>, p| {
                let (min, max) = found.unwrap_or((*p, *p));
                Some((
                    std::array::from_fn(|a| min[a].min(p[a])),
                    std::array::from_fn(|a| max[a].max(p[a])),
                ))
            }),
        }
    } else {
        Place::from(&patch)
    };
    let high = part.length(height);
    let message = if on_bed.is_empty() {
        format!("The part is {high} high and stands on a point or an edge.")
    } else {
        format!(
            "The part is {high} high on {} of contact with the bed; so little holds {} safely.",
            area(patch.area),
            part.length(most)
        )
    };
    findings.push(
        Finding::new(
            "small_contact",
            "Small contact with the bed",
            Level::Warning,
            message,
            "Lay the part on a larger face, or print it with a brim.",
        )
        .measuring(Measure::Length, height, Some(most))
        .at(place),
    );
}

/// The narrow gaps between the component's bodies and those printed in
/// place with them.
fn gaps<K: Kernel>(
    part: &Part<'_, K>,
    prepared: &Prepared,
    solids: &[Solid],
    out: &mut Checked,
) -> Result<(), ApiError> {
    let bodies = prepared.together(part);
    if bodies.len() < 2 {
        return Ok(());
    }
    part.doc.print_stop()?;
    let gap = prepared.limits.need("printed_gap");
    let request = json!({"query": "print_min_gap", "bodies": bodies, "gap": gap});
    let answer = answered(asked(part.doc, &request)?)?;
    for pair in answer["pairs"].as_array().into_iter().flatten() {
        let own = solids.iter().find(|solid| {
            let uid = json!(solid.body);
            pair["a"] == uid || pair["b"] == uid
        });
        let Some(solid) = own else {
            continue; // between two bodies of other components
        };
        let distance = pair["distance"].as_f64().unwrap_or_default();
        let on = |key: &str| serde_json::from_value::<Vec3>(pair[key].clone()).ok();
        // The nearest points are the design's; a finding's place is its
        // body's.
        let bounds = match (on("on_a"), on("on_b"), solid.placement.inverse_rigid()) {
            (Some(a), Some(b), Some(back)) => {
                let (a, b) = (back.apply_point(a), back.apply_point(b));
                Some((
                    std::array::from_fn(|k| a[k].min(b[k])),
                    std::array::from_fn(|k| a[k].max(b[k])),
                ))
            }
            _ => None,
        };
        let finding = Finding::new(
            "narrow_gap",
            "Narrow gaps",
            Level::Problem,
            format!(
                "Two bodies are {} apart; printed in place they need {}.",
                part.length(distance),
                part.length(gap)
            ),
            "Widen the gap between the bodies, or print them apart.",
        )
        .measuring(Measure::Length, distance, Some(gap))
        .at_place(Some(Place {
            faces: Vec::new(),
            bounds,
        }));
        let mut value = solid.json(&finding);
        // Both bodies are where it is.
        value["places"] = json!([
            {"kind": "body", "body": pair["a"]},
            {"kind": "body", "body": pair["b"]},
        ]);
        out.findings.push(value);
    }
    Ok(())
}
