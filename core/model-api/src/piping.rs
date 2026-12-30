// SPDX-License-Identifier: MIT
//! Commands and queries of Piping (mitcad#7161; `reference/build.md`,
//! "Piping"): the panel's choices and what they come to, the design's pipe
//! ends, a placed component as the panel shows it, placing and editing.
//! Frames in answers are in the design's coordinates; lengths are
//! millimetres and angles radians.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::features::{GeomRef, ValueInput};
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::internal::joints::{find_path_from, frame_parts};
use mitcad_model::kernel::Kernel;
use mitcad_model::pipe_fit::FitNote;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, EndPick, MountAt, PlacedEnd, PlacedPiping};
use mitcad_model_build::piping_choice::{PipingChoice, Tile, size_name_of};
use mitcad_model_build::prelude::*;
use mitcad_model_build::{
    PipingEdit, PipingEdited, PipingInput, PipingInsert, PipingPlaced, PipingPlan, piping_cells,
};

/// The `build_piping_choices` query: `build_piping`'s fields, or with
/// `occurrence` those of `build_piping_edit`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct ChoicesQuery {
    occurrence: Option<String>,
    choice: PipingChoice,
    at: Option<MountAt>,
    rotate: Option<ValueInput>,
    depth: Option<ValueInput>,
    length: Option<ValueInput>,
    to: Option<MountAt>,
    allowed_angle: Option<ValueInput>,
    flange_set: bool,
    weld_seam: bool,
    modeled_threads: Option<bool>,
}

/// A frame as the queries give it.
fn frame_json(frame: &Transform) -> Value {
    let [origin, x_axis, y_axis, z_axis] = frame_parts(frame);
    json!({"origin": origin, "x_axis": x_axis, "y_axis": y_axis, "z_axis": z_axis})
}

fn path_text(path: &[mitcad_model::ids::OccurrenceUid]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

fn tiles<T: Copy>(tiles: &[Tile<T>], name: fn(T) -> &'static str) -> Vec<Value> {
    tiles
        .iter()
        .map(|tile| json!({"name": name(tile.value), "possible": tile.possible}))
        .collect()
}

/// A pipe end of the design, where it is shown; `above`: the active
/// component's own path from the root ([`Document::host_path`]).
fn end_json<K: Kernel>(
    doc: &Document<K>,
    end: &PlacedEnd,
    placed: Option<&PlacedPiping>,
    above: &[OccurrenceUid],
) -> Value {
    let seen = [above, end.path.as_slice()].concat();
    let at = doc.path_transform(&seen).after(&end.local);
    let mut value = json!({
        "occurrence": path_text(&end.path),
        "path_name": doc.assembly().path_name(&end.path),
        "component": end.component,
        "frame": end.spec.name,
        "feature": end.feature,
        "free": end.free,
        "size": size_name_of(&end.spec),
        "at": frame_json(&at),
    });
    if let Some(port) = &end.spec.port {
        value["joint"] = json!(port.joint.as_str());
        value["side"] = json!(port.side.map(|side| side.as_str()));
        value["wall"] = json!(port.wall_mm());
        value["class"] = json!(port.class_name());
        value["standard"] = json!(port.standard_name());
    }
    value["diameter"] = json!(end.end().and_then(|end| end.diameter()));
    if let Some(placed) = placed {
        value["shape"] = json!(placed.shape.as_str());
        value["material"] = json!(placed.material);
    }
    value
}

/// The notes on a joint that are warnings: a placement's answer has no other.
fn note_warnings(notes: &[FitNote]) -> impl Iterator<Item = &str> {
    notes
        .iter()
        .filter(|note| note.warns())
        .map(|note| note.text())
}

/// The chosen component as `mount_preview` and `insert_component` take it.
fn insert_json(insert: &PipingInsert) -> Value {
    let part = &insert.part;
    let mut value = json!({
        "library": {"id": part.library, "url": part.url, "rev": part.rev,
                    "component": part.component, "config": part.config,
                    "standard": part.standard},
        "parameters": insert.parameters,
    });
    if let Some(mount) = &insert.mount {
        let at = &mount.at;
        let mut place = json!({"occurrence": at.occurrence});
        if let Some(geometry) = &at.geometry {
            place["geometry"] = json!(geometry);
        }
        if let Some(frame) = &at.frame {
            place["frame"] = json!(frame);
        }
        if let Some(point) = &at.point {
            place["point"] = json!(point);
        }
        if let Some(toward) = &at.toward {
            place["toward"] = json!(toward);
        }
        value["mount"] = json!({"frame": mount.frame, "at": place, "rotate": mount.rotate,
                                "offset": mount.offset, "gap": mount.gap});
        if let Some(aim) = &mount.aim {
            value["mount"]["aim"] = json!({"occurrence": aim.occurrence, "geometry": aim.geometry,
                                           "limit": aim.limit});
        }
    }
    value
}

/// What the choices come to.
fn plan_json<K: Kernel>(doc: &Document<K>, plan: &PipingPlan) -> Value {
    // Where the target is shown (mitcad#7891): `plan.at` is in the active
    // component's own coordinates.
    let on = match &plan.target {
        Some(EndPick::End(end)) => Some(end.path.clone()),
        _ => plan.place.as_ref().and_then(|at| {
            let a = doc.assembly();
            find_path_from(a, a.active, &at.occurrence)
        }),
    };
    let host = doc.host_world_on(&on.unwrap_or_default());
    let chosen = &plan.chosen;
    let components: Vec<Value> = chosen
        .components
        .iter()
        .map(
            |(key, name)| json!({"library": key.library, "component": key.component, "name": name}),
        )
        .collect();
    let options: Vec<Value> = chosen
        .options
        .iter()
        .map(|option| json!({"name": option.name, "values": option.values, "value": option.value}))
        .collect();
    let mut value = json!({
        "materials": chosen.materials,
        "joints": tiles(&chosen.joints, |joint| joint.as_str()),
        "shapes": tiles(&chosen.shapes, |shape| shape.as_str()),
        "other_ends": chosen.other_ends.iter().map(|side| side.as_str()).collect::<Vec<_>>(),
        "sizes": chosen.sizes,
        "components": components,
        "suppliers": chosen.suppliers,
        "standards": chosen.standards,
        "options": options,
        "connected_ends": chosen.connected_ends,
        "choice": chosen.choice,
        "moved": chosen.moved,
        "problem": plan.problem,
        "notes": chosen.notes.iter()
            .map(|note| json!({"level": if note.warns() { "warning" } else { "info" },
                               "message": note.text()}))
            .collect::<Vec<_>>(),
        // `base`: where 0 is, from the target's x axis about its z.
        "rotate": {"value": plan.rotate, "base": plan.base, "step": plan.steps.0,
                   "fine": plan.steps.1},
        "depth": null,
        "length": null,
        "allowed_angle": plan.allowed.map(|(value, default)| {
            json!({"value": value, "default": default})
        }),
        "modeled_threads": plan.modeled_threads,
        "picked": null,
        "target": null,
        "at": plan.at.as_ref().map(|at| frame_json(&host.after(at))),
        "insert": plan.insert().as_ref().map(insert_json),
    });
    if let Some(depth) = &plan.depth {
        value["depth"] = json!({"kind": depth.kind.as_str(), "default": depth.default,
                                "value": plan.depth_now});
    }
    if let Some(picked) = &chosen.picked {
        value["picked"] = json!({
            "library": picked.library, "url": picked.url, "rev": picked.rev,
            "component": picked.component, "name": picked.name, "access": picked.access,
            "config": picked.size.config, "shape": picked.size.shape.as_str(),
            "material": picked.size.material, "connected_end": picked.end_name(),
            "offered": picked.offered, "options": picked.size.options,
        });
        if let Some(cut) = &picked.length {
            value["length"] = json!({"parameter": cut.parameter, "min": cut.min, "max": cut.max,
                "value": plan.length, "run": plan.run.is_some(),
                // From where along the target's z the pipe's length counts.
                "from": plan.off});
            // One laid straight to an end aside: how far aside, and the
            // angles in its two joints.
            if let Some(aslant) = plan.run.as_ref().and_then(|run| run.aslant) {
                value["length"]["aside"] = json!(aslant.aside);
                value["length"]["angles"] = json!(aslant.angles);
            }
        }
    }
    match &plan.target {
        Some(EndPick::End(end)) => {
            let placed = doc.end_piping(end);
            value["target"] = end_json(doc, end, placed.as_ref(), &doc.host_path());
            value["target"]["kind"] = json!("end");
        }
        Some(EndPick::Round {
            side,
            diameter,
            thread,
        }) => {
            value["target"] = json!({"kind": "round", "side": side.as_str(),
                                     "diameter": diameter, "threaded": thread.is_some()});
        }
        Some(EndPick::Flat) => value["target"] = json!({"kind": "flat"}),
        None => {}
    }
    value
}

/// The document's methods of this module, as an extension trait
/// (mitcad#777).
pub(crate) trait PipingApi<K: Kernel> {
    fn piping_choices_json(&self, query: ChoicesQuery) -> Result<Value, ApiError>;
    fn piping_ends_json(&self) -> Value;
    fn piping_part_json(&self, occurrence: &str) -> Result<Value, ApiError>;
    fn piping_cells_json(&self) -> Value;
    fn piping_placed_json(&self, made: &PipingPlaced) -> Value;
    fn piping_edited_json(&self, edited: &PipingEdited) -> Value;
}

impl<K: Kernel> PipingApi<K> for Document<K> {
    /// The `build_piping_choices` query.
    fn piping_choices_json(&self, query: ChoicesQuery) -> Result<Value, ApiError> {
        let plan = match query.occurrence {
            Some(occurrence) => {
                if query.at.is_some() || query.flange_set || query.weld_seam {
                    return Err(ApiError(
                        "an edit keeps what the component is joined to: it has no `at`, \
                         `flange_set` or `weld_seam`"
                            .to_owned(),
                    ));
                }
                self.plan_piping_edit(&PipingEdit {
                    occurrence,
                    choice: query.choice,
                    rotate: query.rotate,
                    depth: query.depth,
                    length: query.length,
                    to: query.to,
                    allowed_angle: query.allowed_angle,
                    modeled_threads: query.modeled_threads,
                })?
            }
            None => self.plan_piping(&PipingInput {
                choice: query.choice,
                at: query.at,
                rotate: query.rotate,
                depth: query.depth,
                length: query.length,
                to: query.to,
                allowed_angle: query.allowed_angle,
                flange_set: query.flange_set,
                weld_seam: query.weld_seam,
                modeled_threads: query.modeled_threads.unwrap_or(false),
            })?,
        };
        Ok(plan_json(self, &plan))
    }

    /// The `build_piping_ends` query.
    fn piping_ends_json(&self) -> Value {
        let above = self.host_path();
        // By the components on the way to an end: each is read once.
        let mut placed: BTreeMap<Vec<ComponentUid>, Option<PlacedPiping>> = BTreeMap::new();
        let a = self.assembly();
        let way = |end: &PlacedEnd| -> Vec<ComponentUid> {
            let on_path = end.path.iter().filter_map(|o| a.occurrence(*o));
            on_path
                .map(|o| o.component)
                .chain([end.component])
                .collect()
        };
        let ends: Vec<Value> = self
            .placed_ends()
            .iter()
            .map(|end| {
                let of = placed
                    .entry(way(end))
                    .or_insert_with(|| self.end_piping(end));
                end_json(self, end, of.as_ref(), &above)
            })
            .collect();
        json!({"ends": ends})
    }

    /// The `build_piping_part` query.
    fn piping_part_json(&self, occurrence: &str) -> Result<Value, ApiError> {
        let now = self.piping_now(occurrence)?;
        let to = now.to.as_ref().map(|to| {
            let mut value = json!({"occurrence": path_text(&to.occurrence.0),
                                   "geometry": to.geometry});
            if let GeomRef::Datum(uid) = &to.geometry {
                let end = self.placed_ends().into_iter();
                let mut end = end.filter(|end| end.feature == *uid && end.path == to.occurrence.0);
                value["frame"] = json!(end.next().map(|end| end.spec.name));
            }
            value
        });
        Ok(json!({
            "occurrence": now.occurrence,
            "component": now.component,
            "name": self.assembly().name(now.component),
            "shape": now.shape.as_str(),
            "choice": now.choice,
            "joint": now.joint,
            "rotate": now.rotate,
            "depth": now.depth,
            "length": now.length,
            "to": to,
            "allowed_angle": now.allowed_angle,
            "modeled_threads": now.modeled_threads,
        }))
    }

    /// The `build_piping_cells` query.
    fn piping_cells_json(&self) -> Value {
        let a = self.assembly();
        let cells: Vec<Value> = piping_cells(self)
            .into_iter()
            .map(|cell| {
                // Where it is first seen, from the root.
                let host = a.occurrence(cell.occurrence).map(|o| o.parent);
                let path = host.and_then(|host| a.paths_to(host).into_iter().next());
                let path = path.map(|mut path| {
                    path.push(cell.occurrence);
                    path_text(&path)
                });
                let fasteners: Vec<Value> = cell
                    .fasteners
                    .iter()
                    .map(|f| {
                        json!({"component": f.component, "name": a.name(f.component),
                               "occurrences": f.occurrences, "features": f.features})
                    })
                    .collect();
                json!({
                    "occurrence": cell.occurrence,
                    "path": path,
                    "component": cell.component,
                    "name": a.name(cell.component),
                    "head": cell.head,
                    "joint": cell.joint,
                    "bound_length": cell.run,
                    "welds": cell.welds,
                    "component_features": cell.own,
                    "fasteners": fasteners,
                })
            })
            .collect();
        json!({"cells": cells})
    }

    /// The `build_piping` command's answer.
    fn piping_placed_json(&self, made: &PipingPlaced) -> Value {
        let set: Vec<Value> = made
            .set
            .iter()
            .map(|item| {
                json!({"role": item.role, "component": item.component,
                       "occurrence": item.occurrence,
                       "name": self.assembly().name(item.component)})
            })
            .collect();
        let warnings: Vec<&str> = made
            .instead
            .iter()
            .chain(&made.left_out)
            .map(String::as_str)
            .chain(note_warnings(&made.notes))
            .collect();
        json!({
            "component": made.component,
            "occurrence": made.occurrence,
            "name": self.assembly().name(made.component),
            "joint": made.joint,
            "bound_length": made.run,
            "set": set,
            "welds": made.welds,
            "next": made.next.as_ref().map(|(path, frame)| {
                json!({"occurrence": path_text(path), "frame": frame})
            }),
            "warnings": warnings,
        })
    }

    /// The `build_piping_edit` command's answer.
    fn piping_edited_json(&self, edited: &PipingEdited) -> Value {
        let misfits: Vec<Value> = edited
            .misfits
            .iter()
            .map(|(name, why)| json!({"name": name, "problem": why}))
            .collect();
        let mut warnings: Vec<String> = edited
            .misfits
            .iter()
            .map(|(name, why)| format!("{name} no longer fits and stays joined. {why}"))
            .collect();
        warnings.extend(edited.seams.iter().cloned());
        warnings.extend(note_warnings(&edited.notes).map(str::to_owned));
        json!({
            "component": edited.component,
            "occurrence": edited.occurrence,
            "name": self.assembly().name(edited.component),
            "misfits": misfits,
            "warnings": warnings,
        })
    }
}
