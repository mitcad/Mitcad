// SPDX-License-Identifier: MIT
//! Settings sync (mitcad#1959): the application's settings through the
//! service's sync profiles.
//!
//! - [`catalogue`]: every settings key with its class. Only a *synced* key
//!   is ever sent; a computer's own and secret ones, and a key without a
//!   row, stay.
//! - [`merge`]: the three-way merge by key; this computer's fresh change
//!   wins on a key changed on both sides, an organization's lock always.
//! - [`values`]: a stored value and a document's; per-platform overrides.
//! - [`profile`]: the service's profiles and computers, and a profile's
//!   document with this computer's changes in it.
//! - [`files`]: the user's own templates, materials and print profiles.
//! - [`state`]: what this computer remembers, in a file.
//! - [`sync`]: turning it on, following a profile, one round of sync, and
//!   what the application then applies.
//!
//! **Off until turned on here.** Signing in changes nothing in the state
//! file, and every command that sends settings refuses while the state says
//! off, or was turned on with another account. Only `settings_sync_start`,
//! the user's choice on the Sync page, turns it on.
//!
//! The JSON commands (`core/model-api/src/reference/documents.md`,
//! "MitCad Cloud: settings sync") all start with `settings_`.

pub mod catalogue;
pub mod files;
pub mod merge;
pub mod profile;
pub mod state;
pub mod sync;
pub mod values;

use serde_json::{Map, Value, json};

use crate::api::{flag, optional, strings, text};
use crate::error::{CloudError, Result};
use crate::events::{self, Watching};
use crate::http::Service;

use self::catalogue::{CATEGORIES, Class};
use self::sync::{Ask, Local, Place};

fn service(command: &Value) -> Result<Service> {
    Service::parse(text(command, "service")?)
}

fn place(command: &Value) -> Result<Place> {
    Ok(Place::new(text(command, "state")?))
}

fn local(command: &Value) -> Local {
    let empty = Map::new();
    Local {
        stored: command["values"].as_object().unwrap_or(&empty).clone(),
        // The user's library folder: the one the application set for the
        // model, unless the command names another.
        folder: optional(command, "folder").map_or_else(
            || mitcad_model::print_library::user_library().unwrap_or_default(),
            std::path::PathBuf::from,
        ),
        platform: optional(command, "platform").unwrap_or("").to_owned(),
        device_name: optional(command, "device_name").unwrap_or("").to_owned(),
        app_version: optional(command, "app_version").unwrap_or("").to_owned(),
        labels: command["labels"].as_object().unwrap_or(&empty).clone(),
    }
}

/// Runs a settings command (`settings_…`).
pub fn command(name: &str, command: &Value) -> Result<Value> {
    match name {
        "settings_keys" => Ok(keys(&strings(command, "keys"))),
        "settings_at_default" => Ok(sync::at_default(&local(command))),
        "settings_sync_state" => sync::state_json(&place(command)?, &service(command)?),
        "settings_sync_profiles" => sync::profiles(&service(command)?),
        "settings_sync_preview" => sync::preview(
            &service(command)?,
            &place(command)?,
            &local(command),
            text(command, "profile_id")?,
            optional(command, "base_id"),
            flag(command, "clear_base"),
        ),
        "settings_sync_start" => {
            let service = service(command)?;
            let start = match optional(command, "new_profile") {
                Some(name) => sync::Start::NewProfile(name),
                None => sync::Start::Follow(text(command, "profile_id")?),
            };
            sync::start(&service, &place(command)?, &local(command), start)
        }
        "settings_sync_run" => sync::run(
            &service(command)?,
            &place(command)?,
            &local(command),
            if flag(command, "register") {
                Ask::Register
            } else if flag(command, "followed") {
                Ask::Followed
            } else {
                Ask::Nothing
            },
        ),
        "settings_sync_changed" => {
            sync::changed(&place(command)?, &local(command), flag(command, "files"))
        }
        "settings_sync_take" => sync::take(&place(command)?, &local(command)),
        "settings_sync_stop" => {
            events::stop_for(Watching::Settings, &service(command)?);
            sync::stop(&place(command)?)
        }
        "settings_sync_edit" => sync::edit(&service(command)?, &place(command)?, command),
        "settings_sync_device" => {
            sync::rename_device(&service(command)?, &place(command)?, text(command, "name")?)
        }
        "settings_sync_options" => sync::options(&place(command)?, flag(command, "own_shortcuts")),
        "settings_sync_watch" => sync::watch(&service(command)?, &place(command)?),
        "settings_sync_unwatch" => {
            events::stop_for(Watching::Settings, &service(command)?);
            Ok(json!({}))
        }
        "settings_sync_events" => sync::events(&service(command)?),
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

/// `settings_keys`: which of `keys` are synced, with their category, name
/// and whether they need a restart, and the categories. The others are not
/// told apart: the application reads none of them for the sync.
fn keys(keys: &[String]) -> Value {
    let mut synced = Map::new();
    for key in keys {
        if let Some(rule) = catalogue::rule(key)
            && rule.class == Class::Synced
        {
            synced.insert(
                key.clone(),
                json!({"category": rule.category, "label": rule.label, "restart": rule.restart}),
            );
        }
    }
    let categories: Vec<Value> = CATEGORIES
        .iter()
        .map(|c| json!({"id": c.id, "name": c.name, "default_on": c.default_on}))
        .collect();
    json!({"synced": synced, "categories": categories})
}
