// SPDX-License-Identifier: MIT
//! Rights… (A11): who has access to a file or the project and why, and a
//! grant added or removed as the user's role allows. The service computes
//! the effective roles; the client only shows them and asks for changes
//! (a Manager's), and the service refuses what the role does not allow.

use std::path::Path;

use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::session;
use crate::types::Role;
use crate::workcopy::WorkingCopy;

fn resource_of(copy: &WorkingCopy, command: &Value) -> Result<String> {
    match command
        .get("path")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
    {
        Some(path) => copy.file_id(path),
        None => copy
            .state
            .project_id
            .clone()
            .ok_or_else(|| CloudError::invalid("a file shared alone has no project to show")),
    }
}

fn role_of(text: &str) -> Result<Role> {
    serde_json::from_value(json!(text))
        .map_err(|_| CloudError::invalid("not a role: viewer, reader, editor or manager"))
}

pub(crate) fn command(name: &str, command: &Value) -> Result<Value> {
    let root = command
        .get("root")
        .and_then(Value::as_str)
        .ok_or_else(|| CloudError::invalid("the command needs \"root\""))?;
    let copy = WorkingCopy::find(Path::new(root))?;
    let service = copy.service()?;
    let resource = resource_of(&copy, command)?;
    match name {
        "access" => {
            let (described, report, grants) = session::with_api(&service, |api| {
                let described = api.resource(&resource)?;
                let report = api.access(&resource)?;
                // The grants set on the resource itself, which a Manager
                // can remove; others see the report only.
                let grants = if described.access.is_some_and(Role::can_manage) {
                    api.grants(&resource)?
                } else {
                    Vec::new()
                };
                Ok((described, report, grants))
            })?;
            Ok(
                json!({"resource": described, "role": described.access, "access": report,
                      "grants": grants, "can_manage": described.access.is_some_and(Role::can_manage)}),
            )
        }
        "grant_add" => {
            let email = command
                .get("email")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|e| e.contains('@') && e.len() <= 254)
                .ok_or_else(|| {
                    CloudError::new(ErrorClass::BadRequest, "the person needs an e-mail address")
                })?;
            let role = role_of(
                command
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("reader"),
            )?;
            let grant = session::with_api(&service, |api| {
                api.create_grant(
                    &resource,
                    json!({"subject_kind": "account", "subject_email": email, "role": role}),
                )
            })?;
            Ok(json!({"grant": grant}))
        }
        _ => {
            let grant = command
                .get("grant_id")
                .and_then(Value::as_str)
                .ok_or_else(|| CloudError::invalid("the command needs \"grant_id\""))?;
            session::with_api(&service, |api| api.delete_grant(grant))?;
            Ok(json!({"removed": grant}))
        }
    }
}
