// SPDX-License-Identifier: MIT
//! Steel frames' plates, coped ends and welds (mitcad#7286;
//! `reference/build.md`, "Frame plates", "Copes" and "All welds of a
//! frame"): the answers of `build_frame_plate` and `build_weld_frame`, the
//! queries `build_frame_plates` (the design's plates, and a preview),
//! `build_frame_welds` (a preview) and `cope_template` (a coped end
//! unrolled), and what `build_parts` tells of a part of them. Points are in
//! the design's coordinates, lengths millimetres, angles radians.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::features::end_cap::CapEnd;
use mitcad_model::features::frame_plate::{FramePlateDef, FramePlateNow, PlateAt, PlateKind};
use mitcad_model::ids::ComponentUid;
use mitcad_model::internal::build::PartInfo;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::ParamId;
use mitcad_model_build::prelude::*;
use mitcad_model_build::{
    BuildItem, EndFrom, FramePlateInput, FramePlatePlan, FrameWeldInput, NoFrameWeld,
};

/// The `build_frame_plates` query: the design's frame plates and, with
/// `input` (`build_frame_plate`'s fields), what that would make.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FramePlatesQuery {
    #[serde(default)]
    input: Option<FramePlateInput>,
}

/// The `build_frame_welds` query: what `build_weld_frame` with these
/// fields would make.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FrameWeldsQuery {
    input: FrameWeldInput,
}

/// The `cope_template` query: a coped end of a member (its component by uid
/// or name) unrolled flat.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CopeTemplateQuery {
    component: String,
    end: EndFrom,
}

/// What `build_frame_plate` did.
pub(crate) fn plates_made<K: Kernel>(
    doc: &mut Document<K>,
    input: &FramePlateInput,
) -> Result<Value, ApiError> {
    let made = doc.build_frame_plate(input)?;
    let plates: Vec<Value> = made
        .plates
        .iter()
        .map(|p| {
            json!({
                "component": p.component,
                "occurrence": p.occurrence,
                "kind": p.kind.as_str(),
                "member": p.member,
                "end": p.end.as_str(),
                "other": p.other,
                "name": p.name,
                "new": p.new,
                "designation": doc.frame_plate_designation(p.component),
            })
        })
        .collect();
    let mut answer = json!({"plates": plates, "count": plates.len(), "bolts": made.bolts});
    if !made.warnings.is_empty() {
        answer["warnings"] = json!(made.warnings);
    }
    Ok(answer)
}

/// The joints left out, in words.
fn left_out<K: Kernel>(doc: &Document<K>, joints: &[NoFrameWeld]) -> Value {
    joints
        .iter()
        .map(|j| {
            json!({
                "components": j.components,
                "names": j.components.map(|c| doc.assembly().name(c)),
                "reason": j.reason,
            })
        })
        .collect()
}

/// What `build_weld_frame` did.
pub(crate) fn welds_made<K: Kernel>(
    doc: &mut Document<K>,
    input: &FrameWeldInput,
) -> Result<Value, ApiError> {
    let made = doc.build_weld_frame(input)?;
    let welds: Vec<Value> = made
        .welds
        .iter()
        .map(|(uid, w)| {
            json!({
                "uid": uid,
                "kind": w.weld.kind.key(),
                "components": w.components,
                "size": w.weld.size,
                "length": w.weld.length,
            })
        })
        .collect();
    let mut answer = json!({
        "welds": welds,
        "count": welds.len(),
        "group": made.group,
        "welded": made.welded,
        "bolted": made.bolted,
        "left_out": left_out(doc, &made.left_out),
    });
    if !made.warnings.is_empty() {
        answer["warnings"] = json!(made.warnings);
    }
    Ok(answer)
}

/// What `build_weld_frame` would make: each weld with its lines, the pairs
/// left alone and those that cannot be welded; a refusal as `problem`.
pub(crate) fn welds_json<K: Kernel>(
    doc: &Document<K>,
    query: &FrameWeldsQuery,
) -> Result<Value, ApiError> {
    let plan = match doc.plan_frame_welds(&query.input) {
        Ok(plan) => plan,
        Err(e) => return Ok(json!({"welds": [], "count": 0, "problem": e.to_string()})),
    };
    let welds: Vec<Value> = plan
        .welds
        .iter()
        .map(|w| {
            json!({
                "kind": w.weld.kind.key(),
                "components": w.components,
                "size": w.weld.size,
                "length": w.weld.length,
                "lines": w.weld.lines,
            })
        })
        .collect();
    let mut answer = json!({
        "components": plan.components,
        "welds": welds,
        "count": welds.len(),
        "welded": plan.welded,
        "bolted": plan.bolted,
        "left_out": left_out(doc, &plan.left_out),
    });
    if !plan.warnings.is_empty() {
        answer["warnings"] = json!(plan.warnings);
    }
    Ok(answer)
}

/// A plate worked out: its outline and holes, the vector across its
/// thickness, its size and its area.
fn drawn(at: &PlateAt) -> Value {
    let (outline, holes, along) = at.shape.drawn(&at.world());
    json!({
        "outline": outline,
        "holes": holes,
        "along": along,
        "size": at.shape.size,
        "thickness": at.shape.thickness,
        "area": at.shape.area,
    })
}

fn plan_json(plan: &FramePlatePlan) -> Value {
    json!({
        "kind": plan.kind.as_str(),
        "component": plan.member,
        "name": plan.name,
        "end": plan.end.as_str(),
        "other": plan.other,
        "other_end": plan.other_end.map(CapEnd::as_str),
        "existing": plan.existing,
        "plates": plan.plates.iter().map(drawn).collect::<Vec<_>>(),
        "warnings": plan.warnings,
        "hole_problems": plan
            .holes
            .iter()
            .map(|(said, at)| json!({"text": said, "at": at}))
            .collect::<Vec<_>>(),
        "bolts": plan
            .bolts
            .as_ref()
            .map(|(size, length)| json!({"size": size, "length": length})),
    })
}

/// A plate of the design: its place, its fields (the lengths as their
/// expressions), its size and what it was given that no feature holds.
fn plate_json<K: Kernel>(doc: &Document<K>, plate: &FramePlateNow) -> Value {
    let def: &FramePlateDef = &plate.def;
    let params = doc.parameters();
    let text = |id: Option<ParamId>| {
        id.and_then(|id| params.get(id))
            .map(|p| p.expression().to_owned())
    };
    let number = |id: Option<ParamId>| id.and_then(|id| params.value(id));
    let record = doc
        .assembly()
        .component(plate.component)
        .and_then(|c| c.build.as_ref());
    let bolts: Vec<ComponentUid> = record
        .map(|r| {
            r.adds
                .iter()
                .filter_map(|item| match item {
                    BuildItem::Component(c) => Some(*c),
                    BuildItem::Feature(_) => None,
                })
                .filter(|c| {
                    doc.assembly()
                        .component(*c)
                        .and_then(|d| d.build.as_ref())
                        .is_some_and(|b| b.role == mitcad_model_build::BuildRole::Fastener)
                })
                .collect()
        })
        .unwrap_or_default();
    let made = doc.frame_plate_at(plate);
    json!({
        "component": plate.component,
        "feature": plate.feature,
        "lead": doc.frame_plate_lead(plate.component),
        "kind": def.kind.as_str(),
        "member": plate.member,
        "end": def.end.as_str(),
        "other": plate.other,
        "other_end": def.other_end.map(CapEnd::as_str),
        "designation": made.as_ref().map(|m| m.shape.designation()),
        "size": made.as_ref().map(|m| m.shape.size),
        "area": made.as_ref().map(|m| m.shape.area),
        "holes_text": made.as_ref().and_then(|m| m.shape.holes_text()),
        "thickness_mm": number(Some(def.thickness)),
        "fields": {
            "thickness": text(Some(def.thickness)),
            "width": text(def.width),
            "depth": text(def.depth),
            "overhang": def.overhang.iter().map(|id| text(Some(*id))).collect::<Vec<_>>(),
            "corner": def.corner,
            "corner_size": text(def.corner_size),
            "holes": def.holes,
            "hole_diameter": text(def.hole_diameter),
            "edge_distance": text(def.edge_distance),
            "slot_length": text(def.slot_length),
            "slot_direction": def.slot_direction,
            "bolt": def.bolt,
            "direction": def.direction,
            "both_sides": def.both_sides,
            "through": def.through,
            "side": def.side.as_str(),
            "level": def.level,
            "plane": def.plane,
            "plane_at": def.plane_link.as_ref().map(|l| &l.source),
            "leg1": text(def.leg1),
            "leg2": text(def.leg2),
            "shape": def.shape,
            "nose": text(def.nose),
            "corner_cut": text(def.corner_cut),
            "position": def.position,
            "offset": text(def.offset),
        },
        "given": record.and_then(|r| r.plate.clone()),
        "bolts": bolts,
    })
}

/// The `build_frame_plates` query's answer.
pub(crate) fn plates_json<K: Kernel>(
    doc: &Document<K>,
    query: &FramePlatesQuery,
) -> Result<Value, ApiError> {
    let plates: Vec<Value> = doc
        .frame_plates()
        .iter()
        .map(|p| plate_json(doc, p))
        .collect();
    let mut answer = json!({"plates": plates});
    let Some(input) = &query.input else {
        return Ok(answer);
    };
    let mut plans = Vec::new();
    let mut problems = Vec::new();
    match doc.plan_frame_plates(input) {
        Ok(planned) => {
            for plan in planned {
                match plan {
                    Ok(plan) => plans.push(plan_json(&plan)),
                    Err((component, text)) => {
                        problems.push(json!({"component": component, "text": text}));
                    }
                }
            }
        }
        Err(e) => problems.push(json!({"component": null, "text": e.to_string()})),
    }
    answer["preview"] = json!(plans);
    answer["problems"] = json!(problems);
    Ok(answer)
}

/// The `cope_template` query's answer: the outline's points (the way round
/// the tube, the height along it from the cut's lowest point), the length
/// round the tube, the cut's height, the member's name and the angle.
pub(crate) fn template_json<K: Kernel>(
    doc: &Document<K>,
    query: &CopeTemplateQuery,
) -> Result<Value, ApiError> {
    let component = doc.component_by_ref(&query.component)?;
    let end = match query.end {
        EndFrom::A => CapEnd::A,
        EndFrom::B => CapEnd::B,
    };
    let name = doc.assembly().name(component);
    let cope = doc
        .cope_on(component, end)
        .ok_or_else(|| ApiError(format!("End {} of {name} is not coped", end.letter())))?;
    let flat = doc.unrolled_cope(&cope).map_err(ApiError)?;
    Ok(json!({
        "component": component,
        "end": end.as_str(),
        "name": name,
        "to": cope.to,
        "gap": cope.gap,
        "angle": doc.cope_angle(&cope),
        "around": flat.around,
        "height": flat.height,
        "points": flat.points,
    }))
}

/// What `build_parts` tells of a frame's plate (`frame_plate`), of a
/// member's plates by end (`frame_plates`) and of its coped ends
/// (`copes`).
pub(crate) fn add_to_part<K: Kernel>(
    doc: &Document<K>,
    plates: &[FramePlateNow],
    info: &PartInfo,
    part: &mut Value,
) {
    if let Some(plate) = plates.iter().find(|p| p.component == info.component) {
        part["frame_plate"] = plate_json(doc, plate);
        part["designation"] = json!(doc.frame_plate_designation(info.component));
    }
    let ends = [CapEnd::A, CapEnd::B];
    let on: Vec<Option<ComponentUid>> = ends
        .iter()
        .map(|end| {
            plates
                .iter()
                .find(|p| {
                    let covers = matches!(p.def.kind, PlateKind::Base | PlateKind::End);
                    let here = if p.def.mated {
                        p.other == Some(info.component) && p.def.other_end == Some(*end)
                    } else {
                        p.member == info.component && p.def.end == *end
                    };
                    covers && here
                })
                .map(|p| p.component)
        })
        .collect();
    if on.iter().any(Option::is_some) {
        part["frame_plates"] = json!({"a": on[0], "b": on[1]});
    }
    let copes = ends.map(|end| {
        doc.cope_on(info.component, end).map(|c| {
            json!({"feature": c.feature, "to": c.to, "gap": c.gap, "angle": doc.cope_angle(&c)})
        })
    });
    if copes.iter().any(Option::is_some) {
        part["copes"] = json!({"a": copes[0], "b": copes[1]});
    }
}
