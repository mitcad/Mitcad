// SPDX-License-Identifier: MIT
//! Between the values the application stores and a profile's document
//! (mitcad#1959). The application gives and takes every value as it stands
//! in its settings file: a text, or a list of texts. The document holds
//! switches and numbers as such, so that a change is told from another way
//! of writing the same value.
//!
//! What this computer alone knows never gets into the document: only keys
//! of the catalogue's synced class pass ([`from_app`]), and of the library
//! sources only addresses without a password or token in them.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::catalogue::{self, Kind, Rule};
use super::merge::{self, Values, is_locked};

/// A per-platform override's key: `platform/<platform>/<key>`.
const PLATFORM: &str = "platform/";

pub fn platform_key(platform: &str, key: &str) -> String {
    format!("{PLATFORM}{platform}/{key}")
}

/// The platform and the key of an override.
pub fn split_platform_key(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix(PLATFORM)?.split_once('/')
}

/// The document's value of a stored one; `None` for a value that is not
/// synced (nothing of it may leave the computer).
pub fn encode(rule: &Rule, stored: &Value) -> Option<Value> {
    if rule.kind == Kind::Libraries {
        return Some(shared_sources(stored));
    }
    let list = |items: &[Value]| -> Value {
        json!(items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
    };
    Some(match (rule.kind, stored) {
        (_, Value::Null) => Value::Null,
        // A list of one entry reads back as a text here too.
        (Kind::Any, Value::Array(items)) if items.len() == 1 => return encode(rule, &items[0]),
        (Kind::Any, Value::String(text)) => written(text),
        (_, Value::Array(items)) => list(items),
        (Kind::Switch, Value::String(text)) => match text.as_str() {
            "true" => json!(true),
            "false" => json!(false),
            other => json!(other),
        },
        (Kind::Number, Value::String(text)) => match text.parse::<f64>() {
            Ok(number) if number.is_finite() => json!(number),
            _ => json!(text),
        },
        // A list of one entry reads back as a text.
        (Kind::List, Value::String(text)) if text.is_empty() => json!([]),
        (Kind::List, Value::String(text)) => json!([text]),
        (_, Value::String(text)) => json!(text),
        (_, Value::Bool(_) | Value::Number(_)) => stored.clone(),
        (_, Value::Object(_)) => return None,
    })
}

/// The stored form of a document's value for the application: a text, a
/// list of texts, or `null` for the default. `None` for a value no setting
/// can hold: it is left alone. `here` is what the application has now.
pub fn decode(rule: &Rule, value: &Value, here: &Value) -> Option<Value> {
    if rule.kind == Kind::Libraries {
        return Some(with_own_sources(value, here));
    }
    match value {
        Value::Null => Some(Value::Null),
        Value::Bool(on) => Some(json!(on.to_string())),
        Value::Number(number) => Some(json!(number_text(number.as_f64()?))),
        Value::String(text) => Some(json!(text)),
        Value::Array(items) => {
            let texts: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
            (texts.len() == items.len()).then(|| json!(texts))
        }
        Value::Object(_) => None,
    }
}

/// A stored text as what it is written as: a yes or no, a number that is
/// written back the same, or a text.
fn written(text: &str) -> Value {
    match text {
        "true" => json!(true),
        "false" => json!(false),
        _ => match text.parse::<f64>() {
            Ok(number) if number.is_finite() && number_text(number) == text => json!(number),
            _ => json!(text),
        },
    }
}

fn number_text(number: f64) -> String {
    // Rust writes the shortest text that reads back as the same number,
    // without an exponent and a whole one without decimals.
    format!("{number}")
}

/// Lock horizon of the 3D mouse follows Constrained orbit while it has no
/// value of its own (`loadSpaceMouseSettings` in the application).
const LOCK_HORIZON: &str = "view/spaceMouseLockHorizon";
const CONSTRAINED_ORBIT: &str = "view/constrainedOrbit";

/// Ctrl+Tab's order: without a value the application chooses one at its
/// start, the earlier order for a computer with settings
/// (`settleDesignSwitchOrder`), which would be taken for the user's change.
const DESIGN_SWITCH_ORDER: &str = "documents/designSwitchOrder";

/// What the application stores for the default of a setting: nothing, or the
/// default itself for one it would settle otherwise.
pub fn stored_default(key: &str, platform: &str) -> Value {
    if key != DESIGN_SWITCH_ORDER {
        return Value::Null;
    }
    catalogue::default_of(key, platform).map_or(Value::Null, |value| json!(value))
}

/// Whether two values of a setting are the same for the user (mitcad#6355):
/// a value stored at the setting's default is as good as none, since
/// Preferences' OK stores the settings of its pages also when the user
/// changed none of them, and a yes or no is one however it is written.
#[derive(Debug, Clone, Default)]
pub struct Likeness {
    platform: String,
    constrained_orbit: bool,
}

impl Likeness {
    /// For settings compared on `platform`; `sides` are all the values that
    /// are compared.
    pub fn new(platform: &str, sides: &[&Values]) -> Self {
        let on = |side: &&Values| {
            side.get(CONSTRAINED_ORBIT)
                .is_some_and(|value| *value == json!(true) || *value == json!("true"))
        };
        Self {
            platform: platform.to_owned(),
            constrained_orbit: sides.iter().any(on),
        }
    }

    pub fn same(&self, key: &str, a: &Value, b: &Value) -> bool {
        merge::same(a, b) || merge::same(&self.plain(key, a), &self.plain(key, b))
    }

    /// Whether `value` leaves the setting at its default.
    pub fn is_default(&self, key: &str, value: &Value) -> bool {
        self.plain(key, value).is_null()
    }

    /// `value` as its kind writes it, `null` for the default.
    fn plain(&self, key: &str, value: &Value) -> Value {
        let Some(rule) = catalogue::synced_rule(key).filter(|rule| rule.kind != Kind::Libraries)
        else {
            return value.clone();
        };
        let Some(value) = encode(rule, value) else {
            return value.clone();
        };
        if key == LOCK_HORIZON && self.constrained_orbit {
            return value;
        }
        let Some(default) = catalogue::default_of(key, &self.platform) else {
            return value;
        };
        let none = default == "[]" && value.as_array().is_some_and(Vec::is_empty);
        let is_default =
            encode(rule, &json!(default)).is_some_and(|default| merge::same(&default, &value));
        if none || is_default {
            Value::Null
        } else {
            value
        }
    }
}

/// The settings that may leave this computer out of what the application
/// stores: the catalogue's synced keys of the categories turned on.
pub fn from_app(stored: &Map<String, Value>, categories: &[String]) -> Values {
    let mut out = Values::new();
    for (key, value) in stored {
        let Some(rule) = catalogue::synced_rule(key) else {
            continue;
        };
        if !categories.iter().any(|c| c == rule.category) {
            continue;
        }
        if let Some(value) = encode(rule, value)
            && !value.is_null()
        {
            out.insert(key.clone(), value);
        }
    }
    out
}

/// What of a profile's effective values this computer applies.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applicable {
    pub values: Values,
    /// Keys whose value this platform cannot use: kept in the profile,
    /// not applied here.
    pub not_here: BTreeSet<String>,
    /// Keys with an override for this platform.
    pub overridden: BTreeSet<String>,
}

/// The effective values for `platform`: the override of a key for the
/// platform before the common value (never one of a locked key); unknown, unsynced and turned-off
/// keys, and values the platform cannot use, left out.
pub fn for_platform(
    effective: &Map<String, Value>,
    categories: &[String],
    platform: &str,
    locks: &[String],
) -> Applicable {
    let mut out = Applicable::default();
    let mut chosen: Values = Values::new();
    for (key, value) in effective {
        if !key.starts_with(PLATFORM) {
            chosen.insert(key.clone(), value.clone());
        }
    }
    for (key, value) in effective {
        if let Some((on, key)) = split_platform_key(key)
            && on == platform
            && !is_locked(key, locks)
        {
            chosen.insert(key.to_owned(), value.clone());
            out.overridden.insert(key.to_owned());
        }
    }
    for (key, value) in chosen {
        let Some(rule) = catalogue::synced_rule(&key) else {
            continue;
        };
        if !categories.iter().any(|c| c == rule.category) || value.is_object() {
            continue;
        }
        if !usable(rule, &value, platform) {
            out.not_here.insert(key);
            continue;
        }
        // As its kind writes it: an earlier MitCad took some switches for
        // texts.
        let value = match rule.kind {
            Kind::Libraries => value,
            _ => encode(rule, &value).unwrap_or(value),
        };
        out.values.insert(key, value);
    }
    out
}

/// Whether a platform can use a value: a shortcut the system keeps for
/// itself cannot reach MitCad there. Shortcuts are in Qt's portable form,
/// where `Ctrl` is the Command key and `Meta` the Control key on macOS.
fn usable(rule: &Rule, value: &Value, platform: &str) -> bool {
    if rule.category != "shortcuts" {
        return true;
    }
    let Some(text) = value.as_str() else {
        return true;
    };
    match platform {
        // The Windows key's combinations are the system's.
        "windows" => !text.split(['+', ',']).any(|part| part.trim() == "Meta"),
        // Hide, minimize, quit, switch and search are the system's.
        "macos" => !text.split(", ").any(|keys| {
            matches!(
                keys.trim(),
                "Ctrl+H" | "Ctrl+M" | "Ctrl+Q" | "Ctrl+Tab" | "Ctrl+Space" | "Alt+Ctrl+Esc"
            )
        }),
        _ => true,
    }
}

/// The entries of the stored library sources: a JSON list of objects with
/// `url`, as a text.
fn sources(stored: &Value) -> Vec<Value> {
    stored
        .as_str()
        .and_then(|text| serde_json::from_str::<Vec<Value>>(text).ok())
        .unwrap_or_default()
}

/// Whether a library source may be shared: an address on a network, with
/// no password or token in it. A folder, a `file:` address and an address
/// that signs somebody in stay on the computer.
pub fn is_shared_source(url: &str) -> bool {
    let url = url.trim();
    let Some((scheme, rest)) = url.split_once("://") else {
        // "git@host:path": the user name alone is no secret.
        return url
            .split_once('@')
            .is_some_and(|(user, rest)| !user.contains([':', '/', '\\']) && rest.contains(':'));
    };
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "https" | "http" | "ssh" | "git") {
        return false;
    }
    if rest.contains(['?', '#']) {
        return false; // a token may stand in a query
    }
    let authority = rest.split('/').next().unwrap_or("");
    match authority.rsplit_once('@') {
        None => !authority.is_empty(),
        Some((user, host)) => scheme == "ssh" && !user.contains(':') && !host.is_empty(),
    }
}

fn source_url(entry: &Value) -> &str {
    entry.get("url").and_then(Value::as_str).unwrap_or("")
}

/// The sources that may be shared, each with its address and switches only.
fn shared_sources(stored: &Value) -> Value {
    if stored.is_null() {
        return Value::Null; // the default sources
    }
    let shared: Vec<Value> = sources(stored)
        .iter()
        .filter(|entry| is_shared_source(source_url(entry)))
        .map(|entry| {
            let mut kept = Map::new();
            for field in ["url", "enabled", "autoUpdate"] {
                if let Some(value) = entry.get(field) {
                    kept.insert(field.to_owned(), value.clone());
                }
            }
            Value::Object(kept)
        })
        .collect();
    // As a text: the document's lists are of texts.
    json!(Value::Array(shared).to_string())
}

/// The profile's sources with this computer's own (its folders and signed
/// addresses) after them; an entry of the profile that could not be shared
/// from here is not taken either.
fn with_own_sources(value: &Value, here: &Value) -> Value {
    let mut all: Vec<Value> = sources(value)
        .into_iter()
        .filter(|entry| is_shared_source(source_url(entry)))
        .collect();
    all.extend(
        sources(here)
            .into_iter()
            .filter(|entry| !is_shared_source(source_url(entry))),
    );
    if value.is_null() && all.is_empty() {
        Value::Null
    } else {
        json!(Value::Array(all).to_string())
    }
}
