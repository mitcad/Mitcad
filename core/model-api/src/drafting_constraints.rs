// SPDX-License-Identifier: MIT
//! Optional constraints of a drawing's 2D drafting (mitcad#4753;
//! `reference/drafting.md` "2D drafting: constraints"): the commands
//! `drafting_add_constraint`, `drafting_edit_constraint`,
//! `drafting_delete_constraints` and `drafting_convert_dimensions`, each
//! one undo step, and the query `drafting_constraints`. The work is the
//! drafting crate's (`mitcad_drafting::constraint`): only the entities a
//! constraint holds go to the solver, group by group; dimensional
//! constraints' expressions read the design's parameters.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::constraint::{
    self, Constraint, Form, GroupStatus, Kind, NewConstraint, Ref,
};
use mitcad_model::drafting::dimension::style_edit::style_named;
use mitcad_model::drafting::{Drafting, Handle, SpaceId};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingConstraintCommand {
        "drafting_add_constraint" => Add {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            kind: Kind,
            /// The parts it holds: each an entity's handle and its part
            /// (`start`, `end`, `middle`, `center`, `vertex N`, `segment
            /// N`; left out, the entity itself).
            refs: Vec<Ref>,
            /// A dimensional one's value or expression; left out, its value
            /// as drawn.
            #[serde(default)]
            expression: Option<String>,
            /// A dimensional one's name; left out, the next free one.
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            form: Option<Form>,
            /// An annotational one's dimension style, by name or handle.
            #[serde(default)]
            style: Option<String>,
            #[serde(default)]
            text_at: Option<[f64; 2]>,
        },
        "drafting_edit_constraint" => Edit {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The constraint, by handle or (a dimensional one) name.
            constraint: String,
            #[serde(default)]
            expression: Option<String>,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            form: Option<Form>,
            #[serde(default)]
            style: Option<String>,
            #[serde(default)]
            text_at: Option<[f64; 2]>,
        },
        "drafting_delete_constraints" => Delete {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// Constraints by handle or name.
            #[serde(default)]
            constraints: Vec<String>,
            /// Entities whose every constraint goes.
            #[serde(default)]
            entities: Vec<Handle>,
        },
        "drafting_convert_dimensions" => Convert {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// Associative dimensions, by handle.
            dimensions: Vec<Handle>,
        },
    }
}

/// The `drafting_constraints` query: a space's constraints and how their
/// groups stand.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingConstraintsQuery {
    drawing: String,
    #[serde(default)]
    sheet: Option<usize>,
    /// Only the groups of these entities; left out, every group.
    #[serde(default)]
    entities: Vec<Handle>,
}

fn err(text: impl Into<String>) -> ApiError {
    ApiError(text.into())
}

/// A constraint as the API gives it.
fn constraint_json(c: &Constraint) -> Value {
    serde_json::to_value(c).unwrap_or(Value::Null)
}

fn groups_json(groups: &[GroupStatus]) -> Value {
    serde_json::to_value(groups).unwrap_or(Value::Null)
}

/// A dimension style by name or handle.
fn style_of(drafting: &Drafting, text: Option<&str>) -> Result<Option<Handle>, ApiError> {
    match text {
        None => Ok(None),
        Some(t) => style_named(drafting, t)
            .map(Some)
            .ok_or_else(|| err(format!("the drawing has no dimension style {t}"))),
    }
}

/// A constraint of a space by handle or name.
fn found(drafting: &Drafting, space: &SpaceId, text: &str) -> Result<Handle, ApiError> {
    constraint::find(drafting, space, text)
        .ok_or_else(|| err(format!("the space has no constraint {text}")))
}

/// Runs a command of the family as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingConstraintCommand,
) -> Result<Value, ApiError> {
    let (drawing, sheet) = match &command {
        DraftingConstraintCommand::Add { drawing, sheet, .. }
        | DraftingConstraintCommand::Edit { drawing, sheet, .. }
        | DraftingConstraintCommand::Delete { drawing, sheet, .. }
        | DraftingConstraintCommand::Convert { drawing, sheet, .. } => (drawing.clone(), *sheet),
    };
    let old = doc.find_drawing(&drawing)?;
    let uid = old.uid;
    let drawing_name = old.name.clone();
    let mut changed: Drawing = old.clone();
    changed.space_mut(sheet).map_err(ApiError)?;
    let space = changed.space_id(sheet).map_err(ApiError)?;
    let parameters = doc.parameters().table();
    let d = changed.drafting_for_commands().map_err(ApiError)?;
    let (label, out) = match command {
        DraftingConstraintCommand::Add {
            kind,
            refs,
            expression,
            name,
            form,
            style,
            text_at,
            ..
        } => {
            let new = NewConstraint {
                expression,
                name,
                form: form.unwrap_or_default(),
                style: style_of(d, style.as_deref())?,
                text_at,
                ..NewConstraint::new(kind, refs)
            };
            let handle = constraint::add(d, &space, new, parameters).map_err(err)?;
            let c = d
                .constraints
                .get(handle)
                .map(|c| constraint_json(c.as_ref()));
            let groups = constraint::status(d, &space, Some(&[handle_entity(d, handle)][..]));
            (
                format!("Add {} constraint to {drawing_name}", kind.name()),
                json!({
                    "drawing": uid,
                    "constraint": c,
                    "groups": groups_json(&groups),
                }),
            )
        }
        DraftingConstraintCommand::Edit {
            constraint: text,
            expression,
            name,
            form,
            style,
            text_at,
            ..
        } => {
            let handle = found(d, &space, &text)?;
            if expression.is_none()
                && name.is_none()
                && form.is_none()
                && style.is_none()
                && text_at.is_none()
            {
                return Err(err(
                    "drafting_edit_constraint changes nothing: give expression, name, form, \
                     style or text_at",
                ));
            }
            if let Some(name) = &name {
                constraint::rename(d, handle, name).map_err(err)?;
            }
            if let Some(text) = &expression {
                constraint::set_expression(d, handle, text, parameters).map_err(err)?;
            }
            if form.is_some() || style.is_some() || text_at.is_some() {
                let current = d
                    .constraints
                    .get(handle)
                    .and_then(|c| c.dimensional.as_ref().map(|dim| dim.form))
                    .unwrap_or_default();
                let style = style_of(d, style.as_deref())?;
                constraint::set_form(d, handle, form.unwrap_or(current), style, text_at)
                    .map_err(err)?;
            }
            let c = d
                .constraints
                .get(handle)
                .map(|c| constraint_json(c.as_ref()));
            let groups = constraint::status(d, &space, Some(&[handle_entity(d, handle)][..]));
            (
                format!("Edit constraint of {drawing_name}"),
                json!({
                    "drawing": uid,
                    "constraint": c,
                    "groups": groups_json(&groups),
                }),
            )
        }
        DraftingConstraintCommand::Delete {
            constraints,
            entities,
            ..
        } => {
            if constraints.is_empty() && entities.is_empty() {
                return Err(err(
                    "drafting_delete_constraints deletes nothing: give constraints or entities",
                ));
            }
            let mut handles = Vec::with_capacity(constraints.len());
            for text in &constraints {
                handles.push(found(d, &space, text)?);
            }
            let mut removed = constraint::remove(d, &handles);
            removed += constraint::remove_on(d, &space, &entities);
            (
                format!("Delete constraints of {drawing_name}"),
                json!({"drawing": uid, "removed": removed}),
            )
        }
        DraftingConstraintCommand::Convert { dimensions, .. } => {
            if dimensions.is_empty() {
                return Err(err(
                    "drafting_convert_dimensions converts nothing: give dimensions",
                ));
            }
            let mut made = Vec::with_capacity(dimensions.len());
            for h in &dimensions {
                let handle = constraint::from_dimension(d, &space, *h, parameters).map_err(err)?;
                if let Some(c) = d.constraints.get(handle) {
                    made.push(constraint_json(c));
                }
            }
            (
                format!("Convert dimensions of {drawing_name}"),
                json!({"drawing": uid, "constraints": made}),
            )
        }
    };
    doc.set_drawing(uid, label, changed)?;
    Ok(out)
}

/// An entity a constraint holds, for its group; NONE when it is gone.
fn handle_entity(d: &Drafting, constraint: Handle) -> Handle {
    d.constraints
        .get(constraint)
        .and_then(|c| c.refs.first().map(|r| r.entity))
        .unwrap_or(Handle::NONE)
}

/// Runs `drafting_constraints`: the constraints of a space (or of the
/// groups of some of its entities) and how each group stands.
pub(crate) fn constraints<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingConstraintsQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let space = drawing.space_id(query.sheet).map_err(ApiError)?;
    let Some(d) = drawing.drafting.get() else {
        return Ok(json!({"drawing": drawing.uid, "constraints": [], "groups": []}));
    };
    let groups = if query.entities.is_empty() {
        constraint::status(d, &space, None)
    } else {
        constraint::status(d, &space, Some(query.entities.as_slice()))
    };
    let listed: Vec<Value> = groups
        .iter()
        .flat_map(|g| g.constraints.iter())
        .filter_map(|h| d.constraints.get(*h).map(|c| constraint_json(c.as_ref())))
        .collect();
    Ok(json!({
        "drawing": drawing.uid,
        "constraints": listed,
        "groups": groups_json(&groups),
    }))
}
