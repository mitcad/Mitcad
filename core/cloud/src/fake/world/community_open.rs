// SPDX-License-Identifier: MIT
//! The fake service's answer to Open from the Community (mitcad#2983; the
//! service's mitcad-cloud#100, `requestPublicationDownload` with `open` and
//! `openDownload` of `api/openapi.yaml`): a publication's MitCad files with
//! or without a sign-in, as a short address whose zip is laid out as a
//! project folder: the designs, the project's marker and preview, the B-rep
//! store the designs refer to at MitCad's own names, and `ATTRIBUTION.txt`.
//! It makes no fork and changes no counts. A publication whose project is
//! private is refused (`403 project_not_public`) but to its readers.
//!
//! What it leaves out: the address never expires, the zip itself for a
//! publication hidden by moderation, and the downloads that are not `open`.
//! A test sets in [`OpenWorld`] what the service would refuse, or an answer
//! the service never gives.

use std::collections::BTreeMap;

use mitcad_model::Sha256;
use mitcad_model::file::{PROJECT_MARKER, brep_path, utc_text};
use mitcad_zip::{Method, Writer};
use serde_json::json;

use super::{World, now};
use crate::fake::http::{Request, Response};
use crate::workcopy::PREVIEW_FILE;

/// The opens of the fake, and a test's own answers to them.
#[derive(Default)]
pub struct OpenWorld {
    /// The addresses given: each token's publication (its place in the
    /// gallery's list).
    pub issued: BTreeMap<String, usize>,
    /// How many were given without an account, and the most that may be.
    pub anonymous: usize,
    pub anonymous_limit: Option<usize>,
    /// The files are given to accounts only (a service before
    /// mitcad-cloud#100).
    pub needs_account: bool,
    /// The address answered instead of the fake's own.
    pub address: Option<String>,
    /// The bytes sent instead of the publication's zip.
    pub package: Option<Vec<u8>>,
}

impl World {
    /// `POST /publications/{ref}/downloads` with `open`.
    pub(super) fn request_open(&mut self, request: &Request, reference: &str) -> Response {
        let body = request.json();
        // The app's own identity reads as a visitor.
        let me = if self.limited_token(request) {
            None
        } else {
            self.caller(request)
        };
        let unauthorized =
            || Response::error(401, "unauthorized", "Sign in to MitCad Cloud.", None);
        if body["open"] != true {
            return if me.is_none() {
                unauthorized()
            } else {
                Response::error(400, "bad_request", "Only open is served here.", None)
            };
        }
        let opens = &self.community.opens;
        if me.is_none() {
            if opens.needs_account {
                return unauthorized();
            }
            if opens
                .anonymous_limit
                .is_some_and(|limit| opens.anonymous >= limit)
            {
                return Response::error(
                    429,
                    "too_many_requests",
                    "Too many designs opened today without an account.",
                    None,
                );
            }
        }
        let Some(index) = self.publication_index(reference) else {
            return Self::publication_not_found();
        };
        let project = self.community.publications[index].project.clone();
        let reads = me
            .as_deref()
            .is_some_and(|me| self.role(me, &project).is_some());
        if self.private.contains(&project) && !reads {
            return Response::error(
                403,
                "project_not_public",
                "This design's project is not public, so it is not opened without a copy.",
                None,
            );
        }
        let files = self.open_files(index);
        let size: usize = files.values().map(Vec::len).sum();
        // As the service's: two parts with a dot.
        let token = format!("{}.{}", self.token("dl"), self.token("sg"));
        let own = format!("{}/api/v1/downloads/{token}", self.public_url);
        let opens = &mut self.community.opens;
        opens.issued.insert(token, index);
        if me.is_none() {
            opens.anonymous += 1;
        }
        let url = opens.address.clone().unwrap_or(own);
        Response::json(
            201,
            &json!({"url": url, "expires_at": utc_text(now() + 300), "size": size,
                    "files": files.len()}),
        )
    }

    /// `GET /downloads/{token}`: the zip.
    pub(super) fn open_download(&self, token: &str) -> Response {
        let Some(&index) = self.community.opens.issued.get(token) else {
            return Response::error(
                410,
                "link_expired",
                "This download link has expired. Open the design again.",
                None,
            );
        };
        let body = self
            .community
            .opens
            .package
            .clone()
            .unwrap_or_else(|| self.open_package(index));
        Response {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "application/zip".to_owned())],
            body,
        }
    }

    /// The MitCad files of the gallery's publication `index`, by their
    /// paths.
    fn open_files(&self, index: usize) -> BTreeMap<String, Vec<u8>> {
        let project = &self.community.publications[index].project;
        let mut files = BTreeMap::new();
        for file in self.publication_files(project) {
            let resource = &self.resources[&file];
            let path = resource.name.as_str();
            if !(path.ends_with(".mitcad") || path == PROJECT_MARKER || path == PREVIEW_FILE) {
                continue;
            }
            let Some(version) = self.versions.get(&file).and_then(|v| v.last()) else {
                continue;
            };
            let blob = |sha: &str| {
                self.blobs
                    .get(&(resource.space.clone(), sha.to_owned()))
                    .cloned()
                    .unwrap_or_default()
            };
            files.insert(path.to_owned(), blob(&version.content.0));
            for (sha, _) in &version.refs {
                let stored = blob(sha);
                // Named by the decompressed data; anything else is no B-rep
                // file MitCad wrote.
                if let Ok(data) = miniz_oxide::inflate::decompress_to_vec_zlib(&stored) {
                    files.insert(brep_path(&Sha256::of(&data)), stored);
                }
            }
        }
        files
    }

    fn open_package(&self, index: usize) -> Vec<u8> {
        let p = &self.community.publications[index];
        let attribution = format!(
            "{} by {}\n{}/m/{}\nLicense: {}\n",
            p.title,
            self.name_of(&p.author),
            self.public_url,
            p.short_id,
            p.licence
        );
        let mut writer = Writer::new();
        for (path, data) in self.open_files(index) {
            writer
                .add(&path, &data, Method::Deflate)
                .expect("a small publication");
        }
        writer
            .add("ATTRIBUTION.txt", attribution.as_bytes(), Method::Deflate)
            .expect("a small publication");
        writer.finish().expect("a small publication")
    }
}
