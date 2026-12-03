// SPDX-License-Identifier: MIT
//! The path variables the board editor keeps in its common settings
//! (`kicad_common.json`, mitcad#3110): the values of the variables a
//! board's 3D model paths use that the user set in the editor (a
//! third-party library's folder, the 3D library's elsewhere), which are not
//! in the environment. Read from every version's settings on this computer,
//! the newest first; a file that is missing or cannot be read is passed
//! over, so the other ways of finding a model stay.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::{install_version, version_folders};

/// The common settings' file in a version's settings folder.
pub const EDITOR_SETTINGS_FILE: &str = "kicad_common.json";

/// The folders the board editor keeps its settings in, one subfolder for
/// each version (`9.0`), in this order: `KICAD_CONFIG_HOME` when set, the
/// Linux one (`$XDG_CONFIG_HOME/kicad`, else `~/.config/kicad`), the
/// Flatpak one, the macOS one (`~/Library/Preferences/kicad`) and the
/// Windows one (`%APPDATA%\kicad`).
fn settings_roots(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let set = |name: &str| env(name).filter(|v| !v.trim().is_empty());
    let mut roots = Vec::new();
    if let Some(own) = set("KICAD_CONFIG_HOME") {
        roots.push(PathBuf::from(own));
    }
    let home = set("HOME").or_else(|| set("USERPROFILE"));
    match set("XDG_CONFIG_HOME") {
        Some(config) => roots.push(Path::new(&config).join("kicad")),
        None => {
            if let Some(home) = &home {
                roots.push(Path::new(home).join(".config/kicad"));
            }
        }
    }
    if let Some(home) = &home {
        let home = Path::new(home);
        roots.push(home.join(".var/app/org.kicad.KiCad/config/kicad"));
        roots.push(home.join("Library/Preferences/kicad"));
    }
    if let Some(app_data) = set("APPDATA") {
        roots.push(Path::new(&app_data).join("kicad"));
    }
    let mut seen = Vec::with_capacity(roots.len());
    roots.retain(|p| {
        let new = !seen.contains(p);
        if new {
            seen.push(p.clone());
        }
        new
    });
    roots
}

/// The board editor's common settings files that may be on this computer,
/// the newest version first (of the same version, in the order of the
/// settings folders): `env` gives the environment's variables,
/// `subfolders` the names of a folder's subfolders.
pub fn editor_settings_files(
    env: &dyn Fn(&str) -> Option<String>,
    subfolders: &dyn Fn(&Path) -> Vec<String>,
) -> Vec<PathBuf> {
    let mut found: Vec<((u32, u32), usize, PathBuf)> = Vec::new();
    for (i, root) in settings_roots(env).iter().enumerate() {
        for version in version_folders(root, subfolders) {
            if let Some(v) = install_version(&version) {
                found.push((v, i, root.join(&version).join(EDITOR_SETTINGS_FILE)));
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().map(|(_, _, p)| p).collect()
}

/// The path variables of a common settings file's text (its
/// `environment`'s `vars`), the names with a value that is not blank; none
/// when the text is no such settings.
pub fn settings_variables(text: &str) -> Vec<(String, String)> {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(vars) = value
        .get("environment")
        .and_then(|e| e.get("vars"))
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    vars.iter()
        .filter(|(name, _)| !name.trim().is_empty())
        .filter_map(|(name, v)| {
            v.as_str()
                .filter(|v| !v.trim().is_empty())
                .map(|v| (name.clone(), v.to_owned()))
        })
        .collect()
}

/// The path variables of the board editor's common settings on this
/// computer ([`editor_settings_files`]): each name's value from the newest
/// file that gives it. `read` gives a file's text (none when it is missing
/// or cannot be read: passed over).
pub fn editor_variables(
    env: &dyn Fn(&str) -> Option<String>,
    subfolders: &dyn Fn(&Path) -> Vec<String>,
    read: &dyn Fn(&Path) -> Option<String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for file in editor_settings_files(env, subfolders) {
        let Some(text) = read(&file) else {
            continue;
        };
        for (name, value) in settings_variables(&text) {
            out.entry(name).or_insert(value);
        }
    }
    out
}

/// The settings files' text, for [`editor_variables`]: none for a file
/// that is missing, cannot be read or is unusually large (1 MB).
pub fn read_settings_file(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 1 << 20 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}
