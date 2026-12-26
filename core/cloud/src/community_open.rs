// SPDX-License-Identifier: MIT
//! Open from the Community (mitcad#2978, mitcad#2983): a publication's
//! MitCad files fetched into this computer's cache of Community parts to
//! look at them read-only, without an account and without a fork: nothing
//! is added to the account's projects.
//!
//! The service gives them for `open` (mitcad-cloud#100, `POST
//! /publications/{ref}/downloads`, `requestPublicationDownload`): with or
//! without a sign-in (without one a limited number a day), a short-lived
//! address of its own whose zip is a MitCad project folder: the designs,
//! the project's marker and preview, the B-rep store the designs refer to
//! (with their drawings' 2D drafting under B-rep names, put into the
//! drafting store here, mitcad#6461) and `ATTRIBUTION.txt`. A publication
//! hidden by moderation answers its author with the zip itself.
//!
//! The zip comes from the network: every entry's path is checked as the
//! project downloads' are ([`crate::workcopy`]), links and other special
//! files, a path given twice and more than the limits ([`MAX_PACKAGE`],
//! [`MAX_UNPACKED`], [`MAX_FILES`]) are refused before anything is written,
//! and a file that is none of the above is left out. The address is followed
//! only on the service itself, without the account's token.
//!
//! The folder, the record and the attribution are [`crate::community_parts`]'s
//! (the record's `fork` is empty: none was made). A part fetched before, by
//! Open or by Insert from Community, is taken from the cache again.
//!
//! The JSON command (`core/model-api/src/reference/documents.md`, "Open from the
//! Community"): `publication_open`.

use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use mitcad_model::file::{PROJECT_MARKER, write_atomically};
use mitcad_vcs::remote::Control;
use mitcad_zip::Archive;
use reqwest::Method;
use reqwest::blocking::Response;
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::community::{self, AttributionEntry};
use crate::community_parts::{
    ATTRIBUTION_FILE, PartFork, PartRecord, PartSource, Place, Wanted, answer, designs_in,
    keep_record, needed, new_record, place, turn, wanted,
};
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, client, failure, network, segment};
use crate::stores::is_stored_path;
use crate::workcopy::{MARKER_TEXT, inside, is_moved_path};

/// The largest zip downloaded (it is held in memory).
pub const MAX_PACKAGE: u64 = 1 << 30;
/// The most its files hold unpacked.
pub const MAX_UNPACKED: u64 = 2 << 30;
/// The most files of it.
pub const MAX_FILES: usize = 20_000;
/// How long the zip's download may take.
const DOWNLOAD_TIME: Duration = Duration::from_secs(30 * 60);

/// The service's `DownloadLink`, the fields read.
#[derive(Debug, Deserialize)]
struct DownloadLink {
    url: String,
    /// The files' size together.
    #[serde(default)]
    size: u64,
}

/// What the service answers to a request to open.
enum Opened {
    Address(DownloadLink),
    /// The zip itself (a publication hidden by moderation, to its author).
    Package(Vec<u8>),
}

/// The zip is not one the service makes: damaged, or not to be trusted.
fn damaged(message: impl Into<String>) -> CloudError {
    CloudError::new(ErrorClass::Other, message).with_detail(json!({"code": "bad_package"}))
}

fn too_large() -> CloudError {
    CloudError::new(
        ErrorClass::TooLarge,
        "the publication is larger than MitCad takes",
    )
}

fn check_cancelled(control: Option<&Control>) -> Result<()> {
    if control.is_some_and(Control::is_cancelled) {
        return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
    }
    Ok(())
}

/// The answer's bytes, at most [`MAX_PACKAGE`]; `expected` (0: not known)
/// for the progress.
fn receive(mut response: Response, expected: u64, control: Option<&Control>) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        check_cancelled(control)?;
        let read = match response.read(&mut chunk) {
            Ok(0) => return Ok(data),
            Ok(read) => read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(CloudError::new(
                    ErrorClass::Network,
                    format!("the download broke off: {e}"),
                ));
            }
        };
        if (data.len() + read) as u64 > MAX_PACKAGE {
            return Err(too_large());
        }
        data.extend_from_slice(&chunk[..read]);
        if let Some(control) = control {
            let percent =
                (expected > 0).then(|| ((data.len() as u64 * 100) / expected).min(100) as u8);
            control.report("Getting the files", percent);
        }
    }
}

/// The zip of the publication `id` to open: asked for, then fetched.
fn download(service: &Service, id: &str, control: Option<&Control>) -> Result<Vec<u8>> {
    let account = community::has_account(service);
    let path = format!("publications/{}/downloads", segment(id)?);
    let body = json!({"open": true});
    let read = |response: Response| -> Result<Opened> {
        let zip = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("application/zip"));
        if zip && response.status().is_success() {
            receive(response, 0, control).map(Opened::Package)
        } else {
            community::json_of(response).map(Opened::Address)
        }
    };
    let link = match community::public_request(service, Method::POST, &path, Some(&body), read) {
        Ok(Opened::Address(link)) => link,
        Ok(Opened::Package(data)) => return Ok(data),
        // A service that gives the files to accounts only.
        Err(error) if !account && error.class == ErrorClass::SignInEnded => {
            return Err(CloudError::new(
                ErrorClass::SignedOut,
                "opening the publication needs a MitCad Cloud account",
            )
            .with_detail(json!({"code": "sign_in_needed"})));
        }
        Err(error) => return Err(error),
    };
    if link.size > MAX_UNPACKED {
        return Err(too_large());
    }
    // The address is the service's own, or it is not followed.
    let base = service.url("")?;
    let address = base
        .join(&link.url)
        .ok()
        .filter(|url| {
            url.origin() == base.origin() && url.username().is_empty() && url.password().is_none()
        })
        .ok_or_else(|| {
            CloudError::new(
                ErrorClass::Other,
                "MitCad Cloud answered with an address that is not its own",
            )
            .with_detail(json!({"code": "bad_answer"}))
        })?;
    check_cancelled(control)?;
    let response = client()
        .get(address)
        .timeout(DOWNLOAD_TIME)
        .send()
        // Without the address: it opens the files for a few minutes.
        .map_err(|e| network(&e.without_url()))?;
    if !response.status().is_success() {
        return Err(failure(response));
    }
    receive(response, link.size, control)
}

/// Whether the zip's file `path` is one opening needs: a design, a file of
/// the project's own `.mitcad/` folder, its stores or the attribution.
fn is_wanted(path: &str) -> bool {
    path == ATTRIBUTION_FILE || is_moved_path(path) || is_stored_path(path)
}

/// Unpacks the zip `data` into the new or empty folder `dir`: everything is
/// checked before the first file is written.
pub fn unpack(data: Vec<u8>, dir: &Path, control: Option<&Control>) -> Result<()> {
    let archive = Archive::new(data)
        .map_err(|e| damaged(format!("the publication's files cannot be read: {e}")))?;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut files = Vec::new();
    let mut bytes = 0u64;
    for entry in archive.entries() {
        let name = &entry.name;
        if entry.is_special() {
            return Err(damaged(format!("{name:?} is a link or a special file")));
        }
        if entry.is_dir() {
            continue;
        }
        let path = inside(dir, name)
            .map_err(|_| damaged(format!("{name:?} is not a path inside the project")))?;
        // Two paths that differ only in case would be one file on Windows
        // and macOS.
        if !seen.insert(name.to_lowercase()) {
            return Err(damaged(format!("{name:?} is there twice")));
        }
        if !is_wanted(name) {
            continue;
        }
        bytes = bytes.saturating_add(entry.size);
        files.push((entry, path));
        if files.len() > MAX_FILES || bytes > MAX_UNPACKED {
            return Err(too_large());
        }
    }
    for (entry, path) in files {
        check_cancelled(control)?;
        let content = archive
            .read_with_limit(entry, MAX_UNPACKED)
            .map_err(|e| damaged(format!("{:?} cannot be read: {e}", entry.name)))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| CloudError::io("cannot make a folder of the publication", &e))?;
        }
        fs::write(&path, &content)
            .map_err(|e| CloudError::io("cannot write a file of the publication", &e))?;
    }
    Ok(())
}

/// The record of the publication unpacked into `folder`, kept beside its
/// files.
fn keep(service: &Service, wanted: Wanted, folder: &Path) -> Result<PartRecord> {
    let designs = designs_in(folder, wanted.designs)?;
    for design in &designs {
        let content = fs::read(inside(folder, &design.path)?)
            .map_err(|e| CloudError::io("cannot read a design of the publication", &e))?;
        crate::stores::place_drafting(folder, &content)?;
    }
    // The B-rep store is found by the project's marker.
    let marker = folder.join(PROJECT_MARKER);
    if !marker.is_file() {
        write_atomically(&marker, MARKER_TEXT.as_bytes())
            .map_err(|e| CloudError::io("cannot make the publication's folder", &e))?;
    }
    let origin = wanted.origin;
    // The originals it is made from and then itself, as a fork's are.
    let mut attribution = wanted.chain;
    attribution.push(AttributionEntry {
        title: origin.title.clone(),
        authors: vec![origin.author.clone()],
        licence: origin.licence.clone(),
        project_id: (!origin.project_id.is_empty()).then(|| origin.project_id.clone()),
        url: origin.url.clone(),
    });
    let text = fs::read_to_string(folder.join(ATTRIBUTION_FILE)).unwrap_or_default();
    let record = PartRecord {
        fork: PartFork::default(),
        attribution,
        attribution_text: text,
        ..new_record(service, origin, designs)
    };
    keep_record(folder, &record)?;
    Ok(record)
}

/// Open's fetch: the publication `reference` in the cache of Community
/// parts under `dir`, downloaded unless it is there already (see the
/// module's text). With or without an account; nothing is made in the
/// account's projects.
pub fn open(
    service: &Service,
    reference: &str,
    dir: &Path,
    control: Option<&Control>,
) -> Result<Value> {
    let wanted = wanted(service, PartSource::Publication(reference))?;
    if wanted.designs.is_empty() {
        return Err(
            CloudError::invalid("the publication has no MitCad design to open")
                .with_detail(json!({"code": "no_design"})),
        );
    }
    let _turn = turn(service, dir, &wanted, control)?;
    let folder = match place(service, dir, &wanted, false)? {
        Place::Kept(folder, record) => return Ok(answer(&folder, &record, true)),
        Place::Free(folder) => folder,
    };
    let data = download(service, &wanted.origin.id, control)?;
    match unpack(data, &folder, control).and_then(|()| keep(service, wanted, &folder)) {
        Ok(record) => Ok(answer(&folder, &record, false)),
        Err(error) => {
            // The folder was new or empty: what there is of it is this
            // fetch's own.
            let _ = fs::remove_dir_all(&folder);
            Err(error)
        }
    }
}

/// `publication_open`: `service`, `ref` (a publication), `dir` (the cache
/// of Community parts).
pub(crate) fn command(command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = Service::parse(needed(command, "service")?)?;
    open(
        &service,
        needed(command, "ref")?,
        Path::new(needed(command, "dir")?),
        control,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_projects_own_files_are_wanted() {
        for path in [
            "hex-key-holder.mitcad",
            "parts/Ring.MITCAD",
            ".mitcad/project.json",
            ".mitcad/preview.png",
            ".mitcad/brep/ab/abcd.brep.zlib",
            ".mitcad/drafting/ab/abcd.json",
            "ATTRIBUTION.txt",
        ] {
            assert!(is_wanted(path), "{path}");
        }
        for path in [
            "part.step",
            "run.sh",
            "community-part.json",
            ".mitcad/local/cloud.json",
            ".mitcad/cache/x",
        ] {
            assert!(!is_wanted(path), "{path}");
        }
    }
}
