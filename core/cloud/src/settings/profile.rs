// SPDX-License-Identifier: MIT
//! The service's settings profiles as the application needs them
//! (mitcad#1959; `api/openapi.yaml`, `/sync/…`) and a profile's document:
//! what an organization's profile under it means, and this computer's
//! changes written into it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::catalogue::{self, Class};
use super::files::{FileMap, FileRef};
use super::merge::{Values, is_locked};
use super::values::{platform_key, split_platform_key};
use crate::error::Result;
use crate::http::{Service, segment};
use crate::session;

/// The organization profile a personal one is based on (`SyncBase`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Base {
    pub id: String,
    pub name: Option<String>,
    pub available: bool,
}

/// A profile (`SyncProfile`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// `account` or `organisation`.
    pub owner: String,
    pub organisation_name: Option<String>,
    pub is_default: bool,
    pub layer: bool,
    pub base: Option<Base>,
    pub categories: Vec<String>,
    pub locked_keys: Vec<String>,
    pub head_version: i64,
    pub role: String,
    pub devices: i64,
    pub space_id: String,
    pub updated_at: String,
}

/// A computer (`SyncDevice`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub profile_id: Option<String>,
    pub profile_name: Option<String>,
    pub layer: bool,
    pub current: bool,
    pub last_sync_at: Option<String>,
}

/// A file of the effective settings, from the profile that has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectiveFile {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    pub profile_id: String,
}

/// What a computer applies for a profile (`SyncEffective`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effective {
    pub profile: Profile,
    pub own_version: i64,
    pub base: Option<Base>,
    pub values: Map<String, Value>,
    pub files: Vec<EffectiveFile>,
    pub locked_keys: Vec<String>,
}

impl Effective {
    /// Nobody saved anything in the profile or under it yet.
    pub fn is_empty(&self) -> bool {
        self.own_version == 0 && self.values.is_empty() && self.files.is_empty()
    }

    /// The organization's profile under it, while the user may use it.
    pub fn organization(&self) -> Option<&Base> {
        self.base.as_ref().filter(|base| base.available)
    }

    pub fn file_map(&self) -> FileMap {
        self.files
            .iter()
            .map(|file| {
                (
                    file.path.clone(),
                    FileRef {
                        sha256: file.sha256.clone(),
                        size: file.size,
                    },
                )
            })
            .collect()
    }
}

fn typed<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|e| {
        crate::error::CloudError::new(
            crate::error::ErrorClass::Other,
            "MitCad Cloud answered with something MitCad cannot read",
        )
        .with_detail(json!({"code": "bad_answer", "error": e.to_string()}))
    })
}

pub fn profiles(service: &Service) -> Result<Vec<Profile>> {
    let mut answer = session::with_api(service, |api| api.get_json("sync/profiles"))?;
    typed(answer["items"].take())
}

pub fn devices(service: &Service) -> Result<Vec<Device>> {
    let mut answer = session::with_api(service, |api| api.get_json("sync/devices"))?;
    typed(answer["items"].take())
}

pub fn effective(service: &Service, profile: &str) -> Result<Effective> {
    let path = format!("sync/profiles/{}/effective", segment(profile)?);
    typed(session::with_api(service, |api| api.get_json(&path))?)
}

pub fn create(service: &Service, body: &Value) -> Result<Profile> {
    typed(session::with_api(service, |api| {
        api.post_json("sync/profiles", body)
    })?)
}

pub fn update(service: &Service, profile: &str, body: &Value) -> Result<Profile> {
    let path = format!("sync/profiles/{}", segment(profile)?);
    typed(session::with_api(service, |api| {
        api.patch_json(&path, body)
    })?)
}

pub fn delete(service: &Service, profile: &str) -> Result<()> {
    let path = format!("sync/profiles/{}", segment(profile)?);
    session::with_api(service, |api| api.delete_path(&path))
}

pub fn register(service: &Service, body: &Value) -> Result<Device> {
    typed(session::with_api(service, |api| {
        api.post_json("sync/devices", body)
    })?)
}

pub fn update_device(service: &Service, device: &str, body: &Value) -> Result<Device> {
    let path = format!("sync/devices/{}", segment(device)?);
    typed(session::with_api(service, |api| {
        api.patch_json(&path, body)
    })?)
}

/// The document of the profile's own newest version (an empty one before
/// the first save).
pub fn own_document(service: &Service, profile: &str, version: i64) -> Result<Value> {
    if version == 0 {
        return Ok(json!({"values": {}}));
    }
    let path = format!("sync/profiles/{}/versions/{version}", segment(profile)?);
    let mut answer = session::with_api(service, |api| api.get_json(&path))?;
    let document = answer["document"].take();
    Ok(if document.is_object() {
        document
    } else {
        json!({"values": {}})
    })
}

/// Saves the profile's whole document on `base_version`; the new version's
/// number.
pub fn save_version(
    service: &Service,
    profile: &str,
    base_version: i64,
    document: &Value,
    summary: &str,
) -> Result<i64> {
    let path = format!("sync/profiles/{}/versions", segment(profile)?);
    let body = json!({"base_version": base_version, "document": document, "summary": summary});
    let saved = session::with_api(service, |api| api.post_json(&path, &body))?;
    Ok(saved["number"].as_i64().unwrap_or(base_version + 1))
}

/// What a profile would mean on another organization profile (`under`: its
/// effective settings, None: on none): the organization's values, then the
/// profile's own except the locked ones, as the service resolves it.
pub fn resolve(own: &Value, own_id: &str, under: Option<&Effective>) -> Effective {
    let locks: &[String] = under.map_or(&[], |base| base.profile.locked_keys.as_slice());
    let mut out = Effective {
        locked_keys: locks.to_vec(),
        ..Effective::default()
    };
    if let Some(base) = under {
        out.values = base.values.clone();
        out.files = base.files.clone();
        out.base = Some(Base {
            id: base.profile.id.clone(),
            name: Some(base.profile.name.clone()),
            available: true,
        });
    }
    for (key, value) in own["values"].as_object().into_iter().flatten() {
        if !is_locked(key, locks) {
            out.values.insert(key.clone(), value.clone());
        }
    }
    for file in own["files"].as_array().into_iter().flatten() {
        let Some(path) = file["path"].as_str().filter(|path| !is_locked(path, locks)) else {
            continue;
        };
        out.files.retain(|other| other.path != path);
        out.files.push(EffectiveFile {
            path: path.to_owned(),
            sha256: file["sha256"].as_str().unwrap_or("").to_owned(),
            size: file["size"].as_u64().unwrap_or(0),
            profile_id: own_id.to_owned(),
        });
    }
    out
}

/// How this computer's changes are written into a document.
#[derive(Debug, Clone, Default)]
pub struct Writing<'a> {
    pub platform: &'a str,
    pub categories: &'a [String],
    pub locks: &'a [String],
    /// The profile stands on an organization's: a setting back at its
    /// default is said, or the organization's value would show again.
    pub based: bool,
    /// The keys written as this platform's override: those that have one,
    /// whose common value the platform cannot use, or (`own_shortcuts`)
    /// every shortcut.
    pub for_platform: BTreeSet<String>,
    pub own_shortcuts: bool,
    /// Names for keys the catalogue names only in general (a shortcut's
    /// command).
    pub labels: Option<&'a Map<String, Value>>,
}

impl Writing<'_> {
    fn target(&self, key: &str) -> String {
        let own = self.for_platform.contains(key)
            || self.own_shortcuts
                && catalogue::rule(key).is_some_and(|rule| rule.category == "shortcuts");
        if own {
            platform_key(self.platform, key)
        } else {
            key.to_owned()
        }
    }

    /// Whether a key may stay in the document: not a computer's own or a
    /// secret, not of a category turned off, not locked. A key this MitCad
    /// does not know is a newer one's and stays.
    fn keeps(&self, key: &str) -> bool {
        let plain = split_platform_key(key).map_or(key, |(_, key)| key);
        if is_locked(plain, self.locks) || is_locked(key, self.locks) {
            return false;
        }
        match catalogue::rule(plain) {
            None => true,
            Some(rule) => {
                rule.class == Class::Synced && self.categories.iter().any(|c| c == rule.category)
            }
        }
    }
}

/// `document` (the profile's own newest) with this computer's changes; what
/// must not be in it goes. Members and keys this MitCad does not know stay.
pub fn edited(mut document: Value, push: &Values, files: &Values, writing: &Writing<'_>) -> Value {
    if !document.is_object() {
        document = json!({});
    }
    let mut values = document["values"].as_object().cloned().unwrap_or_default();
    for (key, value) in push {
        // The gate every value passes on its way out.
        if catalogue::synced_rule(key).is_none() {
            continue;
        }
        let target = writing.target(key);
        if value.is_null() && !writing.based && target == *key {
            values.remove(key);
        } else {
            values.insert(target, value.clone());
        }
    }
    values.retain(|key, _| writing.keeps(key));
    let mut meta = Map::new();
    let old_meta = document["meta"].as_object().cloned().unwrap_or_default();
    for key in values.keys() {
        let plain = split_platform_key(key).map_or(key.as_str(), |(_, key)| key);
        if let Some(rule) = catalogue::synced_rule(plain) {
            let label = writing
                .labels
                .and_then(|labels| labels.get(plain))
                .and_then(Value::as_str)
                .or_else(|| {
                    old_meta
                        .get(key)
                        .filter(|_| rule.is_prefix())
                        .and_then(|meta| meta["label"].as_str())
                })
                .unwrap_or(rule.label);
            meta.insert(
                key.clone(),
                json!({"label": label, "category": rule.category, "restart": rule.restart}),
            );
        } else if let Some(kept) = old_meta.get(key) {
            meta.insert(key.clone(), kept.clone());
        }
    }
    let mut kept_files: Vec<Value> = document["files"].as_array().cloned().unwrap_or_default();
    kept_files.retain(|file| {
        file["path"].as_str().is_some_and(|path| {
            !files.contains_key(path)
                && !is_locked(path, writing.locks)
                && catalogue::file_category(path)
                    .is_none_or(|category| writing.categories.iter().any(|c| c == category))
        })
    });
    for (path, file) in files {
        if let Some(file) = super::files::file_of(file)
            && super::files::usable(path, writing.categories)
        {
            kept_files.push(json!({"path": path, "sha256": file.sha256, "size": file.size}));
        }
    }
    kept_files.sort_by_key(|file| file["path"].as_str().unwrap_or("").to_owned());
    document["values"] = Value::Object(values);
    document["meta"] = Value::Object(meta);
    document["files"] = Value::Array(kept_files);
    document
}

/// The change in one line for the profile's history, at most 200
/// characters: a single setting by its name, more by their number.
pub fn summary(push: &Values, files: &Values, labels: Option<&Map<String, Value>>) -> String {
    let count = push.len() + files.len();
    match (push.keys().next(), count) {
        (Some(key), 1) => {
            let label = labels
                .and_then(|labels| labels.get(key))
                .and_then(Value::as_str)
                .or_else(|| catalogue::synced_rule(key).map(|rule| rule.label))
                .unwrap_or("A setting");
            let line: String = label
                .chars()
                .filter(|c| !c.is_control())
                .take(180)
                .collect();
            format!("{line} changed")
        }
        (None, 0) => "Categories changed".to_owned(),
        (None, 1) => "A library file changed".to_owned(),
        _ => format!("{count} settings changed"),
    }
}
