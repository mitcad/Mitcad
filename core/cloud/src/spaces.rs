// SPDX-License-Identifier: MIT
//! The account's spaces and reorganizing in them (mitcad#2336, the Start
//! page's groups): the spaces with the account's plan and each space's
//! storage, and the changes made from the app: a project or folder
//! renamed, moved (several at once), made private or public, deleted (into
//! the service's trash) and restored, a folder made, and a project's copy
//! downloaded as a plain local folder.
//!
//! Each command names its service (`service`). The listing of a space root
//! or folder is the `children` command's. The service's rules apply: a
//! move or rename needs the Manager role, a name already in the target is
//! refused (`name_taken`), and a private project in a personal space is
//! refused, with `always_public` while the service runs without paid plans,
//! else `pro_required` without Pro. A move keeps the project's history,
//! rights and links: only its `parent_id` changes.

use std::path::Path;

use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::Service;
use crate::session;
use crate::types::Usage;
use crate::workcopy;

/// The longest description of a project the service takes.
pub const MAX_DESCRIPTION: usize = 20_000;

fn text<'a>(command: &'a Value, name: &str) -> Result<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| CloudError::invalid(format!("the command needs \"{name}\"")))
}

fn service_of(command: &Value) -> Result<Service> {
    Service::parse(text(command, "service")?)
}

/// A name for a folder or project: trimmed, not empty, without a slash, at
/// most 200 characters (as `create_project` takes it).
fn checked_name(command: &Value) -> Result<String> {
    let name = text(command, "name")?.trim().to_owned();
    if name.is_empty() || name.chars().count() > 200 || name.contains('/') {
        return Err(CloudError::invalid("the name needs to be without a slash"));
    }
    Ok(name)
}

/// Runs one of the commands.
pub fn command(name: &str, command: &Value) -> Result<Value> {
    let service = service_of(command)?;
    match name {
        "spaces" => spaces(&service),
        "resource_rename" => {
            let id = text(command, "id")?.to_owned();
            let new_name = checked_name(command)?;
            let resource = session::with_api(&service, |api| {
                api.update_resource(&id, json!({"name": new_name}))
            })?;
            Ok(json!({"resource": resource}))
        }
        "resource_move" => move_resources(&service, command),
        "folder_create" => {
            let parent = text(command, "parent_id")?.to_owned();
            let folder_name = checked_name(command)?;
            let folder = session::with_api(&service, |api| {
                api.create_resource(&parent, "folder", &folder_name)
            })?;
            Ok(json!({"resource": folder}))
        }
        // A project's description (mitcad-cloud#55, mitcad#2387): its
        // page's in the Community; empty clears it.
        "resource_description" => {
            let id = text(command, "id")?.to_owned();
            let description = command
                .get("description")
                .and_then(Value::as_str)
                .ok_or_else(|| CloudError::invalid("the command needs \"description\""))?
                .trim()
                .to_owned();
            if description.chars().count() > MAX_DESCRIPTION {
                return Err(CloudError::invalid(format!(
                    "a description takes at most {MAX_DESCRIPTION} characters"
                )));
            }
            let resource = session::with_api(&service, |api| {
                api.update_resource(&id, json!({"description": description}))
            })?;
            Ok(json!({"resource": resource}))
        }
        // A project's or a design's tags, the whole list replaced
        // (mitcad-cloud#52, #55); the service normalizes them.
        "resource_tags" => {
            let id = text(command, "id")?.to_owned();
            let tags: Vec<String> = command
                .get("tags")
                .and_then(Value::as_array)
                .ok_or_else(|| CloudError::invalid("the command needs \"tags\""))?
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            let resource = session::with_api(&service, |api| {
                api.update_resource(&id, json!({"tags": tags}))
            })?;
            Ok(json!({"resource": resource}))
        }
        "tags_suggest" => {
            let q = command
                .get("q")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let found = session::with_api(&service, |api| api.suggest_tags(&q))?;
            Ok(json!({"tags": found}))
        }
        "resource_delete" => {
            let id = text(command, "id")?.to_owned();
            session::with_api(&service, |api| api.delete_resource(&id))?;
            Ok(json!({"deleted": id}))
        }
        // Undo of a delete: back from the service's trash with what went
        // with it (mitcad#2386).
        "resource_restore" => {
            let id = text(command, "id")?.to_owned();
            let resource = session::with_api(&service, |api| api.restore_resource(&id))?;
            Ok(json!({"resource": resource}))
        }
        "resource_private" => {
            let id = text(command, "id")?.to_owned();
            let private = command
                .get("private")
                .and_then(Value::as_bool)
                .ok_or_else(|| CloudError::invalid("the command needs \"private\""))?;
            let mut body = json!({"private": private});
            // Made public: the licence it is public under.
            if let Some(licence) = command
                .get("licence")
                .and_then(Value::as_str)
                .filter(|l| !l.is_empty())
            {
                body["licence"] = json!(licence);
            } else if !private {
                return Err(CloudError::invalid(
                    "a project made public needs its licence",
                ));
            }
            let resource =
                session::with_api(&service, |api| api.update_resource(&id, body.clone()))?;
            Ok(json!({"resource": resource}))
        }
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

/// The spaces the account belongs to (the personal one first, as the
/// service lists them), each with its storage, and the account's plan.
fn spaces(service: &Service) -> Result<Value> {
    let (spaces, account_usage, others) = session::with_api(service, |api| {
        let spaces = api.spaces()?;
        // The usage is shown where it can be read; a refusal leaves it out.
        let account_usage = api.account_usage().ok();
        let others: Vec<Option<Usage>> = spaces
            .iter()
            .map(|space| {
                if space.kind == "personal" {
                    None
                } else {
                    api.space_usage(&space.id).ok()
                }
            })
            .collect();
        Ok((spaces, account_usage, others))
    })?;
    let plan = account_usage
        .as_ref()
        .map(|usage| usage.plan.clone())
        .unwrap_or_default();
    let listed: Vec<Value> = spaces
        .iter()
        .zip(others)
        .map(|(space, other)| {
            let usage = if space.kind == "personal" {
                account_usage
                    .as_ref()
                    .and_then(|usage| usage.personal_space.clone())
            } else {
                other
            };
            let mut value = json!(space);
            value["usage"] = json!(usage);
            value
        })
        .collect();
    let info = session::info(service);
    Ok(json!({"account": info.account, "plan": plan, "spaces": listed}))
}

/// Moves each of `ids` into `parent_id`, in order. The first refusal ends
/// it: when nothing moved yet it is the command's failure, else the answer
/// lists what moved and the refusal (`refused`), so that the app can say
/// both and undo what moved.
fn move_resources(service: &Service, command: &Value) -> Result<Value> {
    let parent = text(command, "parent_id")?.to_owned();
    let ids: Vec<String> = command
        .get("ids")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        return Err(CloudError::invalid("the command needs \"ids\""));
    }
    let mut moved = Vec::new();
    for id in &ids {
        if *id == parent {
            return Err(CloudError::invalid("a folder cannot go into itself"));
        }
        let step = session::with_api(service, |api| {
            let before = api.resource(id)?;
            let after = api.update_resource(id, json!({"parent_id": parent}))?;
            Ok((before, after))
        });
        match step {
            Ok((before, after)) => moved.push(json!({
                "id": id, "name": before.name, "from": before.parent_id, "resource": after,
            })),
            Err(error) if moved.is_empty() => return Err(error),
            Err(error) => {
                return Ok(json!({"moved": moved, "refused": {"id": id, "error": error}}));
            }
        }
    }
    Ok(json!({"moved": moved, "refused": null}))
}

/// A downloaded copy: the working copy's state is removed, so that the
/// folder is a plain local project that nothing uploads.
pub(crate) fn detach(root: &Path) -> Result<()> {
    let state = root.join(workcopy::STATE_FILE);
    match std::fs::remove_file(&state) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(CloudError::new(
            ErrorClass::Other,
            format!("the copy keeps its MitCad Cloud state: {error}"),
        )),
    }
}
