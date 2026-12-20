// SPDX-License-Identifier: MIT
//! Annotation scaling on the command line (mitcad#4901), by the commands'
//! established names: `CANNOSCALE` sets the current annotation scale
//! (transparent), `OBJECTSCALE` adds and deletes scales of selected
//! annotative objects, `AIOBJECTSCALEADD` and `AIOBJECTSCALEREMOVE` add
//! and remove the current scale, `ANNORESET` puts every representation
//! back at its default place and `SCALELISTEDIT` edits the scale list.
//! The work is [`crate::annotation`]'s; each command touches only the
//! objects selected.

use super::{Ask, Command, Context, Request, Step, Value};
use crate::annotation::{AnnoScale, ScaleEdit};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// The refusal when a selection's objects took nothing.
const NONE_CHANGED: &str =
    "None of the objects selected changed: they are not annotative, or have that scale already.";

/// A selection given, refused when empty.
fn selection(handles: Vec<Handle>) -> Result<Vec<Handle>, String> {
    if handles.is_empty() {
        return Err("Select at least one object in the view.".to_string());
    }
    Ok(handles)
}

/// Refused when nothing changed.
fn changed(edit: ScaleEdit) -> Result<(), String> {
    if edit.changed == 0 {
        return Err(NONE_CHANGED.to_string());
    }
    Ok(())
}

/// The command `cannoscale`: the current annotation scale.
pub struct AnnotationScaleCommand;

/// A new run of Annotation Scale.
pub fn make_annotation_scale() -> Box<dyn Command> {
    Box::new(AnnotationScaleCommand)
}

impl Command for AnnotationScaleCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Text, "Annotation scale")
            .default(Value::Text(drafting.current_scale().name))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match value {
            Value::Text(text) => {
                cx.drafting.set_annotation_scale(&text)?;
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Type a scale of the scale list, as 1:50.".to_string()),
        }
    }
}

/// The command `objectscale`: annotative objects, Add or Delete, then
/// scales one by one until Enter.
#[derive(Default)]
pub struct ObjectScaleCommand {
    handles: Option<Vec<Handle>>,
    adding: Option<bool>,
}

/// A new run of Object Scale.
pub fn make_object_scale() -> Box<dyn Command> {
    Box::<ObjectScaleCommand>::default()
}

impl Command for ObjectScaleCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match (&self.handles, self.adding) {
            (None, _) => Request::new(Ask::Selection, "Select annotative objects"),
            (Some(_), None) => Request::new(Ask::Choice, "Add or delete scales")
                .option("add", "Add")
                .option("delete", "Delete"),
            (Some(_), Some(true)) => Request::new(Ask::Text, "Scale to add"),
            (Some(_), Some(false)) => Request::new(Ask::Text, "Scale to delete"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if value == Value::Enter {
            return Ok(Step::Done);
        }
        let Some(handles) = self.handles.clone() else {
            return match value {
                Value::Selection(handles) => {
                    self.handles = Some(selection(handles)?);
                    Ok(Step::Next)
                }
                _ => Err("Select the objects in the view.".to_string()),
            };
        };
        let Some(adding) = self.adding else {
            return match value {
                Value::Option(id) => {
                    self.adding = Some(id == "add");
                    Ok(Step::Next)
                }
                _ => Err("Choose Add or Delete.".to_string()),
            };
        };
        let Value::Text(name) = value else {
            return Err("Type a scale of the scale list, as 1:50.".to_string());
        };
        let names = [name];
        let edit = if adding {
            cx.drafting.add_object_scales(cx.space, &handles, &names)?
        } else {
            cx.drafting
                .remove_object_scales(cx.space, &handles, &names)?
        };
        changed(edit)?;
        Ok(Step::Next)
    }
}

/// The commands `aiobjectscaleadd` and `aiobjectscaleremove`: the current
/// annotation scale added to or removed from the objects selected.
pub struct CurrentScaleCommand {
    adding: bool,
}

/// A new run of Add Current Scale.
pub fn make_add_current_scale() -> Box<dyn Command> {
    Box::new(CurrentScaleCommand { adding: true })
}

/// A new run of Remove Current Scale.
pub fn make_remove_current_scale() -> Box<dyn Command> {
    Box::new(CurrentScaleCommand { adding: false })
}

impl Command for CurrentScaleCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Selection, "Select annotative objects")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match value {
            Value::Selection(handles) => {
                let handles = selection(handles)?;
                let names = [cx.drafting.current_scale().name];
                let edit = if self.adding {
                    cx.drafting.add_object_scales(cx.space, &handles, &names)?
                } else {
                    cx.drafting
                        .remove_object_scales(cx.space, &handles, &names)?
                };
                changed(edit)?;
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Select the objects in the view.".to_string()),
        }
    }
}

/// The command `annoreset`: the objects' representations back at their
/// default places.
pub struct AnnotationResetCommand;

/// A new run of Reset Annotation Positions.
pub fn make_annotation_reset() -> Box<dyn Command> {
    Box::new(AnnotationResetCommand)
}

impl Command for AnnotationResetCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Selection, "Select annotative objects")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match value {
            Value::Selection(handles) => {
                let handles = selection(handles)?;
                cx.drafting.reset_annotation_positions(cx.space, &handles)?;
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Select the objects in the view.".to_string()),
        }
    }
}

/// The command `scalelistedit`: Add, Delete or Reset the scale list;
/// scales added or deleted one by one until Enter.
#[derive(Default)]
pub struct ScaleListCommand {
    action: Option<String>,
}

/// A new run of Scale List.
pub fn make_scale_list() -> Box<dyn Command> {
    Box::<ScaleListCommand>::default()
}

impl Command for ScaleListCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.action.as_deref() {
            None => Request::new(Ask::Choice, "Edit the scale list")
                .option("add", "Add")
                .option("delete", "Delete")
                .option("reset", "Reset"),
            Some("add") => Request::new(Ask::Text, "Scale to add, as 1:25"),
            Some(_) => Request::new(Ask::Text, "Scale to delete"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let action = self.action.clone();
        match (value, action.as_deref()) {
            (Value::Option(id), None) => {
                if id == "reset" {
                    cx.drafting.reset_scale_list();
                    return Ok(Step::Done);
                }
                self.action = Some(id);
                Ok(Step::Next)
            }
            (Value::Text(text), Some("add")) => {
                let scale = AnnoScale::parse(&text).ok_or_else(|| {
                    format!(
                        "“{}” is no scale: type paper to drawing units, as 1:25.",
                        text.trim()
                    )
                })?;
                cx.drafting.add_list_scale(scale)?;
                Ok(Step::Next)
            }
            (Value::Text(text), Some(_)) => {
                cx.drafting.remove_list_scale(&text)?;
                Ok(Step::Next)
            }
            (Value::Enter, _) => Ok(Step::Done),
            (_, None) => Err("Choose Add, Delete or Reset.".to_string()),
            _ => Err("Type a scale.".to_string()),
        }
    }
}
