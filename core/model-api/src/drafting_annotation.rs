// SPDX-License-Identifier: MIT
//! Annotation scaling of 2D drafting (mitcad#4901; `reference/drafting.md` "2D
//! drafting", "Annotation scaling"): the commands
//! `drafting_annotation_scale` (the current annotation scale,
//! `$CANNOSCALE`), `drafting_scale_list` (the drawing's scale list) and
//! `drafting_object_scales` (annotative objects' scales), one undo step
//! each, and the query `drafting_scales`. The work is the drafting
//! crate's (`mitcad_drafting::annotation`); a command touches only the
//! entities it names.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::{AnnoScale, Drafting, Handle, ScaleEdit};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingAnnotationCommand {
        "drafting_annotation_scale" => Current {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A scale of the list, by name or ratio (`1:50`).
            scale: String,
        },
        "drafting_scale_list" => List {
            drawing: String,
            /// Scales added, typed `1:25` or `3/8" = 1'-0"`.
            #[serde(default)]
            add: Vec<String>,
            /// Scales taken out, by name.
            #[serde(default)]
            remove: Vec<String>,
            /// The standard list of the drawing's measurement back first.
            #[serde(default)]
            reset: bool,
        },
        "drafting_object_scales" => Objects {
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            handles: Vec<Handle>,
            /// Makes them annotative at the current scale, or not.
            #[serde(default)]
            annotative: Option<bool>,
            /// Scales of the list added to them.
            #[serde(default)]
            add: Vec<String>,
            /// Scales taken from them.
            #[serde(default)]
            remove: Vec<String>,
            /// Every representation back at its default one's place.
            #[serde(default)]
            reset_positions: bool,
        },
    }
}

/// The `drafting_scales` query: a drawing's scale list and current scale.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingScalesQuery {
    drawing: String,
}

fn err(text: impl Into<String>) -> ApiError {
    ApiError(text.into())
}

/// A scale as the answers give it.
fn scale_json(s: &AnnoScale) -> Value {
    json!({"name": s.name, "paper": s.paper, "drawing": s.drawing, "factor": s.factor()})
}

/// The scale list and the current scale of a drawing's drafting.
fn scales_json(d: &Drafting) -> Value {
    let list: Vec<Value> = d
        .scale_list()
        .iter()
        .map(|e| scale_json(&e.scale))
        .collect();
    json!({
        "scales": list,
        "current": scale_json(&d.current_scale()),
        "own_list": !d.tables.scales.is_empty(),
    })
}

/// Changes a drawing's drafting as one undo step: `edit` on a copy, its
/// result with `drawing` added.
fn change<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    label: impl FnOnce(&Drawing) -> String,
    edit: impl FnOnce(&mut Drawing) -> Result<Value, ApiError>,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let label = label(old);
    let mut changed = old.clone();
    let mut result = edit(&mut changed)?;
    doc.set_drawing(uid, label, changed)?;
    if let Value::Object(fields) = &mut result {
        fields.insert("drawing".to_owned(), json!(uid));
    }
    Ok(result)
}

/// What a scale edit of entities did, added up.
fn add_edit(total: &mut ScaleEdit, edit: ScaleEdit) {
    total.changed += edit.changed;
    total.skipped += edit.skipped;
}

/// Runs a command of the family as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingAnnotationCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingAnnotationCommand::Current { drawing, scale } => change(
            doc,
            &drawing,
            |d| format!("Change the annotation scale of {}", d.name),
            |d| {
                let drafting = d.drafting_mut().map_err(ApiError)?;
                drafting.set_annotation_scale(&scale).map_err(err)?;
                Ok(scales_json(drafting))
            },
        ),
        DraftingAnnotationCommand::List {
            drawing,
            add,
            remove,
            reset,
        } => change(
            doc,
            &drawing,
            |d| format!("Edit the scale list of {}", d.name),
            |d| {
                if add.is_empty() && remove.is_empty() && !reset {
                    return Err(err("drafting_scale_list changes nothing"));
                }
                let drafting = d.drafting_mut().map_err(ApiError)?;
                if reset {
                    drafting.reset_scale_list();
                }
                for typed in &add {
                    let scale = AnnoScale::parse(typed).ok_or_else(|| {
                        err(format!(
                            "{typed} is no scale: paper to drawing units, as 1:25 or \
                             3/8\" = 1'-0\""
                        ))
                    })?;
                    drafting.add_list_scale(scale).map_err(err)?;
                }
                for name in &remove {
                    drafting.remove_list_scale(name).map_err(err)?;
                }
                Ok(scales_json(drafting))
            },
        ),
        DraftingAnnotationCommand::Objects {
            drawing,
            sheet,
            handles,
            annotative,
            add,
            remove,
            reset_positions,
        } => {
            let n = handles.len();
            change(
                doc,
                &drawing,
                |d| {
                    let entities = match n {
                        1 => "an entity".to_owned(),
                        n => format!("{n} entities"),
                    };
                    format!("Change the annotation scales of {entities} of {}", d.name)
                },
                |d| {
                    if handles.is_empty() {
                        return Err(err("drafting_object_scales needs handles"));
                    }
                    if annotative.is_none()
                        && add.is_empty()
                        && remove.is_empty()
                        && !reset_positions
                    {
                        return Err(err("drafting_object_scales changes nothing"));
                    }
                    // A sheet's paper space made when it has none yet.
                    d.space_mut(sheet).map_err(ApiError)?;
                    let id = d.space_id(sheet).map_err(ApiError)?;
                    let drafting = d.drafting_mut().map_err(ApiError)?;
                    let mut total = ScaleEdit::default();
                    if let Some(on) = annotative {
                        let edit = drafting.set_annotative(&id, &handles, on).map_err(err)?;
                        add_edit(&mut total, edit);
                    }
                    if !add.is_empty() {
                        let edit = drafting
                            .add_object_scales(&id, &handles, &add)
                            .map_err(err)?;
                        add_edit(&mut total, edit);
                    }
                    if !remove.is_empty() {
                        let edit = drafting
                            .remove_object_scales(&id, &handles, &remove)
                            .map_err(err)?;
                        add_edit(&mut total, edit);
                    }
                    if reset_positions {
                        let edit = drafting
                            .reset_annotation_positions(&id, &handles)
                            .map_err(err)?;
                        add_edit(&mut total, edit);
                    }
                    let entities: Vec<Value> = handles
                        .iter()
                        .filter_map(|h| drafting.space(&id)?.get(*h))
                        .map(|e| {
                            let scales: Vec<&str> = e
                                .common
                                .annotative
                                .as_deref()
                                .map(|a| a.scales.iter().map(|r| r.scale.name.as_str()).collect())
                                .unwrap_or_default();
                            json!({
                                "handle": e.handle,
                                "annotative": e.common.annotative.is_some(),
                                "scales": scales,
                            })
                        })
                        .collect();
                    Ok(json!({
                        "changed": total.changed,
                        "skipped": total.skipped,
                        "entities": entities,
                    }))
                },
            )
        }
    }
}

/// Runs the `drafting_scales` query: the scale list (a drawing without
/// drafting yet: the standard metric one) and the current scale.
pub(crate) fn scales<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingScalesQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let fresh;
    let drafting = match drawing.drafting.get() {
        Some(d) => d,
        None => {
            fresh = Drafting::new();
            &fresh
        }
    };
    let mut answer = scales_json(drafting);
    answer["drawing"] = json!(drawing.uid);
    Ok(answer)
}
