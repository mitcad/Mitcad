// SPDX-License-Identifier: MIT
//! The piping libraries of MitCad Cloud (mitcad#7161): which of them the
//! account may download, and what they have, so that the Build tab's Piping
//! shows them before they are on this computer.
//!
//! They are the libraries with a component in the curated group
//! [`GROUP`]. For each one that the account may download and that is not in
//! the library cache, its manifest and its index are read (no design), and
//! its components kept in the cache (`mitcad_vcs::library::piping::OFFERS`).
//! The model lists them with the libraries on this computer; the one whose
//! component is placed is then got with `community_library_fetch`.
//!
//! `piping_libraries` (`service`, `cache`) answers `shown`, whether there is
//! a library for Pro or Enterprise among those the account may download,
//! and the `libraries`. While MitCad Cloud does not show the caller such
//! libraries nothing more is asked, and nothing is offered.

use std::collections::BTreeMap;

use mitcad_vcs::library::LibraryCache;
use mitcad_vcs::library::index::LIBRARY_INDEX;
use mitcad_vcs::library::manifest::Manifest;
use mitcad_vcs::library::piping::{keep_offers, offered_parts, piping_libraries};
use mitcad_vcs::library::snapshot::is_closed;
use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::Service;
use crate::libraries::{self, ComponentSearch};
use crate::turns;

/// The curated group of the piping libraries, by its path.
pub const GROUP: &str = "Piping";

/// The most pages of the group's components that are read.
const MOST_PAGES: usize = 20;

/// The libraries with a component in the group, with their access levels.
fn listed(service: &Service, control: Option<&Control>) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let mut cursor = String::new();
    for _ in 0..MOST_PAGES {
        turns::stop_when_cancelled(control)?;
        let page = libraries::components(
            service,
            &ComponentSearch {
                category: GROUP.to_owned(),
                subscriber: true,
                cursor: cursor.clone(),
                limit: libraries::MAX_LIMIT,
                ..ComponentSearch::default()
            },
        )?;
        for item in page["items"].as_array().into_iter().flatten() {
            let library = &item["library"];
            if let Some(key) = library["key"].as_str() {
                let access = library["access"].as_str().unwrap_or("everyone");
                out.insert(key.to_owned(), access.to_owned());
            }
        }
        match page["next_cursor"].as_str() {
            Some(next) if !next.is_empty() => cursor = next.to_owned(),
            _ => break,
        }
    }
    Ok(out)
}

/// `piping_libraries`.
pub(crate) fn command(command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = Service::parse(libraries::needed(command, "service")?)?;
    let cache = LibraryCache::new(libraries::needed(command, "cache")?);
    let kept = |lists: &[Vec<mitcad_model::piping_parts::PipingPart>]| {
        keep_offers(&cache, lists).map_err(|e| CloudError::new(ErrorClass::Other, e.to_string()))
    };
    let tree = libraries::groups(&service, GROUP, libraries::GroupChoice::default())?;
    if tree["subscriber_libraries_shown"].as_bool() != Some(true) {
        kept(&[])?;
        return Ok(json!({"shown": false, "libraries": []}));
    }
    let here: Vec<String> = piping_libraries(&cache)
        .into_iter()
        .map(|(library, _)| library)
        .collect();
    let mut shown = false;
    let mut answers = Vec::new();
    let mut offers = Vec::new();
    for library in listed(&service, control)?.into_keys() {
        turns::stop_when_cancelled(control)?;
        let mut page = match libraries::library(&service, &library) {
            Ok(page) => page,
            Err(error) if error.class == ErrorClass::NotFound => continue,
            Err(error) => return Err(error),
        };
        libraries::mark_fetchable(&mut page, || libraries::subscription_level(&service));
        // Not one that needs a newer MitCad, which is refused when it is got
        // (mitcad#7445).
        let (version, read) = libraries::usable_version(&service, &library, &mut page, &cache);
        let current = page["versions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|v| v["version"].as_str() == Some(version.as_str()));
        let Some(current) = current.filter(|v| v["can_fetch"].as_bool() == Some(true)) else {
            continue;
        };
        let access = libraries::access_of(current).to_owned();
        shown |= is_closed(&access);
        let on_computer = here.contains(&library);
        if !on_computer {
            // A library that cannot be read is not offered; the others are.
            match offer(&service, &library, &version, &access, read) {
                Ok(parts) if parts.is_empty() => {}
                Ok(parts) => offers.push(parts),
                Err(error) if error.class == ErrorClass::Network => return Err(error),
                Err(_) => {}
            }
        }
        answers.push(json!({
            "library": library,
            "name": page["name"],
            "version": version,
            "access": access,
            "on_computer": on_computer,
        }));
    }
    kept(&offers)?;
    Ok(json!({"shown": shown, "libraries": answers}))
}

/// The piping components of a version, from its manifest and its index;
/// `read` its file list when that is known.
fn offer(
    service: &Service,
    library: &str,
    version: &str,
    access: &str,
    read: Option<Value>,
) -> Result<Vec<mitcad_model::piping_parts::PipingPart>> {
    let snapshot = match read {
        Some(read) => read,
        None => libraries::snapshot(service, library, version)?,
    };
    let manifest: Manifest = serde_json::from_value(snapshot["manifest"].clone())
        .map_err(|e| CloudError::invalid(format!("the library's manifest cannot be read: {e}")))?;
    let index = snapshot["files"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|file| file["path"].as_str() == Some(LIBRARY_INDEX))
        .and_then(|file| file["content_sha256"].as_str());
    let Some(index) = index else {
        return Ok(Vec::new());
    };
    let index = libraries::blob(service, library, version, index)?;
    Ok(offered_parts(
        &manifest,
        &index,
        &libraries::library_url(service, library),
        version,
        access,
    ))
}
