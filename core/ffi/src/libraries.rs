// SPDX-License-Identifier: MIT
//! Component libraries for C++ (mitcad#64, mitcad#63, `mitcad_vcs::library`):
//! where fetched libraries are kept, the model's resolver of library parts
//! over them, and the library commands with a [`SyncControl`] for a
//! fetch's progress and cancellation.

use std::path::PathBuf;
use std::sync::RwLock;

use mitcad_vcs::VcsError;
use mitcad_vcs::library::{LibraryCache, LibraryResolver, api};
use serde_json::{Value, json};

use crate::remote::SyncControl;

/// The cache of fetched libraries; [`LibraryCache::default_root`] until
/// configured.
static CACHE: RwLock<Option<LibraryCache>> = RwLock::new(None);

fn cache() -> LibraryCache {
    CACHE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// The shared default cache folder, including the environment override.
pub fn default_libraries_directory() -> String {
    LibraryCache::default_root().to_string_lossy().into_owned()
}

/// Sets where fetched libraries are kept (`root`; "" or left out:
/// `MITCAD_LIBRARIES_DIR`, else the user's data folder) and folders of
/// more (`extra`), and installs the resolver documents read library parts
/// with. Returns {"root", "extra"}.
pub fn configure_libraries(json: &str) -> Result<String, VcsError> {
    let value: Value = if json.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(json).map_err(|e| VcsError::Command(format!("not valid JSON: {e}")))?
    };
    let root = value
        .get("root")
        .and_then(Value::as_str)
        .filter(|r| !r.trim().is_empty());
    let mut cache = root.map_or_else(LibraryCache::default, LibraryCache::new);
    cache.extra.extend(
        value
            .get("extra")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    );
    LibraryResolver::install(cache.clone());
    // The user's library of materials and print profiles (mitcad#640):
    // `print_library`, else beside the fetched libraries.
    let print_library = value
        .get("print_library")
        .and_then(Value::as_str)
        .filter(|p| !p.trim().is_empty())
        .map_or_else(LibraryCache::default_print_library, PathBuf::from);
    mitcad_model::print_library::set_user_library(Some(print_library.clone()));
    // The user's CAM machine library (mitcad#1013): `cam_library`, else
    // `MITCAD_CAM_LIBRARY_DIR`, else `cam-library` beside the print library.
    let cam_library = value
        .get("cam_library")
        .and_then(Value::as_str)
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("MITCAD_CAM_LIBRARY_DIR")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| print_library.parent().map(|p| p.join("cam-library")));
    mitcad_model::cam::library::set_user_cam_library(cam_library.clone());
    // MitCad's default tool libraries, copied into it once (user
    // 2026-12-14): the user's to change or delete from then on.
    let installed = match &cam_library {
        Some(folder) if mitcad_model::cam::tool_library::default_tool_libraries_used() => {
            mitcad_model::cam::tool_library::install_default_tool_libraries(folder)
                .unwrap_or_else(|e| vec![format!("not copied: {e}")])
        }
        _ => Vec::new(),
    };
    let answer = json!({"root": cache.root.to_string_lossy(),
                        "extra": cache.extra.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>(),
                        "print_library": print_library.to_string_lossy(),
                        "cam_library": cam_library.map(|p| p.to_string_lossy().into_owned()),
                        "default_tool_libraries": installed});
    *CACHE.write().unwrap_or_else(|e| e.into_inner()) = Some(cache);
    Ok(answer.to_string())
}

/// Runs a library command (reference/linked-designs.md, "Component libraries"); a fetch
/// reports its progress to `control` and stops when it is cancelled.
/// `library_check` also holds the slot connectors' hole frames to their
/// holes, with the geometry kernel ([`hole_frame_errors`]).
pub fn library_command(json: &str, control: &SyncControl) -> Result<String, VcsError> {
    let answer = api::command(json, &cache(), None, Some(control.control()))?;
    let is_check = serde_json::from_str::<Value>(json)
        .ok()
        .is_some_and(|c| c.get("cmd").and_then(Value::as_str) == Some("library_check"));
    if !is_check {
        return Ok(answer);
    }
    let Ok(mut value) = serde_json::from_str::<Value>(&answer) else {
        return Ok(answer);
    };
    let Some(dir) = value.get("dir").and_then(Value::as_str).map(PathBuf::from) else {
        return Ok(answer);
    };
    let errors = hole_frame_errors(&dir);
    if errors.is_empty() {
        return Ok(answer);
    }
    if let Some(list) = value.get_mut("errors").and_then(Value::as_array_mut) {
        list.extend(errors.into_iter().map(Value::String));
    }
    value["ok"] = json!(false);
    Ok(value.to_string())
}

/// The errors of the slot connectors' hole frames of the library in `dir`
/// (mitcad#3653): each connector whose `fasteners[]` list hole frames is
/// evaluated with the geometry kernel, and each hole frame must lie on a
/// hole of its bodies, within 0.5 mm of its centre
/// ([`mitcad_model::build::hole_frame_problems`]). A design that cannot be
/// read or evaluated is the rest of the check's to name.
fn hole_frame_errors(dir: &std::path::Path) -> Vec<String> {
    use crate::kernel::OcctKernel;
    let Ok(text) =
        std::fs::read_to_string(dir.join(mitcad_vcs::library::manifest::LIBRARY_MANIFEST))
    else {
        return Vec::new();
    };
    let Ok(manifest) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for component in manifest
        .get("components")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(build) = component.get("build").filter(|b| b.is_object()) else {
            continue;
        };
        let Ok(meta) = serde_json::from_value::<mitcad_model::build::BuildMeta>(build.clone())
        else {
            continue;
        };
        let holed = meta
            .connector
            .as_ref()
            .is_some_and(|c| !c.is_outer() && c.fasteners.iter().any(|f| !f.frames.is_empty()));
        let (Some(id), Some(path)) = (
            component.get("id").and_then(Value::as_str),
            component.get("path").and_then(Value::as_str),
        ) else {
            continue;
        };
        if !holed {
            continue;
        }
        let Ok(design) = std::fs::read_to_string(dir.join(path)) else {
            continue;
        };
        let Ok(doc) = mitcad_model::Document::from_json(&design, OcctKernel) else {
            continue;
        };
        let Ok(evaluated) =
            mitcad_model::internal::features::evaluate_source(&OcctKernel, doc.state())
        else {
            continue;
        };
        for problem in mitcad_model::build::hole_frame_problems(
            &OcctKernel,
            &meta,
            &evaluated.mounts,
            &evaluated.bodies,
        ) {
            errors.push(format!("{id}: {problem}"));
        }
    }
    errors
}

/// The JSON answer of a library command as text for people.
pub fn describe_library(command: &str, answer: &str) -> Result<String, VcsError> {
    api::describe(command, answer)
}

/// The `parts_list` query's answer as text: a line per part with its
/// quantity, and a library part's library, version and licence.
pub fn describe_parts(answer: &str) -> Result<String, VcsError> {
    use std::fmt::Write;
    let value: Value = serde_json::from_str(answer)
        .map_err(|e| VcsError::Command(format!("not valid JSON: {e}")))?;
    let rows = value["rows"].as_array().cloned().unwrap_or_default();
    let mut out = String::new();
    if rows.is_empty() {
        out.push_str("No parts: the design has no components.\n");
        return Ok(out);
    }
    let _ = writeln!(out, "Qty  Part");
    for row in rows {
        let s = |key: &str| row[key].as_str().unwrap_or("").to_owned();
        let mut line = format!("{:>3}  {}", row["quantity"], s("designation"));
        if !row["library"].is_null() {
            let license = if s("license").is_empty() {
                "no license".to_owned()
            } else {
                s("license")
            };
            let how = if row["linked"] == true {
                "linked"
            } else {
                "copy"
            };
            line.push_str(&format!(
                "  ({} {}, {license}, {how})",
                s("library"),
                s("version")
            ));
        }
        let _ = writeln!(out, "{line}");
    }
    Ok(out)
}
