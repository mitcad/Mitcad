// SPDX-License-Identifier: MIT
//! The library parts that design files hold (mitcad#6093), read from the
//! files as they are: no geometry, no library, no network. Publishing a
//! design asks for them, to name those that keep a licence of their own
//! and to tell MitCad Cloud which components of its libraries are used.
//!
//! A part says where it came from in its `library` record
//! ([`LibraryRef`]): a component inserted linked or as a copy, one inside
//! a linked design of several components, and a source of the Build tab.
//! The record is found wherever it is in the file.

use std::path::Path;

use mitcad_model::library::{LibraryRef, is_part_library_license, license_name};
use serde_json::{Value, json};

use super::manifest::license_note;
use crate::VcsError;

/// The largest design file read for its parts.
const MAX_DESIGN: u64 = 512 << 20;

/// The library parts of the design whose file's text is `text`, each once
/// (a library's component in one version and designation), in the file's
/// order; none for a text that is no design.
pub fn design_parts(text: &str) -> Vec<LibraryRef> {
    // Most designs have none: they are not parsed.
    if !text.contains("\"library\"") {
        return Vec::new();
    }
    let Ok(design) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    collect(&design, &mut found);
    found
}

fn collect(value: &Value, found: &mut Vec<LibraryRef>) {
    match value {
        Value::Object(fields) => {
            if let Some(record) = fields.get("library").filter(|r| r.is_object())
                && let Ok(part) = serde_json::from_value::<LibraryRef>(record.clone())
                && !found.iter().any(|known| same_part(known, &part))
            {
                found.push(part);
            }
            for field in fields.values() {
                collect(field, found);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect(item, found);
            }
        }
        _ => {}
    }
}

fn same_part(a: &LibraryRef, b: &LibraryRef) -> bool {
    a.library == b.library
        && a.component == b.component
        && a.rev == b.rev
        && a.designation == b.designation
}

/// The library parts of the design files at `paths`, each once; a file
/// that cannot be read is an error.
pub fn parts_of_files<'a>(
    paths: impl IntoIterator<Item = &'a Path>,
) -> Result<Vec<LibraryRef>, VcsError> {
    let mut found: Vec<LibraryRef> = Vec::new();
    for path in paths {
        let size = std::fs::metadata(path)
            .map_err(|e| crate::io_error("read", path, e))?
            .len();
        if size > MAX_DESIGN {
            return Err(VcsError::File(
                "a design is larger than MitCad reads".to_owned(),
            ));
        }
        let text = std::fs::read_to_string(path).map_err(|e| crate::io_error("read", path, e))?;
        for part in design_parts(&text) {
            if !found.iter().any(|known| same_part(known, &part)) {
                found.push(part);
            }
        }
    }
    Ok(found)
}

/// `design_library_parts`: the library parts of the design files `designs`
/// (absolute paths). `parts`: each with its `library`, `component`, `name`
/// (its designation, else the component's id), `version`, `license`,
/// `license_name` (for people), `license_note`, `url` and `subscriber`, whether its licence is the
/// subscriber libraries', which the design's own licence never covers.
pub(super) fn command(command: &Value) -> Result<Value, VcsError> {
    let paths: Vec<&Path> = command
        .get("designs")
        .and_then(Value::as_array)
        .ok_or_else(|| VcsError::Command("the command needs \"designs\"".to_owned()))?
        .iter()
        .filter_map(Value::as_str)
        .map(Path::new)
        .collect();
    let parts: Vec<Value> = parts_of_files(paths)?
        .iter()
        .map(|part| {
            let name = if part.designation.is_empty() {
                &part.component
            } else {
                &part.designation
            };
            json!({"library": part.library, "component": part.component, "name": name,
                   "version": part.version_text(), "license": part.license,
                   "license_name": license_name(&part.license),
                   "license_note": license_note(&part.license),
                   "url": mitcad_model::library::shown_url(&part.url),
                   "subscriber": is_part_library_license(&part.license)})
        })
        .collect();
    Ok(json!({"parts": parts}))
}
