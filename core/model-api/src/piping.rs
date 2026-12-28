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
use mitcad_model::ids::ComponentUid;
use mitcad_model::internal::joints::frame_parts;
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, EndPick, MountAt, PlacedEnd, PlacedPiping};
use mitcad_model_build::piping_choice::{PipingChoice, Tile, size_name_of};
use mitcad_model_build::prelude::*;
use mitcad_model_build::{
    PipingEdit, PipingEdited, PipingInput, PipingInsert, PipingPlaced, PipingPlan,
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
    flange_set: bool,
    weld_seam: bool,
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

/// A pipe end of the design.
fn end_json<K: Kernel>(
    doc: &Document<K>,
    end: &PlacedEnd,
    placed: Option<&PlacedPiping>,
    host: &Transform,
) -> Value {
    let mut value = json!({
        "occurrence": path_text(&end.path),
        "path_name": doc.assembly().path_name(&end.path),
        "component": end.component,
        "frame": end.spec.name,
        "feature": end.feature,
        "free": end.free,
        "size": size_name_of(&end.spec),
        "at": frame_json(&host.after(&end.at)),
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
    }
    value
}

/// What the choices come to.
fn plan_json<K: Kernel>(doc: &Document<K>, plan: &PipingPlan) -> Value {
    let host = doc.host_world();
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
        "notes": chosen.notes.iter().map(|note| note.text()).collect::<Vec<_>>(),
        // `base`: where 0 is, from the target's x axis about its z.
        "rotate": {"value": plan.rotate, "base": plan.base, "step": plan.steps.0,
                   "fine": plan.steps.1},
        "depth": null,
        "length": null,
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
        }
    }
    match &plan.target {
        Some(EndPick::End(end)) => {
            let placed = doc.end_piping(end);
            value["target"] = end_json(doc, end, placed.as_ref(), &host);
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
                })?
            }
            None => self.plan_piping(&PipingInput {
                choice: query.choice,
                at: query.at,
                rotate: query.rotate,
                depth: query.depth,
                length: query.length,
                to: query.to,
                flange_set: query.flange_set,
                weld_seam: query.weld_seam,
            })?,
        };
        Ok(plan_json(self, &plan))
    }

    /// The `build_piping_ends` query.
    fn piping_ends_json(&self) -> Value {
        let host = self.host_world();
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
                end_json(self, end, of.as_ref(), &host)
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
        }))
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
            .left_out
            .iter()
            .map(String::as_str)
            .chain(made.notes.iter().map(|note| note.text()))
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
        warnings.extend(edited.notes.iter().map(|note| note.text().to_owned()));
        json!({
            "component": edited.component,
            "occurrence": edited.occurrence,
            "name": self.assembly().name(edited.component),
            "misfits": misfits,
            "warnings": warnings,
        })
    }
}
